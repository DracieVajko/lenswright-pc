#!/usr/bin/env python3
"""Unified Standalone Server — images + audio in one process, one contract.


Combines DiffusionServer (:8101) + WhisperApi (:4444) without duplicating
heavy logic: delegates to existing lazy modules (behind the ResidentModelGate
gate), so idle VRAM/RAM stays free. At most one heavy model resident.
Routes (frozen for Odysseus):
GET /health, GET /v1/models, POST /v1/images/generations|edits,
POST /v1/images/inpaint|harmonize|upscale, POST /v1/audio/transcriptions|translations,
GET /v1/images/progress/{id}, GET /webui, GET / -> /webui
"""
from __future__ import annotations


import asyncio
import base64
import io
import logging
import os
import socket
import threading
import time
import uuid
from contextlib import asynccontextmanager
from pathlib import Path
from unified.error_log import suppressed

import numpy as np
from fastapi import (
    FastAPI,
    File,
    Form,
    Request,
    UploadFile,
)
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import (
    JSONResponse,
    RedirectResponse,
)
from pydantic import BaseModel
from fastapi.exceptions import RequestValidationError
from starlette.exceptions import HTTPException as StarletteHTTPException
from starlette.middleware.trustedhost import TrustedHostMiddleware

from unified import apply_env_alias

apply_env_alias()

from unified.models.engine import init_diffusion_engine, try_real_inpaint
from unified.models import catalogue as catalogue_mod
from unified.models.compatibility import evaluate as evaluate_compatibility
from unified.models import diffusion_engine
from unified.runtime.device_profile import device_profile
from unified.runtime import doctor as doctor_mod
from unified.runtime import benchmarks as benchmarks_mod
from unified.runtime import diagnostics as diagnostics_mod
from unified.models import runtime_packages as runtime_packages_mod
from unified.models import studios as studios_mod
from unified.http.origin_guard import origin_allowed
from unified.models.registry import build_registry
from unified.models.resident_model import ModelLoadingError, ResidentModelGate
from unified.models.runtime_registry import get_manifest, get_runtime_registry, runtime_inventory
from unified.media.upscale import (
    upscale_image_b64,
)
from unified.media.vlm import MODEL_ID as VLM_ID
from unified.media.vlm import release as release_vlm

try:
    from unified.models import model_catalog as _mm
except Exception as exc:  # fail loudly at startup, never dereference None later
    raise RuntimeError(f"model_catalog unavailable: {exc}") from exc

logging.basicConfig(level=logging.INFO)
logger = logging.getLogger(__name__)

# Optional bearer-token gate. The product is local-first, so it is off by
# default; setting LENSWRIGHT_API_TOKEN turns it on for every /v1 route except
# /health. This is the supported way to expose Lenswright to a LAN or Tailscale.
API_TOKEN = os.environ.get("LENSWRIGHT_API_TOKEN", "").strip()

HERE = Path(__file__).resolve().parent
OUTPUT_DIR = HERE / "output"
_task_scheduler = None
OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
WHISPER_SERVICE_URL = os.getenv("UNIFIED_WHISPER_URL", "http://127.0.0.1:4444")
_manager = ResidentModelGate()
_START_TS = time.time()


IDLE_UNLOAD_SECONDS = int(os.getenv("UNIFIED_IDLE_UNLOAD_SECONDS", "900"))


def _release_one(what: str, release) -> None:
    """Best-effort release: one failing engine must not stop the others."""
    try:
        release()
    except Exception as exc:
        logger.debug("releasing %s failed: %s", what, exc, exc_info=True)


def _module_release(module_name: str):
    def release() -> None:
        import importlib
        getattr(importlib.import_module(module_name), "release")()
    return release


def _release_engines(reason: str = ""):
    """Release real weights on switch/idle (the manager keeps bookkeeping only)."""
    _release_one("diffusion pipeline", diffusion_engine.unload)
    for module_name in ("unified.media.lcm_onnx_numpy", "unified.media.upscale",
                        "unified.media.zimage", "unified.media.colorize", "unified.media.swinir"):
        _release_one(module_name, _module_release(module_name))

    def _release_whisper() -> None:
        from unified.media import media_routes as _mr
        _mr.release_whisper_cache()

    _release_one("whisper cache", _release_whisper)
    _release_one("vlm", release_vlm)


def should_idle_unload(mm, limit: int) -> bool:
    """Idle unload only when a model is resident, nothing runs, and the limit is exceeded."""
    if mm.status()["loaded_kind"] is None:
        return False
    if mm.in_flight() > 0:
        return False
    try:
        if realtime_ws_connections() > 0:
            return False
    except Exception as exc:
        suppressed(logger, "should_idle_unload", exc)
    return mm.idle_seconds() >= limit


async def _idle_unloader():
    while True:
        await asyncio.sleep(30)
        # Close abandoned live transcription sessions (idle > 1800s, no open
        # sockets). Guarded so a sweep failure cannot stop the unloader.
        try:
            from unified.media.media_routes import get_live_store
            get_live_store().sweep_idle()
        except Exception as e:
            logger.warning("idle sweep: %s", e)
        try:
            if should_idle_unload(_manager, IDLE_UNLOAD_SECONDS):
                logger.info("idle unload after %.0fs (limit %ss)",
                            _manager.idle_seconds(), IDLE_UNLOAD_SECONDS)
                _manager.unload("idle")
            # OCR/VLM weights live outside _manager, so they need their own check.
            _release_idle_ocr(IDLE_UNLOAD_SECONDS)
            _release_idle_asr(IDLE_UNLOAD_SECONDS)
        except Exception as e:
            logger.warning("idle unloader: %s", e)


def _release_idle_ocr(limit: int) -> None:
    """Drop OCR/VLM weights that sat unused past the limit.

    A resident GLM-OCR/Qwen3-VL costs several GB of RAM; leaving it there
    forever is what pushed the box into swap (and a hard crash mid-load) when
    an image model was requested afterwards.
    """
    try:
        from unified.media import ocr_engine as _ocr
        idle = _ocr.ocr_idle_seconds()
        if idle is None or idle < limit:
            return
        if _ocr.ocr_in_flight() > 0:
            return
        residents = _ocr.ocr_resident()
        if not residents:
            return
        logger.info("OCR idle unload after %.0fs (limit %ss): %s",
                    idle, limit, ", ".join(residents))
        _ocr.reset_ocr_engine()
    except Exception as e:
        logger.warning("OCR idle unload failed: %s", e)


def _release_idle_asr(limit: int) -> None:
    """Drop resident Whisper models that sat unused past the limit.

    `_WHISPER_CACHE` survives every request once a model is loaded; before
    this, one transcription kept RAM (and a CUDA context) until restart.
    """
    try:
        from unified.media import media_routes as _mr
        idle = _mr.whisper_idle_seconds()
        if idle is None or idle < limit:
            return
        if _mr.whisper_in_flight() > 0:
            return
        if _mr.realtime_ws_connections() > 0:
            return  # a live realtime session still needs the model
        residents = _mr.whisper_resident()
        if not residents:
            return
        logger.info("ASR idle unload after %.0fs (limit %ss): %s",
                    idle, limit, ", ".join(residents))
        _mr.release_whisper_cache()
    except Exception as e:
        logger.warning("ASR idle unload failed: %s", e)


