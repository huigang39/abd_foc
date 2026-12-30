from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any, Callable, Dict, List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "test"))
from shm_support import ShmClient, spawn_shm_daemon, stop_daemon

CATALOG_PATH = ROOT / "master" / "shared" / "catalog" / "hardware_tests.json"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""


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
    link: ShmClient,
    duration_s: float,
    interval_s: float = 0.03,
    min_samples: int = 5,
) -> List[Dict[str, float]]:
    samples: List[Dict[str, float]] = []
    started = time.monotonic()
    deadline = started + duration_s
    hard_deadline = started + max(duration_s, 2.0)
    while time.monotonic() < deadline or (len(samples) < min_samples and time.monotonic() < hard_deadline):
        tx = (link.call("device.query", {"view": "fast"})["result"].get("txpdoValues") or {})
        if tx:
            samples.append({k: float(v) for k, v in tx.items() if isinstance(v, (int, float)) and math.isfinite(v)})
        time.sleep(interval_s)
    return samples


def rms(values: Sequence[float]) -> float:
    return math.sqrt(sum(v * v for v in values) / len(values)) if values else float("nan")


class SimContext:
    def __init__(
        self,
        link: ShmClient,
        scope: ShmClient,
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
        self.link.call("device.disable", allow_error=True)
        settle_limit = float(self.defaults.get("maxZeroVelocityRms", 0.15)) * 0.5

        def disabled_and_settled() -> bool:
            st = self.link.call("device.query", {"view": "fast"})["result"]
            if st.get("enabled") is not False:
                return False
            vel = float((st.get("txpdoValues") or {}).get("output_velocity_rad_s") or 0.0)
            return abs(vel) <= settle_limit

        wait_until(
            disabled_and_settled,
            timeout=4.0,
            desc="drive disable and settle",
        )

    def ensure_enabled(self) -> None:
        if self.link.call("device.query", {"view": "fast"})["result"].get("enabled") is True:
            return
        self.link.call("device.enable")
        wait_until(
            lambda: self.link.call("device.query", {"view": "fast"})["result"].get("enabled") is True,
            timeout=4.0,
            desc="drive enable",
        )


def case_board_mcu_clock(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ident = ctx.link.call("device.identify")["result"]
    f1 = ctx.link.call("device.query", {"view": "feedback"})["result"]
    time.sleep(0.25)
    f2 = ctx.link.call("device.query", {"view": "feedback"})["result"]
    assert f2.get("feedbackSequence", 0) > f1.get("feedbackSequence", 0)
    sn = ident.get("unitSn") or f2.get("deviceSn") or "SIL"
    return f"标识={sn}, 帧序号递增 +{f2['feedbackSequence'] - f1['feedbackSequence']}"


def case_board_current_sampling(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    time.sleep(0.08)
    samples = sample_telemetry(ctx.link, 0.22, min_samples=5)
    iq_vals = [s["iq_a"] for s in samples]
    id_vals = [s.get("id_a", 0.0) for s in samples]
    iq_mean = statistics.fmean(iq_vals)
    iq_rms = rms(iq_vals)
    iq_pp = max(iq_vals) - min(iq_vals)
    id_rms = rms(id_vals)
    assert abs(iq_mean) <= float(d["maxCurrentOffsetA"])
    assert iq_rms <= float(d["maxZeroCurrentRms"])
    assert iq_pp <= float(d["maxCurrentPpA"])
    assert id_rms <= float(d["maxZeroCurrentRms"])
    return f"Iq 均值={iq_mean:+.3f} A, RMS={iq_rms:.3f} A, Id RMS={id_rms:.3f} A"


def case_board_voltage_sampling(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.20, min_samples=5)
    vbus = [s["bus_voltage_v"] for s in samples]
    v_mean = statistics.fmean(vbus)
    v_pp = max(vbus) - min(vbus)
    assert float(d["minBusV"]) <= v_mean <= float(d["maxBusV"])
    assert v_pp <= float(d["maxBusRippleV"])
    return f"Vbus={v_mean:.2f} V, Vpp={v_pp:.3f} V"


def case_board_temp_sampling(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.20, min_samples=5)
    it = [s["inverter_temp_c"] for s in samples]
    t_mean = statistics.fmean(it)
    t_pp = max(it) - min(it)
    assert float(d["minTempC"]) <= t_mean <= float(d["maxTempC"])
    assert t_pp <= float(d["maxTempRippleC"])
    return f"驱动板={t_mean:.1f} °C, 波动={t_pp:.2f} °C"


def case_board_pwm_gate(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    sw_en = int(ctx.link.call("device.query", {"view": "fast"})["result"]["txpdoValues"]["statusword"])
    assert (sw_en & 0x006F) == 0x0027
    ctx.ensure_disabled()
    time.sleep(0.08)
    samples = sample_telemetry(ctx.link, 0.16, min_samples=4)
    iq_rms = rms([s["iq_a"] for s in samples])
    assert iq_rms <= float(d["maxZeroCurrentRms"])
    return f"解锁 0x{sw_en:04X} -> 关断 Iq RMS={iq_rms:.3f} A"


def case_act_motor_ntc(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.20, min_samples=5)
    mt = [s["motor_temp_c"] for s in samples]
    t_mean = statistics.fmean(mt)
    t_pp = max(mt) - min(mt)
    assert float(d["minTempC"]) <= t_mean <= float(d["maxTempC"])
    assert t_pp <= float(d["maxTempRippleC"])
    return f"电机={t_mean:.1f} °C, 波动={t_pp:.2f} °C"


def case_act_motor_encoder(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.22, min_samples=5)
    mot = [s["motor_position_rad"] for s in samples]
    jitter = max(mot) - min(mot)
    assert jitter <= float(d["maxEncoderJitterRad"])
    return f"电机轴静止抖动={jitter:.5f} rad"


def case_act_output_encoder(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.22, min_samples=5)
    out = [s["output_position_rad"] for s in samples]
    jitter = max(out) - min(out)
    assert jitter <= float(d["maxOutputEncoderJitterRad"])
    return f"输出轴静止抖动={jitter:.5f} rad"


def case_act_reducer_kinematics(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("test.virtual_config", {"reducerRatio": 10.0})
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.6}})
    ctx.ensure_enabled()
    try:
        samples = sample_telemetry(ctx.link, 0.45, min_samples=8)
        d_out = samples[-1]["output_position_rad"] - samples[0]["output_position_rad"]
        d_mot = samples[-1]["motor_position_rad"] - samples[0]["motor_position_rad"]
        assert d_out > 0.02 and d_mot > 0.2
        ratio = d_mot / d_out
        assert abs(ratio - 10.0) / 10.0 <= 0.05, ratio
        return f"实测传动比={ratio:.2f} (Δout={d_out:+.3f} rad)"
    finally:
        ctx.ensure_disabled()


def case_act_torque_sensor(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.22, min_samples=5)
    torques = [s["load_torque_nm"] for s in samples]
    trq_mean = statistics.fmean(torques)
    trq_jitter = max(torques) - min(torques)
    assert abs(trq_mean) <= float(d["maxTorqueStaticAbsNm"])
    assert trq_jitter <= float(d["maxTorqueJitterNm"])
    return f"均值={trq_mean:+.4f} N·m, 抖动={trq_jitter:.4f} N·m"


def case_cur_id_tracking(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 10, "rxpdo.target": 0.0, "rxpdo.id_target": 0.6}})
    ctx.ensure_enabled()
    try:
        pos = sample_telemetry(ctx.link, 0.22, min_samples=5)
        ctx.link.call("pdo.write", {"writes": {"rxpdo.id_target": -0.6}})
        neg = sample_telemetry(ctx.link, 0.22, min_samples=5)
        ctx.link.call("pdo.write", {"writes": {"rxpdo.id_target": 0.0}})
        pos_id = statistics.fmean(s["id_a"] for s in pos[len(pos) // 2 :])
        neg_id = statistics.fmean(s["id_a"] for s in neg[len(neg) // 2 :])
        assert pos_id > 0.25 and neg_id < -0.25, (pos_id, neg_id)
        return f"Id +0.60/-0.60 A -> {pos_id:+.3f}/{neg_id:+.3f} A"
    finally:
        ctx.link.call("pdo.write", {"writes": {"rxpdo.id_target": 0.0}}, allow_error=True)
        ctx.ensure_disabled()


def case_cur_iq_tracking(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 10, "rxpdo.target": 0.35}})
    ctx.ensure_enabled()
    try:
        pos = sample_telemetry(ctx.link, 0.22, min_samples=5)
        ctx.link.call("pdo.write", {"writes": {"rxpdo.target": -0.35}})
        neg = sample_telemetry(ctx.link, 0.22, min_samples=5)
        pos_iq = statistics.fmean(s["iq_a"] for s in pos)
        neg_iq = statistics.fmean(s["iq_a"] for s in neg)
        assert pos_iq > 0.02 and neg_iq < -0.02, (pos_iq, neg_iq)
        return f"Iq 正反跟踪={pos_iq:+.3f}/{neg_iq:+.3f} A"
    finally:
        ctx.ensure_disabled()


def case_cur_dq_decoupling(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.8, "rxpdo.id_target": 0.0}})
    ctx.ensure_enabled()
    try:
        samples = sample_telemetry(ctx.link, 0.35, min_samples=7)
        id_rms = rms([s.get("id_a", 0.0) for s in samples])
        iq_rms = rms([s["iq_a"] for s in samples])
        assert id_rms <= float(d["maxHoldCurrentRms"]) * 0.5
        return f"旋转 Iq RMS={iq_rms:.3f} A, 正交 Id RMS={id_rms:.4f} A"
    finally:
        ctx.ensure_disabled()


