"""Regenerate the lw-native window/tray icons from the shared Lenswright icon."""
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[3] / "assets" / "icon" / "lenswright.512.png"

if not SOURCE.is_file():
    raise SystemExit(f"missing shared Lenswright icon: {SOURCE}")

art = Image.open(SOURCE).convert("RGBA")
for name, size in (("icon.png", 64), ("tray_icon.png", 16)):
    art.resize((size, size), Image.LANCZOS).save(HERE / name)
    print(f"wrote {name} ({size}x{size})")
