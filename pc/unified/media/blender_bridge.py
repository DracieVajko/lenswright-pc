"""Client for the MCP-for-Blender addon that runs inside the local Blender.

Reverse-engineered transport (see docs/BLENDER-BRIDGE.md): a TCP socket on
``127.0.0.1:9876`` carrying one JSON object per request
``{"type": "<command>", "params": {...}}`` and one JSON object per reply
``{"status": "success", "result": ...}`` or ``{"status": "error", "message": ...}``.

There is no authentication and the addon can execute arbitrary Python inside
Blender, so this module only talks to a loopback address by default and the
API requires an explicit ``confirm`` before running user code.
"""
from __future__ import annotations

import json
import os
import socket
import tempfile
from pathlib import Path
from typing import Any

DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 9876
CONNECT_TIMEOUT = 3.0
DEFAULT_TIMEOUT = 60.0
CODE_TIMEOUT = 120.0
MAX_RESPONSE_BYTES = 64 * 1024 * 1024
MAX_CODE_BYTES = 64 * 1024

# Import candidates by extension, tried in order so the same request works on
# Blender 3.x, 4.x and 5.x (operators were moved between wm/import_scene).
IMPORT_FORMATS: dict[str, list[tuple[str, str]]] = {
    ".glb": [("import_scene", "gltf")],
    ".gltf": [("import_scene", "gltf")],
    ".obj": [("wm", "obj_import"), ("import_scene", "obj")],
    ".stl": [("wm", "stl_import"), ("import_scene", "stl")],
    ".ply": [("wm", "ply_import"), ("import_scene", "ply")],
    ".fbx": [("import_scene", "fbx")],
    ".usd": [("wm", "usd_import")],
    ".usda": [("wm", "usd_import")],
    ".usdc": [("wm", "usd_import")],
    ".usdz": [("wm", "usd_import")],
    ".step": [("wm", "step_import")],
    ".stp": [("wm", "step_import")],
    ".iges": [("wm", "iges_import")],
    ".igs": [("wm", "iges_import")],
    ".svg": [("import_curves", "svg")],
    ".dxf": [("import_scene", "dxf")],
    ".3mf": [("import_mesh", "threemf"), ("import_scene", "threemf")],
    ".blend": [("wm", "append")],
}

# Extra export candidates used when the addon's own export_scene (glb/fbx)
# does not cover the requested format.
EXPORT_FORMATS: dict[str, list[tuple[str, str, dict[str, Any]]]] = {
    ".glb": [("export_scene", "gltf", {"export_format": "GLB"})],
    ".gltf": [("export_scene", "gltf", {"export_format": "GLTF_SEPARATE"})],
    ".fbx": [("export_scene", "fbx", {})],
    ".stl": [("wm", "stl_export", {}), ("export_mesh", "stl", {})],
    ".obj": [("wm", "obj_export", {}), ("export_scene", "obj", {})],
    ".ply": [("wm", "ply_export", {}), ("export_mesh", "ply", {})],
    ".usd": [("wm", "usd_export", {})],
    ".usdz": [("wm", "usd_export", {})],
    ".3mf": [("export_mesh", "threemf", {})],
}


class BlenderError(RuntimeError):
    """Base error for the Blender bridge."""


class BlenderUnavailable(BlenderError):
    """Blender is not running or the addon is not listening."""


class BlenderCommandError(BlenderError):
    """The addon ran the command and reported an error."""


def _normalise_extension(path: str, fmt: str) -> str:
    ext = (fmt or Path(path).suffix).strip().lower()
    if ext and not ext.startswith("."):
        ext = "." + ext
    return ext


