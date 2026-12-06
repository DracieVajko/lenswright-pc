"""Worker protocol: real subprocess, no pickle, bounded waits."""
import sys
from pathlib import Path

import pytest

from unified import worker_protocol as wp
from unified.worker_client import (
    WorkerClient,
    WorkerCrashed,
    WorkerError,
    WorkerTimeout,
)

PC = Path(__file__).resolve().parents[1]
FAKE = PC / "tests" / "fixtures" / "fake_worker.py"


def _client(**kwargs):
    return WorkerClient([sys.executable, str(FAKE)], cwd=PC, **kwargs)


def test_handshake_and_lifecycle():
    worker = _client()
    hello = worker.start()
    assert hello["protocol"] == wp.PROTOCOL_VERSION
    assert worker.capabilities()["capabilities"] == ["echo"]
    assert worker.load({"id": "demo"})["handle"] == "h1"
    assert worker.infer({"text": "hello"})["text"] == "olleh"
    assert worker.metrics()["runs"] == 1
    worker.unload()
    worker.close()
    assert worker.alive is False


def test_infer_before_load_is_an_error():
    with _client() as worker:
        with pytest.raises(WorkerError, match="not loaded"):
            worker.infer({"text": "hello"})


def test_crashed_worker_raises_and_does_not_hang():
    worker = _client()
    worker.start()
    worker.load({"id": "demo"})
    with pytest.raises(WorkerCrashed):
        worker.infer({"text": "crash"})
    assert worker.alive is False
    worker.close()


def test_timeout_is_bounded():
    worker = _client(infer_timeout=0.2)
    worker.start()
    worker.load({"id": "demo"})
    with pytest.raises(WorkerTimeout):
        worker.infer({"text": "slow"})
    worker.close(timeout=0.5)


def test_protocol_rejects_invalid_and_oversized_messages():
    with pytest.raises(wp.ProtocolError):
        wp.decode(b"not json")
    with pytest.raises(wp.ProtocolError):
        wp.decode(b"\x80\x04\x95\x00\x00\x00\x00\x00\x00\x00\x00.")  # pickle
    with pytest.raises(wp.ProtocolError):
        wp.encode({"type": "HELLO", "payload": object()})
    with pytest.raises(wp.ProtocolError):
        wp.encode({"type": "HELLO", "payload": "x" * (wp.MAX_MESSAGE_BYTES + 1)})
    with pytest.raises(wp.ProtocolError):
        wp.request("NOT_A_TYPE")


def test_late_response_is_ignored_by_request_id():
    worker = _client(infer_timeout=0.1)
    worker.start()
    worker.load({"id": "demo"})
    with pytest.raises(WorkerTimeout):
        worker.infer({"text": "slow"})
    # The late RESULT arrives with the old request id and must be skipped.
    assert worker.metrics()["runs"] == 1
    worker.close(timeout=0.5)
