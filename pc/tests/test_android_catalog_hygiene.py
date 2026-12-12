"""Android download catalogue must not reintroduce known-broken URLs."""
from pathlib import Path

import pytest

CATALOG = (Path(__file__).resolve().parents[2]
           / "android" / "app" / "src" / "main" / "java"
           / "eu" / "dracievajko" / "lenswright" / "ModelCatalog.kt")

pytestmark = pytest.mark.skipif(
    not CATALOG.is_file(),
    reason="Android sources live in the separate lenswright repository")

BROKEN_URL_FRAGMENTS = (
    # 404: the diffusers repo has no ONNX export.
    "stabilityai/sd-turbo/resolve/main/unet",
    # 401: gated or missing paths.
    "PaddlePaddle/PaddleOCR/resolve/main/det",
    "microsoft/Phi-3.5-vision-instruct-gguf",
    # 404: filenames changed; the repo now uses moondream2-* prefixes.
    "vikhyatk/moondream2/resolve/main/text-model-f16.gguf",
)

REMOVED_ASSETS = (
    "sd15-turbo-onnx",
    "paddleocr-v4",
    "moondream2-gguf",
    "phi3.5-vision-gguf",
    "hyper-sd15-1step-lora",
)


def test_no_known_broken_download_urls():
    text = CATALOG.read_text(encoding="utf-8")
    for fragment in BROKEN_URL_FRAGMENTS:
        assert fragment not in text, f"stale download URL: {fragment}"


def test_unsupported_assets_are_not_offered():
    text = CATALOG.read_text(encoding="utf-8")
    for asset_id in REMOVED_ASSETS:
        assert f'id = "{asset_id}"' not in text, asset_id


def test_lcm_sd15_declares_the_full_external_data_file():
    text = CATALOG.read_text(encoding="utf-8")
    assert 'resolve/main/unet/model.onnx_data", 3279, "' in text


def test_known_hashes_are_current():
    text = CATALOG.read_text(encoding="utf-8")
    # The old Xiaomi pin did not match the HuggingFace LFS object.
    assert "82880f7361b90f51a3fda9609878e24b4a00e95a058f8ff47391b90e5e95d9be" not in text
    assert "abefa73d81b2dcb880db6909ccf04413867f14b8b4e3abd368b9340442564e5d" in text
    assert 'ggml("small", 465, "1be3a9b2' in text
    assert 'ggml("small", 484)' not in text
