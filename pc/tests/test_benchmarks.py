"""Benchmark records need reproducible identity; missing values stay null."""
import json

from fastapi.testclient import TestClient

import unified_server as us
from unified.runtime import benchmarks as bm
def _record(**overrides):
    record = {
        "kind": "image",
        "model_id": "z-image-turbo",
        "device": {"platform": "pc", "gpu": "RTX 3060"},
        "runtime": "torch-diffusers",
        "runtime_version": "0.35.0",
        "model_sha256": "a" * 64,
        "config": {"resolution": "1024x1024", "steps": 8, "seed": 42},
        "started_at": "2026-12-02T12:00:00Z",
        "measurements": {
            "first_image_ms": None,
            "images_per_minute": None,
            "resolution": "1024x1024",
            "peak_ram_mb": None,
            "valid": True,
        },
    }
    record.update(overrides)
    return record


def test_record_requires_identity_and_measurements():
    problems = bm.validate_record({})
    assert any("model_id" in p for p in problems)
    assert any("model_sha256" in p for p in problems)
    broken = _record(model_sha256="abc", measurements={})
    problems = bm.validate_record(broken)
    assert any("64-character" in p for p in problems)
    assert any("first_image_ms" in p for p in problems)


def test_record_never_self_declares_validated():
    assert any("validated" in p for p in bm.validate_record(_record(validated=True)))


def test_append_and_filter(tmp_path):
    store = tmp_path / "records.jsonl"
    first = bm.record_benchmark(_record(), store)
    assert first["validated"] is False
    assert first["benchmark_id"]
    bm.record_benchmark(_record(kind="audio", model_id="whisper-small",
                                measurements={"rtf": 0.4, "latency_ms": 900,
                                              "peak_ram_mb": 700}), store)
    assert len(bm.list_benchmarks(store)) == 2
    assert len(bm.list_benchmarks(store, kind="image")) == 1
    assert bm.list_benchmarks(store, model_id="whisper-small")[0]["kind"] == "audio"
    summary = bm.summarize(bm.list_benchmarks(store))
    assert summary["count"] == 2
    assert summary["by_kind"] == {"image": 1, "audio": 1}
    assert summary["validated"] == 0


def test_benchmark_api(tmp_path, monkeypatch):
    store = tmp_path / "records.jsonl"
    monkeypatch.setattr(us, "BENCHMARK_STORE", store)
    client = TestClient(us.app)

    empty = client.get("/v1/benchmarks")
    assert empty.status_code == 200
    assert empty.json()["data"] == []

    bad = client.post("/v1/benchmarks", json={"kind": "image"})
    assert bad.status_code == 400

    created = client.post("/v1/benchmarks", json=_record())
    assert created.status_code == 201
    assert created.json()["validated"] is False

    listed = client.get("/v1/benchmarks?kind=image")
    assert listed.status_code == 200
    assert listed.json()["summary"]["count"] == 1
    assert json.loads(store.read_text(encoding="utf-8").strip())["kind"] == "image"
