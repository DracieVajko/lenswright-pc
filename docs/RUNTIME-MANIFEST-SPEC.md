# Runtime manifest specification

Status: version 1.0, implemented by `pc/unified/runtime_registry.py`.
Manifests live in `data/runtimes/*.json` and are trusted local files. A future
installer must only accept signed/verified packages from allowlisted sources.

## Manifest fields

| Field | Required | Meaning |
|---|---|---|
| `schema_version` | yes | `"1.0"` |
| `runtime_id` | yes | lowercase `[a-z0-9._-]`, unique |
| `label` | yes | human-readable name |
| `version` | yes | pinned version or `detected` for host probes |
| `type` | yes | `runtime`, `accelerator` or `engine` |
| `optional` | no | default `true`; the Core must work without it |
| `platforms` | yes | `windows`, `linux`, `macos`, `android` |
| `architectures` | no | `x86_64`, `arm64`, … |
| `accelerators` | no | `cpu`, `nvidia_cuda`, `vulkan`, `metal`, `qnn`, … |
| `formats` | no | `onnx`, `gguf`, `safetensors`, `pte`, `tflite`, … |
| `dependencies` | no | other runtime ids |
| `conflicts` | no | runtime ids that must not coexist |
| `probe` | no | safe detection: `python_module`, `commands`, `paths` |
| `artifact` | yes | `url` (HTTPS), `sha256`, `signature`, `size_bytes` |
| `install` | no | `requires_admin`, `requires_restart` |
| `license` | yes | at least `spdx` |

## Support levels

```
DETECTED
  └─ API_AVAILABLE
       └─ RUNTIME_INSTALLED
            └─ INITIALIZED
                 └─ EXECUTED
                      └─ VALIDATED
```

- Inventory probes can establish `RUNTIME_INSTALLED` at most.
- `INITIALIZED`, `EXECUTED` and `VALIDATED` require separate evidence created by
  a real load/execute test. A manifest cannot self-declare them.
- A detected GPU/NPU does not prove a backend is usable.

## Compatibility statuses

`SAFE`, `SAFE_REDUCED`, `TOO_SMALL_OR_INEFFICIENT`, `UNSUPPORTED_BACKEND`,
`UNSUPPORTED_OPERATORS`, `UNKNOWN_REQUIREMENTS`, `UNSAFE_MEMORY`,
`INSUFFICIENT_DISK`, `TEMPORARILY_BLOCKED`, `UNSTABLE`.

Compatibility is evaluated for
`model + variant + quantization + runtime + backend + device + configuration`.
Download size is not peak inference memory. Unknown values stay `null`.

## Current API

```
GET /v1/runtimes
GET /v1/runtimes/catalog
GET /v1/runtimes/{runtime_id}
```

Response rows contain the manifest fields, `installed`, `platform_compatible`,
`support_level`, `validated`, `evidence` and `warnings`.

## Validation rules in the current implementation

- Rejects missing/unsupported `schema_version`.
- Rejects invalid or duplicate `runtime_id`.
- Rejects empty `platforms`.
- Rejects non-HTTPS `artifact.url`.
- Rejects non-object `probe`, `artifact`, `install`, `license`.
- Probes only `importlib.util.find_spec`, `shutil.which` and path existence.
- Never executes a command or imports a heavy runtime during inventory.
- Never reports `VALIDATED` from a manifest.

## Installation contract (not implemented yet)

Before activation, an installer must verify:

1. Manifest schema and allowlisted source.
2. SHA-256 and signature.
3. Platform/architecture/ABI.
4. Dependency cycles and conflicts.
5. Archive path traversal and file-size limits.
6. Free disk and licence acknowledgement.
7. A smoke test before atomic activation.
8. Rollback to the previous working installation on failure.

No manifest may carry an arbitrary shell command. No downloaded code may run
without an explicit user action and trust decision.
