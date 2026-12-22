"""Blender bridge transport tests against a fake addon socket."""
import json
import socket
import threading
import time

import pytest

from unified.media import blender_bridge as bb


class FakeBlender:
    """Minimal stand-in for the MCP-for-Blender addon (one JSON per socket)."""

    def __init__(self, handler):
        self.handler = handler
        self.commands = []
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(5)
        self.port = self.sock.getsockname()[1]
        self._stop = threading.Event()
        self.thread = threading.Thread(target=self._serve, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self._stop.set()
        self.sock.close()
        self.thread.join(timeout=3)

    def _serve(self):
        while not self._stop.is_set():
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            with conn:
                data = b""
                while True:
                    chunk = conn.recv(4096)
                    if not chunk:
                        break
                    data += chunk
                    try:
                        command = json.loads(data.decode("utf-8"))
                        break
                    except json.JSONDecodeError:
                        continue
                if not data:
                    continue
                self.commands.append(command)
                reply = self.handler(command)
                if reply is not None:
                    conn.sendall(json.dumps(reply).encode("utf-8"))


def _ok(result):
    return {"status": "success", "result": result}


def test_status_reads_the_addon_handshake():
    def handler(cmd):
        if cmd["type"] == "ping":
            return _ok({"pong": True})
        if cmd["type"] == "get_addon_info":
            return _ok({"blender_version": "5.3.1", "protocol_version": 19})
        return _ok({})

    with FakeBlender(handler) as fake:
        status = bb.BlenderBridge(port=fake.port).status()
    assert status["connected"] is True
    assert status["addon"]["blender_version"] == "5.3.1"
    assert status["port"] == fake.port


def test_status_is_honest_when_blender_is_not_running():
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    status = bb.BlenderBridge(port=port, timeout=0.5).status()
    assert status["connected"] is False
    assert "cannot reach Blender" in status["reason"]


def test_addon_error_becomes_a_command_error():
    with FakeBlender(lambda cmd: {"status": "error", "message": "Unknown command type: nope"}) as fake:
        with pytest.raises(bb.BlenderCommandError, match="Unknown command"):
            bb.BlenderBridge(port=fake.port).scene_info()


def test_timeout_is_reported_as_unavailable():
    def slow(cmd):
        time.sleep(0.6)
        return _ok({})

    with FakeBlender(slow) as fake:
        with pytest.raises(bb.BlenderUnavailable, match="did not answer"):
            bb.BlenderBridge(port=fake.port, timeout=0.1).scene_info()


def test_execute_code_rejects_empty_and_oversized_payloads():
    bridge = bb.BlenderBridge()
    with pytest.raises(ValueError, match="code is required"):
        bridge.execute_code("   ")
    with pytest.raises(ValueError, match="larger than"):
        bridge.execute_code("x" * (bb.MAX_CODE_BYTES + 1))


def test_import_validates_path_and_format(tmp_path):
    with FakeBlender(lambda cmd: _ok({"executed": True, "result": "imported"})) as fake:
        bridge = bb.BlenderBridge(port=fake.port)
        with pytest.raises(ValueError, match="absolute"):
            bridge.import_file("relative.stl")
        with pytest.raises(ValueError, match="file not found"):
            bridge.import_file(str(tmp_path / "missing.stl"))
        bad = tmp_path / "model.xyz"
        bad.write_text("x")
        with pytest.raises(ValueError, match="unsupported import format"):
            bridge.import_file(str(bad))
        good = tmp_path / "model.stl"
        good.write_text("solid")
        result = bridge.import_file(str(good))
    assert result["executed"] is True
    sent = fake.commands[-1]
    assert sent["type"] == "execute_code"
    assert "model.stl" in sent["params"]["code"]
    assert "import bpy" in sent["params"]["code"]


def test_export_refuses_to_overwrite_without_consent(tmp_path):
    target = tmp_path / "scene.glb"
    target.write_text("old")
    with pytest.raises(ValueError, match="refusing to overwrite"):
        bb.BlenderBridge().export_file(str(target))


def test_export_uses_the_addon_export_command(tmp_path):
    with FakeBlender(lambda cmd: _ok({"path": "x", "bytes": 3})) as fake:
        target = tmp_path / "scene.glb"
        out = bb.BlenderBridge(port=fake.port).export_file(str(target))
    assert out["format"] == ".glb"
    assert fake.commands[-1]["type"] == "export_scene"
    assert fake.commands[-1]["params"]["format"] == "glb"


def test_routes_answer_honestly(monkeypatch):
    import socket
    from fastapi.testclient import TestClient
    import unified_server

    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    unused = probe.getsockname()[1]
    probe.close()
    monkeypatch.setenv("LENS_BLENDER_PORT", str(unused))
    client = TestClient(unified_server.app)

    status = client.get("/v1/blender/status")
    assert status.status_code == 200
    assert status.json()["connected"] is False

    scene = client.get("/v1/blender/scene")
    assert scene.status_code == 503
    assert "Blender" in scene.json()["error"]

    no_confirm = client.post("/v1/blender/execute", json={"code": "print(1)"})
    assert no_confirm.status_code == 400

    formats = client.get("/v1/3d/formats")
    assert formats.status_code == 200
    assert "blender" in formats.json()["engines"]
    assert ".step" in formats.json()["engines"]["blender"]["formats_in"]
