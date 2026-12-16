"""Runtime package installation with staged activation and hash checks.

Only runtime artifacts declared in `data/runtimes/*.json` may be installed.
An artifact is refused unless it has an HTTPS URL and a pinned SHA-256; a
missing hash is not "probably fine", it is an unverifiable package. Activation
is atomic: bytes land in a staging directory, are verified, then moved into
place. A failed install leaves the previous version untouched.
"""
from __future__ import annotations

import hashlib
import json
import logging
import os
import re
import shutil
import time
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Callable

logger = logging.getLogger(__name__)

CHUNK = 1024 * 1024
_ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]*$")


class PackageError(ValueError):
    pass


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(CHUNK), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _download_https(url: str, target: Path) -> None:
    if not url.lower().startswith("https://"):
        raise PackageError("runtime artifacts must use HTTPS")
    target.parent.mkdir(parents=True, exist_ok=True)
    request = urllib.request.Request(url, headers={"User-Agent": "Lenswright/1"})
    with urllib.request.urlopen(request, timeout=60) as response, \
            target.open("wb") as out:
        shutil.copyfileobj(response, out, CHUNK)


def verify_artifact(path: Path, artifact: dict[str, Any]) -> dict[str, Any]:
    """Verify size and SHA-256. A missing hash is a refusal, not a warning."""
    if not path.is_file():
        raise PackageError(f"artifact missing: {path}")
    expected_hash = str(artifact.get("sha256") or "").strip().lower()
    if not expected_hash:
        raise PackageError("artifact has no pinned SHA-256")
    actual_hash = sha256_file(path)
    if actual_hash != expected_hash:
        raise PackageError(
            f"sha256 mismatch: expected {expected_hash}, got {actual_hash}")
    expected_size = int(artifact.get("size_bytes") or 0)
    actual_size = path.stat().st_size
    if expected_size and actual_size != expected_size:
        raise PackageError(
            f"size mismatch: expected {expected_size}, got {actual_size}")
    return {"sha256": actual_hash, "size_bytes": actual_size, "verified": True}


def _check_disk(target: Path, needed: int, reserve_gb: float = 1.0) -> None:
    probe = target
    while not probe.exists() and probe.parent != probe:
        probe = probe.parent
    free = shutil.disk_usage(probe).free
    if needed + int(reserve_gb * 1e9) > free:
        raise PackageError(
            f"insufficient disk: need {needed} bytes + {reserve_gb} GB reserve, "
            f"free {free}")


def install_package(
    runtime_id: str,
    artifact: dict[str, Any],
    packages_dir: Path,
    download: Callable[[str, Path], None] | None = None,
) -> dict[str, Any]:
    """Install one runtime artifact; returns the installed record."""
    if not _ID_RE.match(runtime_id):
        raise PackageError(f"invalid runtime id: {runtime_id!r}")
    packages_dir = packages_dir.resolve()
    packages_dir.mkdir(parents=True, exist_ok=True)
    target = (packages_dir / runtime_id).resolve()
    if packages_dir not in target.parents and target != packages_dir:
        raise PackageError("runtime path escapes the packages directory")
    staging = packages_dir / ".staging" / runtime_id
    if staging.exists():
        shutil.rmtree(staging)
    staging.mkdir(parents=True)

    url = str(artifact.get("url") or "")
    if not url:
        raise PackageError("artifact has no download URL")
    if not str(artifact.get("sha256") or "").strip():
        raise PackageError("artifact has no pinned SHA-256")
    declared_size = int(artifact.get("size_bytes") or 0)
    if declared_size:
        _check_disk(packages_dir, declared_size)
    name = Path(urllib.parse.urlparse(url).path).name or "artifact.bin"
    name = re.sub(r"[^A-Za-z0-9._-]", "_", name)
    temp = staging / name
    fetch = download or _download_https
    try:
        fetch(url, temp)
        _check_disk(packages_dir, temp.stat().st_size)
        verification = verify_artifact(temp, artifact)
        if artifact.get("signature"):
            raise PackageError(
                "artifact declares a signature but no signature verifier is "
                "configured; refusing activation")
        record = {
            "runtime_id": runtime_id,
            "version": artifact.get("version") or "unknown",
            "source_url": url,
            "sha256": verification["sha256"],
            "size_bytes": verification["size_bytes"],
            "installed_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "signature": None,
            "verified": True,
        }
        (staging / "installed.json").write_text(
            json.dumps(record, indent=2), encoding="utf-8")
        if target.exists():
            previous = packages_dir / f".previous-{runtime_id}"
            if previous.exists():
                shutil.rmtree(previous)
            target.rename(previous)
            try:
                staging.rename(target)
            except Exception:
                previous.rename(target)
                raise
        else:
            staging.rename(target)
        return record
    except Exception:
        shutil.rmtree(staging, ignore_errors=True)
        raise


