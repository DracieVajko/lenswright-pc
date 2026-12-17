# SECURITY_AUDIT_REPORT

Date: 2026-12-15
Workspace: `D:\AI\LensWright` (two repositories)
Auditor: autonomous security audit session (Senior AppSec / DevSecOps)

## A. Executive summary

Two independent Git repositories were in scope and both were audited:

| Repository | Stack | Depth |
|---|---|---|
| `LenswrightPC` (`D:\AI\LensWright\LenswrightPC`) | Python 3.12 FastAPI server, single-file WebUI, Rust Axum server + desktop/native apps | Full static, dependency, secrets and manual review; fixes applied |
| `Lenswright` (`D:\AI\LensWright\Lenswright`) | Android (Kotlin/Java/C++), Ktor server, Gradle | Static review, secrets, dependency SBOM, manifest/CI; fixes applied and unit-tested |

No critical remote-code-execution or authentication-bypass issue was found,
but the audit was not empty:

- **High:** CSRF on powerful local API endpoints (PC, both the Python and Rust
  servers) - fixed.
- **High:** 15 advisories in Android runtime dependencies, including two
  CRITICAL BouncyCastle issues, one HIGH Guava issue and one Ktor issue -
  fixed by version constraints, and the rescan reports zero.
- **Medium:** 12 more issues fixed (WebSocket hijacking, FFmpeg filter
  injection, tar traversal, DOCX zip expansion, download URL/argument handling,
  temp-file races, Android arbitrary-file-write paths, Android output path
  prefix bypass).
- One FFmpeg power-user capability remains partially mitigated, and a few
  design-level exposures stay open (see F).

No live credential was found in tracked files or history. Gitleaks' only PC
history hits are synthetic test fixtures that already carry `gitleaks:allow`.

## B. Scan coverage

Tools executed (versions from the binaries):

| Tool | Version | Scope | Result |
|---|---|---|---|
| Gitleaks | 8.30.1 | PC history (73 commits), Android history (450 commits) | PC: 2 hits (test fixtures); Android: 0 |
| Trivy | 0.77.0 | PC and Android filesystems: vuln, secret, misconfig | PC: 30 `filelock` CVEs (fixed), 0 secrets, 0 misconfig; Android: Node dev-tool CVEs only, 0 secrets, 0 misconfig |
| OSV-Scanner | 2.7.1 | `pc/requirements.txt`, `rust/Cargo.lock`, Android CycloneDX SBOM (160 components) | see findings |
| pip-audit | 2.10.1 | `pc/requirements.txt` | 30 `filelock` advisories before, 0 after |
| cargo-audit | 0.23.0 | PC 476 crates, Android 108 crates | 0 vulnerabilities, unmaintained-crate warnings only |
| Bandit | venv | `pc/` except tests/legacy | 310 raw findings, triaged |

Android dependency coverage was produced without a Gradle lockfile by
generating a CycloneDX SBOM from `gradlew :app:dependencies` (160 components)
and scanning it with OSV-Scanner; the same method was used to verify the fixes.

Unavailable or not run (recorded, not faked):

- **Semgrep**: no supported distribution for native Windows and no WSL on this
  machine. Bandit covers Python SAST; Kotlin/Rust were reviewed manually. Gap.
- **Nuclei**: not installed. Dynamic checks were done manually against local
  servers (`127.0.0.1:8111` Uvicorn and the embedded Rust server).
- **Shannon / Strix**: active exploitation agents were not installed or run;
  they require explicit approval and an isolated deployment.
- **Android APK / device runtime**: the app was compiled and unit-tested, not
  installed on a phone.
- Native C/C++ third-party trees were not re-audited; only the app's own JNI
  files were reviewed.

Bandit triage: 1 High (`tarfile.extractall`) was real and is fixed. The 18
`B310` hits were checked: every `urlopen` uses a server-built URL (HuggingFace
API, catalogue URL, fixed TTS/GitHub URLs or a localhost health probe) - no
user-controlled scheme reaches `urlopen`. `B615` (11 HuggingFace downloads
without revision pinning) is F-11. `B105`/`B107` are environment-variable names
and empty defaults, not passwords. The `B110`/`B112`/`B101`/`B603`/`B607` hits
are robustness or list-form subprocess calls without `shell=True`.

## C. Findings summary

| Severity | Initial | Fixed | Remaining |
|---|---:|---:|---:|
| Critical | 0 | 0 | 0 |
| High | 2 | 2 | 0 |
| Medium | 14 | 11 | 3 |
| Low | 7 | 4 | 3 |
| Informational | 6 | 0 | 6 |

