"""Reject non-HTTP schemes before a URL reaches urllib.

``urllib`` happily opens ``file://`` and other schemes, so a URL that comes
from a request, an environment variable or a catalogue must be validated
first. This guard is intentionally small and dependency-free.
"""
from __future__ import annotations

from urllib.parse import urlsplit

ALLOWED_SCHEMES = ("http", "https")


def require_http_url(url: str, *, field: str = "url", allow_file: bool = False) -> str:
    """Return *url* when it is an absolute http(s) URL, else raise ValueError."""
    raw = (url or "").strip()
    parsed = urlsplit(raw)
    scheme = parsed.scheme.lower()
    if scheme in ALLOWED_SCHEMES and parsed.netloc:
        return raw
    if allow_file and scheme == "file" and parsed.path:
        return raw
    raise ValueError(
        f"{field} must be an absolute http(s) URL, got "
        f"{scheme or 'no scheme'!r}")
