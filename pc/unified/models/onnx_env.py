"""ONNX Runtime environment helpers.

Two jobs:
1. Register the NVIDIA DLL directories installed by the `nvidia-*` pip
   packages (cuDNN/cuBLAS) so onnxruntime-gpu can find them on Windows.
2. Pick execution providers per model kind:
   - `qdq`  : INT8 QDQ models. DirectML cannot fuse these graphs, so DML is
              skipped; CUDA (if available) or CPU is used.
   - `generic`: FP32/FP16 models. CUDA first, then DirectML, then CPU.

3. Offer the AMD Ryzen AI NPU when the installed onnxruntime has the VitisAI
   execution provider. That only happens on a machine with the Ryzen AI
   runtime, so the NPU is optional: every other machine behaves exactly as
   before. The NPU is never selected in `auto` unless `LENSWRIGHT_NPU=1`
   (INT8 QDQ CNN graphs are what it accelerates well; LLM/diffusion graphs
   are not).

Override with `LENSWRIGHT_ONNX_PROVIDER=cuda|rocm|dml|cpu|npu` (default: auto).
"""

import logging
logger = logging.getLogger(__name__)
import os
import sys
from pathlib import Path
from unified.error_log import suppressed

_REGISTERED = False


def register_nvidia_dlls() -> list:
    """Add pip-installed NVIDIA DLL directories to the Windows search path."""
    global _REGISTERED
    if _REGISTERED:
        return []
    dirs = []
    if sys.platform != "win32":
        return dirs
    try:
        import importlib.util
        spec = importlib.util.find_spec("nvidia")
        if spec and spec.submodule_search_locations:
            base = Path(next(iter(spec.submodule_search_locations)))
            for d in base.glob("*/bin"):
                dirs.append(str(d))
            for d in base.glob("*/bin/x86_64"):
                dirs.append(str(d))
    except Exception as exc:
        suppressed(logger, "register_nvidia_dlls", exc)
    # Also cover a standard CUDA toolkit install (cuDNN copied there).
    for env in ("CUDA_PATH",):
        root = os.environ.get(env)
        if root:
            bin_dir = Path(root) / "bin"
            if bin_dir.is_dir():
                dirs.append(str(bin_dir))
    for d in dirs:
        try:
            os.add_dll_directory(d)
        except Exception as exc:
            suppressed(logger, "register_nvidia_dlls", exc)
        os.environ["PATH"] = d + os.pathsep + os.environ.get("PATH", "")
    _REGISTERED = bool(dirs)
    return dirs


def available_providers() -> list:
    register_nvidia_dlls()
    try:
        import onnxruntime as ort
        return list(ort.get_available_providers())
    except Exception:
        return []


_CUDA_OPTS = {
    # HEURISTIC avoids the long cuDNN algorithm benchmark on the first run.
    # max_workspace=0 + kSameAsRequested keep the 6 GB card from thrashing
    # (default arena growth pushed 512x512 into shared memory and took 5+ min).
    "cudnn_conv_algo_search": "HEURISTIC",
    "cudnn_conv_use_max_workspace": "0",
    "arena_extend_strategy": "kSameAsRequested",
}
_CUDA = ("CUDAExecutionProvider", _CUDA_OPTS)

_VITISAI = "VitisAIExecutionProvider"


def _env_flag(name: str, default: bool = False) -> bool:
    raw = (os.environ.get(name) or "").strip().lower()
    if not raw:
        return default
    if raw in ("0", "false", "off", "no"):
        return False
    return True


def vitisai_options() -> dict:
    """Provider options for the Ryzen AI NPU (XDNA1/XDNA2).

    `target` X1 is Phoenix/Hawk Point (XDNA1); X2/X3 are newer parts. The
    config file ships with the Ryzen AI runtime; paths can be overridden for
    a custom install.
    """
    opts: dict = {"target": (os.environ.get("LENSWRIGHT_VITISAI_TARGET") or "X1").strip()}
    config = (os.environ.get("LENSWRIGHT_VITISAI_CONFIG") or "").strip()
    if not config:
        root = (os.environ.get("RYZEN_AI_INSTALLATION_PATH") or "").strip()
        if root:
            candidate = Path(root) / "voe-4.0-win_amd64" / "vaip_config.json"
            if candidate.is_file():
                config = str(candidate)
    if config:
        opts["config_file"] = config
    xclbin = (os.environ.get("LENSWRIGHT_VITISAI_XCLBIN") or "").strip()
    if xclbin:
        opts["xclbin"] = xclbin
    return opts


def npu_available() -> bool:
    """True when this onnxruntime build can run on an AMD Ryzen AI NPU.

    Detection is the execution provider itself: a plain `pip install
    onnxruntime` has no VitisAI EP, so the check is false everywhere else.
    """
    if not _env_flag("LENSWRIGHT_NPU", default=True):
        return False
    return _VITISAI in available_providers()


def pick_providers(kind: str = "generic") -> list:
    """Return the provider list for a model kind (`qdq` or `generic`)."""
    override = (os.environ.get("LENSWRIGHT_ONNX_PROVIDER") or "auto").strip().lower()
    avail = available_providers()

    if override == "cpu":
        return ["CPUExecutionProvider"]
    if override == "cuda":
        return ([_CUDA, "CPUExecutionProvider"]
                if "CUDAExecutionProvider" in avail else ["CPUExecutionProvider"])
    if override == "rocm":
        return (["ROCMExecutionProvider", "CPUExecutionProvider"]
                if "ROCMExecutionProvider" in avail else ["CPUExecutionProvider"])
    if override == "dml":
        if kind == "qdq":
            return ["CPUExecutionProvider"]
        return (["DmlExecutionProvider", "CPUExecutionProvider"]
                if "DmlExecutionProvider" in avail else ["CPUExecutionProvider"])
    if override == "npu":
        return ([(_VITISAI, vitisai_options()), "CPUExecutionProvider"]
                if _VITISAI in avail else ["CPUExecutionProvider"])

    # auto
    if _VITISAI in avail and _env_flag("LENSWRIGHT_NPU"):
        return [(_VITISAI, vitisai_options()), "CPUExecutionProvider"]
    if "CUDAExecutionProvider" in avail:
        return [_CUDA, "CPUExecutionProvider"]
    if kind != "qdq" and "ROCMExecutionProvider" in avail:
        return ["ROCMExecutionProvider", "CPUExecutionProvider"]
    if kind != "qdq" and "DmlExecutionProvider" in avail:
        return ["DmlExecutionProvider", "CPUExecutionProvider"]
    return ["CPUExecutionProvider"]


def provider_label(providers: list) -> str:
    if not providers:
        return "unknown"
    p = providers[0]
    if isinstance(p, (tuple, list)):
        p = p[0]
    return {
        "CUDAExecutionProvider": "cuda",
        "ROCMExecutionProvider": "rocm",
        "DmlExecutionProvider": "directml",
        "VitisAIExecutionProvider": "npu",
        "CPUExecutionProvider": "cpu",
    }.get(p, p)
