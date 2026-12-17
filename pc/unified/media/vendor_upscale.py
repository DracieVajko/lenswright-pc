"""GPU vendor detection and vendor-specific upscaler selection.

Detects NVIDIA / AMD / Intel GPUs and selects the best available
upscaler for the current hardware and installed tools.

Priority order:
  1. NVIDIA RTX VSR (via ffmpeg-nvvfx or NVIDIA Video Effects SDK)
  2. AMD FSR (via sr_amf filter in standard FFmpeg)
  3. Intel AI SR (via vpp_qsv ai_sr in FFmpeg master)
  4. Real-ESRGAN (NCNN/Vulkan, cross-platform fallback)
"""
import os
import shutil
import subprocess
import logging
from typing import Optional

logger = logging.getLogger(__name__)

# NVIDIA Video Effects SDK paths
NVVFX_PATHS = [
    r"C:\Program Files\NVIDIA Corporation\NVIDIA Video Effects",
    os.path.join(os.environ.get("PROGRAMFILES", ""), "NVIDIA Corporation", "NVIDIA Video Effects"),
]

# Known vendor upscaler availability
_vendor_cache: dict = {}


def detect_gpu_vendor() -> str:
    """Detect GPU vendor: 'nvidia', 'amd', 'intel', or 'unknown'."""
    try:
        # Try nvidia-smi first
        r = subprocess.run(
            ["nvidia-smi", "--query-gpu=name", "--format=csv,noheader"],
            capture_output=True, text=True, timeout=5)
        if r.returncode == 0 and r.stdout.strip():
            name = r.stdout.strip().lower()
            if "nvidia" in name or "geforce" in name or "rtx" in name or "quadro" in name:
                return "nvidia"
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        logger.debug("nvidia-smi probe failed: %s", exc)

    # Check via WMIC (Windows)
    try:
        r = subprocess.run(
            ["powershell", "-Command",
             "Get-WmiObject Win32_VideoController | Select-Object -ExpandProperty Name"],
            capture_output=True, text=True, timeout=10)
        if r.returncode == 0:
            names = r.stdout.lower()
            if "nvidia" in names or "geforce" in names or "rtx" in names or "quadro" in names:
                return "nvidia"
            if "amd" in names or "radeon" in names:
                return "amd"
            if "intel" in names or "iris" in names or "arc" in names:
                return "intel"
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        logger.debug("wmic GPU probe failed: %s", exc)

    # Check via lspci (Linux)
    try:
        r = subprocess.run(["lspci"], capture_output=True, text=True, timeout=5)
        if r.returncode == 0:
            out = r.stdout.lower()
            if "nvidia" in out:
                return "nvidia"
            if "amd" in out or "radeon" in out:
                return "amd"
            if "intel" in out:
                return "intel"
    except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
        logger.debug("lspci GPU probe failed: %s", exc)

    return "unknown"


def has_nvidia_vfx_sdk() -> bool:
    """Check if NVIDIA Video Effects SDK is installed."""
    for path in NVVFX_PATHS:
        if os.path.isdir(path):
            models = os.path.join(path, "models")
            if os.path.isdir(models):
                sr_models = [f for f in os.listdir(models) if f.startswith("SR_")]
                if sr_models:
                    return True
    return False


def _find_ffmpeg_nvvfx() -> Optional[str]:
    """Find the ffmpeg-nvvfx binary if installed."""
    # Explicit override (set after install): NVVFX_FFMPEG=<path to ffmpeg-nvvfx.exe>
    override = os.environ.get("NVVFX_FFMPEG", "").strip()
    if override and os.path.isfile(override):
        return override
    for name in ["ffmpeg-nvvfx", "ffmpeg-nvvfx.exe"]:
        p = shutil.which(name)
        if p:
            return p
    # Check common install locations (Windows + this machine's D: tools dir)
    user_profile = os.environ.get("USERPROFILE", "")
    for path in [
        r"D:\AI\tools\ffmpeg-nvvfx\ffmpeg-nvvfx-win64\ffmpeg-nvvfx.exe",
        os.path.join(user_profile, "tools", "ffmpeg-nvvfx", "ffmpeg-nvvfx.exe"),
        r"C:\ffmpeg-nvvfx\ffmpeg.exe",
        r"C:\ffmpeg-nvvfx\ffmpeg-nvvfx.exe",
        os.path.join(os.environ.get("PROGRAMFILES", ""), "ffmpeg-nvvfx", "ffmpeg.exe"),
    ]:
        if os.path.isfile(path):
            return path
    return None


