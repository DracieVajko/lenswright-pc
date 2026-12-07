# Benchmark records

`pc/unified/benchmarks.py` stores measurements; it does not run models. A
record is accepted only when it can be reproduced.

## Required identity

- `kind`: `image`, `llm` or `audio`;
- `model_id`, `runtime`, `runtime_version`;
- a full 64-character `model_sha256`;
- `device` with `platform`;
- `config` and `started_at`;
- kind-specific measurement keys (values may be null).

## Measurement keys

| Kind | Keys |
|---|---|
| image | `first_image_ms`, `images_per_minute`, `resolution`, `peak_ram_mb`, `valid` |
| llm | `load_ms`, `ttft_ms`, `tokens_per_second`, `context`, `peak_ram_mb`, `peak_vram_mb` |
| audio | `rtf`, `latency_ms`, `peak_ram_mb` |

Missing values stay `null`. A record cannot set `validated: true`; every stored
record is `validated: false` until a separate review promotes it.

## API

| Method | Path |
|---|---|
| `GET` | `/v1/benchmarks?kind=&model_id=&limit=` |
| `POST` | `/v1/benchmarks` |

Records are appended to `pc/benchmarks/records.jsonl`, which is not committed.

## Status

- Schema, validation, append and read: tested (4 tests).
- No model was run, so the store is empty in the repository.
- The existing `pc/benchmark.py` script is not wired to this store yet.
