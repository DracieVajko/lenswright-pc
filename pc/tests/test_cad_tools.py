"""Text-to-CAD contract: script extraction, honest 503 and the run pipeline.

The real build123d export needs the optional CAD stack, so the pipeline
tests stub the script runner; extraction and the runtime probe are pure.
"""
from pathlib import Path

import unified_server as us
from fastapi.testclient import TestClient
from unified.media import cad_tools
from unified.llm import llm_providers

SCRIPT = "import build123d as bd\npart = bd.Box(10, 10, 10)\n"


def test_extract_code_from_fenced_and_plain_replies():
    assert "part" in cad_tools.extract_code(f"```python\n{SCRIPT}```")
    assert "part" in cad_tools.extract_code(SCRIPT)
    assert cad_tools.extract_code("no code here") is None
    assert cad_tools.extract_code("```python\nprint('hi')\n```") is None


def test_runtime_error_is_honest():
    err = cad_tools.runtime_error()
    # None when the CAD stack works, otherwise a reason that says how to fix it.
    assert err is None or "requirements-cad" in err


def test_generate_requires_prompt_and_valid_format():
    c = TestClient(us.app)
    assert c.post("/v1/3d/generate", json={}).status_code == 400
    r = c.post("/v1/3d/generate", json={"prompt": "a cube", "format": "exe"})
    assert r.status_code == 400


def test_generate_is_503_without_the_cad_runtime(monkeypatch):
    monkeypatch.setattr(cad_tools, "runtime_error", lambda: "no CAD runtime")
    c = TestClient(us.app)
    r = c.post("/v1/3d/generate", json={"prompt": "a cube"})
    assert r.status_code == 503
    assert r.json()["error"] == "will not load"


def test_generate_runs_the_script_and_stores_the_artifact(monkeypatch, tmp_path):
    monkeypatch.setattr(cad_tools, "runtime_error", lambda: None)
    monkeypatch.setattr(
        llm_providers, "chat_completion",
        lambda prompt, **kw: (f"```python\n{SCRIPT}```", "stub", "stub-model"))

    def fake_run(code: str, out: Path, fmt: str, timeout: int = 300):
        out.write_bytes(b"glTF-fake")
        return True, "OK"

    monkeypatch.setattr(cad_tools, "run_script", fake_run)
    monkeypatch.setenv("LW_DATA_DIR", str(tmp_path))
    c = TestClient(us.app)
    r = c.post("/v1/3d/generate", json={
        "prompt": "a 10 mm cube", "format": "glb", "request_id": "cad-1"})
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["request_id"] == "cad-1"
    assert body["engine"] == "build123d"
    assert body["artifact"]["size"] == len(b"glTF-fake")
    assert "part" in body["script"]


def test_generate_reports_a_bad_llm_reply(monkeypatch):
    monkeypatch.setattr(cad_tools, "runtime_error", lambda: None)
    monkeypatch.setattr(
        llm_providers, "chat_completion",
        lambda prompt, **kw: ("I cannot help with that.", "stub", "stub-model"))
    c = TestClient(us.app)
    r = c.post("/v1/3d/generate", json={"prompt": "a cube"})
    assert r.status_code == 502
