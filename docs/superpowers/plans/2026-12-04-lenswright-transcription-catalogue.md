# Lenswright Transcription, Recording Options and Catalogue Expansion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver matching PC and Android transcription UX with transcript/subtitle outputs, safe source deletion, recording quality, full console logging, determinate progress, installed-only model pickers in local/remote/auto modes, and the verified catalogue/model additions.

**Architecture:** Extend the existing FastAPI transcription route and WebUI first, then add shared Kotlin helpers used by both `MainActivity` and `ApiServer`. Catalogue additions stay a separate overlay over the byte-identical Playwright snapshot; installable downloads stay owned by the existing PC/Android model catalogues. All job progress reuses PC `_job_update`/`/v1/jobs`; Android local jobs add an in-app bus, remote jobs poll PC.

**Tech Stack:** Python 3.14, FastAPI, pytest; Kotlin, Ktor, JUnit, Gradle; JSON catalogue overlays; MediaRecorder/AAC presets; whisper.cpp and faster-whisper.

**Spec:** `docs/superpowers/specs/2026-12-04-lenswright-transcription-catalogue-design.md`

## Global Constraints

- Evidence states are `DETECTED`, `API_AVAILABLE`, `RUNTIME_INSTALLED`, `INITIALIZED`, `EXECUTED`, `VALIDATED`; only `VALIDATED` means confirmed support. Never promote a record without executed evidence.
- No weights in the repo or APK. Keep runtimes and model weights optional; Core starts without Torch/Diffusers/Transformers.
- Never fabricate benchmarks, RAM/VRAM figures or hardware-support claims. Self-reported model-card results stay labelled self-reported.
- Source deletion happens only after at least one non-empty output artifact is stored; never on error, cancel, 409 or 500.
- `both` means `.txt` transcript + `.srt` subtitles; `.md`, `.vtt`, `.json`, `verbose_json` are separate choices.
- Catalogue snapshot files in `data/catalogue/` stay byte-identical to `C:\Users\DracieVajko\Downloads\playwright documents\local_ai_model_catalogue\`.
- Preserve existing public APIs and features; add fields alongside existing ones rather than replacing them.
- No Android device is attached. Do not claim on-device validation, thermal behaviour, Vulkan support or download completion.
- Do not commit, push or deploy without explicit authorization. Leave changes uncommitted and report them.

## Review Focus

- Single-file WebUI upload has no original path; it must never attempt source deletion. Test: `test_single_file_upload_never_deletes` in Task 1.
- A failed/cancelled job must not delete the source even when the toggle is on. Test: `test_no_delete_on_failure_or_cancel` in Task 1.
- No installed model must produce a disabled action and empty-state message, not a crash or invalid model. Test: `test_empty_picker_disables_action` in Task 5.
- Remote/auto mode must resolve installed models from the PC, not from local `downloader` state. Test: `test_remote_picker_uses_pc_installed_flag` in Task 5.
- `both` must write and report both artifacts before deletion is allowed. Test: `test_both_outputs_before_delete` in Task 1 and `test_both_resolver` in Task 6.

---

### Task 1: PC transcription contract — outputs, delete guard, progress

**Files:**
- Modify: `pc/unified/media_routes.py` (transcription endpoint near lines 1338–1664; job helpers near 901–957)
- Test: `pc/tests/test_transcription_contract.py`

**Interfaces:**
- Consumes: `_job_start(rid, kind, total, message)`, `_job_update(rid, done, total, message)`, `_job_finish(rid, state, error)`, `_store_output(kind, ext, bytes, rid)`.
- Produces: `transcriptions()` accepts `output_format: str = Form("txt")` and `delete_source: bool = Form(False)` in addition to existing fields; response keys `outputs`, `deleted_source`, `delete_requested`, `warnings`.
- Produces: helpers `_resolve_output_format(response_format: str, output_format: str) -> str`, `_delete_source_if_allowed(path: Path | None, delete_requested: bool, outputs: list[dict], job_state: str) -> bool`.

- [ ] **Step 1: Write failing tests**

```python
def test_resolve_output_format_prefers_response_format_for_openai_clients():
    assert _resolve_output_format("srt", "txt") == "srt"