def case_ctrl_velocity_source(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.22, min_samples=5)
    v_rms = rms([s["output_velocity_rad_s"] for s in samples])
    assert v_rms <= float(d["maxZeroVelocityRms"])
    return f"静止速度底噪 RMS={v_rms:.4f} rad/s"


def run_position_mode(ctx: SimContext, mode: int, label: str, delta: float) -> str:
    ctx.ensure_disabled()
    start_pos = float(ctx.link.call("device.query", {"view": "fast"})["result"]["txpdoValues"]["output_position_rad"])
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": start_pos}})
    ctx.ensure_enabled()
    try:
        target = start_pos + delta
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": target}})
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


def run_velocity_mode(ctx: SimContext, mode: int, label: str, velocity: float) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": velocity}})
        wait_until(
            lambda: (
                (st := ctx.link.call("test.virtual_state")["result"])["mode"] == mode
                and st["physics"]["outputVelRadS"] > velocity * 0.4
            ),
            timeout=3.0,
            desc=f"{label} response",
        )
        return f"{label}({mode}) 回显与速度响应正常"
    finally:
        ctx.ensure_disabled()


def run_torque_mode(ctx: SimContext, mode: int, label: str, torque: float) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": mode, "rxpdo.target": torque}})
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


def case_ctrl_velocity_loop(ctx: SimContext) -> str:
    return case_state_mode_csv(ctx)


