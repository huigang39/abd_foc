from __future__ import annotations

from collections import deque
import json
from pathlib import Path
from queue import Empty, Queue
import socket
import subprocess
from threading import Thread
import time
from typing import Any, Sequence


MAX_REPLY_BYTES = 32 * 1024 * 1024
SDO_BUSY_MESSAGES = {"设备参数正在读写, 请稍后重试", "设备正在读写, 请稍后重试"}


class JsonRpcClient:
    def __init__(self, port: int, timeout: float = 15.0) -> None:
        self.port = port
        self.timeout = timeout
        self._id = 0

    def call_sdo(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        deadline = time.monotonic() + 3.0
        while True:
            doc = self.call(method, params, allow_error=True)
            error = doc.get("error")
            if error is None:
                return doc
            if error.get("message") not in SDO_BUSY_MESSAGES or time.monotonic() >= deadline:
                raise RuntimeError(f"RPC {method} failed: {error}")
            time.sleep(0.03)

    def call(self, method: str, params: dict[str, Any] | None = None, *,
             allow_error: bool = False, timeout: float | None = None) -> dict[str, Any]:
        self._id += 1
        request = {"jsonrpc": "2.0", "id": self._id, "method": method, "params": params or {}}
        payload = (json.dumps(request, ensure_ascii=False, allow_nan=False) + "\n").encode()
        limit = self.timeout if timeout is None else timeout
        deadline = time.monotonic() + limit
        with socket.create_connection(("127.0.0.1", self.port), timeout=limit) as sock:
            sock.sendall(payload)
            buf = bytearray()
            while True:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError(f"RPC {method} timed out")
                sock.settimeout(remaining)
                chunk = sock.recv(65536)
                if not chunk:
                    raise RuntimeError(f"RPC {method} closed before reply")
                line, separator, _ = chunk.partition(b"\n")
                buf.extend(line)
                if len(buf) > MAX_REPLY_BYTES:
                    raise RuntimeError(f"RPC {method} reply exceeded {MAX_REPLY_BYTES} bytes")
                if separator:
                    break
        reply = json.loads(buf)
        if not isinstance(reply, dict) or reply.get("id") != self._id:
            raise RuntimeError(f"RPC {method} reply ID mismatch")
        if reply.get("error") is not None:
            if not allow_error:
                raise RuntimeError(f"RPC {method} failed: {reply['error']}")
        elif "result" not in reply:
            raise RuntimeError(f"RPC {method} reply has no result")
        return reply

    def result(self, method: str, params: dict[str, Any] | None = None) -> Any:
        if method.startswith("sdo."):
            return self.call_sdo(method, params)["result"]
        is_feedback = method == "device.query" and (params or {}).get("view") == "feedback"
        timeout = 1.0 if is_feedback else None
        return self.call(method, params, timeout=timeout)["result"]


def stop_daemon(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        try:
            proc.wait(timeout=0.5)
        except subprocess.TimeoutExpired:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)
    if proc.stdout is not None:
        proc.stdout.close()


def spawn_daemon(cmd: Sequence[object], env: dict[str, str], cwd: Path, label: str,
                 timeout: float = 15.0) -> tuple[subprocess.Popen, int]:
    proc = subprocess.Popen(
        [str(c) for c in cmd], cwd=cwd, env=env, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, encoding="utf-8", errors="replace",
    )
    ready = Queue()
    tail = deque(maxlen=6)

    def drain_output() -> None:
        announced = False
        try:
            for line in proc.stdout:
                if announced:
                    continue
                tail.append(line.strip()[:512])
                try:
                    info = json.loads(line)
                except ValueError:
                    continue
                if not isinstance(info, dict):
                    continue
                port = info.get("port")
                if info.get("ready") and type(port) is int and 0 < port <= 65535:
                    ready.put(port)
                    announced = True
        finally:
            if not announced:
                ready.put(None)

    reader = Thread(target=drain_output, daemon=True)
    reader.start()
    try:
        try:
            port = ready.get(timeout=timeout)
        except Empty as error:
            raise TimeoutError(f"{label} startup exceeded {timeout:g} s") from error
        if port is None:
            raise RuntimeError(f"{label} exited before ready: {' | '.join(tail)}")
        return proc, port
    except BaseException:
        stop_daemon(proc)
        reader.join(timeout=1)
        raise
