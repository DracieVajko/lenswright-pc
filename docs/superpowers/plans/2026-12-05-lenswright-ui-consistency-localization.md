# Lenswright UI Consistency, Localization and Endpoint Profiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the PC WebUI and Android UI share one visual grammar: consistent type, spacing, control sizes, aligned grids, scrollable console placement, outputs below the active tool content, more UI languages, and configurable endpoint profiles.

**Status:** planned only. No product code has been changed for this phase.

**Related voice plan:** voice copying, reference-voice cloning, emotion presets and
default/random voices are planned separately in
[`2026-12-05-lenswright-voice-copy-tts.md`](2026-12-05-lenswright-voice-copy-tts.md).

**Architecture:** Introduce shared design tokens and form primitives first, then move layout structure to those primitives. PC tokens live in `pc/webui_unified.html` CSS; Android tokens live in `res/values/dimens.xml`, `styles.xml` and theme attributes. Localization uses one keyed string catalogue per platform, with English as the source of truth. Endpoint profiles are a small persisted model shared by WebUI Settings and Android Settings, then consumed by the existing local/remote/auto call paths.

**Tech Stack:** HTML/CSS/vanilla JS; Kotlin/XML layouts/Material Components; JSON string catalogues; existing Ktor/FastAPI clients; Playwright screenshots; Android lint/unit tests.

**Spec:** `docs/superpowers/specs/2026-12-04-lenswright-transcription-catalogue-design.md` plus the addendum in `docs/archive/lenswright-ui-audit.md`.

## Global Constraints

- **Plan only:** do not modify product code until this plan is approved.
- **Preview policy:** never approve PC/Android layout from the OpenCode side-panel
  preview. Use a full-screen browser tab/window at the exact target viewport, or
  an emulator/device at the exact screen resolution. Side-panel previews are
  rough-structure only and must be labelled non-authoritative.
- Preserve current behavior and API contracts; this phase is visual/configuration work, not an engine rewrite.
- Base English strings stay in English. Translations may be machine-assisted drafts, but must be labelled `draft` until a native review exists.
- No fabricated UI/accessibility/performance scores. Screenshot evidence is limited to the viewports actually captured.
- No Android device is currently attached. Android layout changes may be built and linted, but on-device rendering must not be claimed as validated.
- Use existing dependencies. Do not add a web framework, CSS framework, i18n runtime or state library for this.
- Keep console and output data local; endpoint profiles must never log tokens or write them into exports.
- Do not commit or push without explicit authorization.

## Review Focus

- Console remains usable at short and tall viewport heights; it must not push outputs into an unrelated column. Test at 1280×720, 1440×900 and 390×844.
- Form labels and controls stay aligned when a field wraps, validation text appears or a select is empty. Test every tab's first two rows at each viewport.
- Locale switching persists across reload and keeps user data/model selections intact. Test missing-key fallback to English.
- Endpoint profile switching keeps Local/Remote/Auto behavior and never shows a token in the UI or console. Test blank, invalid and duplicate profiles.
- Android text is actually in `strings.xml` and not hardcoded in layouts/Activities. Test via lint missing-translation gate and a resource-key scan.

---

### Task 10: UI inventory, tokens and component contract

**Files:**
- Modify: `pc/webui_unified.html` (CSS token block and shared classes)
- Create: `android/app/src/main/res/values/dimens.xml`
- Create: `android/app/src/main/res/values/styles.xml`
- Modify: `android/app/src/main/res/values/themes.xml`
- Create: `docs/UI-DESIGN-SYSTEM.md`
- Test: `pc/tests/test_webui_ui_contract.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/UiContractTest.kt`

**Interfaces:**
- Produces PC tokens: `--font-ui`, `--font-mono`, `--space-1..6`, `--control-h`, `--button-h`, `--radius-control`, `--grid-gap`, `--label-size`, `--body-size`, `--title-size`.
- Produces Android dimens: `space_4/8/12/16/24/32`, `control_height_48`, `button_height_44`, `label_text_11`, `body_text_14`, `title_text_20`, `console_height_240`.
- Produces shared component names: `form-grid`, `field`, `field-label`, `field-help`, `control`, `button-primary`, `button-secondary`, `checkbox-row`, `panel`, `console-panel`, `outputs-panel`.

