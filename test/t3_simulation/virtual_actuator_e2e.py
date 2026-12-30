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
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from shm_support import ShmClient

EXE_SUFFIX = ".exe" if os.name == "nt" else ""


def run(bin_dir: Path, project: Path, work: Path) -> None:
    studio = bin_dir / f"rtstudio{EXE_SUFFIX}"
    if not studio.is_file():
        raise FileNotFoundError(studio)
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
    (cfg_dir / "preferences.json").write_text(
        json.dumps({"developerMode": True}),
        encoding="utf-8",
    )

    options = dict(cwd=work, env=env, stdin=subprocess.DEVNULL)
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    endpoint = work / "rtstudio" / "rtstudio-ui.shm"

    def session_alive() -> bool:
        if app.poll() is not None or not endpoint.is_file() or endpoint.stat().st_size == 0:
            return False
        probe = ShmClient(endpoint, timeout=5.0)
        try:
            return probe.is_alive() and probe.server_pid() == app.pid
        finally:
            probe.close()

    def cmd(*args: str, allow_nonzero: bool = False):
        if not session_alive():
            raise RuntimeError("Lost isolated RTStudio session")
        proc = subprocess.run(
            [studio, *args, "--json"],
            timeout=20,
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

    def invoke(service: str, method: str, params: Optional[dict] = None):
        payload = json.dumps(params or {})
        deadline = time.monotonic() + 3.0
        while True:
            res = cmd("invoke", service, method, payload, allow_nonzero=method.startswith("sdo."))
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
            time.sleep(0.12)
            if session_alive():
                last = cmd("inspect")
                if pred(last):
                    return last
        raise AssertionError(f"Timed out waiting for RTStudio {desc}: {last}")

    with subprocess.Popen(
        [studio, "--project", target, "--smoke-seconds", "240"],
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

            invoke("rtlink", "device.configure", {"transport": "virtual", "sampleHz": 200.0})
            invoke("rtlink", "test.virtual_config", {"calibrationTicks": 6})
            invoke("rtlink", "device.connect", {"deviceSn": "GUI-SIL-01"})
            state = until(
                lambda s: s["linkConnected"] is True
                and s.get("linkTransport") == "virtual"
                and (s.get("actualSampleHz") or 0) > 10.0,
                timeout=10.0,
                desc="virtual link connected in UI",
            )
            print(f"PASS [1/8] RTStudio connected to virtual actuator ({state['actualSampleHz']:.0f} Hz)", flush=True)

            invoke("rtlink", "sdo.read")
            until(lambda s: s.get("sdoLoaded") is True and (s.get("sdoCount") or 0) >= 10, desc="SDO loaded")
            invoke("rtlink", "sdo.write", {"key": "sdo.4402", "value": 3.25})
            until(lambda s: (s.get("sdoModifiedCount") or 0) >= 1, desc="SDO modified badge")
            invoke("rtlink", "sdo.save")
            until(lambda s: s.get("sdoModifiedCount") == 0, desc="SDO saved clean")
            invoke("rtlink", "device.reboot")
            time.sleep(0.25)
            sdo_after = invoke("rtlink", "sdo.read")
            kp = next(e for e in sdo_after["sdoEntries"] if e["id"] == "sdo.4402")
            assert abs(kp["value"] - 3.25) < 1e-4 and abs(kp["savedValue"] - 3.25) < 1e-4, kp
            invoke("rtlink", "sdo.write", {"key": "sdo.4402", "value": 0.8})
            invoke("rtlink", "sdo.save")
            print("PASS [2/8] RTStudio SDO load/write/save/reboot readback", flush=True)

            invoke("rtlink", "workflow.start", {"id": "electrical_zero"})
            until(
                lambda s: any(
                    w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
                    for w in (s.get("workflows") or [])
                ),
                timeout=10.0,
                desc="electrical_zero pending_confirm in UI",
            )
            invoke("rtlink", "workflow.confirm", {"id": "electrical_zero"})
            until(
                lambda s: any(
                    w["id"] == "electrical_zero" and w["calibrated"] is True
                    for w in (s.get("workflows") or [])
                ),
                timeout=10.0,
                desc="electrical_zero committed in UI",
            )
            print("PASS [3/8] RTStudio calibration workflow UI state machine", flush=True)

            invoke("rtlink", "device.enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="drive enabled in UI")
            invoke("rtlink", "test.inject_fault", {"faultBits": 2, "errorCode": 0x0202, "persistent": False})
            until(
                lambda s: s["linkEnabled"] is False and int(s.get("faultBits") or 0) == 2,
                timeout=8.0,
                desc="fault displayed and enable revoked in UI",
            )
            invoke("rtlink", "device.clear_fault")
            until(lambda s: int(s.get("faultBits") or 0) == 0, timeout=8.0, desc="fault cleared in UI")
            print("PASS [4/8] RTStudio fault injection, enable revoke, and clear", flush=True)

            cmd("scope", "clear")
            invoke("rtlink", "device.enable")
            until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="re-enable for scope test")
            invoke("rtlink", "pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 2.0}})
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
            invoke("rtlink", "device.disable")
            until(lambda s: s["linkEnabled"] is False, timeout=8.0, desc="disable before test workspace")
            print(
                f"PASS [5/8] RTStudio scope stream ({state['scopeSampleRows']} UI rows) & control linkage",
                flush=True,
            )

            cmd("workspace", "test")
            until(lambda s: s["activeWorkspace"] == "test", timeout=8.0, desc="test workspace")
            hw_action({"op": "set_suite", "suite": "release"})
            ht_rel0 = cmd("inspect")["hardwareTest"]
            expected_rel_auto = int(ht_rel0["autoTotal"])
            hw_action({"op": "run_all_auto"})
            state = until(
                lambda s: (ht := s.get("hardwareTest") or {})
                and ht.get("batchRunning") is False
                and ht.get("runningId") is None
                and (ht.get("passed", 0) + ht.get("failed", 0) + ht.get("skipped", 0)) == expected_rel_auto,
                timeout=120.0,
                desc="all release automated test cases finish",
            )
            ht = state["hardwareTest"]
            failed_cases = [c for c in ht["cases"] if c["status"] == "fail"]
            assert not failed_cases and ht["passed"] >= 30, (ht["passed"], failed_cases)

            hw_action({"op": "judge", "id": "state_mode_csv", "status": "fail"})
            ht2 = cmd("inspect")["hardwareTest"]
            lsb = next(c for c in ht2["cases"] if c["id"] == "state_mode_csv")
            assert lsb["status"] == "fail" and lsb["overridden"] is True, lsb
            hw_action({"op": "judge", "id": "state_mode_csv", "status": "pass"})

            hw_action({"op": "start", "id": "cal_electrical_zero"})
            cal_state = until(
                lambda s: s["activeWorkspace"] == "test"
                and "op::scope:electrical_zero" in (s.get("hardwareTest") or {}).get("openDocks", []),
                timeout=10.0,
                desc="electrical_zero workflow scope opens inside test workspace",
            )
            assert cal_state["activeWorkspace"] == "test", cal_state
            invoke("rtlink", "workflow.discard", {"id": "electrical_zero"})
            hw_action({"op": "close_dock", "panel": "op::scope:electrical_zero"})

            rel_md = work / "gui-release-report.md"
            rel_exp = hw_action({"op": "export", "path": str(rel_md)})
            assert Path(rel_exp["mdPath"]).is_file() and Path(rel_exp["jsonPath"]).is_file()
            print(
                f"PASS [6/8] 发版测试 (release) {ht['passed']} 项自动验收通过 + 人工覆写 + 报告导出通过",
                flush=True,
            )

            hw_action({"op": "set_suite", "suite": "characteristic"})
            hw_action({"op": "set_bench_rig", "preset": "and_dual_motor", "controlInterface": "none"})
            for k, v in (
                ("velRampMs", 24),
                ("noLoadSpeedSteps", 4),
                ("speedStepDwellMs", 80),
                ("rippleWindowS", 0.20),
                ("breakawayTrials", 3),
                ("ktPointCount", 4),
                ("ktDwellMs", 80),
                ("ktCooldownMs", 20),
                ("tnSpeedSteps", 3),
                ("tnLoadSteps", 2),
                ("tnPointDwellMs", 80),
                ("ratedDurationS", 0.5),
                ("sensorDriftDurationS", 0.45),
                ("peakPulseMs", 80),
                ("peakCooldownMs", 30),
                ("rippleSamplePoints", 5),
                ("transientWindowMs", 80),
                ("bandwidthPoints", 5),
                ("bandwidthDwellMs", 45),
            ):
                hw_action({"op": "set_char_param", "key": k, "value": v})

            hw_action({"op": "run_all_auto"})
            char_state = until(
                lambda s: (htc := s.get("hardwareTest") or {})
                and htc.get("suiteKind") == "characteristic"
                and htc.get("batchRunning") is False
                and htc.get("runningId") is None
                and (htc.get("passed", 0) + htc.get("failed", 0)) == 22,
                timeout=120.0,
                desc="all 22 characteristic sweeps finish",
            )
            htc = char_state["hardwareTest"]
            char_failed = [c for c in htc["characteristicCases"] if c["status"] != "pass"]
            assert htc["passed"] == 22 and not char_failed, htc["characteristicCases"]
            assert [c["stage"] for c in htc["characteristicCases"]] == (
                ["no_load"] * 7 + ["bench"] * 14 + ["pendulum"] * 1
            ), htc["characteristicCases"]
            for item in htc["characteristicCases"]:
                assert item["pointCount"] >= 3 and len(item["kpis"]) >= 2, item

            hw_action({"op": "writeback_characteristic", "id": "char_kt"})
            until(
                lambda s: next(
                    c for c in s["hardwareTest"]["characteristicCases"] if c["id"] == "char_kt"
                )["writebackApplied"]
                is True,
                timeout=10.0,
                desc="Kt calibration table writeback applied",
            )
            cmd("project", "save")
            until(lambda s: s.get("dirty") is False, timeout=10.0, desc="project saved after Kt writeback")

            char_md = work / "gui-characteristic-report.md"
            char_exp = hw_action({"op": "export", "path": str(char_md)})
            assert Path(char_exp["mdPath"]).is_file() and Path(char_exp["jsonPath"]).is_file()
            print(
                "PASS [7/8] 特性测试 (characteristic) 22/22 项全自动测功扫点 + Kt 标定表一键回填工程 + 报告导出通过",
                flush=True,
            )

            invoke("rtlink", "test.virtual_config", {"calibrationTicks": 4})
            invoke("rtlink", "workflow.start", {"id": "electrical_zero"})
            until(
                lambda s: any(
                    w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
                    for w in (s.get("workflows") or [])
                ),
                timeout=8.0,
                desc="re-confirm electrical_zero before factory audit",
            )
            invoke("rtlink", "workflow.confirm", {"id": "electrical_zero"})
            invoke("rtlink", "sdo.save")

            hw_action({"op": "set_suite", "suite": "factory"})
            ht_fac0 = cmd("inspect")["hardwareTest"]
            expected_fac_auto = int(ht_fac0["autoTotal"])
            hw_action({"op": "run_all_auto"})
            fac_state = until(
                lambda s: (htf := s.get("hardwareTest") or {})
                and htf.get("suiteKind") == "factory"
                and htf.get("batchRunning") is False
                and htf.get("runningId") is None
                and (htf.get("passed", 0) + htf.get("failed", 0)) == expected_fac_auto,
                timeout=90.0,
                desc="all factory automated QA cases finish",
            )
            htf = fac_state["hardwareTest"]
            fac_failed = [c for c in htf["cases"] if c["status"] == "fail"]
            assert htf["passed"] == expected_fac_auto and not fac_failed, fac_failed
            fac_md = work / "gui-factory-report.md"
            fac_exp = hw_action({"op": "export", "path": str(fac_md)})
            assert Path(fac_exp["mdPath"]).is_file() and Path(fac_exp["jsonPath"]).is_file()
            print(
                f"PASS [8/8] 出厂测试 (factory) {expected_fac_auto}/{expected_fac_auto} 项单机快速质检全通过 + 报告导出通过",
                flush=True,
            )

            invoke("rtlink", "device.disable")
            invoke("rtlink", "device.disconnect")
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
    print("PASS T4 桌面端仿真 E2E (RTStudio + 虚拟执行器 + 发版/特性/出厂三大测试板块全闭环)", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="T4 仿真压测: RTStudio 桌面工作台 + 虚拟执行器三大测试板块全链路回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="virtual-gui-e2e-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
