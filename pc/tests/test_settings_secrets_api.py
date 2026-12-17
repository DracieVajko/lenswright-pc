"""Integration tests for the settings/secrets HTTP endpoints.

Exercises the actual PUT/GET /v1/settings/secrets routes so a regression in
route wiring or JSON handling fails here instead of in production.
"""
from __future__ import annotations

import pytest

import unified_server as us
from fastapi.testclient import TestClient


@pytest.fixture()
def settings_file(tmp_path, monkeypatch):
    path = tmp_path / "settings.local.json"
    monkeypatch.setattr("unified.http.secrets.SETTINGS_PATH", path)
    return path


def _client():
    return TestClient(us.app)


def test_secrets_put_get_roundtrip(settings_file, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    c = _client()
    r = c.put("/v1/settings/secrets", json={"llm": {"provider": "ollama"}})
    assert r.status_code == 200
    assert r.json()["llm"]["provider"] == "ollama"

    r = c.get("/v1/settings/secrets")
    assert r.status_code == 200
    assert r.json()["llm"]["provider"] == "ollama"


def test_secrets_nul_byte_does_not_500(settings_file, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    c = _client()
    r = c.put("/v1/settings/secrets", json={"llm": {"provider": "a\x00b"}})
    assert r.status_code == 200
    assert r.json()["llm"]["provider"] == "ab"
    assert "\x00" not in settings_file.read_text(encoding="utf-8")
    assert r.json()["llm"]["api_key"] == ""  # secret masked, not exposed


def test_secrets_nested_values(settings_file, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    monkeypatch.setenv("LENSWRIGHT_LLM_BASE_URL", "")
    c = _client()
    r = c.put("/v1/settings/secrets", json={
        "llm": {"provider": "lmstudio", "base_url": "http://127.0.0.1:1234/v1",
                "model": "qwen", "api_key": "sk-test"}
    })
    assert r.status_code == 200
    view = r.json()
    assert view["llm"]["provider"] == "lmstudio"
    assert view["llm"]["base_url"] == "http://127.0.0.1:1234/v1"
    assert view["llm"]["model"] == "qwen"
    assert view["llm"]["api_key"] == "****test"
    assert view["_configured"]["llm_api_key"] is True


def test_secrets_masked_placeholder_not_overwritten(settings_file, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    c = _client()
    c.put("/v1/settings/secrets", json={"llm": {"api_key": "secret123"}})
    r = c.put("/v1/settings/secrets", json={"llm": {"api_key": "****123"}})
    assert r.status_code == 200
    assert r.json()["llm"]["api_key"] == "****t123"


def test_secrets_empty_clears(settings_file, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    c = _client()
    c.put("/v1/settings/secrets", json={"llm": {"provider": "ollama"}})
    r = c.put("/v1/settings/secrets", json={"llm": {"provider": ""}})
    assert r.status_code == 200
    assert r.json()["llm"]["provider"] == ""


def test_secrets_secret_not_exposed_in_logs(settings_file, monkeypatch, caplog):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "")
    c = _client()
    secret = "super-secret-token-12345"
    c.put("/v1/settings/secrets", json={"llm": {"api_key": secret}})
    assert secret not in caplog.text
    r = c.get("/v1/settings/secrets")
    assert secret not in r.text
