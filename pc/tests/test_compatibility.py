"""Compatibility is conservative and evidence-based."""
from fastapi.testclient import TestClient

import unified_server as us
from unified.models import compatibility as compat


def _profile(ram=32.0, vram=12.0, disk=100.0, runtimes=None):
    return {
        "platform": "pc",
        "memory": {"total_gb": 32.0, "available_gb": ram},
        "storage": {"free_gb": disk},
        "gpus": [{"free_vram_gb": vram, "dedicated_vram_gb": vram}],
        "runtimes": runtimes if runtimes is not None else [
            {"runtime_id": "torch-diffusers", "installed": True},
        ],
    }


def _model(**overrides):
    model = {
        "model_id": "demo",
        "name": "Demo",
        "platform": "pc",
        "ram_min_gb": 16,
        "ram_recommended_gb": 32,
        "vram_min_gb": 8,
        "vram_recommended_gb": 12,
        "download_gb": 7.7,
        "runtime": "Diffusers; CUDA",
    }
    model.update(overrides)
    return model


def test_safe_when_resources_and_runtime_fit():
    result = compat.evaluate(_model(), _profile())
    assert result["status"] == compat.SAFE
    assert result["runtime_id"] == "torch-diffusers"
    assert result["validated"] is False


def test_insufficient_ram_is_unsafe():
    result = compat.evaluate(_model(), _profile(ram=4.0))
    assert result["status"] == compat.UNSAFE_MEMORY


def test_unknown_requirements_are_not_safe():
    result = compat.evaluate(_model(ram_min_gb=None, free_ram_target_gb=None), _profile())
    assert result["status"] == compat.UNKNOWN_REQUIREMENTS


def test_missing_runtime_blocks_backend():
    result = compat.evaluate(_model(), _profile(runtimes=[]))
    assert result["status"] == compat.UNSUPPORTED_BACKEND


def test_low_disk_is_insufficient():
    result = compat.evaluate(_model(), _profile(disk=2.0))
    assert result["status"] == compat.INSUFFICIENT_DISK


def test_missing_vram_is_unknown_not_safe():
    profile = _profile()
    profile["gpus"] = []
    result = compat.evaluate(_model(), profile)
    assert result["status"] == compat.UNKNOWN_REQUIREMENTS


def test_catalogue_compatibility_endpoint():
    client = TestClient(us.app)
    response = client.post("/v1/catalogue/models/flux2-klein-4b/compatibility?platform=pc")
    assert response.status_code == 200
    payload = response.json()
    assert payload["model_id"] == "flux2-klein-4b"
    assert payload["status"] in compat.STATUSES
    assert payload["validated"] is False
    assert client.post("/v1/catalogue/models/not-real/compatibility").status_code == 404
