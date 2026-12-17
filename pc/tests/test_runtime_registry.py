"""Runtime manifests and evidence-based inventory."""
import json
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

import unified_server as us
from unified.models.runtime_registry import (
    RuntimeManifestError,
    get_runtime_registry,
    load_manifests,
    runtime_inventory,
)


def _manifest(runtime_id: str = "demo", module: str = "json") -> dict:
    return {
        "schema_version": "1.0",
        "runtime_id": runtime_id,
        "label": "Demo runtime",
        "version": "1.0",
        "type": "runtime",
        "optional": True,
        "platforms": ["windows", "linux", "macos"],
        "architectures": ["x86_64", "arm64"],
        "accelerators": ["cpu"],
        "formats": ["onnx"],
        "dependencies": [],
        "conflicts": [],
        "probe": {"python_module": module},
        "artifact": {"url": "https://example.invalid/demo", "sha256": "",
                     "signature": "", "size_bytes": 0},
        "install": {"requires_admin": False, "requires_restart": False},
        "license": {"spdx": "MIT"},
    }


def _write(tmp_path: Path, data: dict) -> Path:
    path = tmp_path / f"{data['runtime_id']}.json"
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def test_manifest_loads_and_probes_installed_module(tmp_path):
    _write(tmp_path, _manifest(module="json"))
    rows = runtime_inventory(tmp_path)
    assert len(rows) == 1
    assert rows[0]["runtime_id"] == "demo"
    assert rows[0]["installed"] is True
    assert rows[0]["support_level"] == "RUNTIME_INSTALLED"
    assert rows[0]["validated"] is False


def test_missing_module_is_not_installed(tmp_path):
    _write(tmp_path, _manifest(module="lenswright_definitely_missing_module"))
    rows = runtime_inventory(tmp_path)
    assert rows[0]["installed"] is False
    assert rows[0]["support_level"] == "DETECTED"
    assert "python_module_missing" in rows[0]["evidence"]


def test_duplicate_runtime_ids_are_rejected(tmp_path):
    _write(tmp_path, _manifest(runtime_id="demo"))
    duplicate = tmp_path / "copy.json"
    duplicate.write_text(json.dumps(_manifest(runtime_id="demo")), encoding="utf-8")
    with pytest.raises(RuntimeManifestError, match="duplicate"):
        load_manifests(tmp_path)


def test_non_https_artifact_is_rejected(tmp_path):
    data = _manifest()
    data["artifact"]["url"] = "http://example.invalid/demo"
    _write(tmp_path, data)
    with pytest.raises(RuntimeManifestError, match="https"):
        load_manifests(tmp_path)


def test_manifest_without_evidence_never_claims_validation(tmp_path):
    _write(tmp_path, _manifest())
    rows = runtime_inventory(tmp_path)
    assert all(row["support_level"] != "VALIDATED" for row in rows)
    assert all(row["validated"] is False for row in rows)


def test_runtime_inventory_api_lists_manifests():
    client = TestClient(us.app)
    response = client.get("/v1/runtimes")
    assert response.status_code == 200
    payload = response.json()
    assert isinstance(payload.get("runtimes"), list)
    ids = {row["runtime_id"] for row in payload["runtimes"]}
    assert "onnxruntime" in ids
    assert all(row["validated"] is False for row in payload["runtimes"])

    one = client.get("/v1/runtimes/onnxruntime")
    assert one.status_code == 200
    assert one.json()["runtime_id"] == "onnxruntime"
    assert client.get("/v1/runtimes/not-a-runtime").status_code == 404


def test_registry_is_reloaded_from_disk():
    registry = get_runtime_registry()
    assert isinstance(registry.list(), list)
    assert registry.get("onnxruntime") is not None
