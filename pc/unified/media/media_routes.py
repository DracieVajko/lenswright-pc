"""Media routes: video upscale, ffmpeg helpers, outputs, probe.

Extracted from unified_server.py to keep the composition root readable.
"""
from __future__ import annotations


import asyncio
import base64
from dataclasses import dataclass
import json
import logging
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import uuid

import numpy as np
from .. import runtime_paths

logger = logging.getLogger(__name__)
from pathlib import Path
from unified.audio.audio_splitter import get_audio_duration

from fastapi import APIRouter, File, Form, UploadFile, WebSocket, WebSocketDisconnect
from fastapi.responses import FileResponse, HTMLResponse, JSONResponse, PlainTextResponse, Response
from pydantic import BaseModel, Field


class ColorizeRequest(BaseModel):
    image: str = ""
    model: str | None = "deoldify-artistic"
    request_id: str | None = ""


class RestoreRequest(BaseModel):
    image: str = ""
    prompt: str | None = "restore and colorize this old photo, remove damage, enhance clarity, natural daylight colors, preserve original faces and clothing"
    strength: float = 0.5
    steps: int = 20
    guidance: float = 7.5
    image_guidance: float = 1.5
    request_id: str | None = ""


class FaceRestoreRequest(BaseModel):
    image: str = ""
    request_id: str | None = ""


class SwinIRRequest(BaseModel):
    image: str = ""
    request_id: str | None = ""


class CaptionRequest(BaseModel):
    image: str = ""
    prompt: str | None = "Describe the image in detail."
    max_tokens: int = 256
    model: str | None = ""
    request_id: str | None = ""

from unified.audio.audio_codec import normalize_format
from unified.models import diffusion_engine
from unified.runtime.server_context import ServerContext
from unified.error_log import suppressed
from unified.media.ffmpeg_tools import (
    compress_video,
    convert_audio,
    convert_image,
    convert_video,
    extract_audio,
    get_media_info,
    get_presets,
    trim_media,
)
from unified.models.resident_model import ModelLoadingError
from unified.llm.action_extractor import ActionExtractor
from unified.llm.ai_client import get_ai_client
from unified.llm.action_handlers import route_actions
from unified.audio.asr import resolve_engine
from unified.audio.audio_proxy import transcribe_via_service
from unified.audio.transcription_utils import format_transcription
from unified.media.upscale import upscale_image_b64
from unified.media.vlm import MODEL_ID as VLM_ID
from unified.media.vlm import EngineMissing, caption_image_b64

router = APIRouter()
HERE = Path(__file__).resolve().parent.parent.parent
_P = Path

# _us is defined below; router must exist before route decorators.
ALLOWED_WHISPER = ("tiny", "base", "small", "medium", "turbo", "large",
                   "ivrit-whisper-turbo")

_ctx: ServerContext | None = None


def configure(ctx: ServerContext) -> None:
    """Hand the routes the server services they need (called once at startup)."""
    global _ctx
    _ctx = ctx


def _context() -> ServerContext:
    if _ctx is None:
        raise RuntimeError("media routes used before configure()")
    return _ctx


def _task_scheduler():
    """The one scheduler started by the server lifespan, not a per-request copy."""
    return _context().task_scheduler()

def _output_path(rel: str) -> Path:
    """Resolve a client-supplied output path, refusing anything outside output/."""
    if not rel:
        raise ValueError("empty output path")
    if len(rel.encode("utf-8")) > MAX_OUTPUT_REL_BYTES:
        raise ValueError("output path too long")
    segments = rel.replace("\\", "/").split("/")
    if any(len(seg.encode("utf-8")) > MAX_OUTPUT_SEGMENT_BYTES
           for seg in segments):
        raise ValueError("output path component too long")
    if any(seg in ("", ".", "..") for seg in segments):
        raise ValueError("invalid output path")
    root = _context().output_dir().resolve()
    try:
        target = (root / rel).resolve()
    except OSError as e:
        raise ValueError(f"invalid output path: {e}") from e
    if root not in target.parents and target != root:
        raise ValueError("path outside output/")
    return target



output_path = _output_path


def _rate_to_float(value: str) -> float:
    try:
        if "/" in value:
            num, den = value.split("/", 1)
            return float(num) / float(den or 1)
        return float(value)
    except (TypeError, ValueError, ZeroDivisionError):
        return 0.0


VIDEO_MAX_FRAMES_DEFAULT = 900
VIDEO_MAX_FRAMES = {"z-image-turbo": 24, "zimage": 24, "z-image": 24,
                    "zimage-turbo": 24}

async def _run_process(cmd: list[str], **kwargs):
    """Run a blocking subprocess off the event loop."""
    return await asyncio.to_thread(subprocess.run, cmd, **kwargs)


def _probe_video(path: Path) -> dict:
    proc = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0",
         "-show_entries", "stream=avg_frame_rate,width,height",
         "-show_entries", "format=duration", "-of", "json", str(path)],
        capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError((proc.stderr or "ffprobe failed")[:300])
    data = json.loads(proc.stdout or "{}")
    streams = data.get("streams") or [{}]
    fmt = data.get("format") or {}
    return {
        "fps": _rate_to_float(streams[0].get("avg_frame_rate", "")),
        "width": int(streams[0].get("width") or 0),
        "height": int(streams[0].get("height") or 0),
        "duration": float(fmt.get("duration") or 0),
    }


@router.post("/v1/videos/upscale")
async def video_upscale(
    file: UploadFile = File(default=None),
    scale: int = Form(default=2),
    model: str = Form(default="RealESRGAN_x4v3"),
    method: str = Form(default="auto"),
    fps: float = Form(default=0.0),
    prompt: str = Form(default=""),
    strength: float = Form(default=0.33),
):
    """Upscale a video by extracting frames, upscaling each, and remuxing audio.

    Model choice matters: Real-ESRGAN/SwinIR take well under a second per
    frame; Z-Image is a diffusion refine at tens of seconds per frame, so it is
    capped at 24 frames (about 1 s at 24 fps). Longer clips should use the
    deterministic engines or be split first.
    """
    rid = f"vid-{uuid.uuid4().hex[:8]}"
    if file is None:
        return JSONResponse(status_code=400, content={"error": "missing file"})
    if scale not in (2, 3, 4):
        return JSONResponse(status_code=400,
                            content={"error": f"scale must be 2/3/4, got {scale}"})
    from unified.media.upscale import ESRGAN_MODELS, SWINIR_MODELS, ZIMAGE_MODELS
    allowed_models = ESRGAN_MODELS | SWINIR_MODELS | ZIMAGE_MODELS
    if (model or "").strip().lower() not in allowed_models:
        return JSONResponse(status_code=400, content={
            "error": f"unknown upscale model '{model}'",
            "detail": "expected RealESRGAN_x4v3, swinir-realsr-x4 or z-image-turbo"})
    raw = await file.read()
    if not raw:
        return JSONResponse(status_code=400, content={"error": "empty file"})
    if shutil.which("ffmpeg") is None or shutil.which("ffprobe") is None:
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": "ffmpeg/ffprobe not on PATH"})

    suffix = Path(file.filename or "video.mp4").suffix or ".mp4"
    tmpdir = Path(tempfile.mkdtemp(prefix="lenswright_video_"))
    t0 = time.time()
    try:
        src = tmpdir / f"input{suffix}"
        src.write_bytes(raw)

        # Try vendor-specific GPU upscaler first (NVIDIA RTX VSR, AMD FSR, Intel AI SR)
        vendor_method = (method or "auto").strip().lower()
        if vendor_method in ("auto", "vendor"):
            try:
                from unified.media.vendor_upscale import get_best_upscaler, build_upscale_ffmpeg_cmd
                best = get_best_upscaler()
                if best not in ("realesrgan", "bicubic"):
                    logger.info("video %s: trying vendor upscaler %s (scale=%d)", rid, best, scale)
                    cmd = build_upscale_ffmpeg_cmd(str(src), str(tmpdir / "out_vendor.mp4"), scale, best)
                    if cmd is not None:
                        vendor_out = tmpdir / "out_vendor.mp4"
                        proc = await _run_process(cmd, capture_output=True, text=True,
                                                  timeout=600)
                        if proc.returncode == 0 and vendor_out.exists() and vendor_out.stat().st_size > 1000:
                            meta = _store_output("video", ".mp4", await asyncio.to_thread(vendor_out.read_bytes), rid)
                            logger.info("video %s: vendor upscale (%s) succeeded", rid, best)
                            shutil.rmtree(tmpdir, ignore_errors=True)
                            return {
                                "request_id": rid,
                                "frames": 0,
                                "fps": 0.0,
                                "scale": scale,
                                "model": best,
                                "engine": best,
                                "elapsed": round(time.time() - t0, 1),
                                "outputs": [meta] if meta else [],
                                "url": meta.get("url", ""),
                                "method": "vendor",
                            }
                        else:
                            logger.warning("video %s: vendor upscale failed: %s", rid, (proc.stderr or "")[:200])
            except Exception as e:
                logger.warning("video %s: vendor upscale error: %s", rid, str(e)[:200])

        try:
            info = await asyncio.to_thread(_probe_video, src)
        except Exception as e:
            return JSONResponse(status_code=400, content={
                "error": "invalid or unsupported video",
                "detail": str(e)[:200]})
        proc_fps = float(fps) if fps and fps > 0 else min(info["fps"] or 24.0, 30.0)
        if proc_fps <= 0:
            return JSONResponse(status_code=400,
                                content={"error": "could not detect video fps"})
        frames_dir = tmpdir / "frames"
        frames_dir.mkdir()
        extract = await _run_process(
            ["ffmpeg", "-y", "-v", "error", "-i", str(src),
             "-vf", f"fps={proc_fps:.6g}", "-start_number", "0",
             str(frames_dir / "%06d.png")],
            capture_output=True, text=True)
        if extract.returncode != 0:
            return JSONResponse(status_code=400, content={
                "error": "invalid or unsupported video",
                "detail": (extract.stderr or "frame extraction failed")[:300]})
        frames = sorted(frames_dir.glob("*.png"))
        if not frames:
            return JSONResponse(status_code=400, content={"error": "no video frames"})

        cap = VIDEO_MAX_FRAMES.get(model.strip().lower(), VIDEO_MAX_FRAMES_DEFAULT)
        if len(frames) > cap:
            return JSONResponse(status_code=400, content={
                "error": "too many frames for this model",
                "detail": (f"{len(frames)} frames at {proc_fps:.3g} fps; "
                           f"{model} is capped at {cap}. Lower fps, trim the "
                           "clip, or use RealESRGAN/SwinIR."),
                "frames": len(frames), "max_frames": cap})

        _context().manager.ensure("upscale", model)
        _context().release_sd()
        engine = ""
        for idx, fp in enumerate(frames, 1):
            b64 = base64.b64encode(await asyncio.to_thread(fp.read_bytes)).decode()
            out = await asyncio.to_thread(
                upscale_image_b64, b64, scale, model, prompt, strength, 0)
            fp.write_bytes(base64.b64decode(out["image"]))
            engine = out.get("engine", engine)
            if idx % 10 == 0 or idx == len(frames):
                logger.info("video %s: %d/%d frames", rid, idx, len(frames))

        out_path = tmpdir / "out.mp4"
        mux = await _run_process(
            ["ffmpeg", "-y", "-v", "error",
             "-framerate", f"{proc_fps:.6g}",
             "-i", str(frames_dir / "%06d.png"),
             "-i", str(src),
             "-map", "0:v:0", "-map", "1:a:0?",
             "-c:v", "libx264", "-preset", "veryfast", "-crf", "18",
             "-pix_fmt", "yuv420p", "-c:a", "copy", "-shortest",
             str(out_path)],
            capture_output=True, text=True)
        if mux.returncode != 0:
            raise RuntimeError((mux.stderr or "remux failed")[:300])
        meta = _store_output("video", ".mp4", await asyncio.to_thread(out_path.read_bytes), rid)
        return {
            "request_id": rid,
            "frames": len(frames),
            "fps": round(proc_fps, 3),
            "scale": scale,
            "model": model,
            "engine": engine,
            "elapsed": round(time.time() - t0, 1),
            "outputs": [meta] if meta else [],
            "url": meta.get("url", ""),
            "method": "frame",
        }
    except ModelLoadingError as e:
        return _context().raise_loading(e)
    except Exception as e:
        logger.warning("video upscale failed: %s", str(e)[:200])
        return JSONResponse(status_code=500,
                            content={"error": str(e)[:300], "request_id": rid})
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)


@router.get("/v1/upscale/vendors")
def upscale_vendors():
    """Detect available GPU vendor upscalers (NVIDIA RTX VSR, AMD FSR, Intel AI SR)."""
    try:
        from unified.media.vendor_upscale import get_upscaler_info
        return get_upscaler_info()
    except Exception as e:
        return JSONResponse(status_code=500,
                            content={"error": str(e)[:200], "best": "realesrgan",
                                     "vendor": "unknown"})


@router.get("/v1/tasks")
def list_tasks():
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503, content={"error": "task scheduler not running"})
        return {"tasks": sched.list_tasks()}
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/v1/tasks")
def create_task(req: dict):
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503, content={"error": "task scheduler not running"})
        return sched.add_task(req)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.put("/v1/tasks/{task_id}")
def update_task(task_id: str, req: dict):
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503, content={"error": "task scheduler not running"})
        result = sched.update_task(task_id, req)
        if result is None:
            return JSONResponse(status_code=404, content={"error": f"task not found: {task_id}"})
        return result
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.delete("/v1/tasks/{task_id}")
def delete_task(task_id: str):
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503, content={"error": "task scheduler not running"})
        if not sched.delete_task(task_id):
            return JSONResponse(status_code=404, content={"error": f"task not found: {task_id}"})
        return {"id": task_id, "removed": True}
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/v1/tasks/{task_id}/run")
def run_task(task_id: str):
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503, content={"error": "task scheduler not running"})
        result = sched.run_now(task_id)
        if result is None:
            return JSONResponse(status_code=404, content={"error": f"task not found: {task_id}"})
        return result
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


# ---------- video analyze (transcript + on-screen OCR) ----------

MAX_VIDEO_UPLOAD_SIZE = 2 * 1024 * 1024 * 1024
_VIDEO_EXTS = {".mp4", ".mkv", ".mov", ".avi", ".webm", ".flv", ".wmv",
               ".mpeg", ".mpg", ".m4v", ".ts", ".3gp",
               ".wav", ".mp3", ".m4a", ".flac", ".ogg", ".opus", ".aac"}


def _video_executor():
    """One heavy video job at a time; ASR and OCR are CPU-bound."""
    global _VIDEO_POOL
    if _VIDEO_POOL is None:
        from concurrent.futures import ThreadPoolExecutor
        _VIDEO_POOL = ThreadPoolExecutor(max_workers=1,
                                         thread_name_prefix="video-analyze")
    return _VIDEO_POOL


_VIDEO_POOL = None


