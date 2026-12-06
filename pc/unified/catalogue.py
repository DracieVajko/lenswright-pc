"""Curated cross-platform model catalogue.

The JSON files under ``data/catalogue`` are the source of truth supplied with
the 2026-12-02 snapshot. They are metadata, not install manifests: a catalogue
entry does not imply that the model is installed, runnable on this device, or
safe to download automatically.
"""
from __future__ import annotations

import json
import logging
from pathlib import Path
from typing import Any

logger = logging.getLogger(__name__)

PLATFORMS = ("pc", "android")
ROOT = Path(__file__).resolve().parents[2] / "data" / "catalogue"
_ALIAS_CACHE: list[dict[str, Any]] | None = None


class CatalogueError(ValueError):
    pass


def _load(platform: str) -> list[dict[str, Any]]:
    if platform not in PLATFORMS:
        raise CatalogueError(f"unknown platform: {platform}")
    path = ROOT / f"{platform}_catalogue.json"
    if not path.is_file():
        return []
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise CatalogueError(f"{path.name}: invalid JSON: {exc}") from exc
    records = data.get("records") if isinstance(data, dict) else None
    if not isinstance(records, list):
        raise CatalogueError(f"{path.name}: records must be a list")
    out = []
    seen: set[str] = set()
    for raw in records:
        if not isinstance(raw, dict):
            continue
        model_id = str(raw.get("id") or "").strip()
        if not model_id or model_id in seen:
            raise CatalogueError(f"{path.name}: missing or duplicate id {model_id!r}")
        seen.add(model_id)
        row = dict(raw)
        row["platform"] = platform
        row["model_id"] = model_id
        row["tier"] = str(row.get("tier") or "C").upper()
        row["category"] = str(row.get("category") or "other")
        row["name"] = str(row.get("name") or model_id)
        row["catalogue_only"] = True
        row["installable"] = False
        row["installed"] = False
        row["local_model_id"] = None
        out.append(row)
    return out


def _load_additions(platform: str) -> list[dict[str, Any]]:
    """Merge the separate additions overlay without touching the snapshot file."""
    path = ROOT / "additions.json"
    if not path.is_file():
        return []
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise CatalogueError(f"additions.json: invalid JSON: {exc}") from exc
    records = data.get("records") if isinstance(data, dict) else None
    if not isinstance(records, list):
        raise CatalogueError("additions.json: records must be a list")
    out: list[dict[str, Any]] = []
    for raw in records:
        if not isinstance(raw, dict):
            continue
        target = str(raw.get("platform") or "both").lower()
        if target not in ("both", platform):
            continue
        model_id = str(raw.get("id") or "").strip()
        if not model_id:
            continue
        row = dict(raw)
        row["platform"] = platform
        row["model_id"] = model_id
        row["tier"] = str(row.get("tier") or "C").upper()
        row["category"] = str(row.get("category") or "other")
        row["name"] = str(row.get("name") or model_id)
        row["catalogue_only"] = True
        row["installable"] = False
        row["installed"] = False
        row["local_model_id"] = None
        out.append(row)
    return out


def all_models(platform: str | None = None) -> list[dict[str, Any]]:
    platforms = [platform] if platform else list(PLATFORMS)
    rows: list[dict[str, Any]] = []
    seen: set[str] = set()
    for name in platforms:
        for row in _load(name) + _load_additions(name):
            model_id = str(row.get("id") or "")
            if not model_id or model_id in seen:
                continue
            seen.add(model_id)
            rows.append(row)
    return rows


def list_models(
    platform: str | None = None,
    category: str | None = None,
    tier: str | None = None,
    q: str | None = None,
    license: str | None = None,
    runtime: str | None = None,
    ram_gb: float | None = None,
    installed: bool | None = None,
) -> list[dict[str, Any]]:
    rows = all_models(platform)
    if category:
        wanted = category.strip().lower()
        rows = [r for r in rows if str(r.get("category", "")).lower() == wanted]
    if tier:
        wanted = tier.strip().upper()
        rows = [r for r in rows if r.get("tier") == wanted]
    if license:
        wanted = license.strip().lower()
        rows = [r for r in rows if wanted in str(r.get("license", "")).lower()]
    if runtime:
        wanted = runtime.strip().lower()
        rows = [r for r in rows if wanted in str(r.get("runtime", "")).lower()]
    if ram_gb is not None:
        # Unknown requirements are excluded: they cannot be proven to fit.
        def fits(row: dict[str, Any]) -> bool:
            required = row.get("ram_min_gb")
            if required is None:
                required = row.get("free_ram_target_gb")
            try:
                return required is not None and float(required) <= ram_gb
            except (TypeError, ValueError):
                return False

        rows = [r for r in rows if fits(r)]
    if installed is not None:
        rows = [r for r in rows if bool(r.get("installed")) is installed]
    if q:
        needle = q.strip().lower()
        if needle:
            fields = ("name", "role", "category", "styles", "languages", "runtime",
                      "recommendation", "compatibility")
            rows = [r for r in rows
                    if any(needle in str(r.get(f, "")).lower() for f in fields)]
    return sorted(rows, key=lambda r: (r.get("platform", ""), r.get("tier", "C"),
                                       str(r.get("name", "")).lower()))


def get_model(model_id: str, platform: str | None = None) -> dict[str, Any] | None:
    for row in all_models(platform):
        if row.get("model_id") == model_id:
            return row
    return None


def aliases(platform: str | None = None) -> list[dict[str, Any]]:
    global _ALIAS_CACHE
    if _ALIAS_CACHE is None:
        path = ROOT / "aliases.json"
        if not path.is_file():
            _ALIAS_CACHE = []
        else:
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
            except Exception as exc:
                raise CatalogueError(f"aliases.json: invalid JSON: {exc}") from exc
            rows = data.get("aliases") if isinstance(data, dict) else None
            if not isinstance(rows, list):
                raise CatalogueError("aliases.json: aliases must be a list")
            _ALIAS_CACHE = [dict(row) for row in rows if isinstance(row, dict)]
    rows = _ALIAS_CACHE
    if platform:
        rows = [row for row in rows if row.get("platform") == platform]
    return [dict(row) for row in rows]


def resolve(local_id: str, platform: str | None = None) -> dict[str, Any] | None:
    """Resolve a product packaging id to its curated record, if linked."""
    for alias in aliases(platform):
        if alias.get("local_id") != local_id:
            continue
        row = get_model(str(alias.get("catalogue_id") or ""), platform)
        if row is None:
            return None
        return {
            **row,
            "local_model_id": local_id,
            "relation": alias.get("relation") or "unknown",
        }
    exact = get_model(local_id, platform)
    if exact is not None:
        return {**exact, "local_model_id": local_id, "relation": "exact"}
    return None


def categories(platform: str | None = None) -> list[dict[str, Any]]:
    counts: dict[tuple[str, str], int] = {}
    labels: dict[str, str] = {}
    for row in all_models(platform):
        key = (row["platform"], row["category"])
        counts[key] = counts.get(key, 0) + 1
        labels.setdefault(row["category"], row["category"].replace("_", " ").title())
    return [
        {"platform": p, "id": c, "label": labels.get(c, c), "count": n}
        for (p, c), n in sorted(counts.items())
    ]
