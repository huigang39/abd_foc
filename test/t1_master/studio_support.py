from __future__ import annotations

import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import threading
import time
from typing import Any, Callable, Dict, Optional


ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
MAX_LINE_BYTES = 32 * 1024 * 1024


class StudioClient:
    def __init__(self, port: int, pid: int, timeout: float = 15.0) -> None:
        self.port = port
        self.pid = pid
        self.timeout = timeout
        self._lock = threading.Lock()
        self._sock: Optional[socket.socket] = None
        self._buf = bytearray()

    def _ensure_connected(self) -> socket.socket:
        if self._sock is None:
            sock = socket.create_connection(("127.0.0.1", self.port), timeout=self.timeout)
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self._sock = sock
            self._buf.clear()
        return self._sock

    def close(self) -> None:
        with self._lock:
            if self._sock is not None:
                try:
                    self._sock.close()
                except OSError:
                    pass
                self._sock = None
                self._buf.clear()

    def raw_line(self, text: str, *, timeout: Optional[float] = None) -> Dict[str, Any]:
        limit = self.timeout if timeout is None else timeout
        deadline = time.monotonic() + limit
        payload = (text.rstrip("\r\n") + "\n").encode("utf-8")
        with self._lock:
            sock = self._ensure_connected()
            try:
                sock.settimeout(max(0.05, deadline - time.monotonic()))
                sock.sendall(payload)
                while True:
                    nl = self._buf.find(b"\n")
                    if nl != -1:
                        line = bytes(self._buf[:nl])
                        del self._buf[: nl + 1]
                        return json.loads(line.decode("utf-8"))
                    remaining = deadline - time.monotonic()
                    if remaining <= 0:
                        raise TimeoutError("RTStudio automation reply timed out")
                    sock.settimeout(remaining)
                    chunk = sock.recv(65536)
                    if not chunk:
                        raise RuntimeError("RTStudio automation socket closed")
                    self._buf.extend(chunk)
                    if len(self._buf) > MAX_LINE_BYTES:
                        raise RuntimeError("RTStudio automation reply exceeded limit")
            except Exception:
                try:
                    sock.close()
                except OSError:
                    pass
                self._sock = None
                self._buf.clear()
                raise

    def send(
        self,
        payload: Dict[str, Any],
        *,
        allow_error: bool = False,
        timeout: Optional[float] = None,
        include_pid: bool = True,
    ) -> Dict[str, Any]:
        body = dict(payload)
        if include_pid and "pid" not in body:
            body["pid"] = self.pid
        reply = self.raw_line(json.dumps(body, ensure_ascii=False, allow_nan=False), timeout=timeout)
        if not allow_error and reply.get("ok") is not True:
            raise RuntimeError(f"RTStudio command {payload} failed: {reply}")
        return reply

    def inspect(self) -> Dict[str, Any]:
        return self.send({"cmd": "inspect"})

    def rpc(self, service: str, method: str, params: Optional[Dict[str, Any]] = None, *, allow_error: bool = False) -> Any:
        res = self.send(
            {"cmd": "rpc", "service": service, "method": method, "params": params or {}},
            allow_error=allow_error,
        )
        if allow_error and res.get("ok") is not True:
            return res
        return res.get("result", res)

    def action(self, spec: Dict[str, Any], *, allow_error: bool = False) -> Dict[str, Any]:
        return self.send({"cmd": "action", "spec": spec}, allow_error=allow_error)

    def workspace(self, name: str) -> Dict[str, Any]:
        return self.send({"cmd": "navigate", "workspace": name})

    def modal(self, **kwargs: Any) -> Dict[str, Any]:
        return self.send({"cmd": "modal", **kwargs})

    def scope(self, op: str, *, allow_error: bool = False, **kwargs: Any) -> Dict[str, Any]:
        return self.send({"cmd": "scope", "op": op, **kwargs}, allow_error=allow_error)


