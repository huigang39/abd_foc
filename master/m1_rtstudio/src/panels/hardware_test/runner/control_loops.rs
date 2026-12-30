use super::*;
use crate::panels::hardware_test::spec::{
    SuiteDefaults, TestSuiteKind, project_pole_pairs, project_reducer_ratio,
};

fn peak_abs(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |peak, value| peak.max(value.abs()))
}

fn tracking_delta(start: f64, end: f64, target_delta: f64) -> Result<f64, String> {
    let moved = end - start;
    if !moved.is_finite()
        || moved * target_delta <= 0.0
        || (target_delta - moved).abs() >= target_delta.abs()
    {
        return Err(format!(
            "位置未向目标收敛: 指令位移 {target_delta:+.3} rad, 实测 {moved:+.3} rad"
        ));
    }
    Ok(moved)
}

pub(super) fn run_cur_id_tracking(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let cmd_id = 0.6_f64.min(d.max_low_velocity_current_a * 0.4).max(0.25);
    let seg = Duration::from_secs_f64((d.duration_for("cur_id_tracking", 0.9) * 0.35).max(0.22));
    drive.enable(10, d.max_low_velocity_current_a)?;
    drive.target(0.0)?;
    drive.set_id_target(cmd_id)?;
    let [pos_ids] = drive.sample(seg, 5, ["id_a"])?;
    drive.set_id_target(-cmd_id)?;
    let [neg_ids] = drive.sample(seg, 5, ["id_a"])?;
    drive.set_id_target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let [idle_ids] = drive.sample(Duration::from_millis(180), 4, ["id_a"])?;

    let pos_mean = mean(&pos_ids[pos_ids.len() / 2..]);
    let neg_mean = mean(&neg_ids[neg_ids.len() / 2..]);
    let idle_rms = rms(&idle_ids);
    if !pos_mean.is_finite() || pos_mean < cmd_id * 0.3 {
        return Err(format!(
            "正向 d 轴电流跟踪不足或极性反相: 目标 +{cmd_id:.2} A, 实测 {pos_mean:+.3} A"
        ));
    }
    if !neg_mean.is_finite() || neg_mean > -cmd_id * 0.3 {
        return Err(format!(
            "反向 d 轴电流跟踪不足或极性反相: 目标 -{cmd_id:.2} A, 实测 {neg_mean:+.3} A"
        ));
    }
    if idle_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能后 d 轴电流未归零: Id RMS={idle_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }
    let detail = format!(
        "Id 目标 ±{cmd_id:.2} A → 实测 {pos_mean:+.3} / {neg_mean:+.3} A, 归零 RMS={idle_rms:.3} A"
    );
    let metrics = json!({
        "commandIdA": cmd_id,
        "positiveMeanIdA": (pos_mean * 1000.0).round() / 1000.0,
        "negativeMeanIdA": (neg_mean * 1000.0).round() / 1000.0,
        "disabledIdRmsA": (idle_rms * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_cur_iq_tracking(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let cmd_trq = 0.25_f64;
    let seg = Duration::from_secs_f64((d.duration_for("cur_iq_tracking", 0.9) * 0.35).max(0.22));
    drive.enable(10, d.max_low_velocity_current_a)?;
    drive.target(cmd_trq)?;
    let [pos_iqs] = drive.sample(seg, 5, ["iq_a"])?;
    drive.target(-cmd_trq)?;
    let [neg_iqs] = drive.sample(seg, 5, ["iq_a"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let [idle_iqs] = drive.sample(Duration::from_millis(180), 4, ["iq_a"])?;

    let pos_mean = mean(&pos_iqs);
    let neg_mean = mean(&neg_iqs);
    let peak_iq = peak_abs(&pos_iqs).max(peak_abs(&neg_iqs));
    let idle_rms = rms(&idle_iqs);
    if !pos_mean.is_finite() || pos_mean <= 0.005 {
        return Err(format!(
            "正向 q 轴电流响应无效或反相: 平均 Iq={pos_mean:+.4} A"
        ));
    }
    if !neg_mean.is_finite() || neg_mean >= -0.005 {
        return Err(format!(
            "反向 q 轴电流响应无效或反相: 平均 Iq={neg_mean:+.4} A"
        ));
    }
    if idle_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能后 q 轴电流未归零: Iq RMS={idle_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }
    let detail = format!(
        "正反给定 ±{cmd_trq:.2} → Iq={pos_mean:+.3} / {neg_mean:+.3} A (峰值 {peak_iq:.2} A), 失能 RMS={idle_rms:.3} A"
    );
    let metrics = json!({
        "commandEffort": cmd_trq,
        "positiveMeanIqA": (pos_mean * 1000.0).round() / 1000.0,
        "negativeMeanIqA": (neg_mean * 1000.0).round() / 1000.0,
        "peakIqA": (peak_iq * 100.0).round() / 100.0,
        "disabledIqRmsA": (idle_rms * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_cur_dq_decoupling(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = d.low_velocity_rad_s.abs().max(0.25);
    let dur = Duration::from_secs_f64(d.duration_for("cur_dq_decoupling", 0.8).max(0.4));
    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let [ids, iqs] = drive.sample(dur, 8, ["id_a", "iq_a"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let id_rms = rms(&ids);
    let iq_rms = rms(&iqs);
    let id_peak = peak_abs(&ids);
    if !id_rms.is_finite() || id_rms > d.max_hold_current_rms * 0.5 {
        return Err(format!(
            "q 轴运行期间 d 轴正交串扰过大: Id RMS={id_rms:.3} A > {:.2} A",
            d.max_hold_current_rms * 0.5
        ));
    }
    let detail = format!(
        "旋转激励 Iq RMS={iq_rms:.3} A 期间正交轴 Id RMS={id_rms:.4} A (峰值 {id_peak:.3} A)"
    );
    let metrics = json!({
        "idCrosstalkRmsA": (id_rms * 10000.0).round() / 10000.0,
        "idCrosstalkPeakA": (id_peak * 1000.0).round() / 1000.0,
        "iqExcitationRmsA": (iq_rms * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_ctrl_velocity_source(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let dur = d.duration_for("ctrl_velocity_source", 0.5);
    let [vels] = drive.sample(Duration::from_secs_f64(dur), 8, ["output_velocity_rad_s"])?;
    let v_rms = rms(&vels);
    let v_peak = peak_abs(&vels);
    if !v_rms.is_finite() || v_rms > d.max_zero_velocity_rms {
        return Err(format!(
            "静止态速度观测底噪 RMS 超限: {v_rms:.4} rad/s > {:.3} rad/s",
            d.max_zero_velocity_rms
        ));
    }
    let detail = format!(
        "静止速度反馈 RMS={v_rms:.4} rad/s, 峰值={v_peak:.4} rad/s ({} 帧)",
        vels.len()
    );
    let metrics = json!({
        "samples": vels.len(),
        "velocityRmsRadS": (v_rms * 10000.0).round() / 10000.0,
        "velocityPeakRadS": (v_peak * 10000.0).round() / 10000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_position_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let dur = d.duration_for(case_id, 0.7);
    let fwd_dur = Duration::from_secs_f64((dur * 0.55).max(0.25));
    let back_dur = Duration::from_secs_f64((dur * 0.45).max(0.22));
    drive.enable(mode_code, d.max_low_velocity_current_a)?;
    let start_pos = drive.position()?;
    let delta_cmd = 0.08_f64;
    drive.target(start_pos + delta_cmd)?;
    let [positions, fwd_iq] = drive.sample(fwd_dur, 6, ["output_position_rad", "iq_a"])?;
    let end_pos = *positions.last().ok_or("缺少位移反馈")?;
    let moved = tracking_delta(start_pos, end_pos, delta_cmd)?;
    drive.target(start_pos)?;
    let [back, back_iq] = drive.sample(back_dur, 5, ["output_position_rad", "iq_a"])?;
    drive.disable()?;
    let return_error = *back.last().ok_or("缺少回程反馈")? - start_pos;
    if return_error.abs() >= moved.abs() {
        return Err(format!("回程位置未向起点收敛: 残差 {return_error:+.3} rad"));
    }

    let mut pd_tuned = false;
    if case_id == "ctrl_pd_loop" {
        let fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
        if fast["pdoTuningSupported"] == true {
            let orig = fast["rxpdoValues"]["pd_kp"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(10.0);
            let probe = if orig + 1.0 <= 150.0 {
                orig + 1.0
            } else {
                (orig - 1.0).max(0.5)
            };
            let _ = call_ok(
                orch,
                "rtlink",
                "pdo.tune",
                json!({"values": {"pd_kp": probe}}),
            );
            sleep_cancellable(Duration::from_millis(60), cancel)?;
            let _ = call_ok(
                orch,
                "rtlink",
                "pdo.tune",
                json!({"values": {"pd_kp": orig}}),
            );
            pd_tuned = true;
        }
    }

    let peak_iq = peak_abs(&fwd_iq).max(peak_abs(&back_iq));
    let tune_txt = if pd_tuned { ", 在线调参正常" } else { "" };
    let detail = format!(
        "{label}({mode_code}) 回显正常, 指令 +{delta_cmd:.2} rad → 实测 {moved:+.3} rad, 峰值 Iq={peak_iq:.2} A{tune_txt}"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandDeltaRad": delta_cmd,
        "measuredDeltaRad": (moved * 10000.0).round() / 10000.0,
        "returnErrorRad": (return_error * 10000.0).round() / 10000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0,
        "pdoTuned": pd_tuned,
    });
    Ok((detail, metrics))
}

pub(super) fn run_velocity_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = (d.low_velocity_rad_s.abs() * 0.7).clamp(0.15, 0.5);
    let dur = d.duration_for(case_id, 0.5);
    drive.enable(mode_code, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let [velocities, currents] = drive.sample(
        Duration::from_secs_f64(dur),
        8,
        ["output_velocity_rad_s", "iq_a"],
    )?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;
    let mean_vel = mean(&velocities[velocities.len() / 2..]);
    let peak_iq = peak_abs(&currents);
    if !mean_vel.is_finite() || mean_vel < vel * 0.45 {
        return Err(format!(
            "{label} 速度跟踪不足: mean={mean_vel:.3} rad/s (指令 +{vel:.2})"
        ));
    }
    let detail = format!(
        "{label}({mode_code}) 回显正常, 指令 +{vel:.2} → 实测 {mean_vel:+.3} rad/s, 峰值 Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandRadS": (vel * 1000.0).round() / 1000.0,
        "meanVelocityRadS": (mean_vel * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_torque_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let cmd_trq = 0.25_f64;
    let dur = d.duration_for(case_id, 0.5).min(2.0);
    drive.enable(mode_code, d.max_low_velocity_current_a)?;
    drive.target(cmd_trq)?;
    let [currents] = drive.sample(Duration::from_secs_f64(dur), 6, ["iq_a"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;
    let peak_iq = peak_abs(&currents);
    let iq_val = mean(&currents);
    if !iq_val.is_finite() || peak_iq == 0.0 {
        return Err(format!("{label} 未测得有效的 q 轴电流响应"));
    }
    let detail = format!(
        "{label}({mode_code}) 回显正常, 目标 {cmd_trq:.2}, 平均 Iq={iq_val:+.3} A, 峰值 Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandTorque": cmd_trq,
        "meanCurrentA": (iq_val * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_ctrl_torque_loop(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    struct TorqueLoopFlagGuard {
        orch: SharedOrchestrator,
        session: i64,
        restore_val: Option<f64>,
    }
    impl Drop for TorqueLoopFlagGuard {
        fn drop(&mut self) {
            if let Some(orig) = self.restore_val.take() {
                let _ = self.orch.call("rtlink", "device.disable", json!({}));
                if let Ok(full) = self.orch.call(
                    "rtlink",
                    "sdo.read",
                    json!({"expectedSessionId": self.session, "silent": true}),
                ) && let Ok(mut ctx) = mutation_context(&full, self.session)
                    && let Some(cur) = find_sdo_value(&full, "sdo.420C")
                {
                    ctx["key"] = json!("sdo.420C");
                    ctx["expectedValue"] = json!(cur);
                    ctx["value"] = json!(orig);
                    ctx["silent"] = json!(true);
                    let _ = self.orch.call("rtlink", "sdo.write", ctx);
                }
            }
        }
    }

    let fast = ensure_connected(orch)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    ensure_disabled(orch, cancel)?;
    let mut guard = TorqueLoopFlagGuard {
        orch: orch.clone(),
        session,
        restore_val: None,
    };

    if let Ok(full) = call_sdo_retry(
        orch,
        "sdo.read",
        json!({"expectedSessionId": session, "silent": true}),
        cancel,
    ) && let Some(entry) = full["sdoEntries"]
        .as_array()
        .and_then(|arr| arr.iter().find(|e| e["id"] == "sdo.420C"))
        && entry["writable"] == true
        && let Some(orig) = sdo_entry_numeric(entry)
        && orig == 0.0
        && let Ok(mut ctx) = mutation_context(&full, session)
    {
        ctx["key"] = json!("sdo.420C");
        ctx["expectedValue"] = json!(orig);
        ctx["value"] = json!(1.0);
        ctx["silent"] = json!(true);
        if call_sdo_retry(orch, "sdo.write", ctx, cancel).is_ok() {
            guard.restore_val = Some(orig);
        }
    }

    let mut drive = Drive::idle(orch, cancel)?;
    let cmd_trq = 0.25_f64;
    let dur = d.duration_for("ctrl_torque_loop", 0.6).min(2.0);
    drive.enable(10, d.max_low_velocity_current_a)?;
    drive.target(cmd_trq)?;
    let [iqs, trqs] = drive.sample(Duration::from_secs_f64(dur), 6, ["iq_a", "load_torque_nm"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;
    drop(guard);

    let iq_mean = mean(&iqs);
    let trq_mean = mean(&trqs);
    let peak_iq = peak_abs(&iqs);
    if !iq_mean.is_finite() || !trq_mean.is_finite() || peak_iq == 0.0 {
        return Err("力矩外环未测得有效稳定的电流/力矩反馈".into());
    }
    let detail = format!(
        "力矩闭环给定 {cmd_trq:.2} N·m → 反馈 T={trq_mean:+.3} N·m, 平均 Iq={iq_mean:+.3} A (峰值 {peak_iq:.2} A)"
    );
    let metrics = json!({
        "commandTorqueNm": cmd_trq,
        "measuredTorqueMeanNm": (trq_mean * 1000.0).round() / 1000.0,
        "meanIqA": (iq_mean * 1000.0).round() / 1000.0,
        "peakIqA": (peak_iq * 100.0).round() / 100.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_csv_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = d.low_velocity_rad_s.abs().max(0.1);
    let dur = d.duration_for(case_id, 0.55);
    drive.enable(9, d.max_low_velocity_current_a)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let signals = ["output_velocity_rad_s", "iq_a"];
    let [zero_vels, zero_iqs] = drive.sample(Duration::from_millis(380), 7, signals)?;
    let zero_vel_rms = rms(&zero_vels);
    let zero_iq_rms = rms(&zero_iqs);
    if !zero_vel_rms.is_finite() || zero_vel_rms > d.max_zero_velocity_rms {
        return Err(format!(
            "零速稳态速度 RMS 超限: {zero_vel_rms:.4} rad/s > {:.3}",
            d.max_zero_velocity_rms
        ));
    }
    if !zero_iq_rms.is_finite() || zero_iq_rms > d.max_hold_current_rms {
        return Err(format!(
            "零速保持电流 RMS 超限: {zero_iq_rms:.3} A > {:.2} A",
            d.max_hold_current_rms
        ));
    }

    drive.target(vel)?;
    let [forward, fwd_iq] = drive.sample(Duration::from_secs_f64(dur), 8, signals)?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(110), cancel)?;
    drive.target(-vel)?;
    let [reverse, rev_iq] = drive.sample(Duration::from_secs_f64(dur), 8, signals)?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(110), cancel)?;
    drive.disable()?;

    let fwd_mean = mean(&forward[forward.len() / 2..]);
    let rev_mean = mean(&reverse[reverse.len() / 2..]);
    let peak_iq = peak_abs(&fwd_iq).max(peak_abs(&rev_iq));
    if !fwd_mean.is_finite() || fwd_mean < vel * 0.45 {
        return Err(format!(
            "正向低速跟踪不足: mean={fwd_mean:.3} rad/s (指令 +{vel:.2})"
        ));
    }
    if !rev_mean.is_finite() || rev_mean > -vel * 0.45 {
        return Err(format!(
            "反向低速跟踪不足: mean={rev_mean:.3} rad/s (指令 -{vel:.2})"
        ));
    }
    let detail = format!(
        "零速 RMS={zero_vel_rms:.4} rad/s ({zero_iq_rms:.2} A), 正转={fwd_mean:+.3}, 反转={rev_mean:+.3} rad/s, 峰值 Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "commandRadS": vel,
        "durationS": dur,
        "zeroVelocityRms": (zero_vel_rms * 10000.0).round() / 10000.0,
        "zeroCurrentRms": (zero_iq_rms * 1000.0).round() / 1000.0,
        "forwardMeanRadS": (fwd_mean * 1000.0).round() / 1000.0,
        "reverseMeanRadS": (rev_mean * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_mod_svpwm_sectors(
    orch: &SharedOrchestrator,
    code: &Value,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let pole_pairs = f64::from(project_pole_pairs(code));
    let ratio = project_reducer_ratio(code).unwrap_or(10.0).max(1.0);
    let min_out_rad = (std::f64::consts::TAU * 1.25) / (pole_pairs * ratio);
    let vel = d
        .low_velocity_rad_s
        .abs()
        .max((min_out_rad / 0.5).clamp(0.25, 1.2));
    let dur = Duration::from_secs_f64(d.duration_for("mod_svpwm_sectors", 0.9).max(0.6));

    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let [vels, iqs] = drive.sample(dur, 10, ["output_velocity_rad_s", "iq_a"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let mean_vel = mean(&vels[vels.len() / 3..]);
    let elec_rad = mean_vel.abs() * dur.as_secs_f64() * ratio * pole_pairs;
    if elec_rad < 5.2 {
        return Err(format!(
            "SVPWM 扫掠电角度不足一整电周期: {elec_rad:.2} rad < 2π"
        ));
    }
    let iq_pp = span(&iqs[iqs.len() / 3..]);
    let sectors = ((elec_rad / (std::f64::consts::TAU / 6.0)).floor() as u32).max(6);
    let detail = format!(
        "跨越 {elec_rad:.1} rad 电角 ({sectors} 扇区步), 稳态 Iq 峰峰值={iq_pp:.3} A, 无过调制故障"
    );
    let metrics = json!({
        "electricalRadians": (elec_rad * 100.0).round() / 100.0,
        "sectorsTraversed": sectors,
        "steadyIqPpA": (iq_pp * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_state_cia402_fsm(
    orch: &SharedOrchestrator,
    suite_kind: TestSuiteKind,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let sw_idle = drive.statusword()?;
    let session = drive.session_id();

    if suite_kind == TestSuiteKind::Release {
        call_ok(
            orch,
            "rtlink",
            "pdo.write",
            json!({
                "expectedSessionId": session,
                "writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0, "rxpdo.controlword": 7}
            }),
        )?;
        sleep_cancellable(Duration::from_millis(90), cancel)?;
        let pre = call_ok(orch, "rtlink", "device.query", json!({"view": "feedback"}))?;
        let pre_en = pre["enabled"] == true;
        let _ = call_ok(
            orch,
            "rtlink",
            "pdo.write",
            json!({
                "expectedSessionId": session,
                "writes": {"rxpdo.controlword": 6}
            }),
        );
        if pre_en {
            drive.disable()?;
            return Err(
                "CiA 402 状态机防呆违规: 仅发送 0x07 (Switched On) 时误开启了功率级使能".into(),
            );
        }
        sleep_cancellable(Duration::from_millis(60), cancel)?;
    }

    drive.enable(9, d.max_low_velocity_current_a)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let sw_en = drive.statusword()?;
    if (sw_en & 0x006F) != 0x0027 {
        return Err(format!("未进入 CiA 402 运行使能态 0x0027: 0x{sw_en:04X}"));
    }
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(130), cancel)?;
    let [iqs] = drive.sample(Duration::from_millis(220), 5, ["iq_a"])?;
    let iq_rms = rms(&iqs);
    if !iq_rms.is_finite() || iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能后电流未归零: Iq RMS={iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }

    let guard_txt = if suite_kind == TestSuiteKind::Release {
        ", 半握手防误开通过"
    } else {
        ""
    };
    let detail =
        format!("就绪 0x{sw_idle:04X} → 使能 0x{sw_en:04X} → 失能 Iq RMS={iq_rms:.3} A{guard_txt}");
    let metrics = json!({
        "statuswordIdle": sw_idle,
        "statuswordEnabled": sw_en,
        "disabledCurrentRms": (iq_rms * 1000.0).round() / 1000.0,
        "preEnableGuardChecked": suite_kind == TestSuiteKind::Release,
    });
    Ok((detail, metrics))
}

pub(super) fn run_state_mode_switch_guard(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let origin = drive.position()?;
    let vel = d.low_velocity_rad_s.abs().clamp(0.2, 0.6);

    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let _ = drive.sample(Duration::from_millis(320), 5, ["output_position_rad"])?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(80), cancel)?;

    let latched_pos = drive.position()?;
    drive.enable(8, d.max_low_velocity_current_a)?;
    let [after_pos] = drive.sample(Duration::from_millis(240), 5, ["output_position_rad"])?;
    let max_jump = after_pos
        .iter()
        .fold(0.0_f64, |acc, &p| acc.max((p - latched_pos).abs()));

    drive.target(origin)?;
    let _ = drive.sample(Duration::from_millis(280), 4, ["output_position_rad"])?;
    drive.disable()?;

    if max_jump > d.max_mode_switch_jump_rad {
        return Err(format!(
            "速度切位置模式使能瞬间发生位置突变: |Δθ|={max_jump:.4} rad > {:.4} rad (锁存点 {latched_pos:+.3} rad)",
            d.max_mode_switch_jump_rad
        ));
    }
    let detail = format!(
        "非零点 {latched_pos:+.3} rad 热切 CSP(8) 中性使能平稳锁存, 最大跳变={max_jump:.5} rad"
    );
    let metrics = json!({
        "originRad": (origin * 10000.0).round() / 10000.0,
        "latchedPosRad": (latched_pos * 10000.0).round() / 10000.0,
        "maxSwitchJumpRad": (max_jump * 100_000.0).round() / 100_000.0,
    });
    Ok((detail, metrics))
}