def _default_ocr_model() -> str:
    """Prefer PaddleOCR-VL 1.6 for SK+EN, else the first installed OCR model."""
    ordered = ("paddleocr-vl-1.6", "glm-ocr", "ovis-ocr2",
               "nemotron-ocr-0", "granite-docling-258m",
               "lightonocr-2-1b", "qwen3-vl-2b", "qianfan-ocr")
    models_dir = runtime_paths.models_dir()
    for model_id in ordered:
        d = models_dir / model_id
        try:
            if ((d / "config.json").is_file()
                    and ((d / "model.safetensors").is_file()
                         or (d / "model.safetensors.index.json").is_file()
                         or any(d.glob("*.safetensors")))):
                return model_id
        except OSError:
            continue
    return "paddleocr-vl-1.6"


def _video_progress_callback(rid: str):
    def progress(**fields):
        if not rid:
            return
        done = fields.pop("done", None)
        total = fields.pop("total", None)
        message = fields.pop("message", None)
        if fields:
            _job_patch(rid, **fields)
        if done is not None or total is not None or message is not None:
            _job_update(rid, done=done, total=total, message=message)
    return progress


def _video_transcribe_callback(rid: str):
    def transcribe_video_audio(audio_path: str, model: str, language,
                               job_id: str = ""):
        wanted = model or "turbo"
        _context().manager.ensure("audio", wanted)
        _context().manager.set_loading("audio", wanted, True)
        try:
            return _transcribe_chunked(
                Path(audio_path), wanted, language,
                rid=job_id or rid)
        finally:
            _context().manager.set_loading("audio", wanted, False)
    return transcribe_video_audio


def _video_ocr_callback():
    def ocr_video_frame(frame_path: Path, language: str, model: str,
                        max_new_tokens: int | None = None):
        from unified.media.ocr_engine import acquire_ocr_engine
        engine = acquire_ocr_engine(model or "auto")
        if not engine.is_installed():
            raise RuntimeError(f"OCR model not installed: {engine.model_id}")
        if not engine.init():
            raise RuntimeError(
                getattr(engine, "last_error", "") or
                f"OCR model failed to load: {engine.model_id}")
        text = engine.transcribe(
            str(frame_path), language=language or "auto", task="ocr",
            max_new_tokens=max_new_tokens)
        return text, engine.model_id
    return ocr_video_frame


def _video_release_asr():
    try:
        release_whisper_cache()
    finally:
        try:
            import gc
            gc.collect()
        except Exception:
            pass


def _video_release_ocr():
    try:
        from unified.media.ocr_engine import reset_ocr_engine
        reset_ocr_engine()
    finally:
        try:
            import gc
            gc.collect()
        except Exception:
            pass


def _run_video_job(rid: str, input_path: Path, source_name: str,
                   options: dict, transcript_segments: list[dict] | None = None):
    from unified.media import video_pipeline as vp
    opt = vp.parse_options(options)
    progress = _video_progress_callback(rid)
    return vp.analyze_video(
        input_path,
        _context().output_dir(),
        options=opt,
        transcribe_fn=_video_transcribe_callback(rid),
        ocr_fn=_video_ocr_callback(),
        release_asr=_video_release_asr,
        release_ocr=_video_release_ocr,
        progress=progress,
        cancel=(lambda: _job_cancelled(rid)) if rid else None,
        transcript_segments=transcript_segments,
        job_id=rid,
        source_name=source_name,
    )


def run_video_analyze_sync(video_path: str | Path, options: dict,
                           transcript_segments: list[dict] | None = None):
    """Run the pipeline on the shared single-slot queue (scheduled Tasks)."""
    fut = _video_executor().submit(
        _run_video_job, "", Path(video_path), Path(video_path).name,
        options, transcript_segments)
    return fut.result()


@router.post("/v1/video/analyze")
async def video_analyze(
    file: UploadFile = File(default=None),
    mode: str = Form(default="transcript+ocr"),
    order: str = Form(default="asr_first"),
    asr_model: str = Form(default=""),
    language: str = Form(default="sk"),
    ocr_model: str = Form(default=""),
    scene_threshold: float = Form(default=0.30),
    max_fps: float = Form(default=0.5),
    dedupe: bool = Form(default=True),
    ocr_min_chars: int = Form(default=3),
    ocr_max_side: int = Form(default=960),
    ocr_max_tokens: int = Form(default=512),
    dedupe_threshold: int = Form(default=6),
    output: str = Form(default=""),
    outputs: str = Form(default=""),
    transcript_file: UploadFile = File(default=None),
    request_id: str = Form(default=""),
):
    """Start a background video transcription + OCR job.

    Returns a task id immediately; poll `/v1/tasks/{id}` or `/v1/jobs/{id}`.
    """
    from unified.media import video_pipeline as vp

    if file is None:
        return JSONResponse(status_code=400,
                            content={"error": "missing file"})
    suffix = os.path.splitext(file.filename or "")[1].lower()
    if suffix and suffix not in _VIDEO_EXTS:
        return JSONResponse(status_code=415, content={
            "error": f"Unsupported format: {suffix}. Supported: "
                     + ", ".join(sorted(_VIDEO_EXTS))})
    raw = {
        "mode": mode,
        "order": order,
        "asr_model": asr_model or "turbo",
        "language": language,
        "ocr_model": ocr_model or _default_ocr_model(),
        "scene_threshold": scene_threshold,
        "max_fps": max_fps,
        "dedupe": dedupe,
        "ocr_min_chars": ocr_min_chars,
        "ocr_max_side": ocr_max_side,
        "ocr_max_tokens": ocr_max_tokens,
        "dedupe_threshold": dedupe_threshold,
        "outputs": outputs or output or list(vp.DEFAULT_OUTPUTS),
    }
    try:
        opt = vp.parse_options(raw)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})

    transcript_segments = None
    if transcript_file is not None:
        try:
            tbytes = await transcript_file.read()
            if len(tbytes) > 100 * 1024 * 1024:
                return JSONResponse(status_code=413,
                                    content={"error": "transcript file too large"})
            transcript_segments = vp.parse_transcript(
                tbytes, transcript_file.filename or "")
            if not transcript_segments:
                return JSONResponse(status_code=400, content={
                    "error": "could not parse transcript_file (JSON or SRT)"})
        except Exception as e:
            return JSONResponse(status_code=400, content={
                "error": f"invalid transcript_file: {str(e)[:200]}"})

    work_dir = Path(tempfile.mkdtemp(prefix="lenswright-video-upload-"))
    input_path = work_dir / f"input{suffix or '.mp4'}"
    size = 0
    try:
        with open(input_path, "wb") as out:
            while True:
                chunk = await file.read(1024 * 1024)
                if not chunk:
                    break
                size += len(chunk)
                if size > MAX_VIDEO_UPLOAD_SIZE:
                    out.close()
                    input_path.unlink(missing_ok=True)
                    shutil.rmtree(work_dir, ignore_errors=True)
                    return JSONResponse(status_code=413, content={
                        "error": "File too large",
                        "limit_mb": MAX_VIDEO_UPLOAD_SIZE // (1024 * 1024)})
                out.write(chunk)
    except Exception as e:
        shutil.rmtree(work_dir, ignore_errors=True)
        return JSONResponse(status_code=500, content={
            "error": f"upload failed: {str(e)[:200]}"})
    if size == 0:
        shutil.rmtree(work_dir, ignore_errors=True)
        return JSONResponse(status_code=400, content={"error": "Empty file uploaded"})

    rid = (request_id or "").strip() or f"vid-{uuid.uuid4().hex[:8]}"
    source_name = file.filename or input_path.name
    _job_start(rid, "video_analyze", 0.0, f"queued mode={opt.mode}")
    _job_patch(
        rid, state="queued", stage="queued", mode=opt.mode, order=opt.order,
        asr_model=opt.asr_model, ocr_model=opt.ocr_model,
        frames_done=0, frames_total=0, asr_done=False, outputs=[],
        queued_at=time.time(),
    )

    def worker():
        _job_patch(rid, state="running", stage="starting")
        try:
            res = _run_video_job(rid, input_path, source_name, raw,
                                 transcript_segments=transcript_segments)
            _job_patch(rid, result=res, outputs=res.get("outputs", []),
                       stage="done", asr_done=("speech_segments" in res),
                       frames_done=res.get("stats", {}).get("frames_kept", 0),
                       frames_total=res.get("stats", {}).get("frames_kept", 0),
                       elapsed=res.get("elapsed", 0))
            _job_update(rid, done=1, total=1, message="done")
            _job_finish(rid, "done")
        except (JobCancelled, vp.VideoCancelled):
            _job_finish(rid, "cancelled", "cancelled")
        except Exception as e:
            logger.exception("video analyze job %s failed: %s", rid, e)
            _job_finish(rid, "error", str(e)[:300])
        finally:
            shutil.rmtree(work_dir, ignore_errors=True)

    try:
        _video_executor().submit(worker)
    except Exception as e:
        shutil.rmtree(work_dir, ignore_errors=True)
        _job_finish(rid, "error", f"queue failed: {str(e)[:200]}")
        return JSONResponse(status_code=503, content={
            "error": "video queue unavailable", "detail": str(e)[:200]})
    return JSONResponse(status_code=202, content={
        "task_id": rid,
        "id": rid,
        "request_id": rid,
        "state": "queued",
        "mode": opt.mode,
        "order": opt.order,
        "status_url": f"/v1/tasks/{rid}",
        "job_url": f"/v1/jobs/{rid}",
    })


@router.get("/v1/tasks/{task_id}")
def get_task(task_id: str):
    with _JOBS_LOCK:
        job = _JOBS.get(task_id)
    if job and job.get("kind") == "video_analyze":
        return _job_snapshot(task_id)
    try:
        sched = _task_scheduler()
        if sched is None:
            return JSONResponse(status_code=503,
                                content={"error": "task scheduler not running"})
        task = sched.get_task(task_id)
        if task is None:
            return JSONResponse(status_code=404,
                                content={"error": f"task not found: {task_id}"})
        return task
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/v1/tasks/{task_id}/cancel")
def cancel_task(task_id: str):
    with _JOBS_LOCK:
        job = _JOBS.get(task_id)
        if job and job.get("kind") == "video_analyze":
            if job.get("state") not in ("running", "queued"):
                return {"id": task_id, "state": job.get("state"),
                        "cancelled": False}
            job["cancel"] = True
            return {"id": task_id, "state": "cancelling", "cancelled": True}
    return JSONResponse(status_code=404,
                        content={"error": f"video job not found: {task_id}"})


@router.post("/v1/images/colorize")
def colorize(req: ColorizeRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    try:
        from unified.media.colorize import colorize_b64
        out = colorize_b64(req.image, model_id=req.model or "deoldify-artistic")
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except (FileNotFoundError, RuntimeError) as e:
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": str(e)[:200],
            "hint": "Run: python download_models.py deoldify-artistic"})
    except Exception as e:
        logger.warning(f"colorize failed: {str(e)[:200]}")
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    out["request_id"] = rid
    meta = _store_b64("image", ".png", out.get("image", ""), rid)
    out["outputs"] = [meta] if meta else []
    return out


@router.post("/v1/images/restore")
async def restore(req: RestoreRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    # Restore uses img2img with a restoration prompt through any available SD model.
    _context().release_sd()
    _context().release_vlm()
    try:
        from unified.media.ocr_engine import reset_ocr_engine
        reset_ocr_engine()
    except Exception as exc:
        suppressed(logger, "restore", exc)
    prompt = req.prompt or (
        "restore this old damaged photo, remove scratches, stains and fading, "
        "keep the original faces, clothing and composition, natural colors, "
        "sharp real detail")
    engine_pref = (os.environ.get("LENSWRIGHT_RESTORE_ENGINE") or "").strip().lower()

    # Z-Image Turbo keeps the source composition better than SDXL img2img on
    # old prints, so it is the preferred engine when installed. `strength` is
    # kept low: this is a repair, not a redraw.
    zimage_first = engine_pref != "sd"
    if zimage_first:
        try:
            from unified.media.zimage import is_installed as zimage_installed
            from unified.media.zimage import refine_b64 as zimage_refine
            if zimage_installed():
                t0 = time.time()
                # Turbo is distilled for 8-9 steps; more only adds time.
                z_steps = min(max(int(req.steps or 9), 4), 12)
                out = zimage_refine(req.image, prompt=prompt,
                                    strength=min(max(float(req.strength or 0.45), 0.05), 0.6),
                                    steps=z_steps)
                b64 = out.get("image", "")
                if b64:
                    meta = _store_b64("image", ".png", b64, rid)
                    return {"image": b64, "elapsed": round(time.time() - t0, 1),
                            "engine": "zimage-turbo", "request_id": rid,
                            "outputs": [meta] if meta else []}
                logger.warning("zimage restore returned no image; falling back to SD")
        except Exception as e:
            logger.warning("zimage restore failed (%s); falling back to SD", str(e)[:200])

    try:
        import diffusion_server as ds
        ds.set_disable_safety_checker(True)
        _context().release_sd()
        _context().release_vlm()
        # SD fallback: SDXL photorealistic (Juggernaut) preserves faces better
        # than SD 1.5. Override with LENSWRIGHT_RESTORE_MODEL.
        restore_model = (os.environ.get("LENSWRIGHT_RESTORE_MODEL") or "JuggernautXL_v9").strip()
        reg = await asyncio.to_thread(diffusion_engine.registry)
        if restore_model not in reg or reg[restore_model].get("missing"):
            restore_model = "DreamShaper_8"
        if restore_model not in reg or reg[restore_model].get("missing"):
            # Neither engine is installed: honest 503, not a 500.
            return JSONResponse(status_code=503, content={
                "error": "will not load",
                "detail": "no restoration engine installed "
                          "(Z-Image Turbo FP8 or an SD/SDXL checkpoint)",
                "hint": "Run: python download_models.py z-image-turbo-fp8 "
                        "or --preset sd15",
            })
        await asyncio.to_thread(diffusion_engine.load, restore_model, 768*768)
        raw = base64.b64decode(req.image)
        edit_size = "768x768" if restore_model != "DreamShaper_8" else "512x512"
        # A low strength keeps the subject/composition; 0.5 redrew the scene.
        sd_strength = min(float(req.strength or 0.28), 0.35)
        out = await diffusion_engine.edit(
            restore_model, prompt, raw, edit_size, "medium", sd_strength,
            request_id=rid)
        b64 = (out.get("data") or [{}])[0].get("b64_json", "")
        if not b64:
            raise RuntimeError(out.get("error", "restore produced no image"))
        return {"image": b64, "elapsed": 0, "engine": out.get("engine", "diffusers"),
                "request_id": rid, "outputs": out.get("outputs", [])}
    except Exception as e:
        logger.warning(f"restore failed: {str(e)[:200]}")
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/v1/images/face-restore")
def face_restore(req: FaceRestoreRequest):
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    # GFPGAN v1.4 was removed: the ONNX export produced an invalid (pink/orb)
    # image on every test input. Use /v1/images/restore (Juggernaut img2img)
    # or /v1/images/colorize instead of a face-only model that does not work.
    return JSONResponse(status_code=503, content={
        "error": "will not load",
        "detail": "GFPGAN v1.4 was removed after producing invalid output.",
        "hint": "Use POST /v1/images/restore (restoration) or /v1/images/colorize."})


class SecretsRequest(BaseModel):
    hf_token: str | None = None
    llm: dict | None = None


@router.get("/v1/settings/secrets")
def get_secrets():
    from unified.http import secrets
    return secrets.public_view()


@router.put("/v1/settings/secrets")
def put_secrets(req: SecretsRequest):
    from unified.http import secrets
    payload = {}
    if req.hf_token is not None:
        payload["hf_token"] = req.hf_token
    if req.llm is not None:
        payload["llm"] = req.llm
    return secrets.save(payload)


@router.post("/v1/settings/secrets/test/hf")
def test_hf():
    from unified.http import secrets
    return secrets.test_hf_token()


@router.post("/v1/settings/secrets/test/llm")
def test_llm():
    from unified.http import secrets
    return secrets.test_llm()


@router.get("/v1/update/check")
def check_update():
    from unified.runtime.update_checker import check_update as _check
    return _check()

@router.post("/v1/update/apply")
def apply_update():
    from unified.runtime.update_checker import apply_update as _apply
    return _apply()

@router.post("/v1/images/restore-upscale")
def restore_upscale(req: SwinIRRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    try:
        from unified.media.swinir import upscale_b64
        out = upscale_b64(req.image)
    except RuntimeError as e:
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": str(e)[:200],
            "hint": "Run: python download_models.py swinir-realsr-x4"})
    except Exception as e:
        logger.warning(f"restore-upscale failed: {str(e)[:200]}")
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    out["request_id"] = rid
    meta = _store_b64("image", ".png", out.get("image", ""), rid)
    out["outputs"] = [meta] if meta else []
    return out


# ---------- vision (V2) ----------

@router.post("/v1/images/caption")
def caption(req: CaptionRequest):
    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    if _context().engines_disabled():
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": "engines disabled by UNIFIED_NO_ENGINE"})
    if not req.image:
        return JSONResponse(status_code=400, content={"error": "missing image b64"})
    try:
        _context().manager.ensure("vlm", VLM_ID)
    except ModelLoadingError as e:
        return _context().raise_loading(e)
    _context().release_sd()
    try:
        out = caption_image_b64(req.image, req.prompt or "Describe the image in detail.",
                                req.max_tokens or 256)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except EngineMissing as e:
        return JSONResponse(status_code=503,
                            content={"error": "will not load", "detail": str(e)[:200]})
    out["request_id"] = rid
    try:
        meta = _store_output("text", ".txt", str(out.get("text", "")).encode("utf-8"), rid)
        out["outputs"] = [meta]
    except Exception:
        out["outputs"] = []
    return out


def _chat_vision_parts(messages):
    """Extract (text, image_b64) from the last user message in OpenAI messages."""
    text, image = "", ""
    items = messages if isinstance(messages, list) else []
    for m in reversed(items):
        if not isinstance(m, dict) or m.get("role") != "user":
            continue
        c = m.get("content", "")
        if isinstance(c, str):
            if c.strip():
                text = c
                break
        elif isinstance(c, list):
            for part in c:
                if not isinstance(part, dict):
                    continue
                if part.get("type") == "text" and not text:
                    text = part.get("text", "")
                elif part.get("type") == "image_url" and not image:
                    u = (part.get("image_url") or {}).get("url", "")
                    if u.startswith("data:image/") and ";base64," in u:
                        image = u.split(";base64,", 1)[1]
            if text or image:
                break
    return text, image


@router.post("/v1/chat/completions")
def chat_completions(body: dict):
    model = (body.get("model") or VLM_ID) if isinstance(body, dict) else VLM_ID
    messages = body.get("messages", []) if isinstance(body, dict) else []
    max_tokens = body.get("max_tokens", 256) if isinstance(body, dict) else 256
    if _context().engines_disabled():
        return JSONResponse(status_code=503, content={
            "error": "will not load", "detail": "engines disabled by UNIFIED_NO_ENGINE"})
    text, image = _chat_vision_parts(messages)
    # Text-only path: route to an external LLM provider (Ollama, LM Studio,
    # llama.cpp, OpenAI, Mistral, Gemini, ...). Vision path uses SmolVLM.
    if not image:
        try:
            from unified.llm.llm_providers import (
                ProviderUnavailable, _get_config, process_with_external_llm,
            )
            cfg = _get_config()
            if not cfg.get("base_url"):
                return JSONResponse(status_code=503, content={
                    "error": "no LLM provider configured",
                    "detail": "Set LENSWRIGHT_LLM_PROVIDER + LENSWRIGHT_LLM_BASE_URL (ollama/lmstudio/openai/mistral/gemini/llamacpp/custom)."})
            instruction = (body.get("instruction") if isinstance(body, dict) else None) or "cleanup"
            target_lang = (body.get("target_lang") if isinstance(body, dict) else None) or "en"
            try:
                out_text = process_with_external_llm(
                    text=text or "", instruction=instruction,
                    target_lang=target_lang, operation=instruction, strict=True)
            except ProviderUnavailable as e:
                return JSONResponse(status_code=503, content={
                    "error": "LLM provider unavailable",
                    "detail": str(e)[:300]})
            return {
                "id": f"chatcmpl-{uuid.uuid4().hex[:12]}",
                "object": "chat.completion",
                "created": int(time.time()),
                "model": model or cfg.get("model", "external-llm"),
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": out_text},
                    "finish_reason": "stop",
                }],
            }
        except Exception as e:
            return JSONResponse(status_code=500, content={"error": str(e)[:300]})
    try:
        _context().manager.ensure("vlm", VLM_ID)
    except ModelLoadingError as e:
        return _context().raise_loading(e)
    _context().release_sd()
    try:
        out = caption_image_b64(image, text or "Describe the image in detail.",
                                max_tokens or 256)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except EngineMissing as e:
        return JSONResponse(status_code=503,
                            content={"error": "will not load", "detail": str(e)[:200]})
    return {
        "id": f"chatcmpl-{uuid.uuid4().hex[:12]}",
        "object": "chat.completion",
        "created": int(time.time()),
        "model": model,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": out["text"]},
            "finish_reason": "stop",
        }],
    }


