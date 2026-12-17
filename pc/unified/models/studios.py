"""Creative Studios and deterministic model recommendation.

Studios are curated bundles of intent, model candidates and tools. Nothing is
downloaded or loaded here. A recommendation is only a suggestion: when a device
profile is supplied, every model is evaluated and unsafe ones are separated
from the compatible list. Without a profile the status is UNCHECKED, never
"compatible".
"""
from __future__ import annotations

from typing import Any

from unified.models import catalogue
from unified.models.compatibility import evaluate as evaluate_compatibility

UNCHECKED = "UNCHECKED"

STUDIOS: tuple[dict[str, Any], ...] = (
    {
        "id": "anime",
        "label": "Anime Studio",
        "description": "Illustration, manga panels and stylised characters.",
        "keywords": ("anime", "manga", "illustration", "character", "cel", "waifu"),
        "categories": ("image_generation", "image_generation_editing"),
        "models": ("sdxl-base", "sd15", "flux2-klein-4b"),
        "local_model_ids": ("AnimagineXL_3.1", "NoobAI-XL-Vpred", "DreamShaper_8"),
        "tools": ("upscale", "inpaint", "face_restore"),
        "export": ("1:1", "2:3", "16:9", "PNG"),
    },
    {
        "id": "realism",
        "label": "Realism Studio",
        "description": "Photoreal portraits, products and interiors.",
        "keywords": ("photo", "realistic", "portrait", "product", "interior", "cinematic"),
        "categories": ("image_generation", "image_generation_editing"),
        "models": ("z-image-turbo", "flux2-klein-4b", "sdxl-base"),
        "local_model_ids": ("JuggernautXL_v9", "AbsoluteReality_1.8"),
        "tools": ("upscale", "face_restore", "inpaint"),
        "export": ("1:1", "4:5", "16:9", "PNG"),
    },
    {
        "id": "brand",
        "label": "Brand Studio",
        "description": "Logos, packaging, campaign keys and typography-aware art.",
        "keywords": ("logo", "brand", "packaging", "campaign", "typography", "label"),
        "categories": ("image_generation_editing", "vision_language"),
        "models": ("flux2-klein-4b", "z-image-turbo", "qwen3-vl-8b"),
        "local_model_ids": ("amazing-logos-v3",),
        "tools": ("upscale", "background_removal"),
        "export": ("1:1", "4:5", "A4", "SVG", "PNG", "PDF"),
    },
    {
        "id": "graphic",
        "label": "Graphic Studio",
        "description": "Posters, banners, ads and social formats.",
        "keywords": ("poster", "banner", "ad", "social", "flyer", "cover"),
        "categories": ("image_generation", "image_generation_editing", "ocr"),
        "models": ("z-image-turbo", "flux2-klein-4b", "ppocrv6"),
        "local_model_ids": (),
        "tools": ("upscale", "background_removal", "ocr"),
        "export": ("1:1", "4:5", "16:9", "A4", "A3", "PNG", "PDF"),
    },
    {
        "id": "architecture",
        "label": "Architecture Studio",
        "description": "Interiors, exteriors, gardens and material studies.",
        "keywords": ("interior", "exterior", "architecture", "building", "garden",
                     "room", "house"),
        "categories": ("image_generation", "image_generation_editing"),
        "models": ("z-image-turbo", "flux2-klein-4b", "sdxl-base"),
        "local_model_ids": (),
        "tools": ("inpaint", "outpaint", "upscale"),
        "export": ("4:3", "16:9", "A3", "PNG", "PDF"),
    },
    {
        "id": "uiux",
        "label": "UI/UX Studio",
        "description": "Dashboards, web pages, app screens and empty states.",
        "keywords": ("ui", "ux", "dashboard", "app", "web", "wireframe", "screen"),
        "categories": ("image_generation", "vision_language"),
        "models": ("z-image-turbo", "flux2-klein-4b", "qwen3-vl-4b"),
        "local_model_ids": (),
        "tools": ("upscale", "ocr"),
        "export": ("16:9", "9:16", "1:1", "PNG"),
    },
    {
        "id": "gameart",
        "label": "Game Art Studio",
        "description": "Characters, props, textures and pixel art.",
        "keywords": ("game", "character", "asset", "texture", "pixel", "sprite",
                     "concept"),
        "categories": ("image_generation", "segmentation"),
        "models": ("sdxl-base", "sd15", "sam2"),
        "local_model_ids": ("DreamShaper_8", "AnimagineXL_3.1"),
        "tools": ("upscale", "background_removal", "segmentation"),
        "export": ("1:1", "2:3", "PNG"),
    },
    {
        "id": "3d",
        "label": "3D Studio",
        "description": "Image-to-3D, depth and segmentation helpers.",
        "keywords": ("3d", "mesh", "depth", "sculpt", "model"),
        "categories": ("segmentation", "image_generation_editing"),
        "models": ("sam2", "flux2-klein-4b"),
        "local_model_ids": (),
        "tools": ("segmentation", "depth"),
        "export": ("GLB", "OBJ", "PNG"),
        "warnings": ("No image-to-3D model is catalogued yet; only helper tools "
                     "are available."),
    },
    {
        "id": "general",
        "label": "General Studio",
        "description": "A safe starting point when the brief has no clear style.",
        "keywords": ("image", "design", "art", "creative"),
        "categories": ("image_generation", "image_generation_editing"),
        "models": ("z-image-turbo", "flux2-klein-4b", "sdxl-base"),
        "local_model_ids": (),
        "tools": ("upscale", "inpaint"),
        "export": ("1:1", "16:9", "PNG"),
    },
)