@asynccontextmanager
async def lifespan(application):
    global _task_scheduler
    # The old @app.on_event("startup") hook is dead when a lifespan is set;
    # apply settings.local.json here so HF/LLM credentials are loaded first.
    _load_local_settings()
    # Best effort: registry without weights; real inference only with torch + weights.
    try:
        if os.getenv("UNIFIED_NO_ENGINE", "") != "1":
            init_diffusion_engine()
    except Exception as e:
        logger.warning(f"engine init skipped: {e}")
    _manager.on_unload = _release_engines
    if API_TOKEN:
        logger.info("API bearer-token authentication enabled")
    else:
        logger.warning(
            "SECURITY: Lenswright API has NO authentication. "
            "Bind to 127.0.0.1 (default) for local use only, or set "
            "LENSWRIGHT_API_TOKEN to require Authorization: Bearer <token>. "
            "LAN access (--host 0.0.0.0 / -Remote) without a token exposes "
            "an unauthenticated API; do NOT expose port %s to the internet.",
            os.getenv("PORT", "8101"),
        )
    task = asyncio.create_task(_idle_unloader())
    # Start the task scheduler for recurring automated workflows. The
    # scheduler gets the real transcription/LLM callbacks so a task can never
    # delete a source file without first writing its transcript.
    try:
        from unified.runtime.task_scheduler import TaskScheduler
        from unified.llm.llm_providers import process_with_external_llm

        def _task_transcribe(path, model, language):
            # Scheduled work must enter the same single-resident gate as the
            # HTTP routes; otherwise it can load Whisper beside an image model.
            wanted = model or "turbo"
            _manager.ensure("audio", wanted)
            _manager.set_loading("audio", wanted, True)
            try:
                text, lang, _segments = transcribe_with_whisper(
                    path, wanted, language or "sk")
                return text, lang
            finally:
                _manager.set_loading("audio", wanted, False)

        def _task_llm(text, instruction, language, operation):
            return process_with_external_llm(
                text, instruction=instruction, target_lang=language or "sk",
                operation=operation)

        def _task_video(video_path, options):
            from unified.media.media_routes import run_video_analyze_sync
            return run_video_analyze_sync(video_path, options)

        _task_scheduler = TaskScheduler(
            output_dir=OUTPUT_DIR,
            transcribe_fn=_task_transcribe,
            llm_fn=_task_llm,
            video_fn=_task_video,
        )
        _task_scheduler.start()
        logger.info("task scheduler started")
    except Exception as e:
        logger.warning(f"task scheduler failed to start: {e}")
    try:
        yield
    finally:
        try:
            _task_scheduler.stop()
        except Exception as exc:
            suppressed(logger, "_task_llm", exc)
        task.cancel()
        try:
            await task
        except asyncio.CancelledError:
            logger.debug("background task cancelled during shutdown")


app = FastAPI(title="Unified Standalone Server", lifespan=lifespan)


@app.exception_handler(StarletteHTTPException)
async def _http_exception_envelope(request: Request, exc: StarletteHTTPException):
    """Render raised HTTP errors in the documented {"error", "detail"} shape."""
    detail = exc.detail if isinstance(exc.detail, str) else str(exc.detail)
    return JSONResponse(status_code=exc.status_code,
                        content={"error": detail, "detail": detail})


@app.exception_handler(RequestValidationError)
async def _validation_exception_envelope(request: Request, exc: RequestValidationError):
    parts = []
    for err in exc.errors()[:5]:
        loc = ".".join(str(x) for x in err.get("loc", ()))
        parts.append(f"{loc}: {err.get('msg', 'invalid')}")
    detail = "; ".join(parts) or "invalid request"
    return JSONResponse(status_code=422,
                        content={"error": "invalid request", "detail": detail})

# Document the error responses the handlers actually return so the OpenAPI
# contract (and Schemathesis) treats them as expected instead of undocumented.
def _custom_openapi():
    if app.openapi_schema:
        return app.openapi_schema
    from fastapi.openapi.utils import get_openapi
    schema = get_openapi(
        title=app.title, version="1.0.0", routes=app.routes,
    )
    _ERROR_RESPONSES = {
        "400": {"description": "Bad request / invalid input"},
        "404": {"description": "Not found"},
        "413": {"description": "Payload too large"},
        "415": {"description": "Unsupported media type"},
        "422": {"description": "Validation error"},
        "500": {"description": "Internal server error"},
        "503": {"description": "Service unavailable (model/engine not loaded)"},
    }
    for _methods in (schema.get("paths") or {}).values():
        for _spec in (_methods or {}).values():
            if not isinstance(_spec, dict):
                continue
            _responses = _spec.setdefault("responses", {})
            for _code, _desc in _ERROR_RESPONSES.items():
                _responses.setdefault(_code, _desc)
    app.openapi_schema = schema
    return schema

app.openapi = _custom_openapi

_TRACKED_PREFIXES = ("/v1/images/", "/v1/audio/", "/v1/chat/")


@app.middleware("http")
async def _require_token(request, call_next):
    """Require the configured bearer token for /v1 routes.

    /health stays open so process supervisors can probe the server; the WebUI
    and static assets stay open because they are local files.
    """
    path = request.url.path
    if (not API_TOKEN or request.method == "OPTIONS"
            or path in ("/health", "/healthz")
            or (not path.startswith("/v1/") and path not in ("/transcribe", "/docs", "/openapi.json", "/redoc"))):
        return await call_next(request)
    # The bundled WebUI's Live block is localhost-only and uses a WebSocket,
    # which cannot attach an Authorization header. Keep loopback live working;
    # LAN live clients still need the token.
    if path.startswith(("/v1/live/", "/v1/realtime")):
        client_host = request.client.host if request.client else ""
        if client_host in ("127.0.0.1", "::1"):
            return await call_next(request)
    if (request.headers.get("authorization", "") != f"Bearer {API_TOKEN}"
            and request.cookies.get("lenswright_token", "") != API_TOKEN):
        return JSONResponse(status_code=401, content={
            "error": "unauthorized",
            "detail": "send Authorization: Bearer $LENSWRIGHT_API_TOKEN",
        })
    return await call_next(request)


_UNSAFE_METHODS = frozenset({"POST", "PUT", "PATCH", "DELETE"})


@app.middleware("http")
async def _reject_cross_origin_writes(request, call_next):
    """CSRF guard: a website must not be able to POST to this local API.

    CORS stops a page from *reading* responses, not from sending a form POST to
    127.0.0.1. Browsers attach Origin to those requests; native clients do not.
    """
    if request.method in _UNSAFE_METHODS:
        origin = request.headers.get("origin", "")
        if origin and not origin_allowed(
                origin, request.headers.get("host", ""), _cors_origins()):
            return JSONResponse(status_code=403, content={
                "error": "cross-origin request rejected",
                "detail": "Origin is not this server or an allowed CORS origin",
            })
    return await call_next(request)


@app.middleware("http")
async def _track_inflight(request, call_next):
    """Counts in-flight inference requests so the idle unloader cannot
    evict a model during a long generation (cold load ~3 min > idle limit)."""
    path = request.url.path
    track = request.method == "POST" and path.startswith(_TRACKED_PREFIXES)
    if track:
        _manager.begin()
    try:
        return await call_next(request)
    finally:
        if track:
            _manager.end()

def _allowed_hosts() -> list[str]:
    """Loopback, this machine's LAN addresses, and explicit operator extras.

    Native clients send the server IP as Host, so enumerating the local
    addresses keeps LAN access working without accepting arbitrary hosts.
    `testserver` is the Starlette TestClient host used by the test suite.
    """
    hosts = ["127.0.0.1", "localhost", "::1", "testserver"]
    try:
        name = socket.gethostname()
        if name and name not in hosts:
            hosts.append(name)
        for ip in socket.gethostbyname_ex(name)[2]:
            if ip and ip not in hosts:
                hosts.append(ip)
    except Exception as exc:
        suppressed(logger, "_allowed_hosts", exc)
    extra = os.getenv("LENSWRIGHT_ALLOWED_HOSTS", "")
    for host in extra.split(","):
        host = host.strip()
        if host and host not in hosts:
            hosts.append(host)
    return hosts


def _cors_origins() -> list[str]:
    """Default-deny CORS; browser clients must opt in explicitly."""
    raw = os.getenv("LENSWRIGHT_CORS_ORIGINS", "")
    return [origin.strip() for origin in raw.split(",") if origin.strip()]


app.add_middleware(TrustedHostMiddleware, allowed_hosts=_allowed_hosts())
_cors_origins_value = _cors_origins()
if _cors_origins_value:
    app.add_middleware(
        CORSMiddleware,
        allow_origins=_cors_origins_value,
        allow_methods=["GET", "POST", "OPTIONS"],
        allow_headers=["Authorization", "Content-Type"],
    )

# ---------- helpers ----------