Counts are the canonical findings in section D, not raw scanner output.

## D. Detailed findings

### PC product (`LenswrightPC`)

#### F-01 - CSRF on state-changing local API endpoints (HTTP)
- **Severity / confidence:** High / confirmed by code review (no browser exploit executed).
- **Files:** `pc/unified_server.py`, `rust/crates/lw-server/src/lib.rs`.
- **Root cause:** CORS stops a page from reading responses, not from sending a
  form POST. Any website could POST to the local server, which is unauthenticated
  by default and exposes `/v1/ffmpeg/run`, `/v1/update/apply`, `/v1/cleanup`,
  model delete/uninstall and file writes.
- **Remediation:** reject unsafe methods when a browser `Origin` is present and
  does not match the request `Host`; no-Origin clients stay allowed, `null` is
  rejected. `pc/unified/origin_guard.py` and `lw-server/src/origin.rs`.
- **Verification:** `pc/tests/test_auth.py` (5 cases), Rust
  `tests::cross_origin_writes_are_rejected`.

#### F-02 - Cross-site WebSocket hijacking on `/v1/realtime`
- **Severity / confidence:** Medium / confirmed by code review.
- **Files:** `pc/unified/media_routes.py`, `rust/crates/lw-server/src/realtime.rs`.
- **Root cause:** WebSockets are not covered by CORS; with no token, any page
  could open the transcription socket.
- **Remediation:** Origin-vs-Host check before accept/upgrade.
- **Verification:** `test_cross_origin_websocket_is_rejected`,
  `origin::tests::websocket_handshake_checks_origin`, existing realtime tests.

#### F-03 - FFmpeg filter injection through `resize`
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/unified/ffmpeg_tools.py`.
- **Root cause:** `resize` was split on `x` and interpolated into `-vf`, so
  `640x480,drawtext=textfile=C:/secret` added a filter.
- **Remediation:** strict `^\d{2,5}x\d{2,5}$` validation.
- **Verification:** `test_resize_rejects_filter_injection`.

#### F-04 - Tar path traversal in the TTS model download
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/unified/tts_engine.py`.
- **Remediation:** member validation (inside the models dir, no links/devices)
  plus `filter="data"` where supported.
- **Verification:** `pc/tests/test_tts_engine.py`.

#### F-05 - 30 advisories in `filelock 4.2.1`
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/requirements.txt`.
- **Remediation:** `filelock==4.3.0`.
- **Verification:** pip-audit: "No known vulnerabilities found".

#### F-06 - Unbounded DOCX decompression
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/unified/document_extract.py`.
- **Remediation:** refuse document XML over `MAX_DOCX_XML_BYTES` (100 MB).
- **Verification:** `test_oversized_document_xml_is_refused`.

#### F-07 - yt-dlp URL handling
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/unified/ytdlp.py`.
- **Root cause:** any string with `://` (including `file://` and an
  option-shaped `--exec=...://`) was passed as the URL.
- **Remediation:** http(s) only, URL placed after `--`.
- **Verification:** `pc/tests/test_ytdlp.py`.
- **Residual:** SSRF to private services by design (F, item 7).

#### F-08 - Model URL download: unsanitized name, no size cap
- **Severity / confidence:** Medium / confirmed.
- **File:** `pc/unified/model_finder.py`.
- **Remediation:** `_safe_file_name()` and a 64 GB cap
  (`LENSWRIGHT_MAX_MODEL_GB`); partial files are removed on failure.
- **Verification:** `test_model_finder.py`.

#### F-09 - `tempfile.mktemp` race
- **Severity / confidence:** Low / confirmed.
- **File:** `pc/unified/document_extract.py`.
- **Remediation:** `mkstemp` + `os.fdopen`.
- **Verification:** `test_extract_bytes_round_trips_through_a_temp_file`.

#### F-10 - Custom FFmpeg flags are a local file read/write primitive
- **Severity / confidence:** Medium / confirmed, **partially mitigated**.
- **Files:** `pc/unified/media_routes.py`, `rust/crates/lw-server/src/media.rs`.
- **Root cause:** the endpoint intentionally forwards user flags to FFmpeg.
  File-opening filters and extra output tokens can read or write local files.
- **Remediation:** Python rejects `-i`, `movie=`/`subtitles=`/`textfile=`/
  `fontfile=`/`frei0r=`/`ladspa=`, attachment/passlog/filter-script options and
  path-like tokens. CSRF (F-01) removes remote triggering.
