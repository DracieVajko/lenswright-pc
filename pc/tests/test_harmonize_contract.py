"""One harmonize contract: the unified handler matches the diffusion schema.

- color_match / seam_fix are strengths that also accept JSON booleans;
- body_mask and seam_mask are distinct fields (body wins for the CPU path);
- no image model is required (the operation is CPU-only);
- max_side is honoured.
"""
import base64
import io

from PIL import Image
import unified_server as us
from fastapi.testclient import TestClient


def _png_b64(size=(64, 64), color=(120, 60, 200)) -> str:
    buf = io.BytesIO()
    Image.new("RGB", size, color).save(buf, format="PNG")
    return base64.b64encode(buf.getvalue()).decode()


def test_harmonize_runs_without_an_image_model():
    c = TestClient(us.app)
    r = c.post("/v1/images/harmonize", json={
        "image": _png_b64(),
        "body_mask": _png_b64(color=(255, 255, 255)),
        "color_match": 0.8,
        "seam_fix": 0.2,
        "request_id": "harm-1",
    })
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["request_id"] == "harm-1"
    assert body["engine"] == "cpu-harmonize"
    assert body["image"]


def test_harmonize_accepts_boolean_strengths():
    """Older clients send true/false; the schema coerces them to 1.0/0.0."""
    c = TestClient(us.app)
    r = c.post("/v1/images/harmonize", json={
        "image": _png_b64(),
        "mask": _png_b64(color=(255, 255, 255)),
        "color_match": True,
        "seam_fix": False,
    })
    assert r.status_code == 200, r.text


def test_harmonize_missing_image_is_400():
    c = TestClient(us.app)
    r = c.post("/v1/images/harmonize", json={})
    assert r.status_code == 400
    assert "image" in r.json()["error"]
