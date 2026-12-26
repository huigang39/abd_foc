from __future__ import annotations

from collections import deque
import ctypes
import json
import mmap
import os
from pathlib import Path
import struct
import subprocess
import threading
from threading import Thread
import time
from typing import Any, Callable, Optional, Sequence


SHM_CMD_MAGIC = 0x525453484D434D44
SHM_VERSION = 2
CMD_HEADER_BYTES = 256
DEFAULT_PROGRESS_CAP = 4096
DEFAULT_REQ_CAP = 8 * 1024 * 1024
DEFAULT_RESP_CAP = 16 * 1024 * 1024

CMD_STATE_IDLE = 0
CMD_STATE_READY = 1
CMD_STATE_RUNNING = 2
CMD_STATE_DONE = 3

HEADER_STRUCT = struct.Struct("<QIIIIIIIIQQQQIIIIIIQQ")

SDO_BUSY_MESSAGES = {"设备参数正在读写, 请稍后重试", "设备正在读写, 请稍后重试"}

_PATH_LOCKS_GUARD = threading.Lock()
_PATH_LOCKS: dict[str, threading.Lock] = {}


def _path_lock(path: Path) -> threading.Lock:
    key = os.path.normcase(os.path.abspath(str(path)))
    with _PATH_LOCKS_GUARD:
        lock = _PATH_LOCKS.get(key)
        if lock is None:
            lock = threading.Lock()
            _PATH_LOCKS[key] = lock
        return lock


def is_pid_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    if os.name == "nt":
        kernel32 = ctypes.windll.kernel32
        handle = kernel32.OpenProcess(0x1000, 0, int(pid))
        if not handle:
            return ctypes.get_last_error() == 5
        try:
            code = ctypes.c_ulong(0)
            ok = kernel32.GetExitCodeProcess(handle, ctypes.byref(code))
            return bool(ok) and code.value == 259
        finally:
            kernel32.CloseHandle(handle)
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    except OSError:
        return False


class _WinDoorbell:
    def __init__(self, tag: int, create: bool = False) -> None:
        self._req = None
        self._rsp = None
        if os.name != "nt" or tag <= 0:
            return
        kernel32 = ctypes.windll.kernel32
        kernel32.CreateEventW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_wchar_p]
        kernel32.CreateEventW.restype = ctypes.c_void_p
        kernel32.OpenEventW.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_wchar_p]
        kernel32.OpenEventW.restype = ctypes.c_void_p
        kernel32.SetEvent.argtypes = [ctypes.c_void_p]
        kernel32.SetEvent.restype = ctypes.c_int
        kernel32.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        kernel32.WaitForSingleObject.restype = ctypes.c_uint32
        kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
        kernel32.CloseHandle.restype = ctypes.c_int
        self._k32 = kernel32
        req_name = f"Local\\rt_shm_req_{tag:016x}"
        rsp_name = f"Local\\rt_shm_rsp_{tag:016x}"
        if create:
            self._req = kernel32.CreateEventW(None, 0, 0, req_name)
            self._rsp = kernel32.CreateEventW(None, 0, 0, rsp_name)
        else:
            access = 0x00100002
            self._req = kernel32.OpenEventW(access, 0, req_name)
            self._rsp = kernel32.OpenEventW(access, 0, rsp_name)

    def notify_server(self) -> None:
        if self._req:
            self._k32.SetEvent(self._req)

    def notify_client(self) -> None:
        if self._rsp:
            self._k32.SetEvent(self._rsp)

    def wait_client(self, max_wait_s: float) -> None:
        if self._rsp:
            ms = max(1, int(max_wait_s * 1000.0))
            self._k32.WaitForSingleObject(self._rsp, ms)
        else:
            time.sleep(min(max_wait_s, 0.0005))

    def wait_server(self, max_wait_s: float) -> None:
        if self._req:
            ms = max(1, int(max_wait_s * 1000.0))
            self._k32.WaitForSingleObject(self._req, ms)
        else:
            time.sleep(min(max_wait_s, 0.0005))

    def close(self) -> None:
        if self._req:
            self._k32.CloseHandle(self._req)
            self._req = None
        if self._rsp:
            self._k32.CloseHandle(self._rsp)
            self._rsp = None