- **Verification:** `test_ffmpeg_run_rejects_paths_and_file_filters`.
- **Residual:** the flag grammar stays open (a relative extra output token is
  possible) and the Rust `raw` route keeps the capability. Keep the API on
  loopback or behind `LENSWRIGHT_API_TOKEN`.

#### F-11 - HuggingFace downloads without revision pinning
- **Severity / confidence:** Medium / likely (supply chain).
- **Files:** `pc/download_models.py`, `pc/unified/hf_asr.py`,
  `pc/unified/ocr_engine.py`, `pc/unified/model_finder.py`,
  `pc/diffusion_server.py`, `pc/tools/download_gemma4.py`.
- **Status:** open (Bandit `B615`). Sizes and some SHA-256 values are verified,
  which limits the impact. Recommendation: add a `revision` per model.

#### F-12 - Secrets stored as plain JSON on disk
- **Severity / confidence:** Low / confirmed (local).
- **Files:** `pc/unified/secrets.py`, `rust/crates/lw-native/src/settings.rs`.
- **Status:** partially fixed. The native store's "encrypted" comments were
  corrected and Unix saves are `0600`; the Python file is git-ignored with a
  chmod attempt. Encryption at rest (DPAPI/keyring) remains a recommendation.

#### F-13 - Unmaintained Rust crates
- **Severity / confidence:** Informational.
- **Evidence:** `RUSTSEC-2026-0543` (`chrono`, via `lw-native`) and
  `RUSTSEC-2026-0192` (`ttf-parser`, via `pdf-extract`). No known
  vulnerability and no fixed release; migrate chrono to `time`/`jiff`.

#### F-14 - Gitleaks history hits are synthetic fixtures
- **Severity / confidence:** Informational / false positive.
- Both hits are test literals in `lw-server` (`hf_...`, `sk-...`) from commit
  `dd81ddb9`; the current lines carry `gitleaks:allow`.

#### F-15 - XML parsing of uploaded DOCX
- **Severity / confidence:** Informational / accepted.
- Bandit `B314`. Python 3.12 bundles libexpat >= 2.4 (billion-laughs limits)
  and the input is now size-capped (F-06). `defusedxml` is an optional extra.

### Android app (`Lenswright`)

#### A-01 - API listens on 0.0.0.0 with authentication off by default
- **Severity / confidence:** Medium / confirmed (design decision).
- **File:** `android/app/src/main/java/eu/dracievajko/lenswright/ApiServer.kt`.
- **Evidence:** `embeddedServer(CIO, host = "0.0.0.0", port = 8101)`; the bearer
  gate applies only when `AppConfig.authToken` is set ("Disabled by default").
- **Status:** open. Recommend loopback binding unless LAN mode is enabled, or a
  generated token on first LAN start. Not changed: it alters the product's
  core connectivity behaviour.

#### A-02 - No Origin/CSRF enforcement on the Android API
- **Severity / confidence:** Medium / confirmed.
- **File:** `ApiServer.kt` (the CORS interceptor only added response headers).
- **Remediation:** `OriginGuard.kt` rejects unsafe methods from a foreign
  browser Origin (same-origin/CORS-listed allowed, no-Origin native clients
  allowed, `null` rejected); wired into the Ktor interceptor.
- **Verification:** `OriginGuardTest` (6 tests) and a successful
  `:app:testDebugUnitTest`. Runtime WebSocket behaviour on a device not tested.

#### A-03 - Path traversal in `/v1/ffmpeg/run` temp file names
- **Severity / confidence:** Medium / confirmed.
- **File:** `ApiServer.kt` (upload suffix and `output_ext` were appended to a `cacheDir` file name unchecked).
- **Remediation:** `safeExtension()` in `MediaTools.kt` keeps letters/digits only.
- **Verification:** `SafeExtensionTest`.

#### A-04 - Output path prefix check bypass
- **Severity / confidence:** Medium / confirmed.
- **File:** `ApiServer.kt` (`target.path.startsWith(rootDir.path)`).
- **Root cause:** `...\output-evil\x` starts with `...\output`.
- **Remediation:** compare with `rootDir.path + File.separator`.
- **Verification:** compile + unit suite (route-level test not available).

#### A-05 - Vulnerable Android runtime dependencies
- **Severity / confidence:** High / confirmed by SBOM scan.
- **Evidence (OSV):** `org.bouncycastle:bcprov-jdk15to18 1.72` - 12 advisories
  (2 CRITICAL, 2 HIGH, 8 MODERATE); `bcpkix 1.72` - 2 MODERATE;
  `com.google.guava:guava 32.0.0-jre` - 1 HIGH; `io.ktor:ktor-client-core-jvm 2.3.12` - 1 MODERATE.
