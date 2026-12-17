"""Creative Studios stay metadata-only and device-aware."""
from fastapi.testclient import TestClient

import unified_server as us
from unified.models import studios


def _profile(ram=64.0, vram=24.0, disk=500.0):
    return {
        "platform": "pc",
        "memory": {"total_gb": 64.0, "available_gb": ram},
        "storage": {"free_gb": disk},
        "gpus": [{"free_vram_gb": vram, "dedicated_vram_gb": vram}],
        "runtimes": [
            {"runtime_id": rid, "installed": True}
            for rid in ("torch-diffusers", "onnxruntime", "llama-cpp",
                        "faster-whisper", "openvino", "mlx", "litert",
                        "executorch", "ffmpeg", "sherpa-onnx")
        ],
    }


def test_studios_are_unique_and_resolve_models():
    rows = studios.list_studios("pc")
    ids = [row["id"] for row in rows]
    assert len(ids) == len(set(ids))
    assert "anime" in ids and "general" in ids
    for row in rows:
        assert row["validated"] is False
        for model in row["models"]:
            assert model["platform"] == "pc"
            assert model["installable"] is False


def test_anime_brief_selects_anime_studio():
    result = studios.recommend("anime character with cel shading")
    assert result["studios"][0]["id"] == "anime"
    assert "sdxl-base" in [m["model_id"] for m in result["models"]]
    assert result["compatible_model_ids"] == []
    assert any("not evaluated" in w for w in result["warnings"])
    assert result["validated"] is False


def test_unknown_brief_falls_back_to_general():
    result = studios.recommend("something entirely unclassified")
    assert result["studios"][0]["id"] == "general"


def test_profile_filters_only_safe_models():
    result = studios.recommend("anime portrait", profile=_profile())
    assert all("not recommended" in w or "licence" in w for w in result["warnings"])
    assert all(m["compatibility"]["status"] == "SAFE"
               for m in result["models"] if m["model_id"] in result["compatible_model_ids"])


def test_low_memory_is_not_recommended():
    result = studios.recommend("anime portrait", profile=_profile(ram=2.0))
    assert result["compatible_model_ids"] == []
    assert any("not recommended" in w for w in result["warnings"])


def test_studios_api(monkeypatch):
    monkeypatch.setattr(us, "device_profile", _profile)
    client = TestClient(us.app)
    listed = client.get("/v1/studios?platform=pc")
    assert listed.status_code == 200
    assert listed.json()["studios"]

    one = client.get("/v1/studios/anime?platform=pc")
    assert one.status_code == 200
    assert one.json()["id"] == "anime"

    missing = client.get("/v1/studios/nope")
    assert missing.status_code == 404

    bad = client.get("/v1/studios?platform=amiga")
    assert bad.status_code == 400

    rec = client.post("/v1/studios/recommend",
                      json={"brief": "cyberpunk anime city", "platform": "pc"})
    assert rec.status_code == 200
    assert rec.json()["studios"][0]["id"] == "anime"
    assert rec.json()["compatible_model_ids"]

    empty = client.post("/v1/studios/recommend",
                        json={"brief": " ", "platform": "pc"})
    assert empty.status_code == 400
