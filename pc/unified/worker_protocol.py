"""JSON-line worker protocol shared by the Core and inference workers.

No pickle, no code execution from messages, hard size limits. Every message is
a JSON object with `type`, `id` and `payload`.
"""
from __future__ import annotations

import json
from typing import Any

PROTOCOL_VERSION = "1.0"
MAX_MESSAGE_BYTES = 1024 * 1024

HELLO = "HELLO"
HELLO_ACK = "HELLO_ACK"
CAPABILITIES = "CAPABILITIES"
CAPABILITIES_ACK = "CAPABILITIES_ACK"
LOAD = "LOAD"
LOADED = "LOADED"
INFER = "INFER"
RESULT = "RESULT"
CANCEL = "CANCEL"
CANCELLED = "CANCELLED"
METRICS = "METRICS"
METRICS_ACK = "METRICS_ACK"
UNLOAD = "UNLOAD"
UNLOADED = "UNLOADED"
SHUTDOWN = "SHUTDOWN"
BYE = "BYE"
ERROR = "ERROR"

REQUEST_TYPES = (HELLO, CAPABILITIES, LOAD, INFER, CANCEL, METRICS, UNLOAD,
                 SHUTDOWN)


class ProtocolError(ValueError):
    pass


def encode(message: dict[str, Any]) -> bytes:
    if not isinstance(message, dict):
        raise ProtocolError("message must be an object")
    if not message.get("type"):
        raise ProtocolError("message has no type")
    try:
        raw = json.dumps(message, ensure_ascii=False,
                         separators=(",", ":")).encode("utf-8")
    except (TypeError, ValueError) as exc:
        raise ProtocolError(f"message is not JSON-serialisable: {exc}") from exc
    if len(raw) > MAX_MESSAGE_BYTES:
        raise ProtocolError(f"message exceeds {MAX_MESSAGE_BYTES} bytes")
    return raw + b"\n"


def decode(line: bytes | str) -> dict[str, Any]:
    if isinstance(line, bytes):
        if len(line) > MAX_MESSAGE_BYTES + 1:
            raise ProtocolError("message exceeds the size limit")
        try:
            text = line.decode("utf-8")
        except UnicodeDecodeError as exc:
            raise ProtocolError("message is not UTF-8") from exc
    else:
        text = line
    text = text.strip()
    if not text:
        raise ProtocolError("empty message")
    if len(text.encode("utf-8")) > MAX_MESSAGE_BYTES:
        raise ProtocolError("message exceeds the size limit")
    try:
        message = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ProtocolError(f"invalid JSON: {exc.msg}") from exc
    if not isinstance(message, dict):
        raise ProtocolError("message must be a JSON object")
    if not message.get("type"):
        raise ProtocolError("message has no type")
    return message


def request(kind: str, payload: dict[str, Any] | None = None,
            request_id: str = "") -> dict[str, Any]:
    if kind not in REQUEST_TYPES:
        raise ProtocolError(f"unknown request type: {kind}")
    return {"type": kind, "id": request_id, "payload": payload or {}}


def response(kind: str, request_id: str,
             payload: dict[str, Any] | None = None) -> dict[str, Any]:
    return {"type": kind, "id": request_id, "payload": payload or {}}


def error(request_id: str, message: str) -> dict[str, Any]:
    return response(ERROR, request_id, {"error": str(message)[:2000]})