- [ ] **Step 1: Write failing contract tests**

```python
def test_webui_has_design_tokens():
    html = Path("pc/webui_unified.html").read_text(encoding="utf-8")
    for token in ("--font-ui", "--space-1", "--control-h", "--grid-gap",
                  "form-grid", "field-label", "console-panel"):
        assert token in html
```

```kotlin
@Test fun `android dimens define shared controls`() {
    val dims = File("src/main/res/values/dimens.xml").readText()
    for (key in listOf("space_8", "control_height_48", "button_height_44", "console_height_240")) {
        assertTrue(key in dims)
    }
}
```

- [ ] **Step 2: Run tests and confirm they fail**

Run:
`python -m pytest pc/tests/test_webui_ui_contract.py -q`
`./gradlew :app:testDebugUnitTest --tests '*UiContractTest' --no-daemon` from `android/`

Expected: FAIL on missing tokens/resources.

- [ ] **Step 3: Add tokens and component documentation**

Add the CSS tokens to the existing `:root` block. Add `dimens.xml` and base widget styles in `styles.xml`; make the theme set `android:fontFamily` for body controls and `fontFamily` for monospace console/file text. Document control heights, spacing, type scale, grid breakpoints and console/output placement in `docs/UI-DESIGN-SYSTEM.md`.

- [ ] **Step 4: Run tests**

Run the two commands from Step 2.
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report files.

---

### Task 11: PC WebUI shell — console and outputs placement

**Files:**
- Modify: `pc/webui_unified.html` (main grid, `console-panel`, `recentPanel`, output section)
- Test: `pc/tests/test_webui_layout_contract.py`
- Visual check: full-screen browser at 1280×720, 1440×900, 1920×1080 and 390×844; side-panel previews are non-authoritative

**Interfaces:**
- Consumes Task 10 tokens.
- Produces layout IDs/classes: `app-shell`, `main-content`, `side-rail`, `console-panel`, `outputs-panel`.
- Console is a sticky/full-height side rail on wide screens and a collapsible bottom panel below 1100 px; outputs live in `main-content` below the active tool form, never inside `side-rail`.

- [ ] **Step 1: Write failing layout test**

```python
def test_outputs_are_not_inside_console_rail():
    html = Path("pc/webui_unified.html").read_text(encoding="utf-8")
    assert 'id="outputs-panel"' in html
    assert html.index('id="outputs-panel"') < html.index('class="side-rail"')
    assert 'id="console-panel"' in html
```

- [ ] **Step 2: Run test and confirm failure**

Run: `python -m pytest pc/tests/test_webui_layout_contract.py -q`
Expected: FAIL.

- [ ] **Step 3: Restructure the shell**

Move `recentPanel`/gallery into `main-content` below the active tab forms. Keep console in `side-rail`, with `height: calc(100vh - header)` and a minimum useful height (target 480 px desktop; 240 px compact). On narrow screens, make console a `<details>`/collapsible bottom panel with `max-height: 50vh` and its own scroll. Keep `appendConsole` behavior unchanged.

- [ ] **Step 4: Capture and review screenshots**

Use a full-screen browser window/tab at 1280×720, 1440×900, 1920×1080 and
390×844. Do not use the OpenCode side panel as evidence. Verify:
- console does not overlap content,
- outputs start below the tool form,
- no horizontal scroll,
- focus order remains logical.

- [ ] **Step 5: Run layout test**

Run: `python -m pytest pc/tests/test_webui_layout_contract.py -q`
Expected: PASS. Attach screenshot paths to the report.

- [ ] **Step 6: Leave uncommitted**

Do not commit.

---

### Task 12: PC form grid, control and typography normalization

