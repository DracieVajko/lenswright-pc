"""Video -> transcript + on-screen OCR pipeline.

The pipeline never sends the whole video to a model. It probes the container,
extracts a 16 kHz mono FLAC for Whisper and (when OCR is enabled) selected
720p frames with one ffmpeg pass, drops visually identical frames with a
64-bit dHash, OCRs the unique frames with the configured OCR engine and merges
both timelines into JSON/SRT/Markdown outputs.
"""
from __future__ import annotations

import json
import math
import re
import shutil
import subprocess
import tempfile
import time
import unicodedata
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Iterable

from PIL import Image, ImageChops, ImageFilter

VALID_MODES = ("transcript", "ocr", "transcript+ocr")
VALID_ORDERS = ("asr_first", "ocr_first", "parallel")
DEFAULT_OUTPUTS = ("json", "srt", "txt", "md",
                   "ocr_srt", "ocr_md", "ocr_txt", "frames_zip")
MAX_FRAMES_DEFAULT = 2000
EDGE_SIZE = (160, 90)
EDGE_GRID = (8, 4)
EDGE_PIXEL_THRESHOLD = 35
EDGE_BLOCK_CHANGE = 0.03


class VideoCancelled(RuntimeError):
    """The running video job was cancelled."""


@dataclass
class VideoOptions:
    mode: str = "transcript+ocr"
    order: str = "asr_first"
    asr_model: str = "turbo"
    language: str = "sk"
    ocr_model: str = ""
    scene_threshold: float = 0.30
    max_fps: float = 0.5
    dedupe: bool = True
    dedupe_threshold: int = 6
    ocr_min_chars: int = 3
    ocr_max_side: int = 960
    ocr_max_tokens: int = 512
    outputs: list[str] = field(default_factory=lambda: list(DEFAULT_OUTPUTS))
    max_frames: int = MAX_FRAMES_DEFAULT

    def normalized(self) -> "VideoOptions":
        mode = (self.mode or "transcript+ocr").strip().lower()
        if mode == "both":
            mode = "transcript+ocr"
        if mode not in VALID_MODES:
            raise ValueError(f"mode must be one of {', '.join(VALID_MODES)}")
        order = (self.order or "asr_first").strip().lower()
        if order not in VALID_ORDERS:
            raise ValueError(f"order must be one of {', '.join(VALID_ORDERS)}")
        threshold = float(self.scene_threshold)
        if not math.isfinite(threshold):
            threshold = 0.30
        max_fps = float(self.max_fps)
        if not math.isfinite(max_fps) or max_fps <= 0:
            max_fps = 0.5
        try:
            min_chars = max(0, int(self.ocr_min_chars))
        except (TypeError, ValueError):
            min_chars = 3
        try:
            max_frames = max(1, int(self.max_frames))
        except (TypeError, ValueError):
            max_frames = MAX_FRAMES_DEFAULT
        try:
            ocr_max_side = max(0, int(self.ocr_max_side))
        except (TypeError, ValueError):
            ocr_max_side = 960
        try:
            ocr_max_tokens = max(32, int(self.ocr_max_tokens))
        except (TypeError, ValueError):
            ocr_max_tokens = 512
        outputs = self.outputs
        if isinstance(outputs, str):
            outputs = [p.strip() for p in outputs.split(",") if p.strip()]
        outputs = [str(p).strip().lower() for p in (outputs or DEFAULT_OUTPUTS)
                   if str(p).strip()]
        return VideoOptions(
            mode=mode,
            order=order,
            asr_model=(self.asr_model or "turbo").strip() or "turbo",
            language=(self.language or "").strip(),
            ocr_model=(self.ocr_model or "").strip(),
            scene_threshold=max(0.0, min(1.0, threshold)),
            max_fps=max(0.001, min(30.0, max_fps)),
            dedupe=bool(self.dedupe),
            dedupe_threshold=max(0, min(64, int(self.dedupe_threshold))),
            ocr_min_chars=min_chars,
            ocr_max_side=ocr_max_side,
            ocr_max_tokens=ocr_max_tokens,
            outputs=outputs,
            max_frames=max_frames,
        )


