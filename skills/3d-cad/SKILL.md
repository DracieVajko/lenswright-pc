---
name: 3d-cad
description: Model, inspect, convert, render and print 3D parts from any source - a written specification or dimensions, STEP/IGES, STL/OBJ/GLB/PLY/3MF/FBX/USD meshes, SVG/DXF profiles, an existing .blend scene, an image reference, a scan, or a text-to-3D asset. Use whenever the task is about a 3D model, CAD, a mechanism, an enclosure, a bracket, a printable part or a Blender scene.
---

# 3D / CAD from any source

Two engines, one workflow. Pick by the **source** you were given and the
**output** the person needs.

## Pick the engine

| Source / goal | Engine | Entry |
|---|---|---|
| Written dimensions, a spec, a mechanism, a printable part that needs exact fits | Parametric CAD (build123d) | `POST /v1/3d/generate` |
| STEP / IGES / STL / OBJ / GLB / PLY / 3MF / FBX / USD / SVG / DXF file | Blender import | `POST /v1/blender/import` |
| Edit an existing Blender scene, modifiers, materials, rig, animation | Blender code | `POST /v1/blender/execute` |
| Export GLB / FBX / STL / OBJ / PLY / USD / 3MF | Blender export | `POST /v1/blender/export` |
| Look at the result | Blender screenshot | `POST /v1/blender/screenshot` |
| Asset libraries (Poly Haven, Sketchfab, Poly Pizza), image/text-to-3D | Blender MCP plugin | `search_assets`, `import_asset`, `generate_3d` |
| What can this deployment accept? | Capability query | `GET /v1/3d/formats` |

`GET /v1/blender/status` first for any Blender work: it reports whether
Blender is running, the addon version and its capabilities. If it is not
reachable, the honest answer is a 503 with the reason - do not pretend a model
was made.

## Formats

**In:** `.glb .gltf .obj .stl .ply .fbx .usd .usda .usdc .usdz .step .stp .iges .igs .svg .dxf .3mf .blend`
**Out:** `.glb .gltf .fbx .stl .obj .ply .usd .usdz .3mf` (CAD endpoint: `.glb .stl .step .obj`)

STEP and IGES are B-rep engineering formats: import them, keep exact
dimensions, and re-export a mesh only for viewing/printing. A mesh cannot
become a true B-rep again - say that instead of silently "converting" it.

## Workflow

1. **Identify the source.** A file, a number, a picture, an existing scene?
   Read `GET /v1/3d/formats` if unsure what this server supports.
2. **Inspect before editing.** `GET /v1/blender/scene` or
   `GET /v1/blender/objects?query=...`; for CAD, measure the built part.
3. **Fix units and scale first.** Blender is metres by default; CAD is
   millimetres. State the assumption when the source does not say.
4. **Model or edit.**
   - CAD: prompt with dimensions, tolerances, material and print process.
   - Blender: prefer small, verifiable `bpy` steps over one giant script.
5. **Export the requested format**, to an absolute path, with `overwrite`
   only when the person agreed.
6. **Show the result.** Screenshot or viewport image, plus the exported file
   path. A number comes from geometry, never from a picture.
7. **For printing**, check the process: `cad model dfm` on the CAD side, or
   the `print3d` skill for slicing.

## Recipes

**Dimensions -> printable bracket**
```json
POST /v1/3d/generate
{"prompt": "L bracket 80x60x6 mm, 4x M4 holes, PETG, FDM", "format": "step"}
```

**STEP from a vendor -> GLB preview**
```json
POST /v1/blender/import  {"path": "D:/parts/vendor.step"}
POST /v1/blender/export  {"path": "D:/out/vendor.glb", "overwrite": true}
POST /v1/blender/screenshot {"max_size": 1000}
```

**Mesh repair / scale**
```json
POST /v1/blender/execute
{"confirm": true, "code": "import bpy; o=bpy.context.selected_objects[0]; o.scale=(0.001,0.001,0.001)"}
```

**SVG/DXF profile -> solid**
Import the profile, then extrude in Blender code; export STL/3MF.

## Rules

- Running code in Blender is arbitrary code execution: pass `confirm=true`
  only for code you wrote and reviewed, never blindly for user text.
- Blender is a desktop app. On Android the route forwards to a configured PC
  server or returns 503; there is no on-device Blender.
- Never commit model weights, engine binaries, `models/`, `jniLibs/`,
  `dist/` or generated 3D outputs. Keep them in an external cache.
- Attribute assets and respect their licence (Poly Haven CC0, Sketchfab
  varies, Poly Pizza CC0/CC-BY).
- Report what is approximate: a mesh preview is not a manufacturing CAD file.