# ---------- audio ----------

# ---------- batch queue ----------
# Run N jobs sequentially in a background thread (one heavy engine at a time)
# and expose their progress through /v1/batch/{id}. Each job reuses the same
# pipeline as the single endpoint, so nothing is duplicated.
_BATCHES: dict = {}
_BATCHES_LOCK = threading.Lock()


def _batch_start(bid: str, jobs: list) -> None:
    with _BATCHES_LOCK:
        _BATCHES[bid] = {
            "id": bid, "state": "running", "total": len(jobs), "done": 0,
            "percent": 0, "results": [], "error": "", "started": time.time(),
            "cancel": False,
        }


def _batch_update(bid: str, done: int, message: str = "") -> None:
    with _BATCHES_LOCK:
        job = _BATCHES.get(bid)
        if not job:
            return
        job["done"] = done
        job["percent"] = int(100 * done / max(1, job["total"]))
        job["message"] = message


def _batch_finish(bid: str, state: str, error: str = "") -> None:
    with _BATCHES_LOCK:
        job = _BATCHES.get(bid)
        if not job:
            return
        job["state"] = state
        job["error"] = error[:300]
        job["percent"] = 100 if state == "done" else job["percent"]
        job["finished"] = time.time()


def _batch_cancelled(bid: str) -> bool:
    with _BATCHES_LOCK:
        return bool(_BATCHES.get(bid, {}).get("cancel"))


def _run_batch(bid: str, jobs: list, stop_on_error: bool) -> None:
    results = []
    try:
        for i, job in enumerate(jobs):
            if _batch_cancelled(bid):
                _batch_finish(bid, "cancelled", "cancelled by user")
                with _BATCHES_LOCK:
                    _BATCHES[bid]["results"] = results
                return
            kind = (job.get("type") or job.get("kind") or "").lower()
            try:
                if kind == "generate":
                    model_id = _context().resolve_image_model(job.get("model", ""))
                    _context().manager.ensure("image", model_id)
                    _context().release_vlm()
                    prompt = job.get("prompt", "")
                    size = job.get("size", "512x512")
                    quality = job.get("quality", "medium")
                    b64, engine = _context().try_real_generation(model_id, prompt, size, quality,
                                                job.get("negative_prompt", ""),
                                                job.get("guidance", 1.0),
                                                int(job.get("seed", 0) or time.time()))
                    if not b64:
                        results.append({
                            "index": i, "type": "generate", "ok": False,
                            "error": (engine or "image engine unavailable")[:300],
                        })
                        continue
                    engine = engine or "diffusers"
                    meta = _store_b64("image", ".png", b64, bid)
                    results.append({"index": i, "type": "generate", "ok": True,
                                    "size": size, "engine": engine,
                                    "outputs": [meta] if meta else []})
                elif kind == "upscale":
                    image = job.get("image", "")
                    scale = int(job.get("scale", 2))
                    up_model = job.get("model") or "RealESRGAN_x4v3"
                    _context().manager.ensure("upscale", up_model)
                    out = upscale_image_b64(
                        image, scale, up_model,
                        prompt=job.get("prompt") or "",
                        strength=float(job.get("strength", 0.33)),
                        seed=int(job.get("seed", 0) or 0))
                    meta = _store_b64("image", ".png", out["image"], bid)
                    out["outputs"] = [meta] if meta else []
                    results.append({"index": i, "type": "upscale", "ok": True, **out})
                elif kind == "transcribe":
                    wanted = job.get("model", "turbo") or "turbo"
                    if wanted not in ALLOWED_WHISPER:
                        wanted = "turbo"
                    text, lang, segs = _transcribe_with_whisper(
                        job.get("_path", ""), wanted, job.get("language") or "sk")
                    meta = _store_output("text", ".txt", text.encode("utf-8"), bid)
                    results.append({"index": i, "type": "transcribe", "ok": True,
                                    "text": text, "language": lang,
                                    "segments": len(segs), "outputs": [meta]})
                elif kind == "convert-image":
                    # image bytes passed as base64 under job["image_b64"]
                    raw = base64.b64decode(job.get("image_b64", ""))
                    suffix = _P(job.get("filename", "image.png")).suffix or ".png"
                    with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
                        t.write(raw)
                        tmp = t.name
                    try:
                        out_path, _info = convert_image(_P(tmp), preset=job.get("preset", "jpg-95"))
                        out_data = _P(out_path).read_bytes()
                        out_b64 = base64.b64encode(out_data).decode()
                        meta = _store_output("image", _P(out_path).suffix.lower() or ".jpg",
                                             out_data, bid)
                        results.append({"index": i, "type": "convert-image", "ok": True,
                                        "file": out_b64, "outputs": [meta]})
                    finally:
                        try:
                            _P(tmp).unlink(missing_ok=True)
                        except Exception as exc:
                            suppressed(logger, "_run_batch", exc)
                else:
                    raise ValueError(f"unknown job type: {kind}")
            except Exception as e:
                logger.warning("batch %s job %d failed: %s", bid, i, str(e)[:200])
                results.append({"index": i, "type": kind, "ok": False,
                                "error": str(e)[:200]})
                if stop_on_error:
                    _batch_finish(bid, "error", str(e))
                    with _BATCHES_LOCK:
                        _BATCHES[bid]["results"] = results
                    return
            _batch_update(bid, i + 1, f"job {i + 1}/{len(jobs)}")
        _batch_finish(bid, "done")
        with _BATCHES_LOCK:
            _BATCHES[bid]["results"] = results
    except Exception as e:
        _batch_finish(bid, "error", str(e))
        with _BATCHES_LOCK:
            _BATCHES[bid]["results"] = results


class BatchRequest(BaseModel):
    jobs: list[dict] = Field(min_length=1)
    stop_on_error: bool = True
    request_id: str | None = ""


@router.post("/v1/batch")
def batch(req: BatchRequest):
    if not req.jobs:
        return JSONResponse(status_code=400, content={"error": "no jobs"})
    bid = (req.request_id or "").strip() or f"batch-{uuid.uuid4().hex[:8]}"
    _batch_start(bid, req.jobs)
    threading.Thread(target=_run_batch, args=(bid, req.jobs, req.stop_on_error),
                     daemon=True).start()
    return {"id": bid, "state": "running", "total": len(req.jobs),
            "request_id": bid}


@router.get("/v1/batch/{bid}")
def batch_status(bid: str):
    with _BATCHES_LOCK:
        job = _BATCHES.get(bid)
        if not job:
            return JSONResponse(status_code=404, content={"error": "unknown batch"})
        snap = dict(job)
    snap["elapsed"] = round(time.time() - snap["started"], 1)
    return snap


@router.post("/v1/batch/{bid}/cancel")
def batch_cancel(bid: str):
    with _BATCHES_LOCK:
        job = _BATCHES.get(bid)
        if not job:
            return JSONResponse(status_code=404, content={"error": "unknown batch"})
        job["cancel"] = True
    return {"id": bid, "state": "cancelling", "cancelled": True}


# ---------- job progress / cancellation ----------
# Long-running work (transcription today, more kinds later) registers here so a
# client can poll /v1/jobs/{id} and stop it with /v1/jobs/{id}/cancel.
_JOBS: dict = {}
_JOBS_LOCK = threading.Lock()
_JOB_HISTORY = 50


class JobCancelled(Exception):
    pass


def _job_start(rid: str, kind: str, total: float = 0.0, message: str = "") -> None:
    with _JOBS_LOCK:
        _JOBS[rid] = {
            "id": rid, "kind": kind, "state": "running", "percent": 0,
            "done": 0.0, "total": float(total or 0), "message": message,
            "started": time.time(), "cancel": False, "error": "",
        }
        if len(_JOBS) > _JOB_HISTORY:
            for old in sorted(_JOBS, key=lambda k: _JOBS[k]["started"])[:10]:
                if old != rid and _JOBS[old]["state"] != "running":
                    _JOBS.pop(old, None)


def _job_update(rid: str, done: float | None = None, total: float | None = None,
                message: str | None = None) -> None:
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        if not job:
            return
        if done is not None:
            job["done"] = float(done)
        if total is not None:
            job["total"] = float(total)
        if message is not None:
            job["message"] = message
        total = job["total"]
        if total > 0:
            job["percent"] = int(max(0, min(100, 100.0 * job["done"] / total)))


def _job_patch(rid: str, **fields) -> None:
    """Attach arbitrary pipeline fields (stage, frames_done, ...) to a job."""
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        if not job:
            return
        job.update(fields)


def _job_finish(rid: str, state: str = "done", error: str = "") -> None:
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        if not job:
            return
        job["state"] = state
        job["error"] = error[:300]
        job["percent"] = 100 if state == "done" else job.get("percent", 0)
        job["finished"] = time.time()


def _job_cancelled(rid: str) -> bool:
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        return bool(job and job.get("cancel"))


def _job_snapshot(rid: str) -> dict:
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        if not job:
            return {"id": rid, "state": "unknown", "percent": 0}
        snap = dict(job)
    if snap.get("started"):
        end = snap.get("finished") or time.time()
        snap["elapsed"] = round(end - snap["started"], 1)
    return snap


# ---------- job output store ----------
# Every produced artifact is written to pc/output/<kind>/ so a job leaves a file
# behind instead of only a base64 blob in the response.
OUTPUT_KINDS = ("image", "video", "audio", "text")


