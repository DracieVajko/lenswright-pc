# Creative Studios

Studios are curated intent bundles: a small set of catalogue models, tools and
export formats per visual domain. They are metadata, not installed pipelines.

## What exists

`pc/unified/studios.py` defines:

| Studio | Catalogue candidates |
|---|---|
| Anime | SDXL, SD 1.5, FLUX.2 Klein |
| Realism | Z-Image Turbo, FLUX.2 Klein, SDXL |
| Brand | FLUX.2 Klein, Z-Image Turbo, Qwen3-VL 8B |
| Graphic | Z-Image Turbo, FLUX.2 Klein, PP-OCRv6 |
| Architecture | Z-Image Turbo, FLUX.2 Klein, SDXL |
| UI/UX | Z-Image Turbo, FLUX.2 Klein, Qwen3-VL 4B |
| Game Art | SDXL, SD 1.5, SAM 2 |
| 3D | SAM 2, FLUX.2 Klein (helpers only) |
| General | Z-Image Turbo, FLUX.2 Klein, SDXL |

Local image profiles from `pc/models.json` are listed separately as
`local_model_ids` because they are not in the curated catalogue yet. They are
not claimed to be compatible.

## Recommendation

`POST /v1/studios/recommend` takes a natural-language brief. Scoring is
deterministic keyword matching, not an LLM:

1. Match studio keywords and description words.
2. Resolve catalogue records for the platform.
3. Evaluate each model against the current device profile.
4. Return only `SAFE` models in `compatible_model_ids`.
5. Add licence warnings and a warning when compatibility was not evaluated.

Without a device profile every model is `UNCHECKED`, never "compatible".
`UNSAFE_MEMORY`, `UNSUPPORTED_BACKEND`, `TOO_SMALL_OR_INEFFICIENT` and
`UNKNOWN_REQUIREMENTS` never enter the compatible list.

## Limits

- No prompt templates, LoRA bundles or sampler presets yet.
- No studio-specific UI beyond the recommendation panel in the Models tab.
- No image-to-3D model is catalogued.
- The 3D studio exposes helper tools only and says so.

## Tests

```powershell
cd pc
python -m pytest -q tests/test_studios.py
```

Evidence: 6 tests pass (2026-12-02), including a low-memory profile that
produces no compatible models.
