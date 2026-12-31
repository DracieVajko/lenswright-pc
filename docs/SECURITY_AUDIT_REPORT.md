# Security audit report – Lenswright PC (2026-12-31)

Scope: `origin/main` @ 37a6cdc, branch `chore/maintenance-2026-12-31`. Static
review only (no active pentest). No secret values are printed here.

## Tools

| Tool | Result |
|---|---|
| gitleaks (full history, 167 commits) | 4 hits, all false positives (SHA-256 hashes in `shared/.shared-manifest.json`, code identifiers in `settings.rs`/`lib.rs`) |
| semgrep (p/security-audit, p/python, p/rust; `pc/legacy` excluded) | 120 results: 2 ERROR, ~28 WARNING, rest INFO; see below |
| osv-scanner | Python: transitive pins in `requirements-cad.txt` resolution (certifi, idna, scipy), pillow GHSA-rr9w-vmjp-9cg9 (no fix yet); Rust: unmaintained crates |
| cargo audit | glib 0.18.5 RUSTSEC-2024-0429 (GTK stack, Linux tray only); unmaintained: chrono, paste, proc-macro-error, ttf-parser |

## Findings

| ID | Severity | Location | Issue | Status |
|---|---|---|---|---|
| S1 | Low | `rust/Cargo.lock` (glib 0.18) | Unsound iterator in `VariantStrIter`; pulled in by the GTK/tray stack, not called by our code. Fix needs gtk-rs 0.20 upgrade. | Open |
| S2 | Low | `pc/requirements-cad.txt` | osv reports old certifi/idna/scipy in the optional CAD stack resolution. Optional, not installed by default. | Open – re-resolve when the CAD stack is next updated |
| S3 | Info | `rust/crates/lw-server/src/blender/build.py` | `exec` of generated model code. Mitigated: AST allow-list (imports limited to sand3d/math/random, no dunder/private attributes, no classes/async), restricted builtins. Python sandboxes are never perfect; keep it running only inside Blender on the local machine. | Accepted |
| S4 | Info | `pc/scripts/transcribe_income.py` | semgrep "tainted env args" on subprocess: false positive (list argv, no shell, local dev script). | No action |
| S5 | Info | `pc/**`, `rust/scripts/*` | `dynamic-urllib-use`: URLs are fixed GitHub/localhost endpoints or developer smoke tools. | No action |

## Manual review

- Auth: bearer token compared in constant time (`auth.rs`), LAN exposure needs a token.
- LLM providers default to 127.0.0.1; proxy bypass for localhost.
- CI: all workflows `contents: read` (release job `contents: write` only), actions pinned to SHAs, no `pull_request_target`.

No Critical/High/Medium issues found; nothing was changed in code by this audit.
