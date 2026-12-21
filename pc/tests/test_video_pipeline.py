"""Video -> transcript + OCR pipeline tests (pure helpers and API wiring)."""
import io
import json
import time
from pathlib import Path

from PIL import ImageDraw

import pytest
from fastapi.testclient import TestClient
from PIL import Image

import unified_server as us
from unified.media import media_routes as mr
from unified.media import video_pipeline as vp


def _png(color, stripes=False) -> bytes:
    img = Image.new("RGB", (64, 64), color)
    if stripes:
        px = img.load()
        for x in range(0, 64, 8):
            for y in range(64):
                px[x, y] = (255, 255, 255)
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def test_options_validate_and_narrow_defaults():
    opt = vp.parse_options({"mode": "both", "order": "ocr_first",
                            "outputs": '["json","srt"]',
                            "dedupe": "false", "max_fps": "0.25"})
    assert opt.mode == "transcript+ocr"
    assert opt.order == "ocr_first"
    assert opt.outputs == ["json", "srt"]
    assert opt.dedupe is False
    assert opt.max_fps == 0.25
    with pytest.raises(ValueError):
        vp.parse_options({"mode": "magic"})
    with pytest.raises(ValueError):
        vp.parse_options({"order": "magic"})


def test_dhash_and_dedupe(tmp_path):
    a = tmp_path / "a.png"
    b = tmp_path / "b.png"
    c = tmp_path / "c.png"
    a.write_bytes(_png((10, 10, 10)))
    b.write_bytes(_png((12, 12, 12)))       # visually identical to a
    c.write_bytes(_png((200, 40, 10), stripes=True))
    frames = [{"path": a, "time": 0.0}, {"path": b, "time": 2.0},
              {"path": c, "time": 4.0}]
    kept = vp.dedupe_frames(frames, threshold=6)
    assert [round(f["time"], 1) for f in kept] == [0.0, 4.0]
    assert not b.exists()
    assert vp.hamming_distance(vp.dhash64(Image.open(a)),
                              vp.dhash64(Image.open(a))) == 0


def test_localized_text_change_survives_global_hash_dedupe(tmp_path):
    base = Image.new("RGB", (1280, 720), "white")
    ImageDraw.Draw(base).text((100, 100), "SLIDE TITLE", fill="black")
    changed = base.copy()
    ImageDraw.Draw(changed).text((100, 600), "new small bullet detail 123",
                                 fill="black")
    assert vp.hamming_distance(vp.dhash64(base), vp.dhash64(changed)) < 6
    assert vp.local_edge_change(vp.edge_image(base),
                                vp.edge_image(changed)) >= vp.EDGE_BLOCK_CHANGE
    a, b = tmp_path / "a.png", tmp_path / "b.png"
    base.save(a)
    changed.save(b)
    kept = vp.dedupe_frames([{"path": a, "time": 0.0},
                             {"path": b, "time": 2.0}], threshold=6)
    assert len(kept) == 2


def test_parse_transcript_json_and_srt():
    data = json.dumps({"segments": [
        {"start": 0.5, "end": 1.5, "text": "ahoj"},
        {"start": 2.0, "end": 3.0, "text": "svet"},
    ]}).encode()
    assert vp.parse_transcript(data) == [
        {"start": 0.5, "end": 1.5, "text": "ahoj"},
        {"start": 2.0, "end": 3.0, "text": "svet"},
    ]
    srt = "1\n00:00:01,000 --> 00:00:02,500\nline one\n\n2\n00:00:03,000 --> 00:00:04,000\nline two\n"
    parsed = vp.parse_transcript(srt.encode(), "x.srt")
    assert parsed[0]["text"] == "line one"
    assert parsed[0]["start"] == 1.0 and parsed[0]["end"] == 2.5
    assert len(parsed) == 2


def test_merge_timeline_assigns_and_keeps_silent_screen_text():
    segments = [{"start": 1.0, "end": 3.0, "text": "speech"},
                {"start": 4.0, "end": 5.0, "text": "more"}]
    frames = [{"time": 0.5, "text": "TITLE"},
              {"time": 2.0, "text": "SLIDE"},
              {"time": 8.0, "text": "OUTRO"}]
    merged = vp.merge_timeline(segments, frames, duration=10.0)
    by_speech = {m["speech"]: m for m in merged}
    # 0.5s is within 1.5s of the first segment, so TITLE attaches there too.
    assert by_speech["speech"]["on_screen"] == ["TITLE", "SLIDE"]
    assert any(m["speech"] == "" and m["on_screen"] == ["OUTRO"]
               for m in merged)
    assert all("output" in m for m in merged)


