"""HTTP surface for configured MCP servers (Blender and others).

Server commands come only from the local ``pc/mcp_servers.json`` file, never
from request data, so the API cannot be used to execute arbitrary commands.
"""
from __future__ import annotations

import json
from pathlib import Path

from fastapi import APIRouter
from fastapi.responses import JSONResponse
from pydantic import BaseModel

from unified.mcp_client import McpError, McpStdioClient

router = APIRouter()
CONFIG = Path(__file__).resolve().parent.parent / "mcp_servers.json"


def _load() -> list[dict]:
    if not CONFIG.is_file():
        return []
    try:
        data = json.loads(CONFIG.read_text(encoding="utf-8"))
    except Exception:
        return []
    rows = data.get("servers") if isinstance(data, dict) else None
    if not isinstance(rows, list):
        return []
    return [s for s in rows
            if isinstance(s, dict) and s.get("id") and s.get("command")]


def _find(server_id: str) -> dict | None:
    return next((s for s in _load() if s.get("id") == server_id), None)


def _client(server: dict) -> McpStdioClient:
    return McpStdioClient(
        [server["command"], *[str(a) for a in server.get("args", [])]],
        cwd=server.get("cwd") or None,
        env=server.get("env") or None,
        timeout=float(server.get("timeout", 30)),
    )


class ToolCallRequest(BaseModel):
    server_id: str
    tool: str
    arguments: dict = {}


@router.get("/v1/mcp/servers")
def list_servers():
    return {
        "servers": [
            {"id": s["id"], "name": s.get("name", s["id"]),
             "enabled": bool(s.get("enabled", True))}
            for s in _load()
        ],
        "config": str(CONFIG),
    }


@router.get("/v1/mcp/servers/{server_id}/tools")
def list_tools(server_id: str):
    server = _find(server_id)
    if server is None:
        return JSONResponse(status_code=404, content={"error": f"unknown MCP server: {server_id}"})
    try:
        with _client(server) as client:
            tools = client.list_tools()
    except McpError as e:
        return JSONResponse(status_code=503, content={
            "error": "mcp_error", "reason": str(e), "server_id": server_id})
    return {
        "server_id": server_id,
        "tools": [
            {"name": t.name, "description": t.description, "input_schema": t.input_schema}
            for t in tools
        ],
    }


@router.post("/v1/mcp/tools/call")
def call_tool(req: ToolCallRequest):
    server = _find(req.server_id)
    if server is None:
        return JSONResponse(status_code=404, content={"error": f"unknown MCP server: {req.server_id}"})
    try:
        with _client(server) as client:
            result = client.call_tool(req.tool, req.arguments)
    except McpError as e:
        return JSONResponse(status_code=503, content={
            "error": "mcp_error", "reason": str(e),
            "server_id": req.server_id, "tool": req.tool})
    return {"server_id": req.server_id, "tool": req.tool, "result": result}
