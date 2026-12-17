"""Audio splitter helpers that do not invoke ffmpeg."""
import pytest

import unified.audio.audio_splitter as aud


def test_format_timestamp():
    assert aud.format_timestamp(0) == "00:00:00"
    assert aud.format_timestamp(3661) == "01:01:01"
    assert aud.format_timestamp(59.9) == "00:00:59"


def test_cleanup_chunks_removes_files(tmp_path):
    first = tmp_path / "chunk_a.wav"
    first.write_bytes(b"x")
    aud.cleanup_chunks([(first, 0.0, 1.0)])
    assert not first.exists()


def test_transcribe_chunks_raises_on_chunk_failure(tmp_path):
    chunks = [(tmp_path / "chunk_0.wav", 0.0, 1.0),
              (tmp_path / "chunk_1.wav", 1.0, 2.0)]
    calls = {"n": 0}

    def fn(path, language):
        calls["n"] += 1
        if calls["n"] == 2:
            raise RuntimeError("decoder failed")
        return "hello", "en"

    with pytest.raises(RuntimeError, match="chunk transcription failed"):
        aud.transcribe_chunks(chunks, fn)
