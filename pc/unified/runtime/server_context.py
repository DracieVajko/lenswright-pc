"""What a media route needs from the server, injected instead of imported.

media_routes used to reach back into unified_server module globals through a
runtime ``import unified_server as us`` at 46 call sites. The server now builds
one ServerContext and hands it over, so the routes depend on an explicit
contract: no import cycle, and a test can configure the routes with fakes.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable


@dataclass(frozen=True)
class ServerContext:
    """Server-owned services and settings the media routes use."""

    # A callable, not a snapshot: the server (and tests) rebind OUTPUT_DIR.
    output_dir: Callable[[], Path]
    manager: Any
    engines_disabled: Callable[[], bool]
    raise_loading: Callable[..., Any]
    release_sd: Callable[[], None]
    release_vlm: Callable[[], None]
    resolve_image_model: Callable[..., Any]
    try_real_generation: Callable[..., Any]
    whisper_service_url: str
    # Resolved lazily: the scheduler exists only after the server lifespan starts.
    task_scheduler: Callable[[], Any]
