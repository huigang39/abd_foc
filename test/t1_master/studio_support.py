from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import time
from typing import Any, Callable, Dict, Optional


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from shm_support import ShmClient

EXE_SUFFIX = ".exe" if os.name == "nt" else ""


class StudioClient:
    def __init__(self, shm_path: Path, pid: int, timeout: float = 15.0) -> None:
        self.shm_path = Path(shm_path)
        self.pid = pid
        self.timeout = timeout
        self._shm = ShmClient(self.shm_path, timeout=timeout)

    def close(self) -> None:
        self._shm.close()

    def raw_payload(self, raw_bytes: bytes, *, timeout: Optional[float] = None) -> Dict[str, Any]:
        is_err, out = self._shm.call_raw(raw_bytes, timeout=timeout)
        if is_err:
            return {"ok": False, "error": out.decode("utf-8", errors="replace")}
        return json.loads(out.decode("utf-8"))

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
        raw = json.dumps(body, ensure_ascii=False, allow_nan=False).encode("utf-8")
        reply = self.raw_payload(raw, timeout=timeout)
        if not allow_error and reply.get("ok") is not True:
            raise RuntimeError(f"RTStudio command {payload} failed: {reply}")
        return reply

    def inspect(self) -> Dict[str, Any]:
        return self.send({"cmd": "inspect"})

    def invoke(
        self,
        service: str,
        method: str,
        params: Optional[Dict[str, Any]] = None,
        *,
        allow_error: bool = False,
    ) -> Any:
        res = self.send(
            {"cmd": "invoke", "service": service, "method": method, "params": params or {}},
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
        self.pid: int = 0
        self.client: Optional[StudioClient] = None
        self.endpoint = work / "rtstudio" / "rtstudio-ui.shm"

    def new_client(self, timeout: float = 15.0) -> StudioClient:
        return StudioClient(self.endpoint, self.pid, timeout=timeout)

    def __enter__(self) -> "StudioSession":
        studio = self.bin_dir / f"rtstudio{EXE_SUFFIX}"
        if not studio.is_file():
            raise FileNotFoundError(studio)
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
                    probe = ShmClient(self.endpoint, timeout=5.0)
                    if probe.is_alive() and probe.server_pid() == self.pid:
                        probe.close()
                        self.client = self.new_client()
                        break
                    probe.close()
                except Exception:
                    pass
            time.sleep(0.05)
        if self.client is None:
            self.shutdown(force_kill=True)
            raise RuntimeError("RTStudio failed to publish shared-memory automation endpoint")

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
        interval: float = 0.08,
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
            if self.proc is not None and self.proc.poll() is None:
                try:
                    self.client.send(
                        {"cmd": "quit", "discard": force_kill},
                        allow_error=True,
                        timeout=1.5 if force_kill else 5.0,
                    )
                except Exception:
                    pass
            self.client.close()
            self.client = None
        if self.proc is not None:
            if force_kill and self.proc.poll() is None:
                try:
                    self.proc.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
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
