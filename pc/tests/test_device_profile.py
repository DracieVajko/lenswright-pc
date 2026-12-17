"""Desktop device profiling is best-effort and never fabricates capabilities."""
from fastapi.testclient import TestClient

import unified_server as us
from unified.runtime import device_profile as dp


def test_profile_shape_and_unknowns(monkeypatch):
    monkeypatch.setattr(dp, "nvidia_gpus", lambda: [])
    profile = dp.device_profile()
    assert profile["schema_version"] == "1.0"
    assert profile["evidence"]["model_loaded"] is False
    assert profile["accelerators"]["npu"] == "unknown"
    assert "gpus" in profile and isinstance(profile["gpus"], list)
    assert "memory" in profile
    assert "storage" in profile
    assert profile["runtimes"]


def test_nvidia_smi_parsing(monkeypatch):
    monkeypatch.setattr(dp, "_run", lambda *a, **k: (
        "NVIDIA RTX 3060, 6144, 4096, 2048, 555.99\n"))
    gpus = dp.nvidia_gpus()
    assert gpus == [{
        "vendor": "nvidia",
        "name": "NVIDIA RTX 3060",
        "dedicated_vram_gb": 6.0,
        "free_vram_gb": 4.0,
        "used_vram_gb": 2.0,
        "driver": "555.99",
        "source": "nvidia-smi",
    }]


def test_missing_nvidia_smi_is_empty_not_fake(monkeypatch):
    monkeypatch.setattr(dp, "_run", lambda *a, **k: "")
    assert dp.nvidia_gpus() == []


def test_device_profile_api():
    client = TestClient(us.app)
    response = client.get("/v1/device/profile")
    assert response.status_code == 200
    payload = response.json()
    assert payload["schema_version"] == "1.0"
    assert payload["evidence"]["model_loaded"] is False
    assert "warnings" in payload