def test_both_outputs_before_delete(tmp_path):
    outputs = [{"path": "a.txt", "size": 10}, {"path": "a.srt", "size": 20}]
    assert _delete_source_if_allowed(tmp_path / "a.mp3", True, outputs, "done") is True

def test_single_file_upload_never_deletes(tmp_path):
    assert _delete_source_if_allowed(None, True, [{"path": "a.txt", "size": 1}], "done") is False

def test_no_delete_on_failure_or_cancel(tmp_path):
    src = tmp_path / "a.mp3"; src.write_bytes(b"x")
    assert _delete_source_if_allowed(src, True, [{"path": "a.txt", "size": 1}], "error") is False
    assert src.exists()
```

- [ ] **Step 2: Run failing test**

Run: `python -m pytest pc/tests/test_transcription_contract.py -q`
Expected: FAIL because helpers do not exist.

- [ ] **Step 3: Implement helpers and endpoint fields**

Add the two helpers. In `transcriptions()`, parse the new fields, call `_resolve_output_format`, pass every emitted artifact through `_store_output`, and call `_delete_source_if_allowed` only in the success path with `path=None` for uploaded bytes. Emit progress with `_job_update(rid, done=..., total=..., message=...)` at chunk boundaries. Keep `response_format` compatibility and existing `format_transcription` branches.

- [ ] **Step 4: Run tests**

Run: `python -m pytest pc/tests/test_transcription_contract.py -q`
Expected: PASS with 4 tests.

- [ ] **Step 5: Leave uncommitted**

Do not run `git add` or `git commit`. Report the modified files.

---

### Task 2: PC WebUI — transcribe form, folder batch panel, console

**Files:**
- Modify: `pc/webui_unified.html` (form `formTr` near 482–526; tasks panel near 631–649; script `generateTr()` near 1519–1571)
- Test: `pc/tests/test_webui_contract.py`

**Interfaces:**
- Consumes: Task 1 endpoint fields `output_format`, `delete_source`, response `outputs`, `deleted_source`.
- Produces: element IDs `trOutput`, `trDelete`, `batchFolder`, `batchRun`, `batchProgress`, `webConsole`, `webConsoleClear`; JS functions `appendConsole(level, action, message)`, `startBatch()`, `cancelBatch()`.

- [ ] **Step 1: Write failing structural test**

```python
def test_webui_exposes_new_contract():
    html = Path("pc/webui_unified.html").read_text(encoding="utf-8")
    for token in ("trOutput", "trDelete", "batchFolder", "batchRun", "webConsole",
                  "appendConsole(", "output_format", "delete_source"):
        assert token in html
```

- [ ] **Step 2: Run failing test**

Run: `python -m pytest pc/tests/test_webui_contract.py -q`
Expected: FAIL on first missing token.

- [ ] **Step 3: Implement form and JS**

Replace `trformat` with `trOutput` offering `both`, `txt`, `md`, `srt`, `vtt`, `json`, `verbose_json`. Add disabled `trDelete` with hint “Applies to folder jobs”. Add a batch panel defaulting to `C:/Users/DracieVajko/Music/Recordings` with run/cancel and a determinate bar. Add a scrollable `<pre id="webConsole">` plus Clear button; `appendConsole()` writes `[HH:MM:SS LEVEL action] message`, caps 500 lines and auto-scrolls. Call it for every button, setting change, request, response, success and error.

- [ ] **Step 4: Run test**

Run: `python -m pytest pc/tests/test_webui_contract.py -q`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified file.

---

### Task 3: PC batch runner — configurable root, progress, delete-after-outputs

**Files:**
- Modify: `pc/scripts/transcribe_recordings.py`
- Test: `pc/tests/test_transcribe_recordings_cli.py`

**Interfaces:**
- Consumes: existing `write_recording(model_box, path, gain_db)` and `ti.write_outputs`.
- Produces: `main(argv: list[str] | None = None, progress: Callable[[dict], None] | None = None) -> list[dict]`; CLI flags `--root PATH`, `--delete-after`, `--progress-json PATH`.

- [ ] **Step 1: Write failing test with a temp folder**

```python
def test_batch_discovers_only_media_and_emits_progress(tmp_path, monkeypatch):
    (tmp_path / "a.mp4").write_bytes(b"x")
    (tmp_path / "notes.txt").write_text("n")
    events = []
    main(["--root", str(tmp_path), "--progress-json", str(tmp_path / "p.jsonl")],
         progress=events.append)
    assert any(e.get("file", "").endswith("a.mp4") for e in events)
    assert all("notes.txt" not in e.get("file", "") for e in events)
