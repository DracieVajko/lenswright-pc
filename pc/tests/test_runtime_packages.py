"""Runtime packages install atomically and refuse unverifiable artifacts."""
import hashlib
import json
import shutil
from pathlib import Path

import pytest

from unified.models import runtime_packages as rp


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _artifact(data: bytes, **overrides) -> dict:
    artifact = {
        "url": "https://example.invalid/runtime.bin",
        "sha256": _sha(data),
        "size_bytes": len(data),
        "version": "1.0",
    }
    artifact.update(overrides)
    return artifact


def _fake_download(data: bytes):
    def download(url, target: Path) -> None:
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    return download


def test_verify_artifact_accepts_matching_hash(tmp_path):
    target = tmp_path / "runtime.bin"
    target.write_bytes(b"payload")
    result = rp.verify_artifact(target, _artifact(b"payload"))
    assert result["verified"] is True
    assert result["sha256"] == _sha(b"payload")


def test_missing_hash_is_a_refusal(tmp_path):
    target = tmp_path / "runtime.bin"
    target.write_bytes(b"payload")
    with pytest.raises(rp.PackageError, match="no pinned SHA-256"):
        rp.verify_artifact(target, _artifact(b"payload", sha256=""))


def test_hash_mismatch_is_a_refusal(tmp_path):
    target = tmp_path / "runtime.bin"
    target.write_bytes(b"other")
    with pytest.raises(rp.PackageError, match="sha256 mismatch"):
        rp.verify_artifact(target, _artifact(b"payload"))


def test_install_is_staged_and_recorded(tmp_path):
    packages = tmp_path / "packages"
    record = rp.install_package(
        "demo-runtime", _artifact(b"payload"), packages,
        download=_fake_download(b"payload"))
    assert record["verified"] is True
    installed = packages / "demo-runtime" / "installed.json"
    assert installed.is_file()
    assert json.loads(installed.read_text())["sha256"] == _sha(b"payload")
    assert not (packages / ".staging" / "demo-runtime").exists()
    assert rp.installed_packages(packages)[0]["runtime_id"] == "demo-runtime"


def test_failed_upgrade_keeps_previous_version(tmp_path):
    packages = tmp_path / "packages"
    rp.install_package("demo-runtime", _artifact(b"v1"), packages,
                       download=_fake_download(b"v1"))
    bad = _artifact(b"v2", sha256=_sha(b"expected-different"))
    with pytest.raises(rp.PackageError):
        rp.install_package("demo-runtime", bad, packages,
                           download=_fake_download(b"v2"))
    record = json.loads(
        (packages / "demo-runtime" / "installed.json").read_text())
    assert record["sha256"] == _sha(b"v1")
    assert not (packages / ".staging" / "demo-runtime").exists()


def test_signature_without_verifier_is_refused(tmp_path):
    packages = tmp_path / "packages"
    with pytest.raises(rp.PackageError, match="signature"):
        rp.install_package(
            "demo-runtime", _artifact(b"payload", signature="deadbeef"),
            packages, download=_fake_download(b"payload"))
    assert not (packages / "demo-runtime").exists()


def test_rollback_restores_previous_version(tmp_path):
    packages = tmp_path / "packages"
    rp.install_package("demo-runtime", _artifact(b"v1"), packages,
                       download=_fake_download(b"v1"))
    rp.install_package("demo-runtime", _artifact(b"v2"), packages,
                       download=_fake_download(b"v2"))
    assert (packages / ".previous-demo-runtime").is_dir()
    assert rp.rollback_package("demo-runtime", packages) is True
    record = json.loads(
        (packages / "demo-runtime" / "installed.json").read_text())
    assert record["sha256"] == _sha(b"v1")
    assert rp.rollback_package("demo-runtime", packages) is False


def test_dependency_order_and_cycle():
    manifests = {
        "app": {"dependencies": ["runtime", "accel"]},
        "runtime": {"dependencies": ["accel"]},
        "accel": {"dependencies": []},
    }
    assert rp.resolve_order("app", manifests) == ["accel", "runtime", "app"]
    with pytest.raises(rp.PackageError, match="missing runtime dependency"):
        rp.resolve_order("app", {"app": {"dependencies": ["nope"]}})
    with pytest.raises(rp.PackageError, match="cycle"):
        rp.resolve_order("a", {"a": {"dependencies": ["b"]},
                               "b": {"dependencies": ["a"]}})


def test_platform_check_requires_declared_support():
    manifest = {"platforms": ["windows"], "architectures": ["x86_64"]}
    assert rp.platform_supported(manifest, "windows", "x86_64")["supported"] is True
    linux = rp.platform_supported(manifest, "linux", "x86_64")
    assert linux["supported"] is False
    assert "linux" in linux["reasons"][0]
    empty = rp.platform_supported({}, "windows", "x86_64")
    assert empty["supported"] is False
    assert len(empty["reasons"]) == 2


def test_https_only_download(tmp_path):
    with pytest.raises(rp.PackageError, match="HTTPS"):
        rp._download_https("http://example.invalid/x", tmp_path / "x")


def test_invalid_runtime_id_is_rejected(tmp_path):
    with pytest.raises(rp.PackageError, match="invalid runtime id"):
        rp.install_package("../escape", _artifact(b"x"), tmp_path,
                           download=_fake_download(b"x"))


def test_uninstall_guards_paths_and_returns_false_when_absent(tmp_path):
    packages = tmp_path / "packages"
    packages.mkdir()
    assert rp.uninstall_package("missing", packages) is False
    with pytest.raises(rp.PackageError):
        rp.uninstall_package("../escape", packages)


def test_disk_check_refuses_small_target(tmp_path, monkeypatch):
    packages = tmp_path / "packages"
    packages.mkdir()

    class Usage:
        total = 10
        used = 5
        free = 10

    monkeypatch.setattr(shutil, "disk_usage", lambda _p: Usage())
    with pytest.raises(rp.PackageError, match="insufficient disk"):
        rp.install_package("demo-runtime", _artifact(b"payload"), packages,
                           download=_fake_download(b"payload"))


def test_api_requires_confirmation_and_pinned_hash():
    from fastapi.testclient import TestClient
    import unified_server as us

    client = TestClient(us.app)
    listed = client.get("/v1/runtime-packages")
    assert listed.status_code == 200
    assert "packages" in listed.json()

    assert client.post(
        "/v1/runtime-packages/onnxruntime/install").status_code == 400
    assert client.post(
        "/v1/runtime-packages/not-real/install?confirm=true").status_code == 404

    refused = client.post(
        "/v1/runtime-packages/onnxruntime/install?confirm=true")
    assert refused.status_code == 400
    assert "SHA-256" in refused.json()["error"]

    assert client.delete(
        "/v1/runtime-packages/not-installed").status_code == 404
