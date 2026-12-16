"""Free-RAM pre-flight for heavy checkpoints.

A torch load materialises the weights in RAM. When they do not fit, torch can
fault inside `torch_cpu.dll` (0xc0000005) and take the whole server process with
it — observed three times with GLM-OCR before this guard existed. Refusing the
load with real numbers keeps the API alive and tells the caller what to free.

The factor is a heuristic: loading needs the checkpoint plus a copy/buffer for
dtype conversion, so 1.5x plus a fixed headroom catches the "1 GB free, 7 GB
model" case without refusing loads that would have fit.
"""
from __future__ import annotations

import logging
from pathlib import Path

logger = logging.getLogger(__name__)

# Files a checkpoint loader actually materialises.
WEIGHT_SUFFIXES = (".safetensors", ".bin", ".pt", ".pth", ".gguf", ".ckpt")


def free_ram_gb() -> float | None:
    """Free physical memory in GB, or None when it cannot be measured."""
    try:
        import ctypes

        class _MemStatus(ctypes.Structure):
            _fields_ = [("dwLength", ctypes.c_ulong),
                        ("dwMemoryLoad", ctypes.c_ulong),
                        ("ullTotalPhys", ctypes.c_ulonglong),
                        ("ullAvailPhys", ctypes.c_ulonglong),
                        ("ullTotalPageFile", ctypes.c_ulonglong),
                        ("ullAvailPageFile", ctypes.c_ulonglong),
                        ("ullTotalVirtual", ctypes.c_ulonglong),
                        ("ullAvailVirtual", ctypes.c_ulonglong),
                        ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
        st = _MemStatus()
        st.dwLength = ctypes.sizeof(_MemStatus)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
            return st.ullAvailPhys / (1024 ** 3)
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    try:
        with open("/proc/meminfo") as f:
            for line in f:
                if line.startswith("MemAvailable:"):
                    return int(line.split()[1]) / (1024 ** 2)
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    return None


def total_ram_gb() -> float | None:
    """Installed RAM in GB, or None when it cannot be measured."""
    free = free_ram_gb()
    if free is None:
        return None
    try:
        import ctypes

        class _MemStatus(ctypes.Structure):
            _fields_ = [("dwLength", ctypes.c_ulong),
                        ("dwMemoryLoad", ctypes.c_ulong),
                        ("ullTotalPhys", ctypes.c_ulonglong),
                        ("ullAvailPhys", ctypes.c_ulonglong),
                        ("ullTotalPageFile", ctypes.c_ulonglong),
                        ("ullAvailPageFile", ctypes.c_ulonglong),
                        ("ullTotalVirtual", ctypes.c_ulonglong),
                        ("ullAvailVirtual", ctypes.c_ulonglong),
                        ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
        st = _MemStatus()
        st.dwLength = ctypes.sizeof(_MemStatus)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
            return st.ullTotalPhys / (1024 ** 3)
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    try:
        with open("/proc/meminfo") as f:
            for line in f:
                if line.startswith("MemTotal:"):
                    return int(line.split()[1]) / (1024 ** 2)
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    return None


def checkpoint_gb(path) -> float:
    """On-disk size of the weight files under `path` (0.0 when there are none)."""
    root = Path(path)
    total = 0
    try:
        if root.is_file():
            return root.stat().st_size / (1024 ** 3)
        for f in root.rglob("*"):
            if f.suffix.lower() in WEIGHT_SUFFIXES and f.is_file():
                total += f.stat().st_size
    except Exception as e:
        logger.debug("could not size checkpoint %s: %s", path, e)
        return 0.0
    return total / (1024 ** 3)


def requirement_gb(weights_gb: float, *, factor: float = 1.5,
                   headroom_gb: float = 1.0) -> float:
    return round(max(0.0, float(weights_gb)) * factor + headroom_gb, 1)


def refusal(what_or_path, *, what: str = "model", factor: float = 1.5,
            headroom_gb: float = 1.0, weights_gb: float | None = None) -> str | None:
    """Return a refusal message when the load must not start, else None.

    `what_or_path` is either the checkpoint directory (sized on disk) or a
    weight size in GB when `weights_gb` is given.
    """
    size = weights_gb
    if size is None:
        size = checkpoint_gb(what_or_path)
    free = free_ram_gb()
    if not size or free is None:
        return None
    need = requirement_gb(size, factor=factor, headroom_gb=headroom_gb)
    if free >= need:
        return None
    return (f"not enough free RAM for {what}: {free:.1f} GB available, "
            f"~{need:.1f} GB needed ({size:.1f} GB of weights). "
            f"Stop another model (LLM/ASR/vision) and retry.")
