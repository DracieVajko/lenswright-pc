# OpenAI-compatible API (Lenswright PC server)

Lenswright exposes an OpenAI-compatible surface so any tool that speaks the OpenAI
SDK (Python `openai`, curl, LM Studio clients, etc.) can use it out of the box
on `http://127.0.0.1:8101`.

## Endpoints

| Method | Path | OpenAI equivalent | Notes |
|---|---|---|---|
| GET | `/v1/models` | List models | Returns image/audio/VLM/OCR models with `id`, `object`, `owned_by`. |
| POST | `/v1/audio/transcriptions` | Audio transcription | `file` (multipart), `model`, `language`, `response_format` (json/text/srt/vtt). Accepts audio + video containers. Extra Lenswright options: `output_format` (txt/srt/vtt/md/both), `post_process`, `use_vad`, `max_chars_per_chunk`. When the time limit runs out, the answer is an error and the part written so far is saved as `…-partial.txt`. Android only: `background=true` answers 202 with a `job_url`; `GET /v1/jobs/{id}` returns the progress, the text so far and the files. |
| POST | `/v1/audio/translations` | Audio translation | Same as above, translates to English. |
| POST | `/v1/images/generations` | Image generation | `prompt`, `size`, `n`, `model`, plus optional `negative_prompt`, `guidance`, `quality`, `steps`, `seed`. The response echoes `seed`, `seeds`, `steps`, `size`, `elapsed`. |
| POST | `/v1/images/edits` | Image edit | `image`, `prompt`, `mask`. |
| POST | `/v1/images/inpaint` | — | Lenswright-specific inpainting. |
| POST | `/v1/images/upscale` | — | Lenswright-specific upscale. |
| POST | `/v1/chat/completions` | Chat completions | Vision requests use the on-device/PC VLM. The PC app has no text model of its own: text-only requests go to the program chosen in Settings > Text model (Unsloth, LM Studio, Ollama, llama.cpp, Colibri, Strata or an online service) and return `503` if that provider is unavailable. |
| POST | `/v1/ffmpeg/{op}` | — | Media tools (info, convert-*, extract-audio, trim, compress, run). |
| GET | `/v1/outputs` | — | List produced artifacts. |

## Example: transcription (curl)

```
curl -X POST http://127.0.0.1:8101/v1/audio/transcriptions \
  -F "file=@recording.mp3" \
  -F "model=whisper-1" \
  -F "response_format=json"
```

## Example: transcription (Python openai SDK)

```python
import os
from openai import OpenAI
client = OpenAI(
    base_url="http://127.0.0.1:8101/v1",
    api_key=os.environ.get("LENSWRIGHT_API_TOKEN", ""),
)
with open("recording.mp3", "rb") as f:
    r = client.audio.transcriptions.create(model="whisper-1", file=f)
print(r.text)
```

## Example: image generation (Python)

```python
r = client.images.generate(prompt="a cozy cabin at sunset", size="512x512", n=1)
print(r.data[0].url)   # or b64_json depending on response
```

## Notes
- No API key is required by default (local server). Set `LENSWRIGHT_API_TOKEN`
  to require `Authorization: Bearer <token>` on `/v1/*` (except `/health`);
  clients can still send any placeholder key when auth is off.
- Default bind is `127.0.0.1`. Use `--host 0.0.0.0` only on a trusted LAN with a token.
- `model` names must match `/v1/models` (e.g. `whisper-1`, image model ids). Unknown names fall back to the default.