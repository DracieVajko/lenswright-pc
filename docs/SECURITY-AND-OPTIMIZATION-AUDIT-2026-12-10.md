# Security and optimization audit (2026-12-10)

Scope: the Android repo (`lenswright`) and the PC repo (`lenswright-pc`).
Read-only analysis first; only the changes listed under **Applied in this pass**
were made. No model weights were loaded for this audit.

## 1. Desloppify scores

| Repo | Overall | Objective | Strict | Verified | Notes |
|---|---:|---:|---:|---:|---|
| Android | 80.6 | 98.2 | 79.0 | 92.0 | 1,125 files / 680k LOC; 354 in-scope open findings; 58 wontfix |
| PC | 23.3 | 93.3 | 23.3 | 93.3 | 29 files / 10k LOC; 111 open; subjective dimensions unassessed |

PC's strict score is dominated by the fact that the 20 subjective dimensions
have never been reviewed (75% of the score); its mechanical detectors are at
93.3. Android has a real queue of 15 subjective items and 73 review work items.

Largest Android subjective gaps: API coherence 70.0%, elegance 70.7%, error
consistency 71.5%, type safety 64.0%. The main structural concentration is
`android/app` (317 items), mostly large-file/split candidates
(`MainActivity.kt` 4,300 lines, `ApiServer.kt` 3,567 lines). These are
maintainability findings, not runtime costs.

PC file-health gap: 80.7% with 8 structural items; the largest Rust files are
`lw-server/src/lib.rs` (2,210 lines) and `models.rs` (668 lines). Mechanics are
otherwise healthy: duplication 98.2%, security 100%, test health 98.4%.

The next full desloppify cycle would be a separate refactor task. This audit
did not pretend to clear 184 findings in one pass.

## 2. Security scan

### Secrets

- `gitleaks` history scan: Android **0** findings; PC **2** findings, both
  synthetic test fixtures (`hf_...` and `sk-...` strings in `lw-server` tests).
  Inline `gitleaks:allow` comments now mark those fixtures.
- Current tracked text: **0** key-like values outside tests. The local
  `android/keystore.properties` and `android/local.properties` contain signing
  and SDK paths; both are git-ignored, untracked and must stay that way.
- `android/app/src/main/cpp/third_party/` and `android/third_party/` trigger
  generic-api-key heuristics in a worktree scan; they are vendored sources,
  ignored by git, and were not committed.
- No user API keys, HF tokens, passwords or keystore values were found in
  tracked files.

### Personal addresses and paths

A tracked-file scan for RFC1918 addresses, Windows user paths and known
keystore paths found **0** remaining after this pass. Sanitised files include
`AppConfig.kt`, `MainActivity.kt`, `activity_main.xml`, the Lenswright skill,
`RELEASE.md`, endpoint tests, PC checklists and operations docs. Examples now
use `your-pc`, `<pc-ip>`, `<phone-ip>`, `<tailscale-ip>`, `<repo>` and
`<keys-dir>`.

Residual risk: the public git history still contains older commits with
private addresses and user paths (18 Android commits, 2 PC commits by
`git log -G`). Removing them requires a history rewrite and a force-push; that
needs explicit approval because it changes every commit hash.

### safe-anything

Android: **1 medium** finding, `android:usesCleartextTraffic="true"`. This is
intentional for the LAN/localhost API; the server should require
`LENSWRIGHT_API_TOKEN` outside a trusted LAN and clients should use HTTPS when
they can. It is not a hidden key leak.

PC after fixes: **23 findings, no high/critical**:
- 20 medium XSS heuristics, mostly `innerHTML` assignments that already wrap
  user fields in `esc()` or concatenate static markup. The unescaped legacy
  status/error interpolation in `pc/legacy/webui.html` was fixed.
- 1 medium `filelock 4.2.1` advisory set and 1 low `torch 2.12.1+cu130`
  advisory in `pc/requirements.txt`. Upgrading PyTorch is a separate,
  GPU-build-sensitive task; pin a patched filelock first.
- 1 medium `ttf-parser 0.25.1` unmaintained advisory pulled by the PDF/print
  stack; no known exploit path in the current text-extraction use.

Rust dependency security fixed in this pass:
- `zip` 2.6.1 -> 9.9.0 (critical parser/extraction advisories removed);
- `pdf-extract` 0.7 -> 0.12.1, pulling `lopdf` 0.34 -> 0.42.0 (high stack
  overflow advisory removed).

`cargo test`: **124 tests, 0 failures** after the upgrade.

### APK signing and hardening (REA)