def _device():
    try:
        from unified.runtime.hardware import mps_available, rocm_available, cuda_available
        if rocm_available():
            return "rocm"
        if cuda_available():
            return "cuda"
        if mps_available():
            return "mps"
    except Exception as exc:
        suppressed(logger, "_device", exc)
    try:
        from unified.models.onnx_env import available_providers
        provs = available_providers()
        if "CUDAExecutionProvider" in provs:
            return "cuda"
        if "DmlExecutionProvider" in provs:
            return "directml"
    except Exception as exc:
        suppressed(logger, "_device", exc)
    return "cpu"


def _onnx_provider_label():
    try:
        from unified.models.onnx_env import pick_providers, provider_label
        return provider_label(pick_providers("qdq"))
    except Exception:
        return "unknown"


def _image_registry():
    try:
        return build_registry()
    except Exception:
        return {"image_models": {}, "default_image_model": "DreamShaper_8",
                "audio_models": ["tiny", "base", "small", "medium", "turbo", "large"],
                "default_audio_model": "small"}


def _engines_disabled() -> bool:
    v = os.environ.get("UNIFIED_NO_ENGINE", "")
    return v not in ("", "0", "false", "False", "no")


def _raise_loading(e: ModelLoadingError):
    return JSONResponse(
        status_code=503,
        headers={"Retry-After": str(e.retry_after)},
        content={"error": "loading model", "loading_model": e.loading_model,
                 "retry_after": e.retry_after},
    )


# ---------- models ----------

class GenRequest(BaseModel):
    model: str | None = ""
    prompt: str = ""
    negative_prompt: str = ""
    guidance: float = 1.0
    n: int = 1
    size: str = "768x768"
    quality: str = "medium"
    response_format: str = "b64_json"
    request_id: str | None = ""


class InpaintRequest(BaseModel):
    image: str = ""
    mask: str | None = ""
    prompt: str = ""
    negative_prompt: str = ""
    guidance: float = 1.0
    model: str | None = ""
    strength: float = 0.75
    steps: int = 0
    mode: str = "add"          # add | remove | color
    color: str = "#0066ff"     # target color for mode=color
    width: int | None = None
    height: int | None = None
    request_id: str | None = ""


class OutpaintRequest(BaseModel):
    """Expand the canvas and generate the new border with the inpaint engine."""
    image: str = ""
    prompt: str = ""
    negative_prompt: str = ""
    model: str | None = ""
    # Pixels per side; `margin` (fraction of the shorter side) is used for the
    # sides that are left at 0.
    left: int = 0
    right: int = 0
    top: int = 0
    bottom: int = 0
    margin: float = 0.0
    guidance: float = 1.0
    strength: float = 0.99
    steps: int = 6
    request_id: str | None = ""


class HarmonizeRequest(BaseModel):
    """Shared harmonize contract (same fields as the diffusion server).

    color_match / seam_fix are strengths in 0..1; JSON booleans coerce
    (true -> 1.0, false -> 0.0) so older clients keep working.
    """
    image: str = ""
    model: str | None = ""
    color_match: float = 0.65
    seam_fix: float = 0.0
    body_mask: str | None = ""
    seam_mask: str | None = ""
    mask: str | None = ""
    strength: float = 0.5
    max_side: int = 1024
    request_id: str | None = ""


class UpscaleRequest(BaseModel):
    image: str = ""
    scale: int = 2
    model: str | None = "RealESRGAN_x4v3"
    # Z-Image Turbo only; ignored by Real-ESRGAN and SwinIR.
    prompt: str | None = ""
    strength: float = 0.33
    seed: int = 0
    request_id: str | None = ""

class InstallRequest(BaseModel):
    id: str


class StudioRecommendRequest(BaseModel):
    brief: str
    platform: str = "pc"


class WarmRequest(BaseModel):
    model: str = "auto"


# Warm-up bookkeeping: model -> {state, error, started}. A cold OCR load takes
# minutes, so clients should ask for it and poll instead of blocking on the
# first /v1/images/ocr call.
_warm_state: dict[str, dict] = {}
_warm_lock = threading.Lock()


def _release_vlm_best_effort():
    try:
        release_vlm()
    except Exception as exc:
        suppressed(logger, "_release_vlm_best_effort", exc)


def _release_sd_best_effort():
    try:
        import diffusion_server as ds
        if getattr(ds, "_pipe", None) is not None:
            ds.unload_current_model()
    except Exception as exc:
        suppressed(logger, "_release_sd_best_effort", exc)




from contextlib import contextmanager


@contextmanager
def _in_flight():
    _manager.begin()
    try:
        yield
    finally:
        _manager.end()


# ---------- system ----------

@app.get("/")
def root():
    return RedirectResponse(url="/webui")


@app.get("/healthz")
def healthz():
    # Liveness probe: must never touch the model lock or heavy registries, so
    # supervisors (and Cindy's 3-5s timeout) can probe during long transcriptions.
    resident = 0
    try:
        resident = len(whisper_resident())
    except Exception:
        resident = 0
    loaded = False
    whisper_name = ""
    try:
        st = _manager.status()
        if st.get("loaded_kind") == "audio":
            loaded = True
            whisper_name = st.get("loaded_id") or ""
    except Exception:
        loaded = False
        whisper_name = ""
    configured = "turbo"
    try:
        from unified.models.registry import build_registry
        configured = build_registry().get("default_audio_model", "turbo")
    except Exception:
        configured = "turbo"
    return {
        "ok": True,
        "status": "ok",
        "asr_model": (whisper_name or configured),
        "loaded_model": (whisper_name or None),
        "loaded": bool(loaded),
        "audio_whisper_models_resident": resident,
        "uptime_s": round(time.time() - _START_TS, 1),
    }


@app.get("/health")
def health():
    reg = _image_registry()
    st = _manager.status()
    actual_model, _actual_kind = "", None
    try:
        from unified.models import diffusion_engine
        actual_model = diffusion_engine.loaded_model_id()
        if actual_model:
            _actual_kind = "image"
    except Exception as exc:
        suppressed(logger, "health", exc)
    if not actual_model and st["loaded_kind"] == "vlm":
        actual_model, _actual_kind = VLM_ID, "vlm"
    if not actual_model and st["loaded_kind"] == "audio":
        actual_model, _actual_kind = st["loaded_id"], "audio"
    # faster-whisper weights live in the media module's cache, not in the
    # manager, so report what is actually resident instead of bookkeeping.
    whisper_name = ""
    try:
        _residents = whisper_resident()
        if _residents:
            src = str(_residents[0])
            whisper_name = Path(src).name.replace("faster-whisper-", "") or src
    except Exception:
        whisper_name = ""
    return {
        "status": "ok",
        "model": reg.get("default_image_model", ""),
        "current_model": actual_model or st["loaded_id"],
        "device": _device(),
        "onnx_provider": _onnx_provider_label(),
        "available_models": sorted(reg.get("image_models", {}).keys()),
        "loading": st["loading"],
        "loading_model": st["loading_model"],
        "busy": st["busy"],
        "queue": st["queue"],
        "in_flight": st.get("in_flight"),
        "idle_seconds": st.get("idle_seconds"),
        "idle_unload_seconds": IDLE_UNLOAD_SECONDS,
        # Free RAM is what decides whether a heavy load can start at all; a
        # cold OCR/VLM load needs ~2x its weights. Surface it for probes.
        "ram_free_gb": _ram_free_gb(),
        "uptime_s": round(time.time() - _START_TS, 1),
        # audio sekcia (WhisperApi kompat)
        "audio_model": whisper_name or reg.get("default_audio_model", "turbo"),
        "audio_loaded": bool(whisper_name) or st["loaded_kind"] == "audio",
        "audio_whisper_models_resident": len(whisper_resident()),
        # ASR residency: same idle unload as OCR, reported the same way.
        **_asr_health(),
        # OCR/VLM residency: these models are loaded outside _manager and are
        # dropped by the idle unloader, not by /v1/cleanup only.
        **_ocr_health(),
        "version": "unified-0.1.0",
    }


def _ocr_health() -> dict:
    try:
        from unified.media import ocr_engine as _ocr
        return {
            "ocr_loaded": _ocr.ocr_resident(),
            "ocr_in_flight": _ocr.ocr_in_flight(),
            "ocr_idle_seconds": _ocr.ocr_idle_seconds(),
        }
    except Exception:
        return {"ocr_loaded": [], "ocr_in_flight": 0, "ocr_idle_seconds": None}


