# Universal protocol adapters (design)

Date: 2026-11-28
Status: draft — awaiting approval
Scope: PC server (`pc/`) and Android app (`android/`). Shared API contract.

## Intent

Prism already exposes one canonical protocol — OpenAI-compatible `/v1/*` — which
covers the OpenAI SDK, LangChain, LlamaIndex, Cindy, Odysseus and most tools that
let you set a custom base URL. The gap is on the client side: some harnesses and
applications hard-code a single provider's protocol and cannot be pointed at a
custom base URL. Those clients currently cannot use Prism at all.

This design adds a thin **adapter layer** in front of the existing engines so
those clients can speak their native protocol to Prism. The engines, model gate,
model catalog, secrets and outputs machinery stay untouched — adapters are pure
translators.

## Goals

- Add adapters for the three most common foreign protocols:
  1. **Ollama** (`/api/chat`, `/api/generate`) — many local tools default to this.
  2. **Anthropic** (`/v1/messages`) — Claude Code / Claude Desktop style.
  3. **Gemini** (`/v1beta/models/{model}:generateContent`) — Google SDK clients.
- Each adapter translates requests to the same internal calls the `/v1/*`
  routes already make, then translates responses back to the foreign shape.
- Features that do not map (tool use, function calling, streaming on some
  protocols) return an honest 503/400 with a reason, never a fake success.
- Adapters are **configurable** from the WebUI and Android settings: enable/
  disable each, plus a small table of `path → adapter` aliases so a user can
  add custom paths.
- Auto-detection fallback: an unregistered path returns 404 with a body listing
  the registered paths and the `/v1/models` discovery endpoint.
- Streaming support per adapter where the foreign protocol requires it (Ollama
  streams by default, Anthropic supports SSE, Gemini supports SSE).

## Non-goals

- A generic "command bus" endpoint — it loses type safety and the OpenAI
  shape already covers the common case.
- Reimplementing every provider's full feature set — only the subset Lenswright
  actually supports (text, vision, audio transcription, image generation,
  OCR, upscaling).
- Auto-detection from User-Agent — too fragile; explicit path aliases are
  predictable.
- Hosting external LLMs — Prism's `llm_providers.py` already forwards
  text-only chat to an external provider; adapters only expose Prism's own
  endpoints.
- Android hosting of heavy models — the phone keeps its on-device engine set;
  adapters on Android translate to the same local engines.

## Constraints

- One canonical internal protocol: OpenAI-compatible `/v1/*`. Adapters are
  translators, not second engines.
- One heavy model resident at a time (existing gate unchanged).
- Honest errors: unsupported features return `503 will-not-load` with reason.
- English-only UI text, comments, docs, log messages.
- No new external dependencies where possible; reuse existing FastAPI/Ktor
  machinery.
- Android adapters must respect the Local/Remote/Auto forwarding rules
  (live sockets and now adapter endpoints stay local).

## Architecture

### Adapter interface (shared concept)

Both platforms implement the same conceptual interface:

```
Adapter {
  match(path: str, method: str) -> bool
  to_internal(request) -> (internal_endpoint, internal_body)
  from_internal(response) -> foreign_response
  stream? (request) -> async iterator of foreign chunks
}
```

Adapters are registered at startup from a config table. The router checks
registered paths first; if none match, returns 404 with the discovery body.

### PC (FastAPI)

A new module `pc/unified/adapters.py` containing:

- `Adapter` base class with `match`, `to_internal`, `from_internal`, and
  optional `stream`.
- `OllamaAdapter`, `AnthropicAdapter`, `GeminiAdapter` implementations.
- A `register_adapters(app, config)` function that mounts routes.
- Each adapter translates to the same internal functions the `/v1/*` routes
  call (e.g. `_chat_vision_parts`, `caption_image_b64`, `generate_image`,
  `transcribe`, etc.) — never duplicating engine logic.

Route registration:
- `POST /api/chat` → Ollama adapter
- `POST /api/generate` → Ollama adapter
- `POST /v1/messages` → Anthropic adapter
- `POST /v1beta/models/{model}:generateContent` → Gemini adapter
- `POST /v1beta/models/{model}:streamGenerateContent` → Gemini adapter (SSE)

### Android (Ktor)

A new `Adapters.kt` containing the same three adapters. Ktor routes are
registered in `ApiServer.kt` alongside the existing routes. The forwarding
interceptor bypasses all adapter paths (they are local-only).

### Config table

Stored in `pc/settings.local.json` (PC) and Android SharedPreferences
(`"settings"`), under key `adapters`:

