"""ASR (faster-whisper) residency and idle unload — no models are loaded.

`_WHISPER_CACHE` used to keep a model (and its CUDA context) forever after the
first transcription, because nothing but `/v1/cleanup` ever released it.
"""
import time

import pytest

from unified.media import media_routes as mr


@pytest.fixture()
def cache(monkeypatch):
    monkeypatch.setattr(mr, "_WHISPER_CACHE", {})
    monkeypatch.setattr(mr, "_WHISPER_LAST_USED", {})
    monkeypatch.setattr(mr, "_WHISPER_IN_FLIGHT", 0)
    return mr._WHISPER_CACHE


def _load(cache, name="faster-whisper-turbo", idle_ago=0.0):
    key = (name, "cpu", "int8")
    cache[key] = object()
    mr._WHISPER_LAST_USED[key] = time.time() - idle_ago
    return key


def test_idle_seconds_is_none_without_a_resident_model(cache):
    assert mr.whisper_idle_seconds() is None
    assert mr.whisper_resident() == []
    assert mr.whisper_in_flight() == 0


def test_idle_seconds_follows_the_last_finished_use(cache):
    _load(cache, idle_ago=120)
    idle = mr.whisper_idle_seconds()
    assert idle is not None and 119 <= idle <= 125
    mr.whisper_touch()
    assert mr.whisper_idle_seconds() < 2
    assert mr.whisper_resident() == ["faster-whisper-turbo"]


def test_release_clears_models_and_bookkeeping(cache):
    _load(cache)
    assert mr.release_whisper_cache() is True
    assert mr._WHISPER_CACHE == {}
    assert mr._WHISPER_LAST_USED == {}
    assert mr.whisper_idle_seconds() is None
    assert mr.release_whisper_cache() is False


def test_idle_unloader_releases_an_idle_asr_model(cache, monkeypatch):
    import unified_server as us

    _load(cache, idle_ago=600)
    called = {"released": 0}
    monkeypatch.setattr(mr, "release_whisper_cache",
                        lambda: called.__setitem__("released", called["released"] + 1) or True)
    us._release_idle_asr(limit=300)
    assert called["released"] == 1


def test_idle_unloader_keeps_a_model_that_is_still_busy(cache, monkeypatch):
    import unified_server as us

    _load(cache, idle_ago=600)
    monkeypatch.setattr(mr, "release_whisper_cache", lambda: pytest.fail("must not drop"))
    monkeypatch.setattr(mr, "_WHISPER_IN_FLIGHT", 1)
    us._release_idle_asr(limit=300)

    monkeypatch.setattr(mr, "_WHISPER_IN_FLIGHT", 0)
    monkeypatch.setattr(mr, "_REALTIME_WS_CONNECTIONS", 1)
    us._release_idle_asr(limit=300)   # a live realtime session keeps it too


def test_idle_unloader_leaves_a_fresh_model_alone(cache, monkeypatch):
    import unified_server as us

    _load(cache, idle_ago=10)
    monkeypatch.setattr(mr, "release_whisper_cache", lambda: pytest.fail("too early"))
    us._release_idle_asr(limit=300)
