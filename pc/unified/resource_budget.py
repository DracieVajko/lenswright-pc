"""Resource budget, peak-memory estimates and single-heavy-job reservation.

The budget is deliberately conservative and platform-aware. Estimates expose
their inputs and confidence; a missing input yields ``None`` (unknown), never a
zero that would look safe. Download size is tracked separately from inference
memory.
"""
from __future__ import annotations

import threading
from dataclasses import dataclass
from typing import Any

POLICIES: dict[str, dict[str, float]] = {
    "pc": {
        "ram_reserve_gb": 2.0,
        "ram_reserve_floor_gb": 1.0,
        "disk_workspace_gb": 1.0,
        "diffusion_overhead": 1.3,
        "diffusion_base_mb": 1024.0,
        "diffusion_activation_mb_per_mp": 1200.0,
        "offload_ram_overhead": 1.05,
        "offload_extra_mb": 2048.0,
        "headroom_fraction": 0.0,
    },
    "android": {
        "ram_reserve_gb": 1.5,
        "ram_reserve_floor_gb": 1.0,
        "disk_workspace_gb": 0.5,
        "diffusion_overhead": 1.3,
        "diffusion_base_mb": 512.0,
        "diffusion_activation_mb_per_mp": 1200.0,
        "offload_ram_overhead": 1.05,
        "offload_extra_mb": 1024.0,
        "headroom_fraction": 0.15,
    },
}

SAFE = "SAFE"
UNSAFE_MEMORY = "UNSAFE_MEMORY"
INSUFFICIENT_DISK = "INSUFFICIENT_DISK"
UNKNOWN_REQUIREMENTS = "UNKNOWN_REQUIREMENTS"
CONFLICT = "CONFLICT"


def policy(platform: str) -> dict[str, float]:
    return POLICIES.get(platform, POLICIES["pc"])


def ram_reserve_gb(platform: str, available_gb: float | None) -> float:
    """Reserve OS/app headroom; a larger machine keeps a slightly larger reserve."""
    rules = policy(platform)
    if available_gb is None:
        return rules["ram_reserve_gb"]
    if available_gb >= 8:
        return rules["ram_reserve_gb"]
    return max(rules["ram_reserve_floor_gb"], rules["ram_reserve_gb"] * 0.5)


def diffusion_estimate(
    weights_gb: float | None,
    pixels: int = 0,
    platform: str = "pc",
) -> dict[str, Any]:
    """Peak memory for a diffusion load/inference step.

    Mirrors the existing PC planner: weights * 1.3 + 1 GiB base + activation
    workspace per megapixel. Returns unknown when weights are unknown.
    """
    rules = policy(platform)
    if weights_gb is None:
        return {
            "weights_mb": None,
            "workspace_mb": None,
            "peak_mb": None,
            "confidence": "unknown",
            "inputs": {"weights_gb": None, "pixels": pixels},
        }
    weights_mb = int(weights_gb * 1024)
    workspace_mb = int(max(0, pixels) / 1_000_000
                       * rules["diffusion_activation_mb_per_mp"])
    peak_mb = int(weights_gb * 1024 * rules["diffusion_overhead"]
                  + rules["diffusion_base_mb"] + workspace_mb)
    return {
        "weights_mb": weights_mb,
        "workspace_mb": workspace_mb,
        "peak_mb": peak_mb,
        "confidence": "estimated",
        "inputs": {"weights_gb": weights_gb, "pixels": pixels},
    }


def llm_estimate(
    weights_gb: float | None,
    kv_cache_mb: float | None = None,
    workspace_mb: float | None = None,
    offload: bool = False,
) -> dict[str, Any]:
    """Peak memory for an LLM step.

    KV cache depends on layers, context and dtype; if the caller cannot supply
    it the peak stays unknown rather than pretending the weights are the whole
    cost.
    """
    if weights_gb is None:
        return {"weights_mb": None, "kv_cache_mb": kv_cache_mb,
                "workspace_mb": workspace_mb, "peak_mb": None,
                "confidence": "unknown"}
    weights_mb = weights_gb * 1024
    if kv_cache_mb is None or workspace_mb is None:
        return {"weights_mb": weights_mb, "kv_cache_mb": kv_cache_mb,
                "workspace_mb": workspace_mb, "peak_mb": None,
                "confidence": "unknown"}
    peak = weights_mb + kv_cache_mb + workspace_mb
    if offload:
        peak *= 1.05
    return {"weights_mb": round(weights_mb, 1), "kv_cache_mb": kv_cache_mb,
            "workspace_mb": workspace_mb, "peak_mb": round(peak, 1),
            "confidence": "estimated"}


def audio_estimate(
    weights_gb: float | None,
    workspace_mb: float | None = None,
) -> dict[str, Any]:
    if weights_gb is None:
        return {"weights_mb": None, "workspace_mb": workspace_mb,
                "peak_mb": None, "confidence": "unknown"}
    if workspace_mb is None:
        return {"weights_mb": round(weights_gb * 1024, 1),
                "workspace_mb": None, "peak_mb": None,
                "confidence": "unknown"}
    return {"weights_mb": round(weights_gb * 1024, 1),
            "workspace_mb": workspace_mb,
            "peak_mb": round(weights_gb * 1024 + workspace_mb, 1),
            "confidence": "estimated"}


