"""One TTS contract: both backends return (bytes, mime) for the same call."""
import inspect

from unified.audio import audio_codec, kitten_tts, tts_engine


def test_backends_share_synthesize_bytes_signature():
    def params(fn):
        return tuple(inspect.signature(fn).parameters)

    assert params(tts_engine.synthesize_bytes) == params(kitten_tts.synthesize_bytes)
    assert params(tts_engine.synthesize_bytes) == ("text", "voice", "speed", "fmt")


def test_wav_bytes_is_a_valid_wav():
    import io
    import wave

    data = audio_codec.wav_bytes([0.0, 0.5, -0.5], 24000)
    with wave.open(io.BytesIO(data), "rb") as w:
        assert w.getnchannels() == 1
        assert w.getframerate() == 24000
        assert w.getnframes() == 3


def test_unknown_format_falls_back_to_default():
    assert audio_codec.normalize_format("xyz") == "mp3"
    assert audio_codec.normalize_format("WAV") == "wav"
    assert audio_codec.normalize_format(None, "wav") == "wav"


def test_audio_speech_uses_backend_contract(monkeypatch):
    from fastapi.testclient import TestClient

    import unified_server as us

    calls = {}

    def fake(text, voice="0", speed=1.0, fmt="mp3"):
        calls.update(text=text, voice=voice, fmt=fmt)
        return b"RIFFfake", "audio/wav"

    monkeypatch.setattr(tts_engine, "synthesize_bytes", fake)
    r = TestClient(us.app).post(
        "/v1/audio/speech", json={"input": "hello", "response_format": "wav"})
    assert r.status_code == 200, r.text[:200]
    assert r.headers["content-type"].startswith("audio/wav")
    assert calls == {"text": "hello", "voice": "0", "fmt": "wav"}
