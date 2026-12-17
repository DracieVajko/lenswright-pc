"""Warm-up API contract — no weights are loaded.

`POST /v1/models/warm` exists so a client can pay the multi-minute cold load
before it needs the model. These tests pin the HTTP contract and the state
transitions, with the loader replaced by a stub.
"""
import asyncio
import time

import pytest
from fastapi.testclient import TestClient

import unified_server as us
from unified.media import ocr_engine as oc


@pytest.fixture()
def client(monkeypatch):
    monkeypatch.setattr(us, "_warm_state", {})
    monkeypatch.setattr(us, "_warm_lock", us.threading.Lock())
    monkeypatch.setattr(oc, "resolve_ocr_model", lambda m: m if m in oc.OCR_SPECS else "glm-ocr")
    return TestClient(us.app)


def _wait_for(client, model, states=("ready", "error"), timeout=5.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        r = client.get(f"/v1/models/warm/{model}")
        if r.status_code == 200 and r.json().get("state") in states:
            return r.json()
        time.sleep(0.05)
    return client.get(f"/v1/models/warm/{model}").json()



def test_unknown_model_is_a_400(client):
    r = client.post("/v1/models/warm", json={"model": "definitely-not-a-model"})
    assert r.status_code == 400, r.text
    body = r.json()
    assert body["error"] == "unknown model"
    assert "glm-ocr" in body["supported"]


def test_warm_reports_ready_when_already_loaded(client, monkeypatch):
    monkeypatch.setattr(oc, "ocr_ready", lambda m: True)
    r = client.post("/v1/models/warm", json={"model": "glm-ocr"})
    assert r.status_code == 200
    assert r.json()["state"] == "ready"


def test_warm_starts_a_load_and_reports_success(client, monkeypatch):
    loaded = {"v": False}
    monkeypatch.setattr(oc, "ocr_ready", lambda m: loaded["v"])
    monkeypatch.setattr(us, "_warm_ocr_model", lambda mid: (loaded.__setitem__("v", True) or True, ""))
    r = client.post("/v1/models/warm", json={"model": "glm-ocr"})
    assert r.status_code == 202
    assert r.json()["state"] == "loading"
    assert r.json()["poll"] == "/v1/models/warm/glm-ocr"
    # Drive the background step deterministically instead of racing the loop.
    asyncio.run(us.warm_ocr_in_background("glm-ocr"))
    assert client.get("/v1/models/warm/glm-ocr").json()["state"] == "ready"


def test_warm_surfaces_a_refusal_instead_of_hanging(client, monkeypatch):
    monkeypatch.setattr(oc, "ocr_ready", lambda m: False)
    reason = "not enough free RAM for glm-ocr: 2.1 GB available, ~6.9 GB needed"
    monkeypatch.setattr(us, "_warm_ocr_model", lambda mid: (False, reason))
    assert client.post("/v1/models/warm", json={"model": "glm-ocr"}).status_code == 202
    asyncio.run(us.warm_ocr_in_background("glm-ocr"))
    body = client.get("/v1/models/warm/glm-ocr").json()
    assert body["state"] == "error"
    assert "not enough free RAM" in body["error"]


def test_warm_status_404_before_any_warmup(client):
    assert client.get("/v1/models/warm/qwen3-vl-2b").status_code == 404


def test_ready_is_downgraded_to_unloaded_after_an_idle_unload(client, monkeypatch):
    """The idle unloader drops the weights; 'ready' must not survive that."""
    monkeypatch.setattr(oc, "ocr_ready", lambda m: False)
    us._warm_state["glm-ocr"] = {"model": "glm-ocr", "kind": "ocr", "state": "ready",
                                 "error": "", "started": time.time()}
    body = client.get("/v1/models/warm/glm-ocr").json()
    assert body["state"] == "unloaded"
