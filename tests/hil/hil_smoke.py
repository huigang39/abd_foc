from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
import datetime as dt
import json
import math
import os
from pathlib import Path
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any, Dict, List, Optional, Sequence, Tuple


ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


@dataclass(frozen=True)
class BoardProfile:
    id: str
    label: str
    project_rel: str
    jlink_device: str
    min_bus_v: float = 18.0
    max_bus_v: float = 62.0
    min_temp_c: float = 5.0
    max_temp_c: float = 75.0
    max_zero_speed_rms: float = 0.08
    max_zero_current_rms: float = 1.5
    max_low_speed_current_a: float = 5.0
    max_encoder_jitter_rad: float = 0.02
    min_sample_hz: float = 20.0
    sdo_test_key: str = "param.3110"


BOARD_PROFILES: Dict[str, BoardProfile] = {
    "neo": BoardProfile(
        id="neo",
        label="NEO 代表板 (NEO_75H_LD · STM32H745)",
        project_rel="projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
        jlink_device="STM32H745II",
    ),
    "yita": BoardProfile(
        id="yita",
        label="YITA 代表板 (YITA_100P · HPM5E3Y)",
        project_rel="projects/YITA_100P/YITA_100P.rtcode.json",
        jlink_device="HPM5E31",
    ),
}


@dataclass
class CheckItem:
    stage: str
    name: str
    status: str
    seconds: float
    detail: str
    metrics: Dict[str, Any] = field(default_factory=dict)


class RpcClient:
    def __init__(self, port: int, timeout: float = 20.0) -> None:
        self.port = port
        self.timeout = timeout
        self._id = 0

    def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        deadline = time.monotonic() + 3.0
        while True:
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
                        raise RuntimeError(f"RPC {method} 连接意外断开")
                    buf += chunk
            doc = json.loads(buf.split(b"\n", 1)[0].decode("utf-8", errors="replace"))
            err = doc.get("error")
            if err is None:
                return doc["result"]
            msg = str(err.get("message", err))
            if method.startswith("sdo.") and "正在读写" in msg and time.monotonic() < deadline:
                time.sleep(0.03)
                continue
            raise RuntimeError(f"RPC {method} 失败: {msg}")


