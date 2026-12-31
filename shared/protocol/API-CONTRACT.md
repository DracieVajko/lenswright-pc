# Lenswright API / IPC contract (shared)

Version: **1** (see `shared/VERSION`).

This file is the single source of truth for the HTTP surface that the PC
server (`lenswright-pc`) and the Android app (`lenswright`) expose. Both
repositories carry an identical copy under `shared/`; change it here, run
`python shared/tools/sync_shared.py`, and commit the copy in both repos.

## Transport

- HTTP/1.1 over localhost (`127.0.0.1:8101` by default) or a LAN/Tailscale
  address. Android may also act as the server.
- JSON request and response bodies, UTF-8. Binary endpoints declare their
  media type (images, audio, video, zip).
- Optional `Authorization: Bearer <token>` when a token is configured.
  Never commit tokens or secrets.
- CORS is denied unless explicitly configured on the host.

## Errors

Every error is JSON with at least an `error` string:

```json
{"error": "short human-readable reason", "detail": "optional context"}
```

Use the real status code:

- `400` invalid arguments or unsupported option for this platform.
- `404` unknown route or resource.
- `409` conflicting state (job already running, model busy).
- `503` the feature exists but its engine/model/hardware support is not
  available on this device. Always include a reason and what would fix it;
  never fake output.

## Common fields

Both platforms accept and return these. Fields a device cannot honour are
refused with `400` or `503`, never ignored in silence.

- **Transcription** (`POST /v1/audio/transcriptions`, multipart `file`):
  `model`, `language`, `request_id`, `output_format` = `txt`, `md`, `srt`,
  `vtt`, `json` or `both`. `background=true` answers `202` with
  `{id, state, job_url}`; the work is then a job.
- **Jobs** (`GET /v1/jobs/{id}`): `state` (`running`, `done`, `cancelled`,
  `error`), `percent`, `message`, `text` (what is written so far), `outputs`,
  `result`, `error`. `POST /v1/jobs/{id}/cancel` stops the work; the finished
  part of a transcription is kept in the outputs.
- **Pictures**: `n` 1 to 4, `seed` (a new one each time when it is left out),
  `steps`, `size`, `request_id`; `GET /v1/images/progress/{id}`. Answers carry
  `model`, `seed`, `steps` and `size`.
- **Inpaint** `mode` = `add`, `remove` or `color` (with `color` as `#RRGGBB`,
  no model needed). White in the mask is changed, the rest stays untouched.
- **Outpaint** `margin` (part of the side) or `left`, `right`, `top`, `bottom`.
- **3D** (`POST /v1/3d/generate`): `prompt`, `engine` = `blender` or `sculta`,
  `format` = `glb` or `stl`, `largest_mm`. The answer has `artifact`
  `{path, url, name, format}`. The PC makes the object; the phone passes the
  request on to a connected PC.

## Platform parity

A route is either implemented on both platforms or explicitly declared as a
platform difference in `shared/parity/allowlist.json` with a reason. Declared
differences with `"action": "503"` must return an honest `503` on the other
platform instead of a bare `404`.

`python shared/tools/parity_check.py` is the gate: it extracts the routes from
both source trees, compares them with the allowlist and writes `PARITY.md`.
A new route without its counterpart or an allowlist entry fails the check.

## Versioning

- Additive endpoints and optional fields: minor change, no version bump.
- Breaking changes to paths, required fields or semantics: bump
  `shared/VERSION` and document the migration in `CHANGELOG.md` of both repos.