**Files:**
- Modify: `pc/webui_unified.html`
- Test: `pc/tests/test_webui_form_contract.py`
- Visual check: all tabs in a full-screen browser at 1280×720, 1440×900 and 1920×1080

**Interfaces:**
- Consumes Task 10 tokens.
- Produces `form-grid` with explicit 2/3-column spans, `field` rows, `control` height, `button-primary/secondary`, `checkbox-row`.
- All controls inherit `font: inherit`; labels use `--label-size`; titles use `--title-size`; help/error text uses `--body-size`.

- [ ] **Step 1: Write failing form test**

```python
def test_webui_form_controls_use_shared_classes():
    html = Path("pc/webui_unified.html").read_text(encoding="utf-8")
    for token in ("form-grid", "field-label", "control", "checkbox-row",
                  "button-primary", "button-secondary"):
        assert token in html
```

- [ ] **Step 2: Run test and confirm failure**

Run: `python -m pytest pc/tests/test_webui_form_contract.py -q`
Expected: FAIL.

- [ ] **Step 3: Migrate forms**

Replace ad-hoc `.row` wrappers in Generate, Transcribe, Upscale, Caption, Edit/Inpaint, Tools, Models, Tasks and Settings with `form-grid`/`field`. Normalize:
- label-to-control gap,
- control height and padding,
- checkbox/switch row alignment,
- button widths and primary/secondary hierarchy,
- number/select/input alignment,
- centered action rows only where the action is a single primary CTA.

- [ ] **Step 4: Capture and review screenshots**

Use full-screen browser windows at the target viewports, not the OpenCode side
panel. Check every tab for ragged columns, clipped labels, inconsistent button
heights and un-centered single actions. Record any intentional exceptions in
`docs/UI-DESIGN-SYSTEM.md`.

- [ ] **Step 5: Run test**

Run: `python -m pytest pc/tests/test_webui_form_contract.py -q`
Expected: PASS.

- [ ] **Step 6: Leave uncommitted**

Do not commit.

---

### Task 13: Android layout, typography and console normalization

**Files:**
- Modify: `android/app/src/main/res/layout/activity_main.xml`
- Modify: `android/app/src/main/res/layout/dialog_*.xml`
- Modify: `android/app/src/main/res/values/styles.xml`, `themes.xml`, `dimens.xml`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt` only where layout construction is dynamic
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/UiLayoutContractTest.kt`

**Interfaces:**
- Consumes Task 10 dimens/styles.
- Produces consistent 8 dp spacing, 48 dp inputs, 44 dp buttons, 11 sp labels, 14 sp body, 20 sp section titles, 240 dp console height (expandable), monospace only for console/file names.
- All visible labels/buttons/titles come from `strings.xml`; no new hardcoded UI text.

- [ ] **Step 1: Write failing resource/layout test**

```kotlin
@Test fun `transcribe controls use shared dimens and labels`() {
    val layout = File("src/main/res/layout/activity_main.xml").readText()
    assertTrue(layout.contains("@dimen/space_8"))
    assertTrue(layout.contains("spinnerQuality"))
    assertTrue(layout.contains("consoleScroll"))
    assertTrue(layout.contains("@string/label_model"))
}
```

- [ ] **Step 2: Run test and confirm failure**

Run: `./gradlew :app:testDebugUnitTest --tests '*UiLayoutContractTest' --no-daemon`
Expected: FAIL on missing resources/keys.

- [ ] **Step 3: Normalize layouts**

Apply shared spacing/styles to Server, Generate, Transcribe, Upscale, Caption, Edit/Inpaint, Tools, Tasks, Outputs, Models and Settings. Use consistent label/control stacks, equal weights for paired fields, and centered primary actions. Increase the console to `@dimen/console_height_240` (with a larger expanded state if needed). Keep Outputs as its own tab; do not place it below the console.

Also fix initial scroll/focus: on the attached V2415, opening Transcribe starts scrolled past the first row (the Recording quality row is above the viewport until the user swipes up). Screens must open at the top unless they intentionally restore a saved position for the same job.