class StudioSession:
    def __init__(
        self,
        bin_dir: Path,
        project: Path,
        work: Path,
        *,
        developer_mode: bool = True,
        smoke_seconds: int = 180,
    ) -> None:
        self.bin_dir = bin_dir
        self.project = project
        self.work = work
        self.developer_mode = developer_mode
        self.smoke_seconds = smoke_seconds
        self.proc: Optional[subprocess.Popen] = None
        self.port: int = 0
        self.pid: int = 0
        self.client: Optional[StudioClient] = None
        self.endpoint = work / "rtstudio" / "rtstudio-ui.json"

    def new_client(self, timeout: float = 15.0) -> StudioClient:
        return StudioClient(self.port, self.pid, timeout=timeout)

    def __enter__(self) -> "StudioSession":
        for tool in ("rtstudio", "rtlink", "rtcode", "rtscope"):
            if not (self.bin_dir / f"{tool}{EXE_SUFFIX}").is_file():
                raise FileNotFoundError(self.bin_dir / f"{tool}{EXE_SUFFIX}")
        studio = self.bin_dir / f"rtstudio{EXE_SUFFIX}"
        target = self.work / self.project.name
        target.write_bytes(self.project.read_bytes())

        env = os.environ.copy()
        env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
        env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
        for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "TEMP", "TMP", "TMPDIR"):
            env[key] = str(self.work)
        env["RTCODE_CATALOG_DIR"] = str(ROOT / "master" / "m2_rtcode" / "catalog")
        env["CODEX_HOME"] = str(self.work / "no-auth")

        cfg_dir = (
            (self.work / "Library" / "Application Support" / "rtstudio")
            if sys.platform == "darwin"
            else (self.work / "rtstudio")
        )
        cfg_dir.mkdir(parents=True, exist_ok=True)
        (cfg_dir / "preferences.json").write_text(
            json.dumps({"developerMode": self.developer_mode}),
            encoding="utf-8",
        )
        (cfg_dir / "tools.json").write_text(
            json.dumps(
                {
                    "rtcode": str(self.bin_dir / f"rtcode{EXE_SUFFIX}"),
                    "rtlink": str(self.bin_dir / f"rtlink{EXE_SUFFIX}"),
                    "rtscope": str(self.bin_dir / f"rtscope{EXE_SUFFIX}"),
                },
                ensure_ascii=False,
            ),
            encoding="utf-8",
        )

        options: Dict[str, Any] = dict(cwd=self.work, env=env, stdin=subprocess.DEVNULL)
        if os.name == "nt":
            startup = subprocess.STARTUPINFO()
            startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            startup.wShowWindow = subprocess.SW_HIDE
            options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)

        self.proc = subprocess.Popen(
            [studio, "--project", target, "--smoke-seconds", str(self.smoke_seconds)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            **options,
        )
        self.pid = self.proc.pid

        deadline = time.monotonic() + 30.0
        while time.monotonic() < deadline and self.proc.poll() is None:
            if self.endpoint.is_file() and self.endpoint.stat().st_size > 0:
                try:
                    info = json.loads(self.endpoint.read_bytes())
                    if info.get("pid") == self.pid and isinstance(info.get("port"), int):
                        self.port = info["port"]
                        self.client = self.new_client()
                        break
                except Exception:
                    pass
            time.sleep(0.1)
        if self.client is None:
            self.shutdown(force_kill=True)
            raise RuntimeError("RTStudio failed to publish automation endpoint")

        expected_name = self.project.name.removesuffix(".rtcode.json")
        self.until(
            lambda s: not s.get("booting") and s.get("projectName") == expected_name,
            timeout=90.0,
            desc="project boot",
        )
        return self

    def until(
        self,
        pred: Callable[[Dict[str, Any]], bool],
        *,
        timeout: float = 15.0,
        interval: float = 0.1,
        desc: str = "state",
    ) -> Dict[str, Any]:
        assert self.client is not None and self.proc is not None
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline and self.proc.poll() is None:
            last = self.client.inspect()
            if pred(last):
                return last
            time.sleep(interval)
        raise AssertionError(f"Timed out waiting for RTStudio {desc}: {last}")

    def shutdown(self, *, force_kill: bool = False) -> Optional[int]:
        if self.client is not None:
            if not force_kill and self.proc is not None and self.proc.poll() is None:
                try:
                    self.client.send({"cmd": "quit"}, allow_error=True, timeout=5.0)
                except Exception:
                    pass
            self.client.close()
            self.client = None
        if self.proc is not None:
            if force_kill and self.proc.poll() is None:
                self.proc.kill()
            if self.proc.poll() is None:
                try:
                    self.proc.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
            return self.proc.returncode
        return None

    def __exit__(self, exc_type, exc, tb) -> None:
        self.shutdown(force_kill=exc_type is not None)