def _ram_free_gb() -> float | None:
    """Free physical RAM in GB (None when it cannot be measured)."""
    try:
        from diffusion_server import _ram_free_mib
        return round(_ram_free_mib() / 1024, 1)
    except Exception:
        return None


def _asr_health() -> dict:
    try:
        from unified.media import media_routes as _mr
        return {
            "audio_in_flight": _mr.whisper_in_flight(),
            "audio_idle_seconds": _mr.whisper_idle_seconds(),
        }
    except Exception:
        return {"audio_in_flight": 0, "audio_idle_seconds": None}


def _catalogue_link(local_id: str) -> dict:
    try:
        row = catalogue_mod.resolve(local_id, "pc")
    except Exception:
        return {}
    if row is None:
        return {}
    return {
        "catalogue_id": row.get("model_id"),
        "catalogue_relation": row.get("relation"),
        "license": row.get("license"),
        "catalogue_verified": row.get("verified"),
    }


@app.get("/v1/models")
def list_models():
    reg = _image_registry()
    st = _manager.status()
    models = reg.get("image_models", {})
    data = []
    # The installable catalog is the source of truth for `installed` and kind;
    # build_registry's `missing` flag is not always populated.
    try:
        from unified.models import model_catalog as _mm
    except Exception:
        _mm = None
    try:
        cat = {m["id"]: m for m in _mm.catalog()} if _mm else {}
    except Exception:
        cat = {}
    for k in sorted(models.keys()):
        entry = models.get(k, {})
        c = cat.get(k, {})
        installed = bool(c.get("installed", not bool(entry.get("missing"))))
        data.append({
            "id": k, "object": "model", "owned_by": "unified",
            "kind": c.get("kind", entry.get("kind", "image")),
            "label": c.get("label", entry.get("label", k)),
            "engine": c.get("engine", entry.get("engine", "")),
            "installed": installed,
            "available": installed,
            "size_mb": c.get("size_mb", 0),
            "install_state": c.get("install_state", "idle"),
            "install_progress": c.get("install_progress", 0),
            "downloadable": bool(c),
            "has_source": bool(c),
            **_catalogue_link(k),
        })
    # Audio: faster-whisper names. The installable manager is the single source
    # of truth (exact model.bin size + valid config.json), so an incomplete
    # download never looks installed and the UI can offer a real button.
    # NOTE: base the list on reg["audio_models"] (the supported sizes), not on
    # the catalog, so an entry is never added twice.
    for a in reg.get("audio_models", []):
        entry = {}
        if _mm is not None:
            try:
                entry = _mm.whisper_entry(a)
            except Exception:
                entry = {}
        data.append({
            "id": a, "object": "model", "owned_by": "unified",
            "kind": "audio",
            "label": entry.get("label", f"Whisper {a}"),
            "engine": "faster-whisper",
            "installed": bool(entry.get("installed")),
            "available": bool(entry.get("installed")),
            "size_mb": entry.get("size_mb", 0),
            "install_state": entry.get("install_state", "idle"),
            "install_progress": entry.get("install_progress", 0),
            "downloadable": bool(entry),
            "has_source": bool(entry),
            **_catalogue_link(a),
        })
    # Nemotron ASR is intentionally not advertised: the 0.6B RNNT path is broken
    # in transformers 5.x. Keep the module importable for tests only.

    # TTS: Supertonic 3 (multilingual, on-device on PC).
    try:
        from unified.audio import tts_engine as _tts
        data.append({
            "id": "supertonic-3", "object": "model", "owned_by": "supertone",
            "kind": "tts", "label": "Supertonic 3 TTS (31 languages)",
            "engine": "supertonic-3",
            "installed": _tts.is_installed(),
            "available": _tts.is_installed(),
            "size_mb": 123,
            "install_state": "idle",
            "install_progress": 0,
            "downloadable": True,
            "has_source": _tts.is_installed(),
        })
    except Exception as exc:
        suppressed(logger, "list_models", exc)

    # Remaining catalog entries (upscale/VLM, plus any audio id not in
    # reg["audio_models"]) that are not already listed.
    known = {d["id"] for d in data}
    for m in cat.values():
        if m.get("id") in known:
            continue
        data.append({
            "id": m["id"], "object": "model", "owned_by": "unified",
            "kind": m.get("kind", "image"),
            "label": m.get("label", m["id"]),
            "engine": m.get("engine", ""),
            "installed": bool(m.get("installed")),
            "available": bool(m.get("installed")),
            "size_mb": m.get("size_mb", 0),
            "install_state": m.get("install_state", "idle"),
            "install_progress": m.get("install_progress", 0),
        })
    return {
        "object": "list",
        "data": data,
        "currently_loaded_model": st["loaded_id"],
        "loading": st["loading"],
        "loading_model": st["loading_model"],
        "missing_models": [k for k, v in models.items() if v.get("missing")],
        "default_image_model": reg.get("default_image_model", ""),
        "default_audio_model": reg.get("default_audio_model", "small"),
        "audio_models": reg.get("audio_models", []),
    }


@app.get("/v1/runtimes")
def list_runtimes():
    """Installed/detected runtimes without loading a model or engine."""
    return {"runtimes": get_runtime_registry().list()}


@app.get("/v1/runtimes/catalog")
def runtimes_catalog():
    return list_runtimes()


@app.get("/v1/runtimes/{runtime_id}")
def get_runtime(runtime_id: str):
    row = get_runtime_registry().get(runtime_id)
    if row is None:
        return JSONResponse(status_code=404,
                            content={"error": f"unknown runtime: {runtime_id}"})
    return row


RUNTIME_PACKAGES_DIR = Path(__file__).resolve().parent / "runtime_packages"


@app.get("/v1/runtime-packages")
def list_runtime_packages():
    return {"packages": runtime_packages_mod.installed_packages(
        RUNTIME_PACKAGES_DIR), "path": str(RUNTIME_PACKAGES_DIR)}


@app.post("/v1/runtime-packages/{runtime_id}/install")
def install_runtime_package(runtime_id: str, confirm: bool = False):
    """Install one declared artifact. Requires explicit confirmation."""
    if not confirm:
        return JSONResponse(status_code=400, content={
            "error": "install requires confirm=true"})
    registry = get_runtime_registry()
    row = registry.get(runtime_id)
    if row is None:
        return JSONResponse(status_code=404, content={
            "error": f"unknown runtime: {runtime_id}"})
    if not row.get("platform_compatible"):
        return JSONResponse(status_code=400, content={
            "error": "runtime does not support this platform/architecture",
            "platforms": row.get("platforms"),
            "architectures": row.get("architectures")})
    manifests = {r["runtime_id"]: r for r in registry.list()}
    try:
        order = runtime_packages_mod.resolve_order(runtime_id, manifests)
    except runtime_packages_mod.PackageError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    missing = [dep for dep in order[:-1] if not manifests[dep]["installed"]]
    if missing:
        return JSONResponse(status_code=409, content={
            "error": "dependencies are not installed",
            "dependencies": missing})
    manifest = get_manifest(runtime_id)
    if manifest is None:
        return JSONResponse(status_code=404, content={
            "error": f"unknown runtime: {runtime_id}"})
    artifact = dict(manifest.artifact)
    artifact.setdefault("version", row.get("version"))
    try:
        record = runtime_packages_mod.install_package(
            runtime_id, artifact, RUNTIME_PACKAGES_DIR)
    except runtime_packages_mod.PackageError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    return {"installed": record, "order": order}


@app.delete("/v1/runtime-packages/{runtime_id}")
def uninstall_runtime_package(runtime_id: str):
    try:
        removed = runtime_packages_mod.uninstall_package(
            runtime_id, RUNTIME_PACKAGES_DIR)
    except runtime_packages_mod.PackageError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    if not removed:
        return JSONResponse(status_code=404, content={
            "error": f"runtime package not installed: {runtime_id}"})
    return {"runtime_id": runtime_id, "removed": True}