def rollback_package(runtime_id: str, packages_dir: Path) -> bool:
    """Restore the previous version kept by the last successful upgrade."""
    if not _ID_RE.match(runtime_id):
        raise PackageError(f"invalid runtime id: {runtime_id!r}")
    root = packages_dir.resolve()
    target = (root / runtime_id).resolve()
    previous = (root / f".previous-{runtime_id}").resolve()
    if root not in target.parents or root not in previous.parents:
        raise PackageError("runtime path escapes the packages directory")
    if not previous.is_dir():
        return False
    if target.exists():
        shutil.rmtree(target)
    previous.rename(target)
    return True


def resolve_order(
    runtime_id: str,
    manifests: dict[str, dict[str, Any]],
) -> list[str]:
    """Topologically order a runtime and its dependencies.

    Missing dependencies and cycles are errors; an empty dependency list is
    the only proof that nothing else is required.
    """
    if runtime_id not in manifests:
        raise PackageError(f"unknown runtime: {runtime_id}")
    order: list[str] = []
    visiting: set[str] = set()
    visited: set[str] = set()

    def visit(current: str) -> None:
        if current in visited:
            return
        if current in visiting:
            raise PackageError(f"dependency cycle at {current}")
        if current not in manifests:
            raise PackageError(f"missing runtime dependency: {current}")
        visiting.add(current)
        for dependency in manifests[current].get("dependencies") or []:
            visit(str(dependency))
        visiting.discard(current)
        visited.add(current)
        order.append(current)

    visit(runtime_id)
    return order


def platform_supported(
    manifest: dict[str, Any],
    platform: str,
    architecture: str,
) -> dict[str, Any]:
    """Check OS and architecture without inferring support from branding."""
    reasons: list[str] = []
    platforms = [str(p).lower() for p in manifest.get("platforms") or []]
    architectures = [str(a).lower() for a in manifest.get("architectures") or []]
    if platforms and platform.lower() not in platforms:
        reasons.append(f"{platform} is not listed for this runtime")
    if architectures and architecture.lower() not in architectures:
        reasons.append(f"{architecture} is not listed for this runtime")
    if not platforms:
        reasons.append("runtime does not declare supported platforms")
    if not architectures:
        reasons.append("runtime does not declare supported architectures")
    return {"supported": not reasons, "reasons": reasons}


def installed_packages(packages_dir: Path) -> list[dict[str, Any]]:
    root = packages_dir.resolve()
    if not root.is_dir():
        return []
    rows = []
    for entry in sorted(root.iterdir()):
        if not entry.is_dir() or entry.name.startswith("."):
            continue
        manifest = entry / "installed.json"
        if not manifest.is_file():
            continue
        try:
            record = json.loads(manifest.read_text(encoding="utf-8"))
        except Exception:
            logger.debug("skipping after exception", exc_info=True)
            continue
        record["path"] = str(entry)
        rows.append(record)
    return rows


def uninstall_package(runtime_id: str, packages_dir: Path) -> bool:
    if not _ID_RE.match(runtime_id):
        raise PackageError(f"invalid runtime id: {runtime_id!r}")
    root = packages_dir.resolve()
    target = (root / runtime_id).resolve()
    if root not in target.parents:
        raise PackageError("runtime path escapes the packages directory")
    if not target.is_dir():
        previous = root / f".previous-{runtime_id}"
        if previous.is_dir():
            shutil.rmtree(previous)
            return True
        return False
    shutil.rmtree(target)
    previous = root / f".previous-{runtime_id}"
    if previous.is_dir():
        shutil.rmtree(previous)
    return True


def environment_for(packages_dir: Path) -> dict[str, str]:
    """Environment additions for subprocesses that use installed runtimes."""
    return {
        "LENSWRIGHT_RUNTIME_PACKAGES": str(packages_dir.resolve()),
        "PATH": os.pathsep.join(
            [str(packages_dir.resolve()), os.environ.get("PATH", "")]),
    }