def _store_output(kind: str, ext: str, data: bytes, rid: str = "", stem: str = "") -> dict:
    """Write one artifact under output/<kind>/ and return its descriptor."""
    kind = kind if kind in OUTPUT_KINDS else "text"
    ext = ext if ext.startswith(".") else f".{ext}"
    stamp = time.strftime("%Y%m%d-%H%M%S")
    safe_rid = "".join(c for c in (rid or "") if c.isalnum() or c in "-_")[:32].strip("-_")
    base = stem or f"{stamp}-{safe_rid or uuid.uuid4().hex[:8]}"
    target = _context().output_dir() / kind
    target.mkdir(parents=True, exist_ok=True)
    path = target / f"{base}{ext}"
    n = 1
    while path.exists():
        path = target / f"{base}-{n}{ext}"
        n += 1
    path.write_bytes(data)
    return {
        "name": path.name,
        "kind": kind,
        "size": len(data),
        "path": f"{kind}/{path.name}",
        "url": f"/v1/outputs/{kind}/{path.name}",
    }


def _resolve_output_format(response_format: str, output_format: str) -> str:
    """Resolve Lenswright output_format with OpenAI response_format compatibility."""
    fmt = (response_format or "json").strip().lower()
    out = (output_format or "txt").strip().lower()
    if out not in ("txt", "md", "srt", "vtt", "json", "verbose_json", "both"):
        out = "txt"
    if out == "txt":
        if fmt in ("json", "verbose_json"):
            out = "json"
        elif fmt == "text":
            out = "txt"
        elif fmt in ("srt", "vtt"):
            out = fmt
    return out


def _delete_source_if_allowed(path: Path | None, delete_requested: bool,
                              outputs: list[dict], job_state: str) -> bool:
    """Delete a real source only after a successful job produced an artifact."""
    if path is None or not delete_requested or job_state != "done":
        return False
    if not outputs or not any(int(o.get("size", 0) or 0) > 0 for o in outputs):
        return False
    try:
        Path(path).unlink(missing_ok=True)
        return True
    except OSError as exc:
        logger.warning("delete_source failed for %s: %s", path, exc)
        return False


def _text_and_headers(text: str, ext: str, rid: str, engine: str,
                      language: str, delete_path: Path | None,
                      delete_requested: bool) -> PlainTextResponse:
    meta = _store_output("text", ext, text.encode("utf-8"), rid)
    deleted = _delete_source_if_allowed(delete_path, delete_requested, [meta], "done")
    resp = PlainTextResponse(text)
    resp.headers["X-Output-Path"] = meta["path"]
    resp.headers["X-Engine"] = engine
    resp.headers["X-Language"] = language or "unknown"
    resp.headers["X-Deleted-Source"] = "true" if deleted else "false"
    resp.headers["X-Delete-Requested"] = "true" if delete_requested else "false"
    return resp


def _store_b64(kind: str, ext: str, b64: str, rid: str = "") -> dict:
    try:
        raw = base64.b64decode(b64)
    except Exception:
        return {}
    return _store_output(kind, ext, raw, rid)


# Public capability name for other modules (unified_server).
store_b64 = _store_b64


ALLOWED_AUDIO_EXT = {".mp3", ".mp4", ".mpeg", ".mpga", ".m4a", ".wav",
                     ".webm", ".ogg", ".flac", ".opus"}
MAX_FILE_SIZE = 500 * 1024 * 1024

# CTranslate2 checkpoints whose folder name is not faster-whisper-<id>.
CUSTOM_WHISPER_DIRS = {"ivrit-whisper-turbo": "ivrit-whisper-turbo"}

_WHISPER_CACHE = {}
# Idle bookkeeping for the resident ASR models: a loaded Whisper copy costs
# RAM/VRAM until something releases it, and nothing did before this.
_WHISPER_LAST_USED: dict = {}
_WHISPER_IN_FLIGHT = 0

# OpenAI realtime transcription WebSocket clients. Tracked separately from
# inference so an idle client does not keep the resident model loaded.
_REALTIME_WS_CONNECTIONS = 0


_AV_PATCHED = False


def _patch_av_compat():
    """PyAV 19 removed av.open(metadata_errors=...), which faster-whisper
    still passes. Drop the keyword instead of failing the request."""
    global _AV_PATCHED
    if _AV_PATCHED:
        return
    _AV_PATCHED = True
    try:
        import av
        orig = av.open
        def _open(*args, **kwargs):
            kwargs.pop("metadata_errors", None)
            return orig(*args, **kwargs)
        av.open = _open
    except Exception as exc:
        suppressed(logger, "_open", exc)


def _get_whisper_model(source, device: str, compute: str):
    """One loaded faster-whisper model per (source, device, compute)."""
    key = (str(source), device, compute)
    m = _WHISPER_CACHE.get(key)
    if m is None:
        _patch_av_compat()
        from faster_whisper import WhisperModel
        m = WhisperModel(str(source), device=device, compute_type=compute)
        _WHISPER_CACHE[key] = m
    _WHISPER_LAST_USED[key] = time.time()
    return m


def whisper_resident() -> list:
    """Sources of the ASR models currently in memory."""
    return sorted({str(key[0]) for key in _WHISPER_CACHE})


def whisper_in_flight() -> int:
    return _WHISPER_IN_FLIGHT


def realtime_ws_connections() -> int:
    """Number of connected realtime WebSocket clients."""
    return _REALTIME_WS_CONNECTIONS


def whisper_idle_seconds() -> float | None:
    """Seconds since the last finished transcription, or None when idle-empty."""
    if not _WHISPER_CACHE:
        return None
    last = max(_WHISPER_LAST_USED.values(), default=0.0)
    if not last:
        return None
    return max(0.0, time.time() - last)


def whisper_touch() -> None:
    """Mark the resident ASR models as just used (idle unload resets)."""
    now = time.time()
    for key in _WHISPER_CACHE:
        _WHISPER_LAST_USED[key] = now


def release_whisper_cache() -> bool:
    had = bool(_WHISPER_CACHE)
    _WHISPER_CACHE.clear()
    _WHISPER_LAST_USED.clear()
    try:
        import gc
        gc.collect()
    except Exception as exc:
        suppressed(logger, "release_whisper_cache", exc)
    return had


def _transcribe_with_whisper(tmp_path: str, wanted: str, language, rid: str = "",
                             initial_prompt: str = "", translate: bool = False):
    # CTranslate2 accelerates only on NVIDIA CUDA. hardware.ctranslate2_device
    # maps an AMD GPU (ROCm has no CTranslate2 backend) to CPU int8 instead of
    # attempting a CUDA context that cannot exist.
    from unified.runtime.hardware import ctranslate2_device

    device, compute = ctranslate2_device()
    # Prefer a locally downloaded CTranslate2 model (offline, no HF CDN):
    #   pc/models/faster-whisper-<name>/model.bin
    # whisper_installed() checks the exact expected size + a valid config.json,
    # so a half-finished download is never loaded as if it were complete.
    folder = CUSTOM_WHISPER_DIRS.get(wanted) or f"faster-whisper-{wanted}"
    local = runtime_paths.models_dir() / folder
    local_bin = local / "model.bin"
    if wanted in CUSTOM_WHISPER_DIRS:
        use_local = local_bin.is_file() and local_bin.stat().st_size > 50 * 1024 * 1024
    else:
        try:
            from unified.models.model_catalog import whisper_installed
            use_local = whisper_installed(wanted)
        except Exception:
            use_local = local_bin.is_file() and local_bin.stat().st_size > 50 * 1024 * 1024
    if not use_local:
        local_bin = local / "model.bin"
        if local_bin.is_file():
            logger.warning(
                f"whisper '{wanted}' is not fully downloaded "
                f"({local_bin.stat().st_size} B); will use the HF download")
    source = str(local) if use_local else wanted

    def _run(model, rid: str = "", duration: float = 0.0) -> tuple[str, str, list]:
        kwargs = {
            "language": language,
            "beam_size": 1,
            "vad_filter": True,
            "task": "translate" if translate else "transcribe",
        }
        if initial_prompt:
            kwargs["initial_prompt"] = initial_prompt
        segs, info = model.transcribe(tmp_path, **kwargs)
        items = []
        for s in segs:
            if rid and _job_cancelled(rid):
                raise JobCancelled()
            txt = (s.text or "").strip()
            if not txt:
                continue
            if rid:
                _job_update(rid, done=float(s.end),
                            message=f"segment {len(items) + 1}")
            items.append({"start": round(float(s.start), 2),
                          "end": round(float(s.end), 2),
                          "text": txt})
        text = " ".join(i["text"] for i in items).strip()
        return text, getattr(info, "language", language), items

    def _guarded(model) -> tuple[str, str, list]:
        """Run one attempt inside the in-flight counter and idle refresh."""
        global _WHISPER_IN_FLIGHT
        _WHISPER_IN_FLIGHT += 1
        try:
            return _run(model, rid)
        finally:
            _WHISPER_IN_FLIGHT -= 1
            for _key in list(_WHISPER_CACHE):
                _WHISPER_LAST_USED[_key] = time.time()

    try:
        return _guarded(_get_whisper_model(source, device, compute))
    except JobCancelled:
        raise
    except Exception as e:
        if device == "cuda":
            logger.warning(f"whisper CUDA failed ({str(e)[:140]}); retrying on CPU int8")
            return _guarded(_get_whisper_model(source, "cpu", "int8"))
        raise


def _segments_to_vtt(segments: list) -> str:
    def ts(t: float) -> str:
        ms = round(t * 1000)
        h, rem = divmod(ms, 3_600_000)
        m, rem = divmod(rem, 60_000)
        sec, ms = divmod(rem, 1000)
        return f"{h:02d}:{m:02d}:{sec:02d}.{ms:03d}"

    lines = ["WEBVTT", ""]
    for seg in segments:
        lines.append(f"{ts(seg['start'])} --> {ts(seg['end'])}")
        lines.append(seg["text"])
        lines.append("")
    return "\n".join(lines)


_REALTIME_LOCK = threading.Lock()


def _resample_pcm16(raw: bytes, rate: int) -> np.ndarray:
    """PCM16 mono at `rate` -> float32 mono at 16 kHz."""
    a = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    if rate and rate != 16000 and a.size > 1:
        n = max(1, round(a.size * 16000.0 / rate))
        a = np.interp(np.linspace(0, a.size - 1, n),
                      np.arange(a.size), a).astype(np.float32)
    return a


def _transcribe_pcm(raw: bytes, rate: int, wanted: str, language):
    """Realtime path: in-memory PCM instead of a temp file."""
    from unified.runtime.hardware import ctranslate2_device

    device, compute = ctranslate2_device()
    folder = CUSTOM_WHISPER_DIRS.get(wanted) or f"faster-whisper-{wanted}"
    local = runtime_paths.models_dir() / folder
    try:
        from unified.models.model_catalog import whisper_installed
        use_local = (wanted in CUSTOM_WHISPER_DIRS
                     and (local / "model.bin").is_file()) or whisper_installed(wanted)
    except Exception:
        use_local = (local / "model.bin").is_file()
    source = str(local) if use_local else wanted
    audio = _resample_pcm16(raw, rate)
    if audio.size == 0:
        return "", language
    with _REALTIME_LOCK:
        model = _get_whisper_model(source, device, compute)
        segs, info = model.transcribe(audio, language=language or None,
                                      beam_size=1, vad_filter=True,
                                      condition_on_previous_text=False)
        text = " ".join((s.text or "").strip() for s in segs).strip()
    return text, getattr(info, "language", language)


def _transcribe_chunked(audio_path: Path, wanted: str, language, rid: str = "",
                        translate: bool = False):
    """Long file -> 5-minute chunks: gives real progress and a working cancel.

    faster-whisper decodes the whole file before yielding the first segment, so
    a single pass cannot report progress or be interrupted. Chunking with the
    tail of the previous text as `initial_prompt` keeps the context.
    """
    try:
        dur = float(get_audio_duration(audio_path) or 0.0)
    except Exception:
        dur = 0.0
    if dur <= 600 or _job_cancelled(rid):
        if rid and _job_cancelled(rid):
            raise JobCancelled()
        return _transcribe_with_whisper(
            str(audio_path), wanted, language, rid, translate=translate)

    from unified.audio.audio_splitter import cleanup_chunks, split_audio_with_ffmpeg
    chunks = split_audio_with_ffmpeg(audio_path, chunk_seconds=300, overlap_seconds=0,
                                     output_dir=Path(tempfile.gettempdir()))
    _job_update(rid, total=dur, message=f"{len(chunks)} chunks")
    texts, segments, prev = [], [], ""
    try:
        for idx, (chunk_path, start, end) in enumerate(chunks):
            if _job_cancelled(rid):
                raise JobCancelled()
            text, _lang, segs = _transcribe_with_whisper(
                str(chunk_path), wanted, language, "",
                initial_prompt=prev[-300:], translate=translate)
            for seg in segs:
                segments.append({"start": round(start + seg["start"], 2),
                                 "end": round(min(start + seg["end"], end), 2),
                                 "text": seg["text"]})
            texts.append(text)
            prev = (prev + " " + text).strip()[-400:]
            _job_update(rid, done=end, message=f"chunk {idx + 1}/{len(chunks)}")
    finally:
        cleanup_chunks(chunks)
    return " ".join(texts).strip(), language, segments


async def _transcribe_with_splitting(audio_path: Path, wanted: str, language,
                                    rid: str = "", translate: bool = False):
    """Transcribe long audio.

    faster-whisper handles long files with its own VAD, so splitting is only
    used for the remote WhisperApi fallback (and for legacy engines).
    """
    _transcribe_single = lambda path, lang: _transcribe_with_whisper(
        str(path), wanted, lang, rid, translate=translate)

    try:
        import faster_whisper  # noqa: F401
        # Whisper inference is CPU/GPU-bound and serial: never on the loop.
        return await asyncio.to_thread(_transcribe_single, audio_path, language)
    except ImportError:
        logger.debug("faster-whisper not installed; using the next transcription path")

    try:
        # Use the audio splitter utility (remote service path): text only.
        from unified.audio.audio_splitter import transcribe_with_splitting
        text, lang = await transcribe_with_splitting(audio_path, _transcribe_single, language)
        return text, lang, []
    except Exception as e:
        logger.warning(f"Audio splitting failed, falling back to single transcribe: {e}")
        return await asyncio.to_thread(_transcribe_single, audio_path, language)


async def _transcribe_with_vad(audio_path: Path, wanted: str, language,
                               rid: str = "", translate: bool = False) -> tuple[str, str]:
    """Transcribe only Silero-detected speech segments.

    Returns ("", language) when the VAD model is not installed so the caller
    can fall back to full-audio transcription without raising.
    """
    from unified.audio import silero_vad

    if not silero_vad.is_installed():
        logger.info("Silero VAD model not installed; processing full audio")
        return "", language or "unknown"

    def _transcribe_segment(segment_path: str, lang):
        text, out_lang, _ = _transcribe_with_whisper(
            str(segment_path), wanted, lang, rid, translate=translate)
        return text, out_lang

    text, out_lang, _segments = await asyncio.to_thread(
        silero_vad.transcribe_with_vad, str(audio_path), language,
        _transcribe_segment)
    return text, out_lang


# Public capability name for other modules (unified_server).
transcribe_with_vad = _transcribe_with_vad



