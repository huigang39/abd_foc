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
CATALOG_PATH = ROOT / "master" / "shared" / "catalog" / "hardware_tests.json"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


def run(bin_dir: Path, project: Path, work: Path) -> None:
    suite = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    project_doc = json.loads(project.read_text(encoding="utf-8"))
    has_torque = (
        project_doc.get("actuator", {})
        .get("sensors", {})
        .get("torqueSensor", {})
        .get("torqueCapability")
        == "present"
    )
    modes = (
        project_doc.get("firmware", {})
        .get("modules", {})
        .get("app-state", {})
        .get("parameters", {})
        .get("cia402Modes")
    )

    def matches_project(c: dict) -> bool:
        feat = c.get("requiresFeature")
        if feat == "torque_sensor" and not has_torque:
            return False
        if isinstance(feat, str) and feat.startswith("mode:"):
            mkey = feat.split(":", 1)[1]
            if isinstance(modes, list) and mkey not in modes:
                return False
        return True

    expected_auto = sum(1 for c in suite["cases"] if c["mode"] == "auto" and matches_project(c))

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
    env["RTCODE_CATALOG_DIR"] = str(ROOT / "master" / "m2_rtcode" / "catalog")
    cfg_dir = (work / "Library" / "Application Support" / "rtstudio") if sys.platform == "darwin" else (work / "rtstudio")
    cfg_dir.mkdir(parents=True, exist_ok=True)
    (cfg_dir / "tools.json").write_text(
        json.dumps(
            {
                "rtcode": str(bin_dir / f"rtcode{EXE_SUFFIX}"),
                "rtlink": str(bin_dir / f"rtlink{EXE_SUFFIX}"),
                "rtscope": str(bin_dir / f"rtscope{EXE_SUFFIX}"),
            },
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )

    options = dict(cwd=work, env=env, stdin=subprocess.DEVNULL)
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    endpoint = work / "rtstudio" / "rtstudio-ui.json"

    def cmd(*args: str, allow_nonzero: bool = False):
        if app.poll() is not None or json.loads(endpoint.read_bytes())["pid"] != app.pid:
            raise RuntimeError("Lost isolated RTStudio session")
        proc = subprocess.run(
            [studio, *args, "--json"],
            timeout=15,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            **options,
        )
        if proc.returncode != 0 and not allow_nonzero:
            raise RuntimeError(f"rtstudio {' '.join(args)} failed ({proc.returncode}): {proc.stdout}")
        return json.loads(proc.stdout)

    def rpc(service: str, method: str, params: Optional[dict] = None):
        payload = json.dumps(params or {})
        deadline = time.monotonic() + 3.0
        while True:
            res = cmd("rpc", service, method, payload, allow_nonzero=method.startswith("sdo."))
            if res.get("ok") is not False and "error" not in res:
                return res.get("result", res)
            if method.startswith("sdo.") and "正在读写" in str(res.get("error", "")) and time.monotonic() < deadline:
                time.sleep(0.05)
                continue
            raise AssertionError((service, method, res))

    def hw_action(payload: dict):
        res = cmd("action", json.dumps({"action": "hw_test", **payload}, ensure_ascii=False))
        assert res.get("ok") is True, res
        return res

    def until(pred, timeout: float = 15.0, desc: str = "state"):
        deadline = time.monotonic() + timeout
        last = None
        while time.monotonic() < deadline and app.poll() is None:
            time.sleep(0.15)
            if endpoint.is_file() and endpoint.stat().st_size:
                last = cmd("inspect")
                if pred(last):
                    return last
        raise AssertionError(f"Timed out waiting for RTStudio {desc}: {last}")

    with subprocess.Popen(
        [studio, "--project", target, "--smoke-seconds", "180"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        **options,
    ) as app:
        try:
            state = until(
                lambda s: not s["booting"] and s.get("projectName") == project.name.removesuffix(".rtcode.json"),
                timeout=90.0,
                desc="project load",
            )
            assert state["linkConnected"] is False
            cmd("workspace", "operate")
            until(lambda s: s["activeWorkspace"] == "operate", timeout=8.0, desc="operate workspace")

            rpc("rtlink", "device.configure", {"transport": "virtual", "sampleHz": 200.0})
            rpc("rtlink", "test.virtual_config", {"calibrationTicks": 6})
            rpc("rtlink", "device.connect", {"deviceSn": "GUI-SIL-01"})
            state = until(
                lambda s: s["linkConnected"] is True
                and s.get("linkTransport") == "virtual"
                and (s.get("actualSampleHz") or 0) > 10.0,
                timeout=10.0,
                desc="virtual link connected in UI",
            )
            print(f"PASS [1/6] RTStudio connected to virtual actuator ({state['actualSampleHz']:.0f} Hz)", flush=True)

            rpc("rtlink", "sdo.read")
            until(lambda s: s.get("sdoLoaded") is True and (s.get("sdoCount") or 0) >= 10, desc="SDO loaded")
            rpc("rtlink", "sdo.write", {"key": "sdo.4402", "value": 3.25})
            until(lambda s: (s.get("sdoModifiedCount") or 0) >= 1, desc="SDO modified badge")
            rpc("rtlink", "sdo.save")
            until(lambda s: s.get("sdoModifiedCount") == 0, desc="SDO saved clean")
            rpc("rtlink", "device.reboot")
            time.sleep(0.25)
            sdo_after = rpc("rtlink", "sdo.read")
            kp = next(e for e in sdo_after["sdoEntries"] if e["id"] == "sdo.4402")
            assert abs(kp["value"] - 3.25) < 1e-4 and abs(kp["savedValue"] - 3.25) < 1e-4, kp
            rpc("rtlink", "sdo.write", {"key": "sdo.4402", "value": 0.8})
            rpc("rtlink", "sdo.save")
            print("PASS [2/6] RTStudio SDO load/write/save/reboot readback", flush=True)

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
            print("PASS [3/6] RTStudio calibration workflow UI state machine", flush=True)

            rpc("rtlink", "device.enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="drive enabled in UI")
            rpc("rtlink", "test.inject_fault", {"faultBits": 2, "errorCode": 0x0202, "persistent": False})
            until(
                lambda s: s["linkEnabled"] is False and int(s.get("faultBits") or 0) == 2,
                timeout=8.0,
                desc="fault displayed and enable revoked in UI",
            )
            rpc("rtlink", "device.clear_fault")
            until(lambda s: int(s.get("faultBits") or 0) == 0, timeout=8.0, desc="fault cleared in UI")
            print("PASS [4/6] RTStudio fault injection, enable revoke, and clear", flush=True)

            cmd("scope", "clear")
            rpc("rtlink", "device.enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="re-enable for scope test")
            rpc("rtlink", "pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 2.0}})
            state = until(
                lambda s: (s.get("scopeSampleRows") or 0) >= 20
                and (s.get("txpdoValues") or {}).get("output_velocity_rad_s", 0.0) > 0.8,
                timeout=10.0,
                desc="live scope rows & velocity telemetry",
            )
            cmd("scope", "window", "1.5")
            cmd("scope", "fft", "on")
            cmd("scope", "trigger", "normal", "iq_a", "0.1", "rising")
            view = cmd("scope", "status")["scope"]
            assert view["fft"] is True and abs(view["window"] - 1.5) < 1e-4, view
            assert view["trigger"]["mode"] == "normal" and view["trigger"]["channel"] == "iq_a", view
            diag = rpc("rtscope", "scope.read", {"view": "diagnostics"})
            assert diag["bufferedRows"] > 0 and "output_velocity_rad_s" in diag["channelStats"], diag
            rpc("rtlink", "device.disable")
            until(lambda s: s["linkEnabled"] is False, timeout=8.0, desc="disable before test workspace")
            print(
                f"PASS [5/6] RTStudio scope stream ({state['scopeSampleRows']} UI rows) & control linkage",
                flush=True,
            )

            cmd("workspace", "test")
            until(lambda s: s["activeWorkspace"] == "test", timeout=8.0, desc="test workspace")
            hw_action({"op": "run_all_auto"})
            state = until(
                lambda s: (ht := s.get("hardwareTest") or {})
                and ht.get("batchRunning") is False
                and ht.get("runningId") is None
                and (ht.get("passed", 0) + ht.get("failed", 0)) == expected_auto,
                timeout=90.0,
                desc="all automated test cases finish in Test workspace",
            )
            ht = state["hardwareTest"]
            failed_cases = [c for c in ht["cases"] if c["status"] == "fail"]
            assert ht["passed"] == expected_auto and not failed_cases, failed_cases

            hw_action({"op": "judge", "id": "ctrl_mode_csv", "status": "fail"})
            ht2 = cmd("inspect")["hardwareTest"]
            lsb = next(c for c in ht2["cases"] if c["id"] == "ctrl_mode_csv")
            assert lsb["status"] == "fail" and lsb["overridden"] is True, lsb
            hw_action({"op": "judge", "id": "ctrl_mode_csv", "status": "pass"})

            hw_action({"op": "start", "id": "cal_electrical_zero"})
            cal_state = until(
                lambda s: s["activeWorkspace"] == "test"
                and "op::scope:electrical_zero" in (s.get("hardwareTest") or {}).get("openDocks", []),
                timeout=10.0,
                desc="electrical_zero workflow scope opens inside test workspace",
            )
            assert cal_state["activeWorkspace"] == "test", cal_state
            rpc("rtlink", "workflow.discard", {"id": "electrical_zero"})
            hw_action({"op": "close_dock", "panel": "op::scope:electrical_zero"})

            report_md = work / "gui-sim-report.md"
            exported = hw_action({"op": "export", "path": str(report_md)})
            assert Path(exported["mdPath"]).is_file() and Path(exported["jsonPath"]).is_file()
            print(
                f"PASS [6/6] \"测试\"工作区自动执行全部 {expected_auto}/{expected_auto} 项自动用例 + 人工覆写 + 报告导出通过",
                flush=True,
            )

            rpc("rtlink", "device.disable")
            rpc("rtlink", "device.disconnect")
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
    print("PASS 第3层桌面端仿真 E2E (RTStudio + 虚拟执行器 + 测试工作区)", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="第 3 层: RTStudio 桌面工作台 + 虚拟执行器全链路仿真回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="virtual-gui-e2e-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
