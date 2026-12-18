#!/usr/bin/env python3
"""Generate every Lenswright icon from one source image.

    python scripts/make_icons.py C:/path/to/Lenswright.png

Writes (PC):    assets/icon/lenswright.{16..512}.png, .ico, .256.rgba
Writes (Android): mipmap-*/ic_launcher[_round|_foreground|_background].png
                  in ../Lenswright/android/app/src/main/res/

The .256.rgba file is embedded by lw-gui for the window icon; the .ico is used
by the Inno Setup installer. Requires Pillow.
"""
from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageDraw

PC_ROOT = Path(__file__).resolve().parents[1]
ANDROID_RES = PC_ROOT.parent / "Lenswright" / "android" / "app" / "src" / "main" / "res"
ICON_DIR = PC_ROOT / "assets" / "icon"

SIZES = [16, 32, 48, 64, 128, 256, 512]
DENSITIES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}


def _trim_black_border(img: Image.Image) -> Image.Image:
    """Crop the black margin around the rounded-square artwork."""
    rgb = img.convert("RGB")
    w, h = rgb.size
    mid_row = [rgb.getpixel((x, h // 2)) for x in range(w)]
    left = next(x for x, c in enumerate(mid_row) if sum(c) > 12)
    right = next(x for x in range(w - 1, -1, -1) if sum(mid_row[x]) > 12)
    mid_col = [rgb.getpixel((w // 2, y)) for y in range(h)]
    top = next(y for y, c in enumerate(mid_col) if sum(c) > 12)
    bottom = next(y for y in range(h - 1, -1, -1) if sum(mid_col[y]) > 12)
    return img.crop((left, top, right + 1, bottom + 1))


def _background_color(img: Image.Image) -> tuple[int, int, int]:
    """Sample the rounded square's own colour (just inside its edge)."""
    rgb = img.convert("RGB")
    w, h = rgb.size
    return rgb.getpixel((w // 2, h // 2 - h // 2 + h // 4))


def main(source: str) -> None:
    src = Image.open(source).convert("RGBA")
    art = _trim_black_border(src)
    bg = _background_color(art) + (255,)
    square = Image.new("RGBA", (max(art.size),) * 2, bg)
    square.paste(art, ((square.width - art.width) // 2,
                       (square.height - art.height) // 2), art)

    ICON_DIR.mkdir(parents=True, exist_ok=True)

    # ---- PC: PNG sizes, ICO, raw RGBA for the window icon ----
    for s in SIZES:
        square.resize((s, s), Image.LANCZOS).save(ICON_DIR / f"lenswright.{s}.png")
    square.resize((256, 256), Image.LANCZOS).save(
        ICON_DIR / "lenswright.ico",
        sizes=[(s, s) for s in (16, 32, 48, 64, 128, 256) if s <= 256],
    )
    rgba = square.resize((256, 256), Image.LANCZOS).convert("RGBA")
    (ICON_DIR / "lenswright.256.rgba").write_bytes(rgba.tobytes())
    print(f"PC icons -> {ICON_DIR}")

    # ---- Android: legacy, round and adaptive layers ----
    if not ANDROID_RES.is_dir():
        print(f"Android res dir not found: {ANDROID_RES} (skipping)")
        return
    for density, size in DENSITIES.items():
        out = ANDROID_RES / f"mipmap-{density}"
        out.mkdir(parents=True, exist_ok=True)
        legacy = square.resize((size, size), Image.LANCZOS)
        legacy.save(out / "ic_launcher.png")

        round_icon = legacy.copy()
        mask = Image.new("L", (size, size), 0)
        ImageDraw.Draw(mask).ellipse([0, 0, size - 1, size - 1], fill=255)
        round_icon.putalpha(mask)
        round_icon.save(out / "ic_launcher_round.png")

        # Adaptive layers: 108dp canvas, artwork in the 66dp safe zone.
        canvas = int(size * 108 / 48)
        safe = int(canvas * 0.62)
        fg = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
        scaled = square.resize((safe, safe), Image.LANCZOS)
        fg.paste(scaled, ((canvas - safe) // 2, (canvas - safe) // 2), scaled)
        fg.save(out / "ic_launcher_foreground.png")
        Image.new("RGBA", (canvas, canvas), bg).save(out / "ic_launcher_background.png")
    print(f"Android mipmaps -> {ANDROID_RES}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
