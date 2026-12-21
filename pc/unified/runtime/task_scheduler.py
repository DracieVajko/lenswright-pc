"""Task scheduler for Lenswright PC — recurring automated workflows.

A task is a named pipeline of steps that runs on a schedule:
  - check_folder: scan a directory for new audio/video files
  - transcribe: transcribe each file with a Whisper model
  - llm_process: optionally process the transcript with an LLM
  - delete_source: delete the original recording after successful processing

Tasks are stored in pc/tasks.json and executed by a background thread.

Usage:
    from unified.runtime.task_scheduler import TaskScheduler
    sched = TaskScheduler(output_dir=Path("output"))
    sched.start()
    sched.add_task({...})
"""
from __future__ import annotations

import json
import logging
import threading
import time
import uuid
from datetime import datetime, timedelta
from pathlib import Path

logger = logging.getLogger(__name__)

TASKS_FILE = Path(__file__).resolve().parent.parent.parent / "tasks.json"

# Schedule types
SCHEDULE_INTERVAL = "interval"  # every N minutes
SCHEDULE_DAILY = "daily"         # every day at HH:MM
SCHEDULE_HOURLY = "hourly"       # every hour at :MM
SCHEDULE_MANUAL = "manual"       # only when triggered manually


def validate_task(task: dict) -> None:
    """Reject malformed tasks before they reach the scheduler thread."""
    if not isinstance(task, dict):
        raise ValueError("task must be an object")
    schedule = task.get("schedule", {})
    if not isinstance(schedule, dict):
        raise ValueError("schedule must be an object")
    stype = schedule.get("type", SCHEDULE_MANUAL)
    if stype not in (SCHEDULE_MANUAL, SCHEDULE_INTERVAL,
                     SCHEDULE_DAILY, SCHEDULE_HOURLY):
        raise ValueError(f"unknown schedule type: {stype!r}")
    steps = task.get("steps", [])
    if not isinstance(steps, list):
        raise ValueError("steps must be a list")
    for step in steps:
        if not isinstance(step, dict) or not isinstance(step.get("type"), str):
            raise ValueError("each step must be an object with a string type")