def parse_options(data: dict) -> VideoOptions:
    """Build VideoOptions from a dict of strings (form fields or task step)."""
    raw_outputs = data.get("outputs", data.get("output", None))
    if raw_outputs is None:
        raw_outputs = list(DEFAULT_OUTPUTS)
    elif isinstance(raw_outputs, str):
        raw_outputs = raw_outputs.strip()
        if raw_outputs.startswith("["):
            try:
                raw_outputs = json.loads(raw_outputs)
            except ValueError:
                raw_outputs = [p.strip() for p in raw_outputs.split(",") if p.strip()]
        else:
            raw_outputs = [p.strip() for p in raw_outputs.split(",") if p.strip()]

    def _bool(value, default: bool) -> bool:
        if value is None or value == "":
            return default
        if isinstance(value, bool):
            return value
        return str(value).strip().lower() not in ("0", "false", "no", "off", "none")

    try:
        scene = float(data.get("scene_threshold", 0.30))
    except (TypeError, ValueError):
        scene = 0.30
    try:
        max_fps = float(data.get("max_fps", 0.5))
    except (TypeError, ValueError):
        max_fps = 0.5
    try:
        min_chars = int(data.get("ocr_min_chars", 3))
    except (TypeError, ValueError):
        min_chars = 3
    try:
        max_frames = int(data.get("max_frames", MAX_FRAMES_DEFAULT))
    except (TypeError, ValueError):
        max_frames = MAX_FRAMES_DEFAULT
    try:
        ocr_max_side = int(data.get("ocr_max_side", 960))
    except (TypeError, ValueError):
        ocr_max_side = 960
    try:
        ocr_max_tokens = int(data.get("ocr_max_tokens", 512))
    except (TypeError, ValueError):
        ocr_max_tokens = 512
    return VideoOptions(
        mode=str(data.get("mode") or "transcript+ocr"),
        order=str(data.get("order") or "asr_first"),
        asr_model=str(data.get("asr_model") or "turbo"),
        language=str(data.get("language") or ""),
        ocr_model=str(data.get("ocr_model") or ""),
        scene_threshold=scene,
        max_fps=max_fps,
        dedupe=_bool(data.get("dedupe"), True),
        ocr_min_chars=min_chars,
        ocr_max_side=ocr_max_side,
        ocr_max_tokens=ocr_max_tokens,
        outputs=raw_outputs,
        max_frames=max_frames,
    ).normalized()


def _rate_to_float(value: str) -> float:
    try:
        if "/" in value:
            num, den = value.split("/", 1)
            return float(num) / float(den or 1)
        return float(value)
    except (TypeError, ValueError, ZeroDivisionError):
        return 0.0


def probe_media(path: Path) -> dict:
    """ffprobe streams and duration; raises RuntimeError when unreadable."""
    proc = subprocess.run(
        ["ffprobe", "-v", "error", "-show_streams", "-show_format",
         "-of", "json", str(path)],
        capture_output=True, text=True, encoding="utf-8", errors="replace")
    if proc.returncode != 0:
        raise RuntimeError((proc.stderr or "ffprobe failed")[:300])
    try:
        data = json.loads(proc.stdout or "{}")
    except ValueError as e:
        raise RuntimeError(f"invalid ffprobe output: {e}") from e
    streams = data.get("streams") or []
    fmt = data.get("format") or {}
    video = next((s for s in streams if s.get("codec_type") == "video"), None)
    audio = next((s for s in streams if s.get("codec_type") == "audio"), None)
    duration = 0.0
    for raw in (fmt.get("duration"), (video or {}).get("duration"),
                (audio or {}).get("duration")):
        try:
            value = float(raw)
            if value > 0:
                duration = max(duration, value)
        except (TypeError, ValueError):
            continue
    fps = 0.0
    width = height = 0
    if video:
        fps = (_rate_to_float(video.get("avg_frame_rate", ""))
               or _rate_to_float(video.get("r_frame_rate", "")))
        width = int(video.get("width") or 0)
        height = int(video.get("height") or 0)
    return {
        "duration": round(duration, 3),
        "fps": round(fps, 3),
        "width": width,
        "height": height,
        "has_video": video is not None,
        "has_audio": audio is not None,
        "video_codec": (video or {}).get("codec_name", ""),
        "audio_codec": (audio or {}).get("codec_name", ""),
        "format": fmt.get("format_name", ""),
        "size_bytes": int(fmt.get("size") or 0),
    }


def _run_ffmpeg(cmd: list[str], cancel: Callable[[], bool] | None = None,
                timeout: float | None = None) -> str:
    """Run ffmpeg, polling so a cancellation can terminate it promptly."""
    with tempfile.TemporaryFile(mode="w+", encoding="utf-8",
                                errors="replace") as errf:
        proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=errf)
        started = time.time()
        try:
            while proc.poll() is None:
                if cancel and cancel():
                    proc.terminate()
                    try:
                        proc.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        proc.kill()
                    raise VideoCancelled()
                if timeout and time.time() - started > timeout:
                    proc.kill()
                    raise RuntimeError(f"ffmpeg timed out after {timeout:.0f}s")
                time.sleep(0.15)
        finally:
            if proc.poll() is None:
                proc.kill()
        errf.seek(0)
        stderr = errf.read()
        if proc.returncode != 0:
            tail = "\n".join(stderr.strip().splitlines()[-6:])
            raise RuntimeError(f"ffmpeg failed ({proc.returncode}): {tail[:500]}")
        return stderr


