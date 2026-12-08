"""Minimal MCP (Model Context Protocol) stdio client.

Talks JSON-RPC 2.0 over a child process's stdin/stdout, the transport used by
Blender MCP servers and most local MCP servers. One short-lived client per
server command keeps lifecycle simple; callers decide how long to keep it.

No MCP code is copied from any server; this is an independent client for the
published protocol.
"""
from __future__ import annotations

import json
import os
import queue
import subprocess
import threading
import time
from dataclasses import dataclass, field

PROTOCOL_VERSION = "2025-06-18"
CLIENT_NAME = "lenswright"
CLIENT_VERSION = "0.9.0"


class McpError(RuntimeError):
    """The MCP server refused, exited or timed out."""


@dataclass
class McpTool:
    name: str
    description: str = ""
    input_schema: dict = field(default_factory=dict)


class McpStdioClient:
    def __init__(self, command: list[str], cwd: str | None = None,
                 env: dict | None = None, timeout: float = 30.0):
        self.command = list(command)
        self.cwd = cwd
        self.env = dict(env or {})
        self.timeout = timeout
        self._proc: subprocess.Popen | None = None
        self._next_id = 1
        self._id_lock = threading.Lock()
        self._queue: queue.Queue = queue.Queue()
        self._stderr: list[str] = []

    def __enter__(self) -> "McpStdioClient":
        self.start()
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    # ---------- lifecycle ----------

    def start(self) -> dict:
        env = dict(os.environ)
        env.update(self.env)
        try:
            self._proc = subprocess.Popen(
                self.command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.PIPE, text=True, encoding="utf-8",
                cwd=self.cwd, env=env, bufsize=1)
        except OSError as e:
            raise McpError(f"cannot start MCP server {self.command[0]}: {e}") from e
        threading.Thread(target=self._read_stdout, daemon=True).start()
        threading.Thread(target=self._drain_stderr, daemon=True).start()
        result = self._request("initialize", {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": CLIENT_NAME, "version": CLIENT_VERSION},
        })
        self._notify("notifications/initialized")
        return result

    def close(self) -> None:
        proc, self._proc = self._proc, None
        if proc is None:
            return
        try:
            if proc.stdin:
                proc.stdin.close()
        except Exception:
            pass
        try:
            proc.terminate()
            proc.wait(timeout=5)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass

    # ---------- protocol ----------

    def list_tools(self) -> list[McpTool]:
        result = self._request("tools/list", {})
        return [
            McpTool(t.get("name", ""), t.get("description", "") or "",
                    t.get("inputSchema") or {})
            for t in result.get("tools", [])
        ]

    def call_tool(self, name: str, arguments: dict | None = None) -> dict:
        return self._request("tools/call", {"name": name, "arguments": arguments or {}})

    # ---------- transport ----------

    def _read_stdout(self) -> None:
        proc = self._proc
        if proc is None or proc.stdout is None:
            return
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                self._queue.put(json.loads(line))
            except json.JSONDecodeError:
                continue
        self._queue.put(None)  # EOF

    def _drain_stderr(self) -> None:
        proc = self._proc
        if proc is None or proc.stderr is None:
            return
        for line in proc.stderr:
            self._stderr.append(line.rstrip())
            del self._stderr[:-50]

    def _tail(self) -> str:
        return "; ".join(self._stderr[-3:])

    def _send(self, message: dict) -> None:
        proc = self._proc
        if proc is None or proc.stdin is None or proc.poll() is not None:
            raise McpError("MCP server is not running" + (f": {self._tail()}" if self._stderr else ""))
        try:
            proc.stdin.write(json.dumps(message) + "\n")
            proc.stdin.flush()
        except OSError as e:
            raise McpError(f"MCP server write failed: {e}") from e

    def _notify(self, method: str, params: dict | None = None) -> None:
        message = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            message["params"] = params
        self._send(message)

    def _request(self, method: str, params: dict | None = None) -> dict:
        with self._id_lock:
            message_id = self._next_id
            self._next_id += 1
        message = {"jsonrpc": "2.0", "id": message_id, "method": method}
        if params is not None:
            message["params"] = params
        self._send(message)
        deadline = time.monotonic() + self.timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise McpError(f"MCP request timed out: {method}")
            try:
                item = self._queue.get(timeout=remaining)
            except queue.Empty:
                raise McpError(f"MCP request timed out: {method}") from None
            if item is None:
                raise McpError("MCP server exited" + (f": {self._tail()}" if self._stderr else ""))
            if item.get("id") != message_id:
                continue  # notification or an older response
            if "error" in item:
                raise McpError(item["error"].get("message", "MCP error"))
            return item.get("result") or {}
