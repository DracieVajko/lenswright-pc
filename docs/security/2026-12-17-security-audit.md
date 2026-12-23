# Security Audit Report

**Workspace:** `D:\AI\LensWright\LenswrightPC` (Lenswright PC)
**Branch / HEAD at audit start:** `ui/bonsai-look` / `bad1d25`
**Date:** 2026-12-17

## A. Executive summary

Lenswright PC is a local-first AI server: a Rust API/desktop app
(`rust/`, axum) and a Python FastAPI server plus WebUI (`pc/`). Its threat
surface is a loopback/LAN HTTP API that loads models, runs local inference
subprocesses and writes files.

The audit found **one high-severity issue** (server-side request forgery in
`POST /v1/models/add`), **two medium** issues in the bearer-token layer, and
several low/informational hardening items. All confirmed issues were fixed in
place with regression tests. Dependency scans found no reachable
vulnerability: the one HIGH advisory (torch checkpoint RCE) is already
mitigated by `torch.load(..., weights_only=True)`, and the test-only pytest
advisory was fixed by a version bump.

Existing strengths: output paths are strictly validated, ffmpeg flags are
allow-listed, uploads are size-capped, the WebUI escapes user data, and
cross-origin writes are rejected.

## B. Scan coverage

| Tool | Version | Mode | Result |
|---|---|---|---|
| gitleaks | 8.30.1 | files + 98-commit git history | 2 hits, both false positives (test fixture `hf_abcdefgh1234` already annotated `gitleaks:allow`, and the `hf_token` JSON field name). No real secret. |
| semgrep | latest | `p/rust`, `p/python`, `p/secrets` | 55 findings, all INFO (temp-dir, current-exe, unsafe-usage). No ERROR-severity rule matched. |
| trivy | latest | `fs` (vuln, misconfig) | 0 vulnerabilities, 0 misconfigurations, 0 secrets |
| cargo-audit | 0.23.0 | Rust deps | 3 unmaintained crates (chrono, paste, ttf-parser), 0 vulnerabilities |
| osv-scanner | latest | `Cargo.lock`, `requirements.txt` | pytest 8.4.1 (test-only), pygments 2.9.0 (venv), torch 2.9.1, chrono/paste/ttf-parser |
| nuclei | — | — | **Unavailable** (not installed); no dynamic template scan was run |

Excluded: `pc/.venv`, `rust/target`, `data/`, `models/`, `.tools/` (build output,
vendored dependencies, model weights - not source).

## C. Findings summary

| Severity | Initial | Fixed | Remaining |
|---|---|---|---|
| Critical | 0 | 0 | 0 |
| High | 1 | 1 | 0 |
| Medium | 2 | 2 | 0 |
| Low | 2 | 2 | 0 |
| Informational | 3 | 1 | 2 |

Dependency advisories: 1 HIGH (torch, not reachable), 1 MODERATE test-only
(pytest, fixed), 1 MODERATE venv-only (pygments, not shipped), 3 unmaintained
crates (accepted).

## D. Detailed findings

