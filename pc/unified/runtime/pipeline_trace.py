"""Image-pipeline tracing and validation primitives.

The 2026-12 MediaTek grey-stripe bug is not reproduced here. These helpers make
the pipeline observable so a real device run can prove where a tensor stops
being an image: shapes, dtype, layout, strides, finite values and flat
row/column ratios at each stage.

Nothing in this module loads a model or imports torch. NumPy is optional and
only needed for arrays.
"""
from __future__ import annotations

import logging
logger = logging.getLogger(__name__)

import math
from dataclasses import dataclass, field
from typing import Any, Iterable
from unified.error_log import suppressed

STAGES = (
    "tokenizer",
    "text_encoder",
    "latents",
    "denoiser",
    "scheduler",
    "vae_decode",
    "bitmap",
)

PASS = "PASS"
FAIL = "FAIL"


def _as_list(value: Any) -> list[Any]:
    if hasattr(value, "tolist"):
        return value.tolist()
    return list(value)


def _flatten(values: Iterable[Any]) -> list[float]:
    out: list[float] = []
    stack = list(values)
    while stack:
        item = stack.pop()
        if isinstance(item, (list, tuple)):
            stack.extend(item)
        elif isinstance(item, (int, float)):
            out.append(float(item))
    return out


def _stats(array: Any) -> dict[str, Any]:
    """Compute min/max/mean and non-finite counts without requiring NumPy."""
    if hasattr(array, "shape") and hasattr(array, "dtype"):
        try:
            import numpy as np

            data = np.asarray(array, dtype=np.float64)
            finite = np.isfinite(data)
            return {
                "shape": list(data.shape),
                "dtype": str(array.dtype),
                "strides": [int(s) for s in getattr(array, "strides", [])],
                "min": float(data[finite].min()) if finite.any() else None,
                "max": float(data[finite].max()) if finite.any() else None,
                "mean": float(data[finite].mean()) if finite.any() else None,
                "nan_count": int(np.isnan(data).sum()),
                "inf_count": int(np.isinf(data).sum()),
            }
        except Exception as exc:
            suppressed(logger, "_stats", exc)
    values = _flatten(_as_list(array))
    finite_values = [v for v in values if math.isfinite(v)]
    return {
        "shape": list(getattr(array, "shape", [])),
        "dtype": str(getattr(array, "dtype", "python-list")),
        "strides": [],
        "min": min(finite_values) if finite_values else None,
        "max": max(finite_values) if finite_values else None,
        "mean": (sum(finite_values) / len(finite_values)) if finite_values else None,
        "nan_count": sum(1 for v in values if math.isnan(v)),
        "inf_count": sum(1 for v in values if math.isinf(v)),
    }


def layout_of(shape: list[int]) -> str:
    if len(shape) == 4:
        if shape[1] in (1, 3, 4):
            return "NCHW"
        if shape[3] in (1, 3, 4):
            return "NHWC"
        return "NCHW?"
    if len(shape) == 3:
        if shape[0] in (1, 3, 4):
            return "CHW"
        if shape[2] in (1, 3, 4):
            return "HWC"
        return "CHW?"
    if len(shape) == 2:
        return "HW"
    return "unknown"


@dataclass
class TraceRecord:
    stage: str
    stats: dict[str, Any]
    backend: str | None = None
    layout: str | None = None
    metadata: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return {
            "stage": self.stage,
            "backend": self.backend,
            "layout": self.layout or layout_of(self.stats.get("shape", [])),
            **self.stats,
            "metadata": dict(self.metadata),
        }


class PipelineTrace:
    def __init__(self, backend: str | None = None) -> None:
        self.backend = backend
        self.records: list[TraceRecord] = []

    def add(self, stage: str, array: Any, **metadata: Any) -> TraceRecord:
        if stage not in STAGES:
            raise ValueError(f"unknown pipeline stage: {stage}")
        record = TraceRecord(stage=stage, stats=_stats(array),
                             backend=self.backend, metadata=metadata)
        self.records.append(record)
        return record

    def to_dict(self) -> dict[str, Any]:
        return {
            "backend": self.backend,
            "stages": [record.to_dict() for record in self.records],
        }

    def failures(self) -> list[str]:
        problems = []
        for record in self.records:
            if record.stats.get("nan_count"):
                problems.append(f"{record.stage}: {record.stats['nan_count']} NaN")
            if record.stats.get("inf_count"):
                problems.append(f"{record.stage}: {record.stats['inf_count']} Inf")
        return problems


