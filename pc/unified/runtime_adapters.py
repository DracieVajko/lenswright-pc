"""Runtime adapter contract shared by PC engines.

An adapter is a thin, explicit wrapper around an existing engine. It never
rewrites inference code; it exposes the same lifecycle the compatibility system
needs: detect, evaluate, load, execute, metrics, cancel, unload.

Support levels are evidence-gated. A runtime cannot move to a higher level
without a recorded piece of evidence (a probe result, a successful load, a
completed inference, or a benchmark record).
"""
from __future__ import annotations

import logging
from dataclasses import dataclass, field
from typing import Any, Callable, Protocol, runtime_checkable

logger = logging.getLogger(__name__)

DETECTED = "DETECTED"
API_AVAILABLE = "API_AVAILABLE"
RUNTIME_INSTALLED = "RUNTIME_INSTALLED"
INITIALIZED = "INITIALIZED"
EXECUTED = "EXECUTED"
VALIDATED = "VALIDATED"

LEVEL_ORDER = (
    DETECTED,
    API_AVAILABLE,
    RUNTIME_INSTALLED,
    INITIALIZED,
    EXECUTED,
    VALIDATED,
)


def level_rank(level: str) -> int:
    try:
        return LEVEL_ORDER.index(level)
    except ValueError:
        return -1


def at_least(level: str, minimum: str) -> bool:
    return level_rank(level) >= level_rank(minimum)


@dataclass
class SupportState:
    """Current support level plus the evidence that justified it."""

    runtime_id: str
    level: str = DETECTED
    evidence: list[str] = field(default_factory=list)

    def record(self, level: str, evidence: str) -> None:
        if level not in LEVEL_ORDER:
            raise ValueError(f"unknown support level: {level}")
        if not evidence or not evidence.strip():
            raise ValueError("support level changes require evidence")
        if level_rank(level) < level_rank(self.level):
            raise ValueError(
                f"cannot downgrade {self.runtime_id} from {self.level} to {level}")
        # Skipping a level is allowed only with explicit evidence for the
        # level being claimed; the ladder is descriptive, not a promise that
        # every intermediate probe ran.
        self.level = level
        self.evidence.append(evidence.strip())

    def as_dict(self) -> dict[str, Any]:
        return {
            "runtime_id": self.runtime_id,
            "support_level": self.level,
            "validated": self.level == VALIDATED,
            "evidence": list(self.evidence),
        }


@runtime_checkable
class RuntimeAdapter(Protocol):
    """Lifecycle contract implemented by every PC runtime adapter."""

    runtime_id: str
    label: str

    def detect(self) -> dict[str, Any]:
        """Return installed/version/level without loading a model."""

    def evaluate(
        self,
        model: dict[str, Any],
        profile: dict[str, Any],
        device: dict[str, Any],
    ) -> dict[str, Any]:
        """Return compatibility evidence for one model/profile/device tuple."""

    def load(self, model: dict[str, Any], profile: dict[str, Any]) -> str:
        """Load a model and return an opaque handle."""

    def execute(self, handle: str, request: dict[str, Any]) -> Any:
        """Run one inference request and return a JSON-serialisable result."""

    def metrics(self) -> dict[str, Any]:
        """Return last-run and cumulative metrics; unknown values stay null."""

    def cancel(self, handle: str) -> bool:
        """Request cancellation; return False when nothing was running."""

    def unload(self, handle: str) -> None:
        """Release the model and any native memory it holds."""


class AdapterRegistry:
    """Explicit registry; no plugin discovery from downloaded files."""

    def __init__(self) -> None:
        self._adapters: dict[str, RuntimeAdapter] = {}
        self._support: dict[str, SupportState] = {}

    def register(self, adapter: RuntimeAdapter) -> None:
        runtime_id = getattr(adapter, "runtime_id", "")
        if not runtime_id:
            raise ValueError("adapter has no runtime_id")
        if runtime_id in self._adapters:
            raise ValueError(f"duplicate runtime adapter: {runtime_id}")
        self._adapters[runtime_id] = adapter
        self._support[runtime_id] = SupportState(runtime_id)

    def get(self, runtime_id: str) -> RuntimeAdapter:
        try:
            return self._adapters[runtime_id]
        except KeyError as exc:
            raise KeyError(f"unknown runtime adapter: {runtime_id}") from exc

    def support(self, runtime_id: str) -> SupportState:
        self.get(runtime_id)
        return self._support[runtime_id]

    def describe(self) -> list[dict[str, Any]]:
        rows = []
        for runtime_id, adapter in self._adapters.items():
            state = self._support[runtime_id]
            rows.append({
                "runtime_id": runtime_id,
                "label": getattr(adapter, "label", runtime_id),
                "support_level": state.level,
                "validated": state.level == VALIDATED,
                "evidence": list(state.evidence),
            })
        return sorted(rows, key=lambda row: row["runtime_id"])


def call_sequence(
    adapter: RuntimeAdapter,
    model: dict[str, Any],
    profile: dict[str, Any],
    device: dict[str, Any],
    request: dict[str, Any],
    on_event: Callable[[str, dict[str, Any]], None] | None = None,
    support: SupportState | None = None,
) -> dict[str, Any]:
    """Run the full adapter lifecycle and record support evidence.

    This is the supported way to promote an adapter to EXECUTED. VALIDATED is
    deliberately never set here: only a stored benchmark/validation record may
    claim it. A failed step stops the sequence.
    """
    events: list[tuple[str, dict[str, Any]]] = []
    handle: str | None = None

    def emit(name: str, payload: dict[str, Any]) -> None:
        events.append((name, payload))
        if on_event is not None:
            on_event(name, payload)

    detection = adapter.detect()
    emit("detect", detection)
    if support is not None and detection.get("installed"):
        support.record(RUNTIME_INSTALLED,
                       f"{adapter.runtime_id}: detect reported installed")
    evaluation = adapter.evaluate(model, profile, device)
    emit("evaluate", evaluation)
    try:
        handle = adapter.load(model, profile)
        emit("load", {"handle": handle})
        if support is not None:
            support.record(INITIALIZED,
                           f"{adapter.runtime_id}: loaded model")
        result = adapter.execute(handle, request)
        emit("execute", {"result": result})
        if support is not None:
            support.record(EXECUTED,
                           f"{adapter.runtime_id}: executed one request")
        metrics = adapter.metrics()
        emit("metrics", metrics)
        return {
            "ok": True,
            "handle": handle,
            "result": result,
            "metrics": metrics,
            "events": [name for name, _ in events],
        }
    finally:
        if handle is not None:
            adapter.unload(handle)
            emit("unload", {"handle": handle})