def has_ffmpeg_filter(filter_name: str, ffmpeg_path: str = "ffmpeg") -> bool:
    """Check if a specific filter is available in the installed FFmpeg."""
    # For nvvfx, also check ffmpeg-nvvfx binary
    if filter_name == "nvvfx":
        nvvfx_bin = _find_ffmpeg_nvvfx()
        if nvvfx_bin:
            try:
                r = subprocess.run(
                    [nvvfx_bin, "-filters"],
                    capture_output=True, text=True, timeout=10)
                if filter_name in r.stdout:
                    return True
            except (FileNotFoundError, subprocess.TimeoutExpired) as exc:
                logger.debug("nvidia filter probe failed: %s", exc)
    try:
        r = subprocess.run(
            [ffmpeg_path, "-filters"],
            capture_output=True, text=True, timeout=10)
        return filter_name in r.stdout
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return False


def has_ffmpeg_option(filter_name: str, option: str, ffmpeg_path: str = "ffmpeg") -> bool:
    """Check if a filter option is available (e.g., ai_sr in vpp_qsv)."""
    try:
        r = subprocess.run(
            [ffmpeg_path, "-h", f"filter={filter_name}"],
            capture_output=True, text=True, timeout=10)
        return option in r.stdout
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return False


def detect_available_upscalers(ffmpeg_path: str = "ffmpeg") -> dict:
    """Detect which upscalers are available on this system.

    Returns a dict with keys: nvidia_vsr, amd_fsr, intel_ai_sr, realesrgan, ffmpeg_sr_amf, ffmpeg_vpp_qsv
    """
    cache_key = ffmpeg_path
    if cache_key in _vendor_cache:
        return _vendor_cache[cache_key]

    vendor = detect_gpu_vendor()
    nvvfx_bin = _find_ffmpeg_nvvfx()
    result = {
        "vendor": vendor,
        "nvvfx_binary": nvvfx_bin or "",
        "nvidia_vsr": False,
        "amd_fsr": False,
        "intel_ai_sr": False,
        "realesrgan": False,
    }

    # Check FFmpeg filters
    result["ffmpeg_sr_amf"] = has_ffmpeg_filter("sr_amf", ffmpeg_path)
    result["ffmpeg_vpp_qsv"] = has_ffmpeg_filter("vpp_qsv", ffmpeg_path)
    result["ffmpeg_vpp_qsv_ai_sr"] = has_ffmpeg_option("vpp_qsv", "ai_sr", ffmpeg_path)

    # Check vendor-specific
    if vendor == "nvidia":
        result["nvidia_vsr"] = has_nvidia_vfx_sdk()
    if vendor == "amd":
        result["amd_fsr"] = result["ffmpeg_sr_amf"]
    if vendor == "intel":
        result["intel_ai_sr"] = result["ffmpeg_vpp_qsv_ai_sr"]

    # Check Real-ESRGAN (cross-platform fallback)
    try:
        import unified.media.upscale as _us  # noqa: F401  (availability probe)
        result["realesrgan"] = True
    except Exception:
        # Check if realesrgan binary exists
        realesrgan_paths = ["realesrgan-ncnn-vulkan", "realesrgan", "realesrgan-ncnn-vulkan.exe"]
        for p in realesrgan_paths:
            if shutil.which(p):
                result["realesrgan"] = True
                break

    _vendor_cache[cache_key] = result
    return result


