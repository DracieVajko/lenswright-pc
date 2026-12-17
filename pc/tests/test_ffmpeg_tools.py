"""FFmpeg preset metadata; no ffmpeg process is started."""
import unified.media.ffmpeg_tools as ft


def test_presets_have_all_families():
    presets = ft.get_presets()
    assert set(presets) == {"video", "audio", "image", "resize"}
    assert presets["video"]
    assert presets["audio"]


def test_missing_input_returns_empty_info(tmp_path):
    info = ft.get_media_info(tmp_path / "missing.mp4")
    assert isinstance(info, dict)
    assert not info


def test_resize_rejects_filter_injection(tmp_path):
    """resize is interpolated into -vf, so only digits and one x are allowed."""
    import pytest

    for bad in ("640x480,drawtext=textfile=x", "640x480;movie=x", "1x1x1",
                "640x", "ax480", "640x480 -f evil"):
        with pytest.raises(ValueError, match="Invalid resize"):
            ft.convert_video(tmp_path / "missing.mp4", resize=bad)


def test_ffmpeg_run_rejects_paths_and_file_filters():
    """The custom-flags tool must not become a file read/write primitive."""
    from fastapi.testclient import TestClient

    import unified_server as us

    client = TestClient(us.app)
    files = {"file": ("x.mp4", b"not-a-video", "video/mp4")}
    for flags in (r"-vf movie=C:\Windows\win.ini", r"-y C:\evil.mp4",
                  r"-attach C:\x", "-vf subtitles=/etc/passwd",
                  "-filter_complex_script C:/x.txt"):
        r = client.post("/v1/ffmpeg/run", files=files, data={"flags": flags})
        assert r.status_code == 400, flags


def test_extract_audio_rejects_unknown_format(tmp_path):
    """An unknown format is a client error, not PCM bytes under a random suffix."""
    import pytest

    with pytest.raises(ValueError, match="Unknown audio format"):
        ft.extract_audio(tmp_path / "clip.mp4", audio_format="xyz")
