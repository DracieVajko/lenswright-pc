"""One place to log an exception that is deliberately suppressed.

The old idiom was a bare ``except Exception: logger.debug("ignored
exception", exc_info=True)`` repeated everywhere: it hid both the operation
and the exception unless debug logging was on. ``suppressed`` keeps the
best-effort behaviour but always records what failed and why.
"""
from __future__ import annotations

import logging


def suppressed(logger: logging.Logger, what: str, exc: BaseException) -> None:
    """Log a knowingly swallowed exception with its operation and cause."""
    logger.debug("%s failed: %s", what, exc, exc_info=True)
