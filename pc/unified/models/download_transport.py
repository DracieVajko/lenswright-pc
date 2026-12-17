"""Report which Hugging Face download transports work on this machine.

Independent implementation of the capability idea used by other local model
managers: tell the caller up front whether HTTP or Xet can be used, why not,
and whether partial files can be resumed. It never downloads anything and
never reads a token.
"""
from __future__ import annotations
import logging
logger = logging.getLogger(__name__)

import importlib.util
import shutil
from pathlib import Path

# Plain HTTPS downloads are capped by huggingface_hub for very large files.
HTTP_MAX_FILE_BYTES = 50 * 1000 * 1000 * 1000


def _hub_version() -> str:
    try:
        from importlib.metadata import version
        return version("huggingface_hub")
    except Exception:
        return "unknown"


def _partials_resumable() -> bool:
    """huggingface_hub >= 1.18 no longer writes resumable incomplete files."""
    raw = _hub_version()
    try:
        major, minor = (int(x) for x in raw.split(".")[:2])
    except Exception:
        return True
    return (major, minor) < (1, 18)


def _disk_reason() -> str | None:
    try:
        target = Path.home()
        free = shutil.disk_usage(target).free
        if free < 2 * 1024 ** 3:
            return f"Less than 2 GB free on {target.drive or target}; downloads may fail."
    except OSError as exc:
        logger.debug("disk space check failed: %s", exc)
    return None


def preflight_bytes(
    *,
    largest_file_bytes: int | None = None,
    needed_gb: float | None = None,
    free_gb: float | None = None,
) -> dict:
    """Decide before a download starts whether it can succeed.

    Checks disk first (cheap, always known), then whether any transport can
    carry the largest file. Returns a reason instead of raising so the UI can
    disable Install and show why.
    """
    if needed_gb is not None and free_gb is not None and needed_gb > free_gb:
        return {
            "ok": False,
            "transport": None,
            "reason": (
                f"Not enough disk space: need {needed_gb:.1f} GB, "
                f"only {free_gb:.1f} GB free."
            ),
        }
    caps = transport_capabilities(largest_file_bytes=largest_file_bytes)
    http = caps.get("http") or {}
    xet = caps.get("xet") or {}
    if xet.get("available"):
        transport = "xet"
    elif http.get("available"):
        transport = "http"
    else:
        reasons = []
        for name in ("http", "xet"):
            reason = (caps.get(name) or {}).get("reason")
            if reason:
                reasons.append(reason)
        return {
            "ok": False,
            "transport": None,
            "reason": " ".join(reasons) or "No download transport is available.",
        }
    return {"ok": True, "transport": transport, "reason": None}


def transport_capabilities(largest_file_bytes: int | None = None) -> dict:
    """Return HTTP/Xet availability, reasons and the resolved auto choice."""
    xet_reason = None
    if importlib.util.find_spec("hf_xet") is None:
        xet_reason = "Xet transport is unavailable because hf_xet is not installed."
    xet_available = xet_reason is None

    http_reason = None
    if largest_file_bytes is not None and largest_file_bytes > HTTP_MAX_FILE_BYTES:
        http_reason = (
            f"HTTP is capped for files over {HTTP_MAX_FILE_BYTES // 10**9} GB; "
            "use the Xet transport or a smaller quantization."
        )
    disk = _disk_reason()
    if disk and http_reason is None:
        http_reason = disk

    auto = "xet" if xet_available else "http"
    return {
        "http": {"available": http_reason is None, "reason": http_reason},
        "xet": {"available": xet_available, "reason": xet_reason},
        "auto_resolves_to": auto,
        "auto_reason": xet_reason if not xet_available else None,
        "partials_resumable": _partials_resumable(),
        "huggingface_hub": _hub_version(),
    }