- APK: 101,956,929 bytes, SHA-256
  `ca3878c824f421f4db10862f98736bafbffde9038d3d6a22f69305e0750decee`.
- REA `inspect-apk-signature`: v2 scheme present with one signer, certificate
  SHA-256 `4adbef81...`; v1/v3/v3.1 absent; no rotation lineage or source
  stamp; declared content digest matches the current bytes. v2-only is valid
  for the app's minSdk 29, but v3/v3.1 should be enabled before a future key
  rotation.
- REA `inspect-binary-hardening` on `liblwllama.so`: NX, RELRO, stack
  protector, FORTIFY and stripped are enabled; AArch64 BTI/PAC is disabled.
  Enabling `-mbranch-protection=standard` for the native target is a cheap
  follow-up, but it needs a full rebuild and a device run.
- REA `inspect-native-exports`: 9,265 arm64 exports, issue count 0. The llama
  symbol table is visible because the library is not symbol-hidden; this is
  expected for a JNI/llama build and is not a secret leak.
- REA `inspect-rust-binary`: the Windows `lw.exe` has no cargo-auditable
  `.dep-v0` section, so dependency evidence comes from `Cargo.lock` and
  `safe-anything`, not from the binary.

REA evidence IDs: APK signature
`ev_2fd2b0e6ec2ca363689f27cf3e9864a6db65ec2dbdd6583b32e3a581df13e55c`;
native exports
`ev_c7009c991faaffb89dc27db6d57c03184a63b2472fe8fd92f97842d0a128f2c1`;
hardening
`ev_6a46de4e4c26e3c0374719a67f1293cbc83bd085627bf200e45e43e193337d4b`;
Rust binary
`ev_8e0f67123e732e4da196735707ee4c6f52775d0d235670d72dd85f506a3e453b`.
No signature is verified: the APK evidence establishes declared structure and
digest self-consistency, not authenticity.

## 3. Memory and CPU findings

### Android

- The largest resident costs are model weights and native engines, not Kotlin:
  `libsd.so` 51 MB, `libffmpeg.so` 15 MB, `libllamomni.so` 7.3 MB,
  `liblwllama.so` 7.6 MB, plus downloaded GGUFs and ONNX sessions.
- The local chat engine is resident by design; it avoids the previous
  per-message CLI reload. The remaining CPU hotspot is that `nativeGenerate`
  clears the KV cache and re-processes the whole prompt every turn.
- `ApiServer` has a 512 MB declared-request cap but still uses
  `part.provider().readBytes()` on several upload routes. A large audio or
  document request is held in Java heap, and image endpoints then base64 the
  same bytes, roughly doubling peak memory.
- `MainActivity` reads picked images with `readBytes()` and base64-encodes
  them for caption/upscale/inpaint. There is no resize before upload.
- The 45 s idle unload and low-memory release path already exist for image,
  audio, VLM, OCR and upscaler engines. The local chat model is not covered by
  that idle policy.
- `LlmPlanner` correctly uses a 6.65 GB safe budget on the 11.08 GB phone and
  limits threads to 6 on 8 cores. Thread count is not yet thermal-aware.

### PC

- `lw-server` already uses Rust, streaming child processes and bounded job
  history; no Python service is involved on the optimized path.
- `media::Upload` previously stored `field.bytes().to_vec()` in a `Vec<u8>`:
  one full copy of every upload. It now stores `axum::body::Bytes` directly,
  removing that copy. Uploads are still whole-body in memory; streaming to a
  temporary file is the next step.
- `lw-server` has no explicit `DefaultBodyLimit` layer, so the axum default
  limits large multipart bodies; a configurable cap plus temp-file streaming
  is needed if large video/audio uploads are a product requirement.
- `generate_les` reads the entire llama.cpp log with `read_to_string`; a log
  tail with seek would avoid reading megabytes for a 1 KB diagnostic.
- Image/document decoding still materializes `Vec<u8>`/`Bytes` in memory; the
  same streaming/temp-file rule applies.

## 4. Recommendations, in priority order

### P0 - measurable runtime wins

1. **KV prefix reuse in `lw_llama_jni`.** Keep the previous prompt token IDs
   and call `llama_memory_seq_rm(seq 0, common_prefix, -1)` instead of
   `llama_memory_clear` every turn; decode only the new suffix and append
   generated tokens to the cached prefix. Fall back to a full clear when the
   model's memory implementation rejects `seq_rm`. This is the largest chat CPU
   win because it removes repeated prompt processing, especially on 2k-8k
   contexts.
