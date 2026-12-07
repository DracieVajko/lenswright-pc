# Unsloth-inspired Platform Parity Implementation Plan (PC + Android)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Apply the useful product patterns observed in Unsloth Studio to Lenswright on both PC and Android, independently and without copying AGPL code: transport-aware downloads, a unified local model inventory, durable jobs/console, engine lifecycle management and a cleaner model UI.

**Status:** planned. Two PC slices are implemented: transport capability
reporting and the pre-download transport/disk gate.

**Architecture:** Extend existing Lenswright seams instead of adding a new stack. PC downloads stay in `pc/download_models.py` + `pc/unified/model_catalog.py`; Android stays in `ModelCatalog.kt` + `ModelDownloader.kt`. New shared ideas are small modules with explicit contracts, each with tests.

**Tech Stack:** Python 3.14/FastAPI/pytest, Kotlin/Ktor/JUnit/Gradle, SQLite/JSON, huggingface_hub transports.

**Spec/source analysis:** `docs/UNSLOTH-STUDIO-ANALYSIS.md`

## Global Constraints

- **Licence:** Unsloth Studio is AGPL-3.0-only. Never copy its code, assets or UI. Implement independently from observed behavior.
- **Evidence:** a model is not "supported" because weights downloaded. Keep `VALIDATED` reserved for an executed run.
- Preserve existing APIs and model IDs; add fields/routes alongside them.
- No weights in the repo or APK.
- No Android device claim without a real device run. The attached V2415 may be used only for tests that do not overwrite user data without consent.
- Honest progress: indeterminate when byte totals are unknown.
- Do not commit or push without explicit authorization.

## Review Focus

- A download that cannot use HTTP (huge file) and has no Xet must fail with a clear reason before writing gigabytes. Test `test_http_ceiling_is_reported_for_huge_files`.
- A local inventory scan must never follow symlink loops or read model bytes. Test `test_scan_skips_blobs_and_symlink_loops`.
- A job marked running in a persisted store must become `interrupted` after a real restart. Test `test_restart_marks_running_jobs_interrupted`.
- An engine removal must refuse while loaded/in use. Test `test_engine_remove_refuses_when_in_use`.
- Token values must never appear in transport, engine or job responses. Test `test_reason_is_plain_text_not_a_secret`.

---

### Task 1: Transport capability reporting (PC) — DONE

**Files:**
- Create: `pc/unified/download_transport.py`
- Modify: `pc/unified_server.py`
- Test: `pc/tests/test_download_transport.py`

**Interfaces:**
- `transport_capabilities(largest_file_bytes: int | None = None) -> dict` with
  `http{xet{available,reason}, auto_resolves_to, auto_reason, partials_resumable, huggingface_hub}`.
- `GET /v1/models/transports?largest_file_bytes=N`.

- [x] Report HTTP/Xet availability and reasons.
- [x] Report partial-resume support for the installed hub version.
- [x] Expose it over HTTP.
- [x] Tests pass (4).

---

### Task 2: Pre-download size gate (PC)

**Files:**
- Modify: `pc/unified/model_catalog.py`, `pc/unified/download_transport.py`
- Modify: `pc/webui_unified.html`
- Test: `pc/tests/test_download_preflight.py`

**Interfaces:**
- `preflight(model_id) -> {ok, transport, reason, largest_file_bytes, needed_gb, free_gb}`.
- `POST /v1/models/preflight {"id": ...}`.
- WebUI shows the reason and disables Install when `ok=false`.

- [x] **Step 1: Write failing test** (done: `pc/tests/test_download_preflight.py`)

```python
def test_preflight_refuses_when_no_transport_can_carry_the_file(monkeypatch):
    from unified import download_transport as dt
    monkeypatch.setattr(dt, "transport_capabilities",
                        lambda **_: {"http": {"available": False, "reason": "too large"},
                                     "xet": {"available": False, "reason": "no hf_xet"},
                                     "auto_resolves_to": "http"})
    assert dt.preflight_bytes(largest_file_bytes=60 * 10**9)["ok"] is False
```

- [x] **Step 2: Run and confirm failure** (observed `AttributeError: preflight_bytes`)
- [x] **Step 3: Implement `preflight_bytes` and the route; reuse in `start_install`.**
- [x] **Step 4: Run test** → PASS (6 tests in `test_download_preflight.py`).
- [x] **Step 5: Leave uncommitted.**

---

### Task 3: Unified local model inventory (PC + Android remote)

