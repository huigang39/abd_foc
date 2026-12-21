from __future__ import annotations

import argparse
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
from typing import Any, Callable, Dict, List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[3]
CATALOG_PATH = ROOT / "catalog" / "hardware_tests.json"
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

    def call(
        self,
        method: str,
        params: Optional[Dict[str, Any]] = None,
        *,
        allow_error: bool = False,
    ) -> Dict[str, Any]:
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


def wait_until(fn, timeout: float = 10.0, interval: float = 0.04, desc: str = "condition"):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        last = fn()
        if last:
            return last
        time.sleep(interval)
    raise AssertionError(f"Timed out waiting for {desc} (last={last})")


def sample_telemetry(
    link: JsonRpcClient,
    duration_s: float,
    interval_s: float = 0.03,
    min_samples: int = 5,
) -> List[Dict[str, float]]:
    samples: List[Dict[str, float]] = []
    started = time.monotonic()
    deadline = started + duration_s
    hard_deadline = started + max(duration_s, 2.0)
    while time.monotonic() < deadline or (len(samples) < min_samples and time.monotonic() < hard_deadline):
        tx = (link.call("state.fast")["result"].get("txpdoValues") or {})
        if tx:
            samples.append({k: float(v) for k, v in tx.items() if isinstance(v, (int, float)) and math.isfinite(v)})
        time.sleep(interval_s)
    return samples


def rms(values: Sequence[float]) -> float:
    return math.sqrt(sum(v * v for v in values) / len(values)) if values else float("nan")


class SimContext:
    def __init__(
        self,
        link: JsonRpcClient,
        scope: JsonRpcClient,
        rtlink: Path,
        work: Path,
        env: Dict[str, str],
        defaults: Dict[str, Any],
    ) -> None:
        self.link = link
        self.scope = scope
        self.rtlink = rtlink
        self.work = work
        self.env = env
        self.defaults = defaults

    def ensure_disabled(self) -> None:
        self.link.call("waveform.toggle", {"running": False}, allow_error=True)
        self.link.call("conn.disable", allow_error=True)
        wait_until(
            lambda: self.link.call("state.fast")["result"].get("enabled") is False,
            timeout=4.0,
            desc="drive disable",
        )

    def ensure_enabled(self) -> None:
        if self.link.call("state.fast")["result"].get("enabled") is True:
            return
        self.link.call("conn.toggle_enable")
        wait_until(
            lambda: self.link.call("state.fast")["result"].get("enabled") is True,
            timeout=4.0,
            desc="drive enable",
        )