def extract_audio(video_path: Path, audio_path: Path,
                  cancel: Callable[[], bool] | None = None) -> Path:
    """Extract mono 16 kHz FLAC for faster-whisper."""
    audio_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "ffmpeg", "-hide_banner", "-nostdin", "-y", "-i", str(video_path),
        "-vn", "-map", "0:a:0?", "-ac", "1", "-ar", "16000",
        "-c:a", "flac", str(audio_path),
    ]
    _run_ffmpeg(cmd, cancel=cancel)
    return audio_path


def extract_frames(video_path: Path, frames_dir: Path, *,
                   scene_threshold: float = 0.30, max_fps: float = 0.5,
                   max_frames: int = MAX_FRAMES_DEFAULT,
                   cancel: Callable[[], bool] | None = None
                   ) -> list[dict]:
    """One ffmpeg pass: first frame + scene cuts + 1/max_fps fallback.

    The select expression uses `prev_selected_t` so the fallback only emits a
    frame when nothing was selected for 1/max_fps seconds (static slides or
    screen recordings). `showinfo` gives the real timestamp of every output
    frame; filenames are paired in order with those timestamps.
    """
    frames_dir.mkdir(parents=True, exist_ok=True)
    period = 1.0 / max(0.001, float(max_fps))
    expr = (f"select='eq(n,0)+gt(scene,{scene_threshold:.4f})"
            f"+gte(t-prev_selected_t,{period:.4f})',"
            f"scale=-2:720,showinfo")
    cmd = [
        "ffmpeg", "-hide_banner", "-nostdin", "-y", "-i", str(video_path),
        "-vf", expr, "-fps_mode", "vfr", "-frames:v", str(max(1, max_frames)),
        "-an", str(frames_dir / "%06d.png"),
    ]
    stderr = _run_ffmpeg(cmd, cancel=cancel)
    times: list[float] = []
    for line in stderr.splitlines():
        if "showinfo" not in line or "pts_time:" not in line:
            continue
        m = re.search(r"pts_time:\s*(-?[0-9.]+)", line)
        if m:
            try:
                times.append(max(0.0, float(m.group(1))))
            except ValueError:
                continue
    files = sorted(frames_dir.glob("*.png"))
    frames: list[dict] = []
    for idx, path in enumerate(files):
        t = times[idx] if idx < len(times) else (idx * period)
        frames.append({"path": path, "time": round(float(t), 3)})
    return frames


def dhash64(image: Image.Image) -> int:
    """64-bit difference hash (9x8 grayscale, horizontal neighbours)."""
    gray = image.convert("L").resize((9, 8), Image.Resampling.LANCZOS)
    px = list(gray.tobytes())
    bits = 0
    for y in range(8):
        row = px[y * 9:(y + 1) * 9]
        for x in range(8):
            bits = (bits << 1) | (1 if row[x + 1] > row[x] else 0)
    return bits


def hamming_distance(a: int, b: int) -> int:
    return int(a ^ b).bit_count()


def edge_image(image: Image.Image) -> Image.Image:
    """Small edge map used to detect localized text/graphic changes."""
    gray = image.convert("L").resize(EDGE_SIZE, Image.Resampling.BILINEAR)
    return gray.filter(ImageFilter.FIND_EDGES)


def local_edge_change(previous: Image.Image, current: Image.Image) -> float:
    """Fraction (0..1) of changed edge pixels in the busiest grid block.

    Global dHash can ignore a small new bullet point while a moving webcam
    overlay can trigger it. Comparing thresholded edge differences per block
    keeps localized text/graphic changes without OCRing every sampled frame.
    """
    diff = ImageChops.difference(previous, current)
    mask = diff.point(lambda p: 255 if p > EDGE_PIXEL_THRESHOLD else 0)
    grid = mask.resize(EDGE_GRID, Image.Resampling.BOX)
    values = list(grid.tobytes())
    return (max(values) / 255.0) if values else 0.0


def dedupe_frames(frames: list[dict], threshold: int = 6,
                  local_threshold: float = EDGE_BLOCK_CHANGE,
                  cancel: Callable[[], bool] | None = None) -> list[dict]:
    """Drop frames that are visually identical at global and local level.

    A frame is skipped only when its dHash is close to the previous kept
    frame AND no grid block shows a significant edge-map change. This avoids
    OCRing static/duplicate frames while retaining localized text changes.
    """
    kept: list[dict] = []
    previous_hash: int | None = None
    previous_edges: Image.Image | None = None
    for item in frames:
        if cancel and cancel():
            raise VideoCancelled()
        path = Path(item["path"])
        try:
            with Image.open(path) as img:
                current = dhash64(img)
                current_edges = edge_image(img)
        except Exception:
            # A corrupt PNG is not a reason to lose the timeline; keep it so
            # OCR can report the real failure.
            current = None
            current_edges = None
        duplicate = False
        if (current is not None and previous_hash is not None
                and hamming_distance(previous_hash, current) < threshold):
            local_change = 1.0
            if previous_edges is not None and current_edges is not None:
                local_change = local_edge_change(previous_edges, current_edges)
            duplicate = local_change < local_threshold
        if duplicate:
            try:
                path.unlink(missing_ok=True)
            except OSError:
                pass
            continue
        if current is not None:
            previous_hash = current
        if current_edges is not None:
            previous_edges = current_edges
        kept.append({**item, "path": path})
    return kept


