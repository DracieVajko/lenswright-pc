"""Diagnostic export preview with conservative redaction.

There is no upload endpoint. The preview shows exactly what a future consented
upload would contain: device capabilities, runtime inventory and Doctor status.
Prompts, images, outputs, absolute paths, hostnames and model weights are
excluded. A human must review the preview before any upload is added.
"""
from __future__ import annotations

import json
import platform
import re
from pathlib import Path
from typing import Any

EXCLUDED_FIELDS = (
    "prompts",
    "negative prompts",
    "input images",
    "output images",
    "masks",
    "model weights",
    "absolute paths",
    "hostnames",
    "user names",
)


_ABS_PATH = re.compile(r'(?:[A-Za-z]:[\\/][^\s"\']*|(?<![\w:])/[^\s"\']+)')


def _clean_text(value: Any) -> Any:
    if not isinstance(value, str):
        return value
    home = str(Path.home())
    user = platform.node()
    text = value.replace(home, "<home>")
    if user:
        text = text.replace(user, "<host>")
    return _ABS_PATH.sub("<path>", text)


def _clean(value: Any) -> Any:
    if isinstance(value, dict):
        return {key: _clean(item) for key, item in value.items()}
    if isinstance(value, list):
        return [_clean(item) for item in value]
    return _clean_text(value)


def build_preview(
    profile: dict[str, Any],
    doctor: dict[str, Any],
    runtimes: list[dict[str, Any]],
    consent: bool = False,
) -> dict[str, Any]:
    memory = profile.get("memory") or {}
    gpus = []
    for gpu in profile.get("gpus") or []:
        if not isinstance(gpu, dict):
            continue
        gpus.append({
            "vendor": gpu.get("vendor"),
            "name": gpu.get("name"),
            "dedicated_vram_gb": gpu.get("dedicated_vram_gb"),
            "free_vram_gb": gpu.get("free_vram_gb"),
        })
    bundle = {
        "schema_version": "1.0",
        "consent": bool(consent),
        "device": {
            "platform": profile.get("platform"),
            "os": {
                "system": (profile.get("os") or {}).get("system"),
                "release": (profile.get("os") or {}).get("release"),
                "machine": (profile.get("os") or {}).get("machine"),
            },
            "cpu": {
                "architecture": (profile.get("cpu") or {}).get("architecture"),
                "logical_cores": (profile.get("cpu") or {}).get("logical_cores"),
            },
            "memory": {
                "total_gb": memory.get("total_gb"),
                "available_gb": memory.get("available_gb"),
            },
            "gpus": gpus,
            "storage": {
                "free_gb": (profile.get("storage") or {}).get("free_gb"),
            },
        },
        "runtimes": [
            {
                "runtime_id": row.get("runtime_id"),
                "installed": row.get("installed"),
                "support_level": row.get("support_level"),
                "validated": row.get("validated", False),
            }
            for row in runtimes
        ],
        "doctor": {
            "overall": doctor.get("overall"),
            "counts": doctor.get("counts"),
            "checks": [
                {
                    "id": row.get("id"),
                    "status": row.get("status"),
                    "evidence": row.get("evidence"),
                }
                for row in doctor.get("checks") or []
            ],
        },
        "excluded": list(EXCLUDED_FIELDS),
        "upload_enabled": False,
        "note": "preview only; nothing is uploaded and no prompt or image is included",
    }
    cleaned = _clean(bundle)
    cleaned["preview_json"] = json.dumps(cleaned, indent=2, ensure_ascii=False)
    return cleaned