- [ ] **Step 4: Run lint and tests**

Run:
`./gradlew :app:testDebugUnitTest --tests '*UiLayoutContractTest' --no-daemon`
`./gradlew :app:lintDebug --no-daemon`
Expected: PASS, 0 lint errors.

- [ ] **Step 5: Leave uncommitted**

Do not commit. No on-device screenshot claim without a connected device. When a
device/emulator is available, capture at its real resolution/full screen, never
from the OpenCode side panel.

---

### Task 14: Localization infrastructure and language set

**Files:**
- Create: `pc/webui/i18n/en.json`, `sk.json`, `cs.json`, `de.json`, `pl.json`, `hu.json`, `uk.json`, `es.json`, `fr.json`, `it.json`
- Modify: `pc/webui_unified.html` (language selector, `data-i18n` attributes, loader)
- Modify: `android/app/src/main/res/values/strings.xml` and all existing `values-*` files
- Create: `android/app/src/main/res/values-pl/strings.xml`, `values-hu`, `values-uk`, `values-es`, `values-fr`, `values-it`
- Create: `docs/LOCALIZATION.md`
- Test: `pc/tests/test_webui_i18n.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/LocalizationContractTest.kt`

**Interfaces:**
- PC string key format: `tab.transcribe`, `btn.transcribe`, `label.model`, `hint.no_audio_model`, `console.title`, `endpoint.add`.
- Android key format: existing `snake_case` names; add missing keys rather than duplicating strings.
- Locale set: `en`, `sk`, `cs`, `de`, `pl`, `hu`, `uk`, `es`, `fr`, `it`. English is the fallback.
- Persisted selection: PC `localStorage["lenswright-ui-lang"]`; Android `AppCompatDelegate.setApplicationLocales`.

- [ ] **Step 1: Write failing localization tests**

```python
def test_all_webui_locales_have_same_keys():
    base = set(json.loads(Path("pc/webui/i18n/en.json").read_text()))
    for path in Path("pc/webui/i18n").glob("*.json"):
        assert set(json.loads(path.read_text())) == base, path
```

```kotlin
@Test fun `all android locales define the same keys`() {
    val base = keys(File("src/main/res/values/strings.xml"))
    for (dir in listOf("values-sk", "values-cs", "values-de", "values-pl",
                       "values-hu", "values-uk", "values-es", "values-fr", "values-it")) {
        assertEquals(base, keys(File("src/main/res/$dir/strings.xml")), dir)
    }
}
```

- [ ] **Step 2: Run tests and confirm failure**

Run:
`python -m pytest pc/tests/test_webui_i18n.py -q`
`./gradlew :app:testDebugUnitTest --tests '*LocalizationContractTest' --no-daemon`

Expected: FAIL on missing files/keys.

- [ ] **Step 3: Extract and translate**

Move every visible PC string to `data-i18n` keys. Replace Android hardcoded layout/Activity text with `@string/...`. Add the six new Android locales and the ten PC locale files. Mark new translations `draft` in `docs/LOCALIZATION.md` until native review; do not claim review.

- [ ] **Step 4: Add language switchers**

PC: selector in Settings and a compact selector in the header; switching re-renders static strings and persists across reload. Android: add the existing `spinnerLanguage` entries and apply via `AppCompatDelegate.setApplicationLocales`; update all screens without restarting the server.

- [ ] **Step 5: Run tests and lint**

Run the two commands from Step 2 plus:
`./gradlew :app:lintDebug --no-daemon` from `android/`
Expected: PASS; missing-translation lint errors must be zero.

- [ ] **Step 6: Leave uncommitted**

Do not commit.

---

### Task 15: Configurable endpoint profiles and styles