def spawn_rtlink_daemon(rtlink: Path, profile_path: Path, env: Dict[str, str], cwd: Path) -> Tuple[subprocess.Popen, int]:
    proc = subprocess.Popen(
        [str(rtlink), "daemon", "--port", "0", "--profile", str(profile_path)],
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    assert proc.stdout is not None
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            err = proc.stderr.read() if proc.stderr else ""
            raise RuntimeError(f"rtlink daemon 异常退出 ({proc.returncode}): {err}")
        line = proc.stdout.readline()
        if line.strip().startswith("{"):
            info = json.loads(line)
            if info.get("ready") and isinstance(info.get("port"), int):
                return proc, int(info["port"])
    proc.kill()
    raise RuntimeError("等待 rtlink daemon 启动超时")


def sample_telemetry(
    rpc: RpcClient,
    duration_s: float,
    interval_s: float = 0.04,
    min_samples: int = 0,
) -> List[Dict[str, float]]:
    samples: List[Dict[str, float]] = []
    started = time.monotonic()
    deadline = started + duration_s
    hard_deadline = started + max(duration_s, 2.0)
    while time.monotonic() < deadline or (len(samples) < min_samples and time.monotonic() < hard_deadline):
        st = rpc.call("state.fast")
        tx = st.get("txpdoValues") or {}
        if tx:
            samples.append({k: float(v) for k, v in tx.items() if isinstance(v, (int, float)) and math.isfinite(v)})
        time.sleep(interval_s)
    return samples


def rms(values: Sequence[float]) -> float:
    if not values:
        return float("nan")
    return math.sqrt(sum(v * v for v in values) / len(values))


def run_stage_flash(
    rtlink: Path,
    board: BoardProfile,
    args: argparse.Namespace,
    env: Dict[str, str],
) -> CheckItem:
    started = time.monotonic()
    if args.skip_flash or not args.firmware:
        reason = "虚拟执行器模式跳过物理烧录" if args.transport == "virtual" else "已指定跳过烧录 (未传 --firmware 或传 --skip-flash)"
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="SKIP",
            seconds=round(time.monotonic() - started, 2),
            detail=reason,
        )

    fw = args.firmware.resolve()
    if not fw.is_file():
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="FAIL",
            seconds=round(time.monotonic() - started, 2),
            detail=f"找不到固件镜像文件: {fw}",
        )

    try:
        inspect_cmd = [str(rtlink), "flash-inspect", "--file", str(fw), "--json"]
        if args.flash_address:
            inspect_cmd.extend(["--address", args.flash_address])
        inspect_out = subprocess.check_output(inspect_cmd, cwd=ROOT, env=env, text=True, timeout=30)
        inspect_doc = json.loads(inspect_out)

        sha = str(inspect_doc.get("fileSha256") or inspect_doc.get("sha256") or "")
        if args.transport == "virtual":
            return CheckItem(
                stage="flash",
                name="固件烧录与镜像校验",
                status="PASS",
                seconds=round(time.monotonic() - started, 2),
                detail=f"镜像解析通过 ({fw.name}, sha256={sha[:12]}...) [virtual dry-run]",
                metrics={"file": fw.name, "sha256": sha},
            )

        device = args.device or board.jlink_device
        flash_cmd = [str(rtlink), "flash-write", "--file", str(fw), "--device", device, "--json"]
        verify_cmd = [str(rtlink), "flash-verify", "--file", str(fw), "--device", device, "--json"]
        if args.probe:
            flash_cmd.extend(["--probe", str(args.probe)])
            verify_cmd.extend(["--probe", str(args.probe)])
        if args.flash_address:
            flash_cmd.extend(["--address", args.flash_address])
            verify_cmd.extend(["--address", args.flash_address])

        subprocess.run(flash_cmd, cwd=ROOT, env=env, check=True, timeout=120)
        subprocess.run(verify_cmd, cwd=ROOT, env=env, check=True, timeout=90)
        time.sleep(1.0)
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="PASS",
            seconds=round(time.monotonic() - started, 2),
            detail=f"烧录并逐字节校验通过 ({fw.name})",
            metrics={"file": fw.name, "device": device, "sha256": sha},
        )
    except Exception as err:
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="FAIL",
            seconds=round(time.monotonic() - started, 2),
            detail=str(err),
        )


