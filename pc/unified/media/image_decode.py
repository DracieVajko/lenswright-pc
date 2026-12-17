"""One place to decode and validate a base64 image payload.

Engines used to copy the same two try/except blocks; error wording and
validation now live here so every caller fails the same way.
"""
from __future__ import annotations

import base64
import io

from PIL import Image


def decode_image_b64(value: str) -> Image.Image:
    """Decode a base64 image string to an RGB PIL image.

    Raises ValueError with a consistent message for bad base64 or bad bytes.
    """
    try:
        raw = base64.b64decode(value)
    except Exception as e:
        raise ValueError(f"bad base64 image: {e}")
    try:
        return Image.open(io.BytesIO(raw)).convert("RGB")
    except Exception as e:
        raise ValueError(f"bad image bytes: {e}")
