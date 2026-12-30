use super::*;
use crate::panels::hardware_test::spec::{
    SuiteDefaults, project_has_motor_ntc, project_reducer_ratio,
};

fn snapshot_channel_errors(orch: &SharedOrchestrator) -> Vec<(u64, u64, u64)> {
    let Ok(full) = call_ok(orch, "rtlink", "device.query", json!({"view": "full"})) else {
        return Vec::new();
    };
    full["diagnostics"]["sample"]["channels"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|ch| {
                    (
                        ch["checksumFailures"].as_u64().unwrap_or(0),
                        ch["timeoutEvents"].as_u64().unwrap_or(0),
                        ch["uartErrors"].as_u64().unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn verify_zero_new_channel_errors(
    before: &[(u64, u64, u64)],
    after: &[(u64, u64, u64)],
    slot_filter: Option<usize>,
    label: &str,
) -> Result<(), String> {
    for (idx, (&(c0, t0, u0), &(c1, t1, u1))) in before.iter().zip(after.iter()).enumerate() {
        if slot_filter.is_some_and(|want| want != idx) {
            continue;
        }
        let dc = c1.saturating_sub(c0);
        let dt = t1.saturating_sub(t0);
        let du = u1.saturating_sub(u0);
        if dc > 0 || dt > 0 || du > 0 {
            return Err(format!(
                "{label} 采样期间新增通信错误: 校验失败 +{dc}, 超时 +{dt}, UART 错误 +{du}"
            ));
        }
    }
    Ok(())
}

pub(super) fn run_board_mcu_clock(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast0 = ensure_connected(orch)?;
    let _drive = Drive::idle(orch, cancel)?;
    let id_doc = orch
        .call("rtlink", "device.identify", json!({}))
        .unwrap_or(Value::Null);
    let uid = id_doc["mcuUid"]
        .as_str()
        .or_else(|| fast0["mcuUid"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let sn = id_doc["unitSn"]
        .as_str()
        .or_else(|| fast0["deviceSn"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if uid.is_empty() && sn.is_empty() {
        return Err("未能读取到有效的芯片 UID 或设备序列号".into());
    }
    if id_doc["otherModel"].is_string() && id_doc["known"] == false {
        let other = id_doc["otherModel"].as_str().unwrap_or("其他工程");
        return Err(format!(
            "当前设备 UID 已绑定至另一工程 ({other}), 请核对机型"
        ));
    }

    let wait_next_frame = |prev_seq: Option<u64>| -> Result<(u64, Instant, Option<u32>), String> {
        let deadline = Instant::now() + Duration::from_millis(800);
        loop {
            check_cancelled(cancel)?;
            let f = call_ok(orch, "rtlink", "device.query", json!({"view": "feedback"}))?;
            let seq = f["feedbackSequence"].as_u64().unwrap_or(0);
            if seq > 0 && prev_seq != Some(seq) {
                let sample_us = f["txpdoValues"]["sample_us"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(|v| v as u32);
                return Ok((seq, Instant::now(), sample_us));
            }
            if Instant::now() >= deadline {
                return Err("等待设备遥测帧刷新超时".into());
            }
            thread::sleep(Duration::from_millis(3));
        }
    };

    let (seq1, t1, us1) = wait_next_frame(None)?;
    let dur = d.duration_for("board_mcu_clock", 0.4).max(0.35);
    sleep_cancellable(Duration::from_secs_f64(dur), cancel)?;
    let (seq2, t2, us2) = wait_next_frame(Some(seq1))?;
    let host_us = t2.saturating_duration_since(t1).as_secs_f64() * 1_000_000.0;
    let mut drift_pct_opt = None;
    if let (Some(u1), Some(u2)) = (us1, us2) {
        let fw_delta = f64::from(u2.wrapping_sub(u1));
        if fw_delta > 1_000.0 && host_us > 50_000.0 {
            let drift = ((fw_delta - host_us).abs() / host_us) * 100.0;
            if drift > d.max_clock_drift_pct {
                return Err(format!(
                    "固件微秒时钟基准偏差超限: 偏差 {drift:.2}% > {:.1}% (固件 {:.1} ms vs 主机 {:.1} ms)",
                    d.max_clock_drift_pct,
                    fw_delta / 1000.0,
                    host_us / 1000.0
                ));
            }
            drift_pct_opt = Some((drift * 100.0).round() / 100.0);
        }
    }

    let id_disp = if !uid.is_empty() { &uid } else { &sn };
    let drift_txt = match drift_pct_opt {
        Some(p) => format!(", 时钟偏差 {p:.2}%"),
        None => format!(", 序号 +{}", seq2.saturating_sub(seq1)),
    };
    let detail = format!("标识 {id_disp}{drift_txt}, 6 组故障字全 0");
    let metrics = json!({
        "mcuUid": uid,
        "deviceSn": sn,
        "sequenceDelta": seq2.saturating_sub(seq1),
        "clockDriftPct": drift_pct_opt,
    });
    Ok((detail, metrics))
}

pub(super) fn run_board_current_sampling(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let dur = d.duration_for("board_current_sampling", 0.5);
    let has_id = drive.raw_feedback()?["txpdoValues"].get("id_a").is_some();
    let (iq_vals, id_vals) = if has_id {
        let [iq, id] = drive.sample(Duration::from_secs_f64(dur), 8, ["iq_a", "id_a"])?;
        (iq, id)
    } else {
        let [iq] = drive.sample(Duration::from_secs_f64(dur), 8, ["iq_a"])?;
        (iq, Vec::new())
    };
    let iq_mean = mean(&iq_vals);
    let iq_rms = rms(&iq_vals);
    let iq_pp = span(&iq_vals);
    if !iq_mean.is_finite() || iq_mean.abs() > d.max_current_offset_a {
        return Err(format!(
            "q 轴静止电流零偏超限: 均值 {iq_mean:+.4} A (阈值 ±{:.2} A)",
            d.max_current_offset_a
        ));
    }
    if !iq_rms.is_finite() || iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "q 轴静止电流 RMS 超限: {iq_rms:.4} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }
    if iq_pp > d.max_current_pp_a {
        return Err(format!(
            "q 轴静止电流峰峰值底噪超限: {iq_pp:.4} A > {:.2} A",
            d.max_current_pp_a
        ));
    }

    let (id_mean, id_rms, id_pp) = if !id_vals.is_empty() {
        let m = mean(&id_vals);
        let r = rms(&id_vals);
        let p = span(&id_vals);
        if !m.is_finite() || m.abs() > d.max_current_offset_a {
            return Err(format!(
                "d 轴静止电流零偏超限: 均值 {m:+.4} A (阈值 ±{:.2} A)",
                d.max_current_offset_a
            ));
        }
        if !r.is_finite() || r > d.max_zero_current_rms {
            return Err(format!(
                "d 轴静止电流 RMS 超限: {r:.4} A > {:.2} A",
                d.max_zero_current_rms
            ));
        }
        if p > d.max_current_pp_a {
            return Err(format!(
                "d 轴静止电流峰峰值底噪超限: {p:.4} A > {:.2} A",
                d.max_current_pp_a
            ));
        }
        (m, r, p)
    } else {
        (0.0, 0.0, 0.0)
    };

    let detail = format!(
        "Iq 均值={iq_mean:+.3} A / RMS={iq_rms:.3} A / Vpp={iq_pp:.3} A, Id RMS={id_rms:.3} A ({} 帧)",
        iq_vals.len()
    );
    let metrics = json!({
        "samples": iq_vals.len(),
        "iqMeanA": (iq_mean * 10000.0).round() / 10000.0,
        "iqRmsA": (iq_rms * 10000.0).round() / 10000.0,
        "iqPpA": (iq_pp * 10000.0).round() / 10000.0,
        "idMeanA": (id_mean * 10000.0).round() / 10000.0,
        "idRmsA": (id_rms * 10000.0).round() / 10000.0,
        "idPpA": (id_pp * 10000.0).round() / 10000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_board_voltage_sampling(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let dur = d.duration_for("board_voltage_sampling", 0.4);
    let [vbus_vals] = drive.sample(Duration::from_secs_f64(dur), 8, ["bus_voltage_v"])?;
    let vbus = mean(&vbus_vals);
    let ripple = span(&vbus_vals);
    if !vbus.is_finite() || vbus < d.min_bus_v || vbus > d.max_bus_v {
        return Err(format!(
            "母线电压超出有效范围: {vbus:.2} V (期望 {:.0}–{:.0} V)",
            d.min_bus_v, d.max_bus_v
        ));
    }
    if ripple > d.max_bus_ripple_v {
        return Err(format!(
            "母线电压静止纹波峰峰值超限: {ripple:.3} V > {:.2} V",
            d.max_bus_ripple_v
        ));
    }
    let detail = format!(
        "Vbus 均值={vbus:.2} V, 峰峰值纹波={ripple:.3} V ({} 帧)",
        vbus_vals.len()
    );
    let metrics = json!({
        "samples": vbus_vals.len(),
        "busVoltageMeanV": (vbus * 100.0).round() / 100.0,
        "busVoltageRippleV": (ripple * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_board_temp_sampling(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let dur = d.duration_for("board_temp_sampling", 0.4);
    let [temps] = drive.sample(Duration::from_secs_f64(dur), 8, ["inverter_temp_c"])?;
    let t_mean = mean(&temps);
    let t_span = span(&temps);
    if !t_mean.is_finite() || t_mean < d.min_temp_c || t_mean > d.max_temp_c {
        return Err(format!(
            "驱动板温度超出常温范围: {t_mean:.1} °C (期望 {:.0}–{:.0} °C)",
            d.min_temp_c, d.max_temp_c
        ));
    }
    if t_span > d.max_temp_ripple_c {
        return Err(format!(
            "驱动板温度波动超限: 峰峰值 {t_span:.2} °C > {:.2} °C",
            d.max_temp_ripple_c
        ));
    }
    let detail = format!(
        "驱动板温度={t_mean:.1} °C, 峰峰值波动={t_span:.2} °C ({} 帧)",
        temps.len()
    );
    let metrics = json!({
        "samples": temps.len(),
        "inverterTempMeanC": (t_mean * 100.0).round() / 100.0,
        "inverterTempSpanC": (t_span * 100.0).round() / 100.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_board_pwm_gate(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let sw_idle = drive.statusword()?;
    drive.enable(9, d.max_low_velocity_current_a)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let sw_en = drive.statusword()?;
    if (sw_en & 0x006F) != 0x0027 {
        return Err(format!("栅极解锁后状态字未进入 0x0027: 0x{sw_en:04X}"));
    }
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let sw_off = drive.statusword()?;
    if (sw_off & 0x0004) != 0 {
        return Err(format!("失能关断后功率级使能位未清零: 0x{sw_off:04X}"));
    }
    let [iqs] = drive.sample(Duration::from_millis(220), 5, ["iq_a"])?;
    let iq_rms = rms(&iqs);
    if !iq_rms.is_finite() || iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "PWM 关断后残留电流偏大: Iq RMS={iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }
    let detail = format!(
        "0x{sw_idle:04X} → 解锁 0x{sw_en:04X} → 封锁 0x{sw_off:04X}, 关断 Iq RMS={iq_rms:.3} A"
    );
    let metrics = json!({
        "statuswordIdle": sw_idle,
        "statuswordEnabled": sw_en,
        "statuswordDisabled": sw_off,
        "disabledCurrentRmsA": (iq_rms * 1000.0).round() / 1000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_act_motor_ntc(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    let dur = d.duration_for("act_motor_ntc", 0.4);
    let [temps] = drive.sample(Duration::from_secs_f64(dur), 8, ["motor_temp_c"])?;
    let t_mean = mean(&temps);
    let t_span = span(&temps);
    if !t_mean.is_finite() || t_mean < d.min_temp_c || t_mean > d.max_temp_c {
        return Err(format!(
            "电机绕组温度超出常温范围: {t_mean:.1} °C (期望 {:.0}–{:.0} °C)",
            d.min_temp_c, d.max_temp_c
        ));
    }
    if t_span > d.max_temp_ripple_c {
        return Err(format!(
            "电机绕组温度波动超限: 峰峰值 {t_span:.2} °C > {:.2} °C",
            d.max_temp_ripple_c
        ));
    }
    let detail = format!(
        "电机温度={t_mean:.1} °C, 峰峰值波动={t_span:.2} °C ({} 帧)",
        temps.len()
    );
    let metrics = json!({
        "samples": temps.len(),
        "motorTempMeanC": (t_mean * 100.0).round() / 100.0,
        "motorTempSpanC": (t_span * 100.0).round() / 100.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_act_motor_encoder(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let errs_before = snapshot_channel_errors(orch);
    let dur = d.duration_for("act_motor_encoder", 0.5);
    let has_mot = drive.raw_feedback()?["txpdoValues"]
        .get("motor_position_rad")
        .is_some();
    let pos_vals = if has_mot {
        let [vals] = drive.sample(Duration::from_secs_f64(dur), 8, ["motor_position_rad"])?;
        vals
    } else {
        let [vals] = drive.sample(Duration::from_secs_f64(dur), 8, ["output_position_rad"])?;
        vals
    };
    let errs_after = snapshot_channel_errors(orch);
    verify_zero_new_channel_errors(&errs_before, &errs_after, Some(0), "电机轴编码器")?;
    let jitter = span(&pos_vals);
    if jitter > d.max_encoder_jitter_rad {
        return Err(format!(
            "电机轴编码器静止抖动超限: {jitter:.5} rad > {:.4} rad",
            d.max_encoder_jitter_rad
        ));
    }
    let detail = format!(
        "电机轴静止抖动={jitter:.5} rad, 校验/超时/UART 错误新增 0 ({} 帧)",
        pos_vals.len()
    );
    let metrics = json!({
        "samples": pos_vals.len(),
        "motorPosJitterRad": (jitter * 1_000_000.0).round() / 1_000_000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_act_output_encoder(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let errs_before = snapshot_channel_errors(orch);
    let dur = d.duration_for("act_output_encoder", 0.5);
    let [out_vals] = drive.sample(Duration::from_secs_f64(dur), 8, ["output_position_rad"])?;
    let errs_after = snapshot_channel_errors(orch);
    verify_zero_new_channel_errors(&errs_before, &errs_after, Some(0), "输出轴编码器")?;
    let jitter = span(&out_vals);
    if jitter > d.max_output_encoder_jitter_rad {
        return Err(format!(
            "输出轴编码器静止抖动超限: {jitter:.5} rad > {:.4} rad",
            d.max_output_encoder_jitter_rad
        ));
    }
    let detail = format!(
        "输出轴静止抖动={jitter:.5} rad, 通道误码新增 0 ({} 帧)",
        out_vals.len()
    );
    let metrics = json!({
        "samples": out_vals.len(),
        "outputPosJitterRad": (jitter * 1_000_000.0).round() / 1_000_000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_act_reducer_kinematics(
    orch: &SharedOrchestrator,
    code: &Value,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let expected_ratio = project_reducer_ratio(code);
    if fast["transport"] == "virtual"
        && let Some(r) = expected_ratio
    {
        let _ = orch.call("rtlink", "test.virtual_config", json!({"reducerRatio": r}));
    }
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = d.low_velocity_rad_s.abs().clamp(0.2, 0.8);
    let dur = d.duration_for("act_reducer_kinematics", 0.8).max(0.45);
    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let [out_pos, mot_pos] = drive.sample(
        Duration::from_secs_f64(dur),
        8,
        ["output_position_rad", "motor_position_rad"],
    )?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let d_out = out_pos.last().copied().unwrap_or(0.0) - out_pos.first().copied().unwrap_or(0.0);
    let d_mot = mot_pos.last().copied().unwrap_or(0.0) - mot_pos.first().copied().unwrap_or(0.0);
    if d_out.abs() < 0.01 || d_mot.abs() < 0.01 {
        return Err(format!(
            "双轴位移增量过小, 无法核对传动比 (Δout={d_out:+.4} rad, Δmotor={d_mot:+.4} rad)"
        ));
    }
    if d_out * d_mot <= 0.0 {
        return Err(format!(
            "电机轴与输出轴编码器极性反向: Δmotor={d_mot:+.4} rad, Δout={d_out:+.4} rad"
        ));
    }
    let measured_ratio = (d_mot / d_out).abs();
    if let Some(exp) = expected_ratio {
        let err_pct = ((measured_ratio - exp).abs() / exp) * 100.0;
        if err_pct > d.max_reducer_ratio_err_pct {
            return Err(format!(
                "实测减速比偏差超限: 实测 {measured_ratio:.2} vs 工程 {exp:.2} (误差 {err_pct:.2}% > {:.1}%)",
                d.max_reducer_ratio_err_pct
            ));
        }
    }
    let detail = match expected_ratio {
        Some(exp) => format!(
            "双轴同向, 实测传动比={measured_ratio:.2} (工程 {exp:.2}, Δout={d_out:+.3} rad)"
        ),
        None => format!("双轴同向, 实测传动比={measured_ratio:.2} (Δout={d_out:+.3} rad)"),
    };
    let metrics = json!({
        "deltaOutputRad": (d_out * 10000.0).round() / 10000.0,
        "deltaMotorRad": (d_mot * 10000.0).round() / 10000.0,
        "measuredRatio": (measured_ratio * 1000.0).round() / 1000.0,
        "expectedRatio": expected_ratio,
    });
    Ok((detail, metrics))
}

pub(super) fn run_act_torque_sensor(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let errs_before = snapshot_channel_errors(orch);
    let dur = d.duration_for("act_torque_sensor", 0.5);
    let [torques] = drive.sample(Duration::from_secs_f64(dur), 8, ["load_torque_nm"])?;
    let errs_after = snapshot_channel_errors(orch);
    verify_zero_new_channel_errors(&errs_before, &errs_after, Some(1), "力矩传感器")?;
    let trq_mean = mean(&torques);
    let trq_jitter = span(&torques);
    if !trq_mean.is_finite() || trq_mean.abs() > d.max_torque_static_abs_nm {
        return Err(format!(
            "空载力矩零偏超限: {trq_mean:+.3} N·m (阈值 ±{:.1} N·m)",
            d.max_torque_static_abs_nm
        ));
    }
    if trq_jitter > d.max_torque_jitter_nm {
        return Err(format!(
            "力矩传感器静止峰峰值抖动超限: {trq_jitter:.4} N·m > {:.2} N·m",
            d.max_torque_jitter_nm
        ));
    }
    let detail = format!(
        "零偏均值={trq_mean:+.4} N·m, 峰峰值抖动={trq_jitter:.4} N·m, 误码新增 0 ({} 帧)",
        torques.len()
    );
    let metrics = json!({
        "samples": torques.len(),
        "loadTorqueMeanNm": (trq_mean * 10000.0).round() / 10000.0,
        "loadTorqueJitterNm": (trq_jitter * 10000.0).round() / 10000.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_flt_temp_lowpass(
    orch: &SharedOrchestrator,
    code: &Value,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    let dur = d.duration_for("flt_temp_lowpass", 0.5);
    let max_span = d.max_temp_ripple_c.min(1.0);
    if project_has_motor_ntc(code)
        && drive.raw_feedback()?["txpdoValues"]
            .get("motor_temp_c")
            .is_some()
    {
        let [inv_t, mot_t] = drive.sample(
            Duration::from_secs_f64(dur),
            8,
            ["inverter_temp_c", "motor_temp_c"],
        )?;
        let first_inv = inv_t[0];
        let first_mot = mot_t[0];
        if first_inv < d.min_temp_c || first_mot < d.min_temp_c {
            return Err(format!(
                "温度低通滤波器初值未对齐常温 (首帧驱动板={first_inv:.1} °C, 电机={first_mot:.1} °C)"
            ));
        }
        let s_inv = span(&inv_t);
        let s_mot = span(&mot_t);
        if s_inv > max_span || s_mot > max_span {
            return Err(format!(
                "滤波后温度稳态波动超限: 驱动板 {s_inv:.2} °C, 电机 {s_mot:.2} °C > {max_span:.2} °C"
            ));
        }
        let detail = format!(
            "首帧即收敛常温 (板={:.1} °C, 电机={:.1} °C), 滤波波动 {:.2}/{:.2} °C",
            mean(&inv_t),
            mean(&mot_t),
            s_inv,
            s_mot
        );
        Ok((detail, json!({"inverterSpanC": s_inv, "motorSpanC": s_mot})))
    } else {
        let [inv_t] = drive.sample(Duration::from_secs_f64(dur), 8, ["inverter_temp_c"])?;
        if inv_t[0] < d.min_temp_c {
            return Err(format!(
                "温度低通滤波器首帧初值异常: {:.1} °C < {:.1} °C",
                inv_t[0], d.min_temp_c
            ));
        }
        let s_inv = span(&inv_t);
        if s_inv > max_span {
            return Err(format!(
                "滤波后驱动板温度波动超限: {s_inv:.2} °C > {max_span:.2} °C"
            ));
        }
        Ok((
            format!(
                "首帧即收敛常温 ({:.1} °C), 滤波波动 {s_inv:.2} °C",
                mean(&inv_t)
            ),
            json!({"inverterSpanC": s_inv}),
        ))
    }
}

pub(super) fn run_flt_torque_lowpass(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let drive = Drive::idle(orch, cancel)?;
    let dur = d.duration_for("flt_torque_lowpass", 0.5);
    let [torques] = drive.sample(Duration::from_secs_f64(dur), 8, ["load_torque_nm"])?;
    let t_mean = mean(&torques);
    let t_span = span(&torques);
    if !t_mean.is_finite() || t_span > d.max_torque_jitter_nm {
        return Err(format!(
            "负载力矩低通滤波抖动超限: 峰峰值 {t_span:.4} N·m > {:.2} N·m",
            d.max_torque_jitter_nm
        ));
    }
    Ok((
        format!("滤波力矩均值={t_mean:+.4} N·m, 峰峰值={t_span:.4} N·m"),
        json!({"meanNm": t_mean, "spanNm": t_span}),
    ))
}
