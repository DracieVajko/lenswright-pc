# Runtime packages

Runtime packages are optional and separate from model weights. The Core keeps
working when none are installed and when `torch`, `diffusers` or a native
runtime is absent.

## Contract

A runtime can only be installed from its manifest in `data/runtimes/`.

- The artifact URL must use `https://`.
- The artifact must have a pinned SHA-256 and a declared size.
- A signature is not accepted as a substitute for a hash. If a manifest
  declares a signature and no verifier is configured, activation is refused.
- Dependencies must already be installed; missing dependencies return `409`.
- Platform and architecture must be declared by the manifest.

## Install flow

1. Resolve the runtime and its dependencies.
2. Check OS/architecture and free disk space.
3. Download into `pc/runtime_packages/.staging/<runtime_id>/`.
4. Verify size and SHA-256.
5. Move the staging directory into place. The previous version is kept as
   `.previous-<runtime_id>` so a failed upgrade never destroys a working one.
6. Write `installed.json` with source URL, hash, version and timestamp.

`rollback_package()` restores the previous directory. Uninstall only removes
paths inside `pc/runtime_packages/`.

## API

| Method | Path | Notes |
|---|---|---|
| `GET` | `/v1/runtime-packages` | Installed packages and their path |
| `POST` | `/v1/runtime-packages/{id}/install?confirm=true` | Requires an explicit confirmation flag |
| `DELETE` | `/v1/runtime-packages/{id}` | Removes one installed package |

No current manifest has a pinned artifact URL and hash, so every install
request is refused until a real release is added. This is deliberate: the
project page URLs in the manifests are documentation links, not packages.

## Tests

```powershell
cd pc
python -m pytest -q tests/test_runtime_packages.py tests/test_runtime_registry.py
```

Evidence: 21 tests pass (13 package tests, 8 runtime registry tests) as of
2026-12-02. No runtime package was downloaded from the network in these tests;
a fake downloader writes local bytes, and the HTTPS-only guard is tested
separately.

## Hardware-matched catalog (PC Rust app)

The release artifact (`lenswright.exe`) is a bare app: no inference engine
binary, no model weights and no vendor SDK are bundled. Engine binaries are
installed on demand from `data/runtime-catalog/catalog.json`, which pins upstream
GitHub release archives (HTTPS + SHA-256, size) per platform, architecture and
accelerator:

- `llama-cpp`: Windows/Linux x64 CPU, Vulkan, NVIDIA CUDA, AMD ROCm,
  Intel OpenVINO; arm64 CPU/Vulkan; macOS arm64 Metal.
- `whisper-cpp`: Windows x64 CPU/CUDA, arm64 CPU; Linux x64/arm64 CPU.
- `sd-cpp`: Windows x64 CPU/Vulkan/CUDA/ROCm; Linux x64 CPU/Vulkan/ROCm;
  macOS arm64 Metal.
- `ffmpeg`: Windows/Linux x64 and arm64 LGPL builds. Pin the last build of a month
  (`autobuild-YYYY-MM-DD-...`), which upstream keeps for two years. The files behind
  `/latest/` are replaced, so their SHA-256 stops matching; a test refuses such links.

An install goes on when the client that asked for it hangs up. A stopped download is
kept in `runtime-packages/.staging/.downloads-<id>` and continues next time. An engine
that is already being installed is not started twice.

The server probes the machine (`hardware::accelerator`, NPU presence) and
recommends the best matching variant, falling back to CPU. APIs:

```http
GET  /v1/runtime-catalog
POST /v1/runtime-catalog/{id}/install
Content-Type: application/json
{"confirm": true, "variant_id": "optional-windows-x64-vulkan"}
```

Installs verify every download, extract safely (zip/tar, path-traversal and
symlink checks), activate atomically and are picked up immediately by the
engine discovery helpers (`sd-cli`, `llama-mtmd-cli`, `whisper-cli`, `ffmpeg`).
The WebUI Models tab lists packages and offers the recommended download.
Without the matching package a feature returns an honest `503` with the install
hint; nothing is auto-downloaded silently. `scripts/check_clean_release.py`
fails the release if a tracked repo path or portable archive contains engine
binaries/models.

The package `sand3d` is not a program but the Python library that builds 3D models. It
runs only inside a Blender that Lenswright starts for one object, see
[BLENDER-BRIDGE.md](BLENDER-BRIDGE.md). The package `sculta` (MIT) is a program that builds
3D models without Blender; there is no build for Windows on arm64.

## Install scripts

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1 -DryRun   # build + show the plan
powershell -ExecutionPolicy Bypass -File install.ps1            # build + install
```

```bash
./install.sh --dry-run    # show the plan
./install.sh              # build + install
./install.sh --skip-runtime
```

The scripts read `data/runtime-catalog/catalog.json`, detect the platform,
architecture, GPU vendor (NVIDIA/AMD/Intel), Vulkan/ROCm/OpenVINO availability
and NPU presence, then download, SHA-256-verify and extract only the matching
variants into `${LW_DATA_DIR:-<repo>/data}/runtime-packages/<id>/`. Existing
installations are skipped unless `--force` / `-Force` is given. Models are
separate: point `LENS_MODELS_DIR` at a cache outside the repository.

## Progress and lost connections

- `GET /v1/runtime-catalog` has `installing` for every engine: the percent
  downloaded so far, or `null` when nobody installs it. It does not matter
  which window or program started the installation.
- A download (engine, model or update) that loses its connection, or gets less
  than 5 kB/s for 30 seconds, connects again and goes on from the last byte.
  It ends only after five tries in a row without one new byte. curl's own
  `--retry` must not be used here: it empties the file before every try.
