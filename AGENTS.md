# Project instructions (Lenswright PC)

## Repositories

- **This repo (`lenswright-pc`)** - PC only: the Rust server/desktop app in
  `rust/`, the legacy Python server and WebUI in `pc/`, docs, scripts.
- **Android app** - separate repo: [DracieVajko/lenswright-android](https://github.com/DracieVajko/lenswright-android).
  Never add Android source here; Android docs belong to the Android repo.

## Feature parity rule (mandatory)

PC and Android are two clients of the same Lenswright contract; they must ship
the same features, endpoints, request/response shapes and model/settings
semantics in the **same change**. Whenever a feature is implemented or changed
on one platform, implement the matching change on the other immediately,
without waiting for the user to ask again. If a platform cannot run part of it
locally (for example a PC-only model or desktop-only WebUI/file-manager action),
still expose the same route with an honest `503`/`400` reason and document the
platform limitation in `docs/` and `README.md`. Keep the shared contract docs
and tests in sync on both sides.

## Repository hygiene (enforced by .githooks/pre-commit)

Never commit:

- model weights (`*.gguf`, `*.onnx`, `*.safetensors`, `*.pt`, `*.ckpt`,
  `models/`) - the user downloads them;
- downloaded executables/installers (`*.exe`, `*.msi`, `*.dmg`, `*.AppImage`)
  or built artifacts (`dist/` is ignored - releases go to GitHub Releases);
- outputs (`outputs/`, `output/`), logs, crash dumps (`hs_err_pid*`,
  `*.hprof`) or temp files.

The `models/` folder stays on disk for local work but is gitignored.

## Before every commit

1. If the change affects the shipped app, rebuild the artifacts with
   `scripts/release.sh` (Windows installer + portable ZIP; macOS/Linux builds
   run on those platforms) and publish with `scripts/release.sh --upload`.
2. Keep `README.md` current: description, Installation section and the version
   in `VERSION` must match.
3. Run the tests: `cd rust && cargo test -p lw-server -p lw-gui` and, for
   Python changes, `cd pc && python -m pytest tests -q`.

Enable the hook once per clone: `git config core.hooksPath .githooks`.

## Clean installation test (mandatory)

The final test of a change always runs on a clean installation, never on top of an
old one.

1. Close the app. Copy the user's outputs, settings and model list from
   `%APPDATA%\Lenswright` to a backup folder.
2. Uninstall the app: program, autostart, shortcuts and `%APPDATA%\Lenswright` with the
   engines. The folder with the AI models is the only thing that may be kept.
3. Build from a fresh copy of the source with the steps in `README.md`, install that
   package, let the app download its engines and run the real tests.
4. Report undocumented steps and missing dependencies, and fix them.

## Shared protocol and parity (mandatory)

`shared/` is the single source of truth for the API/IPC contract and the
platform-difference allowlist. When a route or its semantics changes:

1. Edit the shared files in the dev workspace, not the per-repo copies.
2. Run `python shared/tools/parity_check.py --write` (green = no undeclared drift).
3. Run `python shared/tools/sync_shared.py` and commit the updated `shared/`
   copy in BOTH repositories.
4. A route that cannot exist on one platform must be declared in
   `shared/parity/allowlist.json` with `"action": "503"` and a real reason; the
   other platform answers an honest 503 instead of a bare 404.

Never hand-edit `pc/shared` or `android/shared`; `sync_shared.py --check`
detects drift.