def _normalize_segments(raw: Iterable[dict]) -> list[dict]:
    out: list[dict] = []
    for item in raw or []:
        if not isinstance(item, dict):
            continue
        if isinstance(item.get("output"), dict):
            item = {**item, **item["output"]}
        text = str(item.get("text", item.get("speech", "")) or "").strip()
        if not text:
            continue
        try:
            start = max(0.0, float(item.get("start", 0.0)))
            end = max(start, float(item.get("end", start)))
        except (TypeError, ValueError):
            continue
        out.append({"start": round(start, 3), "end": round(end, 3),
                    "text": text})
    out.sort(key=lambda s: s["start"])
    return out


def parse_transcript(content: bytes | str, filename: str = "") -> list[dict]:
    """Parse an existing transcription JSON or SRT into ASR-style segments."""
    text = (content.decode("utf-8", errors="replace")
            if isinstance(content, (bytes, bytearray)) else str(content))
    stripped = text.lstrip()
    if stripped.startswith("{") or stripped.startswith("["):
        try:
            data = json.loads(stripped)
        except ValueError:
            data = None
        if isinstance(data, dict):
            for key in ("speech_segments", "segments"):
                if isinstance(data.get(key), list):
                    return _normalize_segments(data[key])
            if isinstance(data.get("text"), str):
                return [{"start": 0.0, "end": float(data.get("duration") or 0.0),
                         "text": data["text"]}]
        elif isinstance(data, list):
            return _normalize_segments(data)
    # SRT fallback.
    srt_re = re.compile(
        r"(?m)^\s*(\d+)\s*\n\s*(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})\s*-->\s*"
        r"(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})\s*\n(.*?)(?=\n\s*\n|\Z)",
        re.S)
    segments: list[dict] = []
    for m in srt_re.finditer(text):
        start = int(m.group(2)) * 3600 + int(m.group(3)) * 60 + int(m.group(4)) + int(m.group(5)) / 1000
        end = int(m.group(6)) * 3600 + int(m.group(7)) * 60 + int(m.group(8)) + int(m.group(9)) / 1000
        body = m.group(10).strip()
        if body:
            segments.append({"start": round(start, 3), "end": round(end, 3),
                             "text": body})
    if segments:
        return segments
    if filename and filename.lower().endswith(".txt") and text.strip():
        return [{"start": 0.0, "end": 0.0, "text": text.strip()}]
    return []


def _srt_time(seconds: float) -> str:
    ms = int(round(max(0.0, float(seconds)) * 1000))
    h, rem = divmod(ms, 3_600_000)
    m, rem = divmod(rem, 60_000)
    s, ms = divmod(rem, 1000)
    return f"{h:02d}:{m:02d}:{s:02d},{ms:03d}"


def make_srt(entries: list[dict]) -> str:
    blocks: list[str] = []
    for idx, entry in enumerate(entries, 1):
        text = str(entry.get("text", "") or "").strip()
        if not text:
            continue
        start = float(entry.get("start", 0.0))
        end = float(entry.get("end", start))
        if end < start:
            end = start
        blocks.append(f"{idx}\n{_srt_time(start)} --> {_srt_time(end)}\n{text}\n")
    return "\n".join(blocks)


def _clock(seconds: float) -> str:
    ms = int(round(max(0.0, float(seconds)) * 1000))
    h, rem = divmod(ms, 3_600_000)
    m, rem = divmod(rem, 60_000)
    s, ms = divmod(rem, 1000)
    return f"{h:02d}:{m:02d}:{s:02d}.{ms:03d}"