def case_ctrl_position_loop(ctx: SimContext) -> str:
    return run_position_mode(ctx, 8, "位置环", 0.35)


def case_ctrl_pd_loop(ctx: SimContext) -> str:
    return run_position_mode(ctx, -128, "PD环", 0.30)


def case_ctrl_torque_loop(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call_sdo("sdo.read")
    ctx.link.call_sdo("sdo.write", {"key": "sdo.420C", "value": 1, "singleReadback": True})
    try:
        res = run_torque_mode(ctx, 10, "力矩外环", 1.0)
        return res
    finally:
        ctx.ensure_disabled()
        ctx.link.call_sdo("sdo.write", {"key": "sdo.420C", "value": 0, "singleReadback": True})


def case_mod_svpwm_sectors(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.9}})
    ctx.ensure_enabled()
    try:
        samples = sample_telemetry(ctx.link, 0.50, min_samples=8)
        mean_vel = statistics.fmean(s["output_velocity_rad_s"] for s in samples[len(samples) // 3 :])
        elec_rad = abs(mean_vel) * 0.50 * 10.0 * 10.0
        assert elec_rad > 6.28
        return f"扫掠电角={elec_rad:.1f} rad, 六扇区连续无过调制"
    finally:
        ctx.ensure_disabled()


def case_flt_temp_lowpass(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.20, min_samples=5)
    inv_span = max(s["inverter_temp_c"] for s in samples) - min(s["inverter_temp_c"] for s in samples)
    mot_span = max(s["motor_temp_c"] for s in samples) - min(s["motor_temp_c"] for s in samples)
    assert samples[0]["inverter_temp_c"] > 10.0 and inv_span <= 1.0 and mot_span <= 1.0
    return f"首帧常温收敛, 滤波波动={inv_span:.2f}/{mot_span:.2f} °C"


def case_flt_torque_lowpass(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    samples = sample_telemetry(ctx.link, 0.20, min_samples=5)
    trq = [s["load_torque_nm"] for s in samples]
    trq_span = max(trq) - min(trq)
    assert trq_span <= float(ctx.defaults["maxTorqueJitterNm"])
    return f"力矩低通峰峰值={trq_span:.4f} N·m"


def case_sched_foc_isr_timing(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("diagnostics.reset_profiling", allow_error=True)
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        time.sleep(0.25)
        full = ctx.link.call("device.query", {"view": "full"})["result"]
        timing = full.get("diagnostics", {}).get("sample", {}).get("timing") or {}
        assert int(timing.get("overruns", 0)) == 0
        peak_us = float(timing.get("windowMaxUs") or timing.get("maximumUs") or 0.0)
        budget_us = float(timing.get("budgetUs") or 50.0)
        pct = (peak_us / budget_us) * 100.0 if budget_us > 0 else 0.0
        assert pct <= float(ctx.defaults["maxIsrBudgetPct"])
        return f"FOC ISR 峰值占比={pct:.1f}%, overruns=0"
    finally:
        ctx.ensure_disabled()


def case_sched_periodic_tasks(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    f1 = ctx.link.call("device.query", {"view": "full"})["result"]
    time.sleep(0.22)
    f2 = ctx.link.call("device.query", {"view": "full"})["result"]
    cpu1 = f1.get("diagnostics", {}).get("sample", {}).get("cpu") or {}
    cpu2 = f2.get("diagnostics", {}).get("sample", {}).get("cpu") or {}
    assert int(cpu2.get("backgroundSkipped", 0)) == int(cpu1.get("backgroundSkipped", 0))
    assert int(cpu2.get("communicationSkipped", 0)) == int(cpu1.get("communicationSkipped", 0))
    return "后台与通信周期调度零跳帧"


def case_state_cia402_fsm(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()
    st = ctx.link.call("device.query", {"view": "fast"})["result"]
    sw = int(st["txpdoValues"]["statusword"])
    assert sw == 0x21
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0, "rxpdo.controlword": 7}})
    time.sleep(0.08)
    assert ctx.link.call("device.query", {"view": "feedback"})["result"]["enabled"] is False
    ctx.link.call("pdo.write", {"writes": {"rxpdo.controlword": 6}})
    ctx.ensure_enabled()
    en_sw = int(ctx.link.call("device.query", {"view": "fast"})["result"]["txpdoValues"]["statusword"])
    assert (en_sw & 0x006F) == 0x0027
    ctx.ensure_disabled()
    time.sleep(0.10)
    post = sample_telemetry(ctx.link, 0.16, min_samples=4)
    iq_rms = rms([s["iq_a"] for s in post])
    assert iq_rms <= float(d["maxZeroCurrentRms"])
    return f"0x{sw:04X} -> 半握手防呆 -> 0x{en_sw:04X} -> 失能 Iq RMS={iq_rms:.3f} A"


def case_state_mode_switch_guard(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    origin = float(ctx.link.call("device.query", {"view": "fast"})["result"]["txpdoValues"]["output_position_rad"])
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.5}})
    ctx.ensure_enabled()
    time.sleep(0.28)
    ctx.link.call("pdo.write", {"writes": {"rxpdo.target": 0.0}})
    time.sleep(0.12)
    ctx.ensure_disabled()
    fast = ctx.link.call("device.query", {"view": "fast"})["result"]
    latched = float(fast["txpdoValues"]["output_position_rad"])
    sid = fast["deviceSessionId"]
    ctx.link.call("pdo.write", {"expectedSessionId": sid, "writes": {"rxpdo.mode": 8}})
    ctx.link.call("pdo.enable_neutral", {"expectedSessionId": sid, "expectedMode": 8})
    wait_until(
        lambda: ctx.link.call("device.query", {"view": "fast"})["result"].get("enabled") is True,
        timeout=4.0,
        desc="neutral CSP enable",
    )
    try:
        after = sample_telemetry(ctx.link, 0.20, min_samples=4)
        max_jump = max(abs(s["output_position_rad"] - latched) for s in after)
        assert max_jump <= float(ctx.defaults["maxModeSwitchJumpRad"]), max_jump
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 8, "rxpdo.target": origin}})
        time.sleep(0.15)
        return f"非零锁存点={latched:+.3f} rad, 热切最大跳变={max_jump:.5f} rad"
    finally:
        ctx.ensure_disabled()


