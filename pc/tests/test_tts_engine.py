"""TTS model archive handling: a downloaded tarball is untrusted input."""
import io
import tarfile

import pytest

from unified.audio.tts_engine import _safe_extract


def _tar(entries: dict[str, bytes]) -> tarfile.TarFile:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as tf:
        for name, data in entries.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tf.addfile(info, io.BytesIO(data))
    buf.seek(0)
    return tarfile.open(fileobj=buf, mode="r")


def test_safe_extract_writes_normal_members(tmp_path):
    with _tar({"model/tts.json": b"{}", "model/voice.bin": b"v"}) as tf:
        _safe_extract(tf, tmp_path)
    assert (tmp_path / "model" / "tts.json").read_bytes() == b"{}"
    assert (tmp_path / "model" / "voice.bin").read_bytes() == b"v"


def test_safe_extract_rejects_traversal(tmp_path):
    with _tar({"../escape.txt": b"x"}) as tf:
        with pytest.raises(RuntimeError, match="escapes"):
            _safe_extract(tf, tmp_path)
    assert not (tmp_path.parent / "escape.txt").exists()


def test_safe_extract_rejects_links(tmp_path):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as tf:
        info = tarfile.TarInfo("link")
        info.type = tarfile.SYMTYPE
        info.linkname = "C:/Windows/System32"
        tf.addfile(info)
    buf.seek(0)
    with tarfile.open(fileobj=buf, mode="r") as tf:
        with pytest.raises(RuntimeError, match="unsafe"):
            _safe_extract(tf, tmp_path)