```

- [ ] **Step 2: Run failing test**

Run: `python -m pytest pc/tests/test_transcribe_recordings_cli.py -q`
Expected: FAIL because `main()` has no `argv`/`progress` parameters.

- [ ] **Step 3: Implement CLI wrapper**

Replace module-level `ROOT` use inside `main()` with a parsed root. Emit progress events `{file, step, index, total, percent, state, message}` to `progress` and to the JSONL path. After `write_recording()` returns `status in {"done", "done-needs-review"}` and all four artifact paths exist, delete the source only when `--delete-after` is set. Never delete on `empty`, `failed` or exception.

- [ ] **Step 4: Run test**

Run: `python -m pytest pc/tests/test_transcribe_recordings_cli.py -q`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified file.

---

### Task 4: Android app-wide console logger with scrollable UI

**Files:**
- Create: `android/app/src/main/java/eu/dracievajko/lenswright/ConsoleLogger.kt`
- Modify: `android/app/src/main/res/layout/activity_main.xml` (add scrollable console panel in transcribe card and a global debug tab entry)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt` (route button/setting/app-start events through logger)
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ConsoleLoggerTest.kt`

**Interfaces:**
- Consumes: Android `Log` for Logcat mirror.
- Produces: `object ConsoleLogger` with `enum class Level { BTN, INFO, SUCCESS, WARN, ERROR }`, `data class Entry(val ts: String, val level: Level, val action: String, val message: String)`, `fun log(level: Level, action: String, message: String): Entry`, `fun entries(): List<Entry>`, `fun clear()`, `fun setSink(sink: (Entry) -> Unit)`. Bound history at 500. Redact strings matching `Bearer|token|api[_-]?key`.

- [ ] **Step 1: Write failing JVM test**

```kotlin
@Test fun `logs action and mirrors to logcat sink`() {
  val seen = mutableListOf<ConsoleLogger.Entry>()
  ConsoleLogger.setSink(seen::add)
  val e = ConsoleLogger.log(ConsoleLogger.Level.BTN, "btn_transcribe", "clicked")
  assertEquals("clicked", e.message)
  assertEquals(e, seen.last())
  ConsoleLogger.setSink({})
}