@dataclass
class TranscriptionRequest:
    """Typed input for the transcription service (no FastAPI sentinels)."""
    file: UploadFile | None = None
    url: str = ""
    model: str = "whisper-1"
    device: str = ""
    language: str | None = None
    response_format: str = "json"
    auto_split: bool = True
    request_id: str = ""
    post_process: str = ""
    post_process_lang: str = ""
    action_extract: str = ""
    ai_provider: str = ""
    ai_model: str = ""
    output_format: str = "txt"
    use_vad: bool = False
    post_process_operation: str = ""
    translation: bool = False
    delete_source: bool = False


def _form_kwargs(**kwargs) -> dict:
    """Drop FastAPI sentinels so a route can call another route directly."""
    from fastapi.params import File as FileParam, Form as FormParam
    return {k: v for k, v in kwargs.items()
            if not isinstance(v, (FormParam, FileParam))}


async def transcribe(req: TranscriptionRequest):
    """Transcribe a file or URL, post-process it and format the result.

    The HTTP routes below only map form fields onto this request; the work
    itself takes plain Python values, so translations and /transcribe reuse it
    without passing FastAPI defaults around.
    """
    file, url, model = req.file, req.url, req.model
    device, language = req.device, req.language
    response_format, auto_split = req.response_format, req.auto_split
    request_id, post_process = req.request_id, req.post_process
    post_process_lang = req.post_process_lang
    action_extract, ai_provider, ai_model = (
        req.action_extract, req.ai_provider, req.ai_model)
    output_format, use_vad = req.output_format, req.use_vad
    post_process_operation = req.post_process_operation
    translation, delete_source = req.translation, req.delete_source
    rid = request_id or f"req-{uuid.uuid4().hex[:8]}"
    up = file
    url = (url or "").strip()
    if url:
        if up is not None:
            return JSONResponse(status_code=400, content={"error": "send either file or url, not both"})
        try:
            from unified.media.ytdlp import DownloadFailed, YtDlpMissing, download_audio
            tmp_wav = download_audio(url)
        except YtDlpMissing as e:
            return JSONResponse(status_code=503, content={"error": "yt-dlp missing",
                                                         "detail": str(e)[:200]})
        except DownloadFailed as e:
            return JSONResponse(status_code=400, content={"error": "download failed",
                                                         "detail": str(e)[:200]})
        try:
            content = Path(tmp_wav).read_bytes()
        finally:
            # The yt-dlp folder is ours alone; drop it once the bytes are read.
            import shutil
            shutil.rmtree(Path(tmp_wav).parent, ignore_errors=True)
        suffix = ".wav"
        up = None
    if up is None and not url:
        return JSONResponse(status_code=400, content={"error": "missing file or url"})
    raw_model = (model or "").strip() or "whisper-1"
    # One resolution for the optional engines: an explicit `sherpa-*`
    # name wins, otherwise `whisper-1` follows LENSWRIGHT_ASR_ENGINE.
    asr_engine, wanted = resolve_engine(raw_model)
    if asr_engine is None and wanted not in ALLOWED_WHISPER:
        return JSONResponse(status_code=400,
                            content={"error": f"Unknown model '{raw_model}'"})
    if device and device.strip().lower() not in ("cuda", "cpu", ""):
        return JSONResponse(status_code=400, content={"error": "Unknown device"})
    # Validate file extension - support audio and video
    if up is not None:
        suffix = os.path.splitext(up.filename or "")[1].lower() or ".wav"
    else:
        suffix = ".wav"
    VIDEO_EXTS = {".mp4", ".avi", ".mov", ".mkv", ".webm", ".flv", ".wmv", ".mpeg", ".mpg", ".3gp", ".ts"}
    AUDIO_EXTS = {".wav", ".mp3", ".m4a", ".flac", ".ogg", ".opus", ".webm", ".aac", ".wma"}
    all_exts = VIDEO_EXTS | AUDIO_EXTS
    if suffix not in all_exts:
        return JSONResponse(status_code=415, content={"error": f"Unsupported format: {suffix}. Supported: {', '.join(sorted(all_exts))}"})
    content = await up.read() if up is not None else content
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file uploaded"})
    if len(content) > MAX_FILE_SIZE:
        return JSONResponse(status_code=413, content={"error": "File too large"})
    # Determine which engine handles this request
    try:
        _context().manager.ensure("audio", wanted)
    except ModelLoadingError as e:
        return _context().raise_loading(e)
    _job_start(rid, "transcribe", 0.0, f"model={wanted}")
    logger.info(f"transcribe: {len(content)} bytes, model={wanted}, lang={language}, format={response_format}, output_format={output_format}")
    tmp = None
    segments = []
    duration_hint = 0.0
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)
        try:
            duration_hint = float(get_audio_duration(Path(tmp)) or 0.0)
            _job_update(rid, total=duration_hint)
        except Exception as exc:
            suppressed(logger, "transcriptions", exc)
        if asr_engine is not None:
            if translation:
                return JSONResponse(status_code=503, content={
                    "error": "translation not supported by this engine",
                    "detail": "Use whisper-1 with local faster-whisper for "
                              "/v1/audio/translations."})
            # An explicit engine choice must never fall through to the
            # WhisperApi proxy: that would silently return another engine's
            # output.
            if not asr_engine.installed(wanted):
                _job_finish(rid, "error", f"{wanted} not installed")
                return JSONResponse(status_code=503, content={
                    "error": f"{wanted} not installed",
                    "detail": "install it from the Models tab, or run "
                              + asr_engine.install_hint})
            try:
                logger.info("transcribe: engine=%s model=%s lang=%s",
                            asr_engine.name, wanted, language)
                text, lang = await asyncio.to_thread(
                    asr_engine.transcribe, tmp, language, wanted)
                segments = []
                engine = asr_engine.name
            except JobCancelled:
                raise
            except RuntimeError as e:
                _job_finish(rid, "error", str(e)[:200])
                logger.error("%s will not load: %s",
                             asr_engine.name, str(e)[:400])
                return JSONResponse(status_code=503, content={
                    "error": f"{asr_engine.name} will not load",
                    "detail": str(e)[:300]})
            except Exception as e:
                _job_finish(rid, "error", str(e)[:200])
                logger.error("%s transcribe failed: %s",
                             asr_engine.name, str(e)[:400])
                return JSONResponse(status_code=500, content={
                    "error": f"{asr_engine.name} failed", "detail": str(e)[:300]})
        else:
            try:
                split_enabled = auto_split
                logger.info(f"transcribe: starting engine (split={split_enabled})")
                text = ""
                if use_vad and not split_enabled:
                    # Silero VAD pre-filter: transcribe only detected speech.
                    # Long files stay on the splitting path, which already
                    # chunks audio and reports progress.
                    try:
                        text, lang = await _transcribe_with_vad(
                            Path(tmp), wanted, language, rid,
                            translate=translation)
                        if text:
                            segments = []
                            engine = "whisper+silero_vad"
                    except Exception as e:
                        logger.warning(
                            "Silero VAD failed, falling back to full transcription: %s",
                            str(e)[:200])
                if not text:
                    if split_enabled:
                        text, lang, segments = await _transcribe_with_splitting(
                            Path(tmp), wanted, language, rid,
                            translate=translation)
                    else:
                        text, lang, segments = await asyncio.to_thread(
                            _transcribe_chunked, Path(tmp), wanted, language, rid,
                            translate=translation)
                    engine = "local"
            except JobCancelled:
                # Must not fall through to the proxy: the user asked to stop.
                raise
            except Exception as e:
                if translation:
                    return JSONResponse(status_code=503, content={
                        "error": "translation requires local faster-whisper",
                        "detail": str(e)[:200]})
                logger.warning("local whisper missing (%s), proxy %s",
                                 str(e)[:120], _context().whisper_service_url)
                service = _context().whisper_service_url.rstrip("/")
                if service in ("http://127.0.0.1:4444", "http://localhost:4444"):
                    return JSONResponse(status_code=503, content={
                        "error": "no local Whisper; :4444 is the legacy shim back to this server",
                        "detail": "Install faster-whisper or set UNIFIED_WHISPER_URL to a real ASR service."})
                proxied = transcribe_via_service(
                    service, content,
                    (up.filename if up is not None else "audio.wav"),
                    wanted, language)
                if proxied is not None:
                    text, lang = proxied
                    segments = []
                    engine = "whisper-service"
                    # nothing is kept in RAM locally → release the gate immediately for images
                    _context().manager.unload("audio-proxied")
                else:
                    return JSONResponse(status_code=503, content={
                        "error": "will not load",
                        "reason": "Whisper engine unavailable",
                        "hint": "Start WhisperApi or install faster-whisper.",
                    })
        # External LLM post-processing via user-configured provider (Ollama, LM Studio,
        # public API, llama.cpp, etc.). The PC server does NOT download or manage any
        # text-generation model — that is the user's responsibility via their own LLM loader.
        if post_process and text and not text.startswith("[unified stub"):
            try:
                from unified.llm.llm_providers import process_with_external_llm
                pp_lang = post_process_lang or lang or "sk"
                # The provider gate can block for a long time waiting on a
                # local model slot; keep it off the event loop.
                original = text
                text = await asyncio.to_thread(
                    process_with_external_llm, text,
                    instruction=post_process,
                    target_lang=pp_lang,
                    operation=post_process_operation or None,
                )
                if text != original:
                    engine = engine + "+external-llm"
                    logger.info("External LLM post-processing applied: %s", post_process)
                else:
                    engine = engine + "+llm-degraded"
                    logger.warning("External LLM post-processing returned unchanged text")
            except Exception as e:
                logger.warning("External LLM post-processing failed: %s", str(e)[:200])

        # Optional AI action extraction (calendar, todo, email, reminder, etc.)
        if action_extract and text and not text.startswith("[unified stub"):
            try:
                ai_client = get_ai_client()
                extractor = ActionExtractor(ai_client)
                actions = await extractor.extract(text, provider=ai_provider, model=ai_model)
                action_results = await asyncio.to_thread(route_actions, actions)
                logger.info("Action extraction: %d action(s) extracted from transcription", len(actions))
            except Exception as e:
                logger.warning("Action extraction failed: %s", str(e)[:200])
                action_results = []
        else:
            action_results = []
        _job_finish(rid, "done")
        output_format_param = _resolve_output_format(response_format, output_format)
        warnings: list[str] = []
        if delete_source:
            warnings.append("delete_source ignored: uploads have no source path")
        # Build segments list from text if no segments (e.g., whisper-service)
        if not segments and text:
            segments = [{"text": text, "start": 0.0, "end": duration_hint or 0.0}]
        duration = get_audio_duration(Path(tmp)) if tmp else 0.0
        # Format output. `both` is the only JSON-shaped multi-artifact response;
        # single-format text responses keep the OpenAI-compatible plain body.
        if output_format_param == "both":
            txt_body = format_transcription(segments, "txt", language or "unknown")
            srt_body = format_transcription(segments, "srt", language or "unknown")
            txt_meta = _store_output("text", ".txt", txt_body.encode("utf-8"), rid)
            srt_meta = _store_output("text", ".srt", srt_body.encode("utf-8"), rid)
            return {
                "text": text,
                "language": lang,
                "engine": engine,
                "model": wanted,
                "requested_model": raw_model,
                "duration": duration,
                "segments": segments,
                "outputs": [txt_meta, srt_meta],
                "deleted_source": False,
                "delete_requested": bool(delete_source),
                "warnings": warnings,
                "actions": action_results if action_results else [],
            }
        if output_format_param in ("json", "verbose_json"):
            resp_data = {
                "text": text,
                "language": lang,
                "engine": engine,
                "model": wanted,
                "requested_model": raw_model,
                "duration": duration,
                "segments": segments,
                "outputs": [],
                "deleted_source": False,
                "delete_requested": bool(delete_source),
                "warnings": warnings,
                "actions": action_results if action_results else [],
            }
            payload = {k: v for k, v in resp_data.items() if k != "outputs"}
            meta = _store_output(
                "text", ".json",
                json.dumps(payload, ensure_ascii=False, indent=1).encode("utf-8"),
                rid,
            )
            resp_data["outputs"] = [meta]
            return resp_data
        if output_format_param == "txt":
            body = format_transcription(segments, "txt", language or "unknown")
            return _text_and_headers(body, ".txt", rid, engine, language, None, bool(delete_source))
        if output_format_param == "md":
            body = format_transcription(segments, "md", language or "unknown")
            return _text_and_headers(body, ".md", rid, engine, language, None, bool(delete_source))
        if output_format_param == "srt":
            body = format_transcription(segments, "srt", language or "unknown")
            return _text_and_headers(body, ".srt", rid, engine, language, None, bool(delete_source))
        if output_format_param == "vtt":
            body = _segments_to_vtt(segments)
            return _text_and_headers(body, ".vtt", rid, engine, language, None, bool(delete_source))
        # Unreachable after _resolve_output_format; keep a JSON fallback.
        resp_data = {
            "text": text, "language": lang, "engine": engine,
            "model": wanted, "requested_model": raw_model,
            "duration": duration, "segments": segments, "outputs": [],
            "deleted_source": False, "delete_requested": bool(delete_source),
            "warnings": warnings, "actions": action_results if action_results else [],
        }
        payload = {k: v for k, v in resp_data.items() if k != "outputs"}
        meta = _store_output("text", ".json",
                             json.dumps(payload, ensure_ascii=False, indent=1).encode("utf-8"), rid)
        resp_data["outputs"] = [meta]
        return resp_data
    except JobCancelled:
        _job_finish(rid, "cancelled")
        return JSONResponse(status_code=409, content={
            "error": "cancelled", "request_id": rid})
    except Exception as e:
        _job_finish(rid, "error", str(e))
        raise
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "transcriptions", exc)


@router.post("/v1/audio/transcriptions")
async def transcriptions(
    file: UploadFile = File(default=None),
    url: str = Form(default=""),
    model: str = Form(default="whisper-1"),
    device: str = Form(default=""),
    language: str = Form(default=None),
    response_format: str = Form(default="json"),
    auto_split: bool = Form(default=True),
    request_id: str = Form(default=""),
    post_process: str = Form(default=""),
    post_process_lang: str = Form(default=""),
    action_extract: str = Form(default=""),
    ai_provider: str = Form(default=""),
    ai_model: str = Form(default=""),
    output_format: str = Form(default="txt"),
    use_vad: bool = Form(default=False),
    post_process_operation: str = Form(default=""),
    translation: bool = Form(default=False),
    delete_source: bool = Form(default=False),
):
    return await transcribe(TranscriptionRequest(**_form_kwargs(
        file=file, url=url, model=model, device=device, language=language,
        response_format=response_format, auto_split=auto_split,
        request_id=request_id, post_process=post_process,
        post_process_lang=post_process_lang, action_extract=action_extract,
        ai_provider=ai_provider, ai_model=ai_model,
        output_format=output_format, use_vad=use_vad,
        post_process_operation=post_process_operation,
        translation=translation, delete_source=delete_source,
    )))