@app.get("/v1/catalogue/models")
def catalogue_models(platform: str = "", category: str = "", tier: str = "",
                     q: str = "", license: str = "", runtime: str = "",
                     ram_gb: float | None = None, installed: bool | None = None):
    """Curated catalogue metadata; never implies a model is installed."""
    selected = platform.strip().lower() or None
    if selected and selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}",
            "platforms": list(catalogue_mod.PLATFORMS)})
    try:
        rows = catalogue_mod.list_models(
            platform=selected, category=category or None,
            tier=tier or None, q=q or None, license=license or None,
            runtime=runtime or None, ram_gb=ram_gb, installed=installed)
    except catalogue_mod.CatalogueError as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    return {"object": "list", "data": rows, "count": len(rows),
            "snapshot": "2026-12-02",
            "note": "catalogue metadata only; installable=false until a "
                    "verified model package exists"}


@app.get("/v1/catalogue/models/{model_id}")
def catalogue_model(model_id: str, platform: str = ""):
    selected = platform.strip().lower() or None
    if selected and selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    row = catalogue_mod.get_model(model_id, selected)
    if row is None:
        return JSONResponse(status_code=404, content={
            "error": f"unknown catalogue model: {model_id}"})
    return row


@app.get("/v1/catalogue/resolve/{local_id}")
def catalogue_resolve(local_id: str, platform: str = "pc"):
    selected = platform.strip().lower() or "pc"
    if selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    row = catalogue_mod.resolve(local_id, selected)
    if row is None:
        return JSONResponse(status_code=404, content={
            "error": f"no catalogue record linked to {local_id}"})
    return row


@app.post("/v1/catalogue/models/{model_id}/compatibility")
def catalogue_compatibility(model_id: str, platform: str = ""):
    """Evaluate one catalogue record against the current host profile."""
    selected = platform.strip().lower() or None
    if selected and selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    row = catalogue_mod.get_model(model_id, selected)
    if row is None:
        return JSONResponse(status_code=404, content={
            "error": f"unknown catalogue model: {model_id}"})
    profile = device_profile()
    return evaluate_compatibility(row, profile, profile.get("runtimes"))


@app.get("/v1/catalogue/categories")
def catalogue_categories(platform: str = ""):
    selected = platform.strip().lower() or None
    if selected and selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    return {"categories": catalogue_mod.categories(selected)}


@app.get("/v1/studios")
def list_studios(platform: str = "pc"):
    selected = platform.strip().lower() or "pc"
    if selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    return {"studios": studios_mod.list_studios(selected),
            "platform": selected}


@app.get("/v1/studios/{studio_id}")
def studio_detail(studio_id: str, platform: str = "pc"):
    selected = platform.strip().lower() or "pc"
    if selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {platform}"})
    row = studios_mod.studio_detail(studio_id, selected)
    if row is None:
        return JSONResponse(status_code=404, content={
            "error": f"unknown studio: {studio_id}"})
    return row


@app.post("/v1/studios/recommend")
def studio_recommend(req: StudioRecommendRequest):
    selected = req.platform.strip().lower() or "pc"
    if selected not in catalogue_mod.PLATFORMS:
        return JSONResponse(status_code=400, content={
            "error": f"unknown platform: {req.platform}"})
    try:
        return studios_mod.recommend(req.brief, selected, device_profile())
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})


@app.get("/v1/device/profile")
def get_device_profile():
    """Best-effort host profile; never loads a model or initializes an engine."""
    return device_profile()


@app.get("/v1/doctor")
def get_doctor():
    """Read-only diagnostics; never repairs, downloads or loads a model."""
    return doctor_mod.run_doctor()


@app.get("/v1/diagnostics/preview")
def diagnostics_preview(consent: bool = False):
    """Show the redacted bundle a future consented upload would contain."""
    profile = device_profile()
    report = doctor_mod.run_doctor(profile=profile)
    return diagnostics_mod.build_preview(
        profile, report, runtime_inventory(), consent=consent)


BENCHMARK_STORE = Path(__file__).resolve().parent / "benchmarks" / "records.jsonl"


@app.get("/v1/benchmarks")
def list_benchmarks(kind: str = "", model_id: str = "", limit: int = 100):
    rows = benchmarks_mod.list_benchmarks(
        BENCHMARK_STORE, kind=kind or None, model_id=model_id or None,
        limit=limit)
    return {"data": rows, "summary": benchmarks_mod.summarize(rows)}


@app.post("/v1/benchmarks", status_code=201)
def post_benchmark(payload: dict):
    try:
        stored = benchmarks_mod.record_benchmark(payload, BENCHMARK_STORE)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    return stored


@app.get("/v1/images/progress/{request_id}")
def image_progress(request_id: str):
    try:
        import diffusion_server as ds
        prog = getattr(ds, "_PROGRESS", {}).get(request_id)
        if prog:
            return {"id": request_id, **prog}
    except Exception as exc:
        suppressed(logger, "image_progress", exc)
    return {"id": request_id, "status": "unknown", "step": 0, "total": 0, "percent": 0}


# ---------- images ----------

def _resolve_image_model(requested):
    reg = _image_registry()
    if requested and requested in reg.get("image_models", {}):
        return requested
    return reg.get("default_image_model", "") or (requested or "")


def _try_real_generation(model_id, prompt, size, quality, negative_prompt="", guidance=1.0, seed=1):
    """Try torch diffusers, then the ONNX LCM pipeline.

    Returns (b64, engine) so the response never hides which engine produced the
    pixels; (None, reason) means the caller must return an honest 503.
    """
    last_err = ""
    try:
        from unified.models import diffusion_engine
        pixels = 0
        try:
            w, h = size.lower().split("x")
            pixels = int(w) * int(h)
        except Exception as e:
            logger.warning("canvas size parse failed: %s", e)
        out = diffusion_engine.generate(model_id, prompt, size, quality,
                                        pixels=pixels)
        imgs = out.get("data", [])
        if imgs and imgs[0].get("b64_json"):
            return imgs[0]["b64_json"], "diffusers"
    except Exception as e:
        last_err = str(e)[:160]
        logger.warning(f"real generation fallback: {last_err}")

    # ONNX LCM fallback (no torch/diffusers required)
    try:
        from unified.media.lcm_onnx_numpy import find_lcm_dir, generate_b64
        d = find_lcm_dir()
        if d is not None:
            try:
                w, h = size.lower().split("x")
                side = max(256, min(512, max(int(w), int(h))))
            except Exception:
                side = 512
            q = (quality or "medium").lower()
            steps = 8 if q == "high" else (6 if q == "medium" else 4)
            return generate_b64(d, prompt, negative_prompt=negative_prompt,
                                guidance=float(guidance or 1.0), size=side,
                                steps=steps, seed=seed), "onnx-lcm"
    except Exception as e:
        last_err = f"{last_err} | onnx: {str(e)[:120]}"
        logger.warning(f"onnx generation fallback failed: {str(e)[:200]}")
    return None, (f"failed: {last_err}" if last_err else "")