@Test fun `redacts bearer token`() {
  val e = ConsoleLogger.log(ConsoleLogger.Level.INFO, "http", "Authorization: Bearer abc123")
  assertFalse("abc123" in e.message)
}
```

- [ ] **Step 2: Run failing test**

Run from `android/`: `./gradlew :app:testDebugUnitTest --tests '*ConsoleLoggerTest' --no-daemon`
Expected: FAIL because `ConsoleLogger` does not exist.

- [ ] **Step 3: Implement logger and UI panel**

Create `ConsoleLogger.kt`. Add a `ScrollView` + monospace `TextView` with `android:lines="12"`, `android:scrollbars="vertical"`, auto-scroll on append, and Clear button. In `MainActivity.onCreate`, log app start, connection mode and endpoint availability; wrap existing click listeners with `ConsoleLogger.log(Level.BTN, ...)`; log install/uninstall start, progress, success, failure and model-switch decisions.

- [ ] **Step 4: Run test**

Run: `./gradlew :app:testDebugUnitTest --tests '*ConsoleLoggerTest' --no-daemon`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified files.

---

### Task 5: Android installed-only model pickers in local, remote and auto

**Files:**
- Create: `android/app/src/main/java/eu/dracievajko/lenswright/ModelPicker.kt`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt` (spinner population and refresh after install/uninstall)
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ModelPickerTest.kt`

**Interfaces:**
- Consumes: `ModelAsset` from `ModelCatalog.kt`; `PcModel` from `PcModelClient.listModels()`; `ModelDownloader.isReady(id)`.
- Produces: `data class ModelChoice(val id: String, val label: String, val installed: Boolean)`, `object ModelPicker { fun build(local: List<ModelAsset>, pc: List<PcModel>, mode: String, isReady: (String) -> Boolean, previous: String?): PickerResult }`, `data class PickerResult(val choices: List<ModelChoice>, val selectedId: String?, val empty: Boolean)`.

- [ ] **Step 1: Write failing JVM tests**

```kotlin
@Test fun `empty picker disables action`() {
  val r = ModelPicker.build(emptyList(), emptyList(), "local", { false }, null)
  assertTrue(r.empty); assertNull(r.selectedId)
}

@Test fun `remote picker uses pc installed flag`() {
  fun pc(id: String, installed: Boolean) = PcModel(
    id = id, kind = "audio", label = id, engine = "faster-whisper",
    installed = installed, available = true, sizeMb = 0,
    installState = "done", installProgress = 100, downloadable = false)
  val r = ModelPicker.build(emptyList(), listOf(pc("turbo", true), pc("large", false)), "remote", { false }, null)
  assertEquals(listOf("turbo"), r.choices.map { it.id })
}

@Test fun `previous selection preserved when still installed`() {
  val local = listOf(asset("a"), asset("b"))
  val r = ModelPicker.build(local, emptyList(), "local", { it == "b" }, "b")
  assertEquals("b", r.selectedId)
}
```

- [ ] **Step 2: Run failing test**

Run: `./gradlew :app:testDebugUnitTest --tests '*ModelPickerTest' --no-daemon`
Expected: FAIL because `ModelPicker` does not exist.

- [ ] **Step 3: Implement picker helper and wire spinners**

`local` uses `isReady`; `remote`/`auto` uses `pc.installed`; `auto` merges both lists by id. Drop uninstalled choices entirely. If `previous` is still present choose it, else choose first installed, else empty. In `MainActivity`, call after model install/uninstall and on connection-mode change; show “No installed model” and disable `btnTranscribe` when empty.

- [ ] **Step 4: Run test**

Run: `./gradlew :app:testDebugUnitTest --tests '*ModelPickerTest' --no-daemon`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified files.

---

### Task 6: Android transcription UX, output formats, delete guard, quality presets

**Files:**
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ApiServer.kt` (`handleAudio` near 2657–2811)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt` (`runTranscribe`, `startRecording`)
- Modify: `android/app/src/main/res/layout/activity_main.xml` (output select, delete toggle, quality select, progress/step indicators)
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/AudioContractTest.kt`

**Interfaces:**
- Consumes: Task 4 `ConsoleLogger`, Task 5 `ModelPicker`, Task 1 PC field names.
- Produces: `object AudioOutputResolver { fun resolve(outputFormat: String, responseFormat: String): List<String> }` returning `listOf("txt","srt")` for `both`; `object DeleteSourceGuard { fun shouldDelete(requested: Boolean, outputs: List<String>, jobState: String): Boolean }`.
- Produces: `object RecordingQuality { fun preset(name: String): Pair<Int, Int> }` returning `(bitRate, sampleRate)` for `spare|standard|high`, defaulting to `standard`.
- Produces: `MainActivity.processFolder(uri: Uri)` enumerating audio/video documents under a SAF tree URI and feeding each through the same transcription pipeline with per-file progress.

- [ ] **Step 1: Write failing JVM tests**

