"""Cross-platform desktop device profile.

Best-effort and evidence-based: missing data is reported as unknown, never as
zero. Profiling must not load a model or initialize a GPU runtime. Optional
commands are fixed, read-only probes with a short timeout.
"""
from __future__ import annotations

import ctypes
import json
import logging
import os
import platform
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

logger = logging.getLogger(__name__)

SCHEMA_VERSION = "1.0"


def _run(command: list[str], timeout: float = 4.0) -> str:
    try:
        result = subprocess.run(
            command, capture_output=True, text=True, timeout=timeout,
            check=False,
        )
        return (result.stdout or "").strip()
    except Exception:
        return ""


def _platform_name() -> str:
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform == "darwin":
        return "macos"
    return "linux"


def _windows_memory() -> tuple[int | None, int | None]:
    class MEMORYSTATUSEX(ctypes.Structure):
        _fields_ = [
            ("dwLength", ctypes.c_ulong),
            ("dwMemoryLoad", ctypes.c_ulong),
            ("ullTotalPhys", ctypes.c_ulonglong),
            ("ullAvailPhys", ctypes.c_ulonglong),
            ("ullTotalPageFile", ctypes.c_ulonglong),
            ("ullAvailPageFile", ctypes.c_ulonglong),
            ("ullTotalVirtual", ctypes.c_ulonglong),
            ("ullAvailVirtual", ctypes.c_ulonglong),
            ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
        ]

    status = MEMORYSTATUSEX()
    status.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
    try:
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
            return int(status.ullTotalPhys), int(status.ullAvailPhys)
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    return None, None


def _unix_memory() -> tuple[int | None, int | None]:
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        values: dict[str, int] = {}
        try:
            for line in meminfo.read_text(encoding="utf-8", errors="replace").splitlines():
                key, _, rest = line.partition(":")
                parts = rest.strip().split()
                if parts and parts[0].isdigit():
                    values[key] = int(parts[0]) * 1024
            return values.get("MemTotal"), values.get("MemAvailable")
        except Exception:
            return None, None
    if sys.platform == "darwin":
        total = _run(["sysctl", "-n", "hw.memsize"])
        try:
            return int(total), None
        except Exception:
            return None, None
    try:
        page = os.sysconf("SC_PAGE_SIZE")
        total = os.sysconf("SC_PHYS_PAGES") * page
        avail = os.sysconf("SC_AVPHYS_PAGES") * page
        return int(total), int(avail)
    except Exception:
        return None, None


def memory_profile() -> dict[str, Any]:
    if sys.platform.startswith("win"):
        total, available = _windows_memory()
    else:
        total, available = _unix_memory()
    return {
        "total_gb": round(total / 1e9, 1) if total else None,
        "available_gb": round(available / 1e9, 1) if available else None,
        "source": "GlobalMemoryStatusEx" if sys.platform.startswith("win")
        else ("/proc/meminfo" if Path("/proc/meminfo").is_file() else "sysconf/sysctl"),
    }


def _cpu_flags() -> list[str]:
    if sys.platform.startswith("linux"):
        try:
            for line in Path("/proc/cpuinfo").read_text(
                    encoding="utf-8", errors="replace").splitlines():
                if line.lower().startswith("flags"):
                    return line.split(":", 1)[1].split()
        except Exception:
            logger.debug("ignored exception", exc_info=True)
    if sys.platform == "darwin":
        raw = _run(["sysctl", "-n", "machdep.cpu.features"])
        if raw:
            return raw.lower().split()
    identifier = os.environ.get("PROCESSOR_IDENTIFIER", "")
    return identifier.split() if identifier else []


def cpu_profile() -> dict[str, Any]:
    return {
        "model": platform.processor() or os.environ.get("PROCESSOR_IDENTIFIER") or "unknown",
        "architecture": platform.machine() or "unknown",
        "logical_cores": os.cpu_count(),
        "instruction_sets": _cpu_flags(),
    }


def nvidia_gpus() -> list[dict[str, Any]]:
    raw = _run([
        "nvidia-smi",
        "--query-gpu=name,memory.total,memory.free,memory.used,driver_version",
        "--format=csv,noheader,nounits",
    ])
    gpus: list[dict[str, Any]] = []
    for line in raw.splitlines():
        parts = [p.strip() for p in line.split(",")]
        if len(parts) < 5:
            continue
        try:
            total = int(float(parts[1]))
            free = int(float(parts[2]))
            used = int(float(parts[3]))
        except ValueError:
            total = free = used = None
        gpus.append({
            "vendor": "nvidia",
            "name": parts[0],
            "dedicated_vram_gb": round(total / 1024, 1) if total else None,
            "free_vram_gb": round(free / 1024, 1) if free else None,
            "used_vram_gb": round(used / 1024, 1) if used else None,
            "driver": parts[4] or None,
            "source": "nvidia-smi",
        })
    return gpus


