"""One app-owned place for the engines' temporary files.

Every ``tempfile`` call of the Python engines lands in
``<system temp>/lenswright-tmp`` (or ``LENSWRIGHT_TEMP_ROOT/lenswright-tmp``),
so nothing is left under a bare ``tmp…`` name. On start, entries there older
than a day are removed: no running task keeps a file that long untouched.
The Settings button of the desktop app removes the same folder.
"""
from __future__ import annotations

import os
import shutil
import tempfile
import time
from pathlib import Path

FOLDER = "lenswright-tmp"
MAX_AGE = 24 * 60 * 60


def root() -> Path:
    base = os.environ.get("LENSWRIGHT_TEMP_ROOT") or tempfile.gettempdir()
    return Path(base) / FOLDER


def sweep(area: Path, max_age: float = MAX_AGE, now: float | None = None) -> int:
    """Remove entries of ``area`` older than ``max_age``; links stay untouched.

    Returns how many were removed. Files in use are skipped quietly.
    """
    now = time.time() if now is None else now
    removed = 0
    try:
        entries = list(os.scandir(area))
    except OSError:
        return 0
    for entry in entries:
        try:
            if entry.is_symlink() or getattr(entry, "is_junction", lambda: False)():
                continue
            if now - entry.stat(follow_symlinks=False).st_mtime < max_age:
                continue
            if entry.is_dir(follow_symlinks=False):
                shutil.rmtree(entry.path)
            else:
                os.remove(entry.path)
            removed += 1
        except OSError:
            continue
    return removed


def install() -> Path:
    """Point ``tempfile`` at the app's own folder and clear old leftovers."""
    area = root()
    area.mkdir(parents=True, exist_ok=True)
    sweep(area)
    tempfile.tempdir = str(area)
    return area
