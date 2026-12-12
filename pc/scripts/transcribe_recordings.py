"""Transcribe phone recordings synced into the local Recordings folder.

Reuses the pipeline in transcribe_income.py (faster-whisper large, auto gain,
CUDA float16 with CPU int8 fallback) and writes, next to each recording:

    <name>.txt         plain text; a non-empty one makes a re-run skip the file
    <name>.srt         subtitles with timestamps
    <name>.json        metadata plus the segments
    <name>.digest.md   speech statistics, long pauses and the transcript split
                       into timestamped chunks small enough for one AI context

A transcript that fails the deterministic quality gate in
unified.transcription_utils is transcribed again with stronger decoding
settings, cheapest first. Every rejected attempt is kept as <name>.roughN.* so
nothing is lost, and the best attempt becomes the real transcript.

Usage:
    python pc/scripts/transcribe_recordings.py               # all new recordings
    python pc/scripts/transcribe_recordings.py 20261121      # only matching names
"""
import json
import os
import sys
import time
from collections import Counter
from pathlib import Path
from types import SimpleNamespace

import numpy as np

# The biggest Qwen ASR or Whisper Turbo are both acceptable; Turbo is the
# default here because CTranslate2 on AMD runs on the CPU and Turbo is the
# fastest accurate CPU checkpoint. Override with LENSWRIGHT_ASR_MODEL.
os.environ.setdefault("LENSWRIGHT_ASR_MODEL", "turbo")

import transcribe_income as ti

ROOT = Path.home() / "Music" / "Recordings"
OUT_DIR = ROOT
ti.OUT_DIR = OUT_DIR

# `unified` lives in pc/, one level above this script.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from unified.meeting_digest import render_digest  # noqa: E402
from unified.transcription_utils import assess_transcript_quality  # noqa: E402

# Decoding attempts, cheapest first: (label, beam, vad, extra gain in dB).
# The base attempt uses whatever LENSWRIGHT_ASR_BEAM / LENSWRIGHT_ASR_VAD say.
ATTEMPTS = (
    ("base", ti.BEAM_SIZE, ti.VAD_FILTER, 0.0),
    ("beam5", 5, ti.VAD_FILTER, 0.0),
    ("beam5-novad", 5, False, 0.0),
    ("beam5-novad-loud", 5, False, 30.0),
)


def transcribe(model_box, audio, beam, vad):
    """Run faster-whisper, falling back to CPU int8 when an NVIDIA GPU fails."""
    previous = (ti.BEAM_SIZE, ti.VAD_FILTER)
    ti.BEAM_SIZE, ti.VAD_FILTER = beam, vad
    try:
        try:
            return ti.run_transcription(model_box["model"], audio)
        except Exception as exc:
            if model_box["device"] == "cpu":
                raise
            ti.log(f"  {model_box['device']} failed "
                   f"({type(exc).__name__}: {str(exc)[:160]}); retry cpu/int8")
            model_box["model"] = ti.load_model("cpu", "int8")
            model_box["device"] = "cpu"
            return ti.run_transcription(model_box["model"], audio)
    finally:
        ti.BEAM_SIZE, ti.VAD_FILTER = previous


def rank(attempt):
    """Order attempts worst to best: usable first, then variety, then volume."""
    quality = attempt["quality"]
    return (quality["ok"], quality["unique_ratio"], quality["words"])


CHUNK_SECONDS = int(os.environ.get("LENSWRIGHT_ASR_CHUNK_SECONDS", "480"))
RATE = 16000


def find_cut(audio: np.ndarray, target: int, search_seconds: int = 30) -> int:
    """Move a chunk boundary to the quietest half second nearby.

    Cutting mid-word is the main cost of chunking. Speech has pauses, so the
    lowest-energy window within +-30 s is a much better cut than the nominal
    position.
    """
    window = RATE // 2
    lo = max(0, target - search_seconds * RATE)
    hi = min(len(audio), target + search_seconds * RATE)
    if hi - lo <= window:
        return target
    best_pos, best_energy = target, None
    for pos in range(lo, hi - window, RATE):
        energy = float(np.mean(np.abs(audio[pos:pos + window])))
        if best_energy is None or energy < best_energy:
            best_pos, best_energy = pos + window // 2, energy
    return best_pos


