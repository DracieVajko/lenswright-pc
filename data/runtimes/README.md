# Runtime manifests

Each JSON file is one trusted runtime manifest consumed by
`pc/unified/runtime_registry.py` and the runtime inventory API.

Rules:

- A manifest only declares what the runtime can support, not that the current
  device has passed inference.
- `runtime_inventory()` probes Python modules, commands and paths without
  loading a model.
- `support_level` is `RUNTIME_INSTALLED` when a probe succeeds and `DETECTED`
  otherwise. `VALIDATED` requires separate compatibility evidence and is never
  inferred from a manifest.
- Artifact URLs must use HTTPS and must point at an official project page or
  release. Hashes and signatures must be filled before an actual installer is
  allowed to activate an artifact.
- No manifest may contain shell commands or arbitrary executable actions.