**Files:**
- Create: `pc/unified/endpoint_profiles.py`
- Modify: `pc/unified_server.py`, `pc/unified/media_routes.py`, `pc/webui_unified.html`
- Create: `android/app/src/main/java/eu/dracievajko/lenswright/EndpointProfile.kt`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/AppConfig.kt`, `MainActivity.kt`, `PcModelClient.kt`
- Test: `pc/tests/test_endpoint_profiles.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/EndpointProfileTest.kt`

**Interfaces:**
- PC/Android record: `EndpointProfile(id, name, baseUrl, authMode, tokenRef, timeoutSeconds, headers, isDefault, displayStyle)`.
- `authMode`: `none|bearer`; `tokenRef` is an environment-variable/keychain name, never the token value.
- `displayStyle`: `cards|list|compact` for the Settings endpoint UI.
- PC API: `GET/POST/PUT/DELETE /v1/endpoint-profiles`, `POST /v1/endpoint-profiles/{id}/test`.
- Android persists profiles in `AppConfig`; Local/Remote/Auto uses the selected/default profile.

- [ ] **Step 1: Write failing profile tests**

```python
def test_endpoint_profile_masks_token():
    profile = EndpointProfile(name="Home", base_url="http://host:8101",
                              auth_mode="bearer", token_ref="LENSWRIGHT_API_TOKEN")
    assert "token" not in profile.public_dict()
    assert profile.public_dict()["auth_mode"] == "bearer"
```

```kotlin
@Test fun `endpoint profile rejects header injection`() {
    val bad = EndpointProfile(name = "x", baseUrl = "http://host:8101",
        authMode = "bearer", tokenRef = "TOKEN",
        headers = mapOf("X-Test" to "ok\r\nInjected: yes"))
    assertFalse(bad.isValid())
}
```

- [ ] **Step 2: Run tests and confirm failure**

Run:
`python -m pytest pc/tests/test_endpoint_profiles.py -q`
`./gradlew :app:testDebugUnitTest --tests '*EndpointProfileTest' --no-daemon`

Expected: FAIL.

- [ ] **Step 3: Implement profile model and UI**

Add a Settings panel to manage profiles: name, URL, auth mode, token reference, timeout, headers, default toggle and display style. Add connection test with clear `200/401/403/timeout/DNS` results. Never display token values; log only profile name and redacted URL. Use the selected profile in PC/Android remote calls.

- [ ] **Step 4: Run tests**

Run the two commands from Step 2.
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit.

---

### Task 16: Documentation and verification

**Files:**
- Modify: `docs/UI-DESIGN-SYSTEM.md`
- Modify: `docs/LOCALIZATION.md`
- Modify: `docs/archive/lenswright-ui-audit.md`
- Modify: `README.md`, `pc/README.md`, `android/README.md`
- Modify: `docs/CHECKLIST.md`

**Interfaces:**
- Consumes Task 10–18 outputs.

- [ ] **Step 1: Run verification**

```bash
python -m pytest pc/tests -q
cd android && ./gradlew :app:testDebugUnitTest :app:assembleDebug :app:lintDebug --no-daemon
```

- [ ] **Step 2: Capture PC UI evidence**

Capture **full-screen** browser windows at 1280×720, 1440×900, 1920×1080 and
390×844 for Overview, Transcribe, Models and Settings. Do not use the OpenCode
side panel as layout evidence. Record paths and note only what the screenshots
show.

- [ ] **Step 3: Record Android evidence honestly**

Run unit tests/lint/build. Do not claim device rendering without a connected phone. If an emulator/device is attached later, add screenshots and a separate validation note.

- [ ] **Step 4: Update docs and checklist**

Document the final token table, locale status (`draft` vs reviewed), console breakpoints, outputs placement, endpoint profile schema and any intentional platform differences.

- [ ] **Step 5: Leave uncommitted**

Do not commit without explicit authorization.

---

## Decided by the user

- Model groups default to **collapsed/small**; a user click expands them.
- A new web server/server instance resets the UI to defaults (tab, layout,
  model expansion, transient selections).
- Console history and work-in-progress/job records remain available across a
  UI reload/reconnect; actual process-restart behavior must be honest
  (`interrupted` if a job cannot survive).

## Open decisions for the human partner

- Language set: proposed `en, sk, cs, de, pl, hu, uk, es, fr, it`. Should Russian be added, or is the first wave limited to these ten?
- Console behavior: sticky full-height right rail on desktop with collapsible bottom drawer on narrow screens, or a fixed bottom dock at all widths?
- Outputs placement: below the active tab form in the main column (recommended), or a separate Outputs tab only on PC as well?
- Endpoint profiles: per-profile headers and token references only, or also per-service overrides (ASR/image/LLM endpoints) in the first pass?

---

### Task 17: UI default state, collapsed model lists and restart persistence

**Files:**
- Modify: `pc/webui_unified.html` (`renderCatalog`, UI state helpers, console/job load)
- Modify: `pc/unified_server.py` or `pc/unified/media_routes.py` (`/health` instance identity; job history/console persistence)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt` (`expandedKinds`, tab/selection state)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/AppConfig.kt` (persisted UI generation)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ConsoleLogger.kt` and job/progress store as needed
- Test: `pc/tests/test_webui_state_contract.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/UiStateTest.kt`

