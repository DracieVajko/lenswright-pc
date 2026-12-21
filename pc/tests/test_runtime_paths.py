"""Model cache location: source-tree default or an external LENS_MODELS_DIR."""
from pathlib import Path

from unified import runtime_paths as rp


def test_default_is_the_package_models_dir(monkeypatch):
    monkeypatch.delenv(rp.MODELS_DIR_ENV, raising=False)
    monkeypatch.delenv(rp.LEGACY_MODELS_DIR_ENV, raising=False)
    assert rp.models_dir() == rp.DEFAULT_MODELS_DIR


def test_external_cache_env_wins(monkeypatch, tmp_path):
    monkeypatch.setenv(rp.MODELS_DIR_ENV, str(tmp_path))
    assert rp.models_dir() == tmp_path.resolve()


def test_legacy_env_is_still_accepted(monkeypatch, tmp_path):
    monkeypatch.delenv(rp.MODELS_DIR_ENV, raising=False)
    monkeypatch.setenv(rp.LEGACY_MODELS_DIR_ENV, str(tmp_path))
    assert rp.models_dir() == tmp_path.resolve()


def test_blank_env_falls_back_to_default(monkeypatch):
    monkeypatch.setenv(rp.MODELS_DIR_ENV, "   ")
    assert rp.models_dir() == rp.DEFAULT_MODELS_DIR


def test_ensure_creates_the_directory(monkeypatch, tmp_path):
    target = tmp_path / "cache" / "models"
    monkeypatch.setenv(rp.MODELS_DIR_ENV, str(target))
    assert rp.ensure_models_dir() == target
    assert target.is_dir()
