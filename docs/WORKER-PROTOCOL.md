# Worker protocol

Heavy runtimes can run in a separate process so a crash, OOM or native abort
does not kill the Core. The transport is JSON lines over stdin/stdout.

## Rules

- Every message is a JSON object with `type`, `id` and `payload`.
- No pickle. `worker_protocol.decode()` accepts JSON only.
- Messages are capped at 1 MiB.
- Every request has a timeout. A late answer with an old request id is skipped.
- A worker exit during a request raises `WorkerCrashed`; the Core stays alive.
- The client never retries a request automatically.

## Messages

| Type | Direction | Purpose |
|---|---|---|
| `HELLO` / `HELLO_ACK` | Core → worker / worker → Core | Protocol version handshake |
| `CAPABILITIES` / `CAPABILITIES_ACK` | Core → worker | Runtimes, formats, devices |
| `LOAD` / `LOADED` | Core → worker | Load a model, return an opaque handle |
| `INFER` / `RESULT` | Core → worker | Run one request |
| `CANCEL` / `CANCELLED` | Core → worker | Ask to stop a request |
| `METRICS` / `METRICS_ACK` | Core → worker | Timings, memory, counters |
| `UNLOAD` / `UNLOADED` | Core → worker | Release a model |
| `SHUTDOWN` / `BYE` | Core → worker | Graceful exit |
| `ERROR` | worker → Core | Rejected request with a reason |

## Status

- Protocol, client, crash detection, timeout and late-response handling are
  tested against a real subprocess (`pc/tests/fixtures/fake_worker.py`).
- No production engine is wrapped in a worker yet. Torch/Diffusers, ONNX,
  llama.cpp, audio and vision workers still run in-process.
- A worker crash is not yet reflected in `/health` or a runtime health store.

## Test

```powershell
cd pc
python -m pytest -q tests/test_worker_client.py
```

Evidence: 6 tests pass (2026-12-03); the fake worker uses no model weights.
