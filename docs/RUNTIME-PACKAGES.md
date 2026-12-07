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
