# Local AI Model Catalogue

Two platform-specific catalogues: PC and Android. Each is supplied as Markdown, CSV, JSON and YAML.

## Files
- `pc_catalogue.md/.csv/.json/.yaml`
- `android_catalogue.md/.csv/.json/.yaml`
- `additions.json` — overlay of records added after the snapshot. The snapshot
  files stay frozen; the overlay is merged at load time, so a refresh never
  rewrites the original snapshot. Each record carries its own `verified_date`.
- `aliases.json` — maps product packaging ids (e.g. `DreamShaper_8`) to a curated
  record and states the relation (`exact`, `finetune`, `variant`, `packaging`).
  A link is not an equality claim; it lets installed models show the licence,
  source and verification state of their base record.

## Data conventions
- `tier` is a practical recommendation, not a universal leaderboard.
- File sizes and RAM/VRAM figures may be estimates. Read each record's `download_note`, `verified` and `source`.
- Null/unknown values should not be interpreted as zero.
- Runtime compatibility is distinct from model existence.
- Android `total_ram_class` is total phone RAM; `free_ram_target_gb` is the desired memory available to inference.
- Licenses can differ between model code, base weights, fine-tunes, adapters and quantizations. Review exact terms before commercial use.

## Snapshot
2026-12-02 for the platform catalogues; `additions.json` was last refreshed 2026-12-06
and carries a per-record `verified_date`. Refresh model cards and repository releases
before downloading, because model versions, links, license terms and runtimes can change.