2. **Stream uploads, never `readBytes()` them into the heap.**
   PC: write multipart parts to a temp file and pass the path to FFmpeg; set
   an explicit `LW_MAX_UPLOAD_BYTES` (`DefaultBodyLimit`). Android: add
   per-route caps (audio 100 MB, image 32 MB, document 32 MB) and stream to
   cache files; resize images before base64. This is the largest avoidable
   Android heap spike.
3. **Add an idle/TTL unload for the local chat model.** Reuse the existing
   45 s engine-release loop or a 5-minute chat TTL; unload `lwllama` when the
   screen has been idle and no generation is running. Weights are 0.5-9 GB,
   so this is the biggest idle-RAM saving.

### P1 - architecture and Rust candidates

4. **Share a Rust `lw-doc` core with Android.** The PC already has
   `zip`/`pdf-extract` document logic. A small Rust JNI library for PDF text
   and ZIP-based DOCX/PPTX/XLSX extraction would replace PDFBox/Java heap on
   large documents and remove duplicated parsing logic. Keep Kotlin for the
   Android SAF/UI layer and for PDF/DOCX creation (the output path is small).
   Do not rewrite the llama.cpp/ONNX/MediaCodec kernels.
5. **Thermal-aware thread count.** Read `PowerManager.currentThermalStatus`
   before load and generation; cap at 4 threads under `MODERATE` and 2 under
   `SEVERE`, then return to 6 when the device cools. Add a benchmark toggle so
   the 0.5B/9B curves can be measured.
6. **Use the mmap residency design on Android.** `lw-mmap` already implements
   `WillNeed`/`DontNeed` advice on PC. The Android equivalent needs the mapping
   base from `/proc/self/maps` (or a forked llama loader) so the next layer can
   be prefetched and the previous layer released in low-memory/offload modes.
   Measure page-fault time before claiming a win.

### P2 - smaller wins and hygiene

7. **PC log tail:** seek to the last 64 KB instead of `read_to_string` for
   engine diagnostics.
8. **Legacy/duplicate stacks:** the PC repo still contains a Python app and a
   Rust server; this is maintenance duplication, not a runtime issue. Decide
   the long-term owner before adding features to both.
9. **APK size:** ML Kit OCR contributes 11 MB of native code; a Play-services
   unbundled recognizer would cut the APK but break offline OCR. `libsd.so`
   (51 MB) is the larger target if image generation is optional.
10. **Python dependencies:** upgrade `filelock` now; upgrade `torch` only with
    a tested CUDA/CPU matrix because the GPU build is environment-specific.
11. **Native hardening:** add `-mbranch-protection=standard` to the Android
    native build after a device benchmark; enable APK v3/v3.1 signing before
    any future signing-key rotation.

## 5. Rust rewrite verdict

The kernels are the wrong place to rewrite: llama.cpp/ggml, ONNX Runtime,
MediaCodec, NCNN and FFmpeg are already native and tuned. Rewriting them in
Rust would add maintenance and risk without a measured CPU win.

The worthwhile Rust boundary is **I/O and document parsing**:
- PDF/DOCX/ZIP extraction (shared PC/Android `lw-doc`);
- streaming upload/spool and archive handling;
- GGUF/catalogue inspection only if a measured parse is hot (it is not today:
  the Android header parse is one-time and small).

Do **not** port the Kotlin GGUF header parser or `LlmPlanner` to Rust: the JNI
marshalling and extra `.so` would cost more than the milliseconds saved.

## 6. Applied in this pass

- `zip` 9.9.0, `pdf-extract` 0.12.1, `lopdf` 0.42.0; 124 PC tests pass.
- PC `Upload` now holds `axum::body::Bytes` and no longer copies the body.
- Legacy web UI escapes model names and error text.
- Test-fixture tokens are marked `gitleaks:allow`; the `_ENV_MAP` env name and
  synthetic `sk-...` fixture are marked `safe-anything:ignore`.
- Tracked docs/UI hints/tests had private addresses, user paths and the
  keystore path replaced with placeholders.
- `.desloppify/` and `scorecard.png` are ignored in the PC repo.
- Android code/tests were not changed for the scan except the placeholder
  sanitisation; 169 Android JVM tests remain the baseline.

## 7. Verification commands used

```text
desloppify --lang rust scan --path <pc-repo>
desloppify --lang kotlin scan --path <android-repo>
safe-anything <repo> --offline --json
safe-anything <repo> --json
gitleaks detect --source <repo> --redact --no-git
gitleaks detect --source <repo> --redact
rea inspect-apk-signature <apk>
rea inspect-native-exports <liblwllama.so>
rea inspect-binary-hardening <liblwllama.so>
rea inspect-rust-binary <lw.exe>
```

No private key, token, password, private IP or user path is reproduced in this
document.
