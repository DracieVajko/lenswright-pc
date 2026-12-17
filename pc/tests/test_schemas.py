"""Shared contract schemas must validate real output and reject false claims."""
import json
from pathlib import Path

import pytest
from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[2]
SCHEMAS = ROOT / "data" / "schemas"


def _validator(name: str) -> Draft202012Validator:
    schema = json.loads((SCHEMAS / name).read_text(encoding="utf-8"))
    return Draft202012Validator(schema)


def _manifest() -> dict:
    return {
        "schema_version": "1.0",
        "model_id": "demo-model",
        "name": "Demo",
        "task": "image_generation",
        "family": "demo",
        "components": ["text_encoder", "denoiser", "vae"],
        "license": "Apache-2.0",
        "aliases": ["Demo_Model"],
        "variants": [{
            "variant_id": "onnx-int8",
            "format": "onnx",
            "quantization": "int8",
            "platforms": ["android"],
            "platform_ids": {"android": "demo-onnx"},
            "download_gb": 2.1,
            "source_url": "https://example.invalid/demo",
            "sha256": None,
            "license": "Apache-2.0",
        }],
        "profiles": [{
            "profile_id": "android-cpu",
            "variant_id": "onnx-int8",
            "runtime_id": "onnxruntime",
            "backend": "cpu",
            "precision": "int8",
            "resolution": [512, 512],
            "context_length": None,
            "memory": {
                "weights_ram_mb": 2100,
                "ram_peak_mb": None,
                "vram_peak_mb": 0,
                "workspace_mb": None,
            },
            "confidence": "estimated",
            "tested": False,
            "tested_devices": [],
            "known_issues": [],
        }],
        "safety": {
            "requires_test_before_first_run": True,
            "allow_cpu_fallback": True,
            "allow_gpu_offload": False,
            "minimum_free_disk_gb": 3.0,
            "unknown_requirements_policy": "UNKNOWN_REQUIREMENTS",
        },
    }


def test_model_manifest_accepts_unknown_memory():
    _validator("model-manifest.schema.json").validate(_manifest())


def test_model_manifest_rejects_missing_variants():
    manifest = _manifest()
    manifest["variants"] = []
    with pytest.raises(Exception):
        _validator("model-manifest.schema.json").validate(manifest)


def test_model_manifest_rejects_unknown_task():
    manifest = _manifest()
    manifest["task"] = "magic"
    with pytest.raises(Exception):
        _validator("model-manifest.schema.json").validate(manifest)


def test_device_profile_matches_schema():
    from unified.runtime.device_profile import device_profile

    _validator("device-profile.schema.json").validate(device_profile())


def test_device_profile_schema_rejects_unknown_platform():
    from unified.runtime.device_profile import device_profile

    profile = device_profile()
    profile["platform"] = "amiga"
    with pytest.raises(Exception):
        _validator("device-profile.schema.json").validate(profile)