class TaskScheduler:
    """Background scheduler for recurring automated tasks."""
    def __init__(self, output_dir: Path | None = None, transcribe_fn=None, llm_fn=None,
                 video_fn=None):
        self.output_dir = Path(output_dir) if output_dir else Path("output")
        self._tasks: list[dict] = []
        self._lock = threading.Lock()
        self._thread: threading.Thread | None = None
        self._stop = threading.Event()
        self._transcribe_fn = transcribe_fn
        self._llm_fn = llm_fn
        self._video_fn = video_fn
        self._running: set[str] = set()
        self._load()

    def _load(self):
        """Load tasks from tasks.json."""
        try:
            if TASKS_FILE.exists():
                self._tasks = json.loads(TASKS_FILE.read_text(encoding="utf-8"))
                logger.info("loaded %d tasks from %s", len(self._tasks), TASKS_FILE)
        except Exception as e:
            logger.warning("failed to load tasks: %s", e)
            self._tasks = []

    def _save(self):
        """Persist tasks to tasks.json."""
        try:
            TASKS_FILE.write_text(
                json.dumps(self._tasks, indent=2, ensure_ascii=False),
                encoding="utf-8")
        except Exception as e:
            logger.warning("failed to save tasks: %s", e)

    def list_tasks(self) -> list[dict]:
        with self._lock:
            return [dict(t) for t in self._tasks]

    def get_task(self, task_id: str) -> dict | None:
        with self._lock:
            for t in self._tasks:
                if t.get("id") == task_id:
                    return dict(t)
        return None

    def add_task(self, task: dict) -> dict:
        """Add a new task. Returns the created task with an id."""
        validate_task(task)
        with self._lock:
            task = dict(task)
            task.setdefault("id", f"task-{uuid.uuid4().hex[:8]}")
            task.setdefault("enabled", True)
            task.setdefault("last_run", None)
            task.setdefault("last_result", None)
            task.setdefault("run_count", 0)
            self._tasks.append(task)
            self._save()
            logger.info("added task %s: %s", task["id"], task.get("name", ""))
            return dict(task)

    def update_task(self, task_id: str, updates: dict) -> dict | None:
        with self._lock:
            for t in self._tasks:
                if t.get("id") == task_id:
                    if "schedule" in updates or "steps" in updates:
                        validate_task({**t, **updates})
                    t.update(updates)
                    self._save()
                    return dict(t)
        return None

    def delete_task(self, task_id: str) -> bool:
        with self._lock:
            before = len(self._tasks)
            self._tasks = [t for t in self._tasks if t.get("id") != task_id]
            if len(self._tasks) < before:
                self._save()
                logger.info("deleted task %s", task_id)
                return True
        return False

    def _next_run(self, task: dict) -> float | None:
        """Compute the next run timestamp (epoch seconds) for a task."""
        if not task.get("enabled", True):
            return None
        schedule = task.get("schedule", {})
        if not isinstance(schedule, dict):
            return None
        stype = schedule.get("type", SCHEDULE_MANUAL)
        now = time.time()

        if stype == SCHEDULE_MANUAL:
            return None
        if stype == SCHEDULE_INTERVAL:
            minutes = schedule.get("minutes", 60)
            last = task.get("last_run") or 0
            if last == 0:
                return now + 60  # first run in 1 minute
            return last + minutes * 60
        if stype == SCHEDULE_DAILY:
            hour = schedule.get("hour", 0)
            minute = schedule.get("minute", 0)
            now_dt = datetime.now()
            target = now_dt.replace(hour=hour, minute=minute, second=0, microsecond=0)
            if target.timestamp() <= now:
                target += timedelta(days=1)
            return target.timestamp()
        if stype == SCHEDULE_HOURLY:
            minute = schedule.get("minute", 0)
            now_dt = datetime.now()
            target = now_dt.replace(minute=minute, second=0, microsecond=0)
            if target.timestamp() <= now:
                target += timedelta(hours=1)
            return target.timestamp()
        return None

    def _run_task(self, task: dict):
        """Execute one task, never concurrently with itself."""
        task_id = task.get("id", "")
        with self._lock:
            if task_id in self._running:
                return {"ok": False, "error": "task is already running", "steps": []}
            self._running.add(task_id)
        try:
            return self._run_task_inner(task)
        finally:
            with self._lock:
                self._running.discard(task_id)

    def _run_task_inner(self, task: dict):
        """Execute a single task's pipeline.

        Deletion is deliberately keyed to files whose transcript was written by
        `save_output`; a failed or missing transcription can never delete a
        source recording.
        """
        task_id = task.get("id", "")
        name = task.get("name", task_id)
        logger.info("running task %s: %s", task_id, name)
        result = {"started": time.time(), "ok": True, "steps": [], "errors": []}
        found_files: list[str] = []
        transcribed: list[dict] = []
        processed: list[dict] = []
        saved_files: list[str] = []
        try:
            for step in task.get("steps", []):
                step_type = step.get("type", "")
                if step_type == "check_folder":
                    folder = step.get("folder", "")
                    exts = step.get("extensions", [".mp3", ".wav", ".m4a", ".mp4", ".webm"])
                    if folder and Path(folder).is_dir():
                        found_files = [
                            str(f) for f in Path(folder).iterdir()
                            if f.is_file() and f.suffix.lower() in exts
                        ]
                    result["steps"].append({
                        "step": "check_folder", "files": found_files,
                        "count": len(found_files),
                    })
                elif step_type == "transcribe":
                    model = step.get("model", "turbo")
                    language = step.get("language") or task.get("language") or "sk"
                    if self._transcribe_fn is None:
                        msg = "transcribe: no transcription engine configured"
                        result["errors"].append(msg)
                        result["steps"].append({"step": "transcribe", "error": msg})
                        continue
                    for fpath in found_files:
                        try:
                            text, out_lang = self._transcribe_fn(fpath, model, language)
                            if not text or text.startswith(("[error]", "[stub]")):
                                raise RuntimeError(text or "empty transcript")
                            transcribed.append({
                                "file": fpath, "text": text,
                                "language": out_lang or language, "status": "ok",
                            })
                        except Exception as e:
                            msg = f"transcribe {fpath}: {e}"
                            logger.warning(msg)
                            transcribed.append({
                                "file": fpath, "status": "error", "error": str(e)[:300],
                            })
                            result["errors"].append(msg[:300])
                    result["steps"].append({"step": "transcribe", "results": transcribed})
                elif step_type == "video_analyze":
                    if self._video_fn is None:
                        msg = "video_analyze: no video pipeline configured"
                        result["errors"].append(msg)
                        result["steps"].append({"step": "video_analyze", "error": msg})
                        continue
                    video_files = list(found_files)
                    if step.get("file"):
                        video_files.append(str(step["file"]))
                    options = {
                        key: step[key] for key in (
                            "mode", "order", "asr_model", "language",
                            "ocr_model", "scene_threshold", "max_fps",
                            "dedupe", "dedupe_threshold", "ocr_min_chars",
                            "outputs", "output")
                        if key in step
                    }
                    results = []
                    for fpath in video_files:
                        try:
                            out = self._video_fn(fpath, options)
                            results.append({
                                "file": fpath, "status": "ok",
                                "outputs": out.get("outputs", []),
                                "stats": out.get("stats", {}),
                                "elapsed": out.get("elapsed", 0),
                            })
                        except Exception as e:
                            msg = f"video_analyze {fpath}: {e}"
                            logger.warning(msg)
                            results.append({
                                "file": fpath, "status": "error",
                                "error": str(e)[:300],
                            })
                            result["errors"].append(msg[:300])
                    result["steps"].append({
                        "step": "video_analyze", "results": results,
                    })
                elif step_type == "llm_process":
                    prompt = step.get("prompt", "Clean up this transcript.")
                    provider = step.get("provider", "none")
                    if provider in ("", "none", "disabled") or self._llm_fn is None:
                        processed = [
                            {**t, "llm_processed": False,
                             "llm_note": "provider not configured"}
                            for t in transcribed
                        ]
                    else:
                        for t in transcribed:
                            if t.get("status") != "ok":
                                processed.append(t)
                                continue
                            try:
                                out = self._llm_fn(
                                    t["text"], prompt,
                                    t.get("language") or "sk",
                                    step.get("operation"),
                                )
                                changed = bool(out) and out != t["text"]
                                processed.append({
                                    **t, "text": out or t["text"],
                                    "llm_processed": changed,
                                    "llm_note": "" if changed else
                                    "provider returned unchanged text",
                                })
                            except Exception as e:
                                processed.append({
                                    **t, "llm_processed": False,
                                    "llm_error": str(e)[:300],
                                })
                                result["errors"].append(
                                    f"llm_process {t.get('file', '')}: {e}"[:300])
                    result["steps"].append({"step": "llm_process", "results": processed})
                elif step_type == "save_output":
                    out_dir = Path(step.get("folder") or (self.output_dir / "text"))
                    out_dir.mkdir(parents=True, exist_ok=True)
                    items = processed or transcribed
                    saved: list[str] = []
                    for t in items:
                        if t.get("status") == "error" or not t.get("text"):
                            continue
                        src = Path(t["file"])
                        base = src.stem or "transcript"
                        target = out_dir / f"{base}.txt"
                        n = 1
                        while target.exists():
                            target = out_dir / f"{base}-{n}.txt"
                            n += 1
                        try:
                            target.write_text(t["text"], encoding="utf-8")
                            saved_files.append(t["file"])
                            saved.append(str(target))
                        except Exception as e:
                            result["errors"].append(
                                f"save_output {t['file']}: {e}"[:300])
                    result["steps"].append({
                        "step": "save_output", "folder": str(out_dir), "saved": saved,
                    })
                elif step_type == "delete_source":
                    deleted: list[str] = []
                    for fpath in saved_files:
                        try:
                            Path(fpath).unlink()
                            deleted.append(fpath)
                            logger.info("deleted source: %s", fpath)
                        except Exception as e:
                            result["errors"].append(
                                f"delete_source {fpath}: {e}"[:300])
                    result["steps"].append({
                        "step": "delete_source", "deleted": deleted,
                        "skipped": [f for f in found_files if f not in saved_files],
                    })
                else:
                    msg = f"unknown step type: {step_type}"
                    result["errors"].append(msg)
                    result["steps"].append({"step": step_type, "error": msg})
        except Exception as e:
            result["ok"] = False
            result["error"] = str(e)
            logger.exception("task %s failed: %s", task_id, e)

        result["ok"] = result.get("ok", True) and not result["errors"]
        result["finished"] = time.time()
        result["elapsed"] = round(result["finished"] - result["started"], 1)

        with self._lock:
            for t in self._tasks:
                if t.get("id") == task_id:
                    t["last_run"] = time.time()
                    t["last_result"] = result
                    t["run_count"] = t.get("run_count", 0) + 1
            self._save()

        logger.info("task %s finished: ok=%s elapsed=%.1fs", task_id, result["ok"], result["elapsed"])
        return result

    def run_now(self, task_id: str) -> dict | None:
        """Manually trigger a task."""
        task = self.get_task(task_id)
        if task is None:
            return None
        return self._run_task(task)

    def start(self):
        """Start the background scheduler thread."""
        if self._thread is not None and self._thread.is_alive():
            return
        self._stop.clear()
        self._thread = threading.Thread(target=self._loop, daemon=True, name="task-scheduler")
        self._thread.start()
        logger.info("task scheduler started")

    def stop(self):
        """Stop the background scheduler thread."""
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=5)
        self._thread = None
        logger.info("task scheduler stopped")

    def _loop(self):
        """Main scheduler loop."""
        while not self._stop.is_set():
            now = time.time()
            with self._lock:
                tasks = [dict(t) for t in self._tasks]
            for task in tasks:
                if not task.get("enabled", True):
                    continue
                try:
                    nxt = self._next_run(task)
                except Exception as e:
                    logger.warning("task %s has an invalid schedule: %s",
                                   task.get("id", "?"), e)
                    continue
                if nxt is not None and nxt <= now:
                    # Run inline: one heavy transcription at a time instead of
                    # an unbounded thread fan-out outside the model gate.
                    self._run_task(task)
            # Sleep for 30 seconds between checks
            self._stop.wait(30)
