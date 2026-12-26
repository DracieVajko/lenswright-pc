# Lenswright PC - user interfaces

This repository ships three user-facing surfaces plus the API.

| Surface | Where it lives | How to open | What it is for |
|---|---|---|---|
| **WebUI** | `pc/webui_unified.html` (the server has it built in at `/webui`) | `http://127.0.0.1:8101/webui` | The full workbench: Overview, Generate, Edit, Upscale, Describe, Transcribe, Video, Voice, Outputs, Models, Tools (FFmpeg, 3D), Tasks, Settings. English and Slovak |
| **Native desktop app** | `rust/crates/lw-gui` (`lenswright.exe`) | install from the Windows setup / portable ZIP, or `cargo run -p lw-gui` | The same server with a native egui window: Overview, Generate, Edit, Upscale, Describe, Transcribe, Voice, Chat, Outputs, Models, Tasks, Settings. English and Slovak, see [DESKTOP.md](DESKTOP.md) |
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

![The WebUI with example data](showcase/showcase-pc.png)

Animated walkthrough (GIF because GitHub READMEs do not render `<video>`):

![A walk through the pages of the WebUI](showcase/showcase-pc.gif)

## Language and look of the WebUI

- The language follows the browser (Slovak, otherwise English) until one is
  chosen in Settings > General. Theme, colour, text size (90 to 150 %) and less
  motion are there too. The choices are kept in the browser.
- The Slovak texts are the `SK` table in `pc/webui_unified.html`, keyed by the
  English text. A text without a translation fails
  `tests/test_webui_translation.py` or `tests/web/test_language.py`.
- The technical log, messages that come from the server or an engine, and names
  of files and models are shown as they are, mostly in English.

## Notes

- The WebUI pictures are captures of the real page filled with invented data;
  `python -m tests.web.make_showcase` in `pc/` draws them again.
- The desktop picture is drawn by the `pictures` test with example data.
- Large models and engine binaries are not part of any screenshot or of this
  repository; they are downloaded on demand.
