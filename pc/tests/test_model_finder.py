"""Custom-model deletion must never remove a real catalogue model."""
import logging
logger = logging.getLogger(__name__)
import pytest

from unified.models import model_finder as mf


def test_catalog_ids_include_audio_ocr_and_restoration():
    ids = mf._catalog_ids()
    assert "nemotron-ocr-0" in ids
    assert "parakeet-v3" in ids
    assert "ddcolor-full" in ids


def test_custom_dirs_exclude_known_ocr_target(tmp_path, monkeypatch):
    monkeypatch.setattr(mf, "MODELS_DIR", tmp_path)
    (tmp_path / "nemotron-ocr-0").mkdir()
    (tmp_path / "parakeet-v3").mkdir()
    (tmp_path / "my-custom").mkdir()
    names = [row["name"] for row in mf._custom_dirs()]
    assert names == ["my-custom"]


def test_delete_custom_refuses_catalog_model(tmp_path, monkeypatch):
    monkeypatch.setattr(mf, "MODELS_DIR", tmp_path)
    target = tmp_path / "nemotron-ocr-0"
    target.mkdir()
    (target / "weights.bin").write_bytes(b"x")
    with pytest.raises(ValueError, match="catalog model"):
        mf.delete_custom("nemotron-ocr-0")
    assert target.is_dir()


def test_url_file_name_cannot_escape():
    assert mf._safe_file_name("https://example.com/a/model.gguf") == "model.gguf"
    for url in ("https://example.com/..", "https://example.com/",
                "https://example.com/../", "https://example.com/a/.."):
        name = mf._safe_file_name(url)
        assert name not in ("", ".", "..")
        assert name == "model.bin"


def test_encoded_traversal_is_still_a_plain_name():
    name = mf._safe_file_name("https://example.com/%2e%2e/%2e%2e/evil.bin")
    assert name == "evil.bin"


def test_delete_refuses_paths_outside_models(monkeypatch, tmp_path):
    monkeypatch.setattr(mf, "MODELS_DIR", tmp_path / "models")
    (tmp_path / "models").mkdir()
    for bad in ("../x", "..\\x", "..", ""):
        try:
            mf.delete_custom(bad)
        except (ValueError, KeyError):
            logger.debug("skipping after exception", exc_info=True)
            continue
        raise AssertionError(f"delete accepted {bad!r}")
