# Security review — 2026-12-02

Static review of the Lenswright repository and the local OpenCode skill setup.
No untrusted skill, plugin, or MCP server was executed during the audit.

## Scope

- This repository (PC server, WebUI, Android app)
- The local OpenCode config, skills and custom tools directory
- The local skill instruction source directory
- Not in scope: live penetration testing, production data, on-device Android
  runtime, and any remote service not named here.

## Tools

- `safe-anything` 1.0.2 (repository and skill folders)
- SkillSpector and SkillEvaluator (static skill scans)
- Semgrep (`p/python`) and Gitleaks (repository)
- `pytest` and the Android Gradle build for verification

## Fixed

| Severity | Finding | Fix |
|---|---|---|
| High | Wildcard CORS on the unified PC API let any website read local API responses. | Trusted-host allowlist + default-deny CORS. Browser origins opt in with `LENSWRIGHT_CORS_ORIGINS`; extra hosts with `LENSWRIGHT_ALLOWED_HOSTS`. Tests in `pc/tests/test_auth.py`. Semgrep is clean. |
| Medium | Stored XSS in the WebUI Tasks list (task name/id/schedule inserted into `innerHTML` and inline handlers). | Fields escaped, actions delegated through `data-task-*`, IDs URL-encoded. Regression test in `pc/tests/test_webui_unified.py`. |
| Critical/High | `certifi`, `filelock`, `pillow`, and `setuptools` had known CVEs. | Pins raised to `certifi==2026.10.18`, `filelock==4.2.1`, `pillow==13.0.0`, `setuptools==84.1.0`. |
| Critical | PC scheduled tasks logged “would transcribe” but `delete_source` deleted the originals. | Scheduler now calls the real transcription/LLM callbacks, writes the transcript, and deletes only files whose transcript was saved. Regression tests in `pc/tests/test_task_scheduler.py`. |
| High | PC image, batch, and Whisper fallbacks returned HTTP 200 with placeholder/stub content. | All fallbacks now return honest `503 will-not-load` with the engine reason. |
| High | External-LLM failures echoed the user's input as a successful answer. | Strict mode raises `ProviderUnavailable`; chat/text endpoints return 503. Transcription post-processing marks `+llm-degraded`. |
| High | Android bearer-token interceptor returned 401 but did not stop the route. | Calls `finish()` after the 401. Remote PC requests and `PcModelClient` now send the configured bearer token. |
| High | JNI use-after-free in the Real-ESRGAN load failure log. | Log before `ReleaseStringUTFChars`; release exactly once on both paths. |
| High | Vulkan-to-CPU retry left `isReady=false`; LCM/SmolVLM failures had empty/stale `lastError`. | `load()` restores readiness; `ensureReady()` and `caption()` set specific errors. |
| High | Android image routes loaded engines without `ModelManager.switchTo()`. | Generation, edit, inpaint, outpaint, and batch routes now enter through the residency gate. |
| Medium | Whisper segment failures were parsed as empty successful transcripts. | Error/stub strings now raise a 503; `hasModel()` replaces the native-library flag for idle unload. |
| Medium | `SherpaOnnxLib` advertised readiness while transcription was a TODO. | `init()` now returns false with an explicit “not implemented” error. |
| High | SmolVLM and Real-ESRGAN native calls could race `release()` and free a context/net under an in-flight caption or upscale. | Native calls, init, and release are synchronized; readiness is volatile; memory-trim release runs off the Android main thread. |
| Medium | KittenTTS accepted `speed`/`fmt` but ignored both, and the speech route could label WAV bytes as MP3. | `speed` is passed to `KittenTTS.generate`; the unused format argument is gone; the route always returns `audio/wav`. |
| Medium | `unified_server.py` and `media_routes.py` kept duplicate request models whose defaults had drifted. | Deleted the five unused copies; one definition per request body remains. |
| Low | Auth docs still claimed the servers had no token gate, and the WebUI had low-contrast status text and images without alt text. | Auth docs describe the optional bearer gate; the WebUI now passes Lighthouse accessibility/SEO at 100. |

## Second pass (API/contract hardening)

- Inpaint and harmonize no longer return the unchanged image on engine failure;
  they return an honest `400` for bad input and `503` when no engine can run.
- The default transcription JSON stores a real output descriptor; batch
  transcription stores each file and the combined result.
- Chunk failures raise instead of embedding `[ERROR: ...]` inside a successful
  transcript; document extraction returns `422` when no text was extracted.
- Android local GET/POST/multipart and live WebSocket/HTTP clients send the
  bearer token. The WebUI uses a `SameSite=Strict` cookie so `<img>`, download
  links and the realtime socket pass the gate without a token in the URL.