def get_best_upscaler(ffmpeg_path: str = "ffmpeg") -> str:
    """Return the best available upscaler name for this system.

    Priority: vendor-specific AI upscalers > Real-ESRGAN > bicubic

    Only returns a vendor upscaler if the required FFmpeg filter is actually
    available in the installed FFmpeg binary.
    """
    avail = detect_available_upscalers(ffmpeg_path)
    vendor = avail["vendor"]

    if vendor == "nvidia" and avail["nvidia_vsr"]:
        # Check if nvvfx filter is available in FFmpeg
        if has_ffmpeg_filter("nvvfx", ffmpeg_path):
            return "nvidia_rtx_vsr"

    if vendor == "amd" and avail["amd_fsr"] and avail["ffmpeg_sr_amf"]:
        return "amd_fsr"

    if vendor == "intel" and avail["intel_ai_sr"] and avail["ffmpeg_vpp_qsv_ai_sr"]:
        return "intel_ai_sr"

    # Fallback to Real-ESRGAN (cross-platform)
    if avail["realesrgan"]:
        return "realesrgan"

    # Last resort: bicubic (always available)
    return "bicubic"


def build_upscale_ffmpeg_cmd(
    input_path: str,
    output_path: str,
    scale: int,
    upscaler: str = "auto",
    ffmpeg_path: str = "ffmpeg",
) -> list[str] | None:
    """Build an FFmpeg command for video upscaling using the best available method.

    Returns a list of command arguments.
    """
    if upscaler == "auto":
        upscaler = get_best_upscaler(ffmpeg_path)

    if upscaler == "nvidia_rtx_vsr":
        # Requires ffmpeg-nvvfx fork
        nvvfx_bin = _find_ffmpeg_nvvfx() or ffmpeg_path
        quality = "ultra"
        return [
            nvvfx_bin, "-y", "-v", "error",
            "-hwaccel", "d3d11va", "-hwaccel_output_format", "d3d11",
            "-i", input_path,
            "-vf", f"nvvfx=mode=superres:quality={quality}:scale={scale}",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "18",
            "-pix_fmt", "yuv420p", "-c:a", "copy", "-shortest",
            output_path,
        ]

    elif upscaler == "amd_fsr":
        # sr_amf filter (available in standard FFmpeg with --enable-amf)
        return [
            ffmpeg_path, "-y", "-v", "error",
            "-hwaccel", "amf", "-hwaccel_output_format", "amf",
            "-i", input_path,
            "-vf", f"sr_amf=-2:{scale}*ih:algorithm=sr1-1",
            "-c:v", "hevc_amf", "-quality", "quality", "-rc", "vbr",
            "-b:v", "8M", "-c:a", "copy", "-shortest",
            output_path,
        ]

    elif upscaler == "intel_ai_sr":
        # vpp_qsv with ai_sr (needs FFmpeg master build)
        return [
            ffmpeg_path, "-y", "-v", "error",
            "-hwaccel", "qsv", "-hwaccel_output_format", "qsv",
            "-i", input_path,
            "-vf", f"vpp_qsv=ai_sr=1:w=iw*{scale}:h=ih*{scale}",
            "-c:v", "hevc_qsv", "-global_quality", "20", "-c:a", "copy", "-shortest",
            output_path,
        ]

    else:
        # Fallback: Real-ESRGAN (NCNN/Vulkan) - cross-platform
        # This is handled by the existing frame-by-frame pipeline
        return None


def get_upscaler_info() -> dict:
    """Return a summary of available upscalers for the UI/API."""
    avail = detect_available_upscalers()
    best = get_best_upscaler()
    return {
        "vendor": avail["vendor"],
        "best": best,
        "available": {k: v for k, v in avail.items() if k != "vendor"},
        "description": {
            "nvidia_rtx_vsr": "NVIDIA RTX Video Super Resolution (AI, RTX 20+)",
            "amd_fsr": "AMD FidelityFX Super Resolution (FSR 1.0, AMF)",
            "intel_ai_sr": "Intel oneVPL AI Super Resolution (Arc/Iris Xe)",
            "realesrgan": "Real-ESRGAN (NCNN/Vulkan, cross-platform)",
            "bicubic": "Bicubic (software, always available)",
        }.get(best, "Unknown"),
    }