def vlm_estimate(
    weights_gb: float | None,
    vision_encoder_mb: float | None = None,
    kv_cache_mb: float | None = None,
    workspace_mb: float | None = None,
    image_tokens: int | None = None,
) -> dict[str, Any]:
    """Peak memory for a vision-language model.

    The vision encoder and the image-token KV growth are separate costs; a
    caller that cannot supply them gets an unknown peak, not a bare weights
    number.
    """
    base = llm_estimate(weights_gb, kv_cache_mb, workspace_mb)
    if base["peak_mb"] is None or vision_encoder_mb is None:
        return {**base, "vision_encoder_mb": vision_encoder_mb,
                "image_tokens": image_tokens, "peak_mb": None,
                "confidence": "unknown"}
    peak = base["peak_mb"] + vision_encoder_mb
    return {**base, "vision_encoder_mb": vision_encoder_mb,
            "image_tokens": image_tokens, "peak_mb": round(peak, 1),
            "confidence": "estimated"}


def check_budget(
    platform: str,
    available_ram_gb: float | None,
    free_vram_gb: float | None,
    free_disk_gb: float | None,
    required_ram_gb: float | None,
    required_vram_gb: float | None,
    download_gb: float | None,
) -> dict[str, Any]:
    """Evaluate known resources only. Unknown inputs yield UNKNOWN_REQUIREMENTS."""
    evidence: list[str] = []
    warnings: list[str] = []
    status = SAFE
    rules = policy(platform)
    reserve = ram_reserve_gb(platform, available_ram_gb)

    if required_ram_gb is None:
        return {"status": UNKNOWN_REQUIREMENTS, "evidence": evidence,
                "warnings": ["peak RAM requirement is unknown"],
                "reserve_gb": reserve}
    if available_ram_gb is None:
        return {"status": UNKNOWN_REQUIREMENTS, "evidence": evidence,
                "warnings": ["available RAM could not be measured"],
                "reserve_gb": reserve}

    if available_ram_gb < required_ram_gb + reserve:
        status = UNSAFE_MEMORY
        evidence.append(
            f"available RAM {available_ram_gb:.1f} GB < required "
            f"{required_ram_gb:.1f} GB + {reserve:.1f} GB reserve")
    else:
        evidence.append(
            f"RAM headroom {available_ram_gb - required_ram_gb - reserve:.1f} GB")

    if required_vram_gb is not None and required_vram_gb > 0:
        if free_vram_gb is None:
            status = UNSAFE_MEMORY if status == UNSAFE_MEMORY else UNKNOWN_REQUIREMENTS
            warnings.append("no GPU VRAM was measured; GPU path is unverified")
        elif free_vram_gb < required_vram_gb:
            status = UNSAFE_MEMORY
            evidence.append(
                f"free VRAM {free_vram_gb:.1f} GB < required {required_vram_gb:.1f} GB")
        else:
            evidence.append(
                f"VRAM headroom {free_vram_gb - required_vram_gb:.1f} GB")

    if download_gb is not None:
        if free_disk_gb is None:
            warnings.append("free disk space could not be measured")
        elif download_gb + rules["disk_workspace_gb"] > free_disk_gb:
            status = INSUFFICIENT_DISK
            evidence.append(
                f"download {download_gb:.1f} GB + "
                f"{rules['disk_workspace_gb']:.1f} GB workspace > "
                f"{free_disk_gb:.1f} GB free")
        else:
            evidence.append(f"disk headroom {free_disk_gb - download_gb:.1f} GB")

    if status == SAFE and warnings:
        status = UNKNOWN_REQUIREMENTS
    return {"status": status, "evidence": evidence, "warnings": warnings,
            "reserve_gb": reserve}


@dataclass
class Reservation:
    job_id: str
    kind: str
    required_ram_gb: float | None
    required_vram_gb: float | None
    owner: str = ""


class BudgetConflict(Exception):
    def __init__(self, holder: Reservation):
        self.holder = holder
        super().__init__(f"heavy job already reserved by {holder.job_id}")


class ReservationManager:
    """One heavy inference job at a time by default.

    The manager is in-process and intentionally small; it does not unload
    models, it only prevents two heavy jobs from starting at once.
    """

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._current: Reservation | None = None
        self._failures: dict[str, str] = {}

    def acquire(
        self,
        job_id: str,
        kind: str,
        required_ram_gb: float | None = None,
        required_vram_gb: float | None = None,
        owner: str = "",
    ) -> Reservation:
        with self._lock:
            if self._current is not None:
                raise BudgetConflict(self._current)
            reservation = Reservation(job_id, kind, required_ram_gb,
                                      required_vram_gb, owner)
            self._current = reservation
            return reservation

    def release(self, job_id: str) -> bool:
        with self._lock:
            if self._current is None or self._current.job_id != job_id:
                return False
            self._current = None
            return True

    def status(self) -> dict[str, Any]:
        with self._lock:
            current = self._current
            return {
                "busy": current is not None,
                "job": None if current is None else {
                    "job_id": current.job_id,
                    "kind": current.kind,
                    "required_ram_gb": current.required_ram_gb,
                    "required_vram_gb": current.required_vram_gb,
                    "owner": current.owner,
                },
            }

    def record_failure(self, signature: str, reason: str) -> None:
        with self._lock:
            self._failures[signature] = reason

    def should_retry(self, signature: str) -> bool:
        """OOM-shaped failures are not retried with the same configuration."""
        with self._lock:
            reason = self._failures.get(signature)
        return reason is None


MANAGER = ReservationManager()
