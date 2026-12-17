"""Browser-origin checks shared by the HTTP middleware and the WebSocket.

CORS stops a page from reading responses, not from sending a form POST or
opening a WebSocket to 127.0.0.1. Browsers attach Origin to both; native
clients (curl, OpenAI SDK, Android) do not.
"""
from urllib.parse import urlsplit


def origin_allowed(origin: str, host: str, extra: list[str] | None = None) -> bool:
    """Whether a browser Origin may act on this server.

    Same-origin means the Origin's host:port equals the request Host. An empty
    Origin is a non-browser client and stays allowed. The literal "null" origin
    (sandboxed iframe, file:// page) is never allowed.
    """
    origin = (origin or "").strip()
    if not origin:
        return True
    if origin.lower() == "null":
        return False
    if extra and origin in extra:
        return True
    try:
        parts = urlsplit(origin)
    except ValueError:
        return False
    if parts.scheme not in ("http", "https") or not parts.netloc:
        return False
    return bool(host) and parts.netloc.lower() == host.lower()