@app.post("/v1/images/generations")
def generations(req: GenRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    model_id = _resolve_image_model(req.model)
    try:
        _manager.ensure("image", model_id)
    except ModelLoadingError as e:
        return _raise_loading(e)
    _release_vlm_best_effort()
    n = max(1, min(4, req.n or 1))
    data = []
    engines = []
    for i in range(n):
        b64, engine = _try_real_generation(model_id, req.prompt, req.size or "768x768",
                                           req.quality or "medium",
                                           req.negative_prompt, req.guidance,
                                           seed=int(time.time()) + i * 7919)
        if not b64:
            return JSONResponse(status_code=503, content={
                "error": "will not load",
                "reason": (engine or "image engine unavailable")[:300],
                "hint": "Install the diffusion/ONNX engine or retry after it loads.",
            })
        data.append({"b64_json": b64})
        engines.append(engine)
    try:
        w, h = (req.size or "768x768").lower().split("x")
        side = max(256, min(512, max(int(w), int(h))))
    except Exception:
        side = 512
    q = (req.quality or "medium").lower()
    steps = 8 if q == "high" else (6 if q == "medium" else 4)
    # Report the size of the image that was actually produced (the torch path
    # honours the request, the ONNX fallback generates a square at `side`).
    real_size = f"{side}x{side}"
    try:
        from PIL import Image as _Image
        _im = _Image.open(io.BytesIO(base64.b64decode(data[0]["b64_json"])))
        real_size = f"{_im.width}x{_im.height}"
    except Exception as exc:
        suppressed(logger, "generations", exc)
    stored = []
    for item in data:
        meta = store_b64("image", ".png", item.get("b64_json", ""), rid)
        if meta:
            stored.append(meta)
            item["output"] = meta
    return {
        "created": int(time.time()),
        "data": data,
        "outputs": stored,
        "request_id": rid,
        "size": real_size,
        "requested_size": req.size or "768x768",
        "quality": q,
        "steps": steps,
        "engine": engines[0] if len(set(engines)) == 1 else "mixed",
        "engines": engines,
    }


@app.post("/v1/images/edits")
async def edits(
    image: UploadFile = File(...),
    prompt: str = Form(default=""),
    model: str = Form(default=""),
    n: int = Form(default=1),
    size: str = Form(default="768x768"),
    quality: str = Form(default="medium"),
    strength: float = Form(default=0.75),
    request_id: str = Form(default=""),
):
    rid = request_id or f"req-{uuid.uuid4().hex[:8]}"
    if n != 1:
        return JSONResponse(status_code=400, content={
            "error": "edits supports n=1; use /v1/images/generations for variations"})
    model_id = _resolve_image_model(model)
    try:
        _manager.ensure("image", model_id)
    except ModelLoadingError as e:
        return _raise_loading(e)
    _release_vlm_best_effort()
    # img2img: prefer the selected diffusion model (honours the requested size
    # and actually uses the model the user picked), then the ONNX LCM engine.
    raw = await image.read()
    b64 = None
    engine = None
    if raw:
        try:
            from unified.models import diffusion_engine
            try:
                _w, _h = size.lower().split("x")
                _pixels = int(_w) * int(_h)
            except Exception:
                _pixels = 0
            res = await diffusion_engine.edit(
                model_id, prompt or "edit", raw, size, quality, strength,
                pixels=_pixels, request_id=rid)
            payload = (res.get("data") or [{}])[0].get("b64_json")
            if payload:
                b64 = payload
                engine = "diffusers"
            elif res.get("error"):
                logger.warning(f"diffusers edit unavailable: {str(res.get('error'))[:120]}")
        except Exception as e:
            logger.warning(f"diffusers edit failed: {str(e)[:160]}")
    try:
        from unified.media.lcm_onnx_numpy import find_lcm_dir, img2img_b64
        d = find_lcm_dir()
        if b64 is None and d is not None and raw:
            import base64 as _b64
            try:
                w, h = size.lower().split("x")
                side = max(256, min(512, max(int(w), int(h))))
            except Exception:
                side = 512
            steps = 6 if (quality or "medium") == "medium" else 4
            b64 = img2img_b64(d, _b64.b64encode(raw).decode(), prompt or "edit",
                              strength=float(strength or 0.75), size=side, steps=steps)
            engine = "onnx-lcm"
    except Exception as e:
        logger.warning(f"onnx img2img failed: {str(e)[:200]}")
    if not b64:
        # No fallback to txt2img: an edit request that fails should report
        # failure honestly instead of silently ignoring the uploaded image.
        return JSONResponse(status_code=503, content={
            "error": "will not load",
            "detail": "edit failed on both diffusion and ONNX paths; no image produced",
        })
    real_size = ""
    try:
        from PIL import Image as _Image
        _im = _Image.open(io.BytesIO(base64.b64decode(b64)))
        real_size = f"{_im.width}x{_im.height}"
    except Exception as exc:
        suppressed(logger, "edits", exc)
    meta = store_b64("image", ".png", b64, rid)
    return {"created": int(time.time()), "data": [{"b64_json": b64}],
            "request_id": rid, "engine": engine, "size": real_size,
            "outputs": [meta] if meta else []}


@app.post("/v1/images/inpaint")
def inpaint(req: InpaintRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    model_id = _resolve_image_model(req.model)
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    t0 = time.time()
    _release_vlm_best_effort()
    # One big engine at a time on a 6 GB card: a resident diffusers pipeline
    # starved the ONNX inpaint and the request hung for minutes.
    _release_sd_best_effort()
    if not req.mask:
        return JSONResponse(status_code=400, content={"error": "missing mask b64"})
    try:
        _manager.ensure("image", model_id)
    except ModelLoadingError as e:
        return _raise_loading(e)
    # Real pipeline when the engine is loaded (masks = removing people in the
    # background). A failed inpaint must be an honest 503, never the input image.
    if req.mask:
        real = None
        try:
            from unified.media.lcm_onnx_numpy import find_lcm_dir, inpaint_b64
            d = find_lcm_dir()
            if d is not None:
                try:
                    w, h = (req.width, req.height) if (req.width and req.height) else (512, 512)
                    side = max(256, min(512, max(int(w), int(h))))
                except Exception:
                    side = 512
                steps = req.steps or 6
                real = inpaint_b64(d, req.image, req.mask, req.prompt,
                                   negative_prompt=req.negative_prompt,
                                   guidance=float(req.guidance or 1.0),
                                   strength=float(req.strength or 0.8),
                                   size=side, steps=steps,
                                   mode=req.mode or "add", color=req.color or "#0066ff")
                meta = store_b64("image", ".png", real, rid)
                return {"image": real, "elapsed": round(time.time() - t0, 2),
                        "request_id": rid, "engine": "onnx-inpaint",
                        "outputs": [meta] if meta else []}
        except Exception as e:
            logger.warning(f"onnx inpaint failed: {str(e)[:200]}")
        try:
            real = try_real_inpaint(req.image, req.mask, req.prompt, model_id,
                                    req.strength, req.steps)
        except ValueError as e:
            return JSONResponse(status_code=400, content={"error": str(e)[:200]})
        except Exception as e:
            logger.warning(f"real inpaint failed: {str(e)[:160]}")
            real = None
        if real:
            meta = store_b64("image", ".png", real, rid)
            return {"image": real, "elapsed": round(time.time() - t0, 2),
                    "request_id": rid, "engine": "diffusion",
                    "outputs": [meta] if meta else []}
    return JSONResponse(status_code=503, content={
        "error": "will not load",
        "detail": "inpaint engine unavailable; no image produced"})


MAX_OUTPAINT_SIDE = 2048
MAX_OUTPAINT_PIXELS = 4_000_000


def _edge_pad_image(img, left: int, right: int, top: int, bottom: int):
    """Pad with replicated edge pixels so the model has real context to extend."""
    from PIL import Image

    arr = np.asarray(img.convert("RGB"))
    padded = np.pad(arr, ((top, bottom), (left, right), (0, 0)), mode="edge")
    return Image.fromarray(padded, "RGB")


def _border_mask(width: int, height: int, left: int, right: int,
                 top: int, bottom: int):
    from PIL import Image

    m = np.zeros((height, width), dtype=np.uint8)
    if left:
        m[:, :left] = 255
    if right:
        m[:, width - right:] = 255
    if top:
        m[:top, :] = 255
    if bottom:
        m[height - bottom:, :] = 255
    return Image.fromarray(m, "L")


@app.post("/v1/images/outpaint")
def outpaint(req: OutpaintRequest):
    """Expand the canvas and let the inpaint model paint the new border."""
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    model_id = _resolve_image_model(req.model)
    try:
        _manager.ensure("image", model_id)
    except ModelLoadingError as e:
        return _raise_loading(e)
    try:
        import numpy as np  # noqa: F401
        from unified.media.lcm_onnx_numpy import (
            b64_image_to_pil,
            find_lcm_dir,
            inpaint_b64,
            pil_to_b64,
        )
    except Exception as e:
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": f"outpaint engine unavailable: {str(e)[:160]}"})
    d = find_lcm_dir()
    if d is None:
        return JSONResponse(status_code=503, content={
            "error": "will not load",
            "detail": "LCM ONNX pipeline not found; install LCM_Dreamshaper_ONNX"})

    try:
        src = b64_image_to_pil(req.image).convert("RGB")
    except Exception as e:
        return JSONResponse(status_code=400, content={"error": f"bad image b64: {str(e)[:120]}"})

    w, h = src.size
    short = min(w, h)
    left = int(req.left or 0)
    right = int(req.right or 0)
    top = int(req.top or 0)
    bottom = int(req.bottom or 0)
    if req.margin and req.margin > 0:
        m = round(short * float(req.margin))
        left = left or m
        right = right or m
        top = top or m
        bottom = bottom or m
    if min(left, right, top, bottom) < 0:
        return JSONResponse(status_code=400, content={"error": "negative margin"})
    if not any((left, right, top, bottom)):
        return JSONResponse(status_code=400, content={
            "error": "nothing to expand: pass left/right/top/bottom pixels or margin"})
    new_w, new_h = w + left + right, h + top + bottom
    if new_w > MAX_OUTPAINT_SIDE or new_h > MAX_OUTPAINT_SIDE:
        return JSONResponse(status_code=400, content={
            "error": f"result too large: {new_w}x{new_h} (max side {MAX_OUTPAINT_SIDE})"})
    if new_w * new_h > MAX_OUTPAINT_PIXELS:
        return JSONResponse(status_code=400, content={
            "error": f"result too large: {new_w}x{new_h} (max {MAX_OUTPAINT_PIXELS} pixels)"})

    t0 = time.time()
    _release_sd_best_effort()
    padded = _edge_pad_image(src, left, right, top, bottom)
    mask = _border_mask(new_w, new_h, left, right, top, bottom)
    size = max(256, min(512, max(new_w, new_h)))
    try:
        out_b64 = inpaint_b64(d, pil_to_b64(padded), pil_to_b64(mask),
                              req.prompt, negative_prompt=req.negative_prompt,
                              guidance=float(req.guidance or 1.0),
                              strength=float(req.strength or 0.99),
                              size=int(size), steps=int(req.steps or 6),
                              mode="add")
    except Exception as e:
        logger.warning(f"outpaint failed: {str(e)[:200]}")
        return JSONResponse(status_code=500, content={"error": f"outpaint failed: {str(e)[:200]}"})
    meta = store_b64("image", ".png", out_b64, rid)
    return {"image": out_b64, "elapsed": round(time.time() - t0, 2),
            "outputs": [meta] if meta else [],
            "request_id": rid, "engine": "onnx-outpaint",
            "input_size": [w, h], "output_size": [new_w, new_h],
            "margins": {"left": left, "right": right, "top": top, "bottom": bottom}}


def _shrink_b64(image_b64: str, max_side: int) -> str:
    """Downscale a base64 image so its longest side is at most max_side."""
    import base64
    import io as _io

    from PIL import Image

    try:
        raw = base64.b64decode(image_b64)
        img = Image.open(_io.BytesIO(raw))
    except Exception:
        return image_b64  # let harmonize_b64 report the bad payload
    if max(img.size) <= max_side:
        return image_b64
    img.thumbnail((max_side, max_side))
    buf = _io.BytesIO()
    img.save(buf, format="PNG")
    return base64.b64encode(buf.getvalue()).decode()


@app.post("/v1/images/harmonize")
def harmonize(req: HarmonizeRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    # CPU-only (NumPy) operation: no image model is loaded or gated.
    t0 = time.time()
    # body_mask is the region to harmonize; seam_mask is the alpha edge band.
    # The CPU path blends a single mask, so prefer the body and fall back to
    # the legacy single `mask` or the seam band when that is all we got.
    mask = req.body_mask or req.mask or req.seam_mask or ""
    try:
        from unified.media.lcm_onnx_numpy import harmonize_b64
        image_b64 = req.image
        if req.max_side and req.max_side > 0:
            image_b64 = _shrink_b64(image_b64, int(req.max_side))
        out = harmonize_b64(image_b64, mask, color_match=bool(req.color_match),
                            seam_fix=bool(req.seam_fix), strength=req.strength)
        return {"image": out, "elapsed": round(time.time() - t0, 2),
                "request_id": rid, "engine": "cpu-harmonize"}
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except Exception as e:
        logger.warning(f"harmonize failed: {str(e)[:200]}")
        return JSONResponse(status_code=503, content={
            "error": "will not load",
            "detail": f"harmonize failed: {str(e)[:200]}"})


@app.post("/v1/images/upscale")
def upscale(req: UpscaleRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    model_id = (req.model or "RealESRGAN_x4v3").strip()
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    try:
        _manager.ensure("upscale", model_id)
    except ModelLoadingError as e:
        return _raise_loading(e)
    _release_sd_best_effort()
    try:
        out = upscale_image_b64(req.image, req.scale, model_id,
                                prompt=req.prompt or "",
                                strength=req.strength, seed=req.seed)
    except RuntimeError as e:
        # Z-Image not installed or no CUDA device: honest 503, never fake output.
        hint = ("Run: python download_models.py z-image-turbo"
                if model_id.lower() in ("zimage", "zimage-turbo", "z-image-turbo")
                else "Run: python download_models.py swinir-realsr-x4-upscale")
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": str(e)[:300], "hint": hint})
    except ValueError as e:
        msg = str(e)
        if "exceeds cap" in msg:
            return JSONResponse(status_code=400, content={"error": "canvas too large",
                                                         "detail": msg})
        return JSONResponse(status_code=400, content={"error": msg})
    out["request_id"] = rid
    meta = store_b64("image", ".png", out.get("image", ""), rid)
    out["outputs"] = [meta] if meta else []
    return out


# --- media routes moved to unified.media.media_routes ---
@app.get("/v1/models/catalog")
def models_catalog():
    """Catalog of installable models + state (installed/downloading/…)."""
    try:
        return {
            "models": _mm.catalog(),
            "kinds": [
                {"id": k, "label": v} for k, v in _mm.KIND_LABELS.items()
            ],
        }
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@app.get("/v1/models/transports")
def models_transports(largest_file_bytes: int | None = None):
    """Which download transports work here (HTTP/Xet) and why not."""
    from unified.models.download_transport import transport_capabilities
    return transport_capabilities(largest_file_bytes=largest_file_bytes)


@app.post("/v1/models/preflight")
def models_preflight(req: InstallRequest):
    """Check transport + disk before a download writes anything."""
    try:
        return _mm.preflight_model(req.id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})


@app.post("/v1/models/install")
def models_install(req: InstallRequest):
    try:
        return _mm.start_install(req.id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})
    except _mm.InsufficientDiskError as e:
        return JSONResponse(status_code=409, content={
            "error": str(e), "required_gb": e.required_gb,
            "free_gb": e.free_gb})
    except _mm.DownloadTransportError as e:
        return JSONResponse(status_code=409, content={"error": str(e)})


@app.post("/v1/models/uninstall")
def models_uninstall(req: InstallRequest):
    try:
        return _mm.uninstall(req.id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@app.get("/v1/models/progress/{model_id}")
def models_progress(model_id: str):
    """Same shape as Android /v1/models/progress/{id}."""
    try:
        return _mm.progress(model_id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})


@app.post("/v1/models/warm")
async def models_warm(req: WarmRequest):
    """Load a heavy model ahead of the first request (currently OCR/VLM).

    Returns 200 when the weights are already resident, 202 when a load was
    started. Poll `GET /v1/models/warm/{model}` for the outcome instead of
    waiting several minutes on a cold `/v1/images/ocr` call.
    """
    from unified.media import ocr_engine as _ocr
    requested = (req.model or "auto").strip()
    if requested.lower() != "auto" and requested not in _ocr.OCR_SPECS:
        return JSONResponse(status_code=400, content={
            "error": "unknown model", "model": requested,
            "supported": sorted(_ocr.OCR_SPECS)})
    model_id = _ocr.resolve_ocr_model(requested)

    if _ocr.ocr_ready(model_id):
        return {"model": model_id, "kind": "ocr", "state": "ready"}

    with _warm_lock:
        entry = _warm_state.get(model_id) or {}
        if entry.get("state") == "loading":
            return JSONResponse(status_code=202, content={
                "model": model_id, "kind": "ocr", "state": "loading"})
        _warm_state[model_id] = {"model": model_id, "kind": "ocr",
                                 "state": "loading", "error": "",
                                 "started": time.time()}

    asyncio.create_task(warm_ocr_in_background(model_id))
    return JSONResponse(status_code=202, content={
        "model": model_id, "kind": "ocr", "state": "loading",
        "poll": f"/v1/models/warm/{model_id}"})


async def warm_ocr_in_background(model_id: str) -> None:
    """Load the model off the event loop and record the outcome for pollers."""
    ok, err = await asyncio.to_thread(_warm_ocr_model, model_id)
    with _warm_lock:
        _warm_state[model_id] = {
            "model": model_id, "kind": "ocr",
            "state": "ready" if ok else "error",
            "error": "" if ok else err,
            "started": _warm_state.get(model_id, {}).get("started", time.time()),
        }


def _warm_ocr_model(model_id: str) -> tuple[bool, str]:
    from unified.media.ocr_engine import acquire_ocr_engine

    try:
        eng = acquire_ocr_engine(model_id)
        ok = bool(eng.init())
        return ok, "" if ok else (getattr(eng, "last_error", "") or "model failed to load")
    except Exception as e:
        logger.warning("warm-up failed for %s: %s", model_id, e)
        return False, str(e)[:300]


@app.get("/v1/models/resident")
def models_resident():
    """What is loaded right now. Mirrors the Rust server's payload so the WebUI
    can poll one endpoint on either server (it used to 404 here)."""
    resident = []
    try:
        from unified.media.ocr_engine import ocr_idle_seconds, ocr_resident
        idle = ocr_idle_seconds()
        for model_id in ocr_resident():
            resident.append({"id": model_id, "model": model_id, "idle_secs": idle})
    except Exception as e:  # never fail the endpoint for an optional engine
        logger.warning("resident model check failed: %s", e)
    loaded = bool(resident)
    return {
        "loaded": loaded,
        "resident": resident,
        "note": ("A model is resident and ready; it unloads after the idle timeout."
                 if loaded else "No model is loaded. The next job loads one on demand."),
    }


@app.get("/v1/models/warm")
def models_warm_list():
    with _warm_lock:
        return {"models": [_warm_payload(m) for m in _warm_state]}


@app.get("/v1/models/warm/{model_id}")
def models_warm_status(model_id: str):
    # Warm-up stores state under the resolved id, so poll with "auto" (or any
    # alias) must resolve the same way before looking it up.
    try:
        from unified.media import ocr_engine as _ocr
        resolved = _ocr.resolve_ocr_model(model_id)
    except Exception:
        resolved = model_id
    key = model_id if model_id in _warm_state else resolved
    with _warm_lock:
        if key not in _warm_state:
            return JSONResponse(status_code=404, content={
                "error": "model was never warmed", "model": model_id,
                "resolved": resolved})
        return _warm_payload(key)


def _warm_payload(model_id: str) -> dict:
    """Live warm state: 'ready' that the idle unloader dropped reads 'unloaded'."""
    entry = dict(_warm_state.get(model_id) or {"model": model_id, "state": "unknown"})
    if entry.get("state") == "ready":
        try:
            from unified.media.ocr_engine import ocr_ready
            if not ocr_ready(model_id):
                entry["state"] = "unloaded"
        except Exception as e:
            logger.warning("OCR readiness check failed: %s", e)
    return entry


@app.get("/v1/models/status/{model_id}")
def models_status(model_id: str):
    try:
        return _mm.status(model_id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})


@app.post("/v1/models/verify/{model_id}")
def models_verify(model_id: str):
    try:
        return _mm.verify(model_id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})