def validate_image(
    array: Any,
    value_range: tuple[float, float] = (0.0, 1.0),
    flat_ratio_limit: float = 0.98,
) -> dict[str, Any]:
    """Validate a decoded image; never call a bad bitmap successful."""
    stats = _stats(array)
    reasons: list[str] = []
    if stats["nan_count"] or stats["inf_count"]:
        reasons.append("image contains NaN or Inf")
    low, high = value_range
    if stats["min"] is None or stats["max"] is None:
        reasons.append("image has no finite values")
    else:
        if stats["min"] < low - 1e-6 or stats["max"] > high + 1e-6:
            reasons.append(
                f"values outside [{low}, {high}]: "
                f"{stats['min']:.3f}..{stats['max']:.3f}")
        if stats["max"] - stats["min"] < 1e-6:
            reasons.append("image is constant (possible grey stripe)")

    layout = layout_of(stats["shape"])
    flat = _flat_ratio(array, layout)
    if flat["ratio"] >= flat_ratio_limit and flat["total"] > 0:
        reasons.append(
            f"{flat['axis']} are flat in {flat['ratio']:.0%} of cases "
            f"(possible grey stripe)")
    return {
        "ok": not reasons,
        "status": PASS if not reasons else FAIL,
        "reasons": reasons,
        "layout": layout,
        "stats": stats,
        "flat_rows": flat,
        "validated": False,
    }


def _flat_ratio(array: Any, layout: str) -> dict[str, Any]:
    """Fraction of rows (or columns) with no variation.

    Works on nested lists and NumPy arrays. A grey-stripe frame typically has
    many identical rows or a constant channel.
    """
    try:
        import numpy as np

        data = np.asarray(array, dtype=np.float64)
    except Exception:
        return {"axis": "rows", "ratio": 0.0, "total": 0}
    if data.ndim == 4:
        data = data[0]
    if data.ndim == 3:
        if layout.endswith("CHW"):
            data = np.transpose(data, (1, 2, 0))
        elif layout == "HWC":
            pass
        else:
            data = data.reshape(data.shape[0], -1)
    if data.ndim == 2:
        rows = data
    elif data.ndim == 3:
        rows = data.reshape(data.shape[0], -1)
    else:
        return {"axis": "rows", "ratio": 0.0, "total": 0}
    if rows.size == 0:
        return {"axis": "rows", "ratio": 0.0, "total": 0}
    spread = rows.max(axis=1) - rows.min(axis=1)
    flat = int((spread < 1e-6).sum())
    total = int(rows.shape[0])
    return {"axis": "rows", "ratio": flat / total if total else 0.0,
            "total": total, "flat": flat}


def compare_golden(
    actual: Any,
    golden: Any,
    tolerance: float = 1e-3,
) -> dict[str, Any]:
    """Compare two decoded images; raises nothing, reports the difference."""
    try:
        import numpy as np

        a = np.asarray(actual, dtype=np.float64)
        g = np.asarray(golden, dtype=np.float64)
    except Exception:
        return {"ok": False, "status": FAIL,
                "reasons": ["comparison requires NumPy arrays"]}
    if a.shape != g.shape:
        return {"ok": False, "status": FAIL,
                "reasons": [f"shape mismatch: {a.shape} vs {g.shape}"]}
    diff = np.abs(a - g)
    max_diff = float(diff.max()) if diff.size else 0.0
    mean_diff = float(diff.mean()) if diff.size else 0.0
    mse = float((diff ** 2).mean()) if diff.size else 0.0
    psnr = float("inf") if mse == 0 else 10 * math.log10(1.0 / mse)
    ok = max_diff <= tolerance
    return {
        "ok": ok,
        "status": PASS if ok else FAIL,
        "max_abs_diff": max_diff,
        "mean_abs_diff": mean_diff,
        "psnr_db": psnr if math.isfinite(psnr) else None,
        "tolerance": tolerance,
        "reasons": [] if ok else [f"max diff {max_diff:.6f} > {tolerance}"],
    }
