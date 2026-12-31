# PC / Android parity audit

- PC route patterns: 120
- Android route patterns: 75
- Shared: 62
- PC-only (declared): 58
- Android-only (declared): 13
- Undeclared drift: 0
- Stale allowlist entries: 0

## Declared platform differences

| Side | Pattern | Behaviour | Reason |
|---|---|---|---|
| PC | `/` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/transcribe` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/3d/formats` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/audio/transcribe-batch` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/autostart` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/benchmarks` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/blender/execute` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/export` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/import` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/objects` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/scene` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/screenshot` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/blender/status` | 503 | Only in the old Python server of the PC version; both apps use /v1/3d/*. |
| PC | `/v1/catalogue/categories` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/catalogue/resolve/{}` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/cleanup` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/connections` | 503 | Finds programs with text models that run on this PC; on a phone enter their address in Settings. |
| PC | `/v1/context/estimate` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/diagnostics/preview` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/documents/svg` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/ffmpeg/compress` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/convert-audio` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/convert-image` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/convert-video` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/extract-audio` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/info` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/run` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/ffmpeg/trim` | 503 | Android has the same work under /v1/ffmpeg/{op}; what its codecs cannot do is answered with 503. |
| PC | `/v1/images/face-restore` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/images/restore-upscale` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/add/status/{}` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/preflight` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/release` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/resident` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/transports` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/models/warm` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/moe/cache-plan` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/outputs/open` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/outputs/open-file` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtime-packages` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtime-packages/{}` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtime-packages/{}/install` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtimes` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtimes/catalog` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/runtimes/{}` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/settings/secrets` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/settings/secrets/test/hf` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/settings/secrets/test/llm` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/studios` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/studios/recommend` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/studios/{}` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/tasks` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/tasks/{}/run` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/text/process` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/update/apply` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/update/check` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/v1/upscale/vendors` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| PC | `/webui` | 503 | Not implemented on Android; the Android server answers 503 with this reason. |
| Android | `/v1/audio/voices/clone` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/audio/voices/{}` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/compatibility` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/documents/create` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/ffmpeg/{}` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/les/generate` | 503 | Own text generation was removed from the PC version; use a connected program. |
| Android | `/v1/les/models` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/mcp/servers` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/mcp/servers/{}` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/mcp/servers/{}/test` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/text/summarize` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/text/summarize/download` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
| Android | `/v1/text/summarize/status` | 503 | Android-specific endpoint; the PC server answers 503 with this reason. |
