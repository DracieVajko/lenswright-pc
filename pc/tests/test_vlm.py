"""VLM caption — bad input 400, missing model 503, not 500."""
import base64
import io

import pytest
from PIL import Image
from unified.media.vlm import EngineMissing, caption_image_b64, find_vlm_dir


def _red_dot_b64(size=32):
    buf = io.BytesIO()
    Image.new("RGB", (size, size), (255, 0, 0)).save(buf, format="PNG")
    return base64.b64encode(buf.getvalue()).decode()


def test_find_vlm_dir_none_when_absent(tmp_path):
    assert find_vlm_dir([tmp_path]) is None


def test_caption_rejects_garbage():
    with pytest.raises(ValueError):
        caption_image_b64("!!!not-b64!!!")


def test_caption_missing_model_raises(tmp_path):
    with pytest.raises(EngineMissing):
        caption_image_b64(_red_dot_b64(), search_dirs=[tmp_path])


def test_caption_contract_no_model(monkeypatch):
    # UNIFIED_NO_ENGINE simulates a missing engine: 503 will-not-load, never 500.
    monkeypatch.setenv("UNIFIED_NO_ENGINE", "1")
    import unified_server as us
    from fastapi.testclient import TestClient
    c = TestClient(us.app)
    r = c.post("/v1/images/caption", json={"image": _red_dot_b64()})
    assert r.status_code == 503, r.text[:200]
    assert r.json()["error"] == "will not load"


def test_chat_completions_text_without_provider_503(monkeypatch):
    # Text-only chat is routed to an external LLM provider. Without one the
    # server must answer 503 with a clear reason, never 500.
    monkeypatch.delenv("LENSWRIGHT_LLM_BASE_URL", raising=False)
    monkeypatch.delenv("LENSWRIGHT_LLM_PROVIDER", raising=False)
    import unified_server as us
    from fastapi.testclient import TestClient
    c = TestClient(us.app)
    r = c.post("/v1/chat/completions", json={
        "model": "qwen3-vl-2b",
        "messages": [{"role": "user", "content": "hello"}],
    })
    assert r.status_code == 503, r.text[:200]
    assert r.json()["error"] == "no LLM provider configured"


def test_chat_completions_vision_no_model_503(monkeypatch):
    monkeypatch.setenv("UNIFIED_NO_ENGINE", "1")
    import unified_server as us
    from fastapi.testclient import TestClient
    c = TestClient(us.app)
    img = _red_dot_b64()
    r = c.post("/v1/chat/completions", json={
        "model": "qwen3-vl-2b",
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": "What is this?"},
            {"type": "image_url", "image_url": {"url": f"data:image/png;base64,{img}"}},
        ]}],
    })
    assert r.status_code == 503, r.text[:200]
    body = r.json()
    assert body["error"] == "will not load"


def test_caption_artifact_stores_returned_text(monkeypatch, tmp_path):
    # The endpoint reads the VLM result key; a stored artifact must contain the
    # caption text, not an empty file from a mismatched field name.
    monkeypatch.delenv("UNIFIED_NO_ENGINE", raising=False)
    import unified_server as us
    from unified.media import media_routes as mr
    from fastapi.testclient import TestClient

    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    monkeypatch.setattr(us._manager, "ensure", lambda *a, **k: None)
    from dataclasses import replace
    monkeypatch.setattr(mr, "_ctx", replace(mr._ctx, release_sd=lambda: None))
    monkeypatch.setattr(
        mr, "caption_image_b64",
        lambda *a, **k: {"text": "A red dot on white.", "elapsed": 0.0, "engine": "test"})

    r = TestClient(us.app).post("/v1/images/caption", json={"image": _red_dot_b64()})
    assert r.status_code == 200, r.text[:200]
    body = r.json()
    assert body["text"] == "A red dot on white."
    assert body["outputs"], "caption must leave an artifact behind"
    saved = tmp_path / "text" / body["outputs"][0]["name"]
    assert saved.read_text(encoding="utf-8") == "A red dot on white."
