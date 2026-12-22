"""Blender bridge and 3D-source API.

Blender is a desktop application, so Android cannot run it; the Android server
forwards these routes to a configured PC server or answers an honest 503.
"""
from __future__ import annotations

import logging
import uuid
from typing import Any

from fastapi import APIRouter
from fastapi.responses import JSONResponse
from pydantic import BaseModel, Field

from unified.media.blender_bridge import (
    EXPORT_FORMATS,
    IMPORT_FORMATS,
    BlenderBridge,
    BlenderCommandError,
    BlenderError,
    BlenderUnavailable,
)

logger = logging.getLogger(__name__)
router = APIRouter()


class ExecuteRequest(BaseModel):
    code: str = ""
    timeout: int = 120
    confirm: bool = False
    request_id: str = ""


class ImportRequest(BaseModel):
    path: str
    format: str = ""
    request_id: str = ""


class ExportRequest(BaseModel):
    path: str
    format: str = ""
    object_names: list[str] = Field(default_factory=list)
    selection_only: bool = False
    apply_modifiers: bool = True
    overwrite: bool = False
    request_id: str = ""


class ScreenshotRequest(BaseModel):
    max_size: int = 800
    request_id: str = ""


def _bridge() -> BlenderBridge:
    return BlenderBridge()


def _rid(value: str) -> str:
    return value or f"req-{uuid.uuid4().hex[:8]}"


def _error(exc: Exception, rid: str = "") -> JSONResponse:
    if isinstance(exc, BlenderUnavailable):
        return JSONResponse(status_code=503, content={
            "error": "Blender is not available", "detail": str(exc), "request_id": rid})
    if isinstance(exc, BlenderCommandError):
        return JSONResponse(status_code=502, content={
            "error": "Blender command failed", "detail": str(exc), "request_id": rid})
    if isinstance(exc, ValueError):
        return JSONResponse(status_code=400, content={
            "error": str(exc), "request_id": rid})
    logger.exception("blender route failed")
    return JSONResponse(status_code=500, content={
        "error": "Blender bridge failure", "detail": str(exc)[:300], "request_id": rid})


@router.get("/v1/blender/status")
def blender_status() -> dict[str, Any]:
    """Diagnostics: reachable or not, addon version, capabilities."""
    return _bridge().status()


@router.get("/v1/blender/scene")
def blender_scene() -> Any:
    try:
        return {"scene": _bridge().scene_info()}
    except Exception as exc:  # noqa: BLE001 - mapped to an honest HTTP error
        return _error(exc)


@router.get("/v1/blender/objects")
def blender_objects(query: str = "", limit: int = 30) -> Any:
    try:
        return {"objects": _bridge().list_scene_items(query=query, limit=int(limit))}
    except Exception as exc:  # noqa: BLE001
        return _error(exc)


@router.post("/v1/blender/execute")
def blender_execute(req: ExecuteRequest) -> Any:
    """Run bpy code in Blender. Arbitrary code: confirm=true is mandatory."""
    rid = _rid(req.request_id)
    if not req.confirm:
        return JSONResponse(status_code=400, content={
            "error": "confirm=true is required to run code inside Blender",
            "request_id": rid})
    try:
        result = _bridge().execute_code(req.code, timeout=max(5, min(req.timeout, 600)))
        return {"request_id": rid, "ok": True, "result": result}
    except Exception as exc:  # noqa: BLE001
        return _error(exc, rid)


@router.post("/v1/blender/screenshot")
def blender_screenshot(req: ScreenshotRequest) -> Any:
    rid = _rid(req.request_id)
    try:
        return {"request_id": rid, **_bridge().screenshot(req.max_size)}
    except Exception as exc:  # noqa: BLE001
        return _error(exc, rid)


@router.post("/v1/blender/import")
def blender_import(req: ImportRequest) -> Any:
    """Import STEP/STL/OBJ/GLB/PLY/FBX/USD/SVG/3MF/… from a local file."""
    rid = _rid(req.request_id)
    try:
        return {"request_id": rid, "ok": True, **_bridge().import_file(req.path)}
    except Exception as exc:  # noqa: BLE001
        return _error(exc, rid)


@router.post("/v1/blender/export")
def blender_export(req: ExportRequest) -> Any:
    """Export the scene (or named objects) to GLB/FBX/STL/OBJ/PLY/USD/3MF."""
    rid = _rid(req.request_id)
    try:
        return {"request_id": rid, "ok": True, **_bridge().export_file(
            req.path, fmt=req.format, object_names=req.object_names,
            selection_only=req.selection_only, apply_modifiers=req.apply_modifiers,
            overwrite=req.overwrite)}
    except Exception as exc:  # noqa: BLE001
        return _error(exc, rid)


@router.get("/v1/3d/formats")
def formats_3d() -> dict[str, Any]:
    """What Lenswright can accept and produce for CAD/3D work."""
    return {
        "schema_version": "1.0",
        "engines": {
            "cad": {
                "endpoint": "POST /v1/3d/generate",
                "what": "text/parameters -> parametric B-rep (build123d/OCP)",
                "formats": ["glb", "stl", "step", "obj"],
                "runtime": "optional (requirements-cad.txt); honest 503 without it",
            },
            "blender": {
                "endpoint": "POST /v1/blender/execute | /import | /export | /screenshot",
                "what": "live Blender scene: modeling, modifiers, materials, render",
                "formats_in": sorted(IMPORT_FORMATS),
                "formats_out": sorted(EXPORT_FORMATS),
                "requires": "Blender running with the MCP addon on 127.0.0.1:9876",
            },
        },
        "sources": [
            "text or dimensions (CAD script)",
            "STEP / IGES (engineering CAD)",
            "STL / OBJ / GLB / PLY / 3MF / FBX / USD (mesh and scan)",
            "SVG / DXF (2D profiles, extruded in Blender)",
            "existing .blend scenes",
            "image or text prompts (asset generators through Blender plugins)",
        ],
        "notes": [
            "Blender is a desktop app: Android forwards to a PC server or returns 503.",
            "Code execution in Blender requires confirm=true.",
            "Model weights and engine binaries are never stored in the repository.",
        ],
    }
