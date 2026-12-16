"""Subprocess client for the JSON-line worker protocol.

The Core talks to a worker over stdin/stdout. A crashed worker raises
`WorkerCrashed`; it never takes the Core down. There is no pickle and no
unbounded wait: every request has a timeout.
"""
from __future__ import annotations
import logging
logger = logging.getLogger(__name__)

import queue
import subprocess
import threading
import uuid
from pathlib import Path
from typing import Any

from unified import worker_protocol as wp


class WorkerError(RuntimeError):
    pass


class WorkerCrashed(WorkerError):
    def __init__(self, message: str, returncode: int | None = None):
        self.returncode = returncode
        super().__init__(message)


class WorkerTimeout(WorkerError):
    pass


class WorkerClient:
    def __init__(
        self,
        command: list[str],
        cwd: str | Path | None = None,
        env: dict[str, str] | None = None,
        handshake_timeout: float = 10.0,
        infer_timeout: float = 300.0,
    ) -> None:
        self.command = list(command)
        self.cwd = str(cwd) if cwd is not None else None
        self.env = env
        self.handshake_timeout = handshake_timeout
        self.infer_timeout = infer_timeout
        self._process: subprocess.Popen | None = None
        self._lines: queue.Queue[bytes | None] = queue.Queue()
        self._reader: threading.Thread | None = None
        self._stderr_tail: list[str] = []
        self._stderr_thread: threading.Thread | None = None
        self.last_error = ""
        self.protocol_version = ""

    @property
    def alive(self) -> bool:
        return self._process is not None and self._process.poll() is None

    def start(self) -> dict[str, Any]:
        if self._process is not None:
            raise WorkerError("worker already started")
        self._process = subprocess.Popen(
            self.command, cwd=self.cwd, env=self.env,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, bufsize=0,
        )
        self._reader = threading.Thread(
            target=self._read_stdout, name="worker-stdout", daemon=True)
        self._reader.start()
        self._stderr_thread = threading.Thread(
            target=self._read_stderr, name="worker-stderr", daemon=True)
        self._stderr_thread.start()
        hello = self.request(wp.HELLO, {"protocol": wp.PROTOCOL_VERSION},
                             timeout=self.handshake_timeout)
        version = str(hello.get("protocol") or "")
        if version != wp.PROTOCOL_VERSION:
            self.close()
            raise WorkerError(
                f"protocol mismatch: worker {version!r}, core {wp.PROTOCOL_VERSION!r}")
        self.protocol_version = version
        return hello

    def _read_stdout(self) -> None:
        stream = self._process.stdout if self._process else None
        if stream is None:
            return
        try:
            for line in iter(stream.readline, b""):
                self._lines.put(line)
        finally:
            self._lines.put(None)

    def _read_stderr(self) -> None:
        stream = self._process.stderr if self._process else None
        if stream is None:
            return
        for line in iter(stream.readline, b""):
            text = line.decode("utf-8", errors="replace").rstrip()
            if text:
                self._stderr_tail = (self._stderr_tail + [text])[-20:]

    def stderr_tail(self) -> list[str]:
        return list(self._stderr_tail)

    def request(
        self,
        kind: str,
        payload: dict[str, Any] | None = None,
        timeout: float = 30.0,
    ) -> dict[str, Any]:
        if not self.alive or self._process is None:
            raise WorkerCrashed(
                f"worker is not running (exit {self._exit_code()})",
                self._exit_code())
        request_id = uuid.uuid4().hex
        try:
            raw = wp.encode(wp.request(kind, payload, request_id))
        except wp.ProtocolError as exc:
            raise WorkerError(str(exc)) from exc
        try:
            self._process.stdin.write(raw)
            self._process.stdin.flush()
        except Exception as exc:
            raise WorkerCrashed(f"cannot write to worker: {exc}",
                                self._exit_code()) from exc
        while True:
            try:
                line = self._lines.get(timeout=timeout)
            except queue.Empty:
                raise WorkerTimeout(
                    f"worker did not answer {kind} within {timeout:.1f}s")
            if line is None:
                try:
                    self._process.wait(timeout=1.0)
                except Exception:
                    logger.debug("ignored exception", exc_info=True)
                raise WorkerCrashed(
                    f"worker exited while handling {kind} "
                    f"(exit {self._exit_code()})", self._exit_code())
            try:
                message = wp.decode(line)
            except wp.ProtocolError as exc:
                self.last_error = str(exc)
                raise WorkerError(f"invalid worker message: {exc}") from exc
            if message.get("id") not in ("", request_id):
                # A late answer to a cancelled request; keep reading.
                continue
            if message.get("type") == wp.ERROR:
                detail = str((message.get("payload") or {}).get("error") or "")
                raise WorkerError(detail or "worker error")
            return message.get("payload") or {}

    def capabilities(self) -> dict[str, Any]:
        return self.request(wp.CAPABILITIES, timeout=self.handshake_timeout)

    def load(self, model: dict[str, Any], config: dict[str, Any] | None = None) -> dict[str, Any]:
        return self.request(wp.LOAD, {"model": model, "config": config or {}},
                            timeout=self.handshake_timeout)

    def infer(self, payload: dict[str, Any]) -> dict[str, Any]:
        return self.request(wp.INFER, payload, timeout=self.infer_timeout)

    def cancel(self, request_id: str = "") -> dict[str, Any]:
        return self.request(wp.CANCEL, {"request_id": request_id},
                            timeout=self.handshake_timeout)

    def metrics(self) -> dict[str, Any]:
        return self.request(wp.METRICS, timeout=self.handshake_timeout)

    def unload(self) -> dict[str, Any]:
        return self.request(wp.UNLOAD, timeout=self.handshake_timeout)

    def close(self, timeout: float = 5.0) -> None:
        process = self._process
        if process is None:
            return
        if process.poll() is None:
            try:
                self.request(wp.SHUTDOWN, timeout=timeout)
            except WorkerError:
                logger.debug("ignored exception", exc_info=True)
        try:
            process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            process.terminate()
            try:
                process.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=2.0)
        self._process = None

    def _exit_code(self) -> int | None:
        return None if self._process is None else self._process.poll()

    def __enter__(self) -> "WorkerClient":
        self.start()
        return self

    def __exit__(self, *exc) -> None:
        self.close()