```json
{
  "adapters": {
    "ollama": {"enabled": true, "paths": ["/api/chat", "/api/generate"]},
    "anthropic": {"enabled": true, "paths": ["/v1/messages"]},
    "gemini": {"enabled": true, "paths": ["/v1beta/models/*/generateContent"]},
    "custom": [{"path": "/api/v1/foo", "target": "openai"}]
  }
}
```

Exposed via `GET /v1/settings/adapters` and `PUT /v1/settings/adapters`.
The WebUI and Android Settings tab get an "Adapters" section listing
registered paths and enable/disable toggles.

## Adapter details

### Ollama (`/api/chat`, `/api/generate`)

Request shape:
```json
{"model": "lcm-dreamshaper-int8-onnx", "messages": [{"role": "user", "content": "..."}],
 "stream": true, "options": {"temperature": 0.7}}
```

Mapping:
- `messages` → OpenAI `messages` (pass through, normalize roles).
- `stream: true` → proxy the OpenAI streaming response in Ollama's NDJSON format
  (`{"message":{"content":"..."},"done":false}` ... `{"done":true}`).
- `options.temperature` → `temperature` in generation request.
- Response: `{"model": "...", "message": {"role": "assistant", "content": "..."}, "done": true}`.

For image generation, Ollama has no native image-gen endpoint; we map
`/api/generate` with a special `task: "image"` field to `/v1/images/generations`.
This is a Prism extension, not an Ollama feature.

### Anthropic (`/v1/messages`)

Request shape:
```json
{"model": "qwen3-vl-2b", "max_tokens": 1024, "system": "You are...",
 "messages": [{"role": "user", "content": [{"type": "text", "text": "..."}, {"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": "..."}}]}]}
```

Mapping:
- `system` → system message in OpenAI format.
- `messages` → OpenAI messages (content blocks → parts).
- Image blocks: `source.data` (base64) → `image_url` data URI.
- `max_tokens` → `max_tokens`.
- Response: Anthropic shape with `content: [{"type": "text", "text": "..."}]`,
  `stop_reason`, `usage`.
- Streaming: SSE with `event: content_block_delta` etc.

### Gemini (`/v1beta/models/{model}:generateContent`)

Request shape:
```json
{"contents": [{"role": "user", "parts": [{"text": "..."}, {"inline_data": {"mime_type": "image/jpeg", "data": "..."}}]}],
 "generationConfig": {"maxOutputTokens": 1024, "temperature": 0.7}}
```

Mapping:
- `contents` → OpenAI messages (role `user`/`model` → `user`/`assistant`).
- `parts` → OpenAI content parts (text → text, inline_data → image_url data URI).
- `generationConfig` → OpenAI generation params.
- Response: Gemini shape with `candidates[0].content.parts[0].text`,
  `usageMetadata`.
- Streaming: SSE with different framing.

## Approaches considered

- **A. Adapter layer with path aliases (chosen).** Thin translators in front
  of existing engines. Configurable, testable, preserves the canonical API.
- **B. Middleware that auto-detects protocol from request body.** Too fragile —
  ambiguous shapes, silent misrouting. Rejected.
- **C. Separate server per protocol.** Wastes memory, duplicates the model
  gate, complicates lifecycle. Rejected.

## Decisions

### Adapter registration

Adapters register routes at startup from the config table. Disabled adapters
do not register routes (404 on their paths). Custom aliases are validated
(path must start with `/`, no traversal, no collision with existing routes).

### Streaming

Each adapter implements streaming if the foreign protocol supports it and the
underlying engine supports streaming. Prism's VLM (Qwen3-VL-2B) and LLM
providers already stream via SSE; image generation does not stream. Adapters
that wrap non-streaming endpoints return the full response at once.

### Honest errors

- Feature not supported by Lenswright (tool use, function calling, embeddings):
  503 `{"error": "will not load", "detail": "..."}`.
- Model not installed: 503 with install hint.
- Unknown path: 404 with `{"error": "not found", "available_paths": [...],
  "models_endpoint": "/v1/models"}`.
- Bad request: 400 with field-level detail.

### Android

Same adapter set, same config table in SharedPreferences. The forwarding
interceptor bypasses all adapter paths and `/v1/realtime` (already planned).
Android adapters translate to the same on-device engines.

### Settings UI

WebUI Settings tab gets an "Adapters" section: table of path → adapter →
enabled toggle, plus "Add custom alias" form. Android Settings gets the same
as a dialog.

## What is left to the builder

- Exact streaming implementation per adapter (SSE framing, chunk boundaries).
- Anthropic tool-use translation (if needed — likely out of scope for v1).
- Gemini function-calling translation (if needed).
- Whether to add a `GET /v1beta/models` discovery endpoint for Gemini clients.
- UI polish (table layout, toggle styling).