def transcribe_chunk(model_box, piece, duration):
    """Best attempt for one chunk, cheapest first."""
    attempts = []
    for label, beam, vad, extra_gain in ATTEMPTS:
        audio = piece
        if extra_gain:
            # Scale in memory instead of decoding the file again.
            audio = np.clip(piece * (10 ** (extra_gain / 20.0)), -1.0, 1.0)
        started = time.time()
        segments, info = transcribe(model_box, audio, beam, vad)
        quality = assess_transcript_quality(segments, duration)
        ti.log(f"    {label}: {len(segments)} seg, {quality['words']} words, "
               f"{quality['wpm']:.0f} wpm, unique {quality['unique_ratio']:.2f}, "
               f"{'ok' if quality['ok'] else 'rejected ' + '/'.join(quality['reasons'])} "
               f"({time.time() - started:.0f}s)")
        attempts.append({"label": label, "segments": segments, "info": info,
                         "quality": quality})
        if quality["ok"]:
            break
    usable = [a for a in attempts if a["segments"]] or attempts
    return max(usable, key=rank)


def write_recording(model_box, path, base_gain):
    """Transcribe one recording chunk by chunk and write every artifact.

    A whole-file attempt on a long recording can fall into a local repetition
    loop that spoils the quality score (and the text after it). Chunking keeps
    one bad region from infecting the rest, lets each chunk retry with stronger
    decoding, and makes the whole run resumable at file granularity.
    """
    stem = path.stem
    audio, duration = ti.decode(path, base_gain)
    ti.log(f"  audio {duration / 60:.1f} min decoded")

    chunk_samples = max(30, CHUNK_SECONDS) * RATE
    segments_all, languages, review = [], [], []
    start = 0
    index = 0
    while start < len(audio):
        index += 1
        end = len(audio)
        if start + chunk_samples < len(audio):
            end = find_cut(audio, start + chunk_samples)
        piece = audio[start:end]
        offset = start / RATE
        ti.log(f"  chunk {index}: {offset / 60:.1f}-{end / RATE / 60:.1f} min")
        winner = transcribe_chunk(model_box, piece, len(piece) / RATE)
        for seg in winner["segments"]:
            segments_all.append({
                "start": round(offset + seg["start"], 2),
                "end": round(offset + seg["end"], 2),
                "text": seg["text"],
            })
        lang = getattr(winner["info"], "language", None)
        if lang:
            languages.append(str(lang))
        if not winner["quality"]["ok"]:
            review.append(index)
        start = end

    if not segments_all:
        ti.log(f"  EMPTY {path.name}: no speech detected; nothing written, "
               "a rerun will try again")
        return {"file": str(path), "txt": None, "digest": None, "status": "empty",
                "chunks": index, "chunks_needs_review": review}

    info = SimpleNamespace(
        language=Counter(languages).most_common(1)[0][0] if languages else None)
    text = ti.write_outputs(stem, path, duration, segments_all, info,
                            base_gain, "chunked transcription")
    ti.log(f"  wrote {stem}.txt ({len(text)} chars)")

    digest_path = OUT_DIR / f"{stem}.digest.md"
    digest_path.write_text(
        render_digest(
            name=stem,
            segments=segments_all,
            duration_s=duration,
            language=getattr(info, "language", None),
        ),
        encoding="utf-8",
    )

    return {
        "file": str(path),
        "txt": str(OUT_DIR / f"{stem}.txt"),
        "srt": str(OUT_DIR / f"{stem}.srt"),
        "json": str(OUT_DIR / f"{stem}.json"),
        "digest": str(digest_path),
        "status": "done" if not review else "done-needs-review",
        "chunks": index,
        "chunks_needs_review": review,
    }


def _emit(sink, handle, event):
    if sink:
        sink(event)
    if handle:
        handle.write(json.dumps(event, ensure_ascii=False) + "\n")
        handle.flush()