- **Remediation:** Ktor `2.3.12 -> 2.3.13`; Gradle constraints
  `guava:33.7.2-android`, `bcprov/bcpkix-jdk15to18:1.85`.
- **Verification:** SBOM regenerated and rescanned: **0 remaining vulnerabilities**
  of 158 components; `:app:testDebugUnitTest` BUILD SUCCESSFUL. BouncyCastle is
  only used by pdfbox-android for encrypted/signed PDFs, which was not
  device-tested.

#### A-06 - DOCX/XLSX zip expansion before the size check
- **Severity / confidence:** Medium / confirmed.
- **File:** `DocumentText.kt`.
- **Root cause:** `zis.readBytes()` allocated a whole expanded entry before
  `MAX_INPUT_BYTES` was checked.
- **Remediation:** chunked `readCapped()` used by the zip reader.
- **Verification:** `DocumentTextTest` (cap while reading).

#### A-07 - `allowBackup` defaults to true
- **Severity / confidence:** Low / confirmed.
- **File:** `AndroidManifest.xml`.
- **Remediation:** `android:allowBackup="false"` (tokens/history no longer enter
  Auto Backup).

#### A-08 - CI actions pinned by tag
- **Severity / confidence:** Low / confirmed.
- **Files:** `.github/workflows/ci.yml`, `release.yml`.
- **Evidence:** `actions/checkout@v5`, `setup-java@v5`, `upload-artifact@v4`,
  `softprops/action-gh-release@v2` in a workflow with `contents: write` and
  signing secrets.
- **Remediation:** all four pinned to full commit SHAs with the tag in a comment.

#### A-09 - Model download name and target containment
- **Severity / confidence:** Low / confirmed.
- **File:** `ModelDownloader.kt`.
- **Remediation:** `safeFileName()` for URL-derived names and a canonical-path
  check that the download target stays inside the staging directory.

#### A-10 - Tokens in plain SharedPreferences
- **Severity / confidence:** Low / confirmed.
- **Files:** `AppConfig.kt` and its persistence.
- **Status:** open. Recommend EncryptedSharedPreferences/Keystore. Backup is now
  disabled (A-07), which removes the easiest exfiltration path.

#### A-11 - JNI `NewByteArray` size computed in 32-bit int
- **Severity / confidence:** Low / potential.
- **File:** `android/app/src/main/cpp/realesrgan_jni.cpp`.
- **Evidence:** `static_cast<jsize>(ow) * oh * 3` can overflow for absurd tile
  sizes before `to_pixels` writes. Tile sizes come from Kotlin and are bounded,
  so it is not reachable from the API today. Recommended: compute in `jlong`
  and reject values over `INT32_MAX`.

#### A-12 - Vulnerable Node packages in `.opencode` dev tooling
- **Severity / confidence:** Informational.
- **Evidence:** Trivy on `.opencode/package-lock.json`: `cross-spawn 7.0.6`,
  `effect 4.0.0-beta.83`, `toml 4.3.0`. This is agent tooling, not the app.
  Updating it could break the user's OpenCode setup, so it was left untouched.

#### A-13 - Unmaintained Rust crate in the Android repo
- **Severity / confidence:** Informational.
- `ttf-parser 0.25.1` via `pdf-extract` (108 crates scanned, no vulnerabilities).

#### A-14 - Cleartext traffic enabled
- **Severity / confidence:** Informational / accepted.
- `android:usesCleartextTraffic="true"` is required by the local HTTP API and
  LAN remote mode. Keep it scoped to Lenswright's own hosts.

## E. Changes implemented

PC repository (`LenswrightPC`):

- `pc/unified_server.py` - Origin guard middleware.
- `pc/unified/media_routes.py` - WebSocket Origin check; FFmpeg flag blocklist.
- `pc/unified/ffmpeg_tools.py` - strict resize validation.
- `pc/unified/tts_engine.py` - safe tar extraction.
- `pc/unified/document_extract.py` - bounded DOCX read; `mkstemp`.
- `pc/unified/ytdlp.py` - http(s)-only URLs, `--` separator.
- `pc/unified/model_finder.py` - safe download name, size cap, cleanup.
- `pc/requirements.txt` - `filelock==4.3.0`.
- `rust/crates/lw-server/src/lib.rs`, `realtime.rs` - Origin middleware and
  WebSocket check; new `origin.rs`.