@app.post("/v1/models/cancel")
def models_cancel(req: InstallRequest):
    try:
        return _mm.cancel(req.id)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})




@app.get("/v1/settings")
def settings_info(request: Request):
    """Runtime info for the WebUI Settings tab (read-only, no secrets)."""
    import shutil as _sh
    torch_ok = False
    cuda = False
    hardware_summary = {}
    try:
        import torch
        torch_ok = True
        cuda = torch.cuda.is_available()
    except Exception as exc:
        suppressed(logger, "settings_info", exc)
    try:
        from unified.runtime.hardware import summary as _hardware_summary
        hardware_summary = _hardware_summary()
    except Exception:
        hardware_summary = {}
    onnx_ok = False
    try:
        import onnxruntime  # noqa: F401
        onnx_ok = True
    except Exception as exc:
        suppressed(logger, "settings_info", exc)
    whisper_ok = False
    try:
        import faster_whisper  # noqa: F401
        whisper_ok = True
    except Exception as exc:
        suppressed(logger, "settings_info", exc)
    return {
        "version": "unified-0.1.0",
        # The port the request actually arrived on, not a hardcoded default.
        "port": request.url.port or 8101,
        "whisper_url": WHISPER_SERVICE_URL,
        "whisper_mode": "local (faster-whisper)" if whisper_ok else "remote",
        "models_dir": str(HERE / "models"),
        "output_dir": str(HERE / "output"),
        "default_image_model": _image_registry().get("default_image_model", ""),
        "audio_models": list(ALLOWED_WHISPER),
        "engines": {
            "torch": torch_ok,
            "cuda": cuda,
            "onnxruntime": onnx_ok,
            "whisper_native": whisper_ok,
            "ffmpeg": _sh.which("ffmpeg") or "",
            "ffprobe": _sh.which("ffprobe") or "",
            "ytdlp": _sh.which("yt-dlp") or "",
        },
        "hardware": hardware_summary,
    }




