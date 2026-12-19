from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from typing import Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


def run(bin_dir: Path, project: Path, work: Path) -> None:
    for tool in ("rtstudio", "rtlink", "rtcode", "rtscope"):
        if not (bin_dir / f"{tool}{EXE_SUFFIX}").is_file():
            raise FileNotFoundError(bin_dir / f"{tool}{EXE_SUFFIX}")
    studio = bin_dir / f"rtstudio{EXE_SUFFIX}"
    target = work / project.name
    target.write_bytes(project.read_bytes())

    env = os.environ.copy()
    env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "TEMP", "TMP", "TMPDIR"):
        env[key] = str(work)

    options = dict(cwd=work, env=env, stdin=subprocess.DEVNULL)
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    endpoint = work / "rtstudio" / "rtstudio-ui.json"

    def cmd(*args: str):
        if app.poll() is not None or json.loads(endpoint.read_bytes())["pid"] != app.pid:
            raise RuntimeError("Lost isolated RTStudio session")
        out = subprocess.check_output([studio, *args, "--json"], timeout=15, **options)
        return json.loads(out)

    def rpc(service: str, method: str, params: Optional[dict] = None):
        payload = json.dumps(params or {})
        deadline = time.monotonic() + 3.0
        while True:
            res = cmd("rpc", service, method, payload)
            if res.get("ok") is not False and "error" not in res:
                return res.get("result", res)
            if method.startswith("sdo.") and "正在读写" in str(res.get("error", "")) and time.monotonic() < deadline:
                time.sleep(0.05)
                continue
            raise AssertionError((service, method, res))

    def until(pred, timeout: float = 12.0, desc: str = "state"):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline and app.poll() is None:
            time.sleep(0.15)
            if endpoint.is_file() and endpoint.stat().st_size:
                last = cmd("inspect")
                if pred(last):
                    return last
        raise AssertionError(f"Timed out waiting for RTStudio {desc}: {last}")

    with subprocess.Popen([studio, "--project", target, "--smoke-seconds", "90"], **options) as app:
        try:
            state = until(
                lambda s: not s["booting"] and s.get("projectName") == project.name.removesuffix(".rtcode.json"),
                timeout=35.0,
                desc="project load",
            )
            assert state["linkConnected"] is False
            cmd("workspace", "operate")
            until(lambda s: s["activeWorkspace"] == "operate", timeout=8.0, desc="operate workspace")

            rpc("rtlink", "conn.set", {"transport": "virtual", "sampleHz": 200.0})
            rpc("rtlink", "test.virtual_config", {"calibrationTicks": 6})
            rpc("rtlink", "conn.connect", {"deviceSn": "GUI-SIL-01"})
            state = until(
                lambda s: s["linkConnected"] is True
                and s.get("linkTransport") == "virtual"
                and (s.get("actualSampleHz") or 0) > 10.0,
                timeout=10.0,
                desc="virtual link connected in UI",
            )
            print(f"PASS [1/5] RTStudio connected to virtual actuator ({state['actualSampleHz']:.0f} Hz)", flush=True)

            rpc("rtlink", "sdo.refresh")
            state = until(lambda s: s.get("sdoLoaded") is True and (s.get("sdoCount") or 0) >= 10, desc="SDO loaded")
            rpc("rtlink", "sdo.write", {"key": "param.4310", "value": 3.25})
            state = until(lambda s: (s.get("sdoModifiedCount") or 0) >= 1, desc="SDO modified badge")
            rpc("rtlink", "sdo.save_flash")
            state = until(lambda s: s.get("sdoModifiedCount") == 0, desc="SDO saved clean")
            rpc("rtlink", "conn.reboot")
            time.sleep(0.25)
            sdo_after = rpc("rtlink", "sdo.refresh")
            kp = next(e for e in sdo_after["sdoEntries"] if e["id"] == "param.4310")
            assert abs(kp["value"] - 3.25) < 1e-4 and abs(kp["savedValue"] - 3.25) < 1e-4, kp
            print("PASS [2/5] RTStudio SDO load/write/save/reboot readback", flush=True)

            rpc("rtlink", "workflow.start", {"id": "electrical_zero"})
            until(
                lambda s: any(
                    w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
                    for w in (s.get("workflows") or [])
                ),
                timeout=10.0,
                desc="electrical_zero pending_confirm in UI",
            )
            rpc("rtlink", "workflow.confirm", {"id": "electrical_zero"})
            until(
                lambda s: any(
                    w["id"] == "electrical_zero" and w["calibrated"] is True
                    for w in (s.get("workflows") or [])
                ),
                timeout=10.0,
                desc="electrical_zero committed in UI",
            )
            print("PASS [3/5] RTStudio calibration workflow UI state machine", flush=True)

            rpc("rtlink", "conn.toggle_enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="drive enabled in UI")
            rpc("rtlink", "test.inject_fault", {"faultBits": 2, "errorCode": 0x2310, "persistent": False})
            until(
                lambda s: s["linkEnabled"] is False and int(s.get("faultBits") or 0) == 2,
                timeout=8.0,
                desc="fault displayed and enable revoked in UI",
            )
            rpc("rtlink", "conn.clear_fault")
            until(
                lambda s: int(s.get("faultBits") or 0) == 0,
                timeout=8.0,
                desc="fault cleared in UI",
            )
            print("PASS [4/5] RTStudio fault injection, enable revoke, and clear", flush=True)

            cmd("scope", "clear")
            rpc("rtlink", "conn.toggle_enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="re-enable for scope test")
            rpc("rtlink", "control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 2.0}})
            state = until(
                lambda s: (s.get("scopeSampleRows") or 0) >= 20
                and (s.get("txpdoValues") or {}).get("output_speed_rad_s", 0.0) > 0.8,
                timeout=10.0,
                desc="live scope rows & velocity telemetry",
            )
            cmd("scope", "window", "1.5")
            cmd("scope", "fft", "on")
            cmd("scope", "trigger", "normal", "iq_a", "0.1", "rising")
            view = cmd("scope", "status")["scope"]
            assert view["fft"] is True and abs(view["window"] - 1.5) < 1e-4, view
            assert view["trigger"]["mode"] == "normal" and view["trigger"]["channel"] == "iq_a", view
            diag = rpc("rtscope", "scope.diagnostics")
            assert diag["bufferedRows"] > 0 and "output_speed_rad_s" in diag["channelStats"], diag
            print(
                f"PASS [5/5] RTStudio scope stream ({state['scopeSampleRows']} UI rows) & control linkage",
                flush=True,
            )

            rpc("rtlink", "conn.disable")
            rpc("rtlink", "conn.disconnect")
            until(lambda s: s["linkConnected"] is False, timeout=8.0, desc="disconnect")
        finally:
            if app.poll() is None and endpoint.is_file():
                try:
                    cmd("quit")
                except Exception:
                    pass
                try:
                    assert app.wait(timeout=15) == 0
                except Exception:
                    app.kill()
                    raise
    print("PASS L3 RTStudio GUI + Virtual Actuator E2E", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="L3 RTStudio 桌面工作台 + 虚拟执行器 E2E 回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="virtual-gui-e2e-") as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
