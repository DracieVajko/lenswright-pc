"""Benchmark records: append-only measurements with no invented values.

A record is evidence of one run, not a compatibility claim. It must identify
the device, runtime version, model hash and configuration, otherwise it cannot
be reproduced. Missing measurements stay null. A record is never marked
validated on write; validation is a separate, reviewed step.
"""
from __future__ import annotations
import logging
logger = logging.getLogger(__name__)

import json
import re
import time
import uuid
from pathlib import Path
from typing import Any

KINDS = ("image", "llm", "audio")
_REQUIRED_COMMON = ("kind", "model_id", "device", "runtime", "runtime_version",
                    "model_sha256", "config", "started_at")
_REQUIRED_MEASUREMENTS = {
    "image": ("first_image_ms", "images_per_minute", "resolution",
              "peak_ram_mb", "valid"),
    "llm": ("load_ms", "ttft_ms", "tokens_per_second", "context",
            "peak_ram_mb", "peak_vram_mb"),
    "audio": ("rtf", "latency_ms", "peak_ram_mb"),
}
_SHA256 = re.compile(r"^[a-f0-9]{64}$")


def validate_record(record: dict[str, Any]) -> list[str]:
    problems: list[str] = []
    for field in _REQUIRED_COMMON:
        if record.get(field) in (None, "", {}, []):
            problems.append(f"missing {field}")
    kind = record.get("kind")
    if kind not in KINDS:
        problems.append(f"kind must be one of {', '.join(KINDS)}")
    sha = str(record.get("model_sha256") or "")
    if sha and not _SHA256.fullmatch(sha):
        problems.append("model_sha256 must be a full 64-character hex digest")
    device = record.get("device")
    if device is not None and not isinstance(device, dict):
        problems.append("device must be an object")
    elif isinstance(device, dict) and not device.get("platform"):
        problems.append("device.platform is required")
    measurements = record.get("measurements")
    if not isinstance(measurements, dict):
        problems.append("measurements must be an object")
    elif kind in _REQUIRED_MEASUREMENTS:
        for key in _REQUIRED_MEASUREMENTS[kind]:
            if key not in measurements:
                problems.append(f"measurements.{key} is required")
            elif measurements[key] is not None and not isinstance(
                    measurements[key], (int, float, bool, str, list)):
                problems.append(f"measurements.{key} has an invalid type")
    if record.get("validated"):
        problems.append("records cannot self-declare validated")
    return problems


def record_benchmark(record: dict[str, Any], store: Path) -> dict[str, Any]:
    problems = validate_record(record)
    if problems:
        raise ValueError("; ".join(problems))
    stored = dict(record)
    stored["benchmark_id"] = uuid.uuid4().hex
    stored["recorded_at"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    stored["validated"] = False
    store.parent.mkdir(parents=True, exist_ok=True)
    with store.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(stored, sort_keys=True) + "\n")
    return stored


def list_benchmarks(
    store: Path,
    kind: str | None = None,
    model_id: str | None = None,
    limit: int = 100,
) -> list[dict[str, Any]]:
    if not store.is_file():
        return []
    rows = []
    for line in store.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
        except Exception:
            logger.debug("skipping after exception", exc_info=True)
            continue
        if kind and row.get("kind") != kind:
            continue
        if model_id and row.get("model_id") != model_id:
            continue
        rows.append(row)
    return rows[-max(1, limit):]


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    by_kind: dict[str, int] = {}
    for row in rows:
        kind = str(row.get("kind") or "unknown")
        by_kind[kind] = by_kind.get(kind, 0) + 1
    return {
        "count": len(rows),
        "by_kind": by_kind,
        "latest": rows[-1] if rows else None,
        "validated": sum(1 for row in rows if row.get("validated") is True),
    }