def run_hil_smoke(args: argparse.Namespace) -> Tuple[bool, Dict[str, Any]]:
    board = BOARD_PROFILES[args.board]
    project_path = (args.project.resolve() if args.project else (ROOT / board.project_rel).resolve())
    bin_dir = args.bin_dir.resolve()
    rtcode = bin_dir / f"rtcode{EXE_SUFFIX}"
    rtlink = bin_dir / f"rtlink{EXE_SUFFIX}"
    for exe in (rtcode, rtlink):
        if not exe.is_file():
            raise FileNotFoundError(f"缺少可执行文件: {exe}")

    checks: List[CheckItem] = []
    started_all = time.monotonic()

    env = os.environ.copy()
    env.setdefault("PYTHONUTF8", "1")

    flash_check = run_stage_flash(rtlink, board, args, env)
    checks.append(flash_check)
    if flash_check.status == "FAIL":
        return False, build_report(board, project_path, args, checks, started_all)

    with tempfile.TemporaryDirectory(prefix=f"abd-hil-{board.id}-") as tmp:
        work = Path(tmp)
        daemon_env = env.copy()
        for key in ("TEMP", "TMP", "TMPDIR"):
            daemon_env[key] = str(work)

        subprocess.run(
            [str(rtcode), "profile", "--project", str(project_path), "--output", str(work), "--quiet"],
            cwd=ROOT,
            env=daemon_env,
            check=True,
            timeout=60,
        )
        link_profile = next(work.glob("*.rtlink.json"))
        proc, port = spawn_rtlink_daemon(rtlink, link_profile, daemon_env, work)
        rpc = RpcClient(port)
        connected = False

        try:
            st_t = time.monotonic()
            try:
                conn_cfg: Dict[str, Any] = {"transport": args.transport, "sampleHz": args.sample_hz}
                if args.transport == "jlink":
                    if args.probe:
                        conn_cfg["jlinkProbe"] = str(args.probe)
                    conn_cfg["jlinkDevice"] = args.device or board.jlink_device
                elif args.transport == "canfd":
                    if args.adapter:
                        conn_cfg["canfdAdapter"] = args.adapter
                    conn_cfg["canfdNodeId"] = args.node_id
                elif args.transport == "ethercat":
                    if args.nic:
                        conn_cfg["ethercatNic"] = args.nic
                    conn_cfg["ethercatSlave"] = args.slave
                rpc.call("conn.set", conn_cfg)
                res = rpc.call("conn.connect", {"deviceSn": args.device_sn or f"HIL-{board.id.upper()}"})
                if not res.get("connected"):
                    raise RuntimeError(f"连接未建立: {res.get('notice') or res}")
                connected = True

                deadline = time.monotonic() + 5.0
                fast = {}
                while time.monotonic() < deadline:
                    fast = rpc.call("state.fast")
                    if fast.get("actualSampleHz", 0.0) >= board.min_sample_hz and fast.get("txpdoValues"):
                        break
                    time.sleep(0.08)

                tx = fast.get("txpdoValues") or {}
                hz = float(fast.get("actualSampleHz", 0.0))
                vbus = float(tx.get("bus_voltage_v", float("nan")))
                faults = int(tx.get("fault_bits", 0))
                statusword = int(tx.get("statusword", 0))
                if hz < board.min_sample_hz:
                    recent_logs = [
                        f"[{e.get('level')}/{e.get('source')}] {e.get('message')}"
                        for e in (fast.get("logs") or [])[:4]
                    ]
                    raise RuntimeError(
                        f"采样率偏低: {hz:.1f} Hz < {board.min_sample_hz} Hz "
                        f"(connected={fast.get('connected')}, transport={fast.get('transport')}, logs={recent_logs})"
                    )
                if not (board.min_bus_v <= vbus <= board.max_bus_v):
                    raise RuntimeError(f"母线电压超出安全范围: {vbus:.2f} V (期望 {board.min_bus_v}–{board.max_bus_v} V)")
                if faults != 0:
                    raise RuntimeError(f"连接后存在活动故障: fault_bits=0x{faults:08X}")
                checks.append(
                    CheckItem(
                        stage="connect",
                        name="通信连通与遥测自检",
                        status="PASS",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=f"transport={args.transport}, {hz:.0f} Hz, Vbus={vbus:.2f} V, SW=0x{statusword:04X}",
                        metrics={"sampleHz": round(hz, 1), "busVoltageV": round(vbus, 3), "statusword": statusword, "faultBits": faults},
                    )
                )
            except Exception as err:
                checks.append(
                    CheckItem(
                        stage="connect",
                        name="通信连通与遥测自检",
                        status="FAIL",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=str(err),
                    )
                )
                return False, build_report(board, project_path, args, checks, started_all)

            st_t = time.monotonic()
            try:
                rpc.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
                rpc.call("conn.toggle_enable")
                deadline = time.monotonic() + 4.0
                while time.monotonic() < deadline:
                    if rpc.call("state.fast").get("enabled") is True:
                        break
                    time.sleep(0.05)
                if rpc.call("state.fast").get("enabled") is not True:
                    raise RuntimeError("驱动未在规定时间内进入使能状态")

                zero_samples = sample_telemetry(rpc, args.zero_hold_s)
                zero_speeds = [s["output_speed_rad_s"] for s in zero_samples if "output_speed_rad_s" in s]
                zero_iqs = [s["iq_a"] for s in zero_samples if "iq_a" in s]
                zero_speed_rms = rms(zero_speeds)
                zero_iq_rms = rms(zero_iqs)
                if zero_speed_rms > board.max_zero_speed_rms:
                    raise RuntimeError(f"零速稳态速度 RMS 超限: {zero_speed_rms:.4f} > {board.max_zero_speed_rms}")
                if zero_iq_rms > board.max_zero_current_rms:
                    raise RuntimeError(f"零速电流 RMS 超限: {zero_iq_rms:.3f} A > {board.max_zero_current_rms} A")

                spd_cmd = abs(args.low_speed_rad_s)
                rpc.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": spd_cmd}})
                fwd_samples = sample_telemetry(rpc, args.motion_s)
                rpc.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": -spd_cmd}})
                rev_samples = sample_telemetry(rpc, args.motion_s)
                rpc.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
                time.sleep(0.15)
                rpc.call("conn.disable")

                fwd_tail = [s["output_speed_rad_s"] for s in fwd_samples[len(fwd_samples) // 2 :] if "output_speed_rad_s" in s]
                rev_tail = [s["output_speed_rad_s"] for s in rev_samples[len(rev_samples) // 2 :] if "output_speed_rad_s" in s]
                all_iqs = [abs(s["iq_a"]) for s in (fwd_samples + rev_samples) if "iq_a" in s]
                fwd_mean = statistics.fmean(fwd_tail) if fwd_tail else 0.0
                rev_mean = statistics.fmean(rev_tail) if rev_tail else 0.0
                peak_iq = max(all_iqs) if all_iqs else 0.0
                fault_after = int((rpc.call("state.fast").get("txpdoValues") or {}).get("fault_bits", 0))

                if fwd_mean < spd_cmd * 0.45:
                    raise RuntimeError(f"正向低速闭环跟踪不足: mean={fwd_mean:.3f} rad/s (cmd={spd_cmd:.3f})")
                if rev_mean > -spd_cmd * 0.45:
                    raise RuntimeError(f"反向低速闭环跟踪不足: mean={rev_mean:.3f} rad/s (cmd={-spd_cmd:.3f})")
                if peak_iq > board.max_low_speed_current_a:
                    raise RuntimeError(f"低速闭环峰值电流超限: {peak_iq:.2f} A > {board.max_low_speed_current_a} A")
                if fault_after != 0:
                    raise RuntimeError(f"闭环运行期间触发故障: fault_bits=0x{fault_after:08X}")

                checks.append(
                    CheckItem(
                        stage="closed_loop",
                        name="零速与低速正反转闭环",
                        status="PASS",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=f"零速RMS={zero_speed_rms:.4f} rad/s, 正转={fwd_mean:.3f}, 反转={rev_mean:.3f}, 峰值Iq={peak_iq:.2f} A",
                        metrics={
                            "zeroSpeedRms": round(zero_speed_rms, 5),
                            "zeroCurrentRms": round(zero_iq_rms, 4),
                            "forwardMeanRadS": round(fwd_mean, 4),
                            "reverseMeanRadS": round(rev_mean, 4),
                            "peakCurrentA": round(peak_iq, 4),
                        },
                    )
                )
            except Exception as err:
                try:
                    rpc.call("conn.disable")
                except Exception:
                    pass
                checks.append(
                    CheckItem(
                        stage="closed_loop",
                        name="零速与低速正反转闭环",
                        status="FAIL",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=str(err),
                    )
                )

            st_t = time.monotonic()
            try:
                rpc.call("conn.disable")
                time.sleep(0.25)
                stab_samples = sample_telemetry(rpc, args.stability_s, min_samples=5)
                if len(stab_samples) < 5:
                    raise RuntimeError(f"静止稳定性采样帧数不足: {len(stab_samples)}")
                motor_temps = [s["motor_temp_c"] for s in stab_samples if "motor_temp_c" in s]
                inv_temps = [s["inverter_temp_c"] for s in stab_samples if "inverter_temp_c" in s]
                out_pos = [s["output_position_rad"] for s in stab_samples if "output_position_rad" in s]
                mot_pos = [s["motor_position_rad"] for s in stab_samples if "motor_position_rad" in s]

                if not motor_temps or not inv_temps or not out_pos:
                    raise RuntimeError("缺少温度或编码器位置遥测通道")
                m_temp = statistics.fmean(motor_temps)
                i_temp = statistics.fmean(inv_temps)
                out_jitter = max(out_pos) - min(out_pos)
                mot_jitter = (max(mot_pos) - min(mot_pos)) if mot_pos else 0.0

                if not (board.min_temp_c <= m_temp <= board.max_temp_c):
                    raise RuntimeError(f"电机温度异常: {m_temp:.2f} °C")
                if not (board.min_temp_c <= i_temp <= board.max_temp_c):
                    raise RuntimeError(f"驱动板温度异常: {i_temp:.2f} °C")
                if out_jitter > board.max_encoder_jitter_rad:
                    raise RuntimeError(f"输出轴编码器静止抖动超限: {out_jitter:.5f} rad > {board.max_encoder_jitter_rad}")

                checks.append(
                    CheckItem(
                        stage="stability",
                        name="温度与编码器静止稳定度",
                        status="PASS",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=f"电机={m_temp:.1f}°C, 驱动板={i_temp:.1f}°C, 输出轴抖动={out_jitter:.5f} rad",
                        metrics={
                            "samples": len(stab_samples),
                            "motorTempC": round(m_temp, 2),
                            "inverterTempC": round(i_temp, 2),
                            "outputPosJitterRad": round(out_jitter, 6),
                            "motorPosJitterRad": round(mot_jitter, 6),
                        },
                    )
                )
            except Exception as err:
                checks.append(
                    CheckItem(
                        stage="stability",
                        name="温度与编码器静止稳定度",
                        status="FAIL",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=str(err),
                    )
                )

            st_t = time.monotonic()
            sdo_key = args.sdo_key or board.sdo_test_key
            original_val: Optional[float] = None
            try:
                full = rpc.call("sdo.refresh")
                entries = {e["id"]: e for e in (full.get("sdoEntries") or [])}
                entry = entries.get(sdo_key)
                if entry is None:
                    writable = [e for e in entries.values() if e.get("writable") and e.get("type") == "f32"]
                    floats = [e for e in writable if not e.get("integer")]
                    pool = floats or writable
                    if not pool:
                        raise RuntimeError("设备 SDO 表中无可用可写数值参数")
                    entry = pool[0]
                    sdo_key = entry["id"]
                original_val = float(entry["value"])
                min_v = float(entry["min"])
                max_v = float(entry["max"])
                if entry.get("integer"):
                    base = round(original_val)
                    target_val = float(base + 1 if base + 1 <= max_v else base - 1)
                else:
                    step = 0.5 if (max_v - min_v) >= 20.0 else 0.05
                    delta = step if original_val + step <= max_v else -step
                    target_val = round(max(min_v, min(max_v, original_val + delta)), 4)

                rpc.call("sdo.write", {"key": sdo_key, "value": target_val})
                rpc.call("sdo.save_flash")

                if args.manual_power_cycle:
                    rpc.call("conn.disconnect")
                    connected = False
                    input("请对目标板断电再上电, 完成后按 Enter 继续回读...")
                    res = rpc.call("conn.connect", {"deviceSn": args.device_sn or f"HIL-{board.id.upper()}"})
                    if not res.get("connected"):
                        raise RuntimeError(f"掉电重连失败: {res}")
                    connected = True
                else:
                    rpc.call("conn.reboot")
                    time.sleep(0.35 if args.transport == "virtual" else 1.5)

                full_after = rpc.call("sdo.refresh")
                entry_after = next((e for e in (full_after.get("sdoEntries") or []) if e["id"] == sdo_key), None)
                if entry_after is None:
                    raise RuntimeError(f"重启后找不到参数 {sdo_key}")
                readback = float(entry_after["value"])
                if abs(readback - target_val) > 1e-3:
                    raise RuntimeError(f"掉电/重启回读不一致: 写入 {target_val}, 读回 {readback}")

                rpc.call("sdo.write", {"key": sdo_key, "value": original_val})
                rpc.call("sdo.save_flash")
                checks.append(
                    CheckItem(
                        stage="sdo_persistence",
                        name="SDO 写入保存与重启回读",
                        status="PASS",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=f"{sdo_key}: {original_val} -> {target_val} -> 重启回读 {readback} -> 已恢复原值",
                        metrics={"key": sdo_key, "original": original_val, "written": target_val, "readback": readback},
                    )
                )
            except Exception as err:
                if original_val is not None:
                    try:
                        rpc.call("sdo.write", {"key": sdo_key, "value": original_val})
                        rpc.call("sdo.save_flash")
                    except Exception:
                        pass
                checks.append(
                    CheckItem(
                        stage="sdo_persistence",
                        name="SDO 写入保存与重启回读",
                        status="FAIL",
                        seconds=round(time.monotonic() - st_t, 2),
                        detail=str(err),
                    )
                )
        finally:
            if connected:
                try:
                    rpc.call("conn.disable")
                except Exception:
                    pass
                try:
                    rpc.call("conn.disconnect")
                except Exception:
                    pass
            try:
                rpc.call("server.shutdown")
            except Exception:
                pass
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()

    report = build_report(board, project_path, args, checks, started_all)
    return bool(report["ok"]), report


def build_report(
    board: BoardProfile,
    project_path: Path,
    args: argparse.Namespace,
    checks: Sequence[CheckItem],
    started_all: float,
) -> Dict[str, Any]:
    passed = sum(1 for c in checks if c.status == "PASS")
    failed = sum(1 for c in checks if c.status == "FAIL")
    skipped = sum(1 for c in checks if c.status == "SKIP")
    return {
        "timestampUtc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "board": board.id,
        "boardLabel": board.label,
        "project": project_path.parent.name,
        "transport": args.transport,
        "ok": failed == 0,
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "totalSeconds": round(time.monotonic() - started_all, 2),
        "checks": [asdict(c) for c in checks],
    }


def render_markdown(report: Dict[str, Any]) -> str:
    verdict = "PASS" if report["ok"] else "FAIL"
    lines = [
        f"# 实机测试台架冒烟报告 — {report['boardLabel']} ({verdict})",
        "",
        f"- 时间 (UTC): `{report['timestampUtc']}`",
        f"- 工程: `{report['project']}` | 传输方式: `{report['transport']}`",
        f"- 汇总: **{verdict}** ({report['passed']} 通过 / {report['failed']} 失败 / {report['skipped']} 跳过, 总耗时 {report['totalSeconds']}s)",
        "",
        "| 阶段 | 检查项 | 状态 | 耗时 | 说明 |",
        "| --- | --- | --- | ---: | --- |",
    ]
    for c in report["checks"]:
        lines.append(f"| `{c['stage']}` | {c['name']} | **{c['status']}** | {c['seconds']:.2f}s | {c['detail']} |")
    lines.append("")
    return "\n".join(lines)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass

    parser = argparse.ArgumentParser(description="第 4 层: 实机测试命令行台架冒烟工具 (支持实板与 virtual 干跑自检; 交互式验收请使用 RTStudio 左侧栏\"测试\"工作区)")
    parser.add_argument("--board", choices=sorted(BOARD_PROFILES), default="neo", help="代表板预设 (neo / yita)")
    parser.add_argument("--project", type=Path, help="覆盖默认工程 *.rtcode.json 路径")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--transport", choices=("jlink", "canfd", "ethercat", "virtual"), default="jlink")
    parser.add_argument("--probe", help="J-Link 序列号")
    parser.add_argument("--device", help="J-Link 目标芯片名 (覆盖代表板默认值)")
    parser.add_argument("--adapter", help="CAN-FD 适配器标识")
    parser.add_argument("--node-id", type=int, default=1, help="CAN-FD 从站节点号")
    parser.add_argument("--nic", help="EtherCAT 网卡标识")
    parser.add_argument("--slave", type=int, default=1, help="EtherCAT 从站序号")
    parser.add_argument("--device-sn", help="测试台架设备 SN 标识")
    parser.add_argument("--firmware", type=Path, help="待烧录固件文件 (.bin/.hex)")
    parser.add_argument("--flash-address", help="烧录起始地址 (.bin 时可选)")
    parser.add_argument("--skip-flash", action="store_true", help="跳过烧录阶段 (验证已烧录板卡)")
    parser.add_argument("--manual-power-cycle", action="store_true", help="SDO 持久化验证采用人工断电重启替代软件复位")
    parser.add_argument("--sdo-key", help="SDO 持久化测试参数键 (默认 param.3110)")
    parser.add_argument("--sample-hz", type=float, default=200.0)
    parser.add_argument("--low-speed-rad-s", type=float, default=0.5, help="低速闭环指令速度 (rad/s, 安全默认值 0.5)")
    parser.add_argument("--zero-hold-s", type=float, default=0.6, help="零速稳态观测时长 (秒)")
    parser.add_argument("--motion-s", type=float, default=0.6, help="低速单向运行观测时长 (秒)")
    parser.add_argument("--stability-s", type=float, default=0.6, help="温度与编码器静止稳定度采样时长 (秒)")
    parser.add_argument("--report-dir", type=Path, help="自动输出 JSON 与 Markdown 报告的目录")
    args = parser.parse_args(argv)

    ok, report = run_hil_smoke(args)
    md = render_markdown(report)
    print(md, flush=True)

    if args.report_dir:
        args.report_dir.mkdir(parents=True, exist_ok=True)
        stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d-%H%M%S")
        stem = f"hil-smoke-{args.board}-{stamp}"
        json_path = args.report_dir / f"{stem}.json"
        md_path = args.report_dir / f"{stem}.md"
        json_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        md_path.write_text(md, encoding="utf-8")
        print(f"Report written: {json_path} & {md_path}", flush=True)

    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
