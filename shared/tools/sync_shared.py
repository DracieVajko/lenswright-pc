#!/usr/bin/env python3
"""Copy the canonical shared/ tree into pc/shared and android/shared.

Both product repositories must carry the exact same protocol/parity files.
Run from the dev workspace after editing shared/:

    python shared/tools/sync_shared.py           # copy
    python shared/tools/sync_shared.py --check   # verify, exit 1 on drift

Each destination gets a `.shared-manifest.json` with SHA-256 hashes so a
review can prove the copies match.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path

SKIP = {".shared-manifest.json"}


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def files(root: Path) -> dict[str, str]:
    out = {}
    for p in sorted(root.rglob("*")):
        if p.is_file():
            rel = p.relative_to(root).as_posix()
            if rel not in SKIP:
                out[rel] = digest(p)
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    args = ap.parse_args()
    root = args.root.resolve()
    src = root / "shared"
    targets = [root / "pc" / "shared", root / "android" / "shared"]
    expected = files(src)
    ok = True
    for target in targets:
        if args.check:
            actual = files(target) if target.is_dir() else {}
            if actual != expected:
                ok = False
                missing = sorted(set(expected) - set(actual))
                extra = sorted(set(actual) - set(expected))
                changed = sorted(k for k in expected.keys() & actual.keys() if expected[k] != actual[k])
                print(f"DRIFT {target}: missing={missing} extra={extra} changed={changed}")
            else:
                print(f"OK {target} ({len(expected)} files)")
            continue
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(src, target)
        (target / ".shared-manifest.json").write_text(
            json.dumps({"sha256": expected}, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"synced {len(expected)} files -> {target}")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