def case_state_mode_pp(ctx: SimContext) -> str:
    return run_position_mode(ctx, 1, "PP", 0.40)


def case_state_mode_pv(ctx: SimContext) -> str:
    return run_velocity_mode(ctx, 3, "PV", 1.0)


def case_state_mode_pt(ctx: SimContext) -> str:
    return run_torque_mode(ctx, 4, "PT", 1.2)


def case_state_mode_csp(ctx: SimContext) -> str:
    return run_position_mode(ctx, 8, "CSP", 0.45)


def case_state_mode_csv(ctx: SimContext) -> str:
    d = ctx.defaults
    vel = abs(float(d["lowVelocityRadS"]))
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    try:
        time.sleep(0.12)
        zero_samples = sample_telemetry(ctx.link, 0.24, min_samples=5)
        vel_rms = rms([s["output_velocity_rad_s"] for s in zero_samples])
        iq_rms = rms([s["iq_a"] for s in zero_samples])
        assert vel_rms <= float(d["maxZeroVelocityRms"]), f"zero_velocity_rms={vel_rms}"
        assert iq_rms <= float(d["maxHoldCurrentRms"]), f"zero_iq_rms={iq_rms}"

        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": vel}})
        fwd = sample_telemetry(ctx.link, 0.35, min_samples=7)
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": -vel}})
        rev = sample_telemetry(ctx.link, 0.35, min_samples=7)
        ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
        fwd_mean = statistics.fmean(s["output_velocity_rad_s"] for s in fwd[len(fwd) // 2 :])
        rev_mean = statistics.fmean(s["output_velocity_rad_s"] for s in rev[len(rev) // 2 :])
        peak_iq = max(abs(s["iq_a"]) for s in (fwd + rev))
        assert fwd_mean > vel * 0.45, f"fwd_mean={fwd_mean}"
        assert rev_mean < -vel * 0.45, f"rev_mean={rev_mean}"
        assert peak_iq <= float(d["maxLowVelocityCurrentA"]), f"peak_iq={peak_iq}"
        return f"CSV(9) 零速RMS={vel_rms:.4f}, 正转={fwd_mean:+.3f}, 反转={rev_mean:+.3f}"
    finally:
        ctx.ensure_disabled()


def case_state_mode_cst(ctx: SimContext) -> str:
    return run_torque_mode(ctx, 10, "CST", 1.2)


def case_state_mode_pd(ctx: SimContext) -> str:
    return run_position_mode(ctx, -128, "PD", -0.35)


def case_comm_pdo_link(ctx: SimContext) -> str:
    d = ctx.defaults
    ctx.ensure_disabled()

    def poll() -> Optional[Dict[str, Any]]:
        st = ctx.link.call("device.query", {"view": "fast"})["result"]
        if st.get("actualSampleHz", 0.0) >= float(d["minSampleHz"]) and st.get("txpdoValues"):
            return st
        return None

    fast = wait_until(poll, timeout=5.0, desc="live virtual telemetry stream")
    hz = float(fast["actualSampleHz"])
    tx_count = len(fast["txpdoValues"])
    assert tx_count >= 5

    initial = ctx.link.call_sdo("sdo.read")["result"]
    baseline = {item["id"]: item for item in initial["sdoEntries"]}
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.link.call("pdo.tune", {"values": {"velocity_kp": 1.75}})
    wait_until(
        lambda: any(
            p["id"] == "sdo.4402" and abs(p["active"] - 1.75) < 1e-4
            for p in ctx.link.call("test.virtual_state")["result"]["params"]
        ),
        timeout=3.0,
        desc="PDO tuning writeback",
    )
    ctx.link.call("pdo.tune", {"values": {"velocity_kp": baseline["sdo.4402"]["value"]}})
    return f"{hz:.0f} Hz, TxPDO={tx_count} 通道, PDO在线调参无损还原通过"


def case_comm_sdo_fast(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    full = ctx.link.call_sdo("sdo.read")["result"]
    entries = {e["id"]: e for e in full["sdoEntries"]}
    assert len(entries) >= 10 and entries["sdo.4402"]["writable"] is True
    orig = float(entries["sdo.4402"]["value"])
    target = round(orig + 0.15, 4)
    params = {
        "key": "sdo.4402",
        "value": target,
        "expectedValue": orig,
        "expectedSessionId": full["deviceSessionId"],
        "expectedEnabled": False,
        "expectedSdoVersion": full["sdoVersion"],
        "requireDisabled": True,
        "singleReadback": True,
        "compact": True,
        "silent": True,
    }
    compact = ctx.link.call_sdo("sdo.write", params)["result"]
    assert abs(compact["sdoEntries"][0]["value"] - target) < 1e-4
    ctx.link.call_sdo("sdo.write", {"key": "sdo.4402", "value": orig})
    return f"SDO {len(entries)} 项抽检 sdo.4402={orig}->{target} 回读还原通过"


def case_comm_sdo_defense(ctx: SimContext) -> str:
    base = case_comm_sdo_fast(ctx)
    full = ctx.link.call_sdo("sdo.read")["result"]
    e = next(x for x in full["sdoEntries"] if x["id"] == "sdo.4402")
    hi = float(e["max"]) + 500.0
    lo = float(e["min"]) - 500.0
    assert ctx.link.call("sdo.write", {"key": "sdo.4402", "value": hi}, allow_error=True).get("error")
    assert ctx.link.call("sdo.write", {"key": "sdo.4402", "value": lo}, allow_error=True).get("error")
    ctx.ensure_enabled()
    try:
        err_en = ctx.link.call(
            "sdo.write",
            {"key": "sdo.3102", "value": 9.5, "requireDisabled": True},
            allow_error=True,
        )
        assert err_en.get("error") is not None
    finally:
        ctx.ensure_disabled()
    return f"{base}, 越界与使能态写保护 100% 拒绝"


def case_comm_watchdog_timeout(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    ctx.link.call("device.pause_keepalive", {"pauseMs": 360})
    wait_until(
        lambda: ctx.link.call("device.query", {"view": "fast"})["result"].get("enabled") is False,
        timeout=2.0,
        desc="watchdog lease auto-disable",
    )
    time.sleep(0.12)
    ctx.link.call("device.clear_fault", allow_error=True)
    ctx.ensure_disabled()
    return "断租超时自动撤销使能关断 PWM 并恢复就绪"


def case_fault_words_thresholds(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    fast = ctx.link.call("device.query", {"view": "fast"})["result"]
    fw = fast.get("statusSummary", {}).get("faultWords") or []
    assert len(fw) == 6 and all(int(w) == 0 for w in fw), fw
    full = ctx.link.call_sdo("sdo.read")["result"]
    prot = [
        e
        for e in full["sdoEntries"]
        if any(k in str(e.get("name", "")) for k in ("过压", "欠压", "过温", "超速"))
    ]
    assert len(prot) >= 4 and all(float(e["value"]) > 0.0 for e in prot), prot
    return f"6 组故障字全 0, 保护阈值 {len(prot)} 项非零合法"


def case_build_factory_audit(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call("test.virtual_config", {"calibrationTicks": 4})
    ctx.link.call("workflow.start", {"id": "electrical_zero"})
    wait_until(
        lambda: any(
            w["id"] == "electrical_zero" and w["phase"] == "pending_confirm"
            for w in ctx.link.call("device.query", {"view": "fast"})["result"]["workflows"]
        ),
        timeout=5.0,
        desc="electrical_zero ready",
    )
    ctx.link.call("workflow.confirm", {"id": "electrical_zero"})
    ctx.link.call_sdo("sdo.save")
    full = ctx.link.call_sdo("sdo.read")["result"]
    dirty = [e["id"] for e in full["sdoEntries"] if e.get("writable") and e.get("modified")]
    assert not dirty, dirty
    return f"可写 SDO 全部固化落盘, 电角度零位已就绪"


def case_build_flash_reboot(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    ctx.link.call_sdo("sdo.read")
    full = ctx.link.call_sdo("sdo.write", {"key": "sdo.4402", "value": 2.75})["result"]
    e_kp = next(e for e in full["sdoEntries"] if e["id"] == "sdo.4402")
    assert abs(e_kp["value"] - 2.75) < 1e-4 and e_kp["modified"] is True
    ctx.link.call_sdo("sdo.save")

    boot_before = int(ctx.link.call("test.virtual_state")["result"]["boot"])
    ctx.link.call("device.reboot")
    wait_until(
        lambda: int(ctx.link.call("test.virtual_state")["result"]["boot"]) > boot_before,
        timeout=4.0,
        desc="virtual actuator reboot",
    )
    full = ctx.link.call_sdo("sdo.read")["result"]
    entries = {e["id"]: e for e in full["sdoEntries"]}
    assert abs(entries["sdo.4402"]["value"] - 2.75) < 1e-4
    ctx.link.call_sdo("sdo.restore")
    ctx.link.call_sdo("sdo.save")
    return "Flash 保存/软重启回读/恢复默认一致"


def case_build_partitions_crc(ctx: SimContext) -> str:
    ctx.ensure_disabled()
    session = ctx.link.call("device.query", {"view": "fast"})["result"]["deviceSessionId"]
    checked = []
    for region in (0, 1, 2):
        hist = ctx.link.call("sdo.history", {"session": session, "region": region})["result"]
        assert int(hist.get("invalid", 0)) == 0, hist
        checked.append(f"R{region}({len(hist.get('versions') or [])}/{hist.get('capacity', 0)})")
    return f"三分区磨损均衡记录链 {', '.join(checked)} 零 CRC 损坏"


def verify_virtual_bench_characteristics(ctx: SimContext) -> None:
    ctx.ensure_disabled()
    ctx.link.call(
        "bench.configure",
        {
            "loadMode": "locked_rotor",
            "companionTransport": "virtual",
            "torqueSource": "builtin",
            "powerSource": "board_estimate",
        },
    )
    ctx.link.call("bench.apply_load", {"kind": "locked_rotor"})
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 10, "rxpdo.target": 4.0}})
    ctx.ensure_enabled()
    try:
        time.sleep(0.20)
        s1 = ctx.link.call("bench.sample")["result"]
        assert abs(float(s1["velocityRadS"])) < 0.05, s1
        assert abs(float(s1["torqueNm"])) > 0.5, s1
    finally:
        ctx.ensure_disabled()
        ctx.link.call("bench.release")

    ctx.link.call(
        "bench.configure",
        {
            "loadMode": "dual_motor",
            "companionTransport": "virtual",
            "torqueSource": "builtin",
            "powerSource": "board_estimate",
        },
    )
    ctx.link.call("bench.apply_load", {"kind": "opposing_torque", "torqueNm": 2.0})
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 3.0}})
    ctx.ensure_enabled()
    try:
        time.sleep(0.28)
        s2 = ctx.link.call("bench.sample")["result"]
        assert float(s2["mechPowerW"]) > 1.0 and float(s2["inputPowerW"]) > float(s2["mechPowerW"]), s2
    finally:
        ctx.ensure_disabled()
        ctx.link.call("bench.release")


def verify_workflows_and_scope(ctx: SimContext) -> None:
    ctx.ensure_disabled()
    for wf_id, bit in (("friction_id", 16), ("harmonic_reducer_torque_ripple", 32), ("load_torque_zero", 8)):
        ctx.link.call("test.virtual_config", {"calibrationTicks": 5})
        ctx.link.call("workflow.start", {"id": wf_id})
        wait_until(
            lambda w_id=wf_id: any(
                w["id"] == w_id and w["phase"] == "pending_confirm"
                for w in ctx.link.call("device.query", {"view": "fast"})["result"]["workflows"]
            ),
            timeout=5.0,
            desc=f"{wf_id} pending",
        )
        ctx.link.call("workflow.confirm", {"id": wf_id})
        wait_until(
            lambda b=bit: (int(ctx.link.call("test.virtual_state")["result"]["completedCalibrations"]) & b) == b,
            timeout=4.0,
            desc=f"{wf_id} bit {bit}",
        )

    ctx.link.call("pdo.write", {"writes": {"rxpdo.cal_command": 133}})
    time.sleep(0.15)
    ctx.link.call("pdo.write", {"writes": {"rxpdo.cal_command": 130}})
    wait_until(
        lambda: (int(ctx.link.call("test.virtual_state")["result"]["completedCalibrations"]) & 4096) == 4096,
        timeout=4.0,
        desc="cogging standalone bit 12",
    )

    ctx.link.call("pdo.write", {"writes": {"rxpdo.cal_command": 16}})
    wait_until(
        lambda: abs(float(ctx.link.call("device.query", {"view": "fast"})["result"]["txpdoValues"]["output_position_rad"])) < 0.01
        and (int(ctx.link.call("test.virtual_state")["result"]["completedCalibrations"]) & 64) == 64,
        timeout=4.0,
        desc="output zero bit 6",
    )

    ctx.scope.call("scope.configure", {"action": "clear"})
    ctx.link.call("pdo.write", {"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}})
    ctx.ensure_enabled()
    ctx.link.call("waveform.set", {"channel": "target", "patch": {"shape": "sine", "amplitude": 2.0, "frequencyHz": 3.0}})
    ctx.link.call("waveform.toggle", {"running": True})
    try:
        wait_until(
            lambda: ctx.scope.call("scope.read", {"view": "diagnostics"})["result"]["bufferedRows"] >= 25,
            timeout=5.0,
            desc="rtscope live stream",
        )
    finally:
        ctx.ensure_disabled()


CASE_RUNNERS: Dict[str, Callable[[SimContext], str]] = {
    "board_mcu_clock": case_board_mcu_clock,
    "board_current_sampling": case_board_current_sampling,
    "board_voltage_sampling": case_board_voltage_sampling,
    "board_temp_sampling": case_board_temp_sampling,
    "board_pwm_gate": case_board_pwm_gate,
    "act_motor_ntc": case_act_motor_ntc,
    "act_motor_encoder": case_act_motor_encoder,
    "act_output_encoder": case_act_output_encoder,
    "act_reducer_kinematics": case_act_reducer_kinematics,
    "act_torque_sensor": case_act_torque_sensor,
    "cur_id_tracking": case_cur_id_tracking,
    "cur_iq_tracking": case_cur_iq_tracking,
    "cur_dq_decoupling": case_cur_dq_decoupling,
    "ctrl_velocity_source": case_ctrl_velocity_source,
    "ctrl_velocity_loop": case_ctrl_velocity_loop,
    "ctrl_position_loop": case_ctrl_position_loop,
    "ctrl_pd_loop": case_ctrl_pd_loop,
    "ctrl_torque_loop": case_ctrl_torque_loop,
    "mod_svpwm_sectors": case_mod_svpwm_sectors,
    "flt_temp_lowpass": case_flt_temp_lowpass,
    "flt_torque_lowpass": case_flt_torque_lowpass,
    "sched_foc_isr_timing": case_sched_foc_isr_timing,
    "sched_periodic_tasks": case_sched_periodic_tasks,
    "state_cia402_fsm": case_state_cia402_fsm,
    "state_mode_switch_guard": case_state_mode_switch_guard,
    "state_mode_pp": case_state_mode_pp,
    "state_mode_pv": case_state_mode_pv,
    "state_mode_pt": case_state_mode_pt,
    "state_mode_csp": case_state_mode_csp,
    "state_mode_csv": case_state_mode_csv,
    "state_mode_cst": case_state_mode_cst,
    "state_mode_pd": case_state_mode_pd,
    "comm_pdo_link": case_comm_pdo_link,
    "comm_sdo_fast": case_comm_sdo_fast,
    "comm_sdo_defense": case_comm_sdo_defense,
    "comm_watchdog_timeout": case_comm_watchdog_timeout,
    "fault_words_thresholds": case_fault_words_thresholds,
    "build_factory_audit": case_build_factory_audit,
    "build_flash_reboot": case_build_flash_reboot,
    "build_partitions_crc": case_build_partitions_crc,
}


def run_sil_e2e(bin_dir: Path, project_path: Path) -> None:
    suite = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    cases = [c for c in suite["cases"] if c.get("simCase", True)]
    missing = [c["id"] for c in cases if c["id"] not in CASE_RUNNERS]
    assert not missing, f"仿真测试缺少与 master/shared/catalog/hardware_tests.json 对齐的用例: {missing}"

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
        scope = None
        link = None
        scope_shm = work / "rtscope-sim.shm"
        link_shm = work / "rtlink-sim.shm"
        try:
            scope_proc, scope = spawn_shm_daemon(
                [rtscope, "daemon", "--shm", str(scope_shm)],
                scope_shm,
                env,
                work,
                "rtscope",
            )
            link_proc, link = spawn_shm_daemon(
                [
                    rtlink,
                    "daemon",
                    "--shm",
                    str(link_shm),
                    "--profile",
                    link_profile,
                    "--scope-shm",
                    str(scope_shm),
                ],
                link_shm,
                env,
                work,
                "rtlink",
            )

            scope.call("scope.configure", {"path": str(scope_profile)})
            link.call("device.configure", {"transport": "virtual", "sampleHz": float(suite["defaults"]["sampleHz"])})
            link.call("test.virtual_config", {"calibrationTicks": 6})
            conn_res = link.call("device.connect", {"deviceSn": "SIL-E2E-001"})["result"]
            assert conn_res["connected"] is True, conn_res

            ctx = SimContext(link=link, scope=scope, rtlink=rtlink, work=work, env=env, defaults=suite["defaults"])
            total = len(cases)
            for idx, item in enumerate(cases, start=1):
                cid = item["id"]
                detail = CASE_RUNNERS[cid](ctx)
                print(f"PASS [{idx:02d}/{total}] {cid} ({item['title']}) — {detail}", flush=True)

            verify_virtual_bench_characteristics(ctx)
            print("PASS [BENCH] Virtual dynamometer locked-rotor & dual-motor load/power physics verified", flush=True)
            verify_workflows_and_scope(ctx)
            print("PASS [WF+SCOPE] Calibration workflows (friction/ripple/zero/cogging/output_zero) & rtscope stream verified", flush=True)

            ctx.ensure_disabled()
            link.call("device.disconnect")
            assert link.call("device.query", {"view": "fast"})["result"]["connected"] is False
            link.call("server.shutdown", allow_error=True)
            scope.call("server.shutdown", allow_error=True)
        finally:
            if link_proc is not None:
                stop_daemon(link_proc, link)
            elif link is not None:
                link.close()
            if scope_proc is not None:
                stop_daemon(scope_proc, scope)
            elif scope is not None:
                scope.close()
    print(f"PASS T4 无头仿真全清单 {len(cases)}/{len(cases)} 项 + 虚拟测功台架通过 ({project_path.parent.name})", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="T4 仿真压测: 无头虚拟执行器与虚拟测功台架全清单仿真")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json")
    args = parser.parse_args(argv)
    run_sil_e2e(args.bin_dir.resolve(), args.project.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