@router.post("/v1/audio/transcribe-batch")
async def transcribe_batch(
    files: list[UploadFile] = File(default=None),
    model: str = Form(default="whisper-1"),
    device: str = Form(default=""),
    language: str = Form(default=None),
    response_format: str = Form(default="json"),
    output_format: str = Form(default="txt"),
    auto_split: bool = Form(default=True),
    keep_segments: bool = Form(default=False),
    request_id: str = Form(default=""),
    post_process: str = Form(default=""),
    post_process_lang: str = Form(default=""),
    action_extract: str = Form(default=""),
    ai_provider: str = Form(default=""),
    ai_model: str = Form(default=""),
    post_process_operation: str = Form(default=""), # summary, cleanup, grammar, list, translate, rewrite, meeting_notes
):
    """Batch transcription endpoint for multiple audio/video files.

    Transcribes multiple files in a single request. Returns results for each
    file individually plus a combined result if keep_segments=False.

    Supported input formats: .wav, .mp3, .m4a, .flac, .ogg, .webm, .aac, .wma,
    .mp4, .avi, .mov, .mkv, .flv, .wmv, .mpeg, .mpg, .3gp, .ts

    Output formats: txt, md, srt, json
    """
    if not files or all(f.filename == "" for f in files):
        return JSONResponse(status_code=400, content={"error": "No files provided"})

    # One format contract for single and batch: OpenAI response_format is
    # honoured, and an unsupported value is a 400 before any file is read.
    fmt = _resolve_output_format(response_format, output_format)
    if fmt not in ("txt", "md", "srt", "json"):
        return JSONResponse(status_code=400, content={
            "error": f"Unsupported output format: {fmt}",
            "detail": "supported: txt, md, srt, json (response_format: json, text, srt, vtt, verbose_json)",
        })

    rid = request_id or f"req-{uuid.uuid4().hex[:8]}"
    results = []

    raw_model = (model or "").strip() or "whisper-1"
    asr_engine, wanted = resolve_engine(raw_model)
    if asr_engine is None and wanted not in ALLOWED_WHISPER:
        return JSONResponse(status_code=400,
                            content={"error": f"Unknown model '{raw_model}'"})
    try:
        _context().manager.ensure("audio", wanted)
    except ModelLoadingError as e:
        return _context().raise_loading(e)

    for file in files:
        if not file.filename:
            continue
        t_start = time.perf_counter()
        try:
            content = await file.read()
            if not content:
                results.append({
                    "name": file.filename,
                    "status": "error",
                    "error": "Empty file",
                })
                continue

            if len(content) > MAX_FILE_SIZE:
                results.append({
                    "name": file.filename,
                    "status": "error",
                    "error": "File too large",
                })
                continue

            suffix = os.path.splitext(file.filename or "")[1].lower() or ".wav"
            VIDEO_EXTS = {".mp4", ".avi", ".mov", ".mkv", ".webm", ".flv", ".wmv", ".mpeg", ".mpg", ".3gp", ".ts"}
            AUDIO_EXTS = {".wav", ".mp3", ".m4a", ".flac", ".ogg", ".opus", ".webm", ".aac", ".wma"}
            all_exts = VIDEO_EXTS | AUDIO_EXTS
            if suffix not in all_exts:
                results.append({
                    "name": file.filename,
                    "status": "error",
                    "error": f"Unsupported format: {suffix}",
                })
                continue

            tmp_path = None
            segments = []
            duration_hint = 0.0
            try:
                # Save uploaded file to temp
                tmp = tempfile.NamedTemporaryFile(delete=False, suffix=suffix)
                tmp.write(content)
                tmp_path = tmp.name
                tmp.close()
                # faster-whisper shells out to ffmpeg for video containers, so
                # video files go straight to the engine without a pre-pass.
                try:
                    duration_hint = float(get_audio_duration(Path(tmp_path)) or 0.0)
                except Exception:
                    duration_hint = 0.0

                if asr_engine is not None:
                    if not asr_engine.installed(wanted):
                        results.append({
                            "name": file.filename,
                            "status": "error",
                            "error": f"{wanted} not installed",
                        })
                        continue
                    text, lang = await asyncio.to_thread(
                        asr_engine.transcribe, tmp_path, language, wanted)
                    engine = asr_engine.name
                else:
                    if auto_split:
                        text, lang, segments = await _transcribe_with_splitting(Path(tmp_path), wanted, language, f"{rid}-{file.filename}")
                    else:
                        text, lang, segments = await asyncio.to_thread(_transcribe_chunked, Path(tmp_path), wanted, language, f"{rid}-{file.filename}")
                    engine = "local"

                if post_process and text:
                    try:
                        from unified.llm.llm_providers import process_with_external_llm
                        pp_lang = post_process_lang or lang or "sk"
                        original = text
                        text = await asyncio.to_thread(
                            process_with_external_llm, text,
                            instruction=post_process,
                            target_lang=pp_lang,
                            operation=post_process_operation or None,
                        )
                        if text != original:
                            engine = engine + "+external-llm"
                        else:
                            engine = engine + "+llm-degraded"
                    except Exception as e:
                        logger.warning(f"External LLM post-processing failed: {e}")

                segments_list = segments or (
                    [{"text": text, "start": 0.0, "end": duration_hint or 0.0}]
                    if text else []
                )

                result_text = format_transcription(
                    segments_list, fmt, language or "unknown")

                results.append({
                    "name": file.filename,
                    "status": "success",
                    "text": text,
                    "formatted": result_text,
                    "model": model,
                    "language": lang,
                    "engine": engine,
                    "elapsed": round(time.perf_counter() - t_start, 2),
                    "duration": round(duration_hint, 2),
                    "segments": segments_list,
                    "outputs": [_store_output(
                        "text", f".{fmt}",
                        result_text.encode("utf-8"),
                        rid, stem=f"batch-{len(results) + 1}")],
                })

            except Exception as e:
                logger.error(f"Transcription failed for {file.filename}: {e}")
                results.append({
                    "name": file.filename,
                    "status": "error",
                    "error": str(e)[:200],
                })
            finally:
                if tmp_path:
                    try:
                        Path(tmp_path).unlink(missing_ok=True)
                    except Exception as exc:
                        suppressed(logger, "transcribe_batch", exc)

        except Exception as e:
            logger.error(f"Batch transcription failed for {file.filename}: {e}")
            results.append({
                "name": file.filename,
                "status": "error",
                "error": str(e)[:200],
            })

    # Build combined result
    combined_text = None
    combined_outputs = []
    successful = [r for r in results if r.get("status") == "success"]
    if successful:
        all_segments = []
        for r in successful:
            for seg in r.get("segments", []):
                s = dict(seg)
                s["file"] = r["name"]
                all_segments.append(s)

        if keep_segments:
            # One labelled block per input file, keeping each file's own result.
            if fmt == "json":
                combined_text = json.dumps(
                    {r["name"]: r.get("segments", []) for r in successful},
                    ensure_ascii=False, indent=1)
            else:
                combined_text = "\n\n".join(
                    f"## {r['name']}\n\n{r['formatted']}" for r in successful)
        else:
            combined_text = format_transcription(
                all_segments, fmt, language or "unknown")

        combined_outputs = [_store_output(
            "text", f".{fmt}",
            combined_text.encode("utf-8"),
            rid, stem="batch-combined")]

    failed = len([r for r in results if r.get("status") == "error"])
    return JSONResponse(status_code=200 if successful else 500, content={
        "request_id": rid,
        "total": len(results),
        "successful": len(successful),
        "failed": failed,
        "format": fmt,
        "results": results,
        "combined_text": combined_text,
        "combined_outputs": combined_outputs if combined_outputs else None,
    })


@router.websocket("/v1/realtime")
async def realtime_asr(ws: WebSocket):
    """OpenAI transcription-session WebSocket (Cindy "OpenAI transcription").

    Client: session.update, input_audio_buffer.append (base64 PCM16),
    input_audio_buffer.commit, session.finish.
    Server: session.updated, input_audio_buffer.committed,
    conversation.item.input_audio_transcription.completed, plus failed/error.

    Audio arrives at the rate announced in session.update (Cindy uses 24 kHz);
    it is resampled to 16 kHz and transcribed on commit. No partial deltas:
    Cindy accepts a final transcript per commit.
    """
    # Browser origins: a WebSocket is not covered by CORS, so a website could
    # otherwise open this socket and drive the local ASR. Native clients send
    # no Origin and stay allowed.
    from unified.http.origin_guard import origin_allowed

    if not origin_allowed(ws.headers.get("origin", ""), ws.headers.get("host", "")):
        await ws.close(code=1008, reason="cross-origin")
        return
    # Bearer-token gate (parity with HTTP /v1 routes): deny before accept.
    try:
        from unified_server import API_TOKEN as _API_TOKEN
    except Exception:
        _API_TOKEN = ""
    if _API_TOKEN:
        auth = (ws.headers.get("authorization") or "").strip()
        if auth != f"Bearer {_API_TOKEN}":
            await ws.close(code=1008, reason="unauthorized")
            return
    await ws.accept()
    global _REALTIME_WS_CONNECTIONS
    _REALTIME_WS_CONNECTIONS += 1
    buf = bytearray()
    rate = 24000
    model_name = "turbo"
    language = None
    live_sid = ""
    marked = False
    try:
        while True:
            try:
                msg = await ws.receive_json()
            except WebSocketDisconnect:
                raise
            except Exception:
                break
            typ = msg.get("type") if isinstance(msg, dict) else None
            if typ == "session.update":
                session = msg.get("session") or {}
                new_sid = str(session.get("live_session_id")
                              or session.get("session_id") or "").strip()
                if new_sid and new_sid != live_sid:
                    if marked and live_sid:
                        try:
                            get_live_store().mark_socket(live_sid, -1)
                        except Exception as exc:
                            suppressed(logger, "realtime_asr", exc)
                    live_sid = new_sid
                    try:
                        get_live_store().mark_socket(live_sid, 1)
                        marked = True
                    except Exception:
                        marked = False
                audio = session.get("audio") or {}
                inp = audio.get("input") or {}
                fmt = inp.get("format") or {}
                try:
                    rate = int(fmt.get("rate") or session.get("sample_rate") or rate)
                except (TypeError, ValueError):
                    rate = 24000
                tr = (inp.get("transcription")
                      or session.get("input_audio_transcription") or {})
                model_name = str(tr.get("model") or model_name or "turbo").strip()
                language = tr.get("language") or session.get("language") or language
                await ws.send_json({"type": "session.updated", "session": session})
            elif typ == "input_audio_buffer.append":
                try:
                    buf.extend(base64.b64decode(msg.get("audio") or ""))
                except Exception as exc:
                    suppressed(logger, "realtime_asr", exc)
            elif typ == "input_audio_buffer.clear":
                buf.clear()
            elif typ == "input_audio_buffer.commit":
                item_id = f"item_{uuid.uuid4().hex[:12]}"
                await ws.send_json({"type": "input_audio_buffer.committed",
                                    "item_id": item_id})
                raw = bytes(buf)
                buf.clear()
                wanted = (model_name or "turbo").strip().lower()
                if wanted in ("gpt-realtime-whisper", "whisper-1",
                              "gpt-4o-transcribe", "gpt-4o-mini-transcribe"):
                    wanted = "turbo"
                if wanted not in ALLOWED_WHISPER:
                    wanted = "turbo"
                try:
                    _context().manager.begin()
                    _context().manager.ensure("audio", wanted)
                    text, _lang = await asyncio.to_thread(
                        _transcribe_pcm, raw, rate, wanted, language)
                    await ws.send_json({
                        "type": "conversation.item.input_audio_transcription.completed",
                        "item_id": item_id,
                        "content_index": 0,
                        "transcript": text,
                        "usage": {"type": "duration",
                                  "seconds": round(len(raw) / 2 / max(rate, 1), 2)},
                    })
                except Exception as e:
                    logger.warning("realtime transcription failed: %s", str(e)[:200])
                    await ws.send_json({
                        "type": "conversation.item.input_audio_transcription.failed",
                        "item_id": item_id,
                        "error": {"type": "server_error",
                                  "message": str(e)[:300]},
                    })
                finally:
                    _context().manager.end()
            elif typ in ("session.finish", "session.close"):
                await ws.send_json({"type": "session.finished"})
                break
            # Unknown control events are ignored on purpose.
    except WebSocketDisconnect:
        logger.debug("realtime ASR client disconnected")
    except Exception as e:
        logger.warning("realtime socket error: %s", str(e)[:200])
        try:
            await ws.send_json({"type": "error", "error": {
                "type": "server_error", "message": str(e)[:300]}})
        except Exception as exc:
            suppressed(logger, "realtime_asr", exc)
    finally:
        if marked and live_sid:
            try:
                get_live_store().mark_socket(live_sid, -1)
            except Exception as exc:
                suppressed(logger, "realtime_asr", exc)
        _REALTIME_WS_CONNECTIONS = max(0, _REALTIME_WS_CONNECTIONS - 1)


@router.post("/v1/audio/translations")
async def translations(
    file: UploadFile = File(default=None),
    model: str = Form(default="whisper-1"),
):
    r = await transcribe(TranscriptionRequest(
        **_form_kwargs(file=file, model=model, translation=True)))
    if isinstance(r, dict) and "text" in r:
        return {"text": r["text"]}
    return r


@router.post("/v1/images/ocr")
async def ocr_endpoint(
    file: UploadFile = File(default=None),
    language: str = Form(default="auto"),
    model: str = Form(default="auto"),
    task: str = Form(default="ocr"),
):
    """OCR or image description with a selectable model.

    `model` is any installed id from `GET /v1/models/catalog` with kind `ocr`
    (`nemotron-ocr-0`, `granite-docling-258m`, `glm-ocr`,
    `paddleocr-vl-1.6`, `lightonocr-2-1b`, ...), or `auto` (default), which
    prefers the UI-aware GLM-OCR and falls back to Nemotron. `task=ocr` returns
    text; `task=describe` returns an image description and requires
    `qwen3-vl-2b`.
    """
    if file is None:
        return JSONResponse(status_code=400, content={"error": "missing file"})

    from unified.media.ocr_engine import OCRError, acquire_ocr_engine

    engine = acquire_ocr_engine(model)
    if task == "describe" and not engine.supports_describe:
        return JSONResponse(status_code=400, content={
            "error": "this model does not describe images",
            "detail": "use model=qwen3-vl-2b for task=describe"})
    if not engine.is_installed():
        return JSONResponse(status_code=503, content={
            "error": "OCR model not installed",
            "model": engine.model_id,
            "detail": f"Download {engine.model_id} from the Models tab, or run "
                      f"python pc/download_models.py {engine.model_id}"})

    loaded = await asyncio.to_thread(engine.init)
    if not loaded:
        return JSONResponse(status_code=503, content={
            "error": "OCR model failed to load",
            "model": engine.model_id,
            "detail": getattr(engine, "last_error", "") or "see server log"})

    try:
        # Save uploaded file to temp
        tmp = tempfile.NamedTemporaryFile(delete=False, suffix=os.path.splitext(file.filename or ".jpg")[1])
        content = await file.read()
        tmp.write(content)
        tmp.close()

        try:
            text = await asyncio.to_thread(engine.transcribe, tmp.name, language=language, task=task)
        finally:
            Path(tmp.name).unlink(missing_ok=True)

        # An empty transcription used to look like a success, which hid a real
        # engine bug behind HTTP 200s. Report it honestly instead.
        clean = (text or "").strip()
        if not clean:
            logger.warning("OCR returned no text (model=%s, task=%s)", engine.model_id, task)
        return {"text": text, "ok": bool(clean), "model": engine.model_id,
                "language": language, "task": task}
    except OCRError as e:
        # Inference failed: an error, not a blank page (which is ok=false, 200).
        logger.error("OCR inference failed: %s", e)
        return JSONResponse(status_code=502, content={
            "error": "OCR inference failed",
            "model": engine.model_id,
            "detail": str(e)[:300],
            "ok": False})
    except Exception as e:
        logger.error(f"OCR endpoint failed: {e}")
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/v1/documents/extract")
async def document_extract(
    file: UploadFile = File(default=None),
    password: str = Form(default=""),
    language: str = Form(default="auto"),
):
    """Extract text from txt/md/docx/pdf/image files."""
    if file is None:
        return JSONResponse(status_code=400, content={"error": "missing file"})
    try:
        from unified.media import document_extract as _de
        content = await file.read()
        result = _de.extract_bytes(content, file.filename or "document", password=password, language=language)
        text = result.get("text", "")
        suffix = ("." + (file.filename or "").rsplit(".", 1)[-1].lower()) if "." in (file.filename or "") else ""
        if not text.strip() and suffix not in (".txt", ".md", ".markdown", ".csv", ".log", ".rtf"):
            return JSONResponse(status_code=422, content={
                "error": "no text extracted",
                "detail": "the document may be scanned, encrypted, corrupt or unsupported",
                "method": result.get("method", ""),
                "filename": file.filename,
            })
        return {"text": text, "method": result.get("method", ""),
                "pages": result.get("pages", 0), "filename": file.filename}
    except Exception as e:
        logger.error(f"document extract failed: {e}")
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


