"""yt-dlp wrapper: bad URL, missing yt-dlp, success, and argument safety."""
import pytest

from unified.media import ytdlp
from unified.media.ytdlp import DownloadFailed, YtDlpMissing, download_audio


def test_missing_ytdlp(monkeypatch):
    monkeypatch.setattr("unified.media.ytdlp._have_ytdlp", lambda: False)
    with pytest.raises(YtDlpMissing):
        download_audio("https://example.com/x", tmpdir="/tmp")


def test_invalid_url():
    with pytest.raises(DownloadFailed):
        download_audio("not-a-url", tmpdir="/tmp")


def test_download_audio_success(monkeypatch, tmp_path):
    def fake(url, tmpdir):
        out = tmp_path / "out.wav"
        out.write_bytes(b"RIFF" + b"\x00" * 64)
        return str(out)
    monkeypatch.setattr("unified.media.ytdlp._have_ytdlp", lambda: True)
    monkeypatch.setattr("unified.media.ytdlp._run", fake)
    p = download_audio("https://example.com/x.wav", tmpdir=str(tmp_path))
    assert p.endswith(".wav") and (tmp_path / "out.wav").exists()


@pytest.mark.parametrize("url", [
    "file:///C:/Windows/win.ini",
    "ftp://example.com/a.mp3",
    "not-a-url",
    "http://",
    "",
])
def test_validate_url_rejects_non_http(url):
    with pytest.raises(ytdlp.DownloadFailed):
        ytdlp.validate_url(url)


def test_validate_url_accepts_http_and_https():
    assert ytdlp.validate_url("https://example.com/a.mp3") == "https://example.com/a.mp3"
    assert ytdlp.validate_url("http://127.0.0.1:9000/x") == "http://127.0.0.1:9000/x"


def test_url_is_passed_after_double_dash(monkeypatch, tmp_path):
    """An option-shaped URL must never be parsed by yt-dlp as an option."""
    captured = {}

    def fake_run(cmd, **kwargs):
        captured["cmd"] = cmd

        class Result:
            returncode = 1
            stderr = "stop"
            stdout = ""

        return Result()

    monkeypatch.setattr(ytdlp.subprocess, "run", fake_run)
    monkeypatch.setattr(ytdlp.shutil, "which", lambda name: "yt-dlp")
    with pytest.raises(ytdlp.DownloadFailed):
        ytdlp._run("--exec=calc://x", str(tmp_path))
    cmd = captured["cmd"]
    assert cmd[-2:] == ["--", "--exec=calc://x"]