```kotlin
@Test fun `both resolver returns transcript and srt`() {
  assertEquals(listOf("txt", "srt"), AudioOutputResolver.resolve("both", "json"))
}

@Test fun `delete guard refuses unfinished job`() {
  assertFalse(DeleteSourceGuard.shouldDelete(true, listOf("txt", "srt"), "error"))
  assertTrue(DeleteSourceGuard.shouldDelete(true, listOf("txt", "srt"), "done"))
}

@Test fun `quality presets`() {
  assertEquals(128000 to 44100, RecordingQuality.preset("standard"))
  assertEquals(192000 to 48000, RecordingQuality.preset("high"))
}
```

- [ ] **Step 2: Run failing test**

Run: `./gradlew :app:testDebugUnitTest --tests '*AudioContractTest' --no-daemon`
Expected: FAIL because helpers do not exist.

- [ ] **Step 3: Implement helpers and wire UI/server**

`handleAudio` parses `output_format`, `response_format`, `delete_source`; produces the requested artifacts via existing `OutputStore`/`buildSrt`/`buildVtt`; returns `outputs`, `deleted_source`, `delete_requested`. `MainActivity` sends those fields in local mode and mirrors the same payload to PC in remote/auto mode, polling `/v1/jobs/{id}` for progress. Add a “Process folder” SAF directory picker calling `processFolder(uri)`, with per-file progress and the same delete guard. `startRecording()` uses `RecordingQuality.preset()` and falls back to `standard` on `prepare()` failure, logging the fallback. Update the scrollable progress UI from the approved 390×780 mockup.

- [ ] **Step 4: Run test**

Run: `./gradlew :app:testDebugUnitTest --tests '*AudioContractTest' --no-daemon`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified files.

---

### Task 7: Android installable model assets — Whisper variants and Liquid Fusion

**Files:**
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ModelCatalog.kt`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ModelCatalogNewAssetsTest.kt`

**Interfaces:**
- Consumes: `ModelAsset`, `ModelFile`, `ggml()` helper.
- Produces: asset IDs `whisper-large-v3-turbo`, `whisper-large-v3`, `whisper-tiny`, `liquid-fusion-vl-2b-q4-k-m`; existing `whisper-large-v3-turbo-q5_0` stays.

- [ ] **Step 1: Write failing JVM test**

```kotlin
@Test fun `new whisper assets have pinned hashes`() {
  val a = ModelCatalog.find("whisper-large-v3")!!
  assertEquals(2953L, a.sizeMb)
  assertEquals("64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2", a.sha256)
}

@Test fun `liquid fusion has two files and no runtime claim`() {
  val a = ModelCatalog.find("liquid-fusion-vl-2b-q4-k-m")!!
  assertEquals(2, a.files.size)
  assertFalse(a.runsOnDevice)
  assertTrue("runtime_pending" in a.note)
}
```

- [ ] **Step 2: Run failing test**

Run: `./gradlew :app:testDebugUnitTest --tests '*ModelCatalogNewAssetsTest' --no-daemon`
Expected: FAIL because assets do not exist.

- [ ] **Step 3: Add assets**

Add full `ggml-large-v3-turbo.bin` (1 624 555 275 B, SHA `1fc70f77…`), `ggml-large-v3.bin` (3 095 033 483 B, SHA `64d182b4…`), `ggml-tiny.bin` (77 691 713 B, SHA `be07e048…`), and Liquid Fusion `Q4_K_M.gguf` + `mmproj…F16.gguf` with hashes from the spec. Set Liquid `engine="llama.cpp"`, `runsOnDevice=false`, note `runtime_pending` + LFM licence warning. Keep q5_0 as fast option.

- [ ] **Step 4: Run test**

Run: `./gradlew :app:testDebugUnitTest --tests '*ModelCatalogNewAssetsTest' --no-daemon`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified file.

---

### Task 8: Catalogue overlay on PC and Android

