"""KittenTTS mini 0.8 — lightweight English TTS (80M params, 8 voices, 24 kHz).

Runs on CPU via ONNX (no PyTorch needed at inference). English only.
Wraps the `kittenml` package; auto-downloads on first use.
"""
import logging
import threading
from pathlib import Path

from unified.audio.audio_codec import encode_audio, wav_bytes
from .. import runtime_paths

logger = logging.getLogger(__name__)

HERE = Path(__file__).resolve().parent.parent.parent
MODELS_DIR = runtime_paths.models_dir()
MODEL_ID = "KittenML/kitten-tts-mini-0.8"

_lock = threading.Lock()
_tts = None
_last_error = ""


def is_installed() -> bool:
    """True when the kittenml package is importable (weights auto-download)."""
    try:
        import kittenml  # noqa: F401
        return True
    except Exception:
        return False


def get_tts():
    global _tts, _last_error
    with _lock:
        if _tts is not None:
            return _tts
        try:
            from kittenml import KittenTTS
            _tts = KittenTTS(MODEL_ID)
            _last_error = ""
            return _tts
        except Exception as e:
            _last_error = f"kitten-tts load failed: {str(e)[:200]}"
            logger.error(_last_error)
            return None


def last_error() -> str:
    return _last_error


def voices() -> list[dict[str, str]]:
    tts = get_tts()
    if tts is None:
        return []
    try:
        return [{"id": str(v), "name": str(v)} for v in tts.available_voices]
    except Exception:
        return []


def synthesize(text: str, voice: str = "Jasper", speed: float = 1.0):
    """Return (samples: list[float], sample_rate: int)."""
    tts = get_tts()
    if tts is None:
        raise RuntimeError(_last_error or "kitten-tts unavailable")
    rate = max(0.25, min(4.0, float(speed or 1.0)))
    audio = tts.generate(text, voice=voice, speed=rate)
    return list(audio), 24000


def synthesize_bytes(text: str, voice: str = "Jasper", speed: float = 1.0,
                     fmt: str = "wav") -> tuple[bytes, str]:
    """Return (audio_bytes, content_type), same contract as tts_engine."""
    samples, sr = synthesize(text, voice, speed)
    return encode_audio(wav_bytes(samples, sr), fmt)


def release() -> bool:
    global _tts
    with _lock:
        had = _tts is not None
        _tts = None
        return had
