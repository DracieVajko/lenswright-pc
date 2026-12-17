"""Model manager (PC): catalog, installed detection, uninstall guard."""

import pytest
import unified.models.model_catalog as mm


def test_catalog_has_known_models():
    rows = mm.catalog()
    ids = {r["id"] for r in rows}
    assert "DreamShaper_8" in ids
    assert "RealESRGAN_x4v3" in ids
    assert "qwen3-vl-2b" in ids
    for r in rows:
        assert "installed" in r and "install_state" in r and "size_gb" in r


def test_is_task_installed_for_url_kind(tmp_path, monkeypatch):
    monkeypatch.setattr(mm, "MODELS_DIR", tmp_path)
    task = {"id": "t", "kind": "url", "target": "T", "file": "w.bin", "min_gb": 0.001}
    assert mm.is_task_installed(task) is False
    d = tmp_path / "T"
    d.mkdir()
    (d / "w.bin").write_bytes(b"\0" * 2000)  # 2 KB >= 0.001 GB? no
    assert mm.is_task_installed(task) is False
    (d / "w.bin").write_bytes(b"\0" * 2_000_000)  # 2 MB > 1 MB
    task["min_gb"] = 0.001
    assert mm.is_task_installed(task) is True


def test_uninstall_refuses_unknown_id():
    with pytest.raises(KeyError):
        mm.uninstall("definitely-not-a-model")


def test_start_install_refuses_insufficient_disk(monkeypatch, tmp_path):
    class Usage:
        free = 500_000_000

    monkeypatch.setattr(mm, "MODELS_DIR", tmp_path)
    monkeypatch.setattr(mm.shutil, "disk_usage", lambda _p: Usage())
    with pytest.raises(mm.InsufficientDiskError) as exc:
        mm.start_install("qwen3-vl-2b")
    assert exc.value.free_gb < exc.value.required_gb
    assert "qwen3-vl-2b" not in mm._install_state


def test_disk_refusal_allows_unknown_size(monkeypatch):
    monkeypatch.setattr(mm, "free_disk_gb", lambda: 0.1)
    mm.disk_refusal({"id": "x", "min_gb": 0})
    mm.disk_refusal({"id": "x"})


def test_install_api_maps_disk_refusal_to_409(monkeypatch):
    from fastapi.testclient import TestClient
    import unified_server as us

    def refuse(_model_id):
        raise mm.InsufficientDiskError(10.0, 1.0)

    monkeypatch.setattr(us._mm, "start_install", refuse)
    client = TestClient(us.app)
    response = client.post("/v1/models/install", json={"id": "qwen3-vl-2b"})
    assert response.status_code == 409
    assert response.json()["error"].startswith("insufficient disk")


def test_uninstall_refuses_outside_models_dir(tmp_path, monkeypatch):
    # a task whose target contains .. must not delete anything outside MODELS_DIR
    monkeypatch.setattr(mm, "MODELS_DIR", tmp_path / "models")
    (tmp_path / "models").mkdir()
    victim = tmp_path / "victim"
    victim.mkdir()
    (victim / "keep.txt").write_text("keep")
    monkeypatch.setattr(mm, "_task", lambda _id: {"id": "x", "kind": "snapshot",
                                                  "target": "../victim", "min_gb": 0})
    with pytest.raises(ValueError):
        mm.uninstall("x")
    assert (victim / "keep.txt").exists()


def test_uninstall_removes_model_dir(tmp_path, monkeypatch):
    monkeypatch.setattr(mm, "MODELS_DIR", tmp_path)
    d = tmp_path / "Demo"
    d.mkdir()
    (d / "a.bin").write_bytes(b"x")
    monkeypatch.setattr(mm, "_task", lambda _id: {"id": "demo", "kind": "snapshot",
                                                  "target": "Demo", "min_gb": 0})
    res = mm.uninstall("demo")
    assert res["removed"] is True
    assert not d.exists()
