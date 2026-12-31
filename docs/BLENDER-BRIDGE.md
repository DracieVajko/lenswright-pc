# Blender bridge (reverse-engineered protocol)

Lenswright talks directly to **MCP for Blender**, the addon that the Cindy
`blender-mcp` plugin drives. This note records what the integration relies on
and what it deliberately does not use.

Analyzed versions on 2026-12-22:

- Cindy plugin `blender-mcp` 1.0.2 (a thin MCP wrapper: `main.js` +
  `node/worker.cjs`, which launches the `mcp-for-blender` executable).
- Blender addon `blender_mcp.py` 2.3, protocol 19, in Blender 5.3.1.

## Transport

- TCP socket on **`127.0.0.1:9876`** (the addon binds `localhost`).
- One request is one JSON object, no length prefix and no newline required:

  ```json
  {"type": "get_scene_info", "params": {}}
  ```

- The reply is one JSON object on the same connection:

  ```json
  {"status": "success", "result": {...}}
  ```

  or

  ```json
  {"status": "error", "message": "Unknown command type: ..."}
  ```

- The addon keeps the connection open and can serve more requests, but the
  Lenswright client sends one request per connection and closes it.
- There is **no authentication and no encryption**. The addon is a local
  desktop control surface; only loopback is used by default
  (`LENS_BLENDER_HOST` / `LENS_BLENDER_PORT` can change it, at the user's own
  risk).

## Commands used by Lenswright

| Command | Params | Result |
|---|---|---|
| `ping` | — | `{pong: true}` |
| `get_addon_info` | — | version, protocol, capabilities, Blender version |
| `get_scene_info` | — | scene name, object count, first objects, material count |
| `get_object_info` | `{name}` | one object's facts |
| `list_scene_items` | `{query, limit}` | compact object list |
| `get_viewport_screenshot` | `{max_size, filepath, format}` | writes a PNG and returns a status object |
| `execute_code` | `{code}` | `{executed: true, result: "<captured stdout>"}` |
| `export_scene` | `{filepath, format: "glb"\\|"fbx", object_names, selection_only, apply_modifiers}` | `{path, bytes, exported}` |

Optional commands exist for Poly Haven / Sketchfab / Poly Pizza assets,
Hyper3D / Hunyuan / Tripo / Meshy / World Labs generation, media jobs and
viewport picking, but they depend on the addon's enabled libraries and API
keys. Lenswright does not proxy them; the Cindy plugin remains the place for
those account-bound generators.

## Capability handshake

`get_addon_info` returns `capabilities` such as `execute_code`,
`get_scene_info`, `get_viewport_screenshot`, `describe_node_type` and
`bpy_api_lookup`, plus `blender_version`. Lenswright's `/v1/blender/status`
returns this verbatim (and never fails when Blender is simply not running).

## Lenswright mapping

| Endpoint | Blender command |
|---|---|
| `GET /v1/blender/status` | `ping` + `get_addon_info` |
| `GET /v1/blender/scene` | `get_scene_info` |
| `GET /v1/blender/objects` | `list_scene_items` |
| `POST /v1/blender/execute` | `execute_code` (requires `confirm=true`) |
| `POST /v1/blender/screenshot` | `get_viewport_screenshot` to a temp file, then the server reads the PNG |
| `POST /v1/blender/import` | generated `execute_code` with version-tolerant import operators |
| `POST /v1/blender/export` | `export_scene` for GLB/FBX, generated code for STL/OBJ/PLY/USD/3MF |

Import is deliberately operator-tolerant: Blender moved importers between
`bpy.ops.wm.*` and `bpy.ops.import_scene.*` across 3.x/4.x/5.x, so the bridge
tries the known candidates in order and reports every error if none exists.

## 3D models from text (native app)

The Rust server (`lw-server/src/model3d.rs`) has its own, smaller link:

| Endpoint | What it does |
|---|---|
| `GET /v1/3d/status` | are Sand3D and Blender installed, is Blender open, current stage |
| `POST /v1/3d/generate` | `{prompt, largest_mm?, model?, engine?}`: the connected text model writes a program; with `engine` `blender` (default) it is Sand3D and a Blender without a window builds it, with `sculta` it is Sculta-Pipe and Sculta builds it |
| `POST /v1/3d/open` | `{path}`: open the saved `.blend`, or the `.glb` of Sculta, in a new Blender |
| `POST /v1/3d/send` | `{path}`: add the `.glb` to the open Blender through the add-on (`execute_code` with an import of this one file) |

The result (`.glb`, `.stl`, `.blend`, `.png` and the program as `.txt`) is kept in Outputs. Sculta makes no `.blend`.

**Sculta** (`lw-server/src/sculta.rs`) needs neither Blender nor a graphics card. The text
model gets the description of the language from the installed program (`sculta spec`).
When Sculta refuses a program, the model gets the reason and may correct it twice. Dust
Research is trained only for Sand3D, so it is refused here.

**Security.** The program is written by a language model and is not trusted. Before it
runs, `blender/build.py` reads its syntax tree and refuses every import except Sand3D,
math and random, private names and file access. It runs with few built-in functions, an
empty environment, without network access for Blender and at most five minutes. This is
**not a sandbox**: a flaw in Blender, Python or Sand3D could still be used, with the
rights of the signed-in user.

Sculta runs with `--no-fs`, so a program cannot read files; its language cannot start
programs and limits lists, faces and nesting. It gets the same small environment and at
most one minute. It also has the rights of the user, so a flaw in Sculta could be used.

## Limits and hardening

- 3 s connect timeout, 60 s default command timeout, 120 s for code/export.
- 64 MiB maximum reply, 64 KiB maximum code payload.
- Absolute paths only; imports must exist and have a known extension.
- Exports refuse to overwrite unless `overwrite=true`.
- `execute_code` is arbitrary code execution inside Blender. The API requires
  an explicit `confirm=true`; the bridge never builds code from unvalidated
  user strings except through `repr()`-escaped paths.

## What is not covered

- Asset-library search and paid 3D generators (Cindy plugin side).
- Viewport picking, telemetry consent, media jobs, node-type introspection and
  the bpy API lookup (available in the addon, not exposed yet).
- Android: Blender is a desktop app. The Android server forwards to a PC
  server when configured, otherwise answers 503.