**Interfaces:**
- `GET /health` exposes a stable-per-process `instance_id` (for example boot UUID) and `started_at`.
- PC UI state key: `lenswright-ui-state-v1` with `{instanceId, tab, modelSections: {}, panelSizes: {}, selectedModels: {}}`.
- On load, if the saved `instanceId` differs from `/health.instance_id`, reset tab, model-section expansion, panel sizes and transient selections to defaults. Never reset console entries or job records.
- Model groups are collapsed by default (`<details>` without `open`; Android `expandedKinds` empty). A click expands one group and is remembered only for the current server instance.
- Console history and job records are server-owned: reload/reconnect restores them. After an actual process restart, unfinished jobs are shown as `interrupted` unless a durable job store exists; never show a stale job as running.

- [ ] **Step 1: Write failing state tests**

```python
def test_model_groups_default_collapsed():
    html = Path("pc/webui_unified.html").read_text(encoding="utf-8")
    assert "det.open = true" not in html
    assert "modelSections" in html

def test_health_exposes_instance_id():
    from fastapi.testclient import TestClient
    import unified_server as us
    payload = TestClient(us.app).get("/health").json()
    assert payload.get("instance_id")
```

```kotlin
@Test fun `model sections start collapsed`() {
    assertTrue(MainActivity.defaultExpandedKinds().isEmpty())
}

@Test fun `instance change resets ui but keeps console and jobs`() {
    val state = UiState(instanceId = "old", tab = 3, expandedKinds = setOf("audio"))
    val reset = state.onInstance("new")
    assertEquals(0, reset.tab)
    assertTrue(reset.expandedKinds.isEmpty())
    assertTrue(reset.keepConsole)
    assertTrue(reset.keepJobs)
}
```

- [ ] **Step 2: Run tests and confirm failure**

Run:
`python -m pytest pc/tests/test_webui_state_contract.py -q`
`./gradlew :app:testDebugUnitTest --tests '*UiStateTest' --no-daemon`

Expected: FAIL.

- [ ] **Step 3: Implement default-collapsed model groups**

PC: remove `det.open = true`; keep expansion state in memory for the current instance. Android: start with an empty `expandedKinds`; do not restore open sections from preferences.

- [ ] **Step 4: Implement instance reset and persistent jobs/console**

Add `instance_id`/`started_at` to `/health`. Store UI layout in a versioned key; on load compare instance IDs and reset only layout/transient selections. Keep console/job data in the server-owned store (or a bounded persisted ring) and rehydrate after UI reload. For a process restart, mark non-durable jobs `interrupted` with the last known step.

- [ ] **Step 5: Run tests**

Run the two commands from Step 2.
Expected: PASS.

- [ ] **Step 6: Leave uncommitted**

Do not commit. No claim that in-flight jobs survive a process crash unless the durable store is implemented and tested.

---

### Task 18: Model catalogue presentation, naming, quant metadata and scroll stability

