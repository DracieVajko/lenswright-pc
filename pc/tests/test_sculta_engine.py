from pathlib import Path

from unified import sculta_engine


def test_command_uses_npx_wasm_when_no_binary(monkeypatch):
    monkeypatch.delenv("LENSWRIGHT_SCULTA", raising=False)
    monkeypatch.setattr(
        sculta_engine.shutil, "which",
        lambda name: r"C:\node\npx.cmd" if name in ("npx.cmd", "npx") else None)
    cmd = sculta_engine.build_command(
        script=Path("a.sculta"), out_glb=Path("a.glb"),
        out_png=Path("a.png"), out_svg=None)
    assert cmd[:3] == [r"C:\node\npx.cmd", "-y", "sculta-3d"]
    assert cmd[-1] == str(Path("a.sculta"))
    assert "--render" in cmd and "--draw" not in cmd


def test_binary_from_env_wins(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_SCULTA", r"C:\tools\sculta.exe")
    cmd = sculta_engine.build_command(
        script=Path("a.sculta"), out_glb=Path("a.glb"), out_png=None, out_svg=None)
    assert cmd[0] == r"C:\tools\sculta.exe"
    assert "sculta-3d" not in cmd


def test_missing_engine_returns_none(monkeypatch):
    monkeypatch.delenv("LENSWRIGHT_SCULTA", raising=False)
    monkeypatch.setattr(sculta_engine.shutil, "which", lambda name: None)
    assert sculta_engine.build_command(
        script=Path("a.sculta"), out_glb=Path("a.glb"), out_png=None, out_svg=None) is None


def test_route_reports_missing_engine(monkeypatch):
    from fastapi.testclient import TestClient
    import unified_server as us
    from unified import sculta_engine

    def missing(_script):
        raise sculta_engine.ScultaMissing("no sculta here")

    monkeypatch.setattr(sculta_engine, "run_eval", missing)
    r = TestClient(us.app).post("/v1/3d/eval", json={"script": "box(1, 1, 1)"})
    assert r.status_code == 503
    assert r.json()["error"] == "sculta_not_installed"


def test_route_returns_outputs(monkeypatch):
    from fastapi.testclient import TestClient
    import unified_server as us
    from unified import media_routes as mr
    from unified import sculta_engine

    monkeypatch.setattr(
        sculta_engine, "run_eval",
        lambda s: sculta_engine.ScultaOutput(True, "OK", b"glb", b"png", b"svg"))
    monkeypatch.setattr(mr, "_store_output", lambda *a, **k: {"path": "fake"})
    r = TestClient(us.app).post("/v1/3d/eval", json={"script": "box(1, 1, 1)"})
    assert r.status_code == 200
    body = r.json()
    assert body["ok"] is True
    assert len(body["outputs"]) == 3


def test_script_is_bounded():
    assert sculta_engine.valid_script("box(1, 1, 1)")
    assert not sculta_engine.valid_script("")
    assert not sculta_engine.valid_script("x" * (sculta_engine.MAX_SCRIPT_CHARS + 1))
