"""Filesystem locations for large runtime data kept outside the source tree.

Model weights and engine packages are never committed. By default they live
under ``pc/models`` and ``data/runtime-packages`` next to the source checkout,
but a deployment can point ``LENS_MODELS_DIR`` (alias ``LW_MODELS_DIR``) at a
shared cache such as ``D:\\AI\\Models``. Android has no such environment and
always uses app-private storage.
"""
from __future__ import annotations

import os
from pathlib import Path

# ``unified/runtime_paths.py`` -> ``pc/`` (the directory holding ``models``).
PACKAGE_ROOT = Path(__file__).resolve().parent.parent

DEFAULT_MODELS_DIR = PACKAGE_ROOT / "models"

MODELS_DIR_ENV = "LENS_MODELS_DIR"
LEGACY_MODELS_DIR_ENV = "LW_MODELS_DIR"


def models_dir() -> Path:
    """Return the configured model cache directory (created on demand)."""
    raw = os.environ.get(MODELS_DIR_ENV) or os.environ.get(LEGACY_MODELS_DIR_ENV)
    if raw and raw.strip():
        return Path(raw).expanduser().resolve()
    return DEFAULT_MODELS_DIR


def ensure_models_dir() -> Path:
    path = models_dir()
    path.mkdir(parents=True, exist_ok=True)
    return path


def models_source() -> str:
    """Human-readable description of where models come from (for diagnostics)."""
    if os.environ.get(MODELS_DIR_ENV) or os.environ.get(LEGACY_MODELS_DIR_ENV):
        return f"{models_dir()} (from {MODELS_DIR_ENV})"
    return str(models_dir())
