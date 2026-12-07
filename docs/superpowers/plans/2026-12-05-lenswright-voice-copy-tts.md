# Lenswright Voice Copy and Emotion Presets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a Voice Studio where a user provides a short reference recording, chooses a predefined emotion and generates speech in the copied voice — or falls back to a random/default built-in voice — without misrepresenting unsupported cloning as working.

**Status:** planned only. No product code has been changed for this phase.

**Architecture:** Introduce a `VoiceProfile` model and a `VoiceCloneBackend` interface first. PC owns optional local voice-cloning runtimes and reference-sample storage; Android can use PC Voice Studio in Remote/Auto mode and returns an honest 503 in Local mode until an on-device cloning runtime is bundled. The existing `/v1/audio/speech` endpoint stays backward-compatible and gains optional `voice_id`, `emotion`, `pitch` and `seed` fields.

**Tech Stack:** FastAPI/PC `tts_engine`, optional local zero-shot TTS runtime, Kotlin/Ktor, Android MediaRecorder/SAF, existing output store and job progress. No cloud voice service by default.

**Spec:** `docs/superpowers/specs/2026-12-04-lenswright-transcription-catalogue-design.md` and the UI consistency plan `docs/superpowers/plans/2026-12-05-lenswright-ui-consistency-localization.md`.

## Global Constraints

- **Plan only:** do not modify product code until this plan is approved.
- No voice-cloning weights are bundled in the APK or repo. Runtime/model downloads stay optional and licence-checked.
- Voice cloning runs only with explicit consent that the user owns or has permission to use the reference voice. Keep a recorded consent acknowledgement per profile.
- Never claim a cloned voice, emotion or pitch is applied unless the selected backend actually applied it. Unsupported paths return `501 not_supported` or `503 runtime_missing` with a reason.
- Reference recordings are local user data. Do not log audio bytes, sample names in public logs, or store samples in exports.
- Default/random voices must remain available when no reference sample exists.
- Android Local mode must not silently forward a voice sample to the PC. Remote/Auto forwarding requires the selected endpoint profile and explicit user action.
- No on-device Android validation claim without an attached phone/emulator and a real synthesis run.
- Do not commit or push without explicit authorization.

## Review Focus

- Reference sample missing, too short, too long, wrong codec or silent: reject with a clear 400, never create an unusable profile.
- Consent unchecked: reject cloning; default voices still work. Test `test_clone_requires_consent`.
- Backend lacks cloning or emotion: return 501/503 and keep the request out of the output store. Test `test_unsupported_clone_is_honest`.
- Delete profile: remove metadata and reference sample; generated outputs remain unless separately deleted. Test `test_delete_voice_removes_sample_not_outputs`.
- Remote/Local mode: Local Android must not upload a sample; Remote/Auto uses the selected PC profile. Test `test_local_voice_clone_does_not_forward`.

---

### Task 1: Voice profile model, consent and storage

**Files:**
- Create: `pc/unified/voice_profiles.py`
- Create: `android/app/src/main/java/eu/dracievajko/lenswright/VoiceProfile.kt`
- Test: `pc/tests/test_voice_profiles.py`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/VoiceProfileTest.kt`

**Interfaces:**
- `VoiceProfile(id, name, source, language, reference_path, consent, created_at, emotions, default_voice)`.
- `source`: `cloned|preset|random`.
- `emotions`: subset of `neutral, warm, cheerful, calm, serious, sad, angry, whisper`.
- Storage: PC `pc/voices/<id>/reference.wav` + `profile.json`; Android app-private files for future on-device backend.
- `VoiceProfileStore.create(name, reference_path, language, consent) -> VoiceProfile`; `list()`, `get(id)`, `delete(id)`.

- [ ] **Step 1: Write failing profile tests**

```python
def test_clone_requires_consent(tmp_path):
    with pytest.raises(ValueError, match="consent"):
        VoiceProfileStore(tmp_path).create("Me", tmp_path / "ref.wav", "sk", False)

def test_delete_voice_removes_sample(tmp_path):
    store = VoiceProfileStore(tmp_path)
    profile = store.create("Me", tmp_path / "ref.wav", "sk", True)
    store.delete(profile.id)
    assert not (tmp_path / profile.id / "reference.wav").exists()