def _by_id(studio_id: str) -> dict[str, Any] | None:
    return next((s for s in STUDIOS if s["id"] == studio_id), None)


_RESTRICTIVE_LICENCE_HINTS = (
    "non-commercial", "research", "community license", "community licence",
    "bria", "gemma terms", "stability ai community", "check", "verify",
)


def licence_warning(row: dict[str, Any]) -> str | None:
    text = str(row.get("license") or "")
    lowered = text.lower()
    if not text:
        return f"{row.get('name') or row.get('model_id')}: licence is unknown"
    if any(hint in lowered for hint in _RESTRICTIVE_LICENCE_HINTS):
        return (f"{row.get('name') or row.get('model_id')}: check licence terms "
                f"before commercial use ({text})")
    return None


def list_studios(platform: str = "pc") -> list[dict[str, Any]]:
    rows = []
    for studio in STUDIOS:
        models = []
        for model_id in studio["models"]:
            row = catalogue.get_model(model_id, platform)
            if row is not None:
                models.append(row)
        licence_warnings = [
            warning for warning in (licence_warning(row) for row in models)
            if warning
        ]
        rows.append({
            **{k: v for k, v in studio.items() if k != "models"},
            "model_ids": list(studio["models"]),
            "models": models,
            "licence_warnings": licence_warnings,
            "platform": platform,
            "validated": False,
        })
    return rows


def _score(brief: str, studio: dict[str, Any]) -> tuple[int, list[str]]:
    text = brief.lower()
    score = 0
    hits: list[str] = []
    for keyword in studio["keywords"]:
        if keyword in text:
            score += 2
            hits.append(keyword)
    for field in ("label", "description"):
        for word in str(studio.get(field, "")).lower().split():
            if len(word) > 3 and word in text:
                score += 1
    return score, hits


def recommend(
    brief: str,
    platform: str = "pc",
    profile: dict[str, Any] | None = None,
    limit: int = 3,
) -> dict[str, Any]:
    text = (brief or "").strip()
    if not text:
        raise ValueError("brief must not be empty")
    scored = []
    for studio in STUDIOS:
        score, hits = _score(text, studio)
        if score:
            scored.append((score, studio, hits))
    scored.sort(key=lambda item: item[0], reverse=True)
    if not scored:
        general = _by_id("general") or STUDIOS[0]
        scored = [(0, general, [])]
    selected = scored[:max(1, limit)]

    model_rows: dict[str, dict[str, Any]] = {}
    warnings: list[str] = []
    for _score_value, studio, _hits in selected:
        for model_id in studio["models"]:
            row = catalogue.get_model(model_id, platform)
            if row is None:
                warnings.append(f"{model_id} is not in the {platform} catalogue")
                continue
            licence = licence_warning(row)
            if licence:
                warnings.append(licence)
            if profile is not None:
                result = evaluate_compatibility(row, profile)
                row = {**row, "compatibility": result}
            else:
                row = {**row, "compatibility": {"status": UNCHECKED,
                                                 "validated": False}}
            model_rows[model_id] = row

    models = sorted(model_rows.values(),
                    key=lambda r: (r.get("tier", "C"), r.get("name", "")))
    if profile is not None:
        safe = [m for m in models if m["compatibility"]["status"] == "SAFE"]
        unsafe = [m["model_id"] for m in models if m not in safe]
        if unsafe:
            warnings.append("not recommended on this device: " + ", ".join(unsafe))
    else:
        safe = []
        warnings.append("device compatibility was not evaluated; pass a device "
                        "profile before treating these as compatible")

    return {
        "brief": text,
        "platform": platform,
        "studios": [
            {"id": studio["id"], "label": studio["label"], "score": score,
             "matched_keywords": hits}
            for score, studio, hits in selected
        ],
        "models": models,
        "compatible_model_ids": [m["model_id"] for m in safe],
        "warnings": warnings,
        "validated": False,
    }


def studio_detail(studio_id: str, platform: str = "pc") -> dict[str, Any] | None:
    studio = _by_id(studio_id)
    if studio is None:
        return None
    row = next((s for s in list_studios(platform) if s["id"] == studio_id), None)
    return row