def merge_timeline(segments: list[dict], ocr_frames: list[dict],
                   duration: float, gap_tolerance: float = 1.5) -> list[dict]:
    """Assign OCR text to the containing or nearest ASR segment.

    OCR frames in silent gaps become their own `speech: ""` entries, so a
    silent slide still appears in the merged timeline.
    """
    segs = _normalize_segments(segments)
    frames = sorted(
        [{"time": float(f["time"]), "text": str(f["text"]).strip()}
         for f in ocr_frames if str(f.get("text", "")).strip()],
        key=lambda f: f["time"])
    assigned: dict[int, list[str]] = {i: [] for i in range(len(segs))}
    standalone: list[dict] = []
    for frame in frames:
        t, text = frame["time"], frame["text"]
        best_idx = -1
        best_dist = float("inf")
        for i, seg in enumerate(segs):
            if seg["start"] <= t <= seg["end"]:
                best_idx, best_dist = i, 0.0
                break
            dist = min(abs(t - seg["start"]), abs(t - seg["end"]))
            if dist < best_dist:
                best_idx, best_dist = i, dist
        if best_idx >= 0 and best_dist <= gap_tolerance:
            bucket = assigned[best_idx]
            if not bucket or bucket[-1] != text:
                bucket.append(text)
        else:
            standalone.append({"time": t, "text": text})

    entries: list[dict] = []
    for i, seg in enumerate(segs):
        on_screen = assigned.get(i, [])
        out = {"start": seg["start"], "end": seg["end"],
               "speech": seg["text"], "on_screen": on_screen}
        entries.append({**out, "output": dict(out), "source": "asr"})
    # Standalone OCR entries: extend to the next OCR frame but never longer
    # than 5 seconds, so a sparse timeline cannot create hour-long cues.
    for i, frame in enumerate(standalone):
        start = frame["time"]
        if i + 1 < len(standalone):
            end = min(standalone[i + 1]["time"], start + 5.0)
        else:
            end = min(duration, start + 5.0) if duration > start else start + 5.0
        if end <= start:
            end = start + 1.0
        out = {"start": round(start, 3), "end": round(end, 3),
               "speech": "", "on_screen": [frame["text"]]}
        entries.append({**out, "output": dict(out), "source": "ocr"})
    entries.sort(key=lambda e: (e["start"], e["end"]))
    return entries


def _safe_name(name: str) -> str:
    stem = Path(name or "video").stem or "video"
    stem = unicodedata.normalize("NFKD", stem)
    stem = stem.encode("ascii", "ignore").decode("ascii")
    stem = re.sub(r"[^A-Za-z0-9._-]+", "_", stem).strip("._-")
    return (stem or "video")[:100]


def _write_if_requested(outputs_set: set[str], key: str, name: str,
                        data: bytes | str, out_dir: Path) -> dict | None:
    if key not in outputs_set:
        return None
    path = out_dir / name
    raw = data.encode("utf-8") if isinstance(data, str) else data
    path.write_bytes(raw)
    return path


_REPEAT_RE = re.compile(r"(.)\1{11,}", re.S)


def clean_ocr_text(text: str) -> str:
    """Collapse degenerate repeated-character runs (models sometimes loop)."""
    lines: list[str] = []
    for raw in str(text or "").replace("\x00", " ").splitlines():
        line = _REPEAT_RE.sub(lambda m: m.group(1) * 3, raw).rstrip()
        if not line.strip():
            if lines and lines[-1] != "":
                lines.append("")
            continue
        lines.append(line)
    while lines and lines[-1] == "":
        lines.pop()
    return "\n".join(lines).strip()


