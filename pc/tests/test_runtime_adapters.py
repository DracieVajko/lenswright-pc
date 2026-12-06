"""Runtime adapter lifecycle and evidence-gated support levels."""
import pytest

from unified import runtime_adapters as ra


class FakeAdapter:
    runtime_id = "fake"
    label = "Fake runtime"

    def __init__(self, fail_on=None):
        self.calls = []
        self.fail_on = fail_on
        self.loaded = False

    def detect(self):
        self.calls.append("detect")
        return {"installed": True, "version": "1.0"}

    def evaluate(self, model, profile, device):
        self.calls.append("evaluate")
        return {"status": "SAFE", "evidence": ["fake fits"]}

    def load(self, model, profile):
        self.calls.append("load")
        if self.fail_on == "load":
            raise RuntimeError("cannot load")
        self.loaded = True
        return "h1"

    def execute(self, handle, request):
        self.calls.append("execute")
        return {"text": "ok"}

    def metrics(self):
        self.calls.append("metrics")
        return {"last_ms": 12, "peak_ram_mb": None}

    def cancel(self, handle):
        self.calls.append("cancel")
        return False

    def unload(self, handle):
        self.calls.append("unload")
        self.loaded = False


def test_support_levels_need_evidence():
    state = ra.SupportState("demo")
    assert state.level == ra.DETECTED
    with pytest.raises(ValueError):
        state.record(ra.RUNTIME_INSTALLED, "  ")
    state.record(ra.RUNTIME_INSTALLED, "probe found module")
    assert state.level == ra.RUNTIME_INSTALLED
    assert state.as_dict()["validated"] is False


def test_cannot_downgrade_support_level():
    state = ra.SupportState("demo", level=ra.EXECUTED)
    with pytest.raises(ValueError):
        state.record(ra.INITIALIZED, "stale probe")


def test_only_validation_marks_validated():
    state = ra.SupportState("demo")
    state.record(ra.EXECUTED, "ran 3 inferences")
    assert state.as_dict()["validated"] is False
    state.record(ra.VALIDATED, "benchmark record b-1 on device d-1")
    assert state.as_dict()["validated"] is True


def test_registry_rejects_duplicates_and_unknowns():
    registry = ra.AdapterRegistry()
    registry.register(FakeAdapter())
    with pytest.raises(ValueError):
        registry.register(FakeAdapter())
    with pytest.raises(KeyError):
        registry.get("nope")
    with pytest.raises(KeyError):
        registry.support("nope")
    assert registry.describe()[0]["runtime_id"] == "fake"


def test_call_sequence_runs_and_unloads():
    adapter = FakeAdapter()
    result = ra.call_sequence(adapter, {"id": "m"}, {"id": "p"}, {"platform": "pc"}, {})
    assert result["ok"] is True
    assert result["result"] == {"text": "ok"}
    assert adapter.calls == [
        "detect", "evaluate", "load", "execute", "metrics", "unload"]
    assert adapter.loaded is False


def test_call_sequence_promotes_to_executed_but_never_validated():
    adapter = FakeAdapter()
    support = ra.SupportState("fake")
    ra.call_sequence(adapter, {}, {}, {}, {}, support=support)
    assert support.level == ra.EXECUTED
    assert support.as_dict()["validated"] is False


def test_call_sequence_does_not_unload_when_load_fails():
    adapter = FakeAdapter(fail_on="load")
    with pytest.raises(RuntimeError):
        ra.call_sequence(adapter, {}, {}, {}, {})
    assert "unload" not in adapter.calls
    assert adapter.loaded is False
