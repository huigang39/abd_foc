from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import sys
import tempfile
import threading
import time
from typing import List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test" / "t1_master") not in sys.path:
    sys.path.insert(0, str(ROOT / "test" / "t1_master"))

from studio_support import StudioSession


def run(bin_dir: Path, neo_project: Path, yita_project: Path, work: Path) -> None:
    yita_copy = work / yita_project.name
    yita_copy.write_bytes(yita_project.read_bytes())

    with StudioSession(bin_dir, neo_project, work, developer_mode=True, smoke_seconds=240) as session:
        assert session.client is not None
        client = session.client
        client.workspace("operate")
        session.until(lambda s: s["activeWorkspace"] == "operate", timeout=8.0, desc="operate workspace")

        client.invoke("rtlink", "device.configure", {"transport": "virtual", "sampleHz": 500.0})
        client.invoke("rtlink", "test.virtual_config", {"calibrationTicks": 4})
        client.invoke("rtlink", "device.connect", {"deviceSn": "STRESS-SIL-01"})
        state = session.until(
            lambda s: s["linkConnected"] is True
            and s.get("linkTransport") == "virtual"
            and (s.get("actualSampleHz") or 0) > 20.0,
            timeout=10.0,
            desc="virtual 500Hz connect",
        )
        client.invoke("rtlink", "workflow.start", {"id": "electrical_zero"})
        session.until(
            lambda s: any(
                w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
                for w in (s.get("workflows") or [])
            ),
            timeout=10.0,
            desc="electrical_zero pending_confirm before storm",
        )
        client.invoke("rtlink", "workflow.confirm", {"id": "electrical_zero"})
        session.until(
            lambda s: any(
                w["id"] == "electrical_zero" and w["calibrated"] is True
                for w in (s.get("workflows") or [])
            ),
            timeout=10.0,
            desc="electrical_zero committed before storm",
        )
        client.invoke("rtlink", "pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
        client.invoke("rtlink", "device.enable")
        session.until(lambda s: s["linkEnabled"] is True, timeout=8.0, desc="enable before storm")
        initial_updates = int(state.get("scopeUpdates") or 0)

        stop_event = threading.Event()
        errors: List[str] = []
        counts = {"nav": 0, "theme_scope": 0, "link": 0, "inspect": 0}

        def worker_nav() -> None:
            c = session.new_client(timeout=10.0)
            try:
                workspaces = ("operate", "configure", "test", "database", "operate")
                searches = ("kp", "iq", "bus", "")
                pdo_groups = ("输出轴", "电流电压", "温度", "全部")
                i = 0
                while not stop_event.is_set() and i < 20:
                    c.workspace(workspaces[i % len(workspaces)])
                    c.modal(sdoSearch=searches[i % len(searches)])
                    c.modal(pdoGroup=pdo_groups[i % len(pdo_groups)])
                    counts["nav"] += 1
                    i += 1
                    time.sleep(0.04)
            except Exception as err:
                errors.append(f"nav: {err}")
            finally:
                c.close()

        def worker_theme_scope() -> None:
            c = session.new_client(timeout=10.0)
            try:
                modes = ("dark", "light", "schedule", "system", "light")
                scales = ("dual", "single", "normalized")
                i = 0
                while not stop_event.is_set() and i < 16:
                    c.action({"action": "set_appearance", "mode": modes[i % len(modes)]})
                    c.scope("labels", value=(i % 2 == 0))
                    c.scope("scale", value=scales[i % len(scales)], allow_error=True)
                    counts["theme_scope"] += 1
                    i += 1
                    time.sleep(0.05)
            except Exception as err:
                errors.append(f"theme_scope: {err}")
            finally:
                c.close()

        def worker_link() -> None:
            c = session.new_client(timeout=10.0)
            try:
                targets = (2.5, -2.5, 1.0, 0.0)
                for i in range(12):
                    if stop_event.is_set():
                        break
                    c.invoke(
                        "rtlink",
                        "pdo.write",
                        {"writes": {"rxpdo.mode": 9, "rxpdo.target": targets[i % len(targets)]}},
                        allow_error=True,
                    )
                    if i in (3, 8):
                        c.invoke(
                            "rtlink",
                            "test.inject_fault",
                            {"faultBits": 2, "errorCode": 0x0202, "persistent": False},
                            allow_error=True,
                        )
                        time.sleep(0.06)
                        c.invoke("rtlink", "device.clear_fault", allow_error=True)
                        time.sleep(0.04)
                        c.invoke("rtlink", "device.enable", allow_error=True)
                    counts["link"] += 1
                    time.sleep(0.06)
            except Exception as err:
                errors.append(f"link: {err}")
            finally:
                c.close()

        def worker_inspect() -> None:
            c = session.new_client(timeout=10.0)
            try:
                for _ in range(35):
                    if stop_event.is_set():
                        break
                    snap = c.inspect()
                    if snap.get("ok") is not True or "ui thread timeout" in str(snap.get("error", "")):
                        raise RuntimeError(f"bad inspect snapshot: {snap}")
                    counts["inspect"] += 1
                    time.sleep(0.03)
            except Exception as err:
                errors.append(f"inspect: {err}")
            finally:
                c.close()

        with ThreadPoolExecutor(max_workers=4) as pool:
            futs = [pool.submit(fn) for fn in (worker_nav, worker_theme_scope, worker_link, worker_inspect)]
            for fut in futs:
                fut.result()
        stop_event.set()
        assert not errors, errors

        client.workspace("operate")
        client.modal(sdoSearch="", pdoGroup="全部")
        client.invoke("rtlink", "device.clear_fault", allow_error=True)
        client.invoke("rtlink", "device.disable", allow_error=True)
        after_storm = session.until(
            lambda s: s["activeWorkspace"] == "operate"
            and (s.get("scopeSampleRows") or 0) > 0
            and int(s.get("scopeUpdates") or 0) > initial_updates,
            timeout=10.0,
            desc="post-storm scope activity",
        )
        print(
            f"PASS [1/4] 4-client parallel storm ({sum(counts.values())} ops, 0 timeouts, {after_storm['scopeSampleRows']} UI rows)",
            flush=True,
        )

        extra_panels = []
        sizes = (512, 1024, 2048, 4096)
        for idx in range(7):
            panel = client.scope("new")["panel"]
            extra_panels.append(panel)
            pts = sizes[idx % len(sizes)]
            fft_on = idx % 2 == 0
            client.scope("points", panel=panel, value=pts)
            client.scope("fft", panel=panel, value=fft_on)
            view = client.scope("status", panel=panel)["scope"]
            assert view["points"] == pts and view["fft"] is fft_on, (panel, view)

        float_targets = ("op::scope", "op::pdo", "op::sdo", "op::control")
        for cycle in range(10):
            target_panel = float_targets[cycle % len(float_targets)]
            client.action({"action": "float_panel", "panel": target_panel})
            session.until(
                lambda s, p=target_panel: p in (s.get("floatingPanels") or []),
                timeout=6.0,
                desc=f"float {target_panel}",
            )
            client.action({"action": "close_float", "panel": target_panel})
            session.until(
                lambda s, p=target_panel: p not in (s.get("floatingPanels") or []),
                timeout=6.0,
                desc=f"close_float {target_panel}",
            )
        final_float = client.inspect()
        assert final_float["floatingPanels"] == [], final_float["floatingPanels"]
        print(
            f"PASS [2/4] 8 independent scope panels ({len(extra_panels) + 1} total) & 10x float/close_float cycles",
            flush=True,
        )

        client.workspace("test")
        session.until(lambda s: s["activeWorkspace"] == "test", timeout=8.0, desc="test workspace")
        neo_total = int(client.inspect()["hardwareTest"]["total"])
        client.action({"action": "hw_test", "op": "run_all_auto"})
        session.until(
            lambda s: (ht := s.get("hardwareTest") or {})
            and (ht.get("batchRunning") is True or ht.get("runningId") is not None),
            timeout=8.0,
            desc="batch started",
        )
        client.action({"action": "hw_test", "op": "stop"})
        stopped = session.until(
            lambda s: (ht := s.get("hardwareTest") or {})
            and ht.get("batchRunning") is False
            and ht.get("runningId") is None
            and s["linkEnabled"] is False,
            timeout=15.0,
            desc="batch stopped and drive disabled",
        )
        assert stopped["linkEnabled"] is False, stopped

        client.invoke("rtlink", "device.disconnect")
        session.until(lambda s: s["linkConnected"] is False, timeout=8.0, desc="disconnect before hot switch")

        client.send(
            {"cmd": "project", "op": "open", "path": str(yita_copy), "discard": True},
            timeout=30.0,
        )
        yita_state = session.until(
            lambda s: not s["booting"] and s.get("projectName") == yita_project.name.removesuffix(".rtcode.json"),
            timeout=25.0,
            desc="hot switch to YITA_100P_C",
        )
        yita_total = int(yita_state["hardwareTest"]["total"])
        assert yita_total != neo_total, (neo_total, yita_total)

        client.send(
            {"cmd": "project", "op": "open", "path": str(work / neo_project.name), "discard": True},
            timeout=30.0,
        )
        session.until(
            lambda s: not s["booting"] and s.get("projectName") == neo_project.name.removesuffix(".rtcode.json"),
            timeout=25.0,
            desc="hot switch back to NEO_75H_LD",
        )
        print(
            f"PASS [3/4] Mid-batch hw_test stop recovery & hot project switch (NEO={neo_total} <-> YITA={yita_total} cases)",
            flush=True,
        )

        bad_json = client.raw_payload(b"{not-valid-json")
        assert bad_json.get("ok") is False, bad_json

        bad_pid = client.send({"cmd": "inspect", "pid": 999999999}, allow_error=True, include_pid=False)
        assert bad_pid.get("ok") is False, bad_pid

        bad_cmd = client.send({"cmd": "unknown_stress_cmd"}, allow_error=True)
        assert bad_cmd.get("ok") is False, bad_cmd

        bad_pts = client.scope("points", value=-1, allow_error=True)
        assert bad_pts.get("ok") is False, bad_pts

        orig_opt = client.send({"cmd": "get", "path": "$code/configuration/build/optimization"})["value"]
        other_opt = "O3" if orig_opt != "O3" else "O2"
        client.send({"cmd": "project", "op": "set", "path": "/build/optimization", "value": other_opt}, timeout=30.0)
        session.until(lambda s: s.get("dirty") is True, timeout=8.0, desc="dirty flag set")
        dirty_quit = client.send({"cmd": "quit"}, allow_error=True)
        assert dirty_quit.get("ok") is False, dirty_quit

        client.send({"cmd": "project", "op": "set", "path": "/build/optimization", "value": orig_opt}, timeout=30.0)
        session.until(lambda s: s.get("dirty") is False, timeout=8.0, desc="dirty flag reverted")

        rc = session.shutdown(force_kill=False)
        assert rc == 0, f"RTStudio exited with {rc}"
        print("PASS [4/4] Malformed JSON/PID/bounds rejection, dirty-quit guard & clean exit", flush=True)

    print("PASS UI 极限压力仿真 E2E (高并发 SHM + 高频流 + 多示波器浮窗 + 工程热切换)", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="SIL 仿真层: RTStudio 桌面 UI + 虚拟执行器极限压力 E2E 测试")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    parser.add_argument("--alt-project", type=Path, default=ROOT / "projects" / "YITA_100P_C" / "YITA_100P_C.rtcode.json")
    args = parser.parse_args(argv)
    (ROOT / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="ui-stress-e2e-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), args.alt_project.resolve(), Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