```

```kotlin
@Test fun `voice profile validates consent and language`() {
    assertFalse(VoiceProfile.valid(name = "Me", reference = "ref.wav", language = "sk", consent = false))
    assertTrue(VoiceProfile.valid(name = "Me", reference = "ref.wav", language = "sk", consent = true))
}
```

- [ ] **Step 2: Run tests and confirm failure**

Run:
`python -m pytest pc/tests/test_voice_profiles.py -q`
`./gradlew :app:testDebugUnitTest --tests '*VoiceProfileTest' --no-daemon`

Expected: FAIL.

- [ ] **Step 3: Implement model and safe storage**

Use UUID ids, path guards so `delete` cannot escape the voices directory, atomic profile writes, and no world-readable permissions. Store only the reference path and metadata; never copy the sample into logs or exports.

- [ ] **Step 4: Run tests**

Run the two commands from Step 2.
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit.

---

### Task 2: PC voice-clone backend adapter

**Files:**
- Create: `pc/unified/voice_clone.py`
- Modify: `pc/unified/tts_engine.py` (only the shared synthesis interface)
- Test: `pc/tests/test_voice_clone_backend.py`

**Interfaces:**
- `VoiceCloneBackend.name`, `is_installed()`, `supports_emotions()`, `clone(reference_path, profile) -> None`, `speak(text, profile, emotion, speed, pitch, seed) -> (samples, sample_rate)`.
- `available_backend() -> VoiceCloneBackend | None`.
- Candidate local backends must be evaluated for licence, Android feasibility and actual output quality before selection. Do not name a backend as supported until its model card and local run are verified.

- [ ] **Step 1: Write failing backend tests**

```python
def test_missing_backend_is_honest():
    assert available_backend() is None or available_backend().is_installed() is not None

def test_emotion_not_supported_is_reported():
    backend = FakeBackend(supports_emotions=False)
    with pytest.raises(NotSupported, match="emotion"):
        backend.speak("hello", profile, "cheerful", 1.0, 0.0, 0)
```

- [ ] **Step 2: Run failing test**

Run: `python -m pytest pc/tests/test_voice_clone_backend.py -q`
Expected: FAIL.

- [ ] **Step 3: Implement adapter and preprocessing**

Add a backend protocol and a no-backend fallback. Preprocess reference audio to mono WAV (3–30 s, 16 kHz or the backend's required rate), reject silence/clipping, and cache profile embeddings only if the backend supports them. Keep the existing Supertonic/Kitten fixed-voice path as the default/random fallback.

- [ ] **Step 4: Run test**

Run: `python -m pytest pc/tests/test_voice_clone_backend.py -q`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. Do not install or download a cloning model as part of this task.

---

### Task 3: PC Voice Studio API and speech contract

**Files:**
- Modify: `pc/unified/media_routes.py`
- Modify: `pc/unified_server.py`
- Test: `pc/tests/test_voice_api.py`

**Interfaces:**
- `POST /v1/audio/voices/clone` multipart `file`, `name`, `language`, `consent`; returns profile metadata.
- `GET /v1/audio/voices` returns `{voices:[...], engine, installed, supports_clone, supports_emotions}`.
- `DELETE /v1/audio/voices/{id}` deletes the profile/sample.
- `POST /v1/audio/speech` adds `voice_id`, `emotion`, `pitch`, `seed`, `reference_audio` (optional upload); keeps `input`, `voice`, `response_format`, `speed`.
- Response headers include `X-Voice-Source`, `X-Voice-Engine`, `X-Emotion` only when actually applied.

- [ ] **Step 1: Write failing API tests**

```python
def test_clone_without_consent_is_400(client):
    r = client.post("/v1/audio/voices/clone", files={"file": ("ref.wav", b"x")},
                    data={"name": "Me", "language": "sk", "consent": "false"})
    assert r.status_code == 400

def test_speech_records_only_applied_emotion(client):
    r = client.post("/v1/audio/speech", json={"input": "Ahoj", "voice_id": "v1",
                                             "emotion": "cheerful"})
    assert r.headers.get("X-Emotion") in (None, "cheerful")
