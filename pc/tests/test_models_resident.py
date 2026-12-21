"""The WebUI polls /v1/models/resident on both servers; it must not 404."""
import unified_server as us
from fastapi.testclient import TestClient


def test_resident_endpoint_answers_with_the_rust_payload_shape():
    c = TestClient(us.app)
    r = c.get("/v1/models/resident")
    assert r.status_code == 200
    body = r.json()
    assert set(body) >= {"loaded", "resident", "note"}
    assert isinstance(body["resident"], list)
    assert body["loaded"] is bool(body["resident"])


def test_resident_endpoint_lists_a_loaded_ocr_engine(monkeypatch):
    from unified.media import ocr_engine

    monkeypatch.setattr(ocr_engine, "ocr_resident", lambda: ["glm-ocr"])
    monkeypatch.setattr(ocr_engine, "ocr_idle_seconds", lambda: 1.5)
    c = TestClient(us.app)
    body = c.get("/v1/models/resident").json()
    assert body["loaded"] is True
    assert body["resident"][0]["id"] == "glm-ocr"


def test_resident_endpoint_survives_a_broken_engine(monkeypatch):
    from unified.media import ocr_engine

    def boom():
        raise RuntimeError("engine registry broken")

    monkeypatch.setattr(ocr_engine, "ocr_resident", boom)
    c = TestClient(us.app)
    r = c.get("/v1/models/resident")
    assert r.status_code == 200
    assert r.json()["loaded"] is False
