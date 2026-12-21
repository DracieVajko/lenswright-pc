#!/usr/bin/env python3
"""Audit a Lenswright repository's tracked files (git ls-files) before a push.

Fails on committed model weights, engine binaries, build outputs, logs,
runtime state, secrets or files above GitHub's hard limit. Test data is
allowed but reported when it is large.

    python shared/tools/audit_repo.py pc
    python shared/tools/audit_repo.py android
    python shared/tools/audit_repo.py pc --max-mb 40
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# Path patterns that must never be tracked.
FORBIDDEN = [
    (r"(^|/)(\.venv|venv|node_modules|target|dist|logs?|run|\.tools|\.gradle|\.cxx)(/|$)", "build/runtime directory"),
    (r"(^|/)(models?|jniLibs|runtime-packages|runtime_packages)(/|$)", "model/engine directory"),
    (r"\.(gguf|safetensors|onnx|onnx\.data|bin|pt|ckpt|h5|msgpack|npz|litertlm|tflite|mlmodel)$", "model weight"),
    (r"\.(so|dll|dylib|exe|msi|dmg|apk|aab|aar|jar|AppImage)$", "binary/executable"),
    (r"\.(log|db|sqlite|sqlite3|dump|hprof)$", "runtime log/dump"),
    (r"(^|/)(\.env|secrets?\.(json|ya?ml)|credentials?\.(json|ya?ml)|keystore\.properties)$", "secret"),
    (r"\.(jks|keystore|p12|pfx|pem|key)$", "secret/key"),
]
# Legitimate tracked files that match a broad directory rule.
ALLOW = [
    r"^pc/unified/models/",          # Python source package, not weights
    r"^data/(catalogue|runtimes|schemas)/",
    r"^android/gradle/wrapper/gradle-wrapper\.jar$",
]


def tracked(repo: Path) -> list[str]:
    out = subprocess.check_output(["git", "-C", str(repo), "ls-files", "-z"])
    return [p for p in out.decode("utf-8").split("\0") if p]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("repo", type=Path)
    ap.add_argument("--max-mb", type=float, default=50.0, help="warn above this size (GitHub soft limit)")
    ap.add_argument("--hard-mb", type=float, default=100.0, help="fail above this size")
    args = ap.parse_args()
    repo = args.repo.resolve()
    if not (repo / ".git").exists():
        raise SystemExit(f"not a git repository: {repo}")

    files = tracked(repo)
    findings: list[str] = []
    warnings: list[str] = []
    for rel in files:
        for pattern, label in FORBIDDEN:
            if re.search(pattern, rel, re.IGNORECASE) and not any(re.search(a, rel) for a in ALLOW):
                findings.append(f"forbidden {label}: {rel}")
                break
        path = repo / rel
        if path.is_file():
            mb = path.stat().st_size / (1024 * 1024)
            if mb > args.hard_mb:
                findings.append(f"file over {args.hard_mb:g} MB: {rel} ({mb:.1f} MB)")
            elif mb > args.max_mb:
                warnings.append(f"large tracked file: {rel} ({mb:.1f} MB)")

    print(f"{repo.name}: {len(files)} tracked files")
    for w in warnings:
        print(f"  warning: {w}")
    for f in findings:
        print(f"  FAIL: {f}")
    if findings:
        print("audit: FAILED")
        return 1
    print("audit: clean (no models, engines, builds, logs, runtime state or secrets)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