@router.post("/transcribe")
async def transcribe_alias(
    file: UploadFile = File(...),
    language: str = Form(default=None),
    model: str = Form(default="whisper-1"),
    response_format: str = Form(default="json"),
    auto_split: bool = Form(default=True),
    request_id: str = Form(default=""),
    post_process: str = Form(default=""),
    post_process_lang: str = Form(default=""),
    post_process_operation: str = Form(default=""),
    action_extract: str = Form(default=""),
    ai_provider: str = Form(default=""),
    ai_model: str = Form(default=""),
):
    return await transcribe(TranscriptionRequest(**_form_kwargs(
        file=file, language=language, model=model,
        response_format=response_format, auto_split=auto_split,
        request_id=request_id, post_process=post_process,
        post_process_lang=post_process_lang,
        post_process_operation=post_process_operation,
        action_extract=action_extract, ai_provider=ai_provider,
        ai_model=ai_model,
    )))


@router.post("/v1/text/process")
async def text_process(
    text: str = Form(default=""),
    instruction: str = Form(default="cleanup"),
    target_lang: str = Form(default="sk"),
    operation: str = Form(default=""),  # summary, cleanup, grammar, list, translate, rewrite, meeting_notes
):
    """Post-process text using an external LLM provider (Ollama, LM Studio, public API, etc.).

    The PC server does NOT download or manage any text-generation model. Configure
    via env vars: LENSWRIGHT_LLM_PROVIDER, LENSWRIGHT_LLM_BASE_URL, LENSWRIGHT_LLM_API_KEY,
    LENSWRIGHT_LLM_MODEL, LENSWRIGHT_LLM_ENDPOINT.

    Default prompts per operation (overridable via LENSWRIGHT_PROMPT_<OPERATION> env var):
      summary, cleanup, grammar, list, translate, rewrite, meeting_notes
    """
    if not text.strip():
        return JSONResponse(status_code=400, content={"error": "missing text"})
    try:
        from unified.llm.llm_providers import ProviderUnavailable, process_with_external_llm
        try:
            result = await asyncio.to_thread(
                process_with_external_llm,
                text, instruction=instruction, target_lang=target_lang,
                operation=operation or None, strict=True,
            )
        except ProviderUnavailable as e:
            return JSONResponse(status_code=503, content={
                "error": "LLM provider unavailable",
                "detail": str(e)[:300]})
        cfg = {
            "provider": os.environ.get("LENSWRIGHT_LLM_PROVIDER", "none"),
            "model": os.environ.get("LENSWRIGHT_LLM_MODEL", "gemma4:12b"),
            "base_url": os.environ.get("LENSWRIGHT_LLM_BASE_URL", ""),
        }
        return {"text": result, "original": text, "instruction": instruction,
                "target_lang": target_lang, "operation": operation,
                "engine": "external-llm", "config": cfg}
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})


# ---------- text-to-speech ----------
class SpeechRequest(BaseModel):
    model: str | None = "supertonic-3"
    input: str = Field(min_length=1)
    voice: str | None = "0"
    response_format: str | None = "mp3"
    speed: float | None = Field(default=1.0, strict=True)


@router.post("/v1/audio/speech", responses={
    200: {"content": {"audio/mpeg": {"schema": {"type": "string", "format": "binary"}}},
          "description": "Synthesized speech audio"},
    400: {"description": "Bad request (missing input)"},
    422: {"description": "Validation error"},
})
def audio_speech(req: SpeechRequest):
    if not (req.input or "").strip():
        return JSONResponse(status_code=400, content={"error": "missing input"})
    model = (req.model or "supertonic-3").strip().lower()
    try:
        if model.startswith("kitten"):
            from unified.audio import kitten_tts as _kt
            if not _kt.is_installed():
                raise RuntimeError("kitten-tts not installed: pip install kittenml")
            # KittenTTS always produces WAV bytes. Label them as WAV even when
            # the caller asked for another format instead of mislabelling.
            data = _kt.synthesize_bytes(
                req.input, voice=req.voice or "Jasper",
                speed=req.speed or 1.0,
            )
            return Response(content=data, media_type="audio/wav",
                           headers={"Content-Disposition": 'attachment; filename="speech.wav"'})
        from unified.audio import tts_engine as _tts
        data, ctype = _tts.synthesize_bytes(
            req.input, voice=req.voice or "0",
            speed=req.speed or 1.0,
            fmt=req.response_format or "mp3",
        )
        return Response(content=data, media_type=ctype,
                       headers={"Content-Disposition": 'attachment; filename="speech.' +
                               (req.response_format or "mp3").lower().lstrip(".") + '"'})
    except Exception as e:
        err = str(e)[:300]
        try:
            from unified.audio import tts_engine as _tts2
            err = (_tts2.last_error() or err)[:300]
        except Exception as exc:
            suppressed(logger, "audio_speech", exc)
        status = 503 if any(s in err.lower() for s in (
            "not installed", "not found", "no such file", "missing",
            "unavailable")) else 500
        return JSONResponse(status_code=status, content={"error": err})


@router.get("/v1/audio/voices")
def audio_voices():
    try:
        from unified.audio import tts_engine as _tts
        voices = _tts.voices()
        engine = "supertonic-3"
        installed = _tts.is_installed()
    except Exception:
        voices, engine, installed = [], "supertonic-3", False
    try:
        from unified.audio import kitten_tts as _kt
        if _kt.is_installed():
            voices = voices + _kt.voices()
            engine = engine + "+kitten-tts"
            installed = True
    except Exception as exc:
        suppressed(logger, "audio_voices", exc)
    return {"voices": voices, "engine": engine, "installed": installed}


# ---------- webui ----------

@router.get("/webui", response_class=HTMLResponse)
def webui():
    for name in ("webui_unified.html", "webui.html"):
        p = HERE / name
        if p.exists():
            return p.read_text(encoding="utf-8", errors="ignore")
    return ('<h3>Unified Standalone</h3><ul>'
            '<li>POST /v1/images/generations|edits|inpaint|harmonize|upscale</li>'
            '<li>POST /v1/audio/transcriptions|translations</li></ul>')




# ---------- ffmpeg tools ----------

class ConvertRequest(BaseModel):
    preset: str = "mp4-h264"
    resize: str | None = None
    trim_start: float | None = None
    trim_end: float | None = None
    request_id: str | None = ""


class AudioConvertRequest(BaseModel):
    preset: str = "mp3-128"
    trim_start: float | None = None
    trim_end: float | None = None
    request_id: str | None = ""


class TrimRequest(BaseModel):
    start: float = 0.0
    end: float = 10.0
    request_id: str | None = ""


@router.get("/v1/ffmpeg/presets")
def _presets_route():
    return get_presets()


@router.post("/v1/ffmpeg/convert-video")
async def convert_video_endpoint(
    file: UploadFile = File(...),
    preset: str = Form(default="mp4-h264"),
    resize: str = Form(default=""),
    trim_start: str = Form(default=""),
    trim_end: str = Form(default=""),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})
    if len(content) > MAX_FILE_SIZE:
        return JSONResponse(status_code=413, content={"error": "File too large"})

    suffix = Path(file.filename or "video.mp4").suffix or ".mp4"
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)

        ts = float(trim_start) if trim_start.strip() else None
        te = float(trim_end) if trim_end.strip() else None

        out_path, info = await asyncio.to_thread(
            convert_video, Path(tmp), preset=preset,
            resize=resize.strip() or None,
            trim_start=ts, trim_end=te
        )

        out_data = await asyncio.to_thread(Path(out_path).read_bytes)
        out_b64 = base64.b64encode(out_data).decode()
        _ext = Path(out_path).suffix.lower() or ".bin"
        _kind = ("image" if _ext in (".jpg", ".jpeg", ".png", ".webp", ".avif") else
                 "audio" if _ext in (".mp3", ".m4a", ".aac", ".wav", ".opus", ".flac") else
                 "video")
        out_meta = _store_output(_kind, _ext, out_data, rid)

        try:
            Path(out_path).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_video_endpoint", exc)

        return {
            "file": out_b64,
            "outputs": [out_meta],
            "filename": Path(out_path).name,
            "elapsed": 0,
            "request_id": rid,
            "info": {
                "duration": info.get("format", {}).get("duration"),
                "size": info.get("format", {}).get("size"),
                "format": info.get("format", {}).get("format_name"),
            }
        }
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except RuntimeError as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_video_endpoint", exc)


@router.post("/v1/ffmpeg/convert-audio")
async def convert_audio_endpoint(
    file: UploadFile = File(...),
    preset: str = Form(default="mp3-128"),
    trim_start: str = Form(default=""),
    trim_end: str = Form(default=""),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})

    suffix = Path(file.filename or "audio.wav").suffix or ".wav"
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)

        ts = float(trim_start) if trim_start.strip() else None
        te = float(trim_end) if trim_end.strip() else None

        out_path, info = await asyncio.to_thread(
            convert_audio, Path(tmp), preset=preset,
            trim_start=ts, trim_end=te
        )

        out_data = await asyncio.to_thread(Path(out_path).read_bytes)
        out_b64 = base64.b64encode(out_data).decode()
        _ext = Path(out_path).suffix.lower() or ".bin"
        _kind = ("image" if _ext in (".jpg", ".jpeg", ".png", ".webp", ".avif") else
                 "audio" if _ext in (".mp3", ".m4a", ".aac", ".wav", ".opus", ".flac") else
                 "video")
        out_meta = _store_output(_kind, _ext, out_data, rid)

        try:
            Path(out_path).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_audio_endpoint", exc)

        return {
            "file": out_b64,
            "outputs": [out_meta],
            "filename": Path(out_path).name,
            "request_id": rid,
            "info": {
                "duration": info.get("format", {}).get("duration"),
                "size": info.get("format", {}).get("size"),
                "format": info.get("format", {}).get("format_name"),
            }
        }
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except RuntimeError as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_audio_endpoint", exc)


@router.post("/v1/ffmpeg/convert-image")
async def convert_image_endpoint(
    file: UploadFile = File(...),
    preset: str = Form(default="jpg-95"),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})
    suffix = Path(file.filename or "image.png").suffix or ".png"
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)
        out_path, info = await asyncio.to_thread(convert_image, Path(tmp), preset=preset)
        _raw = await asyncio.to_thread(Path(out_path).read_bytes)
        out_b64 = base64.b64encode(_raw).decode()
        _ext = Path(out_path).suffix.lower() or ".jpg"
        out_meta = _store_output("image", _ext, _raw, rid)
        try:
            Path(out_path).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_image_endpoint", exc)
        return {
            "file": out_b64,
            "outputs": [out_meta],
            "filename": Path(out_path).name,
            "request_id": rid,
            "info": {
                "size": info.get("format", {}).get("size"),
                "format": info.get("format", {}).get("format_name"),
            },
        }
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except RuntimeError as e:
        return JSONResponse(status_code=500, content={"error": str(e)[:200]})
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "convert_image_endpoint", exc)


_MEDIA_EXT_KINDS = {
    ".jpg": "image", ".jpeg": "image", ".png": "image", ".webp": "image",
    ".avif": "image",
    ".mp3": "audio", ".m4a": "audio", ".aac": "audio", ".wav": "audio",
    ".opus": "audio", ".flac": "audio",
}


def _media_output_kind(ext: str) -> str:
    return _MEDIA_EXT_KINDS.get(ext, "video")


async def _run_media_transform(file: UploadFile, rid: str, default_name: str,
                               transform, runtime_status: int = 500):
    """Read an upload, run an ffmpeg helper, store and clean up the result.

    The extract/trim/compress endpoints shared the same 40-line temp-file,
    base64, output-store and cleanup block; keep one implementation.
    """
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})

    suffix = Path(file.filename or default_name).suffix or ".mp4"
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)

        out_path, info = await asyncio.to_thread(transform, Path(tmp))
        out_data = await asyncio.to_thread(Path(out_path).read_bytes)
        out_b64 = base64.b64encode(out_data).decode()
        ext = Path(out_path).suffix.lower() or ".bin"
        out_meta = _store_output(_media_output_kind(ext), ext, out_data, rid)

        try:
            Path(out_path).unlink(missing_ok=True)
        except OSError as exc:
            logger.debug("cannot remove temp output %s: %s", out_path, exc)

        return {
            "file": out_b64,
            "outputs": [out_meta],
            "filename": Path(out_path).name,
            "request_id": rid,
            "info": {
                "duration": info.get("format", {}).get("duration"),
                "size": info.get("format", {}).get("size"),
            },
        }
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    except RuntimeError as e:
        return JSONResponse(status_code=runtime_status,
                            content={"error": str(e)[:200]})
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except OSError as exc:
            logger.debug("cannot remove temp upload %s: %s", tmp, exc)


