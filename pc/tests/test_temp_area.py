import os
import tempfile
import time

from unified import temp_area


def test_sweep_removes_only_old_entries(tmp_path):
    area = tmp_path / "lenswright-tmp"
    area.mkdir()
    old_file = area / "tmpold.wav"
    old_file.write_bytes(b"x")
    old_dir = area / "lenswright-video-1"
    old_dir.mkdir()
    (old_dir / "frame.png").write_bytes(b"x")
    young = area / "tmpyoung.wav"
    young.write_bytes(b"x")
    past = time.time() - 2 * temp_area.MAX_AGE
    for p in (old_file, old_dir):
        os.utime(p, (past, past))
    assert temp_area.sweep(area) == 2
    assert young.exists() and not old_file.exists() and not old_dir.exists()


def test_sweep_missing_folder(tmp_path):
    assert temp_area.sweep(tmp_path / "nope") == 0


def test_install_uses_own_folder(tmp_path, monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_TEMP_ROOT", str(tmp_path))
    monkeypatch.setattr(tempfile, "tempdir", tempfile.tempdir)
    area = temp_area.install()
    assert area == tmp_path / "lenswright-tmp"
    fd, name = tempfile.mkstemp()
    os.close(fd)
    assert os.path.dirname(name) == str(area)