**Files:**
- Create: `pc/unified/local_inventory.py`
- Modify: `pc/unified_server.py`, `pc/webui_unified.html`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/PcModelClient.kt`, `MainActivity.kt`
- Test: `pc/tests/test_local_inventory.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/LocalInventoryTest.kt`

**Interfaces:**
- `scan_local(sources: list[Path] | None = None, limit: int = 500) -> {models:[{id, path, source, kind, size_mb, format, quant}], scanned:[{root, status, count}], skipped:[...]}`.
- Default sources: Lenswright `pc/models`, HF cache, LM Studio models, Ollama manifests, plus user-configured folders.
- `GET /v1/models/local?refresh=false`.
- Read-only: never move, delete or import without a separate explicit action.
- Android shows the list only in Remote/Auto; Local shows its own downloaded assets.

- [ ] **Step 1: Write failing scan test** with a temp tree containing one GGUF folder, one safetensors folder, an Ollama-style `blobs/` tree and a symlink loop; assert one row each for real models, zero from blobs, bounded time.
- [ ] **Step 2: Run and confirm failure.**
- [ ] **Step 3: Implement bounded scanning** (depth/entry caps, skip `blobs`, `node_modules`, `__pycache__`, resolve-once symlinks, read only headers for kind/quant when cheap).
- [ ] **Step 4: Add the PC route and Android remote list.**
- [ ] **Step 5: Run PC + Android tests.**
- [ ] **Step 6: Leave uncommitted.**

---

### Task 4: Durable job and console store (PC)

**Files:**
- Create: `pc/unified/job_store.py`
- Modify: `pc/unified/media_console.py` (new, if console events are split out), `pc/unified/media_routes.py`, `pc/unified_server.py`
- Test: `pc/tests/test_job_store.py`

**Interfaces:**
- SQLite tables `jobs(id, kind, state, percent, message, error, started, finished, meta_json)` and `events(id, ts, level, action, message, request_id)`.
- `JobStore.start/update/finish/list/get/append_event/recent_events`.
- On process start: `UPDATE jobs SET state='interrupted' WHERE state='running'`.
- `GET /v1/jobs?limit=`, `GET /v1/jobs/{id}`, `GET /v1/console?limit=`.
- Retention: 500 jobs / 5000 events by default.

- [ ] **Step 1: Write failing tests** for persistence, retention, `interrupted` on restart, and no token in events.
- [ ] **Step 2: Run and confirm failure.**
- [ ] **Step 3: Implement the store; wrap `_job_start/_job_update/_job_finish`.**
- [ ] **Step 4: WebUI loads console/jobs from the store after reload.**
- [ ] **Step 5: Run tests.**
- [ ] **Step 6: Leave uncommitted.**

---

### Task 5: Durable console/state on Android

**Files:**
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ConsoleLogger.kt`, `MainActivity.kt`, `AppConfig.kt`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ConsolePersistenceTest.kt`

**Interfaces:**
- `ConsoleLogger.attachStore(store: ConsoleStore)`; `ConsoleStore` appends JSONL under `filesDir/console.jsonl`, bounded to 5000 lines.
- UI loads the last 500 entries at startup; `clear()` truncates the store.
- Instance reset keeps console entries and marks unfinished local jobs `interrupted`.

- [x] **Step 1: Write failing JVM test** for append/read/clear/retention.
- [x] **Step 2: Run and confirm failure.**
- [x] **Step 3: Implement the store and wire it.**
- [x] **Step 4: Run test.**
- [x] **Step 5: Leave uncommitted.** (on-device check blocked: device disconnected)

---

### Task 6: Engine lifecycle parity (PC runtime packages)

**Files:**
- Modify: `pc/unified/runtime_packages.py`, `pc/unified/runtime_registry.py`, `pc/unified_server.py`, `pc/webui_unified.html`
- Test: `pc/tests/test_runtime_engine_lifecycle.py`

**Interfaces:**
- `GET /v1/runtime-packages/{id}` includes `lease` (`loaded|idle`), `installed_version`, `previous_version`, `can_rollback`, `can_repair`.
- `POST /v1/runtime-packages/{id}/repair`, `POST .../rollback` (existing install route keeps `repair=true` default).
- Removal/rollback is refused with 409 while loaded or installing.

- [ ] **Step 1: Write failing tests** for in-use refusal, repair, rollback and cancel.
- [ ] **Step 2: Run and confirm failure.**
- [ ] **Step 3: Implement lease tracking and endpoints; keep pinned SHA-256 requirement.**
- [ ] **Step 4: Add WebUI Install/Repair/Rollback/Cancel with honest indeterminate progress.**
- [ ] **Step 5: Run tests.**
- [ ] **Step 6: Leave uncommitted.**

---

### Task 7: Model UI and metadata cleanup (PC + Android)

**Files:**
- Modify: `pc/unified/model_catalog.py`, `pc/webui_unified.html`, `pc/download_models.py`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ModelCatalog.kt`, `ApiServer.kt`, `MainActivity.kt`
- Test: `pc/tests/test_model_presentation.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/ModelPresentationTest.kt`

**Interfaces:**
- `display_name`, `repo`, `format`, `quant` on every installable row.
- Models tab: model-first title, muted `quant · size · state`, repo/format secondary; only Install/Stop/Uninstall/Source actions.
- Model groups collapsed by default; polling updates rows in place, preserving `<details>`, focus and scroll.

- [ ] **Step 1: Write failing presentation tests** (see the UI consistency plan Task 18 for exact assertions).
- [ ] **Step 2: Run and confirm failure.**
- [ ] **Step 3: Add metadata and fix the audio group/engine labels.**
- [ ] **Step 4: Fix the Models tab layout and scroll stability.**
- [ ] **Step 5: Run PC + Android tests.**
- [ ] **Step 6: Leave uncommitted.**

---

### Task 8: Documentation and verification

**Files:**
- Modify: `docs/UNSLOTH-STUDIO-ANALYSIS.md`, `README.md`, `pc/README.md`, `android/README.md`, `docs/CHECKLIST.md`

- [ ] Run `python -m pytest pc/tests -q`.
- [ ] Run Android `:app:testDebugUnitTest :app:assembleDebug :app:lintDebug --no-daemon`.
- [ ] Record which ideas are implemented, planned or rejected.
- [ ] Keep AGPL boundary and evidence notes current.
- [ ] Do not commit or push without authorization.
