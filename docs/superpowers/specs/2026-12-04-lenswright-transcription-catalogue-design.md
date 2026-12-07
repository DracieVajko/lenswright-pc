# Lenswright transcription, recording options and catalogue expansion — design

**Date:** 2026-12-04
**Status:** draft for approval
**Scope:** PC WebUI + PC server + Android app; transcription/recording UX and model catalogues

## Intent and why

The user wants Lenswright to behave the same way on PC and Android for transcription work: produce a plain transcript and subtitles, optionally delete the source after a successful job, control recording quality, see detailed progress and a full debug console, and choose only models that are actually installed. They also want stronger Slovak accuracy than the current Android `large-v3-turbo-q5_0` default, and they want the supplied Playwright catalogues plus the newly found models reflected in both catalogues.

A separate ad-hoc job is currently transcribing `D:\Projekty\sfera` with `large-v3`, beam 5, no VAD and forced `language=sk`. That run is not part of the product implementation.

## Goals

1. Add output choices on both platforms: transcript, subtitles (SRT/VTT), or both; keep JSON/verbose output available where the API already supports it.
2. Add a persisted on/off setting “delete source after successful transcription”; deletion happens only after outputs are stored, never on failure.
3. Add recording quality presets on Android and log the chosen preset.
4. Add an in-app debug console plus Logcat mirror: every button, setting change, request, step, success, warning and failure, with timestamps and level filters; no secrets or raw audio bytes.
5. Add determinate progress for the whole batch, each file and each processing step on Android.
6. Add batch folder processing for `C:\Users\DracieVajko\Music\Recordings` on PC, and the equivalent SAF folder flow on Android.
7. Make every model picker installed-only, with an explicit empty state and a link to Models; preserve a selection if it remains installed, otherwise fall back to the default installed model.
8. Change Android Whisper defaults: full `large-v3-turbo` as default, keep `q5_0` as a fast option, add `large-v3` and `tiny` as verified installable assets.
9. Expand both catalogues with the Playwright snapshot records and add `adriandj3/Liquid-Fusion-VL-2B` as an active download using `Q4_K_M + mmproj` with status `runtime_pending`.
10. Keep all evidence states honest: `DETECTED`, `API_AVAILABLE`, `RUNTIME_INSTALLED`, `INITIALIZED`, `EXECUTED`, `VALIDATED`. Only `VALIDATED` means confirmed support.

## Non-goals

- No claim that `large-v3` fits or runs well on every Android phone; it is offered with a memory warning and no validation claim.
- No claim that Liquid Fusion VL 2B runs inside Lenswright: llama.cpp support for LFM3-VL is in upstream review, so its runtime state is `runtime_pending`.
- No local implementation of Qwen-Audio-3.1: it is a closed Alibaba Cloud API suite with no open weights. Open `Qwen3-ASR 0.6B/1.7B` remains the local ASR line.
- No copying of model weights into the repo or APK.
- No reworking of unrelated image/upscale/VLM engines.
- No deletion of source files on failed, cancelled or partial transcription.
- No fabricated benchmarks, RAM numbers or hardware-support claims.

## Constraints and evidence