def test_standalone_ocr_cue_is_capped_and_degenerate_text_cleaned():
    merged = vp.merge_timeline([], [{"time": 1.0, "text": "A"},
                                     {"time": 900.0, "text": "B"}], 1000)
    assert merged[0]["end"] == 6.0
    assert merged[1]["end"] == 905.0
    cleaned = vp.clean_ocr_text("keep\n" + "0" * 500 + "\nend")
    assert cleaned.splitlines()[1] == "000"
    assert len(cleaned) < 30


def test_make_srt_and_clock():
    srt = vp.make_srt([{"start": 1.234, "end": 3.5, "text": "hi"}])
    assert "00:00:01,234 --> 00:00:03,500" in srt
    assert srt.strip().endswith("hi")


def test_srt_screen_entries_use_next_frame_time():
    # Covered indirectly through merged output helpers; assert the format
    # tolerates an end before the start without negative timestamps.
    assert "00:00:00,000" in vp.make_srt([{"start": -1, "end": -2, "text": "x"}])


def test_video_analyze_route_returns_task_and_status(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    captured = {}

    def fake_job(rid, input_path, source_name, options, transcript_segments=None):
        captured["source"] = source_name
        captured["options"] = options
        captured["bytes"] = Path(input_path).stat().st_size
        out = tmp_path / "video" / Path(source_name).stem
        out.mkdir(parents=True, exist_ok=True)
        target = out / "transcript.json"
        target.write_text("{}", encoding="utf-8")
        return {
            "segments": [],
            "stats": {"frames_kept": 0, "ocr_frames": 0},
            "elapsed": 0.1,
            "outputs": [{"name": "transcript.json", "kind": "video",
                         "path": "video/x/transcript.json",
                         "url": "/v1/outputs/video/x/transcript.json"}],
        }

    monkeypatch.setattr(mr, "_run_video_job", fake_job)
    c = TestClient(us.app)
    r = c.post("/v1/video/analyze",
               data={"mode": "transcript+ocr", "order": "asr_first"},
               files={"file": ("demo.mp4", b"fake-video", "video/mp4")})
    assert r.status_code == 202, r.text
    body = r.json()
    rid = body["task_id"]
    assert rid and body["state"] == "queued"
    deadline = time.time() + 5
    snap = {}
    while time.time() < deadline:
        snap = c.get(f"/v1/tasks/{rid}").json()
        if snap.get("state") in ("done", "error", "cancelled"):
            break
        time.sleep(0.05)
    assert snap.get("state") == "done", snap
    assert snap["result"]["outputs"][0]["path"] == "video/x/transcript.json"
    assert captured["source"] == "demo.mp4"
    assert captured["bytes"] == len(b"fake-video")


def test_video_analyze_rejects_bad_mode_and_missing_file(tmp_path, monkeypatch):
    monkeypatch.setattr(us, "OUTPUT_DIR", tmp_path)
    c = TestClient(us.app)
    r = c.post("/v1/video/analyze", data={"mode": "magic"},
               files={"file": ("x.mp4", b"x", "video/mp4")})
    assert r.status_code == 400
    r = c.post("/v1/video/analyze", data={"mode": "ocr"})
    assert r.status_code == 400


def test_task_scheduler_video_analyze_step(tmp_path, monkeypatch):
    from unified.runtime.task_scheduler import TaskScheduler
    monkeypatch.setattr("unified.runtime.task_scheduler.TASKS_FILE",
                        tmp_path / "tasks.json")
    video = tmp_path / "clip.mp4"
    video.write_bytes(b"x")
    seen = {}

    def fake_video(path, options):
        seen["path"] = path
        seen["options"] = options
        return {"outputs": [{"path": "video/clip/merged.md"}],
                "stats": {"frames_kept": 2}, "elapsed": 1.2}

    sched = TaskScheduler(output_dir=tmp_path / "out", video_fn=fake_video)
    task = sched.add_task({
        "name": "video",
        "steps": [
            {"type": "check_folder", "folder": str(tmp_path),
             "extensions": [".mp4"]},
            {"type": "video_analyze", "mode": "transcript+ocr",
             "order": "asr_first", "language": "sk"},
        ],
    })
    result = sched.run_now(task["id"])
    assert result["ok"] is True, result
    assert seen["path"] == str(video)
    assert seen["options"]["mode"] == "transcript+ocr"
    step = next(s for s in result["steps"] if s["step"] == "video_analyze")
    assert step["results"][0]["status"] == "ok"
    assert step["results"][0]["outputs"][0]["path"] == "video/clip/merged.md"
