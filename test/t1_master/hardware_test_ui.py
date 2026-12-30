from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from typing import Any, Dict, List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from shm_support import ShmClient

CATALOG_PATH = ROOT / "master" / "shared" / "catalog" / "hardware_tests.json"
YITA_PROJECT = ROOT / "projects" / "YITA_100P_C" / "YITA_100P_C.rtcode.json"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


def project_supports_hardware(project_doc: Dict[str, Any], reqs: Sequence[str]) -> bool:
    act = project_doc.get("actuator", {})
    motor = act.get("motor", {})
    sensors = act.get("sensors", {})
    hw_mod = (
        project_doc.get("firmware", {})
        .get("modules", {})
        .get("hw-drivers", {})
        .get("parameters", {})
    )
    ntc = str(motor.get("ntcModel") or "").strip().lower()
    has_ntc = bool(ntc) and ntc not in ("unselected", "none")
    enc_cap = hw_mod.get("encoderCapability")
    has_motor_enc = enc_cap != "absent"
    out_cap = hw_mod.get("outputEncoderCapability")
    has_out_enc = (out_cap == "present") if out_cap in ("present", "absent") else has_motor_enc
    trq_cap = hw_mod.get("torqueCapability") or sensors.get("torqueSensor", {}).get("torqueCapability")
    has_torque = trq_cap == "present"
    for r in reqs:
        if r == "motor_ntc" and not has_ntc:
            return False
        if r == "motor_encoder" and not has_motor_enc:
            return False
        if r == "output_encoder" and not has_out_enc:
            return False
        if r == "dual_encoder" and not (has_motor_enc and has_out_enc):
            return False
        if r == "torque_sensor" and not has_torque:
            return False
    return True


def expected_release_cases(suite: Dict[str, Any], project_doc: Dict[str, Any]) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []
    for c in suite["cases"]:
        suites = c.get("suites") or ["release", "factory"]
        if "release" not in suites:
            continue
        if not project_supports_hardware(project_doc, c.get("requiresHardware") or []):
            continue
        out.append(c)
    return out


