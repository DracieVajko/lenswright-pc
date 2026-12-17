"""Pipeline tracing catches invalid tensors and grey-stripe-like frames."""
import json

import numpy as np
import pytest

from unified.runtime import pipeline_trace as pt


def _gradient(h=8, w=8, c=3):
    row = np.linspace(0, 1, w, dtype=np.float32)
    col = np.linspace(0, 1, h, dtype=np.float32)[:, None]
    base = (row + col) / 2
    return np.stack([base] * c, axis=-1).astype(np.float32)


def test_valid_gradient_passes():
    result = pt.validate_image(_gradient())
    assert result["ok"] is True
    assert result["status"] == pt.PASS
    assert result["layout"] == "HWC"
    assert result["validated"] is False


def test_nan_and_inf_fail():
    data = _gradient()
    data[0, 0, 0] = np.nan
    result = pt.validate_image(data)
    assert result["ok"] is False
    assert any("NaN" in reason for reason in result["reasons"])


def test_constant_image_is_flagged_as_grey_stripe():
    data = np.full((8, 8, 3), 0.5, dtype=np.float32)
    result = pt.validate_image(data)
    assert result["ok"] is False
    assert any("constant" in reason for reason in result["reasons"])
    assert any("grey stripe" in reason for reason in result["reasons"])


def test_out_of_range_fails():
    result = pt.validate_image(_gradient() * 255, value_range=(0, 255))
    assert result["ok"] is True
    result = pt.validate_image(_gradient() * 255)
    assert result["ok"] is False
    assert any("outside" in reason for reason in result["reasons"])


def test_mostly_flat_rows_fail():
    data = np.zeros((64, 8, 3), dtype=np.float32)
    data[0] = _gradient(h=1, w=8)[0]
    result = pt.validate_image(data)
    assert result["ok"] is False
    assert result["flat_rows"]["ratio"] > 0.98


def test_layout_detection():
    assert pt.layout_of([1, 3, 512, 512]) == "NCHW"
    assert pt.layout_of([1, 512, 512, 3]) == "NHWC"
    assert pt.layout_of([3, 512, 512]) == "CHW"
    assert pt.layout_of([512, 512, 3]) == "HWC"
    assert pt.layout_of([512, 512]) == "HW"


def test_trace_records_every_stage_and_is_json_serialisable():
    trace = pt.PipelineTrace(backend="onnxruntime/cpu")
    trace.add("latents", np.zeros((1, 4, 8, 8), dtype=np.float32),
              step=0, scheduler="lcm")
    trace.add("vae_decode", _gradient(), step=0)
    payload = trace.to_dict()
    assert [s["stage"] for s in payload["stages"]] == ["latents", "vae_decode"]
    assert payload["stages"][0]["layout"] == "NCHW"
    assert payload["stages"][0]["metadata"]["step"] == 0
    json.dumps(payload)
    assert trace.failures() == []


def test_trace_flags_nan_and_unknown_stage():
    trace = pt.PipelineTrace()
    trace.add("denoiser", np.array([np.nan], dtype=np.float32))
    assert trace.failures()
    with pytest.raises(ValueError):
        trace.add("not-a-stage", np.zeros(2))


def test_golden_comparison():
    image = _gradient()
    same = pt.compare_golden(image, image)
    assert same["ok"] is True
    assert same["psnr_db"] is None  # identical image -> infinite PSNR reported as null

    shifted = image.copy()
    shifted[0, 0, 0] += 0.5
    diff = pt.compare_golden(shifted, image, tolerance=1e-3)
    assert diff["ok"] is False
    assert diff["max_abs_diff"] == pytest.approx(0.5, abs=1e-5)

    mismatch = pt.compare_golden(np.zeros((2, 2, 3)), image)
    assert mismatch["ok"] is False
    assert "shape mismatch" in mismatch["reasons"][0]
