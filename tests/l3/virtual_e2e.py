from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
from typing import Any, Dict, Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


class JsonRpcClient:
    def __init__(self, port: int, timeout: float = 15.0) -> None:
        self.port = port
        self.timeout = timeout
        self._id = 0

    def call_sdo(self, method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        deadline = time.monotonic() + 3.0
        while True:
            doc = self.call(method, params, allow_error=True)
            err = doc.get("error")
            if err is None:
                return doc
            if "正在读写" in str(err.get("message", "")) and time.monotonic() < deadline:
                time.sleep(0.03)
                continue
            raise AssertionError(f"RPC {method} failed unexpectedly: {err}")

    def call(self, method: str, params: Optional[Dict[str, Any]] = None, *, allow_error: bool = False) -> Dict[str, Any]:
        self._id += 1
        req = {"jsonrpc": "2.0", "id": self._id, "method": method, "params": params or {}}
        payload = (json.dumps(req, ensure_ascii=False) + "\n").encode("utf-8")
        with socket.create_connection(("127.0.0.1", self.port), timeout=self.timeout) as sock:
            sock.settimeout(self.timeout)
            sock.sendall(payload)
            buf = b""
            while b"\n" not in buf:
                chunk = sock.recv(65536)
                if not chunk:
                    raise RuntimeError(f"RPC {method} connection closed before reply")
                buf += chunk
        line = buf.split(b"\n", 1)[0].decode("utf-8", errors="replace")
        doc = json.loads(line)
        if not allow_error and "error" in doc and doc["error"] is not None:
            raise AssertionError(f"RPC {method} failed unexpectedly: {doc['error']}")
        return doc


def spawn_daemon(cmd: Sequence[object], env: Dict[str, str], cwd: Path, label: str) -> tuple[subprocess.Popen, int]:
    proc = subprocess.Popen(
        [str(c) for c in cmd],
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    deadline = time.monotonic() + 15.0
    assert proc.stdout is not None
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            err = proc.stderr.read() if proc.stderr else ""
            raise RuntimeError(f"{label} exited prematurely ({proc.returncode}): {err}")
        line = proc.stdout.readline()
        if line.strip().startswith("{"):
            info = json.loads(line)
            if info.get("ready") and isinstance(info.get("port"), int):
                return proc, int(info["port"])
    proc.kill()
    raise RuntimeError(f"Timed out waiting for {label} ready banner")


def wait_until(fn, timeout: float = 10.0, interval: float = 0.05, desc: str = "condition"):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        last = fn()
        if last:
            return last
        time.sleep(interval)
    raise AssertionError(f"Timed out waiting for {desc} (last={last})")


def run_sil_e2e(bin_dir: Path, project_path: Path) -> None:
    rtcode = bin_dir / f"rtcode{EXE_SUFFIX}"
    rtlink = bin_dir / f"rtlink{EXE_SUFFIX}"
    rtscope = bin_dir / f"rtscope{EXE_SUFFIX}"
    for exe in (rtcode, rtlink, rtscope):
        if not exe.is_file():
            raise FileNotFoundError(f"Missing binary: {exe}")

    with tempfile.TemporaryDirectory(prefix="abd-sil-e2e-") as tmp:
        work = Path(tmp)
        env = os.environ.copy()
        env.setdefault("PYTHONUTF8", "1")
        for key in ("TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME"):
            env[key] = str(work)

        subprocess.run(
            [str(rtcode), "profile", "--project", str(project_path), "--output", str(work), "--quiet"],
            cwd=ROOT,
            env=env,
            check=True,
            timeout=60,
        )
        link_profile = next(work.glob("*.rtlink.json"))
        scope_profile = next(work.glob("*.rtscope.json"))

        scope_proc = None
        link_proc = None
        try:
            scope_proc, scope_port = spawn_daemon([rtscope, "daemon", "--port", "0"], env, work, "rtscope")
            link_proc, link_port = spawn_daemon(
                [rtlink, "daemon", "--port", "0", "--profile", link_profile, "--scope-port", str(scope_port)],
                env,
                work,
                "rtlink",
            )
            scope = JsonRpcClient(scope_port)
            link = JsonRpcClient(link_port)

            scope.call("scope.load_profile", {"path": str(scope_profile)})

            link.call("conn.set", {"transport": "virtual", "sampleHz": 200.0})
            link.call("test.virtual_config", {"calibrationTicks": 6})
            conn_res = link.call("conn.connect", {"deviceSn": "SIL-E2E-001"})["result"]
            assert conn_res["connected"] is True, conn_res

            last_fast: Dict[str, Any] = {}

            def poll_live_telemetry() -> Optional[Dict[str, Any]]:
                nonlocal last_fast
                st = link.call("state.fast")["result"]
                last_fast = st or {}
                if (
                    last_fast.get("actualSampleHz", 0) > 10.0
                    and last_fast.get("txpdoValues", {}).get("bus_voltage_v", 0) > 40.0
                ):
                    return last_fast
                return None

            try:
                fast = wait_until(
                    poll_live_telemetry,
                    timeout=5.0,
                    desc="live virtual telemetry stream",
                )
            except AssertionError as err:
                diag = {
                    "connected": last_fast.get("connected"),
                    "transport": last_fast.get("transport"),
                    "actualSampleHz": last_fast.get("actualSampleHz"),
                    "busVoltageV": (last_fast.get("txpdoValues") or {}).get("bus_voltage_v"),
                    "recentLogs": (last_fast.get("logs") or [])[:5],
                }
                raise AssertionError(f"{err} | diag={json.dumps(diag, ensure_ascii=False)}") from None
            assert abs(fast["txpdoValues"]["bus_voltage_v"] - 48.0) < 1.0
            assert int(fast["txpdoValues"]["statusword"]) == 0x21
            print("PASS [1/5] Connect & seqlock-v4 handshake + live telemetry", flush=True)

            full = link.call_sdo("sdo.refresh")["result"]
            entries = {e["id"]: e for e in full["sdoEntries"]}
            assert len(entries) >= 10, f"expected >=10 virtual SDO entries, got {len(entries)}"
            assert entries["param.4310"]["writable"] is True

            full = link.call_sdo("sdo.write", {"key": "param.4310", "value": 2.75})["result"]
            e_kp = next(e for e in full["sdoEntries"] if e["id"] == "param.4310")
            assert abs(e_kp["value"] - 2.75) < 1e-4 and e_kp["modified"] is True, e_kp

            full = link.call_sdo("sdo.save_flash")["result"]
            e_kp = next(e for e in full["sdoEntries"] if e["id"] == "param.4310")
            assert abs(e_kp["savedValue"] - 2.75) < 1e-4 and e_kp["modified"] is False, e_kp

            link.call_sdo("sdo.write", {"key": "param.4320", "value": 88.0})

            link.call("conn.reboot")
            time.sleep(0.15)
            wait_until(
                lambda: link.call("test.virtual_state")["result"]["boot"] >= 2,
                timeout=4.0,
                desc="virtual actuator reboot",
            )
            full = link.call_sdo("sdo.refresh")["result"]
            entries = {e["id"]: e for e in full["sdoEntries"]}
            assert abs(entries["param.4310"]["value"] - 2.75) < 1e-4, entries["param.4310"]
            assert abs(entries["param.4310"]["savedValue"] - 2.75) < 1e-4
            assert abs(entries["param.4320"]["value"] - 15.0) < 1e-4, entries["param.4320"]

            full = link.call_sdo("sdo.restore_defaults")["result"]
            entries = {e["id"]: e for e in full["sdoEntries"]}
            assert abs(entries["param.4310"]["value"] - 0.8) < 1e-4
            link.call_sdo("sdo.save_flash")
            print("PASS [2/5] SDO read/write/save/reboot persistence & restore defaults", flush=True)

            link.call("workflow.start", {"id": "electrical_zero"})
            wf = wait_until(
                lambda: next(
                    (
                        w
                        for w in link.call("state.fast")["result"]["workflows"]
                        if w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
                    ),
                    None,
                ),
                timeout=6.0,
                desc="electrical_zero pending_confirm",
            )
            assert wf["scatterCount"] > 0, wf
            link.call("workflow.confirm", {"id": "electrical_zero"})
            wait_until(
                lambda: (
                    st
                    if (st := link.call("test.virtual_state")["result"])["completedCalibrations"] & 1 == 1
                    and st["pendingConfirmStage"] == 0
                    else None
                ),
                timeout=5.0,
                desc="electrical_zero commit confirmation",
            )
            link.call("test.virtual_config", {"calibrationTicks": 40})
            link.call("workflow.start", {"id": "encoder_joint", "variant": "motor"})
            time.sleep(0.1)
            link.call("workflow.discard", {"id": "encoder_joint"})
            wait_until(
                lambda: (
                    (st := link.call("state.fast")["result"])["disableAvailable"] is False
                    and any(w["id"] == "encoder_joint" and w["phase"] == "idle" for w in st["workflows"])
                ),
                timeout=4.0,
                desc="encoder_joint discard settles",
            )
            print("PASS [3/5] Calibration full flow (start -> scatter -> confirm -> commit) & discard", flush=True)

            link.call("conn.toggle_enable")
            wait_until(lambda: link.call("state.fast")["result"]["enabled"] is True, timeout=4.0, desc="drive enable")
            link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 2.5}})
            wait_until(
                lambda: link.call("state.fast")["result"]["txpdoValues"].get("output_speed_rad_s", 0.0) > 1.0,
                timeout=4.0,
                desc="virtual motor velocity response",
            )

            link.call("test.inject_fault", {"faultBits": 8, "errorCode": 0x3220, "persistent": True})
            wait_until(
                lambda: (
                    (st := link.call("state.fast")["result"])["enabled"] is False
                    and int(st["txpdoValues"].get("fault_bits", 0)) == 8
                ),
                timeout=4.0,
                desc="fault revokes enable",
            )
            rejected = link.call("conn.clear_fault", allow_error=True)
            assert "error" in rejected and rejected["error"] is not None, "expected persistent fault clear to fail"

            link.call("test.clear_condition")
            link.call("conn.clear_fault")
            st = link.call("state.fast")["result"]
            assert int(st["txpdoValues"].get("fault_bits", -1)) == 0
            assert int(st["txpdoValues"].get("statusword", 0)) == 0x21
            print("PASS [4/5] Fault injection (persistent & transient), enable revoke, and 6->128->6 clear", flush=True)

            scope.call("scope.clear")
            link.call("conn.toggle_enable")
            wait_until(lambda: link.call("state.fast")["result"]["enabled"] is True, timeout=4.0, desc="re-enable")
            link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
            link.call("waveform.set", {"channel": "target", "patch": {"shape": "sine", "amplitude": 2.0, "frequencyHz": 3.0}})
            link.call("waveform.toggle", {"running": True})
            diag = wait_until(
                lambda: (
                    d
                    if (d := scope.call("scope.diagnostics")["result"])["bufferedRows"] >= 40
                    and (sp := d["channelStats"].get("output_speed_rad_s"))
                    and (sp["max"] - sp["min"]) > 0.5
                    and (iq := d["channelStats"].get("iq_a"))
                    and (iq["max"] - iq["min"]) > 0.1
                    else None
                ),
                timeout=6.0,
                desc="rtscope live waveform response",
            )
            assert diag["sampleSeq"] >= 40

            link.call("control.tune", {"values": {"velocity_kp": 1.75}})
            wait_until(
                lambda: any(
                    p["id"] == "param.4310" and abs(p["active"] - 1.75) < 1e-4
                    for p in link.call("test.virtual_state")["result"]["params"]
                ),
                timeout=4.0,
                desc="PDO online tuning writeback",
            )

            scope.call("scope.action", {"action": "toggle_pause"})
            scope.call("scope.action", {"action": "set_window_s", "windowS": 1.5})
            scope.call("scope.action", {"action": "set_scale_mode", "scaleMode": "single"})
            scope.call("scope.action", {"action": "set_trigger_mode", "mode": "normal"})
            scope.call("scope.action", {"action": "set_trigger_channel", "channel": "iq_a"})
            scope.call("scope.action", {"action": "set_trigger_level", "level": 0.2})
            scope.call("scope.action", {"action": "set_trigger_edge", "edge": "rising"})
            d2 = scope.call("scope.diagnostics")["result"]
            assert d2["paused"] is True and abs(d2["windowS"] - 1.5) < 1e-6 and d2["scaleMode"] == "single", d2
            assert d2["trigger"]["mode"] == "normal" and d2["trigger"]["channel"] == "iq_a", d2["trigger"]
            scope.call("scope.action", {"action": "toggle_pause"})
            print(
                f"PASS [5/5] rtscope stream ({diag['bufferedRows']} rows), waveform/PDO tuning & scope controls",
                flush=True,
            )

            link.call("waveform.toggle", {"running": False})
            link.call("conn.disable")
            link.call("conn.disconnect")
            assert link.call("state.fast")["result"]["connected"] is False
            link.call("server.shutdown", allow_error=True)
            scope.call("server.shutdown", allow_error=True)
        finally:
            for proc in (link_proc, scope_proc):
                if proc is not None and proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        proc.kill()
    print(f"PASS L3 headless SIL E2E ({project_path.parent.name})", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="L3 无头虚拟执行器全链路 SIL E2E 测试")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args()
    run_sil_e2e(args.bin_dir.resolve(), args.project.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
