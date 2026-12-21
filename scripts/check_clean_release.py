#!/usr/bin/env python3
"""Refuse a Lenswright release that bundles local engines/models or secrets.

The app is shipped as a bare binary (plus icon); inference engines and model
weights are downloaded on demand by the runtime catalog. This guard checks
both tracked repository files and any release archive passed on the command
line.
"""
from __future__ import annotations

import subprocess
import sys
import zipfile
from pathlib import Path

BAD_SUFFIXES = (
    ".gguf", ".onnx", ".onnx.data", ".safetensors", ".pt", ".pth", ".ckpt",
    ".dll", ".so", ".dylib", ".litertlm", ".tflite", ".bin",
)
BAD_DIR_PREFIXES = (
    "models/", "pc/models/", "rust/models/", "model_weights/",
    "pc/runtime_packages/", "runtime-packages/", "jniLibs/",
    ".venv/", "pc/.venv/", ".tools/", "pc/.tools/", "node_modules/",
)
BAD_DIR_INNER = ("/runtime_packages/", "/runtime-packages/", "/jniLibs/", "/node_modules/")
ALLOWED_ARCHIVE_SUFFIXES = (".exe", ".ico", ".png", ".svg", ".txt", ".md", ".json")


def tracked_files(root: Path) -> list[str]:
    out = subprocess.run(
        ["git", "ls-files"], cwd=root, capture_output=True, text=True, check=True
    ).stdout
    return [line.strip() for line in out.splitlines() if line.strip()]


def check_tracked(root: Path) -> list[str]:
    problems: list[str] = []
    for rel in tracked_files(root):
        low = rel.lower()
        if low.startswith(BAD_DIR_PREFIXES) or any(part in low for part in BAD_DIR_INNER):
            problems.append(f"tracked runtime/model path: {rel}")
            continue
        if low.endswith(BAD_SUFFIXES) and not low.startswith("testdata/"):
            problems.append(f"tracked engine/model binary: {rel}")
        if low.endswith(("keystore.properties", "settings.local.json", "models.json")):
            problems.append(f"tracked local config/secret: {rel}")
    return problems


def check_archive(path: Path) -> list[str]:
    problems: list[str] = []
    if path.suffix.lower() == ".zip":
        with zipfile.ZipFile(path) as zf:
            names = zf.namelist()
        for name in names:
            low = name.lower()
            if low.endswith("/"):
                continue
            if any(low.endswith(s) for s in BAD_SUFFIXES):
                problems.append(f"archive contains engine/model binary: {name}")
            elif low.endswith(".exe") and not low.endswith("lenswright.exe"):
                problems.append(f"archive contains unexpected executable: {name}")
            elif not low.endswith(ALLOWED_ARCHIVE_SUFFIXES):
                problems.append(f"archive contains unexpected file: {name}")
    return problems


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    problems = check_tracked(root)
    for arg in sys.argv[1:]:
        p = Path(arg)
        if not p.is_file():
            problems.append(f"missing release artifact: {p}")
            continue
        problems.extend(check_archive(p))
    if problems:
        print("CLEAN RELEASE CHECK FAILED:")
        for item in problems:
            print(" -", item)
        return 1
    print("clean release check passed: no bundled engines or models")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
