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
import sys
from pathlib import Path

logger = logging.getLogger(__name__)

GIB = 1024 ** 3

# Files a checkpoint loader actually materialises.
WEIGHT_SUFFIXES = (".safetensors", ".bin", ".pt", ".pth", ".gguf", ".ckpt")


def _windows_memory_bytes() -> tuple[int, int] | None:
    """(total, available) physical memory in bytes on Windows, else None."""
    if not sys.platform.startswith("win"):
        return None
    try:
        import ctypes

        class MEMORYSTATUSEX(ctypes.Structure):
            _fields_ = [("dwLength", ctypes.c_ulong),
                        ("dwMemoryLoad", ctypes.c_ulong),
                        ("ullTotalPhys", ctypes.c_ulonglong),
                        ("ullAvailPhys", ctypes.c_ulonglong),
                        ("ullTotalPageFile", ctypes.c_ulonglong),
                        ("ullAvailPageFile", ctypes.c_ulonglong),
                        ("ullTotalVirtual", ctypes.c_ulonglong),
                        ("ullAvailVirtual", ctypes.c_ulonglong),
                        ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
        status = MEMORYSTATUSEX()
        status.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
            return int(status.ullTotalPhys), int(status.ullAvailPhys)
        logger.debug("GlobalMemoryStatusEx returned 0")
    except Exception as e:
        logger.debug("Windows memory probe failed: %s", e)
    return None


def _meminfo_bytes() -> dict[str, int]:
    try:
        values: dict[str, int] = {}
        with open("/proc/meminfo") as f:
            for line in f:
                key, _, rest = line.partition(":")
                parts = rest.strip().split()
                if parts and parts[0].isdigit():
                    values[key] = int(parts[0]) * 1024
        return values
    except OSError as e:
        logger.debug("cannot read /proc/meminfo: %s", e)
        return {}


def _darwin_total_bytes() -> int | None:
    try:
        import subprocess
        out = subprocess.run(["sysctl", "-n", "hw.memsize"], capture_output=True,
                             text=True, timeout=4, check=False).stdout.strip()
        return int(out) if out else None
    except Exception as e:
        logger.debug("sysctl hw.memsize failed: %s", e)
        return None


def system_memory_gb() -> tuple[float | None, float | None]:
    """(total, available) physical memory in GB, ``(None, None)`` when unknown.

    One probe for the whole codebase: Windows uses GlobalMemoryStatusEx,
    Linux reads /proc/meminfo, macOS asks sysctl for the installed size.
    """
    mem = _windows_memory_bytes()
    if mem is not None:
        return mem[0] / GIB, mem[1] / GIB
    meminfo = _meminfo_bytes()
    if meminfo:
        total = meminfo.get("MemTotal")
        avail = meminfo.get("MemAvailable")
        return (total / GIB if total else None,
                avail / GIB if avail else None)
    if sys.platform == "darwin":
        total = _darwin_total_bytes()
        return (total / GIB if total else None), None
    return None, None


def free_ram_gb() -> float | None:
    """Free physical memory in GB, or None when it cannot be measured."""
    return system_memory_gb()[1]


def total_ram_gb() -> float | None:
    """Installed RAM in GB, or None when it cannot be measured."""
    return system_memory_gb()[0]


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
