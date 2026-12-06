"""Runtime manifests and evidence-based runtime inventory.

This module is deliberately light: loading the inventory must not import
Torch, ONNX Runtime, Diffusers or any other heavy engine. Probes only check
whether a module/binary/path exists; they never load a model or execute an
inference.
"""
from __future__ import annotations

import importlib.util
import json
import logging
import os
import platform
import re
import shutil
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

logger = logging.getLogger(__name__)

SCHEMA_VERSION = "1.0"
SUPPORT_LEVELS = (
    "DETECTED",
    "API_AVAILABLE",
    "RUNTIME_INSTALLED",
    "INITIALIZED",
    "EXECUTED",
    "VALIDATED",
)
_RUNTIME_ID = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")


class RuntimeManifestError(ValueError):
    """Raised when a runtime manifest is malformed or unsafe."""


@dataclass(frozen=True)
class RuntimeManifest:
    runtime_id: str
    label: str
    version: str
    type: str
    optional: bool
    platforms: tuple[str, ...]
    architectures: tuple[str, ...]
    accelerators: tuple[str, ...]
    formats: tuple[str, ...]
    dependencies: tuple[str, ...]
    conflicts: tuple[str, ...]
    probe: dict[str, Any]
    artifact: dict[str, Any]
    install: dict[str, Any]
    license: dict[str, Any]
    source_path: str = ""
    raw: dict[str, Any] = field(default_factory=dict, repr=False)

    @classmethod
    def from_dict(cls, data: dict[str, Any], source: Path | None = None) -> "RuntimeManifest":
        if not isinstance(data, dict):
            raise RuntimeManifestError("runtime manifest must be a JSON object")
        if data.get("schema_version") != SCHEMA_VERSION:
            raise RuntimeManifestError(
                f"unsupported schema_version: {data.get('schema_version')!r}")
        runtime_id = str(data.get("runtime_id") or "").strip()
        if not _RUNTIME_ID.fullmatch(runtime_id):
            raise RuntimeManifestError(f"invalid runtime_id: {runtime_id!r}")
        label = str(data.get("label") or runtime_id).strip()
        version = str(data.get("version") or "unknown").strip()
        rtype = str(data.get("type") or "runtime").strip()
        if rtype not in ("runtime", "accelerator", "engine"):
            raise RuntimeManifestError(f"invalid runtime type: {rtype!r}")

        def _strings(name: str) -> tuple[str, ...]:
            value = data.get(name, [])
            if not isinstance(value, list) or not all(isinstance(x, str) for x in value):
                raise RuntimeManifestError(f"{name} must be a list of strings")
            return tuple(x.strip() for x in value if x.strip())

        platforms = _strings("platforms")
        if not platforms:
            raise RuntimeManifestError("platforms must not be empty")
        architectures = _strings("architectures")
        accelerators = _strings("accelerators")
        formats = _strings("formats")
        dependencies = _strings("dependencies")
        conflicts = _strings("conflicts")

        probe = data.get("probe") or {}
        artifact = data.get("artifact") or {}
        install = data.get("install") or {}
        license_info = data.get("license") or {}
        for name, value in (("probe", probe), ("artifact", artifact),
                            ("install", install), ("license", license_info)):
            if not isinstance(value, dict):
                raise RuntimeManifestError(f"{name} must be an object")
        url = str(artifact.get("url") or "").strip()
        if url and not url.startswith("https://"):
            raise RuntimeManifestError("artifact.url must use https://")
        return cls(
            runtime_id=runtime_id,
            label=label,
            version=version,
            type=rtype,
            optional=bool(data.get("optional", True)),
            platforms=platforms,
            architectures=architectures,
            accelerators=accelerators,
            formats=formats,
            dependencies=dependencies,
            conflicts=conflicts,
            probe=probe,
            artifact=artifact,
            install=install,
            license=license_info,
            source_path=str(source or ""),
            raw=data,
        )


def default_runtime_dir() -> Path:
    override = os.environ.get("LENSWRIGHT_RUNTIME_DIR", "").strip()
    if override:
        return Path(override)
    return Path(__file__).resolve().parents[2] / "data" / "runtimes"


