"""Model finder (HuggingFace search) + custom model add + delete.

Security rule: add/delete work exclusively under models/.
Delete refuses to remove a catalog model (use /v1/models/uninstall for that),
so an accidental click cannot remove 19 GB of base weights.
"""

import logging
import os
import shutil
import threading
import urllib.parse
import urllib.request
from pathlib import Path
from unified.error_log import suppressed
from .. import runtime_paths

logger = logging.getLogger(__name__)

HERE = Path(__file__).resolve().parent.parent.parent
MODELS_DIR = runtime_paths.models_dir()
# A user-supplied URL is streamed to disk; without a cap one request could
# fill the drive. Override with LENSWRIGHT_MAX_MODEL_GB.
MAX_DOWNLOAD_BYTES = int(float(os.environ.get("LENSWRIGHT_MAX_MODEL_GB", "64")) * 1024 ** 3)

_search_state: dict = {}


def _hf_get(url: str, timeout=20):
    req = urllib.request.Request(url, headers={"User-Agent": "odysseus-unified"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        import json as _json
        return _json.loads(r.read().decode())


def search_hf(query: str, limit: int = 20, filter_task: str = "") -> dict:
    """Search models on HuggingFace (server-side, no CORS issues)."""
    q = (query or "").strip()
    params = {"search": q, "limit": str(max(1, min(50, limit))), "full": "false"}
    if filter_task:
        params["filter"] = filter_task
    url = "https://huggingface.co/api/models?" + urllib.parse.urlencode(params)
    try:
        data = _hf_get(url)
    except Exception as e:
        raise RuntimeError(f"HF search failed: {e}")
    out = []
    for m in data if isinstance(data, list) else []:
        out.append({
            "id": m.get("id") or m.get("modelId", ""),
            "downloads": m.get("downloads", 0),
            "likes": m.get("likes", 0),
            "pipeline_tag": m.get("pipeline_tag", ""),
            "library": m.get("library_name", ""),
            "tags": (m.get("tags") or [])[:8],
            "gated": bool(m.get("gated")),
        })
    return {"query": q, "count": len(out), "models": out}


_TASK_GROUPS = ("TASKS", "UPSCALE_TASKS", "VLM_TASKS", "AUDIO_TASKS",
                "OCR_TASKS", "RESTORATION_TASKS")


def _catalog_tasks() -> list:
    try:
        import download_models as dm
    except Exception:
        return []
    tasks = []
    for group in _TASK_GROUPS:
        tasks.extend(getattr(dm, group, []) or [])
    return tasks


def _catalog_ids() -> set:
    return {t["id"] for t in _catalog_tasks() if t.get("id")}


def _catalog_targets() -> set:
    return {t["target"] for t in _catalog_tasks() if t.get("target")}


def _custom_dirs() -> list:
    """Directories under models/ that are not registered in models.json or the catalog."""
    import json as _json
    known = set()
    try:
        cfg = _json.loads((HERE / "models.json").read_text(encoding="utf-8"))
        for prof in (cfg.get("models") or {}).values():
            p = prof.get("path") or prof.get("file")
            if p:
                known.add(Path(p).parts[-2] if Path(p).is_file() else Path(p).name)
    except Exception as exc:
        logger.debug("models.json not readable: %s", exc)
    # Catalog models (download_models.py) are also not "custom".
    known.update(_catalog_targets())
    out = []
    if not MODELS_DIR.is_dir():
        return out
    for d in sorted(MODELS_DIR.iterdir()):
        if not d.is_dir() or d.name.startswith(".") or d.name in known:
            continue
        size = sum(f.stat().st_size for f in d.rglob("*") if f.is_file())
        out.append({"name": d.name, "path": str(d), "size_gb": round(size / 1e9, 2)})
    return out


def custom_models() -> dict:
    return {"models": _custom_dirs(), "models_dir": str(MODELS_DIR)}


def start_add(repo_id: str, name: str = "") -> dict:
    rid = (repo_id or "").strip()
    if "/" not in rid:
        raise ValueError("repo_id must look like 'owner/name'")
    target_name = (name or rid.split("/")[-1]).replace("..", "").replace("/", "_").strip()
    if not target_name:
        raise ValueError("empty model name")
    key = f"custom:{target_name}"
    st = _search_state.get(key, {})
    if st.get("state") == "downloading":
        return {"id": target_name, "state": "downloading", "already_running": True}
    _search_state[key] = {"state": "downloading", "progress": 1, "error": ""}
    threading.Thread(target=_run_add, args=(rid, target_name, key), daemon=True).start()
    return {"id": target_name, "repo_id": rid, "state": "downloading"}


def _safe_file_name(url: str) -> str:
    """Last path segment of a URL as a plain file name (never `..` or a path)."""
    name = urllib.parse.unquote(urllib.parse.urlparse(url).path.rsplit("/", 1)[-1])
    name = Path(name).name
    return name if name not in ("", ".", "..") else "model.bin"


def start_add_url(url: str, name: str = "", kind: str = "custom") -> dict:
    """Direct URL (GGUF/ONNX/bin/safetensors) — same contract as Android."""
    u = (url or "").strip()
    if not (u.startswith(("http://", "https://"))):
        raise ValueError("url must be http(s)")
    file_name = _safe_file_name(u)
    target_name = (name or file_name.rsplit(".", 1)[0])
    target_name = target_name.replace("..", "").replace("/", "_").replace("\\", "_").strip()
    if not target_name:
        raise ValueError("empty model name")
    if target_name in _catalog_ids():
        raise ValueError(f"'{target_name}' is a catalog model; use /v1/models/install")
    key = f"custom:{target_name}"
    if _search_state.get(key, {}).get("state") == "downloading":
        return {"id": target_name, "state": "downloading", "already_running": True}
    _search_state[key] = {"state": "downloading", "progress": 1, "error": ""}
    threading.Thread(
        target=_run_add_url, args=(u, target_name, file_name, key, kind), daemon=True
    ).start()
    return {"id": target_name, "url": u, "kind": kind, "state": "downloading"}


def _run_add_url(url: str, target_name: str, file_name: str, key: str, kind: str):
    part = None
    dest = None
    try:
        from unified.http.url_guard import require_http_url
        url = require_http_url(url, field="model url")
        dest_dir = MODELS_DIR / target_name
        dest_dir.mkdir(parents=True, exist_ok=True)
        dest = dest_dir / file_name
        part = dest_dir / (file_name + ".part")
        req = urllib.request.Request(url, headers={"User-Agent": "odysseus-unified"})
        with urllib.request.urlopen(req, timeout=60) as r, open(part, "wb") as f:
            total = int(r.headers.get("Content-Length") or 0)
            done = 0
            while True:
                chunk = r.read(1024 * 256)
                if not chunk:
                    break
                done += len(chunk)
                if done > MAX_DOWNLOAD_BYTES:
                    raise ValueError(
                        f"download exceeds the {MAX_DOWNLOAD_BYTES / 1024 ** 3:.0f} GB cap "
                        "(set LENSWRIGHT_MAX_MODEL_GB to raise it)")
                f.write(chunk)
                if total:
                    _search_state[key] = {
                        "state": "downloading",
                        "progress": max(1, int(done * 100 / total)),
                        "error": "",
                    }
        if dest.exists():
            dest.unlink()
        part.rename(dest)
        _search_state[key] = {"state": "done", "progress": 100, "error": ""}
        logger.info("custom url model %s ready (%s)", target_name, kind)
    except Exception as e:
        logger.warning("add url %s failed: %s", url, e)
        _search_state[key] = {"state": "error", "progress": 0, "error": str(e)[:300]}
        for leftover in (part, dest):
            try:
                if leftover is not None:
                    leftover.unlink(missing_ok=True)
            except Exception as exc:
                suppressed(logger, "_run_add_url", exc)


def _run_add(repo_id: str, target_name: str, key: str):
    try:
        from huggingface_hub import snapshot_download
        dest = MODELS_DIR / target_name
        dest.mkdir(parents=True, exist_ok=True)
        allow = ["*.json", "*.safetensors", "*.txt", "*.model", "*.bin",
                 "tokenizer/*", "scheduler/*", "text_encoder/*", "text_encoder_2/*",
                 "vae/*", "unet/*", "transformer/*", "feature_extractor/*",
                 "preprocessor_config.json", "*.jinja"]
        logger.info("adding custom model %s -> %s", repo_id, dest)
        snapshot_download(repo_id, local_dir=str(dest), allow_patterns=allow)
        _search_state[key] = {"state": "done", "progress": 100, "error": ""}
        logger.info("custom model %s ready", target_name)
    except Exception as e:
        logger.warning("add %s failed: %s", repo_id, e)
        _search_state[key] = {"state": "error", "progress": 0, "error": str(e)[:300]}


def add_state(name: str) -> dict:
    return _search_state.get(f"custom:{name}", {"state": "idle", "progress": 0, "error": ""})


def delete_custom(name: str) -> dict:
    """Delete models/<name>. Refuses catalog models and paths outside models/."""
    if not name or "/" in name or "\\" in name or name in (".", ".."):
        raise ValueError("invalid model name")
    if name in _catalog_ids() or name in _catalog_targets():
        raise ValueError("catalog model: use /v1/models/uninstall instead")
    target = (MODELS_DIR / name).resolve()
    guard = MODELS_DIR.resolve()
    if guard not in target.parents:
        raise ValueError("refusing to delete outside models/")
    if not target.is_dir():
        raise KeyError(f"model directory not found: {name}")
    shutil.rmtree(target)
    _search_state.pop(f"custom:{name}", None)
    logger.info("deleted custom model %s", target)
    return {"name": name, "removed": not target.exists()}