class ShmClient:
    def __init__(self, shm_path: Path | str, timeout: float = 15.0) -> None:
        self.path = Path(shm_path)
        self.timeout = timeout
        self._lock = _path_lock(self.path)
        self._fh: Optional[Any] = None
        self._mm: Optional[mmap.mmap] = None
        self._doorbell: Optional[_WinDoorbell] = None
        self._progress_cap = 0
        self._req_cap = 0
        self._resp_cap = 0
        self._event_tag = 0
        self._open_mapping()

    def _open_mapping(self) -> None:
        if self._mm is not None:
            return
        if not self.path.is_file():
            raise FileNotFoundError(f"共享内存文件不存在: {self.path}")
        size = self.path.stat().st_size
        if size < CMD_HEADER_BYTES:
            raise RuntimeError(f"共享内存文件尺寸过小: {size}")
        fh = open(self.path, "r+b")
        try:
            mm = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_WRITE)
        except Exception:
            fh.close()
            raise
        magic, version, _alive, _pid, prog_cap, req_cap, resp_cap = struct.unpack_from("<QIIIIII", mm, 0)
        if magic != SHM_CMD_MAGIC or version != SHM_VERSION:
            mm.close()
            fh.close()
            raise RuntimeError(f"共享内存魔数或版本不匹配: {self.path}")
        expected = CMD_HEADER_BYTES + prog_cap + req_cap + resp_cap
        if size < expected:
            mm.close()
            fh.close()
            raise RuntimeError(f"共享内存容量不完整: {size} < {expected}")
        (tag,) = struct.unpack_from("<Q", mm, 104)
        self._fh = fh
        self._mm = mm
        self._progress_cap = prog_cap
        self._req_cap = req_cap
        self._resp_cap = resp_cap
        self._event_tag = tag
        self._doorbell = _WinDoorbell(tag, create=False)

    def close(self) -> None:
        with self._lock:
            if self._doorbell is not None:
                self._doorbell.close()
                self._doorbell = None
            if self._mm is not None:
                try:
                    self._mm.close()
                except Exception:
                    pass
                self._mm = None
            if self._fh is not None:
                try:
                    self._fh.close()
                except Exception:
                    pass
                self._fh = None

    def server_pid(self) -> int:
        self._open_mapping()
        assert self._mm is not None
        (pid,) = struct.unpack_from("<I", self._mm, 16)
        return int(pid)

    def is_alive(self) -> bool:
        try:
            self._open_mapping()
        except Exception:
            return False
        assert self._mm is not None
        magic, version, alive, pid = struct.unpack_from("<QIII", self._mm, 0)
        return magic == SHM_CMD_MAGIC and version == SHM_VERSION and alive != 0 and is_pid_alive(pid)

    def call_raw(self, req_bytes: bytes, *, timeout: Optional[float] = None) -> tuple[bool, bytes]:
        limit = self.timeout if timeout is None else timeout
        deadline = time.monotonic() + limit
        with self._lock:
            self._open_mapping()
            mm = self._mm
            assert mm is not None
            if len(req_bytes) > self._req_cap:
                raise RuntimeError(f"共享内存请求超出上限: {len(req_bytes)} > {self._req_cap}")
            lease_ms = int(limit * 1000.0) + 5000
            while True:
                if not self.is_alive():
                    raise RuntimeError("共享内存服务未运行或已退出")
                cur_lock, cur_state, cur_lease = struct.unpack_from("<IIQ", mm, 32)
                now_ms = int(time.time() * 1000)
                if cur_lock == 0 and cur_state == CMD_STATE_IDLE:
                    struct.pack_into("<I", mm, 32, 1)
                    struct.pack_into("<Q", mm, 40, now_ms + lease_ms)
                    break
                if cur_lock != 0 and cur_state != CMD_STATE_RUNNING and 0 < cur_lease < now_ms:
                    struct.pack_into("<IIQ", mm, 32, 1, CMD_STATE_IDLE, now_ms + lease_ms)
                    break
                if time.monotonic() >= deadline:
                    raise TimeoutError("等待共享内存信箱锁超时")
                time.sleep(0.001)

            req_offset = CMD_HEADER_BYTES + self._progress_cap
            resp_offset = req_offset + self._req_cap
            struct.pack_into("<II", mm, 84, 0, 0)
            if req_bytes:
                mm[req_offset : req_offset + len(req_bytes)] = req_bytes
            (prev_seq,) = struct.unpack_from("<Q", mm, 56)
            my_seq = max(1, (prev_seq + 1) & 0xFFFFFFFFFFFFFFFF)
            struct.pack_into("<Q", mm, 56, my_seq)
            struct.pack_into("<I", mm, 72, len(req_bytes))
            struct.pack_into("<I", mm, 36, CMD_STATE_READY)
            if self._doorbell is not None:
                self._doorbell.notify_server()

            spins = 0
            while True:
                (state,) = struct.unpack_from("<I", mm, 36)
                (resp_seq,) = struct.unpack_from("<Q", mm, 64)
                if state == CMD_STATE_DONE and resp_seq == my_seq:
                    resp_len, resp_is_err = struct.unpack_from("<II", mm, 76)
                    copy_len = min(int(resp_len), self._resp_cap)
                    out = bytes(mm[resp_offset : resp_offset + copy_len]) if copy_len > 0 else b""
                    struct.pack_into("<I", mm, 36, CMD_STATE_IDLE)
                    struct.pack_into("<I", mm, 32, 0)
                    return (resp_is_err != 0), out
                if not self.is_alive():
                    struct.pack_into("<II", mm, 32, 0, CMD_STATE_IDLE)
                    raise RuntimeError("共享内存服务在执行期间退出")
                now = time.monotonic()
                if now >= deadline:
                    (cur_st,) = struct.unpack_from("<I", mm, 36)
                    if cur_st in (CMD_STATE_READY, CMD_STATE_DONE):
                        struct.pack_into("<II", mm, 32, 0, CMD_STATE_IDLE)
                    else:
                        struct.pack_into("<I", mm, 32, 2)
                    raise TimeoutError("共享内存命令调用超时")
                spins += 1
                if spins > 24:
                    rem = max(0.0005, min(0.002, deadline - now))
                    if self._doorbell is not None:
                        self._doorbell.wait_client(rem)
                    else:
                        time.sleep(rem)

    def call(
        self,
        action: str,
        params: Optional[dict[str, Any]] = None,
        *,
        allow_error: bool = False,
        timeout: Optional[float] = None,
    ) -> dict[str, Any]:
        req = {"action": action, "params": params if params is not None else {}}
        payload = json.dumps(req, ensure_ascii=False, allow_nan=False).encode("utf-8")
        is_err, out = self.call_raw(payload, timeout=timeout)
        if is_err:
            msg = out.decode("utf-8", errors="replace")
            if not allow_error:
                raise RuntimeError(f"SHM {action} failed: {msg}")
            return {"ok": False, "error": {"message": msg}}
        val = json.loads(out.decode("utf-8")) if out else None
        return {"ok": True, "result": val}

    def call_sdo(self, action: str, params: Optional[dict[str, Any]] = None) -> dict[str, Any]:
        deadline = time.monotonic() + 3.0
        while True:
            doc = self.call(action, params, allow_error=True)
            error = doc.get("error")
            if error is None:
                return doc
            if error.get("message") not in SDO_BUSY_MESSAGES or time.monotonic() >= deadline:
                raise RuntimeError(f"SHM {action} failed: {error}")
            time.sleep(0.03)

    def result(self, action: str, params: Optional[dict[str, Any]] = None) -> Any:
        if action.startswith("sdo."):
            return self.call_sdo(action, params)["result"]
        is_feedback = action == "device.query" and (params or {}).get("view") == "feedback"
        timeout = 1.0 if is_feedback else None
        return self.call(action, params, timeout=timeout)["result"]