def load_manifests(directory: Path | str | None = None) -> list[RuntimeManifest]:
    root = Path(directory) if directory is not None else default_runtime_dir()
    if not root.exists():
        return []
    manifests: list[RuntimeManifest] = []
    seen: set[str] = set()
    for path in sorted(root.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:
            raise RuntimeManifestError(f"{path.name}: invalid JSON: {exc}") from exc
        manifest = RuntimeManifest.from_dict(data, source=path)
        if manifest.runtime_id in seen:
            raise RuntimeManifestError(f"duplicate runtime_id: {manifest.runtime_id}")
        seen.add(manifest.runtime_id)
        manifests.append(manifest)
    return manifests


def _platform_name() -> str:
    if sys.platform.startswith("win"):
        return "windows"
    if sys.platform == "darwin":
        return "macos"
    return "linux"


def _arch_name() -> str:
    machine = platform.machine().lower()
    if machine in ("amd64", "x86_64"):
        return "x86_64"
    if machine in ("arm64", "aarch64"):
        return "arm64"
    return machine or "unknown"


def _probe(manifest: RuntimeManifest) -> tuple[bool, list[str]]:
    evidence: list[str] = []
    installed = False
    module = str(manifest.probe.get("python_module") or "").strip()
    if module:
        try:
            if importlib.util.find_spec(module) is not None:
                installed = True
                evidence.append("python_module_available")
            else:
                evidence.append("python_module_missing")
        except Exception:
            evidence.append("python_module_probe_failed")
    for command in manifest.probe.get("commands") or []:
        if not isinstance(command, str):
            continue
        found = shutil.which(command)
        evidence.append(f"command_{'available' if found else 'missing'}:{command}")
        installed = installed or bool(found)
    for path in manifest.probe.get("paths") or []:
        if not isinstance(path, str):
            continue
        found = Path(path).expanduser().exists()
        evidence.append(f"path_{'available' if found else 'missing'}:{path}")
        installed = installed or found
    return installed, evidence


def runtime_inventory(directory: Path | str | None = None) -> list[dict[str, Any]]:
    """Return manifests with conservative, evidence-based installed state."""
    current_platform = _platform_name()
    current_arch = _arch_name()
    rows: list[dict[str, Any]] = []
    for manifest in load_manifests(directory):
        installed, evidence = _probe(manifest)
        platform_ok = current_platform in manifest.platforms
        arch_ok = not manifest.architectures or current_arch in manifest.architectures
        support = "RUNTIME_INSTALLED" if installed else "DETECTED"
        if not (platform_ok and arch_ok):
            evidence.append("platform_or_arch_unsupported")
        rows.append({
            "runtime_id": manifest.runtime_id,
            "label": manifest.label,
            "version": manifest.version,
            "type": manifest.type,
            "optional": manifest.optional,
            "platforms": list(manifest.platforms),
            "architectures": list(manifest.architectures),
            "accelerators": list(manifest.accelerators),
            "formats": list(manifest.formats),
            "dependencies": list(manifest.dependencies),
            "conflicts": list(manifest.conflicts),
            "license": manifest.license,
            "installed": installed,
            "platform_compatible": platform_ok and arch_ok,
            "support_level": support,
            "validated": support == "VALIDATED",
            "evidence": evidence,
            "warnings": [] if platform_ok and arch_ok else [
                f"runtime targets {', '.join(manifest.platforms)}; current host is "
                f"{current_platform}/{current_arch}"],
        })
    return rows


def get_manifest(
    runtime_id: str,
    directory: Path | str | None = None,
) -> RuntimeManifest | None:
    return next((m for m in load_manifests(directory)
                 if m.runtime_id == runtime_id), None)


class RuntimeRegistry:
    def __init__(self, directory: Path | str | None = None):
        self.directory = Path(directory) if directory is not None else default_runtime_dir()
        self._rows = runtime_inventory(self.directory)

    def list(self) -> list[dict[str, Any]]:
        return list(self._rows)

    def get(self, runtime_id: str) -> dict[str, Any] | None:
        return next((r for r in self._rows if r["runtime_id"] == runtime_id), None)


def get_runtime_registry() -> RuntimeRegistry:
    """Fresh inventory per call so installs are reflected without a restart."""
    return RuntimeRegistry()