**Files:**
- Create: `data/catalogue/additions.json`
- Modify: `pc/unified/catalogue.py` (loader merges overlay after snapshot)
- Modify: `android/app/src/main/assets/catalogue/additions.json` (copy of overlay)
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/Catalogue.kt` (merge overlay)
- Test: `pc/tests/test_catalogue_overlays.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/CatalogueOverlayTest.kt`

**Interfaces:**
- Consumes: existing catalogue record schema from `data/catalogue/{platform}_catalogue.json`.
- Produces: overlay root `{"version": 1, "records": [...]}` with fields `id`, `name`, `platform`, `category`, `license`, `runtime`, `source`, `verified`, `runtime_state`, `installable=false`, `catalogue_only=true`.
- Produces: extend existing `all_models(platform: str | None = None) -> list[dict]` on PC to merge the overlay, and add `Catalogue.loadWithOverlay(ctx: Context): List<CatalogueModel>` on Android.

- [ ] **Step 1: Write failing tests**

```python
def test_overlay_has_liquid_and_cloud_note():
    data = json.loads(Path("data/catalogue/additions.json").read_text())
    ids = {r["id"] for r in data["records"]}
    assert {"liquid-fusion-vl-2b", "qwen-audio-3-1-cloud"} <= ids
    assert all(r["installable"] is False for r in data["records"])
```

```kotlin
@Test fun `overlay records stay catalogue only`() {
  val records = Catalogue.loadWithOverlay(context).filter { it.id.startsWith("liquid-fusion") }
  assertTrue(records.all { it.catalogueOnly && !it.installable })
}
```

- [ ] **Step 2: Run failing tests**

Run: `python -m pytest pc/tests/test_catalogue_overlays.py -q` and `./gradlew :app:testDebugUnitTest --tests '*CatalogueOverlayTest' --no-daemon`
Expected: FAIL because overlay files/helpers do not exist.

- [ ] **Step 3: Implement overlay and merge**

Create overlay records for `liquid-fusion-vl-2b` (both platforms, `runtime_state="runtime_pending"`, `verified=false`, LFM licence warning) and `qwen-audio-3-1-cloud` (PC only, `api_available=true`, not a local model). Merge after the byte-identical snapshot in both loaders. Catalogue UI renders a badge but no Download button from overlay records.

- [ ] **Step 4: Run tests**

Run the two commands from Step 2.
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Report modified files.

---

### Task 9: Documentation, checklist and final verification

**Files:**
- Modify: `docs/RUNTIME-CATALOGUE-CHECKLIST.md`
- Modify: `docs/ANDROID-DOWNLOAD-CATALOGUE.md`
- Modify: `docs/MODEL-CHECKLIST.md` (resolve Android Gemma 4 E2B and Nemotron ASR notes only if evidence exists)
- No product code in this task.

**Interfaces:**
- Consumes: executed results from Tasks 1–8.

- [ ] **Step 1: Run focused suites**

Run:
`python -m pytest pc/tests -q`
`python -m pytest pc/tests/test_android_catalog_hygiene.py -q`
`./gradlew :app:testDebugUnitTest :app:assembleDebug --no-daemon` from `android/`

- [ ] **Step 2: Reconcile checklist with observed results**

For each task, mark done only if its test command passed in this session. Keep `VALIDATED=false` wherever no device/runtime execution occurred. Record exact pass/skip counts and command output summaries.

- [ ] **Step 3: Verify no generated artifacts**

Check `git status --short` (or file listing if not a repo) for stray logs, `.rough*` files or scratch scripts. Remove only artifacts created by this work.

- [ ] **Step 4: Report final state**

Report exact commands, pass/fail counts, remaining risks (no Android device, `runtime_pending`, no benchmark validation) and all modified files. Do not commit or push.

---

## Next planned phase

UI consistency, additional UI languages, console/output placement, shared typography,
form/grid normalization and configurable endpoint profiles are planned in
[`2026-12-05-lenswright-ui-consistency-localization.md`](2026-12-05-lenswright-ui-consistency-localization.md).
Voice copying, reference-voice cloning, emotion presets and default/random voices
are planned in
[`2026-12-05-lenswright-voice-copy-tts.md`](2026-12-05-lenswright-voice-copy-tts.md).
Both phases are **documentation/planning only** until separately approved.
