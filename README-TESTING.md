# Testing guide

The project follows one tiered UI-testing strategy across the WebUI (web),
the native desktop app (egui) and the Android app (separate repository).

## Tiers

| Tier | When | What runs | Target time |
|---|---|---|---|
| **Smoke** | Every PR | WebUI: all tabs open, no JS errors, theme toggle, form guards, WCAG 2.2 AA (axe). Android: app launch + login. | < 5 min |
| **Regression** | Merge to main | Full WebUI suite + visual regression; Android core flows on emulators. | < 30 min |
| **Release candidate** | Pre-release | Full matrix on real devices (BrowserStack), beta OS versions, manual screen-reader pass. | < 60 min |

## WebUI tests (Playwright + axe)

Location: `pc/tests/web/`

```bash
cd pc
pip install -r requirements-test.txt
python -m playwright install chromium

pytest -m ui          # smoke + accessibility (fast)
pytest -m ui_visual   # screenshot regression
```

The default `pytest` run excludes both markers, so the normal suite stays
browser-free.

- `selectors.py` is the single source of truth for element ids; port the same
  names to other platforms instead of using CSS paths.
- `test_language.py` runs the page in Slovak with invented data (`demo.py`) and
  fails on every text that has no translation. `tests/test_webui_translation.py`
  does the same for the source, without a browser.
- `test_layout.py`: keyboard, 200 % zoom, largest text, widths 320 to 1920, less
  motion, and axe on pages with content.
- `test_a11y.py` requires **zero** axe violations with the WCAG 2.2 AA tags in
  light and dark themes. Automated tools catch roughly a third of WCAG issues -
  a manual screen-reader pass is still required before release.
- `test_visual.py` compares screenshots against `baselines/` (committed) at
  375/768/1280/1920 px in both themes. Volatile panels (console, recent
  outputs, toasts) are hidden and animations disabled so captures are
  deterministic. After an intentional UI change, regenerate and review the
  diff before committing:

  ```bash
  UPDATE_BASELINES=1 pytest -m ui_visual
  ```

## Desktop (egui)

The native app has no automated UI harness yet; it is covered by Rust unit
tests (`cargo test -p lw-gui`) and a manual launch check. Any new interaction
should get a unit test at the state level.

## Android (separate repo)

Espresso for in-app flows, UIAutomator for system dialogs, TalkBack for
accessibility. See the Android repository's testing docs.

## CI

`.github/workflows/ui-tests.yml`: smoke + a11y on every PR touching the
WebUI. Visual regression runs locally only: the baselines are rendered on the
developer machine (Windows), and pixel comparison across a different OS
(Ubuntu CI) fails on font antialiasing alone. Regenerate them with
`UPDATE_BASELINES=1 pytest -m ui_visual` when the UI intentionally changes.

## Device matrix (analytics-driven)

| Platform | Minimum coverage |
|---|---|
| Web desktop | Chrome, Firefox, Safari/WebKit (latest) |
| Web mobile | iPhone 15 (Safari), Pixel 8 (Chrome) |
| Android | Pixel 8 (API 34), Galaxy S24 (API 35) - see Android repo |

Update the matrix when analytics show a new device above 5% share.