class ShmMockServer:
    def __init__(
        self,
        shm_path: Path | str,
        handler: Callable[[str, dict[str, Any]], Any],
        *,
        req_cap: int = 65536,
        resp_cap: int = 65536,
    ) -> None:
        self.path = Path(shm_path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._handler = handler
        self._progress_cap = DEFAULT_PROGRESS_CAP
        self._req_cap = req_cap
        self._resp_cap = resp_cap
        total = CMD_HEADER_BYTES + self._progress_cap + self._req_cap + self._resp_cap
        with open(self.path, "wb") as fh:
            fh.truncate(total)
        self._fh = open(self.path, "r+b")
        self._mm = mmap.mmap(self._fh.fileno(), total, access=mmap.ACCESS_WRITE)
        tag = (os.getpid() << 32) ^ (int(time.time() * 1000) & 0xFFFFFFFF) ^ id(self)
        tag &= 0xFFFFFFFFFFFFFFFF
        if tag == 0:
            tag = 1
        self._doorbell = _WinDoorbell(tag, create=True)
        now_ms = int(time.time() * 1000)
        HEADER_STRUCT.pack_into(
            self._mm,
            0,
            SHM_CMD_MAGIC,
            SHM_VERSION,
            1,
            os.getpid(),
            self._progress_cap,
            self._req_cap,
            self._resp_cap,
            0,
            CMD_STATE_IDLE,
            0,
            now_ms,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            2,
            tag,
        )
        self._stop = threading.Event()
        self._thread = Thread(target=self._loop, daemon=True)
        self._thread.start()

    def _loop(self) -> None:
        req_offset = CMD_HEADER_BYTES + self._progress_cap
        resp_offset = req_offset + self._req_cap
        while not self._stop.is_set():
            (state,) = struct.unpack_from("<I", self._mm, 36)
            if state != CMD_STATE_READY:
                self._doorbell.wait_server(0.002)
                continue
            struct.pack_into("<I", self._mm, 36, CMD_STATE_RUNNING)
            (seq,) = struct.unpack_from("<Q", self._mm, 56)
            (req_len,) = struct.unpack_from("<I", self._mm, 72)
            raw = bytes(self._mm[req_offset : req_offset + req_len])
            try:
                parsed = json.loads(raw.decode("utf-8"))
                out_val = self._handler(parsed["action"], parsed.get("params") or {})
                payload = json.dumps(out_val, ensure_ascii=False).encode("utf-8")
                is_err = 0
            except Exception as exc:
                payload = str(exc).encode("utf-8")
                is_err = 1
            if payload:
                self._mm[resp_offset : resp_offset + len(payload)] = payload
            struct.pack_into("<II", self._mm, 76, len(payload), is_err)
            struct.pack_into("<Q", self._mm, 64, seq)
            (cur_lock,) = struct.unpack_from("<I", self._mm, 32)
            if cur_lock == 2:
                struct.pack_into("<II", self._mm, 32, 0, CMD_STATE_IDLE)
            else:
                struct.pack_into("<I", self._mm, 36, CMD_STATE_DONE)
                self._doorbell.notify_client()

    def close(self) -> None:
        self._stop.set()
        if self._mm is not None:
            struct.pack_into("<I", self._mm, 12, 0)
        self._doorbell.notify_server()
        self._doorbell.notify_client()
        self._thread.join(timeout=1.0)
        self._doorbell.close()
        if self._mm is not None:
            self._mm.close()
            self._mm = None
        if self._fh is not None:
            self._fh.close()
            self._fh = None


def stop_daemon(proc: subprocess.Popen, client: Optional[ShmClient] = None) -> None:
    if client is not None:
        client.close()
    if proc.poll() is None:
        try:
            proc.wait(timeout=0.6)
        except subprocess.TimeoutExpired:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)
    if proc.stdout is not None:
        proc.stdout.close()


