"""Optional bearer-token gate for the PC API."""
import logging
logger = logging.getLogger(__name__)
import unified_server as us
from fastapi.testclient import TestClient


def test_health_stays_open_and_v1_requires_token(monkeypatch):
    monkeypatch.setattr(us, "API_TOKEN", "test-secret")
    c = TestClient(us.app)
    assert c.get("/health").status_code == 200
    assert c.get("/v1/models").status_code == 401
    r = c.get("/v1/models", headers={"Authorization": "Bearer test-secret"})
    assert r.status_code == 200


def test_wrong_token_is_401(monkeypatch):
    monkeypatch.setattr(us, "API_TOKEN", "test-secret")
    c = TestClient(us.app)
    r = c.get("/v1/models", headers={"Authorization": "Bearer wrong"})
    assert r.status_code == 401
    assert r.json()["error"] == "unauthorized"


def test_webui_stays_open_and_transcribe_requires_token(monkeypatch):
    monkeypatch.setattr(us, "API_TOKEN", "test-secret")
    c = TestClient(us.app)
    assert c.get("/webui").status_code == 200
    assert c.post("/transcribe").status_code == 401
    assert c.post("/transcribe", headers={
        "Authorization": "Bearer test-secret"}).status_code in (400, 422, 503)
    # The WebUI cannot put an Authorization header on <img>/<a> tags, so the
    # same token is also accepted as a same-site cookie.
    assert c.get("/v1/models", cookies={
        "lenswright_token": "test-secret"}).status_code == 200


def test_untrusted_host_is_rejected():
    c = TestClient(us.app, base_url="http://evil.example")
    assert c.get("/health").status_code == 400


def test_cors_is_not_wildcard():
    c = TestClient(us.app, base_url="http://localhost")
    r = c.get("/health", headers={"Origin": "https://evil.example"})
    assert r.headers.get("access-control-allow-origin") is None


def test_cross_origin_write_is_rejected():
    """A form POST from any website must not reach the local API (CSRF)."""
    c = TestClient(us.app, base_url="http://127.0.0.1:8101")
    r = c.post("/v1/__csrf_probe", headers={"Origin": "https://evil.example"})
    assert r.status_code == 403
    assert r.json()["error"] == "cross-origin request rejected"
    null = c.post("/v1/__csrf_probe", headers={"Origin": "null"})
    assert null.status_code == 403


def test_same_origin_write_reaches_the_router():
    c = TestClient(us.app, base_url="http://127.0.0.1:8101")
    r = c.post("/v1/__csrf_probe", headers={"Origin": "http://127.0.0.1:8101"})
    assert r.status_code == 404  # allowed by the guard, unknown route


def test_write_without_origin_is_allowed():
    c = TestClient(us.app)
    r = c.post("/v1/__csrf_probe")
    assert r.status_code == 404


def test_cross_origin_read_is_not_blocked():
    c = TestClient(us.app, base_url="http://127.0.0.1:8101")
    r = c.get("/v1/__csrf_probe", headers={"Origin": "https://evil.example"})
    assert r.status_code == 404


def test_cross_origin_websocket_is_rejected():
    """CORS does not cover WebSockets; a foreign page must not open one."""
    from starlette.websockets import WebSocketDisconnect

    c = TestClient(us.app)
    try:
        with c.websocket_connect(
                "/v1/realtime", headers={"Origin": "https://evil.example"}):
            raise AssertionError("cross-origin websocket was accepted")
    except WebSocketDisconnect:
        logger.debug("ignored exception", exc_info=True)
