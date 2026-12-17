import json
from pathlib import Path

from unified.models import catalogue


def test_overlay_has_liquid_and_cloud_note():
    root = Path(__file__).resolve().parents[2]
    data = json.loads((root / "data" / "catalogue" / "additions.json").read_text(encoding="utf-8"))
    ids = {r["id"] for r in data["records"]}
    assert {"liquid-fusion-vl-2b", "qwen-audio-3-1-cloud"} <= ids
    assert all(r["installable"] is False for r in data["records"])


def test_pc_catalogue_merges_overlay_without_changing_snapshot():
    ids = {r["id"] for r in catalogue.all_models("pc")}
    assert "liquid-fusion-vl-2b" in ids
    assert "qwen-audio-3-1-cloud" in ids
    liquid = next(r for r in catalogue.all_models("pc") if r["id"] == "liquid-fusion-vl-2b")
    assert liquid["catalogue_only"] is True
    assert liquid["installable"] is False
    assert liquid["runtime_state"] == "runtime_pending"


def test_pc_installable_catalog_has_liquid_fusion_download():
    from unified.models import model_catalog

    rows = {r["id"]: r for r in model_catalog.catalog()}
    assert "liquid-fusion-vl-2b" in rows
    row = rows["liquid-fusion-vl-2b"]
    assert row["downloadable"] is True
    assert row["has_source"] is True