def analyze_video(
    video_path: Path,
    output_root: Path,
    *,
    options: VideoOptions,
    transcribe_fn: Callable[..., tuple[str, str, list]],
    ocr_fn: Callable[..., tuple[str, str]],
    release_asr: Callable[[], None] | None = None,
    release_ocr: Callable[[], None] | None = None,
    progress: Callable[..., None] | None = None,
    cancel: Callable[[], bool] | None = None,
    transcript_segments: list[dict] | None = None,
    job_id: str = "",
    source_name: str | None = None,
) -> dict:
    """Run the full video pipeline and write artifacts under output/video/<name>/."""
    opt = options.normalized()
    video_path = Path(video_path)
    source_name = source_name or video_path.name
    work = Path(tempfile.mkdtemp(prefix="lenswright-video-"))
    warnings: list[str] = []

    def emit(**fields):
        if progress:
            progress(**fields)

    def check_cancel():
        if cancel and cancel():
            raise VideoCancelled()

    started = time.time()
    result: dict = {}
    out_dir: Path | None = None
    try:
        emit(stage="probe", message="probing media")
        info = probe_media(video_path)
        duration = float(info.get("duration") or 0.0)
        effective_mode = opt.mode
        if effective_mode in ("transcript", "transcript+ocr") and not info["has_audio"]:
            if effective_mode == "transcript+ocr":
                effective_mode = "ocr"
                warnings.append("no audio stream: narrowed mode to ocr")
            else:
                raise RuntimeError("video has no audio stream")
        if effective_mode in ("ocr", "transcript+ocr") and not info["has_video"]:
            if effective_mode == "transcript+ocr":
                effective_mode = "transcript"
                warnings.append("no video stream: narrowed mode to transcript")
            else:
                raise RuntimeError("file has no video stream")
        emit(stage="probe", video=info, effective_mode=effective_mode,
             duration=duration, message=f"{duration:.1f}s · {effective_mode}")

        use_asr = effective_mode in ("transcript", "transcript+ocr")
        use_ocr = effective_mode in ("ocr", "transcript+ocr")
        reused_transcript = bool(use_asr and transcript_segments is not None)
        speech_segments: list[dict] = []
        ocr_frames: list[dict] = []
        extracted_frames: list[dict] = []
        kept_frames: list[dict] = []
        ocr_model_used = ""
        language_used = opt.language

        def run_asr():
            nonlocal speech_segments, language_used
            check_cancel()
            if reused_transcript:
                speech_segments = _normalize_segments(transcript_segments or [])
                emit(stage="asr", asr_done=True, done=duration or 1,
                     total=duration or 1, speech_segments=len(speech_segments),
                     message=f"reused transcript ({len(speech_segments)} segments)")
                return
            emit(stage="asr", asr_done=False, done=0,
                 total=duration or 1, message=f"ASR {opt.asr_model}")
            audio_path = work / "audio.flac"
            emit(stage="asr", message="extracting audio")
            extract_audio(video_path, audio_path, cancel=cancel)
            check_cancel()
            emit(stage="asr", message=f"ASR {opt.asr_model} | Audio…")
            text, lang, segs = transcribe_fn(
                str(audio_path), opt.asr_model, opt.language or None,
                job_id)
            # transcribe_fn may return text without segments (proxy/stub).
            speech_segments = _normalize_segments(segs)
            if not speech_segments and text.strip():
                speech_segments = [{"start": 0.0, "end": duration,
                                    "text": text.strip()}]
            language_used = lang or opt.language
            emit(stage="asr", asr_done=True, done=duration or 1,
                 total=duration or 1, speech_segments=len(speech_segments),
                 message=f"ASR done ({len(speech_segments)} segments)")

        def run_ocr():
            nonlocal extracted_frames, kept_frames, ocr_model_used
            last_ocr_norm = ""
            ocr_duplicates = 0
            check_cancel()
            emit(stage="frames", frames_extracted=0,
                 message="extracting frames")
            frames_dir = work / "frames"
            extracted_frames = extract_frames(
                video_path, frames_dir,
                scene_threshold=opt.scene_threshold,
                max_fps=opt.max_fps, max_frames=opt.max_frames,
                cancel=cancel)
            emit(stage="frames", frames_extracted=len(extracted_frames),
                 message=f"extracted {len(extracted_frames)} frames")
            if opt.dedupe:
                emit(stage="dedupe",
                     message=f"deduping {len(extracted_frames)} frames")
                kept_frames = dedupe_frames(
                    extracted_frames, threshold=opt.dedupe_threshold,
                    cancel=cancel)
            else:
                kept_frames = list(extracted_frames)
            total = len(kept_frames)
            run_ocr.duplicates = 0
            emit(stage="ocr", frames_done=0, frames_total=total,
                 done=0, total=total or 1,
                 message=f"OCR {len(kept_frames)} unique frames")
            for idx, frame in enumerate(kept_frames):
                check_cancel()
                ocr_path = Path(frame["path"])
                resized_path: Path | None = None
                try:
                    if opt.ocr_max_side > 0:
                        try:
                            with Image.open(ocr_path) as img:
                                w, h = img.size
                                longest = max(w, h)
                                if longest > opt.ocr_max_side:
                                    scale = opt.ocr_max_side / float(longest)
                                    resized_path = work / f"ocr-{idx:05d}.jpg"
                                    img.convert("RGB").resize(
                                        (max(1, int(w * scale)),
                                         max(1, int(h * scale))),
                                        Image.Resampling.LANCZOS
                                    ).save(resized_path, quality=92)
                                    ocr_path = resized_path
                        except Exception as e:
                            warnings.append(
                                f"OCR resize failed at {frame['time']:.1f}s: {str(e)[:120]}")
                    text, model_used = ocr_fn(
                        ocr_path, opt.language, opt.ocr_model,
                        opt.ocr_max_tokens)
                    ocr_model_used = model_used or ocr_model_used
                except VideoCancelled:
                    raise
                except Exception as e:
                    warnings.append(
                        f"OCR failed at {frame['time']:.1f}s: {str(e)[:200]}")
                    emit(stage="ocr", frames_done=idx + 1,
                         done=idx + 1, total=total or 1,
                         message=f"OCR frame {idx + 1}/{total} failed")
                    continue
                finally:
                    if resized_path is not None:
                        try:
                            resized_path.unlink(missing_ok=True)
                        except OSError:
                            pass
                clean = clean_ocr_text(str(text or ""))
                if len(clean) >= opt.ocr_min_chars:
                    norm = re.sub(r"\s+", " ", clean).strip().lower()
                    if norm and norm == last_ocr_norm:
                        # Visually different crop, same screen text (e.g. a
                        # moving cursor or webcam tile): do not duplicate it.
                        ocr_duplicates += 1
                    else:
                        last_ocr_norm = norm
                        ocr_frames.append({
                            "time": round(float(frame["time"]), 3),
                            "text": clean,
                            "chars": len(clean),
                            "confidence": None,
                            "model": model_used or opt.ocr_model,
                        })
                emit(stage="ocr", frames_done=idx + 1, done=idx + 1,
                     total=total or 1,
                     message=f"OCR frame {idx + 1}/{total}")
            run_ocr.duplicates = ocr_duplicates

        # Sequential orders explicitly release the previous model so the next
        # stage has its RAM on a 16 GB machine. Parallel is opt-in.
        if use_asr and use_ocr and opt.order == "parallel":
            from concurrent.futures import ThreadPoolExecutor, as_completed
            with ThreadPoolExecutor(max_workers=2,
                                    thread_name_prefix="video-stage") as pool:
                futures = [pool.submit(run_asr), pool.submit(run_ocr)]
                for fut in as_completed(futures):
                    fut.result()
        elif use_asr and use_ocr and opt.order == "ocr_first":
            run_ocr()
            if release_ocr:
                try:
                    release_ocr()
                except Exception:
                    pass
            check_cancel()
            run_asr()
        else:
            if use_asr:
                run_asr()
                if use_ocr and release_asr:
                    try:
                        release_asr()
                    except Exception:
                        pass
            check_cancel()
            if use_ocr:
                run_ocr()
            if use_asr and use_ocr and opt.order == "asr_first" and release_ocr:
                pass

        check_cancel()
        emit(stage="merge", message="merging transcript and screen text")
        duration = max(duration, max([f["time"] for f in ocr_frames] or [0.0]),
                       max([s["end"] for s in speech_segments] or [0.0]))
        merged = merge_timeline(speech_segments, ocr_frames, duration)
        # Screen-text SRT: each OCR frame lasts until the next one.
        screen_entries: list[dict] = []
        for i, frame in enumerate(ocr_frames):
            start = float(frame["time"])
            end = (float(ocr_frames[i + 1]["time"])
                   if i + 1 < len(ocr_frames) else duration)
            if end <= start:
                end = start + 1.0
            screen_entries.append({"start": start, "end": end,
                                   "text": frame["text"]})
        speech_entries = [{"start": s["start"], "end": s["end"],
                           "text": s["text"]} for s in speech_segments]

        out_dir = output_root / "video" / _safe_name(source_name)
        out_dir.mkdir(parents=True, exist_ok=True)
        outputs_set = set(opt.outputs)
        # merged.md is the human-readable master; always written.
        md_lines = [
            f"# {Path(source_name).stem}",
            "",
            f"- Duration: {duration:.1f}s",
            f"- Mode: {effective_mode}",
            f"- Order: {opt.order}",
            f"- ASR model: {opt.asr_model}" + (" (reused transcript)"
                                                if reused_transcript else ""),
            f"- OCR model: {ocr_model_used or opt.ocr_model or '(none)'}",
            f"- Speech segments: {len(speech_entries)}",
            f"- OCR frames: {len(ocr_frames)}",
            f"- Unique frames kept: {len(kept_frames)}",
        ]
        if warnings:
            md_lines.append("- Warnings: " + "; ".join(warnings))
        md_lines.append("")
        for entry in merged:
            md_lines.append(f"## {_clock(entry['start'])} – {_clock(entry['end'])}")
            if entry.get("speech"):
                md_lines.append("")
                md_lines.append(f"**Speech:** {entry['speech']}")
            if entry.get("on_screen"):
                md_lines.append("")
                md_lines.append("**On screen:**")
                for line in entry["on_screen"]:
                    block = line.strip().splitlines()
                    if len(block) == 1:
                        md_lines.append(f"- {block[0]}")
                    else:
                        md_lines.append("-")
                        md_lines.extend(f"  {ln}" for ln in block)
            md_lines.append("")
        merged_md = "\n".join(md_lines).rstrip() + "\n"

        outputs_written: list[dict] = []

        def add_output(path: Path, key: str = "") -> None:
            try:
                size = path.stat().st_size
            except OSError:
                size = 0
            rel = path.relative_to(output_root).as_posix()
            descriptor = {
                "name": path.name,
                "kind": "video",
                "size": size,
                "path": rel,
                "url": f"/v1/outputs/{rel}",
                "output": key,
            }
            outputs_written.append(descriptor)

        transcript_payload = {
            "video": {
                "name": Path(source_name).name,
                "duration": round(duration, 3),
                **{k: info[k] for k in ("fps", "width", "height",
                                        "has_video", "has_audio",
                                        "video_codec", "audio_codec",
                                        "size_bytes")},
            },
            "mode": effective_mode,
            "requested_mode": opt.mode,
            "order": opt.order,
            "language": language_used or opt.language,
            "asr_model": opt.asr_model,
            "asr_reused": reused_transcript,
            "ocr_model": ocr_model_used or opt.ocr_model,
            "scene_threshold": opt.scene_threshold,
            "max_fps": opt.max_fps,
            "dedupe": opt.dedupe,
            "ocr_min_chars": opt.ocr_min_chars,
            "ocr_max_side": opt.ocr_max_side,
            "ocr_max_tokens": opt.ocr_max_tokens,
            "stats": {
                "speech_segments": len(speech_entries),
                "ocr_frames": len(ocr_frames),
                "ocr_duplicates_skipped": int(getattr(run_ocr, "duplicates", 0)),
                "frames_extracted": len(extracted_frames),
                "frames_kept": len(kept_frames),
                "elapsed": 0.0,
            },
            "warnings": warnings,
            "speech_segments": speech_entries,
            "ocr_frames": ocr_frames,
            "segments": merged,
        }
        path_json = _write_if_requested(
            outputs_set, "json", "transcript.json",
            json.dumps(transcript_payload, ensure_ascii=False, indent=1),
            out_dir)
        if path_json:
            add_output(path_json, "json")
        path_srt = _write_if_requested(
            outputs_set, "srt", "transcript.srt",
            make_srt(speech_entries), out_dir)
        if path_srt:
            add_output(path_srt, "srt")
        path_txt = _write_if_requested(
            outputs_set, "txt", "transcript.txt",
            "\n".join(e["text"] for e in speech_entries), out_dir)
        if path_txt:
            add_output(path_txt, "txt")
        transcript_md_lines = [
            f"# Transcript — {Path(source_name).stem}",
            "",
            f"- Duration: {duration:.1f}s",
            f"- Language: {language_used or opt.language or 'auto'}",
            f"- ASR model: {opt.asr_model}" + (" (reused transcript)"
                                                if reused_transcript else ""),
            f"- Speech segments: {len(speech_entries)}",
            "",
        ]
        for entry in speech_entries:
            transcript_md_lines.append(
                f"## [{_clock(entry['start'])} – {_clock(entry['end'])}]")
            transcript_md_lines.append("")
            transcript_md_lines.append(entry["text"])
            transcript_md_lines.append("")
        path_md = _write_if_requested(
            outputs_set, "md", "transcript.md",
            "\n".join(transcript_md_lines).rstrip() + "\n", out_dir)
        if path_md:
            add_output(path_md, "md")
        path_ocr_srt = _write_if_requested(
            outputs_set, "ocr_srt", "screen_text.srt",
            make_srt(screen_entries), out_dir)
        if path_ocr_srt:
            add_output(path_ocr_srt, "ocr_srt")
        ocr_md_lines = [
            f"# On-screen text — {Path(source_name).stem}",
            "",
            f"- Duration: {duration:.1f}s",
            f"- OCR model: {ocr_model_used or opt.ocr_model or '(none)'}",
            f"- OCR frames: {len(ocr_frames)}",
            "",
        ]
        for entry in screen_entries:
            ocr_md_lines.append(f"## [{_clock(entry['start'])}]")
            ocr_md_lines.append("")
            ocr_md_lines.append(entry["text"])
            ocr_md_lines.append("")
        path_ocr_md = _write_if_requested(
            outputs_set, "ocr_md", "screen_text.md",
            "\n".join(ocr_md_lines).rstrip() + "\n", out_dir)
        if path_ocr_md:
            add_output(path_ocr_md, "ocr_md")
        path_ocr_txt = _write_if_requested(
            outputs_set, "ocr_txt", "screen_text.txt",
            "\n\n".join(e["text"] for e in screen_entries), out_dir)
        if path_ocr_txt:
            add_output(path_ocr_txt, "ocr_txt")
        path_merged = out_dir / "merged.md"
        path_merged.write_text(merged_md, encoding="utf-8")
        add_output(path_merged, "merged_md")
        if "frames_zip" in outputs_set:
            zip_path = out_dir / "frames.zip"
            with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_STORED) as zf:
                for frame in kept_frames:
                    p = Path(frame["path"])
                    if p.exists():
                        zf.write(p, arcname=f"{frame['time']:09.2f}s_{p.name}")
            add_output(zip_path, "frames_zip")

        elapsed = round(time.time() - started, 1)
        transcript_payload["stats"]["elapsed"] = elapsed
        if path_json:
            path_json.write_text(
                json.dumps(transcript_payload, ensure_ascii=False, indent=1),
                encoding="utf-8")
            for item in outputs_written:
                if item["path"].endswith("/transcript.json"):
                    item["size"] = path_json.stat().st_size
        result = {
            **transcript_payload,
            "output_dir": str(out_dir),
            "outputs": outputs_written,
            "elapsed": elapsed,
        }
        emit(stage="done", outputs=outputs_written, elapsed=elapsed,
             done=1, total=1, message="done")
        return result
    finally:
        try:
            shutil.rmtree(work, ignore_errors=True)
        except Exception:
            pass
