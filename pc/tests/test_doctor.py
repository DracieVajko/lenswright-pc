"""Doctor is read-only and distinguishes unknown from healthy."""
from fastapi.testclient import TestClient

import unified_server as us
from unified.runtime import doctor


def _profile(free=100.0, ram=32.0):
    return {
        "platform": "pc",
        "memory": {"total_gb": 32.0, "available_gb": ram},
        "storage": {"free_gb": free},
        "gpus": [],
    }


def test_doctor_reports_all_statuses_and_counts(tmp_path, monkeypatch):
    monkeypatch.setattr(doctor, "runtime_inventory", lambda: [
        {"runtime_id": "onnxruntime", "installed": True},
        {"runtime_id": "torch-diffusers", "installed": False},
    ])
    report = doctor.run_doctor(profile=_profile(), models_dir=tmp_path / "models",
                               packages_dir=tmp_path / "packages")
    ids = [row["id"] for row in report["checks"]]
    assert ids == ["device_profile", "runtimes", "disk", "models_dir",
                   "catalogue", "runtime_packages", "image_pipeline"]
    assert report["checks"][6]["status"] == doctor.NOT_CHECKED
    assert report["overall"] in doctor.STATUSES
    assert sum(report["counts"].values()) == len(report["checks"])
    assert report["note"].startswith("read-only")


def test_missing_ram_is_a_warning_not_a_pass(tmp_path, monkeypatch):
    monkeypatch.setattr(doctor, "runtime_inventory", lambda: [])
    report = doctor.run_doctor(
        profile={"memory": {}, "storage": {"free_gb": None}, "gpus": []},
        models_dir=tmp_path, packages_dir=tmp_path)
    statuses = {row["id"]: row["status"] for row in report["checks"]}
    assert statuses["device_profile"] == doctor.WARNING
    assert statuses["disk"] == doctor.WARNING


def test_unwritable_models_path_fails(tmp_path, monkeypatch):
    monkeypatch.setattr(doctor, "runtime_inventory", lambda: [])
    blocker = tmp_path / "blocked"
    blocker.write_text("not a directory", encoding="utf-8")
    report = doctor.run_doctor(profile=_profile(), models_dir=blocker,
                               packages_dir=tmp_path)
    row = next(r for r in report["checks"] if r["id"] == "models_dir")
    assert row["status"] == doctor.FAIL


def test_low_disk_fails(tmp_path, monkeypatch):
    monkeypatch.setattr(doctor, "runtime_inventory", lambda: [])
    report = doctor.run_doctor(profile=_profile(free=0.2), models_dir=tmp_path,
                               packages_dir=tmp_path)
    row = next(r for r in report["checks"] if r["id"] == "disk")
    assert row["status"] == doctor.FAIL
    assert report["overall"] == doctor.FAIL


def test_doctor_api():
    client = TestClient(us.app)
    response = client.get("/v1/doctor")
    assert response.status_code == 200
    payload = response.json()
    assert payload["overall"] in doctor.STATUSES
    assert payload["checks"]
    assert payload["counts"]["NOT_CHECKED"] >= 1