def _linux_gpus() -> list[dict[str, Any]]:
    raw = _run(["lspci"])
    gpus = []
    for line in raw.splitlines():
        if "VGA compatible controller" in line or "3D controller" in line:
            name = line.split(":", 2)[-1].strip()
            vendor = "unknown"
            lowered = name.lower()
            for candidate in ("nvidia", "amd", "ati", "intel", "apple"):
                if candidate in lowered:
                    vendor = "amd" if candidate == "ati" else candidate
                    break
            gpus.append({"vendor": vendor, "name": name,
                         "dedicated_vram_gb": None, "free_vram_gb": None,
                         "driver": None, "source": "lspci"})
    return gpus


def _macos_gpus() -> list[dict[str, Any]]:
    raw = _run(["system_profiler", "SPDisplaysDataType", "-json"], timeout=8)
    if not raw:
        return []
    try:
        data = json.loads(raw)
    except Exception:
        return []
    gpus = []
    for item in data.get("SPDisplaysDataType", []) or []:
        gpus.append({
            "vendor": str(item.get("spdisplays_vendor") or "unknown"),
            "name": str(item.get("sppci_model") or item.get("_name") or "unknown"),
            "dedicated_vram_gb": _vram_gb(item.get("spdisplays_vram")),
            "free_vram_gb": None,
            "driver": None,
            "source": "system_profiler",
        })
    return gpus


def _vram_gb(value: Any) -> float | None:
    if not value:
        return None
    text = str(value).lower().replace("mb", "").replace("gb", "").strip()
    try:
        number = float(text.split()[0])
    except Exception:
        return None
    return round(number / 1024, 1) if "mb" in str(value).lower() else round(number, 1)


def gpu_profile() -> list[dict[str, Any]]:
    gpus = nvidia_gpus()
    if sys.platform == "darwin":
        gpus.extend(_macos_gpus())
    elif not sys.platform.startswith("win"):
        gpus.extend(_linux_gpus())
    # De-duplicate by name/source while keeping NVIDIA's richer memory data.
    seen: set[tuple[str, str]] = set()
    out = []
    for gpu in gpus:
        key = (gpu.get("name", "").lower(), gpu.get("source", ""))
        if key in seen:
            continue
        seen.add(key)
        out.append(gpu)
    return out


def accelerator_profile() -> dict[str, Any]:
    onnx_providers: list[str] = []
    try:
        import onnxruntime  # noqa: F401
        onnx_providers = list(onnxruntime.get_available_providers())
    except Exception:
        logger.debug("ignored exception", exc_info=True)
    return {
        "cuda_driver": bool(shutil.which("nvidia-smi")),
        "vulkan_loader": bool(shutil.which("vulkaninfo")
                              or Path("C:/Windows/System32/vulkan-1.dll").is_file()
                              or Path("/usr/lib/libvulkan.so").exists()),
        "metal": sys.platform == "darwin",
        "openvino": bool(shutil.which("benchmark_app")),
        "onnxruntime_providers": onnx_providers,
        "npu": "unknown",
    }


def device_profile() -> dict[str, Any]:
    root = Path(__file__).resolve().parents[2]
    try:
        disk = shutil.disk_usage(root)
        storage = {"total_gb": round(disk.total / 1e9, 1),
                   "free_gb": round(disk.free / 1e9, 1),
                   "path": str(root)}
    except Exception:
        storage = {"total_gb": None, "free_gb": None, "path": str(root)}
    warnings: list[str] = []
    gpus = gpu_profile()
    if not gpus:
        warnings.append("No GPU was detected by the available probes; this is "
                        "not proof that no GPU is installed.")
    profile = {
        "schema_version": SCHEMA_VERSION,
        "captured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "platform": "pc",
        "os": {
            "system": platform.system() or "unknown",
            "family": _platform_name(),
            "release": platform.release() or "unknown",
            "version": platform.version() or "unknown",
            "machine": platform.machine() or "unknown",
        },
        "cpu": cpu_profile(),
        "memory": memory_profile(),
        "gpus": gpus,
        "accelerators": accelerator_profile(),
        "storage": storage,
        "warnings": warnings,
        "evidence": {
            "source": "best-effort stdlib probes; missing values are unknown",
            "model_loaded": False,
        },
    }
    try:
        from unified.runtime_registry import runtime_inventory
        profile["runtimes"] = [
            {"runtime_id": row["runtime_id"], "installed": row["installed"],
             "support_level": row["support_level"]}
            for row in runtime_inventory()
        ]
    except Exception:
        profile["runtimes"] = []
    return profile