def run(bin_dir: Path, project: Path, work: Path) -> None:
    suite = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    project_doc = json.loads(project.read_text(encoding="utf-8"))
    active = expected_release_cases(suite, project_doc)
    expected_total = len(active)
    expected_auto = sum(1 for c in active if c["mode"] == "auto")
    expected_manual = sum(1 for c in active if c["mode"] == "manual")

    studio = bin_dir / f"rtstudio{EXE_SUFFIX}"
    if not studio.is_file():
        raise FileNotFoundError(studio)
    target = work / project.name
    target.write_bytes(project.read_bytes())
    yita_copy = work / YITA_PROJECT.name
    yita_copy.write_bytes(YITA_PROJECT.read_bytes())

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

    def cmd(*args: str):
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
        if proc.returncode != 0:
            raise RuntimeError(f"rtstudio {' '.join(args)} failed ({proc.returncode}): {proc.stdout}")
        return json.loads(proc.stdout)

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

            cmd("workspace", "test")
            state = until(lambda s: s["activeWorkspace"] == "test", timeout=8.0, desc="test workspace active")
            ht = state["hardwareTest"]
            assert ht["suiteKind"] == "release" and ht["suiteLabel"] == "发版测试", ht
            assert ht["total"] == expected_total, (ht["total"], expected_total)
            assert ht["autoTotal"] == expected_auto and ht["manualTotal"] == expected_manual, ht
            assert ht["passed"] == 0 and ht["failed"] == 0 and ht["pending"] == expected_total, ht
            print(
                f"PASS [1/7] Release block opened offline ({ht['total']} items: {ht['autoTotal']} auto / {ht['manualTotal']} manual)",
                flush=True,
            )

            gap_cases = [c for c in ht["cases"] if c.get("configGap")]
            assert len(gap_cases) >= 3, ht["cases"]
            jump_target = gap_cases[0]["configGap"]["pageId"]
            hw_action({"op": "jump_configure", "page": jump_target})
            jumped = until(
                lambda s: s["activeWorkspace"] == "configure"
                and (s.get("activePages") or {}).get("configure") == jump_target,
                timeout=6.0,
                desc="jump_configure navigation",
            )
            assert jumped["activePages"]["configure"] == jump_target
            cmd("workspace", "test")
            until(lambda s: s["activeWorkspace"] == "test", timeout=6.0, desc="return to test workspace")

            hw_action({"op": "set_suite", "suite": "factory"})
            ht_fac = cmd("inspect")["hardwareTest"]
            assert ht_fac["suiteKind"] == "factory" and ht_fac["suiteLabel"] == "出厂测试", ht_fac
            assert all(c.get("configGap") is None for c in ht_fac["cases"]), ht_fac["cases"]
            fac_ids = {c["id"] for c in ht_fac["cases"]}
            assert "comm_sdo_fast" in fac_ids and "build_factory_audit" in fac_ids, fac_ids
            assert "comm_sdo_defense" not in fac_ids, fac_ids
            hw_action({"op": "set_suite", "suite": "release"})
            print("PASS [2/7] Two-tier configGap prompt, one-click jump_configure & factory pruning", flush=True)

            hw_action({"op": "toggle_group", "group": "algo-control"})
            hw_action({"op": "filter", "filter": "failed"})
            ht = cmd("inspect")["hardwareTest"]
            assert "algo-control" in ht["collapsedGroups"] and ht["filter"] == "failed", ht
            hw_action({"op": "toggle_group", "group": "algo-control"})
            hw_action({"op": "filter", "filter": "all"})

            hw_action({"op": "open_dock", "panel": "op::sdo"})
            hw_action({"op": "open_dock", "panel": "op::scope"})
            state = until(
                lambda s: s["activeWorkspace"] == "test"
                and "op::sdo" in (s.get("hardwareTest") or {}).get("openDocks", [])
                and "op::scope" in (s.get("hardwareTest") or {}).get("openDocks", []),
                timeout=6.0,
                desc="in-page docks opened without switching workspace",
            )
            hw_action({"op": "close_dock", "panel": "op::sdo"})
            hw_action({"op": "close_dock", "panel": "op::scope"})
            print("PASS [3/7] 14-category collapsible groups, filters & in-page docks", flush=True)

            hw_action({"op": "set_threshold", "key": "minBusV", "value": 20.5})
            hw_action({"op": "set_criteria", "id": "fault_board_protection", "criteria": "母线欠压锁存字 1 且恢复正常"})
            ht = cmd("inspect")["hardwareTest"]
            assert abs(ht["thresholds"]["minBusV"] - 20.5) < 1e-4, ht["thresholds"]
            fb_case = next(c for c in ht["cases"] if c["id"] == "fault_board_protection")
            assert fb_case["criteriaOverride"] == "母线欠压锁存字 1 且恢复正常", fb_case

            hw_action({"op": "select_transport", "transport": "ethernet"})
            assert cmd("inspect")["hardwareTest"]["selectedCommTransport"] == "ethernet"
            hw_action({"op": "select_transport", "transport": "debugger"})

            hw_action({"op": "start", "id": "fault_board_protection"})
            ht = cmd("inspect")["hardwareTest"]
            es_case = next(c for c in ht["cases"] if c["id"] == "fault_board_protection")
            assert es_case["status"] == "waiting_judge", es_case

            hw_action({"op": "judge", "id": "build_power_cycle", "status": "pass"})
            hw_action({"op": "note", "id": "fault_board_protection", "note": "保护锁存与恢复核验记录"})
            hw_action({"op": "judge", "id": "fault_board_protection", "status": "fail"})
            hw_action({"op": "judge", "id": "comp_gravity", "status": "skip"})

            hw_action({"op": "start", "id": "comm_pdo_link"})
            ht = cmd("inspect")["hardwareTest"]
            ct = next(c for c in ht["cases"] if c["id"] == "comm_pdo_link")
            assert ct["status"] == "fail" and "未连接" in ct["detail"], ct
            assert (ht["passed"], ht["failed"], ht["skipped"]) == (1, 2, 1), ht

            hw_action({"op": "set_suite", "suite": "factory"})
            ht_fac_clean = cmd("inspect")["hardwareTest"]
            assert (ht_fac_clean["passed"], ht_fac_clean["failed"], ht_fac_clean["skipped"]) == (0, 0, 0), ht_fac_clean
            hw_action({"op": "set_suite", "suite": "release"})

            hw_action({"op": "clear_history", "id": "fault_board_protection"})
            es_cleared = next(c for c in cmd("inspect")["hardwareTest"]["cases"] if c["id"] == "fault_board_protection")
            assert es_cleared.get("history") == [], es_cleared
            print("PASS [4/7] Independent release vs factory records, verdicts, notes & offline guard", flush=True)

            report_md = work / "acceptance-report.md"
            exported = hw_action({"op": "export", "path": str(report_md)})
            report_json = Path(exported["jsonPath"])
            assert report_md.is_file() and report_json.is_file(), exported
            md_text = report_md.read_text(encoding="utf-8")
            js_doc = json.loads(report_json.read_text(encoding="utf-8"))
            assert "保护锁存与恢复核验记录" in md_text and "NEO_75H_LD" in md_text, md_text[:400]
            assert js_doc["suiteKind"] == "release"
            assert js_doc["summary"]["total"] == expected_total
            assert js_doc["summary"]["passed"] == 1 and js_doc["summary"]["failed"] == 2
            assert abs(js_doc["thresholds"]["minBusV"] - 20.5) < 1e-4
            print("PASS [5/7] Release report export (Markdown + JSON)", flush=True)

            hw_action({"op": "set_suite", "suite": "characteristic"})
            ht_char = cmd("inspect")["hardwareTest"]
            assert ht_char["suiteKind"] == "characteristic" and ht_char["suiteLabel"] == "特性测试", ht_char
            assert ht_char["total"] == 22 and len(ht_char["characteristicCases"]) == 22, ht_char
            assert [c["stage"] for c in ht_char["characteristicCases"]] == (
                ["no_load"] * 7 + ["bench"] * 14 + ["pendulum"] * 1
            ), ht_char["characteristicCases"]
            hw_action(
                {
                    "op": "set_bench_rig",
                    "preset": "dyn200_powder",
                    "controlInterface": "serial",
                    "controlEndpoint": "COM6",
                }
            )
            hw_action({"op": "set_char_param", "key": "ktPointCount", "value": 6})
            hw_action({"op": "select_char", "id": "char_kt"})
            ht_char2 = cmd("inspect")["hardwareTest"]
            assert ht_char2["benchRig"]["preset"] == "dyn200_powder", ht_char2["benchRig"]
            assert ht_char2["benchRig"]["controlInterface"] == "serial", ht_char2["benchRig"]
            assert ht_char2["benchRig"]["controlEndpoint"] == "COM6", ht_char2["benchRig"]
            assert ht_char2["benchRig"]["torqueSource"] == "dyn200_modbus", ht_char2["benchRig"]
            assert ht_char2["characteristicConfig"]["ktPointCount"] == 6, ht_char2["characteristicConfig"]
            assert ht_char2["selectedCharacteristicId"] == "char_kt"

            char_md = work / "characteristic-report.md"
            char_exp = hw_action({"op": "export", "path": str(char_md)})
            char_js = json.loads(Path(char_exp["jsonPath"]).read_text(encoding="utf-8"))
            assert char_js["suiteKind"] == "characteristic" and len(char_js["items"]) == 22, char_js

            hw_action({"op": "set_suite", "suite": "release"})
            hw_action({"op": "reset_thresholds"})
            hw_action({"op": "reset"})
            assert cmd("inspect")["hardwareTest"]["pending"] == expected_total
            print("PASS [6/7] Characteristic block bench rig config, sweep params & report export", flush=True)

            cmd("project", "open", str(yita_copy), "--discard")
            yita_state = until(
                lambda s: not s["booting"] and s.get("projectName") == "YITA_100P_C",
                timeout=25.0,
                desc="switch to YITA_100P_C",
            )
            yita_ids = {c["id"] for c in yita_state["hardwareTest"]["cases"]}
            for trq_case in (
                "act_torque_sensor",
                "ctrl_torque_loop",
                "flt_torque_lowpass",
                "cal_torque_zero",
                "cal_harmonic_reducer_torque_ripple",
                "comp_harmonic_reducer_torque_harmonic",
                "flt_harmonic_reducer_torque_notch",
            ):
                assert trq_case not in yita_ids, (trq_case, yita_ids)
            print("PASS [7/7] Hardware capability pruning hides unsupported torque-sensor cases on YITA_100P_C", flush=True)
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
    print("PASS 第1层上位机 UI 回归: 发版测试 · 特性测试 · 出厂测试三大板块离线回归通过", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="第 1 层: RTStudio 测试工作区三大板块离线 UI 回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="hardware-test-ui-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
