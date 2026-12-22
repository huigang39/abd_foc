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
CATALOG_PATH = ROOT / "master" / "shared" / "catalog" / "hardware_tests.json"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


def applicable_cases_for_project(suite: Dict[str, Any], project_doc: Dict[str, Any]) -> List[Dict[str, Any]]:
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
    out: List[Dict[str, Any]] = []
    for c in suite["cases"]:
        feat = c.get("requiresFeature")
        if feat == "torque_sensor" and not has_torque:
            continue
        if isinstance(feat, str) and feat.startswith("mode:"):
            mkey = feat.split(":", 1)[1]
            if isinstance(modes, list) and mkey not in modes:
                continue
        out.append(c)
    return out


def run(bin_dir: Path, project: Path, work: Path) -> None:
    suite = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    project_doc = json.loads(project.read_text(encoding="utf-8"))
    active = applicable_cases_for_project(suite, project_doc)
    expected_total = len(active)
    expected_auto = sum(1 for c in active if c["mode"] == "auto")
    expected_manual = sum(1 for c in active if c["mode"] == "manual")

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

    def cmd(*args: str):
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
        if proc.returncode != 0:
            raise RuntimeError(f"rtstudio {' '.join(args)} failed ({proc.returncode}): {proc.stdout}")
        return json.loads(proc.stdout)

    def hw_action(payload: dict):
        res = cmd("action", json.dumps({"action": "hw_test", **payload}, ensure_ascii=False))
        assert res.get("ok") is True, res
        return res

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

    with subprocess.Popen(
        [studio, "--project", target, "--smoke-seconds", "150"],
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
            assert ht["total"] == expected_total, ht
            assert ht["autoTotal"] == expected_auto and ht["manualTotal"] == expected_manual, ht
            assert ht["passed"] == 0 and ht["failed"] == 0 and ht["pending"] == expected_total, ht
            print(
                f"PASS [1/6] Test workspace opened offline ({ht['total']} items: {ht['autoTotal']} auto / {ht['manualTotal']} manual)",
                flush=True,
            )

            hw_action({"op": "toggle_group", "group": "control"})
            hw_action({"op": "filter", "filter": "failed"})
            ht = cmd("inspect")["hardwareTest"]
            assert "control" in ht["collapsedGroups"] and ht["filter"] == "failed", ht
            hw_action({"op": "toggle_group", "group": "control"})
            hw_action({"op": "filter", "filter": "all"})
            print("PASS [2/6] Collapsible groups & failed filter", flush=True)

            hw_action({"op": "open_dock", "panel": "op::sdo"})
            hw_action({"op": "open_dock", "panel": "op::scope"})
            state = until(
                lambda s: s["activeWorkspace"] == "test"
                and "op::sdo" in (s.get("hardwareTest") or {}).get("openDocks", [])
                and "op::scope" in (s.get("hardwareTest") or {}).get("openDocks", []),
                timeout=6.0,
                desc="in-page docks opened without switching workspace",
            )
            assert state["activeWorkspace"] == "test"
            hw_action({"op": "close_dock", "panel": "op::sdo"})
            hw_action({"op": "close_dock", "panel": "op::scope"})
            print("PASS [3/6] In-page dock open/close keeps test workspace active", flush=True)

            hw_action({"op": "set_threshold", "key": "minBusV", "value": 20.5})
            hw_action({"op": "set_criteria", "id": "perf_rated_load", "criteria": "额定 25 N·m 连续 10 分钟温升 <= 65 °C"})
            ht = cmd("inspect")["hardwareTest"]
            assert abs(ht["thresholds"]["minBusV"] - 20.5) < 1e-4, ht["thresholds"]
            rated = next(c for c in ht["cases"] if c["id"] == "perf_rated_load")
            assert rated["criteriaOverride"] == "额定 25 N·m 连续 10 分钟温升 <= 65 °C", rated
            print("PASS [4/6] Editable thresholds & manual pass criteria", flush=True)

            hw_action({"op": "select_transport", "transport": "ethercat"})
            ht = cmd("inspect")["hardwareTest"]
            assert ht["selectedCommTransport"] == "ethercat", ht
            hw_action({"op": "select_transport", "transport": "jlink"})

            hw_action({"op": "start", "id": "fault_safety_manual"})
            ht = cmd("inspect")["hardwareTest"]
            es_case = next(c for c in ht["cases"] if c["id"] == "fault_safety_manual")
            assert es_case["status"] == "waiting_judge", es_case
            assert cmd("inspect")["activeWorkspace"] == "test"

            hw_action({"op": "judge", "id": "power_cycle_manual", "status": "pass"})
            hw_action({"op": "note", "id": "fault_safety_manual", "note": "急停清除后正常恢复"})
            hw_action({"op": "judge", "id": "fault_safety_manual", "status": "fail"})
            hw_action({"op": "judge", "id": "gravity_comp_manual", "status": "skip"})
            ht = cmd("inspect")["hardwareTest"]
            assert (ht["passed"], ht["failed"], ht["skipped"]) == (1, 1, 1), ht

            hw_action({"op": "start", "id": "comm_pdo_test"})
            ht = cmd("inspect")["hardwareTest"]
            ct = next(c for c in ht["cases"] if c["id"] == "comm_pdo_test")
            assert ct["status"] == "fail" and "未连接" in ct["detail"], ct
            assert len(ct.get("history", [])) >= 1 and ct["history"][0]["status"] == "fail", ct
            assert cmd("inspect")["linkConnected"] is False

            es_after = next(c for c in ht["cases"] if c["id"] == "fault_safety_manual")
            assert len(es_after.get("history", [])) >= 2, es_after
            hw_action({"op": "clear_history", "id": "fault_safety_manual"})
            ht_cleared = cmd("inspect")["hardwareTest"]
            es_cleared = next(c for c in ht_cleared["cases"] if c["id"] == "fault_safety_manual")
            assert es_cleared.get("history") == [], es_cleared
            print("PASS [5/6] Manual verdicts, notes, records & offline auto guard", flush=True)

            report_md = work / "acceptance-report.md"
            exported = hw_action({"op": "export", "path": str(report_md)})
            report_json = Path(exported["jsonPath"])
            assert report_md.is_file() and report_json.is_file(), exported
            md_text = report_md.read_text(encoding="utf-8")
            js_doc = json.loads(report_json.read_text(encoding="utf-8"))
            assert "急停清除后正常恢复" in md_text and "NEO_75H_LD" in md_text, md_text[:400]
            assert js_doc["summary"]["total"] == expected_total
            assert js_doc["summary"]["passed"] == 1 and js_doc["summary"]["failed"] == 2
            assert js_doc["summary"]["skipped"] == 1
            assert abs(js_doc["thresholds"]["minBusV"] - 20.5) < 1e-4

            hw_action({"op": "reset_thresholds"})
            hw_action({"op": "reset"})
            ht = cmd("inspect")["hardwareTest"]
            assert ht["passed"] == 0 and ht["failed"] == 0 and ht["skipped"] == 0 and ht["pending"] == expected_total
            print("PASS [6/6] Report export (Markdown + JSON) & checklist reset", flush=True)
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
    print("PASS 第1层上位机 UI 回归: \"测试\"工作区清单, 内嵌 Dock, 阈值编辑, 判定与报告导出通过", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="第 1 层: RTStudio\"测试\"工作区离线 UI 回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="hardware-test-ui-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