```

- [ ] **Step 2: Run failing tests**

Run: `python -m pytest pc/tests/test_voice_api.py -q`
Expected: FAIL.

- [ ] **Step 3: Implement routes**

Store generated speech in the existing output store. Return `501` for a requested emotion the backend cannot apply, `503` for a missing cloning runtime, and 400 for invalid reference audio/consent. Keep the fixed-voice `/v1/audio/speech` path working without a profile.

- [ ] **Step 4: Run tests**

Run: `python -m pytest pc/tests/test_voice_api.py -q`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit.

---

### Task 4: Android Voice Studio and remote/local behavior

**Files:**
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/ApiServer.kt`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/MainActivity.kt`
- Modify: `android/app/src/main/res/layout/activity_main.xml` and `strings.xml`
- Test: `android/app/src/test/java/eu/dracievajko/lenswright/VoiceStudioTest.kt`

**Interfaces:**
- Android Voice tab: record/upload reference, name, language, consent checkbox, emotion selector, default/random/cloned toggle, text field, Generate, output playback.
- Local mode: cloned voice returns `503 voice_cloning_requires_pc` until an on-device backend is bundled. Default/random system voices continue to work.
- Remote/Auto: upload the sample to the selected PC voice endpoint; never upload in Local mode.

- [ ] **Step 1: Write failing mode test**

```kotlin
@Test fun `local mode never forwards voice sample`() {
    val route = VoiceRoute(mode = "local")
    assertFalse(route.shouldForward())
    assertEquals("voice_cloning_requires_pc", route.localUnavailableReason())
}
```

- [ ] **Step 2: Run failing test**

Run: `./gradlew :app:testDebugUnitTest --tests '*VoiceStudioTest' --no-daemon`
Expected: FAIL.

- [ ] **Step 3: Implement UI and routing**

Add the Voice tab with the same tokens/grids as the UI consistency plan. Use MediaRecorder for the sample and SAF for upload. Show a prominent consent checkbox and a note that the sample stays local unless Remote/Auto is selected. Do not show a “cloned” success state if the server returned fixed-voice audio.

- [ ] **Step 4: Run test and build**

Run:
`./gradlew :app:testDebugUnitTest --tests '*VoiceStudioTest' --no-daemon`
`./gradlew :app:assembleDebug --no-daemon`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit. No device screenshot claim without a connected device.

---

### Task 5: Emotion presets and default/random voices

**Files:**
- Create: `pc/unified/voice_presets.py`
- Modify: `pc/unified/media_routes.py`, `pc/webui_unified.html`
- Modify: `android/app/src/main/java/eu/dracievajko/lenswright/VoiceProfile.kt`
- Test: `pc/tests/test_voice_presets.py`

**Interfaces:**
- Presets: `neutral`, `warm`, `cheerful`, `calm`, `serious`, `sad`, `angry`, `whisper`.
- Each preset maps to backend controls; if the backend only supports speed/pitch, expose that and say so.
- Default/random mode picks from the installed fixed voices (Supertonic/Kitten on PC; system TTS on Android) and never requires a reference sample.

- [ ] **Step 1: Write failing preset test**

```python
def test_emotion_presets_are_explicit():
    ids = {p["id"] for p in emotion_presets()}
    assert {"neutral", "cheerful", "sad", "whisper"} <= ids
    assert all(p["applies"] in ("backend", "speed_pitch", "unsupported") for p in emotion_presets())
```

- [ ] **Step 2: Run failing test**

Run: `python -m pytest pc/tests/test_voice_presets.py -q`
Expected: FAIL.

- [ ] **Step 3: Implement presets**

Return the actual mechanism per preset. Do not label speed/pitch changes as emotion if the backend cannot do emotion. Add the selector to PC Voice Studio and Android Voice tab.

- [ ] **Step 4: Run tests**

Run: `python -m pytest pc/tests/test_voice_presets.py -q`
Expected: PASS.

- [ ] **Step 5: Leave uncommitted**

Do not commit.

---

### Task 6: Voice documentation and verification

**Files:**
- Create: `docs/VOICE-STUDIO.md`
- Modify: `README.md`, `pc/README.md`, `android/README.md`, `docs/CHECKLIST.md`

- [ ] **Step 1: Document consent, storage, backend status and limits**

State which backend is verified, which is only planned, what “cloned” means, what happens in Local vs Remote/Auto, and how to delete a profile/sample.

- [ ] **Step 2: Run verification**

```bash
python -m pytest pc/tests -q
cd android && ./gradlew :app:testDebugUnitTest :app:assembleDebug :app:lintDebug --no-daemon
```

- [ ] **Step 3: Report evidence honestly**

If no cloning backend is installed, report the feature as `planned/runtime_missing`, not working. Mark emotions as `backend`/`speed_pitch`/`unsupported` exactly as returned.

- [ ] **Step 4: Leave uncommitted**

Do not commit or push without explicit authorization.