**Files:**
- Modify: `pc/unified/model_catalog.py`, `pc/download_models.py`, `pc/unified_server.py`, `pc/webui_unified.html`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ModelCatalog.kt`, `ApiServer.kt`, `MainActivity.kt`
- Test: `pc/tests/test_model_presentation.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ModelPresentationTest.kt`

**Interfaces:**
- Every installable model exposes: `display_name`, `family`, `repo`, `format` (`single_file|diffusers|snapshot|url`), `quant` (`FP16|FP8|Q4_K_M|Q8_0|INT8|CT2-int8|unknown`), `size_mb`, `engine`, `installed`, `download_state`.
- `display_name` is model-first: `DreamShaper 8`, `SDXL Turbo`, `Whisper Large v3 Turbo`; `repo`/source is secondary text, never the title.
- `quant` and `format` render as small muted metadata near size, not as part of the title.
- Audio group label becomes `Transcription`; each row uses its own engine (`faster-whisper`, `cohere`, `granite-speech`, `parakeet`, `nemotron`, etc.), not a group-wide `nemotron-asr`.
- The Models tab owns install/uninstall/cancel/source actions only. Creative Studio recommendations move to their own studio section/tab; no prompt box at the top of Models.
- Lists are collapsed by default and update rows in place; no full `innerHTML` rebuild during polling. Preserve `<details>`, scroll position and focus.

- [ ] **Step 1: Write failing model-presentation tests**

```python
def test_model_catalog_has_model_first_names_and_quant():
    rows = {r["id"]: r for r in catalog_all_tasks()}
    assert rows["DreamShaper_8"]["display_name"] == "DreamShaper 8"
    assert rows["DreamShaper_8"]["repo"] == "Lykon/dreamshaper-8"
    assert rows["DreamShaper_8"]["format"] == "diffusers"
    assert rows["turbo"]["quant"] in ("unknown", "FP16")
    assert rows["cohere-transcribe"]["engine"] != "nemotron-asr"
```

```kotlin
@Test fun `model rows expose display name and quant`() {
    val row = ModelCatalog.presentation("whisper-large-v3-turbo")
    assertEquals("Whisper Large v3 Turbo", row.displayName)
    assertEquals("FP16", row.quant)
    assertTrue(row.format == "single_file")
}
```

- [ ] **Step 2: Run tests and confirm failure**

Run:
`python -m pytest pc/tests/test_model_presentation.py -q`
`./gradlew :app:testDebugUnitTest --tests '*ModelPresentationTest' --no-daemon`

Expected: FAIL.

- [ ] **Step 3: Add metadata and rename groups**

Add explicit `display_name`, `family`, `format`, `quant` to the task catalogues. Keep `repo`/source as secondary metadata. Rename the audio group to `Transcription`; fix per-task engines. Do not derive display names from notes or repo strings.

- [ ] **Step 4: Fix Models UI**

Remove the Creative Studio prompt from the Models tab. Render rows as:

```text
DreamShaper 8                         FP16 · 2.0 GB · not installed
Lykon/dreamshaper-8 · diffusers         [Install]
```

Quant/format are muted 10–11 px text near size. Install/Stop/Uninstall/Source are the only row actions. Preserve collapsed groups and scroll/focus on poll; update only the changed row.

- [ ] **Step 5: Add the single-file policy**

Add `format` to each model record. Use single-file `.safetensors` only when the installed loader supports all required components (for example SD1.5/SDXL where `from_single_file` is verified). Keep diffusers/snapshot format when a single file would omit the text encoder, VAE, tokenizer or config. Never claim single-file is universally smaller or better.

- [ ] **Step 6: Run tests and UI checks**

Run the two commands from Step 2. Capture PC Models tab screenshots in a
full-screen browser at 1280×720, 1440×900 and 1920×1080; verify:
- model names are first,
- quant is muted and near size,
- no prompt box on Models,
- Install/Uninstall actions are consistent,
- scroll and open groups survive a refresh/poll.

- [ ] **Step 7: Leave uncommitted**

Do not commit. No Android device claim without a device/emulator.