- The autostart runner defaults to loopback and records the installer's host
  choice; `-Remote` remains an explicit opt-in.
- Scheduled transcription enters the single-resident gate, and the gate's
  loading state is now set around the real cold load.
- Real-ESRGAN rejects non-4x weights and validates every tile's byte count.
- `LENSWRIGHT_LLM_*` is registered as an `AIClient` provider so action
  extraction sees the same settings as post-processing; the missing `time`
  import in `ai_client.py` is fixed.

## Reviewed false positives

- **Hardcoded-secret hits** in README/docs and the `prism`/`lenswright` skills are
  the documented `not-needed` placeholder. `pc/unified/secrets.py` maps config
  keys to environment-variable names.
- **`innerHTML` hits** are `esc()`-guarded or static; the one real task renderer
  was fixed. The two `pc/legacy/webui.html` hits are in a prototype that the
  server does not serve.
- **`brainstorming`** writes a static tombstone message; its SHA-1 is the
  required RFC 6455 WebSocket accept-key hash.
- **SkillSpector high-risk hits** reviewed and dismissed:
  - `android-adb-control` builds a sanitized environment for `bash -n`; it does
    not print or transmit it.
  - `editor-v1` sends `EV1_CONTACT_UA` as a Wikimedia contact User-Agent, not a
    credential.
  - `higgsfield` stores a CI repository secret in a chmod-600 file; it is not a
    runtime skill.
  - `deep-research`, `impeccable`, `building-mcp-servers`, and `cad` hits are
    hidden HTML comments, anti-refusal prose, or partial-reference warnings.
  - `wordpress-pro` high hits are WordPress block comments (`<!-- wp:... -->`)
    and a `remove_action` snippet, not instructions.
  - `agent-skill-security-audit` flags itself because its checklist contains the
    phrases it is auditing for.

## Accepted risks

- **Android cleartext traffic** is required by the local HTTP API on 8101 and
  LAN remote mode. The manifest documents this; do not add third-party hosts.
- **Torch 2.12.1+cu130** has a low advisory for `torch.jit.script`, which the
  server does not use. A CUDA wheel upgrade needs separate validation.
- **OpenCode config:** `superpowers` is loaded from a floating Git URL; pin it
  to a reviewed commit/tag. There is no explicit permission policy; add
  least-privilege rules if the machine is shared. FilmCraft is a local MCP
  executable; keep it in a trusted, non-world-writable path.
- **LM Studio** is plain HTTP over Tailscale; Tailscale encrypts transport, but
  do not expose the endpoint outside the tailnet.

## Skills audit

- `safe-anything` scanned 354 repository files and 48 packages; 25 findings
  remain, all in the reviewed false-positive/accepted categories above.
- SkillSpector scanned all **120** local and junction-linked skills
  individually. SkillEvaluator's security scan was run on the
  `agent-skill-security-audit` and `lenswright` skills; the recursive bundle
  scan reported partial coverage, so the per-skill results are the evidence.
- **Supply-chain risks reviewed:**
  - `minimax-docx` (MiniMaxAI, MIT): the full C# source is present and matches
    the bundled CLI. It contains no network calls or process execution; the
    only destructive operations are temp-file deletes. NuGet references are
    the official `DocumentFormat.OpenXml 3.5.1` and `System.CommandLine 2.0.5`.
    The bundled binary is a Debug build of that source. Rebuild from source if
    the binary is not trusted. `setup.ps1` installs .NET/pandoc/LibreOffice
    through winget/choco/scoop; run it only when those tools are wanted.
  - `playwright-skill` (lackeyjb, MIT): `package-lock.json` pins
    `playwright 1.62.1` and `playwright-core 1.62.1` to the npm registry with
    integrity hashes; no install scripts are declared. `run.js` executes
    user-supplied browser scripts by design. Reinstall from the lockfile if
    the bundled tree is not trusted.
  - `project-butler`: memory/self-modification capabilities are intentional but
    high-agency; review before use.
  - `skill-creator`: eval scripts read environment variables; review before
    running evals on a machine with secrets.
- Expected capabilities: `pen-testing` offensive vocabulary, `enable-wake-on-lan`
  `sudo`, `trader-*` API keys, and `home-assistant` access-token documentation.
- Gitleaks scanned 279 commits and found no leaks.

## Verification

```text
safe-anything . --json                     25 findings, all triaged
semgrep --config p/python ... pc           0 findings
gitleaks detect --source .                 0 leaks (279 commits)
pytest -q                                  267 passed, 3 skipped
android :app:testDebugUnitTest :app:assembleDebug   BUILD SUCCESSFUL
```

Static analysis cannot prove the absence of vulnerabilities. Dynamic behavior,
on-device runtime, and production data were not tested.