@router.post("/v1/ffmpeg/extract-audio")
async def extract_audio_endpoint(
    file: UploadFile = File(...),
    format: str = Form(default="wav"),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    return await _run_media_transform(
        file, rid, "video.mp4",
        lambda path: extract_audio(path, audio_format=format))


@router.post("/v1/ffmpeg/trim")
async def trim_endpoint(
    file: UploadFile = File(...),
    start: float = Form(default=0.0),
    end: float = Form(default=10.0),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    return await _run_media_transform(
        file, rid, "media.mp4", lambda path: trim_media(path, start, end))


@router.post("/v1/ffmpeg/compress")
async def compress_endpoint(
    file: UploadFile = File(...),
    target_size_mb: float = Form(default=10.0),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    return await _run_media_transform(
        file, rid, "video.mp4",
        lambda path: compress_video(path, target_size_mb),
        runtime_status=400)


@router.post("/v1/ffmpeg/info")
async def media_info_endpoint(
    file: UploadFile = File(...),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})

    suffix = Path(file.filename or "media.mp4").suffix or ".mp4"
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)

        info = get_media_info(Path(tmp))
        return {"info": info, "request_id": rid}
    finally:
        try:
            if tmp:
                Path(tmp).unlink(missing_ok=True)
        except Exception as exc:
            suppressed(logger, "media_info_endpoint", exc)




@router.post("/v1/ffmpeg/run")
async def ffmpeg_run_endpoint(
    file: UploadFile = File(...),
    flags: str = Form(default=""),
    output_name: str = Form(default="output.mp4"),
    request_id: str = Form(default=""),
):
    rid = request_id or "req-" + uuid.uuid4().hex[:8]
    content = await file.read()
    if not content:
        return JSONResponse(status_code=400, content={"error": "Empty file"})

    import re as _re
    if _re.search(r"[;&|`$<>]", flags):
        return JSONResponse(status_code=400, content={"error": "invalid characters in flags"})
    toks = flags.split()
    if any(t == "-i" or t.startswith("-i") for t in toks):
        return JSONResponse(status_code=400, content={"error": "'-i' is not allowed in flags"})
    # Defense in depth: these flags let ffmpeg open or write arbitrary local
    # files (filters such as movie=/subtitles=/textfile=, attachment dumps,
    # pass logs) or address a path. The endpoint is for codec/quality tuning.
    file_opening = _re.compile(
        r"(movie|amovie|subtitles|textfile|fontfile|frei0r|ladspa)\s*=", _re.IGNORECASE)
    blocked_options = ("-attach", "-dump_attachment", "-passlogfile",
                       "-filter_script", "-filter_complex_script", "-stream_loop")
    for tok in toks:
        if tok.lower().startswith(blocked_options):
            return JSONResponse(status_code=400, content={
                "error": f"option not allowed in flags: {tok[:40]}"})
        if file_opening.search(tok):
            return JSONResponse(status_code=400, content={
                "error": "file-opening filters are not allowed in flags"})
        if _re.search(r"[\\/]|^[A-Za-z]:", tok) or ".." in tok:
            return JSONResponse(status_code=400, content={
                "error": f"paths are not allowed in flags: {tok[:60]}"})

    suffix = Path(file.filename or "media.mp4").suffix or ".mp4"
    tmp = None
    out_path = None
    try:
        with tempfile.NamedTemporaryFile(delete=False, suffix=suffix) as t:
            tmp = t.name
            t.write(content)

        oname = Path(output_name).name or "output.mp4"
        if not Path(oname).suffix:
            oname += suffix
        out_path = tempfile.NamedTemporaryFile(delete=False, suffix=Path(oname).suffix).name

        import shutil as _sh2
        ff = _sh2.which("ffmpeg") or "ffmpeg"
        cmd = [ff, "-y", "-i", tmp] + toks + [out_path]
        proc = await _run_process(cmd, capture_output=True, timeout=600)
        if proc.returncode != 0 or not Path(out_path).exists():
            err = (proc.stderr or b"").decode(errors="replace")[-500:]
            return JSONResponse(status_code=500, content={"error": "ffmpeg failed", "detail": err})

        out_data = await asyncio.to_thread(Path(out_path).read_bytes)
        out_b64 = base64.b64encode(out_data).decode()
        _ext = Path(out_path).suffix.lower() or ".bin"
        _kind = ("image" if _ext in (".jpg", ".jpeg", ".png", ".webp", ".avif") else
                 "audio" if _ext in (".mp3", ".m4a", ".aac", ".wav", ".opus", ".flac") else
                 "video")
        out_meta = _store_output(_kind, _ext, out_data, rid)

        return {
            "file": out_b64,
            "outputs": [out_meta],
            "filename": oname,
            "elapsed": 0,
            "request_id": rid,
            "engine": "ffmpeg",
        }
    finally:
        for pth in (tmp, out_path):
            try:
                if pth:
                    Path(pth).unlink(missing_ok=True)
            except Exception as exc:
                suppressed(logger, "ffmpeg_run_endpoint", exc)


class CleanupRequest(BaseModel):
    dry_run: bool = False
    include_cache: bool = True
    request_id: str = ""


class CadRequest(BaseModel):
    """Text-to-CAD input (see unified.media.cad_tools)."""
    prompt: str = ""
    format: str = "glb"          # glb | stl | step | obj
    model: str = ""             # LLM override; "" = configured provider
    timeout: int = 300
    request_id: str = ""


@router.post("/v1/3d/generate")
async def generate_3d(req: CadRequest):
    """Write a build123d script with the LLM, run it, return the 3D artifact.

    The CAD runtime is optional: without it the answer is an honest 503.
    """
    from unified.media import cad_tools

    if not req.prompt.strip():
        return JSONResponse(status_code=400, content={"error": "missing prompt"})
    fmt = (req.format or "glb").strip().lower()
    if fmt not in cad_tools.FORMATS:
        return JSONResponse(status_code=400, content={
            "error": f"unsupported format: {fmt}",
            "detail": "supported: " + ", ".join(sorted(cad_tools.FORMATS))})
    missing = cad_tools.runtime_error()
    if missing:
        return JSONResponse(status_code=503, content={"error": "will not load", "detail": missing})

    rid = req.request_id or f"req-{uuid.uuid4().hex[:8]}"
    from unified.llm import llm_providers

    try:
        reply, provider, used_model = await asyncio.to_thread(
            llm_providers.chat_completion,
            cad_tools.build_prompt(req.prompt),
            model=req.model or None,
            temperature=0.2,
            max_tokens=2048,
        )
    except Exception as e:
        return JSONResponse(status_code=503, content={
            "error": "LLM unavailable", "detail": str(e)[:300]})

    code = cad_tools.extract_code(reply)
    if code is None:
        return JSONResponse(status_code=502, content={
            "error": "the model did not return a CAD script",
            "reply": (reply or "")[:800]})

    out = Path(tempfile.gettempdir()) / f"lenswright-cad-{rid}-{uuid.uuid4().hex[:6]}{cad_tools.FORMATS[fmt]}"
    try:
        ok, detail = await asyncio.to_thread(cad_tools.run_script, code, out, fmt, req.timeout)
        if not ok:
            return JSONResponse(status_code=500, content={
                "error": "CAD script failed", "detail": detail, "script": code})
        data = await asyncio.to_thread(out.read_bytes)
    finally:
        out.unlink(missing_ok=True)

    meta = _store_output("file", cad_tools.FORMATS[fmt], data, rid, stem=f"cad-{fmt}")
    return {
        "request_id": rid,
        "engine": "build123d",
        "provider": provider,
        "model": used_model,
        "script": code,
        "artifact": meta,
        "outputs": [meta] if meta else [],
    }


@router.post("/v1/cleanup")
def cleanup_endpoint(req: CleanupRequest | None = None):
    """Delete produced outputs (or only report what a delete would remove).

    The WebUI's "Preview cleanup" sends {"dry_run": true}; it must never
    delete anything.
    """
    opts = req or CleanupRequest()
    rid = opts.request_id or "req-" + uuid.uuid4().hex[:8]
    dry = opts.dry_run
    removed = 0
    freed = 0
    root = _context().output_dir()
    try:
        if root.exists():
            for p in root.rglob("*"):
                if not p.is_file():
                    continue
                try:
                    size = p.stat().st_size
                except OSError:
                    size = 0
                if dry:
                    removed += 1
                    freed += size
                    continue
                try:
                    p.unlink()
                    removed += 1
                    freed += size
                except OSError as exc:
                    suppressed(logger, "cleanup_endpoint", exc)
            if not dry:
                for d in sorted(root.rglob("*"), reverse=True):
                    if d.is_dir():
                        try:
                            d.rmdir()
                        except OSError:
                            pass  # not empty or already gone
    except Exception as e:
        logger.warning("cleanup outputs failed: %s", e)
    # Model caches are only released by a real cleanup, never by a preview.
    if opts.include_cache and not dry:
        try:
            import gc
            _WHISPER_CACHE.clear()
            try:
                import torch
                if torch.cuda.is_available():
                    torch.cuda.empty_cache()
                    torch.cuda.ipc_collect()
            except Exception as exc:
                suppressed(logger, "cleanup_endpoint", exc)
            try:
                from unified.media import ocr_engine as _ocr
                _ocr.reset_ocr_engine()
            except Exception as exc:
                suppressed(logger, "cleanup_endpoint", exc)
            gc.collect()
            gc.collect()
            # Force the OS to reclaim Python's retained memory. Python's
            # allocator does not return large blocks to the OS on its own,
            # so a process that loaded a multi-GB model keeps ~all of it
            # even after the weights are released. Best-effort, no-op on
            # failure.
            try:
                import ctypes
                if os.name == "nt":
                    ctypes.windll.kernel32.SetProcessWorkingSetSize(
                        ctypes.windll.kernel32.GetCurrentProcess(), -1, -1)
                else:
                    ctypes.CDLL("libc.so.6").malloc_trim(0)
            except Exception as exc:
                suppressed(logger, "cleanup_endpoint", exc)
        except Exception as exc:
            suppressed(logger, "cleanup_endpoint", exc)
    result = {"request_id": rid, "engine": "cleanup", "bytes": freed,
              "dry_run": dry, "deleted": 0 if dry else removed}
    if dry:
        result["would_remove"] = removed
    else:
        result["removed"] = removed
    return result


# ---------- jobs (progress / cancel) ----------

@router.get("/v1/jobs")
def list_jobs():
    with _JOBS_LOCK:
        items = [dict(j) for j in _JOBS.values()]
    items.sort(key=lambda j: j.get("started", 0), reverse=True)
    return {"count": len(items), "jobs": items[:50]}


@router.get("/v1/jobs/{rid}")
def get_job(rid: str):
    snap = _job_snapshot(rid)
    if snap.get("state") == "unknown":
        return JSONResponse(status_code=404, content={"error": "unknown job"})
    return snap


@router.post("/v1/jobs/{rid}/cancel")
def cancel_job(rid: str):
    with _JOBS_LOCK:
        job = _JOBS.get(rid)
        if not job:
            return JSONResponse(status_code=404, content={"error": "unknown job"})
        if job["state"] not in ("running", "queued"):
            return {"id": rid, "state": job["state"], "cancelled": False}
        job["cancel"] = True
    logger.info("job %s: cancel requested", rid)
    return {"id": rid, "state": "cancelling", "cancelled": True}


# ---------- live transcription sessions ----------

# Imported here, next to the routes that use them.
from unified.audio.live_session import (  # noqa: E402
    BadSource, SessionClosed, UnknownSession,
)


class LiveSessionCreate(BaseModel):
    language: str = ""
    model: str = "turbo"
    label: str = ""


class LiveAppend(BaseModel):
    source: str
    text: str = ""
    item_id: str = ""
    elapsed_ms: int = 0


_LIVE_STORE = None


def get_live_store():
    """Return the process-wide live session store.

    The store is rebound whenever the server's OUTPUT_DIR changes, so it never
    writes transcript files to a stale location (and tests that monkeypatch
    OUTPUT_DIR stay independent of each other).
    """
    global _LIVE_STORE
    from unified.audio.live_session import LiveSessionStore
    output_dir = Path(_context().output_dir())
    if _LIVE_STORE is None or Path(_LIVE_STORE.output_dir) != output_dir:
        _LIVE_STORE = LiveSessionStore(output_dir)
    return _LIVE_STORE


def _live_error(exc: Exception):
    """Map live-session exceptions to ``{"error", "detail"}`` HTTP responses."""
    if isinstance(exc, UnknownSession):
        status, code = 404, "unknown session"
    elif isinstance(exc, BadSource):
        status, code = 400, "bad source"
    elif isinstance(exc, SessionClosed):
        status, code = 409, "session closed"
    else:
        raise exc
    return JSONResponse(status_code=status,
                        content={"error": code, "detail": str(exc)})


@router.post("/v1/live/sessions")
def live_session_create(body: LiveSessionCreate):
    return get_live_store().create(
        language=body.language, model=body.model, label=body.label)


@router.post("/v1/live/sessions/{sid}/append")
def live_session_append(sid: str, body: LiveAppend):
    try:
        return get_live_store().append(
            sid, body.source, body.text, body.item_id, body.elapsed_ms)
    except (UnknownSession, BadSource, SessionClosed) as e:
        return _live_error(e)


@router.post("/v1/live/sessions/{sid}/close")
def live_session_close(sid: str):
    try:
        result = get_live_store().close(sid)
    except (UnknownSession, BadSource, SessionClosed) as e:
        return _live_error(e)
    return result


@router.get("/v1/live/sessions/{sid}")
def live_session_status(sid: str):
    try:
        return get_live_store().status(sid)
    except (UnknownSession, BadSource, SessionClosed) as e:
        return _live_error(e)


# ---------- outputs ----------

MAX_OUTPUT_REL_BYTES = 1024
MAX_OUTPUT_SEGMENT_BYTES = 255
@router.get("/v1/outputs")
def list_outputs(limit: int = 200):
    files = []
    if _context().output_dir().is_dir():
        for p in sorted(_context().output_dir().rglob("*"), key=lambda x: x.stat().st_mtime,
                        reverse=True):
            if not p.is_file():
                continue
            rel = p.relative_to(_context().output_dir()).as_posix()
            st = p.stat()
            files.append({
                "name": p.name,
                "kind": p.parent.name,
                "size": st.st_size,
                "mtime": int(st.st_mtime),
                "path": rel,
                "url": f"/v1/outputs/{rel}",
            })
            if len(files) >= max(1, min(limit, 1000)):
                break
    return {"dir": str(_context().output_dir()), "count": len(files), "files": files}


@router.get("/v1/outputs/{rel:path}")
def get_output(rel: str):
    try:
        target = _output_path(rel)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    try:
        is_file = target.is_file()
    except OSError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    if not is_file:
        return JSONResponse(status_code=404, content={"error": "not found"})
    try:
        return FileResponse(target, filename=target.name)
    except OSError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})


@router.delete("/v1/outputs/{rel:path}")
def delete_output(rel: str):
    try:
        target = _output_path(rel)
    except ValueError as e:
        return JSONResponse(status_code=400, content={"error": str(e)})
    try:
        is_file = target.is_file()
    except OSError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    if not is_file:
        return JSONResponse(status_code=404, content={"error": "not found"})
    try:
        target.unlink()
    except FileNotFoundError:
        return JSONResponse(status_code=404, content={"error": "not found"})
    except OSError as e:
        return JSONResponse(status_code=400, content={"error": str(e)[:200]})
    return {"removed": rel}


@router.post("/v1/outputs/open")
def open_outputs():
    """Reveal the folder in the OS file manager (local desktop use only)."""
    _context().output_dir().mkdir(parents=True, exist_ok=True)
    try:
        if os.name == "nt":
            os.startfile(str(_context().output_dir()))  # type: ignore[attr-defined]
        elif sys.platform == "darwin":
            import subprocess
            subprocess.Popen(["open", str(_context().output_dir())])
        else:
            import subprocess
            subprocess.Popen(["xdg-open", str(_context().output_dir())])
        return {"opened": str(_context().output_dir())}
    except Exception as e:
        return JSONResponse(status_code=500, content={"error": f"cannot open: {e}"})


# ---------- model install/uninstall (PC) ----------



class InstallRequest(BaseModel):
    id: str = ""




# Public capability name for other modules (unified_server).
transcribe_with_whisper = _transcribe_with_whisper
