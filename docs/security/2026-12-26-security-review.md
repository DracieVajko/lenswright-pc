# Security review, 26 December 2026 (version 0.9.3)

Scope: the Rust server and desktop app, the WebUI it serves, the release
workflow and the updater. The older reports in this folder stay as history.

## Trust model

- Programs running as the same user on this computer are trusted.
- Web pages in the user's browser and devices on the network are not trusted.
- Whoever has the API token is fully trusted: tasks may read, write and delete
  files the user can access, and engines, updates and the sign-in start can be
  changed. Without a token these are refused even when the owner opened the
  server to the network with `LENSWRIGHT_ALLOW_INSECURE_LAN=1`.

## Found and fixed

| Severity | Finding | Fix |
|---|---|---|
| High | A client could install an "engine" from any address, and the server then ran it | Only packages of the pinned catalogue, with their SHA-256 |
| High | DNS rebinding: a web page could reach the local server under its own host name | Allowlist of `Host` names (421 otherwise); more names with `LW_ALLOWED_HOSTS` |
| Medium | Checks of model addresses could be passed by redirects and by names that resolve to local addresses | Every step is resolved, checked and pinned before the request |
| Medium | The updater ran Git in whatever checkout surrounded the current folder | Only the checkout the program was built in; installed copies use the verified release file |
| Medium | Binding to one specific LAN address did not require the token | Everything except loopback requires it |
| Medium | Model ids could point outside the models folder | Resolved paths must stay inside |
| Low | CSP allowed `unsafe-eval` and a CDN | Removed |
| Low | The file with keys was readable for a moment before its rights were set | Created with the final rights |
| Low | Links inside engine archives | Refused |
| Low | A program could be written to and opened through Outputs | Only known harmless types are opened |
| Low | The Windows service ran with more rights than needed | `LocalService`, data folder limited to it and administrators |
| Low | CI actions were pinned to movable tags | Pinned to commits |

## Updater

HTTPS only, fixed repository, fixed file names, size limit, SHA-256 from the
release, no links or paths outside the folder, no older version. The checksum
comes from the same release as the file, so it protects against damaged or
swapped downloads, not against a stolen GitHub account. That would need signed
releases.

## Tools

| Tool | Result |
|---|---|
| gitleaks 8.30.1, history | 3 hits, all false (field names and a checksum in a manifest) |
| semgrep (`p/rust`, `p/github-actions`, `p/secrets`) | movable action tags (fixed); in Rust 84 notes of the lowest level (57 temporary folders, 17 `unsafe` blocks, 10 uses of the own program path), nothing higher; the notes were not reviewed one by one |
| osv-scanner, `Cargo.lock` | no exploitable finding; `chrono`, `paste`, `proc-macro-error`, `ttf-parser` are unmaintained; `glib` 0.18 (Linux tray) has RUSTSEC-2024-0429 in `VariantStrIter`, which this program does not call |
| trivy | legacy Python server only: `transformers` 5.17.0 (CVE-2026-145808, high, in `transformers serve`), raised to the fixed 5.25.0 in version 0.9.4; `pillow` 13.0.0 (CVE-2026-137940, medium, in `ImageMath`) stays, because it is the newest release and no fixed one exists. This project calls neither part |
| Requests to a local copy | foreign `Host` 421, foreign or null `Origin` 403, no or wrong token 401, path traversal 404, nine local-address and malformed model URLs refused (one that only resolves to a local address is refused when the download starts), LAN start without a token refused |

## Remaining risks

- The program files are not signed with a certificate.
- `/v1/settings` shows folder paths to authenticated clients.
- Traffic in the home network is plain HTTP, so the token can be read by someone
  who controls that network. Use a VPN outside trusted networks.
