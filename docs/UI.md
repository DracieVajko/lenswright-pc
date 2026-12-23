# Lenswright PC - user interfaces

This repository ships three user-facing surfaces plus the API.

| Surface | Where it lives | How to open | What it is for |
|---|---|---|---|
| **WebUI** | `pc/webui_unified.html` (FastAPI serves it at `/webui`) | `http://127.0.0.1:8101/webui` | The full workbench: Generate, Transcribe, Video, Upscale, Caption, Edit + Inpaint, Voice, Tools + 3D, Outputs, Models, Settings, Tasks |
| **Native desktop app** | `rust/crates/lw-gui` (`lenswright.exe`) | install from the Windows setup / portable ZIP, or `cargo run -p lw-gui` | The same server with a native egui window: Overview, Generate, Transcribe, Upscale, Caption, Edit, Tools, Voice, Outputs, Models, Settings, Tasks |
| **CLI / headless** | `rust/crates/lw-native`, `rust/crates/lw-cli` | `lw-native --help`, `lw-cli --help` | Headless server, scripting, service install |
| **HTTP API** | `rust/crates/lw-server` + `pc/unified` | `GET /openapi.json` on a running server | OpenAI-compatible and native endpoints used by the UIs, Android and the Blender bridge |

## Screenshots and examples

WebUI (generate workspace):

![WebUI generate](showcase/webui-generate.png)

WebUI (tools + 3D):

![WebUI tools](showcase/webui-tools.png)

Native desktop app:

![Native desktop app](showcase/pc-gui.png)

Example output - image generation sample:

![Image output](showcase/example-image.png)

Example output - video transcript + on-screen OCR:

![Video output](showcase/example-video.png)

Example output - the same 3D part through the CAD engine and Forma/Sculta:

![CAD output](showcase/example-cad.png)

Example output - Blender bridge viewport:

![Blender output](showcase/example-blender.png)

## Showcase

Static overview:

![Lenswright PC showcase](showcase/showcase-pc.png)

Animated walkthrough (GIF because GitHub READMEs do not render `<video>`):

![Lenswright PC showcase animation](showcase/showcase-pc.gif)

## Notes

- The WebUI screenshots are real captures of the running server.
- The desktop screenshot is the installed `lenswright.exe` running on a spare port
  with a clean data directory.
- Large models and engine binaries are not part of any screenshot or of this
  repository; they are downloaded on demand.