class BlenderBridge:
    def __init__(self, host: str | None = None, port: int | None = None,
                 timeout: float = DEFAULT_TIMEOUT):
        self.host = host or os.environ.get("LENS_BLENDER_HOST", DEFAULT_HOST)
        self.port = int(port or os.environ.get("LENS_BLENDER_PORT", DEFAULT_PORT))
        self.timeout = timeout

    # -- transport ---------------------------------------------------------
    def _request(self, command: str, params: dict[str, Any] | None = None,
                 timeout: float | None = None) -> Any:
        payload = json.dumps({"type": command, "params": params or {}}).encode("utf-8")
        try:
            sock = socket.create_connection((self.host, self.port), timeout=CONNECT_TIMEOUT)
        except OSError as exc:
            raise BlenderUnavailable(
                f"cannot reach Blender at {self.host}:{self.port} "
                f"(is Blender running with the MCP addon started?): {exc}") from exc
        try:
            sock.settimeout(timeout or self.timeout)
            sock.sendall(payload)
            buffer = b""
            decoder = json.JSONDecoder()
            while len(buffer) < MAX_RESPONSE_BYTES:
                data = sock.recv(65536)
                if not data:
                    break
                buffer += data
                try:
                    text = buffer.decode("utf-8")
                except UnicodeDecodeError:
                    continue  # a multi-byte character split across reads
                try:
                    obj, _ = decoder.raw_decode(text.lstrip())
                except json.JSONDecodeError:
                    continue
                return self._unwrap(obj)
            raise BlenderUnavailable("Blender closed the connection without a complete reply")
        except socket.timeout as exc:
            raise BlenderUnavailable(f"Blender did not answer within {timeout or self.timeout:.0f}s") from exc
        except OSError as exc:
            raise BlenderUnavailable(f"Blender connection failed: {exc}") from exc
        finally:
            sock.close()

    @staticmethod
    def _unwrap(obj: Any) -> Any:
        if not isinstance(obj, dict):
            return obj
        if obj.get("status") == "error":
            raise BlenderCommandError(str(obj.get("message") or "Blender command failed"))
        return obj.get("result", obj)

    # -- commands ----------------------------------------------------------
    def status(self) -> dict[str, Any]:
        """Never raises: diagnostics say whether Blender is reachable."""
        base = {"host": self.host, "port": self.port, "connected": False}
        try:
            pong = self._request("ping", timeout=5)
            info = self._request("get_addon_info", timeout=5)
            base.update({"connected": True, "ping": pong, "addon": info})
        except BlenderError as exc:
            base["reason"] = str(exc)[:400]
        return base

    def scene_info(self, **params: Any) -> Any:
        return self._request("get_scene_info", params)

    def object_info(self, name: str) -> Any:
        if not name.strip():
            raise ValueError("object name is required")
        return self._request("get_object_info", {"name": name})

    def list_scene_items(self, query: str = "", limit: int = 30) -> Any:
        return self._request("list_scene_items", {"query": query, "limit": int(limit)})

    def execute_code(self, code: str, timeout: float = CODE_TIMEOUT) -> Any:
        if not code or not code.strip():
            raise ValueError("code is required")
        if len(code.encode("utf-8")) > MAX_CODE_BYTES:
            raise ValueError(f"code is larger than {MAX_CODE_BYTES // 1024} KiB")
        return self._request("execute_code", {"code": code}, timeout=timeout)

    def screenshot(self, max_size: int = 800) -> dict[str, Any]:
        """Ask Blender for a viewport PNG, then read it on this (same) machine."""
        size = max(64, min(int(max_size), 4096))
        fd, tmp = tempfile.mkstemp(prefix="lenswright-blender-", suffix=".png")
        os.close(fd)
        try:
            result = self._request(
                "get_viewport_screenshot",
                {"max_size": size, "filepath": tmp, "format": "png"},
                timeout=60,
            )
            data = Path(tmp).read_bytes()
        finally:
            Path(tmp).unlink(missing_ok=True)
        import base64
        return {
            "format": "png",
            "max_size": size,
            "image": base64.b64encode(data).decode("ascii"),
            "bytes": len(data),
            "blender": result,
        }

    def import_file(self, path: str) -> dict[str, Any]:
        src = Path(path).expanduser()
        if not src.is_absolute():
            raise ValueError("path must be absolute")
        if not src.is_file():
            raise ValueError(f"file not found: {src}")
        ext = _normalise_extension(str(src), "")
        candidates = IMPORT_FORMATS.get(ext)
        if not candidates:
            raise ValueError(
                f"unsupported import format: {ext or '(none)'}; "
                f"supported: {', '.join(sorted(IMPORT_FORMATS))}")
        code = _IMPORT_CODE % (str(src), candidates)
        return self.execute_code(code)

    def export_file(self, path: str, fmt: str = "", object_names: list[str] | None = None,
                    selection_only: bool = False, apply_modifiers: bool = True,
                    overwrite: bool = False) -> dict[str, Any]:
        dest = Path(path).expanduser()
        if not dest.is_absolute():
            raise ValueError("path must be absolute")
        ext = _normalise_extension(str(dest), fmt)
        if dest.exists() and not overwrite:
            raise ValueError(f"refusing to overwrite existing file: {dest} (pass overwrite=true)")
        if ext in (".glb", ".fbx"):
            result = self._request("export_scene", {
                "filepath": str(dest),
                "format": ext.lstrip("."),
                "object_names": object_names or [],
                "selection_only": bool(selection_only),
                "apply_modifiers": bool(apply_modifiers),
            }, timeout=CODE_TIMEOUT)
            return {"path": str(dest), "format": ext, "result": result}
        candidates = EXPORT_FORMATS.get(ext)
        if not candidates:
            raise ValueError(
                f"unsupported export format: {ext or '(none)'}; "
                f"supported: {', '.join(sorted(EXPORT_FORMATS))}")
        code = _EXPORT_CODE % (str(dest), candidates)
        result = self.execute_code(code)
        return {"path": str(dest), "format": ext, "result": result}


_IMPORT_CODE = """
import bpy
path = %r
candidates = %r
before = set(bpy.data.objects)
errors = []
imported = False
for module, op in candidates:
    fn = getattr(getattr(bpy.ops, module, None), op, None)
    if fn is None:
        errors.append(module + "." + op + ": not available")
        continue
    try:
        fn(filepath=path)
        imported = True
        break
    except Exception as exc:
        errors.append(module + "." + op + ": " + str(exc))
if not imported:
    raise RuntimeError("could not import " + path + ": " + "; ".join(errors))
new = [o.name for o in bpy.data.objects if o not in before]
print("imported " + str(len(new)) + " objects: " + ", ".join(new[:20]))
"""

_EXPORT_CODE = """
import bpy, os
path = %r
candidates = %r
os.makedirs(os.path.dirname(path), exist_ok=True)
errors = []
exported = False
for module, op, kwargs in candidates:
    fn = getattr(getattr(bpy.ops, module, None), op, None)
    if fn is None:
        errors.append(module + "." + op + ": not available")
        continue
    try:
        fn(filepath=path, **kwargs)
        exported = True
        break
    except Exception as exc:
        errors.append(module + "." + op + ": " + str(exc))
if not exported:
    raise RuntimeError("could not export " + path + ": " + "; ".join(errors))
print("exported " + path + " (" + str(os.path.getsize(path)) + " bytes)")
"""