- Source catalogues in `C:\Users\DracieVajko\Downloads\playwright documents\local_ai_model_catalogue\` are already mirrored byte-for-byte in `data/catalogue/` (30 PC + 19 Android records). They are metadata, not install manifests.
- Verified Whisper GGML files (HF API, 2026-12-04):
  - `ggml-large-v3-turbo.bin`: 1 624 555 275 B, SHA-256 `1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69`
  - `ggml-large-v3.bin`: 3 095 033 483 B, SHA-256 `64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2`
  - existing `ggml-large-v3-turbo-q5_0.bin`: 574 041 195 B, SHA-256 already pinned in `ModelCatalog.kt`
  - `ggml-tiny.bin`: 77 691 713 B, SHA-256 `be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21`
- Verified Liquid Fusion files (HF API, 2026-12-04):
  - `Liquid-Fusion-VL-2B-Q4_K_M.gguf`: 1 099 628 224 B, SHA-256 `1e6ff29fd5e3748de091724ec6ff6ede22102668c10ce7cf45eefe014c44d670`
  - `mmproj-Liquid-Fusion-VL-2B-F16.gguf`: 378 996 320 B, SHA-256 `af1c740ea59f8bb935a18f6113dada82485dbc6e20b1f8839276ee9538f9eb6d`
  - licence: LFM Open License v1.0, with a commercial-use threshold; benchmark figures on the model card are self-reported.
- Current Android `MediaRecorder` is hardcoded to AAC 128 kbps / 44.1 kHz. Quality presets must degrade gracefully if a device rejects 48 kHz.
- No Android device is attached. Android runtime, thermal and model-load behaviour cannot be validated in this pass.

## Approaches considered

1. **Selected — verified subset with honest gaps.** Add the verified installable Whisper assets and Liquid Fusion download, wire the UI/console/progress/batch work, and leave runtime-dependent or source-only catalogue records as browse-only with explicit status. This matches the evidence rules and avoids fake Download buttons.
2. Full installer for all 49 catalogue records. Rejected: most have no verified runtime, URL or SHA-256 in this project, and presenting them as installable would be false.
3. UI/transcription only, catalogue later. Rejected: the user explicitly asked for both platform catalogues to be completed now.

The user chose option 1 and specifically chose an active Download button for `Q4_K_M + mmproj` with `runtime_pending`.

## Decisions made in conversation

- Installed-only pickers hide uninstalled models; an empty state says “No installed model” and disables the action, with a link to Models.
- The Android default audio model becomes full `large-v3-turbo`; `q5_0`, `large-v3`, `medium`, `small` and `tiny` remain selectable when installed.
- “Delete source after transcription” applies to recordings generally, but is a persisted toggle. My call: default **off** in the real app; the mockup showed it on only to demonstrate the warning log. It can only delete after outputs are saved.
- Recording quality is three presets, not free bitrate/sample-rate fields: `spare` 64 kbps / 22.05 kHz, `standard` 128 kbps / 44.1 kHz, `high` 192 kbps / 48 kHz, with fallback to standard when `prepare()` fails.
- Console is an in-app panel mirrored to Logcat, with level filters, bounded history and a clear/export action.
- Progress is shown at batch, file and step level.
- PC batch root is `C:\Users\DracieVajko\Music\Recordings` (existing scripts use the nested `Record` folder; the implementation must make the root configurable and default to the user’s stated path).

## Implementation outline

### Shared/API contract

- Extend transcription request metadata with `output_format` (`txt`, `md`, `srt`, `vtt`, `json`, `both`) and `delete_source` while preserving `response_format` compatibility.
- Extend transcription response with `outputs[]`, `deleted_source`, `delete_requested`, `duration`, `engine`, `model`, `requested_model`, `chunks` and `warnings[]`.
- Define a progress event schema emitted by jobs: `{job_id, file, step, index, total, percent, state, message}` where `state` is `running|success|warning|error`. Both UIs consume the same fields.
- Define a console event schema: `{ts, level, action, message, request_id?}` with levels `btn|info|success|warn|error`. Redact tokens and never log audio bytes.

### PC

- WebUI transcribe form: replace the single `Format` select with `Output` (`both`, `txt`, `md`, `srt`, `vtt`, `json`, `verbose_json`), keep VAD and auto-split, add “Delete source after success” checkbox.
- `generateTr()` sends the new fields and renders either text or subtitle responses; after success it shows the saved outputs and the deletion result.
- Batch panel: configurable folder defaulting to `C:\Users\DracieVajko\Music\Recordings`, recursive file discovery with existing extensions, per-file progress and a run/cancel button. Reuse `pc/scripts/transcribe_recordings.py` pipeline rather than duplicating ASR logic.
- Server: honour `delete_source` only after `OutputStore` confirms at least one non-empty artifact; log the decision; never delete on 409/500/cancel.
- Tests: output-format mapping, delete-after-success guard, progress event schema, batch discovery with a temp folder.

### Android

- Layout: rebuild the transcribe card as the approved fixed-height preview pattern (390 × 780 design reference); add quality select, output select, delete toggle, progress bar, step indicators, per-file mini bars and a console panel.
- `MainActivity`: installed-only adapters for audio/live/task model spinners; refresh after install/uninstall; preserve selection if still installed; show empty state and disable action. In local mode the adapter uses `downloader.isReady()`; in remote/auto it uses `PcModelClient.listModels().installed`. Send `response_format`, `output_format`, `auto_split`, `vad`, `delete_source` and language to whichever server serves the job, and log the chosen mode.
- `ApiServer.handleAudio`: support `txt|md|srt|vtt|json|verbose_json|both`; for `both`, store transcript and subtitle artifacts and return both paths; parse `delete_source`; delete the source only after outputs are stored. Continue to refuse Nemotron honestly and keep the existing installed-model fallback with a logged warning.
- Remote/auto: mirror the same UI and console events, poll PC `/v1/jobs/{id}` for progress, and extend the PC server contract with the same `output_format` and `delete_source` fields so behaviour does not depend on connection mode.
- `ModelCatalog.kt`: add `whisper-large-v3-turbo` (full), `whisper-large-v3`, `whisper-tiny`, and `liquid-fusion-vl-2b-q4-k-m` with the two verified files, `engine="llama.cpp"`, `runsOnDevice=false` until runtime is available, and `note` stating `runtime_pending` + licence warning. Keep `whisper-large-v3-turbo-q5_0` as a fast option.
- Tests: installed-only list construction and fallback, output-format branches, delete-after-success guard, quality preset selection, console event formatting.

### Catalogues

- PC and Android curated catalogue files remain byte-identical to the Playwright snapshot; add new records in a separate `data/catalogue/additions.json` overlay so the snapshot stays intact.
- Add Liquid Fusion to both overlays with licence, size, RAM target, runtime link, source and `verified=false` / `runtime_pending`.
- Add a cloud-only note for Qwen-Audio-3.1 in the PC overlay, marked `installable=false`, `api_available=true`, not a local model.
- WebUI and Android catalogue UI render overlay badges without turning them into unverified install buttons.

## Verification plan

- PC: `python -m pytest pc/tests -q` (expect existing suite plus new focused tests; report exact pass/skip counts).
- Android: `./gradlew :app:testDebugUnitTest :app:assembleDebug` from `android/`; report exact result and any pre-existing lint errors separately.
- Catalogue hygiene: `python -m pytest pc/tests/test_android_catalog_hygiene.py -q` plus a new source-vs-repo byte check.
- Remote/auto: JVM tests for installed-only list construction from `PcModelClient.listModels()` and job polling mapping; no live PC/server integration claim unless a server was actually started.
- No device/emulator is available; do not claim on-device validation of `large-v3`, Liquid Fusion, thermal behaviour or download completion.
- Report only commands actually executed and their observed results. Do not commit or push without explicit authorization.

## Builder-check resolutions

An independent builder check raised eight questions. All eight are settled below; item 3 was decided by the user.

1. **PC delete source for a single-file upload.** The browser uploads bytes to a temp file that is already removed in `finally`; there is no original path to delete. Decision: the PC delete toggle applies only to folder/batch jobs that own a real source path. In the single-file form it is shown disabled with the hint “Applies to folder jobs”. Android can delete its picked/recorded URI because the app owns that URI.
2. **PC batch authority.** The existing `transcribe_recordings.py` pipeline is authoritative: it has the multi-attempt quality gate and writes `.txt/.srt/.json/.digest.md` next to each source. The new panel wraps it with configurable root, progress and cancel. The single-file output selector does not apply to batch; batch always produces the four artifacts and may delete the source only after they exist.
3. **Android remote/auto scope.** Decided by the user: the new UX applies in local, remote and auto modes. In remote/auto the picker is built from `PcModelClient.listModels()` (installed flag), progress comes from PC `/v1/jobs/{id}` polling, and the PC server gains the same `delete_source` and output contracts. The local path keeps its in-app `ProgressBus`.
4. **Progress transport.** Local Android jobs use an in-app `ProgressBus` consumed by the UI; remote/auto jobs reuse PC `/v1/jobs/{id}` polling already used by `watchJob()`. The event schema stays the same on both paths.
5. **Meaning of `both`.** `both` = plain transcript `.txt` + subtitles `.srt`. `.vtt`, `.md`, `.json` and `verbose_json` remain separate choices. `outputs[]` lists exactly the artifacts produced.
6. **`tiny` evidence.** From the HF API tree: `ggml-tiny.bin` 77 691 713 B, SHA-256 `be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21`. It meets the same evidence standard as the other Whisper assets.
7. **Catalogue overlay and Download ownership.** `data/catalogue/additions.json` is a separate asset parsed by both catalogue loaders and merged after the byte-identical snapshot. Overlay records stay `catalogue_only=true`, `installable=false`. The active Download button comes from the installable sources of truth: `ModelCatalog.kt` on Android and `model_catalog.py` on PC. Liquid Fusion therefore appears twice with different roles: catalogue metadata with `verified=false`, and an installable asset with pinned files and `runtime_pending`.
8. **Console scope.** App-wide, as the user explicitly asked for every button and every action, not only the transcription card. Instrumentation is added through shared helpers so the transcription flow is covered first, then the remaining existing controls.

## Builder discretion

- Exact PC batch UI placement in `webui_unified.html` should follow the existing task panel pattern.
- Android console history bound: 500 lines is a sensible default; choose a value consistent with existing `OutputStore` limits.
- `md` is exposed in the Android picker for parity with PC; it maps to the existing `output_format=md` branch.
