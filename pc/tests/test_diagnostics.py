"""Diagnostic preview excludes prompts, images, paths and hostnames."""
import json
import platform
from pathlib import Path

from fastapi.testclient import TestClient

import unified_server as us
from unified.runtime import diagnostics


def _profile():
    return {
        "platform": "pc",
        "os": {"system": "Windows", "release": "11", "machine": "AMD64"},
        "cpu": {"architecture": "AMD64", "logical_cores": 16},
        "memory": {"total_gb": 64.0, "available_gb": 30.0},
        "storage": {"free_gb": 200.0, "path": str(Path.home() / "models")},
        "gpus": [{"vendor": "nvidia", "name": "RTX 3060",
                  "dedicated_vram_gb": 6.0, "free_vram_gb": 4.0,
                  "driver": "555.99"}],
    }


def _doctor():
    return {
        "overall": "WARNING",
        "counts": {"PASS": 3, "WARNING": 1},
        "checks": [{
            "id": "models_dir",
            "status": "PASS",
            "evidence": [f"{Path.home()}/models is writable"],
        }],
    }


def test_preview_redacts_home_and_host_and_never_uploads():
    bundle = diagnostics.build_preview(
        _profile(), _doctor(),
        [{"runtime_id": "onnxruntime", "installed": True,
          "support_level": "RUNTIME_INSTALLED", "validated": False}],
    )
    assert bundle["upload_enabled"] is False
    assert bundle["consent"] is False
    assert "absolute paths" in bundle["excluded"]
    assert str(Path.home()) not in json.dumps(bundle)
    assert platform.node() not in bundle["preview_json"]
    assert "storage" in bundle["device"]
    assert "path" not in bundle["device"]["storage"]
    assert "driver" not in bundle["device"]["gpus"][0]


def test_preview_consent_flag_is_explicit():
    bundle = diagnostics.build_preview(_profile(), _doctor(), [], consent=True)
    assert bundle["consent"] is True
    assert bundle["upload_enabled"] is False


def test_preview_api():
    client = TestClient(us.app)
    response = client.get("/v1/diagnostics/preview")
    assert response.status_code == 200
    payload = response.json()
    assert payload["upload_enabled"] is False
    assert payload["preview_json"]
    assert str(Path.home()) not in payload["preview_json"]
