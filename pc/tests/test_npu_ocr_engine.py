"""The optional NPU OCR engine (ppocr-npu) never claims to work without a server."""
import io
import json

import pytest

from unified.media import ocr_engine as oe


def test_unconfigured_npu_ocr_is_unavailable(monkeypatch):
    monkeypatch.delenv("LENSWRIGHT_NPU_OCR_URL", raising=False)
    assert oe.npu_ocr_url() == ""
    assert oe.npu_ocr_available() is False
    eng = oe.OCREngine("ppocr-npu")
    assert eng.is_installed() is False
    assert eng.init() is False
    assert "npu_server" in eng.last_error


def test_unreachable_url_is_unavailable(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_NPU_OCR_URL", "http://127.0.0.1:9")
    assert oe.npu_ocr_available(timeout=0.2) is False


def test_reachable_server_transcribes_lines(monkeypatch):
    class Resp(io.BytesIO):
        status = 200

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

    payload = {"lines": [{"text": "Hello"}, {"text": "NPU world"}], "count": 2}

    def fake_urlopen(req, timeout=None):
        url = req if isinstance(req, str) else req.full_url
        if str(url).endswith("/health"):
            return Resp(b'{"status": "ok"}')
        return Resp(json.dumps(payload).encode())

    import urllib.request
    monkeypatch.setenv("LENSWRIGHT_NPU_OCR_URL", "http://127.0.0.1:8137/")
    monkeypatch.setattr(urllib.request, "urlopen", fake_urlopen)

    eng = oe.OCREngine("ppocr-npu")
    assert oe.npu_ocr_url() == "http://127.0.0.1:8137"
    assert eng.init() is True

    from PIL import Image
    text = eng.transcribe_pil(Image.new("RGB", (8, 8), "white"), language="en")
    assert text == "Hello\nNPU world"


def test_provider_label_unchanged():
    assert oe.resolve_ocr_model("ppocr-npu") == "ppocr-npu"
