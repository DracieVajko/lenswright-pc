"""Batch transcription shares the single endpoint's format contract.

- response_format is honoured (OpenAI compatibility) and an unsupported
  output_format is a 400 before any file is processed;
- the envelope uses request_id like the single endpoint;
- a batch where every file failed returns a non-200 status.
"""
import unified_server as us
from fastapi.testclient import TestClient

ENDPOINT = "/v1/audio/transcribe-batch"


def _client():
    return TestClient(us.app)


def test_unsupported_output_format_is_400():
    c = _client()
    r = c.post(ENDPOINT,
               files=[("files", ("a.wav", b"RIFF", "audio/wav"))],
               data={"output_format": "vtt"})
    assert r.status_code == 400
    assert "Unsupported output format" in r.json()["error"]


def test_unsupported_file_fails_with_non_200_and_request_id():
    c = _client()
    r = c.post(ENDPOINT,
               files=[("files", ("a.xyz", b"data", "application/octet-stream"))],
               data={"request_id": "batch-test-1"})
    # No file could be transcribed -> non-200, but the per-file reasons stay.
    assert r.status_code == 500
    body = r.json()
    assert body["request_id"] == "batch-test-1"
    assert body["failed"] == 1
    assert body["results"][0]["status"] == "error"


def test_response_format_json_resolves_to_json():
    """response_format=json with the default output_format yields JSON output."""
    c = _client()
    r = c.post(ENDPOINT,
               files=[("files", ("a.wav", b"RIFF", "audio/wav"))],
               data={"response_format": "json"})
    # Either a real transcription or an error entry, but the resolved format
    # must be json (never the raw 'txt' default while the client asked json).
    body = r.json()
    assert body["format"] == "json"