def spawn_shm_daemon(
    cmd: Sequence[object],
    shm_path: Path,
    env: dict[str, str],
    cwd: Path,
    label: str,
    timeout: float = 15.0,
) -> tuple[subprocess.Popen, ShmClient]:
    shm_path.parent.mkdir(parents=True, exist_ok=True)
    if shm_path.exists():
        try:
            shm_path.unlink()
        except OSError:
            pass
    proc = subprocess.Popen(
        [str(c) for c in cmd],
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    tail: deque[str] = deque(maxlen=6)

    def drain_output() -> None:
        try:
            assert proc.stdout is not None
            for line in proc.stdout:
                stripped = line.strip()
                if stripped:
                    tail.append(stripped[:512])
        except Exception:
            pass

    reader = Thread(target=drain_output, daemon=True)
    reader.start()
    try:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if shm_path.is_file() and shm_path.stat().st_size >= CMD_HEADER_BYTES:
                try:
                    client = ShmClient(shm_path)
                    if client.is_alive() and client.server_pid() == proc.pid:
                        return proc, client
                    client.close()
                except Exception:
                    pass
            if proc.poll() is not None:
                raise RuntimeError(f"{label} exited before SHM ready: {' | '.join(tail)}")
            time.sleep(0.02)
        raise TimeoutError(f"{label} SHM mailbox did not become alive within {timeout:g} s")
    except BaseException:
        stop_daemon(proc)
        reader.join(timeout=1)
        raise