def _artifacts_exist(result: dict) -> bool:
    for key in ("txt", "srt", "json", "digest"):
        value = result.get(key)
        if not value:
            return False
        path = Path(value)
        if not path.is_file() or path.stat().st_size <= 0:
            return False
    return True


def main(argv: list[str] | None = None, progress=None) -> list[dict]:
    global ROOT, OUT_DIR
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("filter", nargs="?", default="")
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--delete-after", action="store_true")
    parser.add_argument("--progress-json", default="")
    args = parser.parse_args(argv)

    ROOT = Path(args.root)
    OUT_DIR = ROOT
    ti.OUT_DIR = ROOT
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    ti.TMP_DIR.mkdir(parents=True, exist_ok=True)
    device, compute = ti.resolve_device()
    if device == "cuda":
        ti.log(f"cuda dll dirs: {ti.add_cuda_dlls()}")
    ti.log(f"device={device} compute={compute}")

    files = sorted(
        p for p in ROOT.glob("*") if p.is_file() and p.suffix.lower() in ti.EXTS
    )
    if args.filter:
        needle = args.filter.lower()
        files = [p for p in files if needle in p.name.lower()]
    ti.log(f"{len(files)} recordings, model={ti.MODEL_NAME}")

    handle = None
    if args.progress_json:
        progress_path = Path(args.progress_json)
        progress_path.parent.mkdir(parents=True, exist_ok=True)
        handle = open(progress_path, "a", encoding="utf-8")

    model_box = {"model": None, "device": device}
    results = []
    try:
        for index, path in enumerate(files, 1):
            base = {"file": str(path), "index": index, "total": len(files),
                    "percent": round(100 * (index - 1) / max(1, len(files)))}
            out_txt = OUT_DIR / f"{path.stem}.txt"
            if out_txt.exists() and out_txt.stat().st_size > 0:
                ti.log(f"skip (done): {path.name}")
                _emit(progress, handle, {**base, "step": "skip", "state": "success",
                                          "message": "already transcribed"})
                results.append({"file": str(path), "txt": str(out_txt),
                                "status": "skipped"})
                continue

            ti.log(f"START {path.name} ({path.stat().st_size / 1e6:.1f} MB)")
            _emit(progress, handle, {**base, "step": "start", "state": "running",
                                      "message": f"START {path.name}"})
            try:
                gain_db, gain_reason = ti.resolve_gain(path)
                ti.log(f"  gain {gain_db:+.1f} dB ({gain_reason})")
                if model_box["model"] is None:
                    model_box["model"] = ti.load_model(model_box["device"], compute)
                    ti.log(f"  model loaded on {model_box['device']}/{compute}")
                result = write_recording(model_box, path, gain_db)
                if args.delete_after and result.get("status") in {"done", "done-needs-review"}:
                    if _artifacts_exist(result):
                        path.unlink(missing_ok=True)
                        result["source_deleted"] = True
                        ti.log(f"  deleted source after outputs: {path.name}")
                        _emit(progress, handle, {**base, "step": "delete",
                                                  "state": "warning",
                                                  "message": "source deleted after outputs"})
                    else:
                        result["source_deleted"] = False
                        ti.log(f"  source kept (outputs incomplete): {path.name}")
                        _emit(progress, handle, {**base, "step": "delete",
                                                  "state": "warning",
                                                  "message": "source kept; outputs incomplete"})
                results.append(result)
                _emit(progress, handle, {**base, "step": "done", "state": "success",
                                          "percent": round(100 * index / max(1, len(files))),
                                          "message": result.get("status", "done")})
            except Exception as exc:
                ti.log(f"  FAILED {path.name}: {type(exc).__name__}: {str(exc)[:300]}")
                results.append({"file": str(path), "txt": None,
                                "status": f"failed: {type(exc).__name__}"})
                _emit(progress, handle, {**base, "step": "error", "state": "error",
                                          "message": f"{type(exc).__name__}: {str(exc)[:200]}"})
    finally:
        if handle:
            handle.close()

    ti.log("ALL RECORDINGS PROCESSED")
    print(json.dumps(results, ensure_ascii=False, indent=1))
    return results


if __name__ == "__main__":
    sys.exit(main())
