# Shared UI standard (all apps)

One look and one set of languages in every app. Each repo copies this file to `docs/UI-STANDARD.md`.

## Font family

- Web / Tauri: `system-ui, "Segoe UI Variable Text", "Segoe UI", -apple-system, BlinkMacSystemFont, "Helvetica Neue", Ubuntu, Cantarell, "Noto Sans", Arial, sans-serif`
- Monospace (code, paths, numbers in tables): `ui-monospace, "Cascadia Mono", "SF Mono", Menlo, Consolas, "DejaVu Sans Mono", monospace`
- egui: the system UI font where the app already loads one (Segoe UI / SF / Noto), otherwise egui's default proportional font. Monospace for code and paths.

## Font sizes (logical px / pt)

| Token | Size | Use |
|---|---|---|
| `xs` | 12 | captions, badges, hints under fields |
| `sm` | 14 | secondary text, table cells, labels |
| `md` | 16 | body text, inputs, buttons (default) |
| `lg` | 20 | section headings |
| `xl` | 24 | page titles |

No other sizes. Line height 1.4 for body text, 1.25 for headings. Weights: 400 normal, 600 headings and buttons.

Web: CSS variables `--fs-xs … --fs-xl` in rem (base 16 px). egui: constants in one `theme`/`typography` module, used everywhere instead of literal `.size(13.0)`.

## Languages

Same set in every app: **en, sk, cs, de, pl, hu, uk, es, fr, it** (English is the base and fallback).

- The language follows the system language on first start; the user can change it in Settings.
- One language at a time: no mixed text on a screen. A test fails when a UI text has no translation in any of the 10 languages.
- Language names in the picker are shown in their own language (Slovenčina, Deutsch …).

## Copy and paste

- Every text a user may need (errors, paths, results, IDs) can be selected and copied.
- Every text field supports Ctrl/Cmd+C, V, X, A and a right-click Paste/Copy/Cut menu (Paste only on hidden key fields).
- Key fields have Show/Hide. Saved secrets are never sent back to the UI.
