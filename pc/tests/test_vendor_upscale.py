"""Vendor upscaler detection selects backends from stubbed probes."""
from unified.media import vendor_upscale as vu


def test_detect_available_upscalers_for_amd(monkeypatch):
    monkeypatch.setattr(vu, "detect_gpu_vendor", lambda: "amd")
    monkeypatch.setattr(vu, "_find_ffmpeg_nvvfx", lambda: None)
    monkeypatch.setattr(vu, "has_ffmpeg_filter",
                        lambda name, path="ffmpeg": name == "sr_amf")
    monkeypatch.setattr(vu, "has_ffmpeg_option",
                        lambda f, o, path="ffmpeg": True)
    vu._vendor_cache.clear()
    info = vu.detect_available_upscalers("ffmpeg-test")
    assert info["vendor"] == "amd"
    assert info["ffmpeg_sr_amf"] is True
    assert info["amd_fsr"] is True
    assert info["ffmpeg_vpp_qsv_ai_sr"] is True
    assert info["nvidia_vsr"] is False


def test_detect_available_upscalers_for_nvidia(monkeypatch):
    monkeypatch.setattr(vu, "detect_gpu_vendor", lambda: "nvidia")
    monkeypatch.setattr(vu, "_find_ffmpeg_nvvfx", lambda: "/opt/nvvfx")
    monkeypatch.setattr(vu, "has_nvidia_vfx_sdk", lambda: True)
    monkeypatch.setattr(vu, "has_ffmpeg_filter", lambda name, path="ffmpeg": False)
    monkeypatch.setattr(vu, "has_ffmpeg_option", lambda f, o, path="ffmpeg": False)
    vu._vendor_cache.clear()
    info = vu.detect_available_upscalers("ffmpeg-test2")
    assert info["vendor"] == "nvidia"
    assert info["nvidia_vsr"] is True
    assert info["nvvfx_binary"] == "/opt/nvvfx"
    assert info["amd_fsr"] is False
