#!/usr/bin/env python3
"""Build the macOS icon (lenswright.icns) from the PNG set in assets/icon/.

An .icns file is simply a header plus typed chunks, each chunk holding one
PNG of the matching pixel size:

    icp4 = 16x16   icp5 = 32x32   icp6 = 64x64
    ic07 = 128x128 ic08 = 256x256 ic09 = 512x512

Usage:
    python3 scripts/make_icns.py                 # -> assets/icon/lenswright.icns
    python3 scripts/make_icns.py /path/out.icns  # -> explicit output path

Standard library only. The release script calls this on macOS so the
committed checkout stays clean; `make_icons.py` regenerates it together
with the PNGs/ICO when the artwork changes.
"""
from __future__ import annotations

import struct
import sys
from pathlib import Path

ICON_DIR = Path(__file__).resolve().parents[1] / "assets" / "icon"
SIZES = [
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
]


def build_icns(icon_dir: Path) -> bytes:
    chunks = b""
    for tag, size in SIZES:
        png = (icon_dir / f"lenswright.{size}.png").read_bytes()
        chunks += tag + struct.pack(">I", len(png) + 8) + png
    return b"icns" + struct.pack(">I", len(chunks) + 8) + chunks


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ICON_DIR / "lenswright.icns"
    data = build_icns(ICON_DIR)
    out.write_bytes(data)
    print(f"wrote {out} ({len(data)} bytes)")


if __name__ == "__main__":
    main()
