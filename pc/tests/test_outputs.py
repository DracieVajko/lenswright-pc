"""Output path validation: long fuzz paths must be 400, never 500."""
import pytest
import unified_server as us
from fastapi.testclient import TestClient
from unified.media import media_routes as mr


def test_output_path_accepts_normal_relative_path(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    (tmp_path / "text").mkdir()
    target = tmp_path / "text" / "note.txt"
    target.write_text("hello", encoding="utf-8")
    assert mr.output_path("text/note.txt") == target.resolve()


@pytest.mark.parametrize("rel", [
    "text/" + "a" * 300,                 # one segment over 255 bytes
    "/".join(["ab"] * 600),              # total path over 1024 bytes
    "text//note.txt",                    # empty segment
    "text/../note.txt",                  # traversal segment
    "",                                  # empty path
])
def test_output_path_rejects_invalid_fuzz_paths(rel, tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    with pytest.raises(ValueError):
        mr.output_path(rel)


def test_delete_long_output_is_400_not_500(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    c = TestClient(us.app)
    rel = "text/" + "a" * 300
    r = c.delete(f"/v1/outputs/{rel}")
    assert r.status_code == 400, r.text[:200]
    assert "too long" in r.json()["error"]


def test_get_long_output_is_400_not_500(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    c = TestClient(us.app)
    rel = "text/" + "a" * 300
    r = c.get(f"/v1/outputs/{rel}")
    assert r.status_code == 400, r.text[:200]


def test_output_get_and_delete_roundtrip(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    (tmp_path / "text").mkdir()
    target = tmp_path / "text" / "note.txt"
    target.write_text("hello", encoding="utf-8")
    c = TestClient(us.app)
    r = c.get("/v1/outputs/text/note.txt")
    assert r.status_code == 200
    assert r.text == "hello"
    r = c.delete("/v1/outputs/text/note.txt")
    assert r.status_code == 200
    assert not target.exists()


def test_cleanup_preview_deletes_nothing(tmp_path, monkeypatch):
    """The WebUI's Preview button sends dry_run; it must not delete outputs."""
    import unified_server as us
    from fastapi.testclient import TestClient

    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    (tmp_path / "text").mkdir()
    keep = tmp_path / "text" / "keep.txt"
    keep.write_text("keep", encoding="utf-8")

    r = TestClient(us.app).post("/v1/cleanup", json={"dry_run": True})
    assert r.status_code == 200, r.text[:200]
    body = r.json()
    assert body["dry_run"] is True
    assert body["would_remove"] == 1
    assert body["deleted"] == 0
    assert keep.exists()

    r = TestClient(us.app).post("/v1/cleanup", json={"dry_run": False,
                                                    "include_cache": False})
    assert r.status_code == 200, r.text[:200]
    assert r.json()["removed"] == 1
    assert not keep.exists()
