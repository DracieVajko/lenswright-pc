"""Curated catalogue loading and read-only API."""
from fastapi.testclient import TestClient

import unified_server as us
from unified.models import catalogue


def test_catalogue_has_both_platform_snapshots():
    pc = catalogue.list_models("pc")
    android = catalogue.list_models("android")
    # 30 PC snapshot records + 20 overlay records (additions.json, updated 2026-12-06);
    # 19 Android snapshot records + Liquid Fusion.
    assert len(pc) == 51
    assert len(android) == 20
    assert "liquid-fusion-vl-2b" in {r["model_id"] for r in pc}
    assert "liquid-fusion-vl-2b" in {r["model_id"] for r in android}
    assert len({r["model_id"] for r in pc}) == len(pc)
    assert len({r["model_id"] for r in android}) == len(android)


def test_catalogue_is_metadata_not_an_install_claim():
    row = catalogue.get_model("flux2-klein-4b", "pc")
    assert row is not None
    assert row["catalogue_only"] is True
    assert row["installable"] is False
    assert row["installed"] is False
    assert row["local_model_id"] is None
    assert row["license"] == "Apache-2.0"


def test_catalogue_filters_and_search():
    images = catalogue.list_models("pc", category="image_generation")
    assert images
    assert all(row["category"] == "image_generation" for row in images)
    found = catalogue.list_models("pc", q="whisper")
    assert any("whisper" in row["name"].lower() for row in found)
    assert catalogue.list_models("pc", tier="S")


def test_catalogue_filters_by_licence_runtime_and_ram():
    apache = catalogue.list_models("pc", license="Apache")
    assert apache
    assert all("apache" in row["license"].lower() for row in apache)

    onnx = catalogue.list_models("android", runtime="onnx")
    assert onnx
    assert all("onnx" in row["runtime"].lower() for row in onnx)

    small = catalogue.list_models("android", ram_gb=4)
    assert small
    assert all(row["free_ram_target_gb"] <= 4 for row in small)

    # Nothing in the curated snapshot is installed yet.
    assert catalogue.list_models("pc", installed=True) == []
    assert catalogue.list_models("pc", installed=False)


def test_catalogue_ram_filter_excludes_unknown_requirements():
    rows = catalogue.list_models("pc", ram_gb=1)
    assert all(row.get("ram_min_gb") is not None for row in rows)


def test_catalogue_api_lists_and_filters():
    client = TestClient(us.app)
    response = client.get("/v1/catalogue/models?platform=pc")
    assert response.status_code == 200
    payload = response.json()
    assert payload["count"] == 51
    assert all(row["platform"] == "pc" for row in payload["data"])

    one = client.get("/v1/catalogue/models/z-image-turbo?platform=pc")
    assert one.status_code == 200
    assert one.json()["model_id"] == "z-image-turbo"

    filtered = client.get(
        "/v1/catalogue/models?platform=pc&license=Apache&ram_gb=32")
    assert filtered.status_code == 200
    assert filtered.json()["count"] > 0
    assert all("apache" in row["license"].lower()
               for row in filtered.json()["data"])

    assert client.get("/v1/catalogue/models/nope").status_code == 404
    assert client.get("/v1/catalogue/models?platform=windows").status_code == 400


def test_catalogue_categories_api():
    client = TestClient(us.app)
    response = client.get("/v1/catalogue/categories?platform=android")
    assert response.status_code == 200
    rows = response.json()["categories"]
    assert rows
    assert all(row["platform"] == "android" for row in rows)


def test_aliases_point_at_real_catalogue_records():
    seen = set()
    for alias in catalogue.aliases():
        key = (alias["platform"], alias["local_id"])
        assert key not in seen
        seen.add(key)
        row = catalogue.resolve(alias["local_id"], alias["platform"])
        assert row is not None, alias
        assert row["model_id"] == alias["catalogue_id"]
        assert row["relation"] == alias["relation"]


def test_resolve_keeps_local_identity_and_relation():
    row = catalogue.resolve("DreamShaper_8", "pc")
    assert row["local_model_id"] == "DreamShaper_8"
    assert row["model_id"] == "sd15"
    assert row["relation"] == "finetune"
    assert catalogue.resolve("definitely-not-a-model", "pc") is None


def test_resolve_api_and_models_link():
    client = TestClient(us.app)
    linked = client.get("/v1/catalogue/resolve/DreamShaper_8?platform=pc")
    assert linked.status_code == 200
    assert linked.json()["model_id"] == "sd15"
    assert client.get("/v1/catalogue/resolve/nope").status_code == 404

    models = client.get("/v1/models").json()["data"]
    entry = next(row for row in models if row["id"] == "DreamShaper_8")
    assert entry["catalogue_id"] == "sd15"
    assert entry["catalogue_relation"] == "finetune"
    assert entry["license"]
