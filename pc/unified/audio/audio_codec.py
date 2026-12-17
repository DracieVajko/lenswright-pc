"""One audio contract shared by every TTS backend.

Backends differ in where the samples come from, not in what the HTTP layer
needs: ``synthesize_bytes(text, voice, speed, fmt) -> (bytes, content_type)``.
Keeping the WAV writer and the ffmpeg encoder here means the route never has
to branch on which backend produced the audio.
"""
from __future__ import annotations

import array
import io
import logging
import subprocess
import tempfile
import wave
from pathlib import Path
from typing import Protocol, Sequence

logger = logging.getLogger(__name__)

CONTENT_TYPES = {
    "mp3": "audio/mpeg",
    "aac": "audio/aac",
    "m4a": "audio/mp4",
    "wav": "audio/wav",
    "opus": "audio/opus",
    "ogg": "audio/ogg",
    "flac": "audio/flac",
}
SUPPORTED_FORMATS = tuple(CONTENT_TYPES)
_CODEC_ARGS = {
    "mp3": ["-c:a", "libmp3lame", "-q:a", "2"],
    "aac": ["-c:a", "aac", "-b:a", "128k"],
    "m4a": ["-c:a", "aac", "-b:a", "128k"],
    "opus": ["-c:a", "libopus", "-b:a", "96k"],
    "ogg": ["-c:a", "libvorbis", "-q:a", "4"],
    "flac": ["-c:a", "flac"],
}


class TTSBackend(Protocol):
    """What a TTS backend must provide to be usable from the routes."""

    def synthesize_bytes(self, text: str, voice: str, speed: float = 1.0,
                         fmt: str = "mp3") -> tuple[bytes, str]:
        """Encode `text` and return (audio bytes, MIME type)."""
        ...

    def voices(self) -> list[dict[str, str]]:
        """Available voices as {id, name} dicts."""
        ...


def normalize_format(fmt: str | None, default: str = "mp3") -> str:
    value = (fmt or default).lower().strip().lstrip(".")
    return value if value in CONTENT_TYPES else default


def wav_bytes(samples: Sequence[float], sample_rate: int) -> bytes:
    """16-bit mono PCM WAV from float samples in [-1, 1]."""
    buf = io.BytesIO()
    with wave.open(buf, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sample_rate)
        pcm = array.array(
            "h", [int(max(-1.0, min(1.0, s)) * 32767) for s in samples])
        w.writeframes(pcm.tobytes())
    return buf.getvalue()


def encode_audio(wav: bytes, fmt: str = "mp3") -> tuple[bytes, str]:
    """Return (audio bytes, MIME type) for `wav`, converting with ffmpeg."""
    fmt = normalize_format(fmt)
    if fmt == "wav":
        return wav, CONTENT_TYPES["wav"]
    with tempfile.TemporaryDirectory(prefix="lenswright_tts_") as tmpdir:
        src = Path(tmpdir) / "out.wav"
        dst = Path(tmpdir) / f"out.{fmt}"
        src.write_bytes(wav)
        subprocess.run(
            ["ffmpeg", "-y", "-v", "error", "-i", str(src),
             *_CODEC_ARGS[fmt], str(dst)],
            check=True)
        return dst.read_bytes(), CONTENT_TYPES[fmt]
