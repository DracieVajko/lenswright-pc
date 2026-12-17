"""TaskScheduler must transcribe and save before it deletes a source file."""

import pytest

import unified_server as us
from unified.media import media_routes as mr
from unified.runtime.task_scheduler import TaskScheduler


def _scheduler(tmp_path, monkeypatch, transcribe_fn):
    monkeypatch.setattr(
        "unified.runtime.task_scheduler.TASKS_FILE", tmp_path / "tasks.json")
    return TaskScheduler(output_dir=tmp_path / "out", transcribe_fn=transcribe_fn)


def _steps(folder, out_dir, delete=True, save=True):
    steps = [
        {"type": "check_folder", "folder": str(folder), "extensions": [".wav"]},
        {"type": "transcribe", "model": "turbo"},
    ]
    if save:
        steps.append({"type": "save_output", "folder": str(out_dir)})
    if delete:
        steps.append({"type": "delete_source"})
    return steps


def test_transcribes_saves_then_deletes(tmp_path, monkeypatch):
    src = tmp_path / "recording.wav"
    src.write_bytes(b"audio")
    out = tmp_path / "out"
    sched = _scheduler(tmp_path, monkeypatch, lambda path, model, lang: ("hello", "en"))
    task = sched.add_task({"name": "t", "steps": _steps(tmp_path, out)})

    result = sched.run_now(task["id"])

    assert result["ok"] is True, result
    assert not src.exists()
    assert (out / "recording.txt").read_text(encoding="utf-8") == "hello"


def test_add_task_rejects_malformed_schedule(tmp_path, monkeypatch):
    sched = _scheduler(tmp_path, monkeypatch, lambda path, model, lang: ("hello", "en"))
    with pytest.raises(ValueError):
        sched.add_task({"name": "bad", "schedule": "daily", "steps": []})
    assert sched._next_run({"schedule": "daily"}) is None


def test_failed_transcription_keeps_source(tmp_path, monkeypatch):
    src = tmp_path / "recording.wav"
    src.write_bytes(b"audio")

    def fail(path, model, lang):
        raise RuntimeError("model missing")

    sched = _scheduler(tmp_path, monkeypatch, fail)
    task = sched.add_task({"name": "t", "steps": _steps(tmp_path, tmp_path / "out")})

    result = sched.run_now(task["id"])

    assert result["ok"] is False
    assert result["errors"]
    assert src.exists()


def test_delete_without_save_keeps_source(tmp_path, monkeypatch):
    src = tmp_path / "recording.wav"
    src.write_bytes(b"audio")
    sched = _scheduler(tmp_path, monkeypatch, lambda path, model, lang: ("hello", "en"))
    task = sched.add_task({
        "name": "t",
        "steps": _steps(tmp_path, tmp_path / "out", delete=True, save=False),
    })

    result = sched.run_now(task["id"])

    assert src.exists()
    delete_step = next(s for s in result["steps"] if s["step"] == "delete_source")
    assert delete_step["deleted"] == []


def test_task_routes_use_the_shared_scheduler(monkeypatch):
    class FakeScheduler:
        def list_tasks(self):
            return [{"id": "t1"}]

        def add_task(self, req):
            return {"id": "t2", **req}

        def update_task(self, task_id, req):
            return {"id": task_id, **req}

        def delete_task(self, task_id):
            return task_id == "t1"

        def run_now(self, task_id):
            return {"ok": True, "id": task_id}

    fake = FakeScheduler()
    monkeypatch.setattr(us, "_task_scheduler", fake, raising=False)

    assert mr.list_tasks()["tasks"] == [{"id": "t1"}]
    assert mr.create_task({"name": "new"})["id"] == "t2"
    assert mr.update_task("t1", {"enabled": False})["enabled"] is False
    assert mr.run_task("t1")["ok"] is True
    assert mr.delete_task("t1") == {"id": "t1", "removed": True}


def test_lifespan_publishes_the_task_scheduler(tmp_path, monkeypatch):
    """Regression: lifespan must assign the module global, not a function local."""
    from fastapi.testclient import TestClient

    monkeypatch.setenv("UNIFIED_NO_ENGINE", "1")
    monkeypatch.setattr("unified.runtime.task_scheduler.TASKS_FILE", tmp_path / "tasks.json")
    monkeypatch.setattr(us, "_task_scheduler", None, raising=False)
    with TestClient(us.app) as client:
        r = client.get("/v1/tasks")
    assert r.status_code == 200, r.text
    assert r.json() == {"tasks": []}