def case_board_power_thermal(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    time.sleep(0.12)
    samples = sample_telemetry(ctx.link, 0.30, min_samples=6)
    iq_rms = rms([s["iq_a"] for s in samples])
    vbus = statistics.fmean(s["bus_voltage_v"] for s in samples)
    mt = statistics.fmean(s["motor_temp_c"] for s in samples)
    it = statistics.fmean(s["inverter_temp_c"] for s in samples)
    assert iq_rms <= float(d["maxZeroCurrentRms"]), f"iq_rms={iq_rms}"
    assert float(d["minBusV"]) <= vbus <= float(d["maxBusV"]), f"vbus={vbus}"
    assert float(d["minTempC"]) <= mt <= float(d["maxTempC"]), f"motor_temp_c={mt}"
    assert float(d["minTempC"]) <= it <= float(d["maxTempC"]), f"inverter_temp_c={it}"
    return f"Iq RMS={iq_rms:.3f} A, Vbus={vbus:.1f} V, 电机={mt:.1f}°C, 驱动板={it:.1f}°C"


def case_sensor_static(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    time.sleep(0.12)
    samples = sample_telemetry(ctx.link, 0.30, min_samples=6)
    out_pos = [s["output_position_rad"] for s in samples]
    mot_pos = [s["motor_position_rad"] for s in samples]
    jitter = max(out_pos) - min(out_pos)
    assert jitter <= float(d["maxEncoderJitterRad"]), f"encoder jitter={jitter}"
    assert all(math.isfinite(p) for p in mot_pos)
    return f"输出轴抖动={jitter:.5f} rad, 电机轴有效"


def case_torque_sensor_static(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    time.sleep(0.12)
    samples = sample_telemetry(ctx.link, 0.30, min_samples=6)
    torques = [s["load_torque_nm"] for s in samples]
    trq_mean = statistics.fmean(torques)
    trq_jitter = max(torques) - min(torques)
    assert abs(trq_mean) <= float(d["maxTorqueStaticAbsNm"]), f"trq_mean={trq_mean}"
    assert trq_jitter <= float(d["maxTorqueJitterNm"]), f"trq_jitter={trq_jitter}"
    return f"均值={trq_mean:+.4f} N·m, 抖动={trq_jitter:.4f} N·m"


def case_comm_pdo_test(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()

    def poll() -> Optional[Dict[str, Any]]:
        st = ctx.link.call("state.fast")["result"]
        if st.get("actualSampleHz", 0.0) >= float(d["minSampleHz"]) and st.get("txpdoValues"):
            return st
        return None

    fast = wait_until(poll, timeout=5.0, desc="live virtual telemetry stream")
    hz = float(fast["actualSampleHz"])
    tx_count = len(fast["txpdoValues"])
    assert tx_count >= 5

    ctx.link.call_sdo("sdo.refresh")
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.link.call("control.tune", {"values": {"velocity_kp": 1.75}})
    wait_until(
        lambda: any(
            p["id"] == "param.4310" and abs(p["active"] - 1.75) < 1e-4
            for p in ctx.link.call("test.virtual_state")["result"]["params"]
        ),
        timeout=3.0,
        desc="PDO tuning writeback",
    )
    ctx.link.call("control.tune", {"values": {"velocity_kp": 0.8}})

    ctx.link.call("control.set_torque_loop", {"enabled": False})
    wait_until(
        lambda: ctx.link.call("test.virtual_state")["result"].get("torqueLoopEnabled") is False,
        timeout=3.0,
        desc="torque loop PDO disable",
    )
    ctx.link.call("control.set_torque_loop", {"enabled": True})
    wait_until(
        lambda: ctx.link.call("test.virtual_state")["result"].get("torqueLoopEnabled") is True,
        timeout=3.0,
        desc="torque loop PDO enable",
    )

    ctx.link.call("control.set_sensorless", {"enabled": True})
    wait_until(
        lambda: ctx.link.call("test.virtual_state")["result"].get("sensorlessActive") is True,
        timeout=3.0,
        desc="sensorless bit enabled",
    )
    ctx.link.call("control.set_sensorless", {"enabled": False})
    wait_until(
        lambda: ctx.link.call("test.virtual_state")["result"].get("sensorlessActive") is False,
        timeout=3.0,
        desc="sensorless bit disabled",
    )
    return f"{hz:.0f} Hz, TxPDO={tx_count} 通道, PDO调参与控制开关通过"


def case_comm_sdo_test(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    full = ctx.link.call_sdo("sdo.refresh")["result"]
    entries = {e["id"]: e for e in full["sdoEntries"]}
    assert len(entries) >= 10 and entries["param.4310"]["writable"] is True
    orig = float(entries["param.4310"]["value"])
    target = round(orig + 0.15, 4)
    ctx.link.call_sdo("sdo.write", {"key": "param.4310", "value": target})
    after = ctx.link.call_sdo("sdo.refresh")["result"]
    readback = float(next(e for e in after["sdoEntries"] if e["id"] == "param.4310")["value"])
    assert abs(readback - target) < 1e-4, f"readback={readback}"
    ctx.link.call_sdo("sdo.write", {"key": "param.4310", "value": orig})
    return f"SDO {len(entries)} 项, param.4310={orig}->{target} 回读一致并已还原"


def case_cal_encoder(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("test.virtual_config", {"calibrationTicks": 40})
    ctx.link.call("workflow.start", {"id": "encoder_joint", "variant": "motor"})
    time.sleep(0.08)
    ctx.link.call("workflow.discard", {"id": "encoder_joint"})
    wait_until(
        lambda: (
            (st := ctx.link.call("state.fast")["result"])["disableAvailable"] is False
            and any(w["id"] == "encoder_joint" and w["phase"] == "idle" for w in st["workflows"])
        ),
        timeout=4.0,
        desc="encoder_joint discard settle",
    )
    return "encoder_joint 启动与中止清理通过"


def run_confirm_workflow(ctx: SimContext, wf_id: str, bit: int) -> str:
    ctx.ensure_disabled()
    ctx.link.call("test.virtual_config", {"calibrationTicks": 6})
    ctx.link.call("workflow.start", {"id": wf_id})
    wf = wait_until(
        lambda: next(
            (
                w
                for w in ctx.link.call("state.fast")["result"]["workflows"]
                if w["id"] == wf_id and w["phase"] == "pending_confirm"
            ),
            None,
        ),
        timeout=6.0,
        desc=f"{wf_id} pending_confirm",
    )
    ctx.link.call("workflow.confirm", {"id": wf_id})
    wait_until(
        lambda: (
            st
            if (st := ctx.link.call("test.virtual_state")["result"])["completedCalibrations"] & bit == bit
            and st["pendingConfirmStage"] == 0
            and (int(ctx.link.call("state.fast")["result"].get("txpdoValues", {}).get("completed_calibrations", 0)) & bit)
            == bit
            else None
        ),
        timeout=5.0,
        desc=f"{wf_id} commit",
    )
    return f"{wf_id} 完成并提交 (scatter={wf.get('scatterCount', 0)})"


def case_cal_electrical_zero(ctx: SimContext) -> str:
    return run_confirm_workflow(ctx, "electrical_zero", 1)


def case_cal_friction_id(ctx: SimContext) -> str:
    return run_confirm_workflow(ctx, "friction_id", 16)


def case_cal_torque_ripple(ctx: SimContext) -> str:
    return run_confirm_workflow(ctx, "torque_ripple", 32)


def case_cal_torque_zero(ctx: SimContext) -> str:
    return run_confirm_workflow(ctx, "load_torque_zero", 8)


def run_position_mode(ctx: SimContext, mode: int, label: str, delta: float) -> str:
    ctx.ensure_disabled()
    start_pos = float(ctx.link.call("state.fast")["result"]["txpdoValues"]["output_position_rad"])
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": start_pos}})
    ctx.ensure_enabled()
    try:
        target = start_pos + delta
        ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": target}})
        wait_until(
            lambda: (
                (st := ctx.link.call("test.virtual_state")["result"])["mode"] == mode
                and (
                    (delta > 0 and st["physics"]["outputPosRad"] > start_pos + delta * 0.3)
                    or (delta < 0 and st["physics"]["outputPosRad"] < start_pos + delta * 0.3)
                )
            ),
            timeout=3.0,
            desc=f"{label} response",
        )
        return f"{label}({mode}) 回显与位置跟踪响应正常"
    finally:
        ctx.ensure_disabled()


def run_velocity_mode(ctx: SimContext, mode: int, label: str, speed: float) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": speed}})
        wait_until(
            lambda: (
                (st := ctx.link.call("test.virtual_state")["result"])["mode"] == mode
                and st["physics"]["outputVelRadS"] > speed * 0.4
            ),
            timeout=3.0,
            desc=f"{label} response",
        )
        return f"{label}({mode}) 回显与速度响应正常"
    finally:
        ctx.ensure_disabled()


def run_torque_mode(ctx: SimContext, mode: int, label: str, torque: float) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": torque}})
        wait_until(
            lambda: (
                (st := ctx.link.call("test.virtual_state")["result"])["mode"] == mode
                and st["physics"]["iqA"] > 0.25
            ),
            timeout=3.0,
            desc=f"{label} response",
        )
        return f"{label}({mode}) 回显与电流响应正常"
    finally:
        ctx.ensure_disabled()


def run_mode_echo(ctx: SimContext, mode: int, label: str, target: float = 0.0) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": target}})
    ctx.ensure_enabled()
    try:
        wait_until(
            lambda: ctx.link.call("test.virtual_state")["result"]["mode"] == mode,
            timeout=3.0,
            desc=f"{label} mode echo",
        )
        return f"{label}({mode}) 模式切入与回显正常"
    finally:
        ctx.ensure_disabled()


def case_ctrl_mode_pp(ctx: SimContext) -> str:
    return run_position_mode(ctx, 1, "PP", 0.40)


def case_ctrl_mode_pv(ctx: SimContext) -> str:
    return run_velocity_mode(ctx, 3, "PV", 1.0)


def case_ctrl_mode_pt(ctx: SimContext) -> str:
    return run_torque_mode(ctx, 4, "PT", 1.2)


def case_ctrl_mode_csp(ctx: SimContext) -> str:
    return run_position_mode(ctx, 8, "CSP", 0.45)


def case_ctrl_mode_csv(ctx: SimContext) -> str:
    d = ctx.defaults
    spd = abs(float(d["lowSpeedRadS"]))
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        time.sleep(0.14)
        zero_samples = sample_telemetry(ctx.link, 0.30, min_samples=6)
        spd_rms = rms([s["output_speed_rad_s"] for s in zero_samples])
        iq_rms = rms([s["iq_a"] for s in zero_samples])
        assert spd_rms <= float(d["maxZeroSpeedRms"]), f"zero_speed_rms={spd_rms}"
        assert iq_rms <= float(d["maxZeroCurrentRms"]), f"zero_iq_rms={iq_rms}"

        ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": spd}})
        fwd = sample_telemetry(ctx.link, 0.40, min_samples=8)
        ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": -spd}})
        rev = sample_telemetry(ctx.link, 0.40, min_samples=8)
        ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
        fwd_mean = statistics.fmean(s["output_speed_rad_s"] for s in fwd[len(fwd) // 2 :])
        rev_mean = statistics.fmean(s["output_speed_rad_s"] for s in rev[len(rev) // 2 :])
        peak_iq = max(abs(s["iq_a"]) for s in (fwd + rev))
        assert fwd_mean > spd * 0.45, f"fwd_mean={fwd_mean}"
        assert rev_mean < -spd * 0.45, f"rev_mean={rev_mean}"
        assert peak_iq <= float(d["maxLowSpeedCurrentA"]), f"peak_iq={peak_iq}"
        return f"CSV(9) 零速RMS={spd_rms:.4f}, 正转={fwd_mean:+.3f}, 反转={rev_mean:+.3f}, 峰值Iq={peak_iq:.2f} A"
    finally:
        ctx.ensure_disabled()


def case_ctrl_mode_cst(ctx: SimContext) -> str:
    return run_torque_mode(ctx, 10, "CST", 1.2)


def case_ctrl_mode_pd(ctx: SimContext) -> str:
    return run_position_mode(ctx, -128, "PD", -0.40)


def case_ctrl_mode_hm(ctx: SimContext) -> str:
    return run_mode_echo(ctx, 6, "HM", 0.0)


def case_ctrl_mode_asc(ctx: SimContext) -> str:
    return run_mode_echo(ctx, -124, "ASC", 0.0)


def case_ctrl_mode_if(ctx: SimContext) -> str:
    return run_mode_echo(ctx, -126, "IF", 0.2)


def case_ctrl_mode_vf(ctx: SimContext) -> str:
    return run_mode_echo(ctx, -125, "VF", 0.2)


def case_perf_rated_load(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 3.0}})
    ctx.ensure_enabled()
    try:
        samples = sample_telemetry(ctx.link, 0.30, min_samples=6)
        vel = statistics.fmean(s["output_speed_rad_s"] for s in samples[len(samples) // 2 :])
        temp = statistics.fmean(s["motor_temp_c"] for s in samples)
        assert vel > 1.0 and math.isfinite(temp)
        return f"额定试跑速度={vel:.2f} rad/s, 电机={temp:.1f}°C"
    finally:
        ctx.ensure_disabled()


def case_perf_peak_load(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 10, "rxpdo.target": 3.0}})
    ctx.ensure_enabled()
    try:
        samples = sample_telemetry(ctx.link, 0.25, min_samples=5)
        peak_iq = max(abs(s["iq_a"]) for s in samples)
        assert peak_iq > 0.3
        return f"峰值短时加载峰值 Iq={peak_iq:.2f} A, 无过流保护误触发"
    finally:
        ctx.ensure_disabled()


def case_perf_dynamic_response(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    ctx.link.call("waveform.set", {"channel": "target", "patch": {"shape": "sine", "amplitude": 2.0, "frequencyHz": 3.0}})
    ctx.link.call("waveform.toggle", {"running": True})
    try:
        samples = sample_telemetry(ctx.link, 0.40, min_samples=8)
        speeds = [s["output_speed_rad_s"] for s in samples]
        span_spd = max(speeds) - min(speeds)
        assert span_spd > 0.4, f"span_spd={span_spd}"
        return f"正弦激励动态跟踪峰峰值={span_spd:.2f} rad/s"
    finally:
        ctx.ensure_disabled()


def case_safety_state_guard(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    st = ctx.link.call("state.fast")["result"]
    sw = int(st["txpdoValues"]["statusword"])
    faults = int(st["txpdoValues"].get("fault_bits", 0))
    assert sw == 0x21 and faults == 0
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    en_sw = int(ctx.link.call("state.fast")["result"]["txpdoValues"]["statusword"])
    ctx.ensure_disabled()
    time.sleep(0.14)
    post = sample_telemetry(ctx.link, 0.20, min_samples=4)
    iq_rms = rms([s["iq_a"] for s in post])
    assert iq_rms <= float(d["maxZeroCurrentRms"])
    return f"就绪 0x{sw:04X} -> 使能 0x{en_sw:04X} -> 失能 Iq RMS={iq_rms:.3f} A"


def case_fault_safety_manual(ctx: SimContext) -> str:
    ctx.ensure_enabled()
    ctx.link.call("test.inject_fault", {"faultBits": 8, "errorCode": 0x3220, "persistent": True})
    wait_until(
        lambda: (
            (st := ctx.link.call("state.fast")["result"])["enabled"] is False
            and int(st["txpdoValues"].get("fault_bits", 0)) == 8
        ),
        timeout=4.0,
        desc="fault revokes enable",
    )
    rejected = ctx.link.call("conn.clear_fault", allow_error=True)
    assert rejected.get("error") is not None, "persistent fault must reject clear"
    ctx.link.call("test.clear_condition")
    ctx.link.call("conn.clear_fault")
    st = ctx.link.call("state.fast")["result"]
    assert int(st["txpdoValues"].get("fault_bits", -1)) == 0
    assert int(st["txpdoValues"].get("statusword", 0)) == 0x21
    return "持久故障撤销使能 + 拒绝误清 + 解除后 6->128->6 恢复就绪"


def case_sdo_flash_reboot(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    full = ctx.link.call_sdo("sdo.write", {"key": "param.4310", "value": 2.75})["result"]
    e_kp = next(e for e in full["sdoEntries"] if e["id"] == "param.4310")
    assert abs(e_kp["value"] - 2.75) < 1e-4 and e_kp["modified"] is True

    full = ctx.link.call_sdo("sdo.save_flash")["result"]
    e_kp = next(e for e in full["sdoEntries"] if e["id"] == "param.4310")
    assert abs(e_kp["savedValue"] - 2.75) < 1e-4 and e_kp["modified"] is False

    ctx.link.call_sdo("sdo.write", {"key": "param.4320", "value": 88.0})
    boot_before = int(ctx.link.call("test.virtual_state")["result"]["boot"])
    ctx.link.call("conn.reboot")
    wait_until(
        lambda: int(ctx.link.call("test.virtual_state")["result"]["boot"]) > boot_before,
        timeout=4.0,
        desc="virtual actuator reboot",
    )
    full = ctx.link.call_sdo("sdo.refresh")["result"]
    entries = {e["id"]: e for e in full["sdoEntries"]}
    assert abs(entries["param.4310"]["value"] - 2.75) < 1e-4
    assert abs(entries["param.4310"]["savedValue"] - 2.75) < 1e-4
    assert abs(entries["param.4320"]["value"] - 15.0) < 1e-4

    full = ctx.link.call_sdo("sdo.restore_defaults")["result"]
    entries = {e["id"]: e for e in full["sdoEntries"]}
    assert abs(entries["param.4310"]["value"] - 0.8) < 1e-4
    ctx.link.call_sdo("sdo.save_flash")
    return "Flash 保存/软重启回读/未保存回滚/恢复默认一致"


def case_power_cycle_manual(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call_sdo("sdo.write", {"key": "param.4310", "value": 1.95})
    ctx.link.call_sdo("sdo.save_flash")
    ctx.link.call("conn.disconnect")
    wait_until(lambda: ctx.link.call("state.fast")["result"]["connected"] is False, timeout=4.0, desc="disconnect")
    ctx.link.call("test.virtual_reboot")
    res = ctx.link.call("conn.connect", {"deviceSn": "SIL-E2E-001"})["result"]
    assert res["connected"] is True, res
    wait_until(
        lambda: ctx.link.call("state.fast")["result"].get("actualSampleHz", 0.0) >= 10.0,
        timeout=5.0,
        desc="reconnect telemetry",
    )
    full = ctx.link.call_sdo("sdo.refresh")["result"]
    kp = next(e for e in full["sdoEntries"] if e["id"] == "param.4310")
    assert abs(kp["value"] - 1.95) < 1e-4 and abs(kp["savedValue"] - 1.95) < 1e-4, kp
    ctx.link.call_sdo("sdo.write", {"key": "param.4310", "value": 0.8})
    ctx.link.call_sdo("sdo.save_flash")
    return "断连 + 模拟掉电重启 + 重连回读 1.95 一致并已恢复"


def case_scope_live_stream(ctx: SimContext) -> str:
    ctx.scope.call("scope.clear")
    ctx.link.call("control.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    ctx.link.call("waveform.set", {"channel": "target", "patch": {"shape": "sine", "amplitude": 2.0, "frequencyHz": 3.0}})
    ctx.link.call("waveform.toggle", {"running": True})
    try:
        diag = wait_until(
            lambda: (
                d
                if (d := ctx.scope.call("scope.diagnostics")["result"])["bufferedRows"] >= 30
                and (sp := d["channelStats"].get("output_speed_rad_s"))
                and (sp["max"] - sp["min"]) > 0.5
                and (iq := d["channelStats"].get("iq_a"))
                and (iq["max"] - iq["min"]) > 0.1
                else None
            ),
            timeout=6.0,
            desc="rtscope live waveform response",
        )
        assert diag["sampleSeq"] >= 30
        ctx.scope.call("scope.action", {"action": "toggle_pause"})
        ctx.scope.call("scope.action", {"action": "set_window_s", "windowS": 1.5})
        ctx.scope.call("scope.action", {"action": "set_scale_mode", "scaleMode": "single"})
        ctx.scope.call("scope.action", {"action": "set_trigger_mode", "mode": "normal"})
        ctx.scope.call("scope.action", {"action": "set_trigger_channel", "channel": "iq_a"})
        ctx.scope.call("scope.action", {"action": "set_trigger_level", "level": 0.2})
        ctx.scope.call("scope.action", {"action": "set_trigger_edge", "edge": "rising"})
        d2 = ctx.scope.call("scope.diagnostics")["result"]
        assert d2["paused"] is True and abs(d2["windowS"] - 1.5) < 1e-6 and d2["scaleMode"] == "single", d2
        assert d2["trigger"]["mode"] == "normal" and d2["trigger"]["channel"] == "iq_a", d2["trigger"]
        ctx.scope.call("scope.action", {"action": "toggle_pause"})
        return f"buffered={diag['bufferedRows']} rows, seq={diag['sampleSeq']}"
    finally:
        ctx.ensure_disabled()


def case_gravity_comp_manual(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    wait_until(
        lambda: abs(float(ctx.link.call("state.fast")["result"].get("txpdoValues", {}).get("output_speed_rad_s", 0.0)))
        < 0.02,
        timeout=4.0,
        desc="output shaft settled",
    )
    cap = ctx.link.call("gravity.capture_ref")["result"]
    assert cap.get("gravity", {}).get("referenceRad") is not None, cap.get("gravity")
    chk = ctx.link.call("gravity.check_id")["result"]
    assert "ready" in chk and "positionWindowRad" in chk, chk
    return f"单摆基准={cap['gravity']['referenceRad']:.3f} rad, check_id ready={chk['ready']}"


def case_midi_sound_manual(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    demo = ctx.link.call("midi.demo")["result"]
    midi_state = demo.get("midi") or {}
    assert midi_state.get("songName") and len(midi_state.get("notes") or []) > 0, midi_state
    playing = ctx.link.call("midi.toggle_play")["result"]
    assert playing.get("midi", {}).get("playing") is True, playing.get("midi")
    time.sleep(0.12)
    paused = ctx.link.call("midi.toggle_play")["result"]
    assert paused.get("midi", {}).get("paused") is True or paused.get("midi", {}).get("playing") is False
    ctx.link.call("midi.stop")
    ctx.ensure_disabled()
    wait_until(
        lambda: ctx.link.call("state.fast")["result"].get("disableAvailable") is False,
        timeout=3.0,
        desc="midi stop settle",
    )
    return f"MIDI 示例({midi_state['songName']})加载, 起播, 暂停, 停止与安全停机链路通过"


CASE_RUNNERS: Dict[str, Callable[[SimContext], str]] = {
    "board_power_thermal": case_board_power_thermal,
    "sensor_static": case_sensor_static,
    "torque_sensor_static": case_torque_sensor_static,
    "comm_pdo_test": case_comm_pdo_test,
    "comm_sdo_test": case_comm_sdo_test,
    "cal_encoder": case_cal_encoder,
    "cal_electrical_zero": case_cal_electrical_zero,
    "cal_friction_id": case_cal_friction_id,
    "cal_torque_ripple": case_cal_torque_ripple,
    "cal_torque_zero": case_cal_torque_zero,
    "ctrl_mode_pp": case_ctrl_mode_pp,
    "ctrl_mode_pv": case_ctrl_mode_pv,
    "ctrl_mode_pt": case_ctrl_mode_pt,
    "ctrl_mode_csp": case_ctrl_mode_csp,
    "ctrl_mode_csv": case_ctrl_mode_csv,
    "ctrl_mode_cst": case_ctrl_mode_cst,
    "ctrl_mode_pd": case_ctrl_mode_pd,
    "ctrl_mode_hm": case_ctrl_mode_hm,
    "ctrl_mode_asc": case_ctrl_mode_asc,
    "ctrl_mode_if": case_ctrl_mode_if,
    "ctrl_mode_vf": case_ctrl_mode_vf,
    "perf_rated_load": case_perf_rated_load,
    "perf_peak_load": case_perf_peak_load,
    "perf_dynamic_response": case_perf_dynamic_response,
    "safety_state_guard": case_safety_state_guard,
    "fault_safety_manual": case_fault_safety_manual,
    "sdo_flash_reboot": case_sdo_flash_reboot,
    "power_cycle_manual": case_power_cycle_manual,
    "scope_live_stream": case_scope_live_stream,
    "gravity_comp_manual": case_gravity_comp_manual,
    "midi_sound_manual": case_midi_sound_manual,
}


def run_sil_e2e(bin_dir: Path, project_path: Path) -> None:
    suite = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    cases = [c for c in suite["cases"] if c.get("simCase", True)]
    missing = [c["id"] for c in cases if c["id"] not in CASE_RUNNERS]
    assert not missing, f"仿真测试缺少与 catalog/hardware_tests.json 对齐的用例: {missing}"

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
            link.call("conn.set", {"transport": "virtual", "sampleHz": float(suite["defaults"]["sampleHz"])})
            link.call("test.virtual_config", {"calibrationTicks": 6})
            conn_res = link.call("conn.connect", {"deviceSn": "SIL-E2E-001"})["result"]
            assert conn_res["connected"] is True, conn_res

            ctx = SimContext(link=link, scope=scope, rtlink=rtlink, work=work, env=env, defaults=suite["defaults"])
            total = len(cases)
            for idx, item in enumerate(cases, start=1):
                cid = item["id"]
                detail = CASE_RUNNERS[cid](ctx)
                print(f"PASS [{idx:02d}/{total}] {cid} ({item['title']}) — {detail}", flush=True)

            ctx.ensure_disabled()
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
    print(f"PASS 第3层无头仿真全清单 {len(cases)}/{len(cases)} 项通过 ({project_path.parent.name})", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="第 3 层: 无头虚拟执行器全清单 SIL 仿真测试 (对齐实机测试清单)")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    run_sil_e2e(args.bin_dir.resolve(), args.project.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
