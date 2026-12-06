import json
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
sys.path.insert(0, str(SCRIPTS))

import transcribe_recordings as tr  # noqa: E402


def test_batch_discovers_only_media_and_emits_progress(tmp_path, monkeypatch):
    (tmp_path / "a.mp4").write_bytes(b"x")
    (tmp_path / "notes.txt").write_text("n")

    def fake_load(device, compute):
        return object()

    def fake_gain(path):
        return 0.0, "test"

    def fake_write(model_box, path, gain):
        stem = path.stem
        paths = {}
        for ext in (".txt", ".srt", ".json", ".digest.md"):
            target = tmp_path / f"{stem}{ext}"
            target.write_text("ok", encoding="utf-8")
            paths[ext] = str(target)
        return {
            "file": str(path),
            "txt": paths[".txt"],
            "srt": paths[".srt"],
            "json": paths[".json"],
            "digest": paths[".digest.md"],
            "status": "done",
        }

    monkeypatch.setattr(tr.ti, "load_model", fake_load)
    monkeypatch.setattr(tr.ti, "resolve_gain", fake_gain)
    monkeypatch.setattr(tr, "write_recording", fake_write)

    events = []
    progress_path = tmp_path / "p.jsonl"
    result = tr.main(
        ["--root", str(tmp_path), "--progress-json", str(progress_path)],
        progress=events.append,
    )

    assert any(e.get("file", "").endswith("a.mp4") for e in events)
    assert all("notes.txt" not in e.get("file", "") for e in events)
    assert result[0]["status"] == "done"
    assert progress_path.is_file()
    assert json.loads(progress_path.read_text(encoding="utf-8").splitlines()[0])["file"].endswith("a.mp4")


def test_delete_after_only_after_all_artifacts(tmp_path, monkeypatch):
    src = tmp_path / "a.mp4"
    src.write_bytes(b"x")

    def fake_load(device, compute):
        return object()

    def fake_write(model_box, path, gain):
        stem = path.stem
        paths = {}
        for ext in (".txt", ".srt", ".json", ".digest.md"):
            target = tmp_path / f"{stem}{ext}"
            target.write_text("ok", encoding="utf-8")
            paths[ext] = str(target)
        return {"file": str(path), "txt": paths[".txt"], "srt": paths[".srt"],
                "json": paths[".json"], "digest": paths[".digest.md"], "status": "done"}

    monkeypatch.setattr(tr.ti, "load_model", fake_load)
    monkeypatch.setattr(tr.ti, "resolve_gain", lambda p: (0.0, "test"))
    monkeypatch.setattr(tr, "write_recording", fake_write)

    tr.main(["--root", str(tmp_path), "--delete-after"], progress=lambda e: None)
    assert not src.exists()
