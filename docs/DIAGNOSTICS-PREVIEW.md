# Diagnostic export preview

`GET /v1/diagnostics/preview?consent=false` shows what a future consented
upload would contain. Nothing is uploaded, and `upload_enabled` is always
`false`.

## Included

- Platform, OS release, architecture and logical cores.
- Total/available RAM.
- GPU vendor, name and VRAM figures (no driver string).
- Free disk space (no paths).
- Runtime ids, installed/support level and `validated`.
- Doctor statuses, counts and evidence text.

## Excluded

- Prompts and negative prompts.
- Input/output images and masks.
- Model weights.
- Absolute paths, home directory, hostname and user names.
- Driver versions and device serials.

Evidence strings are redacted by replacing the home directory and hostname.
The response includes a `preview_json` string for review and an `excluded` list
so the omission is explicit.

## Limits

- No compatibility database or upload endpoint exists yet.
- No consent record is stored; `consent=true` only labels the preview.
- Android has no diagnostics preview endpoint yet.

## Test

```powershell
cd pc
python -m pytest -q tests/test_diagnostics.py
```

Evidence: 3 tests pass (2026-12-03), including a profile whose storage path is
removed from the preview.