- `rust/crates/lw-native/src/settings.rs` - honest comments, `0600` on Unix.
- Tests: `test_auth.py`, `test_ffmpeg_tools.py`, `test_model_finder.py`,
  `test_ytdlp.py` extended; `test_document_extract.py`, `test_tts_engine.py`
  added.

Android repository (`Lenswright`):

- `ApiServer.kt` - Origin guard, `safeExtension`, output path separator check.
- `OriginGuard.kt` (new) + `OriginGuardTest.kt`.
- `MediaTools.kt` - `safeExtension`; `SafeExtensionTest.kt`.
- `ModelDownloader.kt` - safe file name, canonical containment.
- `DocumentText.kt` - capped zip reads; `DocumentTextTest.kt` extended.
- `OutputStore.kt` - sanitized extension, `deleteByPath` containment.
- `AndroidManifest.xml` - `allowBackup="false"`.
- `app/build.gradle.kts` - Ktor 2.3.13; Guava/BouncyCastle constraints.
- `.github/workflows/ci.yml`, `release.yml` - actions pinned to SHAs.

No other dependency was changed. No commit or push was made by this audit
before the final commit requested by the user. The Android working tree also
contains unrelated UI work from a parallel session; it is left as authored.

## F. Remaining risks

1. **F-10 residual:** custom FFmpeg flags stay powerful. Keep the API on
   loopback or set `LENSWRIGHT_API_TOKEN` before LAN exposure.
2. **F-11:** unpinned HuggingFace revisions.
3. **F-12:** plaintext secrets at rest.
4. **A-01:** the Android API is LAN-reachable and unauthenticated by default.
   This is the largest unfixed exposure and needs a product decision.
5. **A-10:** tokens in plain SharedPreferences.
6. **A-11:** theoretical JNI arithmetic overflow.
7. SSRF by design in URL-fetch features (yt-dlp, direct model URLs): any
   http(s) host, including private addresses, is fetched. Restrict at the
   network layer if the server is exposed to untrusted clients.
8. Not tested: Android device runtime, APK, real ROCm/DirectML GPU paths,
   Linux/macOS builds, active exploitation.

## G. Verification

Executed on this machine (exact results):

```text
# PC product
pytest pc/tests -q                    -> 433 passed, 11 skipped, 0 failed
cargo test -p lw-server               -> 97 passed, 0 failed
cargo test -p lw-native               -> 3 passed, 0 failed
cargo check -p lw-desktop             -> passed
pip-audit -r pc/requirements.txt      -> No known vulnerabilities found
cargo audit --file rust/Cargo.lock    -> 0 vulnerabilities, 2 unmaintained warnings
gitleaks detect (PC, 73 commits)      -> 2 hits, both synthetic test fixtures
gitleaks detect (Android, 450)        -> 0 leaks
trivy fs (PC)                        -> 30 CVEs (filelock, fixed), 0 secrets, 0 misconfig
osv-scanner (requirements + lock)     -> filelock (fixed), torch resolution, 2 unmaintained
bandit pc                            -> 310 raw, triaged; 1 High fixed, B615 open

# Android app
gradlew :app:testDebugUnitTest        -> BUILD SUCCESSFUL, 187 tests, 0 failures
osv-scanner (Android SBOM, before)    -> 15 advisories (BC, Guava, Ktor)
osv-scanner (Android SBOM, after)     -> 0 advisories (158 components)
cargo audit --file rust/Cargo.lock    -> 0 vulnerabilities, 1 unmaintained warning
workflow YAML parse                  -> ci.yml and release.yml valid
```

Manual dynamic check (PC): Uvicorn on `127.0.0.1:8111` answered `/health`,
`/v1/settings`, `/v1/update/check` and `/webui` with 200; a cross-origin POST
probe returns 403 with the new guard. The Rust desktop server was run with
`--serve-only` and answered the same routes.

## H. Recommendations

1. Decide the Android exposure model: loopback by default or a generated
   bearer token when the LAN server starts.
2. Add revision pins for HuggingFace models and verify hashes where available.
3. Encrypt local secrets (DPAPI on Windows, Keystore/EncryptedSharedPreferences
   on Android, keyring/libsecret on Unix).
4. Keep Semgrep in CI on Linux (it cannot run on native Windows) and gate
   Critical/High findings.
5. Replace the free-form FFmpeg flags UI with an allowlisted option set.
6. Update or isolate the `.opencode` Node tooling.
7. Re-run this audit on a device for the Android runtime paths.
