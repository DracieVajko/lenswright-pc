"""The /transcribe alias must build a valid TranscriptionRequest."""
import asyncio
import dataclasses

import unified.media.media_routes as mr


def test_transcribe_alias_forwards_only_known_fields(monkeypatch):
    captured = {}

    async def fake(req):
        captured.update(dataclasses.asdict(req))
        return {"ok": True}

    monkeypatch.setattr(mr, "transcribe", fake)
    asyncio.run(mr.transcribe_alias(file=None, language="en"))

    # Unknown keyword names would raise TypeError in TranscriptionRequest().
    known = {f.name for f in dataclasses.fields(mr.TranscriptionRequest)}
    assert set(captured) <= known
    assert captured["language"] == "en"
    assert captured["model"] == "whisper-1"
