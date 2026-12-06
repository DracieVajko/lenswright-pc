"""Deterministic worker used by the protocol tests. No model, no weights."""
import json
import os
import sys
import time

sys.path.insert(0, os.getcwd())

from unified import worker_protocol as wp  # noqa: E402

runs = 0
loaded = False


def send(kind, request_id, payload=None):
    sys.stdout.write(
        json.dumps(wp.response(kind, request_id, payload),
                   separators=(",", ":")).encode("utf-8").decode("utf-8") + "\n")
    sys.stdout.flush()


def main():
    global runs, loaded
    for raw in sys.stdin.buffer:
        message = wp.decode(raw)
        kind = message.get("type")
        request_id = str(message.get("id") or "")
        payload = message.get("payload") or {}
        if kind == wp.HELLO:
            send(wp.HELLO_ACK, request_id, {"protocol": wp.PROTOCOL_VERSION})
        elif kind == wp.CAPABILITIES:
            send(wp.CAPABILITIES_ACK, request_id,
                 {"capabilities": ["echo"], "runtime": "fake"})
        elif kind == wp.LOAD:
            loaded = True
            send(wp.LOADED, request_id, {"handle": "h1"})
        elif kind == wp.INFER:
            text = str(payload.get("text") or "")
            if text == "crash":
                sys.exit(3)
            if text == "slow":
                time.sleep(0.4)
            if not loaded:
                send(wp.ERROR, request_id, {"error": "model is not loaded"})
                continue
            runs += 1
            send(wp.RESULT, request_id, {"text": text[::-1], "runs": runs})
        elif kind == wp.CANCEL:
            send(wp.CANCELLED, request_id, {"cancelled": False})
        elif kind == wp.METRICS:
            send(wp.METRICS_ACK, request_id, {"runs": runs})
        elif kind == wp.UNLOAD:
            loaded = False
            send(wp.UNLOADED, request_id, {"handle": "h1"})
        elif kind == wp.SHUTDOWN:
            send(wp.BYE, request_id, {})
            return
        else:
            send(wp.ERROR, request_id, {"error": f"unknown type {kind}"})


if __name__ == "__main__":
    main()
