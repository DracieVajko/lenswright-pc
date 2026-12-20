"""One place that decides which accelerator a runtime should use.

Facts this module encodes (verified against the runtimes, not assumed):

* PyTorch exposes an AMD ROCm GPU through the same ``torch.cuda`` API as an
  NVIDIA card, but only in ROCm builds (Linux). ``torch.version.hip`` tells
  them apart.
* CTranslate2 (faster-whisper) accelerates only on NVIDIA CUDA. On an AMD GPU
  it stays on the CPU, so a request for ``cuda`` must not be attempted blindly.
* ONNX Runtime on Windows can use DirectML on AMD; that is handled by
  ``unified.models.onnx_env`` and is reported here, not selected twice.
* Apple Silicon uses MPS.

Detection never loads a model and never initializes a GPU runtime beyond what
the imported framework already does. Missing data is reported as unknown.
"""
from __future__ import annotations

import logging
logger = logging.getLogger(__name__)

import os
import sys
from unified.error_log import suppressed


def platform_family() -> str:
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform == "darwin":
        return "macos"
    return "linux"


def cpu_threads() -> int:
    """Threads for CPU inference: env override, else logical cores."""
    try:
        wanted = int(os.environ.get("LENSWRIGHT_CPU_THREADS", "0"))
    except ValueError:
        wanted = 0
    return wanted if wanted > 0 else max(1, os.cpu_count() or 1)


def _torch():
    try:
        import torch

        return torch
    except Exception:
        return None


def rocm_available() -> bool:
    torch = _torch()
    if torch is None:
        return False
    try:
        return bool(torch.cuda.is_available() and getattr(torch.version, "hip", None))
    except Exception:
        return False


def cuda_available() -> bool:
    """NVIDIA CUDA only; a ROCm device is not reported as CUDA here."""
    torch = _torch()
    if torch is None:
        return False
    try:
        return bool(torch.cuda.is_available() and not getattr(torch.version, "hip", None))
    except Exception:
        return False


def mps_available() -> bool:
    torch = _torch()
    if torch is None:
        return False
    try:
        return bool(getattr(torch.backends, "mps", None) and torch.backends.mps.is_available())
    except Exception:
        return False


def torch_device() -> str:
    """Device string for PyTorch code: cuda (NVIDIA or ROCm), mps, or cpu."""
    if cuda_available() or rocm_available():
        return "cuda"
    if mps_available():
        return "mps"
    return "cpu"


def torch_dtype():
    """A safe dtype for the selected device (bf16 when the GPU supports it)."""
    torch = _torch()
    if torch is None:
        return None
    device = torch_device()
    if device == "cuda":
        try:
            return torch.bfloat16 if torch.cuda.is_bf16_supported() else torch.float16
        except Exception:
            return torch.float16
    if device == "mps":
        return torch.float16
    return torch.float32


def accelerator_label() -> str:
    """Short human label: nvidia-cuda, amd-rocm, apple-mps, directml or cpu."""
    if rocm_available():
        return "amd-rocm"
    if cuda_available():
        return "nvidia-cuda"
    if mps_available():
        return "apple-mps"
    try:
        from unified.models.onnx_env import available_providers

        providers = available_providers()
        if "ROCMExecutionProvider" in providers:
            return "amd-rocm"
        # OpenVINO is Intel-only and more specific than DirectML, which also
        # runs on Intel iGPU (and AMD).
        if "OpenVINOExecutionProvider" in providers:
            return "intel-openvino"
        if "DmlExecutionProvider" in providers:
            return "directml"
    except Exception as exc:
        suppressed(logger, "accelerator_label", exc)
    return "cpu"


def npu_available() -> bool:
    """AMD Ryzen AI NPU usable through ONNX Runtime's VitisAI provider.

    Only true where the Ryzen AI runtime is installed (Windows install dir or
    the Linux amdxdna driver + a VitisAI-enabled onnxruntime). The NPU is a
    helper accelerator, not a replacement for the GPU, so it never changes
    `accelerator_label()`.
    """
    if (os.environ.get("LENSWRIGHT_NPU") or "").strip().lower() in ("0", "false", "off", "no"):
        return False
    fam = platform_family()
    if fam == "windows":
        root = os.environ.get("RYZEN_AI_INSTALLATION_PATH") or r"C:\Program Files\RyzenAI"
        if not os.path.isdir(root):
            return False
    elif fam == "linux":
        if not os.path.isdir("/dev/accel") and not os.path.isdir("/dev/xdna"):
            return False
    else:
        return False
    try:
        from unified.models.onnx_env import available_providers

        return "VitisAIExecutionProvider" in available_providers()
    except Exception as exc:
        suppressed(logger, "npu_available", exc)
        return False


def npu_label() -> str:
    """`amd-ryzenai-npu` when usable, else an empty string."""
    return "amd-ryzenai-npu" if npu_available() else ""


def nvidia_present() -> bool:
    """Whether an NVIDIA CUDA device is actually usable.

    The CTranslate2 CUDA probe can return compute types on a machine with no
    CUDA device (observed on AMD Windows: the first probe raises, a later one
    reports float32). Device presence is therefore checked first.
    """
    torch = _torch()
    if torch is not None:
        try:
            return bool(torch.cuda.is_available()
                        and not getattr(torch.version, "hip", None))
        except Exception as exc:
            suppressed(logger, "nvidia_present", exc)
    import shutil

    return shutil.which("nvidia-smi") is not None


def ctranslate2_device() -> tuple[str, str]:
    """(device, compute_type) for faster-whisper.

    An AMD GPU is deliberately mapped to the CPU: CTranslate2 has no ROCm
    backend, so asking for cuda there would only raise and fall back.
    """
    wanted = (os.environ.get("WHISPER_DEVICE") or "auto").strip().lower()
    cpu_compute = (os.environ.get("WHISPER_COMPUTE") or "int8").strip() or "int8"
    if wanted in ("cpu", "off"):
        return "cpu", cpu_compute
    if rocm_available() or mps_available() or not nvidia_present():
        return "cpu", cpu_compute
    try:
        import ctranslate2

        cuda_types = ctranslate2.get_supported_compute_types("cuda")
    except Exception:
        cuda_types = set()
    if cuda_types:
        return "cuda", "float16" if "float16" in cuda_types else "float32"
    return "cpu", cpu_compute


def summary() -> dict:
    """JSON-friendly view for /v1/settings and diagnostics."""
    torch = _torch()
    return {
        "platform": platform_family(),
        "accelerator": accelerator_label(),
        "torch_device": torch_device() if torch is not None else "not-installed",
        "torch_version": getattr(torch, "__version__", None) if torch else None,
        "rocm": rocm_available(),
        "cuda": cuda_available(),
        "mps": mps_available(),
        "cpu_threads": cpu_threads(),
        "asr_device": ctranslate2_device()[0],
        "asr_compute": ctranslate2_device()[1],
    }
