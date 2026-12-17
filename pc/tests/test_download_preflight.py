from unified.models import download_transport as dt


def test_preflight_refuses_when_no_transport_can_carry_the_file(monkeypatch):
    monkeypatch.setattr(
        dt,
        "transport_capabilities",
        lambda **_: {
            "http": {"available": False, "reason": "too large"},
            "xet": {"available": False, "reason": "no hf_xet"},
            "auto_resolves_to": "http",
        },
    )
    result = dt.preflight_bytes(largest_file_bytes=60 * 10**9, needed_gb=60, free_gb=200)
    assert result["ok"] is False
    assert "too large" in result["reason"]
    assert "no hf_xet" in result["reason"]


def test_preflight_refuses_on_insufficient_disk():
    result = dt.preflight_bytes(largest_file_bytes=1024, needed_gb=10, free_gb=3)
    assert result["ok"] is False
    assert "disk" in result["reason"].lower()


def test_start_install_refuses_when_transport_is_unavailable(monkeypatch):
    import pytest
    from unified.models import model_catalog

    monkeypatch.setattr(model_catalog, "free_disk_gb", lambda path=None: 500.0)
    monkeypatch.setattr(
        "unified.models.download_transport.preflight_bytes",
        lambda **_: {"ok": False, "transport": None, "reason": "no transport"},
    )
    with pytest.raises(model_catalog.DownloadTransportError, match="no transport"):
        model_catalog.start_install("DreamShaper_8")


def test_preflight_route_returns_transport(monkeypatch):
    from fastapi.testclient import TestClient
    import unified_server as us
    from unified.models import model_catalog

    monkeypatch.setattr(model_catalog, "free_disk_gb", lambda path=None: 500.0)
    r = TestClient(us.app).post("/v1/models/preflight", json={"id": "DreamShaper_8"})
    assert r.status_code == 200
    body = r.json()
    assert body["ok"] is True
    assert body["transport"] in ("http", "xet")


def test_install_route_maps_transport_refusal_to_409(monkeypatch):
    from fastapi.testclient import TestClient
    import unified_server as us
    from unified.models import model_catalog

    def refuse(model_id):
        raise model_catalog.DownloadTransportError("no transport")

    monkeypatch.setattr(model_catalog, "start_install", refuse)
    r = TestClient(us.app).post("/v1/models/install", json={"id": "DreamShaper_8"})
    assert r.status_code == 409
    assert "no transport" in r.json()["error"]


def test_preflight_passes_when_xet_is_available(monkeypatch):
    monkeypatch.setattr(
        dt,
        "transport_capabilities",
        lambda **_: {
            "http": {"available": False, "reason": "too large"},
            "xet": {"available": True, "reason": None},
            "auto_resolves_to": "xet",
        },
    )
    result = dt.preflight_bytes(largest_file_bytes=60 * 10**9, needed_gb=60, free_gb=200)
    assert result["ok"] is True
    assert result["transport"] == "xet"