### SEC-01 - HIGH - SSRF in `POST /v1/models/add` (FIXED)
- **Files:** `rust/crates/lw-server/src/models.rs`, `lib.rs`
- **Root cause:** the URL branch only checked the `http(s)` scheme; the server
  later fetches the URL with curl during install and stores the response.
  Loopback, private-network and link-local targets (including the cloud
  metadata address `169.254.169.254` and the server's own `/v1/settings`)
  were accepted.
- **Evidence:** before the fix, `{"url":"http://127.0.0.1:8767/health"}` was
  added successfully (HTTP 200).
- **Remediation:** new `validate_download_url()` rejects loopback, private,
  link-local, unspecified and broadcast IPv4/IPv6 literals, `localhost`,
  `*.localhost`, `*.local`, `*.internal`, userinfo tricks (`evil@localhost`)
  and non-http(s) schemes. Covered by `download_url_rejects_local_targets`.
- **Residual risk:** a public hostname that resolves to a private address
  (DNS rebinding) is not caught; the fetch layer would need to re-validate the
  resolved IP.

### SEC-02 - MEDIUM - Non-constant-time bearer-token comparison (FIXED)
- **Files:** `rust/crates/lw-server/src/auth.rs`
- **Root cause:** `provided != expected` short-circuits on the first differing
  byte, leaking the matching prefix length through timing.
- **Remediation:** `constant_time_eq()` (XOR accumulation over equal-length
  inputs) with a unit test.

### SEC-03 - MEDIUM - LLM provider key used as the server API token (FIXED)
- **Files:** `rust/crates/lw-server/src/auth.rs`, `settings.rs`
- **Root cause:** `token_from_settings()` read `llm.api_key`. Configuring an
  LLM provider silently enabled API auth, and the provider credential became a
  login credential for the server.
- **Remediation:** a dedicated `api_token` secret (masked `****1234`, cleared
  with an empty string, round-trips like the other secrets). The LLM key no
  longer authenticates anything. Covered by settings tests.

### SEC-04 - LOW - Shell re-parsing in `open_target` (FIXED)
- **Files:** `rust/crates/lw-server/src/lib.rs`
- **Root cause:** `cmd /C start "" <path>` lets cmd.exe re-parse the path.
  Output names are sanitized today, so it was not exploitable, but any future
  unsanitized name would become command injection.
- **Remediation:** `ShellExecuteW` (no shell), keeping `explorer.exe` for
  folders.

### SEC-05 - LOW - CI workflow lacked least-privilege permissions (FIXED)
- **Files:** `.github/workflows/rust.yml`
- **Remediation:** `permissions: contents: read` added (matches `python.yml`).

### SEC-06 - INFORMATIONAL - Auth is off when no token is configured (ACCEPTED, WARNED)
- **Files:** `rust/crates/lw-server/src/auth.rs`
- With `listen_lan` and no token, `/v1/*` stays open (same default as the
  Python server). A startup warning now says how to require auth. Setting
  `LENSWRIGHT_API_TOKEN` or the `api_token` secret enforces it.

### SEC-07 - INFORMATIONAL - WebSocket auth only accepts a Bearer header (ACCEPTED)
- The `/v1/realtime` handshake does not accept the WebUI cookie or the
  loopback exemption the HTTP middleware has. A browser WebSocket cannot set
  an Authorization header, so the WebUI realtime path needs a token cookie or
  the loopback exemption. Documented, not changed (behaviour change needs a
  product decision).

### SEC-08 - INFORMATIONAL - Secrets file permissions (ACCEPTED)
- `secrets.json` is chmod 0600 on unix; on Windows it inherits the `%APPDATA%`
  ACL. Acceptable for a per-user install.

### DEP-01 - MODERATE (test-only) - pytest 8.4.1 tmpdir advisory (FIXED)
- `GHSA-6w46-j5rx-g56g`; `pc/requirements-test.txt` now pins `pytest==9.2.0`.
  Not part of the runtime.

### DEP-02 - HIGH - torch 2.9.1 checkpoint RCE (NOT REACHABLE)
- `GHSA-63cw-57p8-fm3p` affects `torch.load` on untrusted files. The only call
  site, `pc/unified/upscale.py:153`, already uses `weights_only=True`, which
  is the documented mitigation. No change needed; keep it that way.

### DEP-03 - INFORMATIONAL - Unmaintained crates (ACCEPTED)
- `chrono`, `paste`, `ttf-parser` are unmaintained but have no advisory that
  affects their use here; they are transitive dependencies of egui and the
  HTTP stack. Track upstream replacements.

## E. Changes implemented

| File | Change |
|---|---|
| `rust/crates/lw-server/src/models.rs` | `validate_download_url()` + SSRF test |
| `rust/crates/lw-server/src/auth.rs` | constant-time compare, dedicated `api_token`, LAN warning, tests |
| `rust/crates/lw-server/src/settings.rs` | `api_token` masked secret + test |
| `rust/crates/lw-server/src/lib.rs` | `ShellExecuteW` instead of `cmd /C start` |
| `rust/crates/lw-cli/src/main.rs`, `lw-native/src/lib.rs` | call-site type fix for `serve(..., String)` |
| `.github/workflows/rust.yml` | least-privilege `permissions` |
| `pc/requirements-test.txt` | `pytest==9.2.0` |

No dependency tree was upgraded beyond the test-only pytest pin. No git
history was rewritten. Nothing was committed or pushed.

## F. Remaining risks

- DNS rebinding on model download URLs (see SEC-01 residual risk).
- 4 GB default upload cap (`LW_MAX_UPLOAD_BYTES`): a unauthenticated LAN client
  could fill the disk with spooled uploads. Set a token or a smaller cap.
- WebSocket credential policy differs from HTTP (SEC-07).
- No dynamic scan: nuclei was unavailable and no active exploitation was run.
- The Android repository (`DracieVajko/lenswright-android`) is a separate workspace and
  was not part of this audit.

## G. Verification

| Check | Result |
|---|---|
| `cargo test -p lw-moe -p lw-gguf -p lw-mmap -p lw-engine -p lw-server -p lw-native -p lw-cli -p lw-gui` (Windows) | all suites pass (160 tests) |
| `python -m pytest tests` (pc, with pytest 9.2.0) | 433 passed, 8 skipped |
| `cargo audit` after changes | unchanged (3 unmaintained, 0 vulns) |
| semgrep on `lw-server/src` after changes | no ERROR findings |
| gitleaks on `lw-server/src` after changes | no leaks |

## H. Recommendations

1. Set `LENSWRIGHT_API_TOKEN` (or the `api_token` secret) whenever `listen_lan`
   is enabled, and lower `LW_MAX_UPLOAD_BYTES` if 4 GB is unnecessary.
2. Resolve the download hostname at fetch time and reject private addresses
   (closes the DNS-rebinding gap).
3. Decide the WebSocket credential policy (cookie vs loopback) and add a test.
4. Install nuclei and run non-intrusive templates against a locally started
   server when dynamic testing is wanted.
5. Run the same audit against the Android repository separately.