# ---------- model finder / custom models ----------

from unified.models import model_finder as _mf
class AddModelRequest(BaseModel):
    repo_id: str = ""
    name: str = ""
    url: str = ""
    kind: str = "custom"


class DeleteModelRequest(BaseModel):
    name: str = ""


@app.get("/v1/models/find")
def models_find(q: str = "", limit: int = 20, task: str = ""):
    try:
        return _mf.search_hf(q, limit=limit, filter_task=task)
    except RuntimeError as e:
        return JSONResponse(status_code=502, content={"error": str(e)[:300]})


@app.get("/v1/models/custom")
def models_custom():
    res = _mf.custom_models()
    for m in res["models"]:
        m.update(_mf.add_state(m["name"]))
    return res


@app.post("/v1/models/add")
def models_add(req: AddModelRequest):
    try:
        if req.url.strip():
            return _mf.start_add_url(req.url, req.name, req.kind)
        return _mf.start_add(req.repo_id, req.name)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})


@app.get("/v1/models/add/status/{name}")
def models_add_status(name: str):
    return {"name": name, **_mf.add_state(name)}


@app.post("/v1/models/delete")
def models_delete(req: DeleteModelRequest):
    try:
        return _mf.delete_custom(req.name)
    except KeyError as e:
        return JSONResponse(status_code=404, content={"error": str(e).strip("'")})
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


from unified.media.media_routes import (
    ALLOWED_WHISPER,
    realtime_ws_connections,
    store_b64,
    transcribe_with_whisper,
    whisper_resident,
)
from unified.media.media_routes import router as media_router
from unified.media.blender_routes import router as blender_router
from unified.runtime.server_context import ServerContext
from unified.media import media_routes
app.routes.extend(media_router.routes)
app.routes.extend(blender_router.routes)
media_routes.configure(ServerContext(
    output_dir=lambda: OUTPUT_DIR,
    manager=_manager,
    engines_disabled=_engines_disabled,
    raise_loading=_raise_loading,
    release_sd=_release_sd_best_effort,
    release_vlm=_release_vlm_best_effort,
    resolve_image_model=_resolve_image_model,
    try_real_generation=_try_real_generation,
    whisper_service_url=WHISPER_SERVICE_URL,
    task_scheduler=lambda: _task_scheduler,
))


def _load_local_settings():
    """Apply settings.local.json (HF token, LLM provider) before any request."""
    try:
        from unified.http import secrets
        secrets.load_and_apply()
        if secrets.hf_token():
            logger.info("HF token loaded from settings (value redacted)")
    except Exception as e:
        logger.warning("Could not load settings.local.json: %s", e)


if __name__ == "__main__":
    from unified import temp_area
    temp_area.install()
    import uvicorn
    uvicorn.run("unified_server:app", host=os.getenv("HOST", "127.0.0.1"), port=int(os.getenv("PORT", "8101")), workers=1)

