"""Lenswright Doctor: read-only diagnostics with explicit evidence.

Doctor never repairs anything. Each check returns PASS, WARNING, FAIL,
NOT_CHECKED or NOT_APPLICABLE plus the evidence behind it, so "unknown" is
never presented as healthy.
"""
from __future__ import annotations

import logging
import time
from pathlib import Path
from typing import Any, Callable

from unified.models import catalogue, runtime_packages
from unified.runtime.device_profile import device_profile
from unified.models.runtime_registry import runtime_inventory
from .. import runtime_paths

logger = logging.getLogger(__name__)

PASS = "PASS"
WARNING = "WARNING"
FAIL = "FAIL"
NOT_CHECKED = "NOT_CHECKED"
NOT_APPLICABLE = "NOT_APPLICABLE"

STATUSES = (PASS, WARNING, FAIL, NOT_CHECKED, NOT_APPLICABLE)


def _check(check_id: str, label: str, status: str, evidence: list[str],
           **details: Any) -> dict[str, Any]:
    if status not in STATUSES:
        raise ValueError(f"unknown doctor status: {status}")
    return {
        "id": check_id,
        "label": label,
        "status": status,
        "evidence": evidence,
        "details": details,
    }


def _profile_check(profile: dict[str, Any]) -> dict[str, Any]:
    evidence = []
    status = PASS
    memory = profile.get("memory") or {}
    disk = profile.get("storage") or {}
    if memory.get("available_gb") is None:
        status = WARNING
        evidence.append("available RAM is unknown")
    else:
        evidence.append(f"available RAM {memory['available_gb']} GB")
    if disk.get("free_gb") is None:
        status = WARNING
        evidence.append("free disk space is unknown")
    else:
        evidence.append(f"free disk {disk['free_gb']} GB")
    if not profile.get("gpus"):
        evidence.append("no GPU detected (not proof that none exists)")
    return _check("device_profile", "Device profile", status, evidence)


def _runtime_check(rows: list[dict[str, Any]]) -> dict[str, Any]:
    installed = [r["runtime_id"] for r in rows if r.get("installed")]
    missing = [r["runtime_id"] for r in rows if not r.get("installed")]
    if installed:
        status = PASS
        evidence = [f"installed: {', '.join(installed)}"]
    else:
        status = WARNING
        evidence = ["no optional runtime was detected; the Core still starts"]
    if missing:
        evidence.append(f"not detected: {', '.join(missing)}")
    return _check("runtimes", "Runtime inventory", status, evidence,
                  installed=installed, missing=missing)


def _disk_check(profile: dict[str, Any]) -> dict[str, Any]:
    free = (profile.get("storage") or {}).get("free_gb")
    if free is None:
        return _check("disk", "Disk space", WARNING,
                      ["free disk space could not be measured"])
    if free < 1.0:
        return _check("disk", "Disk space", FAIL,
                      [f"{free} GB free; at least 1 GB is required"])
    if free < 5.0:
        return _check("disk", "Disk space", WARNING,
                      [f"{free} GB free; downloads may not fit"])
    return _check("disk", "Disk space", PASS, [f"{free} GB free"])


def _models_dir_check(models_dir: Path) -> dict[str, Any]:
    if not models_dir.exists():
        return _check("models_dir", "Model directory", NOT_APPLICABLE,
                      [f"{models_dir} does not exist; models are optional"])
    probe = models_dir / ".doctor-write-test"
    try:
        probe.write_text("ok", encoding="utf-8")
        probe.unlink()
    except Exception as exc:
        return _check("models_dir", "Model directory", FAIL,
                      [f"{models_dir} is not writable: {exc}"])
    return _check("models_dir", "Model directory", PASS,
                  [f"{models_dir} is writable"])


def _catalogue_check() -> dict[str, Any]:
    try:
        pc = catalogue.list_models("pc")
        android = catalogue.list_models("android")
    except Exception as exc:
        return _check("catalogue", "Curated catalogue", FAIL, [str(exc)[:200]])
    if not pc or not android:
        return _check("catalogue", "Curated catalogue", FAIL,
                      [f"PC records: {len(pc)}, Android records: {len(android)}"])
    return _check("catalogue", "Curated catalogue", PASS,
                  [f"{len(pc)} PC records, {len(android)} Android records"])


def _package_check(packages_dir: Path) -> dict[str, Any]:
    rows = runtime_packages.installed_packages(packages_dir)
    if not rows:
        return _check("runtime_packages", "Runtime packages", NOT_APPLICABLE,
                      ["no optional runtime package is installed"])
    failures = []
    for row in rows:
        path = Path(str(row.get("path", ""))) / "installed.json"
        expected = str(row.get("sha256") or "")
        if not expected or not path.is_file():
            failures.append(f"{row.get('runtime_id')}: missing hash or manifest")
            continue
        # The installed manifest stores the hash; re-hashing every binary here
        # would read gigabytes on startup. Verify presence, not bytes.
    if failures:
        return _check("runtime_packages", "Runtime packages", FAIL, failures)
    return _check("runtime_packages", "Runtime packages", PASS,
                  [f"{len(rows)} package(s) recorded"],
                  packages=[r.get("runtime_id") for r in rows])


def _pipeline_check() -> dict[str, Any]:
    return _check("image_pipeline", "Image pipeline", NOT_CHECKED,
                  ["requires a real device/model run; not performed by Doctor"])


def run_doctor(
    profile: dict[str, Any] | None = None,
    models_dir: Path | None = None,
    packages_dir: Path | None = None,
    checks: list[Callable[[], dict[str, Any]]] | None = None,
) -> dict[str, Any]:
    current = profile if profile is not None else device_profile()
    models = models_dir if models_dir is not None else (
        runtime_paths.models_dir())
    packages = packages_dir if packages_dir is not None else (
        Path(__file__).resolve().parents[2] / "runtime_packages")
    results = [
        _profile_check(current),
        _runtime_check(runtime_inventory()),
        _disk_check(current),
        _models_dir_check(models),
        _catalogue_check(),
        _package_check(packages),
        _pipeline_check(),
    ]
    if checks:
        for check in checks:
            results.append(check())
    counts = {status: 0 for status in STATUSES}
    for row in results:
        counts[row["status"]] += 1
    overall = FAIL if counts[FAIL] else WARNING if counts[WARNING] else PASS
    return {
        "captured_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "overall": overall,
        "counts": counts,
        "checks": results,
        "note": "read-only; no repair, download or model load was performed",
    }
