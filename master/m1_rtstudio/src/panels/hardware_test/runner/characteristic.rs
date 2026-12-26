use super::*;
use crate::panels::hardware_test::spec::{
    ActuatorNominalSpec, BenchRigConfig, CharacteristicCaseSpec, CharacteristicDefaults,
    LoadRigMode, project_actuator_nominal,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicPoint {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub y2: f64,
    pub current_a: f64,
    pub torque_nm: f64,
    pub velocity_rpm: f64,
    pub bus_voltage_v: f64,
    pub input_power_w: f64,
    pub mech_power_w: f64,
    pub efficiency_pct: f64,
    pub motor_temp_c: f64,
    pub inverter_temp_c: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicKpi {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub nominal: String,
    #[serde(default = "default_kpi_tone")]
    pub tone: String,
}

fn default_kpi_tone() -> String {
    "normal".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicCurve {
    pub label: String,
    pub unit: String,
    pub rgb: [u8; 3],
    #[serde(default)]
    pub right_axis: bool,
    #[serde(default)]
    pub dashed: bool,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicRecord {
    pub status: CaseStatus,
    pub seconds: f64,
    pub detail: String,
    pub note: String,
    #[serde(default)]
    pub x_label: String,
    #[serde(default)]
    pub x_unit: String,
    #[serde(default)]
    pub points: Vec<CharacteristicPoint>,
    #[serde(default)]
    pub curves: Vec<CharacteristicCurve>,
    #[serde(default)]
    pub kpis: Vec<CharacteristicKpi>,
    #[serde(default)]
    pub writeback: Value,
    #[serde(default)]
    pub writeback_applied: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<CaseLogEntry>,
}

impl Default for CharacteristicRecord {
    fn default() -> Self {
        Self {
            status: CaseStatus::Pending,
            seconds: 0.0,
            detail: String::new(),
            note: String::new(),
            x_label: String::new(),
            x_unit: String::new(),
            points: Vec::new(),
            curves: Vec::new(),
            kpis: Vec::new(),
            writeback: Value::Null,
            writeback_applied: false,
            history: Vec::new(),
        }
    }
}

impl CharacteristicRecord {
    pub fn push_log(&mut self, status: CaseStatus, seconds: f64, detail: impl Into<String>) {
        let detail = detail.into();
        if detail.trim().is_empty() {
            return;
        }
        self.history.insert(
            0,
            CaseLogEntry {
                timestamp: now_hms(),
                status,
                seconds,
                detail,
                transport: None,
            },
        );
        if self.history.len() > 30 {
            self.history.truncate(30);
        }
    }
}

struct BenchGuard {
    orch: SharedOrchestrator,
}

impl Drop for BenchGuard {
    fn drop(&mut self) {
        let _ = self.orch.call("rtlink", "device.disable", json!({}));
        let _ = self.orch.call("rtlink", "bench.release", json!({}));
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn setup_bench(
    orch: &SharedOrchestrator,
    rig: &BenchRigConfig,
    nom: &ActuatorNominalSpec,
    override_mode: Option<LoadRigMode>,
) -> Result<BenchGuard, String> {
    let _ = ensure_connected(orch)?;
    let mode = override_mode.unwrap_or(rig.load_mode);
    rpc_ok(
        orch,
        "rtlink",
        "bench.configure",
        json!({
            "loadMode": mode.as_str(),
            "companionTransport": rig.companion_transport.as_str(),
            "companionEndpoint": rig.companion_endpoint,
            "companionTorqueSign": rig.companion_torque_sign,
            "dynoPort": rig.dyno_port,
            "dynoBaud": rig.dyno_baud,
            "dynoSlaveAddr": rig.dyno_slave_addr,
            "dynoRegSetpoint": rig.dyno_reg_setpoint,
            "dynoScalePerNm": rig.dyno_scale_per_nm,
            "torqueSource": rig.torque_source.as_str(),
            "torquePort": rig.torque_port,
            "torqueBaud": rig.torque_baud,
            "torqueSlaveAddr": rig.torque_slave_addr,
            "torqueProtocol": rig.torque_protocol,
            "torqueSign": rig.torque_sign,
            "powerSource": rig.power_source.as_str(),
            "powerPort": rig.power_port,
            "powerBaud": rig.power_baud,
            "powerSlaveAddr": rig.power_slave_addr,
            "actuatorSpec": nom,
        }),
    )?;
    Ok(BenchGuard { orch: orch.clone() })
}

fn sample_bench_averaged(
    orch: &SharedOrchestrator,
    cfg: &CharacteristicDefaults,
    dwell_ms: u64,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let settle_ms = (dwell_ms / 2).clamp(40, 600);
    sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;
    let window_ms = dwell_ms.saturating_sub(settle_ms).max(50);
    let deadline = Instant::now() + Duration::from_millis(window_ms);
    let mut rows = Vec::new();
    loop {
        check_cancelled(cancel)?;
        let snap = rpc_ok(orch, "rtlink", "bench.sample", json!({}))?;
        let mt = snap["motorTempC"].as_f64().unwrap_or(25.0);
        let it = snap["inverterTempC"].as_f64().unwrap_or(25.0);
        let vb = snap["busVoltageV"].as_f64().unwrap_or(48.0);
        if mt > cfg.max_motor_temp_c {
            return Err(format!(
                "电机温度触及特性测试安全红线: {mt:.1} °C > {:.1} °C, 已保护停机",
                cfg.max_motor_temp_c
            ));
        }
        if it > cfg.max_inverter_temp_c {
            return Err(format!(
                "驱动板温度触及特性测试安全红线: {it:.1} °C > {:.1} °C, 已保护停机",
                cfg.max_inverter_temp_c
            ));
        }
        if vb < cfg.min_bus_voltage_v {
            return Err(format!(
                "母线电压跌落过低: {vb:.2} V < {:.1} V, 已保护停机",
                cfg.min_bus_voltage_v
            ));
        }
        rows.push(snap);
        if Instant::now() >= deadline && rows.len() >= 2 {
            break;
        }
        sleep_cancellable(Duration::from_millis(25), cancel)?;
    }

    let avg = |key: &str| -> f64 {
        let sum: f64 = rows.iter().map(|r| r[key].as_f64().unwrap_or(0.0)).sum();
        sum / rows.len() as f64
    };
    Ok(json!({
        "torqueNm": avg("torqueNm"),
        "velocityRadS": avg("velocityRadS"),
        "velocityRpm": avg("velocityRpm"),
        "iqA": avg("iqA"),
        "idA": avg("idA"),
        "busVoltageV": avg("busVoltageV"),
        "dcCurrentA": avg("dcCurrentA"),
        "inputPowerW": avg("inputPowerW"),
        "mechPowerW": avg("mechPowerW"),
        "efficiencyPct": avg("efficiencyPct"),
        "backEmfV": avg("backEmfV"),
        "motorTempC": avg("motorTempC"),
        "inverterTempC": avg("inverterTempC"),
    }))
}

fn linear_fit_through_origin_and_r2(xs: &[f64], ys: &[f64]) -> (f64, f64, f64) {
    let mut s_xy = 0.0;
    let mut s_xx = 0.0;
    for (&x, &y) in xs.iter().zip(ys) {
        s_xy += x * y;
        s_xx += x * x;
    }
    let slope = if s_xx > 1e-9 { s_xy / s_xx } else { 0.0 };
    let y_mean = mean(ys);
    let mut ss_res = 0.0;
    let mut ss_tot = 0.0;
    let mut max_err = 0.0_f64;
    let y_fs = ys
        .iter()
        .fold(0.0_f64, |acc, &v| acc.max(v.abs()))
        .max(1e-6);
    for (&x, &y) in xs.iter().zip(ys) {
        let pred = slope * x;
        let err = (y - pred).abs();
        max_err = max_err.max(err);
        ss_res += err * err;
        ss_tot += (y - y_mean) * (y - y_mean);
    }
    let r2 = if ss_tot > 1e-9 {
        (1.0 - ss_res / ss_tot).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let nonlin_pct = (max_err / y_fs) * 100.0;
    (slope, r2, nonlin_pct)
}

pub fn run_characteristic_case(
    orch: &SharedOrchestrator,
    case: &CharacteristicCaseSpec,
    code: &Value,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    mut on_progress: impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> CharacteristicRecord {
    let started = Instant::now();
    let nom = project_actuator_nominal(code);
    let mut rec = CharacteristicRecord {
        status: CaseStatus::Running,
        x_label: case.x_label.clone(),
        x_unit: case.x_unit.clone(),
        detail: "正在初始化测功台架与安全监控...".into(),
        ..Default::default()
    };
    on_progress(&rec);

    let outcome = match case.id.as_str() {
        "char_no_load" => {
            run_char_no_load(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_kt_linearity" => {
            run_char_kt_linearity(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_tn_efficiency" => {
            run_char_tn_efficiency(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_rated_thermal" => {
            run_char_rated_thermal(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_peak_overload" => {
            run_char_peak_overload(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        other => Err(format!("未知特性测试项目: {other}")),
    };

    rec.seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    match outcome {
        Ok(summary) => {
            rec.status = CaseStatus::Pass;
            rec.detail = summary.clone();
            rec.push_log(CaseStatus::Pass, rec.seconds, summary);
        }
        Err(err) => {
            rec.status = CaseStatus::Fail;
            rec.detail = err.clone();
            rec.push_log(CaseStatus::Fail, rec.seconds, err);
        }
    }
    rec
}

fn run_char_no_load(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    rpc_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    let max_i_guard = (nom.rated_current_a * 1.2).max(4.0);
    drive.enable(9, max_i_guard)?;

    let steps = cfg.no_load_speed_steps.clamp(3, 16);
    let max_vel_rad_s = (nom.max_output_rpm * std::f64::consts::TAU / 60.0).max(1.0);
    let mut iq_curve = Vec::with_capacity(steps);
    let mut emf_curve = Vec::with_capacity(steps);
    let mut max_measured_rpm = 0.0_f64;
    let mut ke_samples = Vec::new();

    for idx in 1..=steps {
        let frac = idx as f64 / steps as f64;
        let cmd_vel = max_vel_rad_s * frac;
        rec.detail = format!(
            "空载扫速第 {idx}/{steps} 点 ({:.1} rpm)...",
            cmd_vel * 60.0 / std::f64::consts::TAU
        );
        on_progress(rec);
        drive.target(cmd_vel)?;
        let snap = sample_bench_averaged(orch, cfg, 260, cancel)?;
        let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();
        let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();
        let emf = snap["backEmfV"].as_f64().unwrap_or(0.0).abs();
        max_measured_rpm = max_measured_rpm.max(rpm);
        let motor_krpm = (rpm * nom.reducer_ratio) / 1000.0;
        if motor_krpm > 0.15 && emf > 0.2 {
            ke_samples.push(emf / motor_krpm);
        }
        iq_curve.push([round3(rpm), round3(iq)]);
        emf_curve.push([round3(rpm), round3(emf)]);
        rec.points.push(CharacteristicPoint {
            index: idx,
            x: round3(rpm),
            y: round3(iq),
            y2: round3(emf),
            current_a: round3(iq),
            torque_nm: round3(snap["torqueNm"].as_f64().unwrap_or(0.0).abs()),
            velocity_rpm: round3(rpm),
            bus_voltage_v: round3(snap["busVoltageV"].as_f64().unwrap_or(0.0)),
            input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
            mech_power_w: round3(snap["mechPowerW"].as_f64().unwrap_or(0.0)),
            efficiency_pct: 0.0,
            motor_temp_c: round3(snap["motorTempC"].as_f64().unwrap_or(0.0)),
            inverter_temp_c: round3(snap["inverterTempC"].as_f64().unwrap_or(0.0)),
        });
        rec.curves = vec![
            CharacteristicCurve {
                label: "空载电流 Iq0".into(),
                unit: "A".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: iq_curve.clone(),
            },
            CharacteristicCurve {
                label: "线反电势 Ke·N".into(),
                unit: "V".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: false,
                points: emf_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    let ke_v_per_krpm = if ke_samples.is_empty() {
        0.0
    } else {
        mean(&ke_samples)
    };
    let nom_ke = nom.flux_wb
        * f64::from(nom.pole_pairs)
        * (1000.0 * std::f64::consts::TAU / 60.0)
        * 3.0_f64.sqrt();
    let max_iq0 = iq_curve.iter().fold(0.0_f64, |a, p| a.max(p[1]));
    rec.kpis = vec![
        CharacteristicKpi {
            label: "实测空载最高转速".into(),
            value: format!("{max_measured_rpm:.1}"),
            unit: "rpm".into(),
            nominal: format!("标称 {:.1} rpm", nom.max_output_rpm),
            tone: "success".into(),
        },
        CharacteristicKpi {
            label: "反电势常数 Ke".into(),
            value: format!("{ke_v_per_krpm:.2}"),
            unit: "V/krpm".into(),
            nominal: format!("理论 {nom_ke:.2} V/krpm"),
            tone: "normal".into(),
        },
        CharacteristicKpi {
            label: "高速空载损耗电流".into(),
            value: format!("{max_iq0:.2}"),
            unit: "A".into(),
            nominal: format!("额定 {:.1} A", nom.rated_current_a),
            tone: "normal".into(),
        },
    ];
    Ok(format!(
        "空载最高转速 {max_measured_rpm:.1} rpm, Ke={ke_v_per_krpm:.2} V/krpm, 峰值空载电流 {max_iq0:.2} A"
    ))
}

fn run_char_kt_linearity(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mode = if rig.load_mode == LoadRigMode::None {
        LoadRigMode::DualMotor
    } else {
        rig.load_mode
    };
    let _guard = setup_bench(orch, rig, nom, Some(mode))?;
    match mode {
        LoadRigMode::LockedRotor => {
            rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "locked_rotor"}),
            )?;
        }
        LoadRigMode::DualMotor => {
            let low_hold_vel =
                (nom.rated_output_rpm * 0.12 * std::f64::consts::TAU / 60.0).clamp(0.15, 1.2);
            rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "hold_speed", "velocityRadS": low_hold_vel}),
            )?;
        }
        _ => {}
    }

    let mut drive = Drive::idle(orch, cancel)?;
    let sweep_max_i = (nom.rated_current_a * cfg.kt_max_current_ratio.clamp(0.5, 3.5))
        .min(nom.max_current_a)
        .max(1.0);
    drive.enable(10, (sweep_max_i * 1.25).max(5.0))?;

    let n_pts = cfg.kt_point_count.clamp(4, 24);
    let mut xs_rated = Vec::new();
    let mut ys_rated = Vec::new();
    let mut measured_curve = vec![[0.0, 0.0]];
    let mut secant_curve = Vec::new();
    let mut table_rows = vec![json!({"currentA": 0.0, "torqueNm": 0.0})];
    let mut prev_i = 0.0_f64;
    let mut prev_t = 0.0_f64;

    for idx in 1..=n_pts {
        let frac = idx as f64 / n_pts as f64;
        let target_i = sweep_max_i * frac;
        let cmd_trq = target_i * nom.nominal_kt_out_nm_per_a;
        if mode == LoadRigMode::ModbusDyno {
            let _ = rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!("Kt 标定第 {idx}/{n_pts} 点 (目标电流 {target_i:.2} A)...");
        on_progress(rec);
        drive.target(cmd_trq)?;
        let snap = sample_bench_averaged(orch, cfg, cfg.kt_dwell_ms, cancel)?;
        let iq = snap["iqA"]
            .as_f64()
            .unwrap_or(0.0)
            .abs()
            .max(target_i * 0.2);
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        let kt_sec = if iq > 0.05 { trq / iq } else { 0.0 };

        if iq <= nom.rated_current_a * 1.08 || xs_rated.len() < 3 {
            xs_rated.push(iq);
            ys_rated.push(trq);
        }
        measured_curve.push([round3(iq), round3(trq)]);
        if kt_sec > 0.0 {
            secant_curve.push([round3(iq), round3(kt_sec)]);
        }
        if round3(iq) > prev_i + 0.02 && round3(trq) > prev_t + 0.02 {
            prev_i = round3(iq);
            prev_t = round3(trq);
            table_rows.push(json!({"currentA": prev_i, "torqueNm": prev_t}));
        }

        rec.points.push(CharacteristicPoint {
            index: idx,
            x: round3(iq),
            y: round3(trq),
            y2: round3(kt_sec),
            current_a: round3(iq),
            torque_nm: round3(trq),
            velocity_rpm: round3(snap["velocityRpm"].as_f64().unwrap_or(0.0)),
            bus_voltage_v: round3(snap["busVoltageV"].as_f64().unwrap_or(0.0)),
            input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
            mech_power_w: round3(snap["mechPowerW"].as_f64().unwrap_or(0.0)),
            efficiency_pct: round3(snap["efficiencyPct"].as_f64().unwrap_or(0.0)),
            motor_temp_c: round3(snap["motorTempC"].as_f64().unwrap_or(0.0)),
            inverter_temp_c: round3(snap["inverterTempC"].as_f64().unwrap_or(0.0)),
        });

        let (kt_fit, _, _) = linear_fit_through_origin_and_r2(&xs_rated, &ys_rated);
        rec.curves = vec![
            CharacteristicCurve {
                label: "实测 Iq-T 曲线".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: measured_curve.clone(),
            },
            CharacteristicCurve {
                label: "额定线性拟合".into(),
                unit: "N·m".into(),
                rgb: [148, 163, 184],
                right_axis: false,
                dashed: true,
                points: vec![[0.0, 0.0], [round3(iq), round3(kt_fit * iq)]],
            },
            CharacteristicCurve {
                label: "割线 Kt(I)".into(),
                unit: "N·m/A".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: false,
                points: secant_curve.clone(),
            },
        ];
        on_progress(rec);

        if target_i > nom.rated_current_a && cfg.kt_cooldown_ms > 0 {
            drive.target(0.0)?;
            sleep_cancellable(Duration::from_millis(cfg.kt_cooldown_ms), cancel)?;
        }
    }

    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let (kt_out, r2, nonlin_pct) = linear_fit_through_origin_and_r2(&xs_rated, &ys_rated);
    let kt_motor = kt_out / nom.reducer_ratio.max(1.0);
    let last_secant = secant_curve.last().map(|p| p[1]).unwrap_or(kt_out);
    let sat_drop_pct = if kt_out > 1e-6 {
        ((kt_out - last_secant).max(0.0) / kt_out) * 100.0
    } else {
        0.0
    };

    rec.writeback = json!({
        "kind": "torque_calibration",
        "pointer": format!("{}/torqueCalibration", nom.act_ptr),
        "rows": table_rows,
        "ktOutNmPerA": round3(kt_out),
        "ktMotorNmPerA": round3(kt_motor),
    });
    rec.kpis = vec![
        CharacteristicKpi {
            label: "输出侧等效 Kt".into(),
            value: format!("{kt_out:.3}"),
            unit: "N·m/A".into(),
            nominal: format!("标称 {:.3} N·m/A", nom.nominal_kt_out_nm_per_a),
            tone: "success".into(),
        },
        CharacteristicKpi {
            label: "电机轴 Kt".into(),
            value: format!("{kt_motor:.4}"),
            unit: "N·m/A".into(),
            nominal: format!("标称 {:.4} N·m/A", nom.nominal_kt_motor_nm_per_a),
            tone: "normal".into(),
        },
        CharacteristicKpi {
            label: "额定区线性度 R2".into(),
            value: format!("{r2:.4}"),
            unit: String::new(),
            nominal: format!("非线性误差 {nonlin_pct:.2}%"),
            tone: if r2 >= 0.98 { "success" } else { "warning" }.into(),
        },
        CharacteristicKpi {
            label: "峰值磁饱和衰减".into(),
            value: format!("{sat_drop_pct:.1}"),
            unit: "%".into(),
            nominal: format!("最大扫点 {:.1} A", prev_i),
            tone: "normal".into(),
        },
    ];
    Ok(format!(
        "输出 Kt={kt_out:.3} N·m/A (电机轴 {kt_motor:.4}), 线性度 R2={r2:.4}, 饱和衰减 {sat_drop_pct:.1}%"
    ))
}

fn run_char_tn_efficiency(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mode = match rig.load_mode {
        LoadRigMode::None | LoadRigMode::LockedRotor => LoadRigMode::DualMotor,
        other => other,
    };
    let _guard = setup_bench(orch, rig, nom, Some(mode))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.max_current_a * 1.15).max(6.0))?;

    let n_spd = cfg.tn_speed_steps.clamp(3, 12);
    let n_load = cfg.tn_load_steps.clamp(2, 10);
    let max_vel_rad_s = (nom.max_output_rpm * std::f64::consts::TAU / 60.0).max(1.0);
    let max_sweep_trq = (nom.rated_output_torque_nm * 1.45).min(nom.max_output_torque_nm);

    let mut envelope_pts: Vec<[f64; 2]> = Vec::new();
    let mut eff_pts: Vec<[f64; 2]> = Vec::new();
    let mut peak_eff = 0.0_f64;
    let mut rated_eff = 0.0_f64;
    let mut best_rated_dist = f64::INFINITY;
    let mut max_mech_w = 0.0_f64;
    let mut pt_idx = 0usize;

    for s_idx in 1..=n_spd {
        let spd_frac = s_idx as f64 / n_spd as f64;
        let cmd_vel = max_vel_rad_s * spd_frac;
        drive.target(cmd_vel)?;
        let mut best_trq_at_spd = 0.0_f64;
        let mut spd_at_max_trq = 0.0_f64;
        let mut eff_at_max_trq = 0.0_f64;

        for l_idx in 1..=n_load {
            pt_idx += 1;
            let load_frac = l_idx as f64 / n_load as f64;
            let load_trq = max_sweep_trq * load_frac;
            rec.detail = format!(
                "T-N 外特性扫点 ({s_idx}/{n_spd} 转速档 x {l_idx}/{n_load} 负载档, 目标 {load_trq:.1} N·m)..."
            );
            on_progress(rec);
            rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": load_trq}),
            )?;
            let snap = sample_bench_averaged(orch, cfg, cfg.tn_point_dwell_ms, cancel)?;
            let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
            let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();
            let eff = snap["efficiencyPct"].as_f64().unwrap_or(0.0);
            let p_mech = snap["mechPowerW"].as_f64().unwrap_or(0.0);
            let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();

            peak_eff = peak_eff.max(eff);
            max_mech_w = max_mech_w.max(p_mech);
            let dist = ((rpm - nom.rated_output_rpm) / nom.rated_output_rpm.max(1.0)).powi(2)
                + ((trq - nom.rated_output_torque_nm) / nom.rated_output_torque_nm.max(0.5))
                    .powi(2);
            if dist < best_rated_dist {
                best_rated_dist = dist;
                rated_eff = eff;
            }
            if trq >= best_trq_at_spd {
                best_trq_at_spd = trq;
                spd_at_max_trq = rpm;
                eff_at_max_trq = eff;
            }

            rec.points.push(CharacteristicPoint {
                index: pt_idx,
                x: round3(trq),
                y: round3(rpm),
                y2: round3(eff),
                current_a: round3(iq),
                torque_nm: round3(trq),
                velocity_rpm: round3(rpm),
                bus_voltage_v: round3(snap["busVoltageV"].as_f64().unwrap_or(0.0)),
                input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
                mech_power_w: round3(p_mech),
                efficiency_pct: round3(eff),
                motor_temp_c: round3(snap["motorTempC"].as_f64().unwrap_or(0.0)),
                inverter_temp_c: round3(snap["inverterTempC"].as_f64().unwrap_or(0.0)),
            });
        }

        envelope_pts.push([round3(best_trq_at_spd), round3(spd_at_max_trq)]);
        eff_pts.push([round3(best_trq_at_spd), round3(eff_at_max_trq)]);
        let mut sorted_env = envelope_pts.clone();
        sorted_env.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut sorted_eff = eff_pts.clone();
        sorted_eff.sort_by(|a, b| a[0].total_cmp(&b[0]));
        rec.curves = vec![
            CharacteristicCurve {
                label: "T-N 外特性包络".into(),
                unit: "rpm".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: sorted_env,
            },
            CharacteristicCurve {
                label: "系统总效率 η".into(),
                unit: "%".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: false,
                points: sorted_eff,
            },
        ];
        on_progress(rec);
    }

    let _ = rpc_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    rec.writeback = json!({
        "kind": "rated_envelope",
        "actPtr": nom.act_ptr,
        "maxMechPowerW": round3(max_mech_w),
        "peakEfficiencyPct": round3(peak_eff),
        "ratedEfficiencyPct": round3(rated_eff),
    });
    rec.kpis = vec![
        CharacteristicKpi {
            label: "最大输出机械功率".into(),
            value: format!("{max_mech_w:.1}"),
            unit: "W".into(),
            nominal: format!(
                "标称额定 {:.1} W",
                nom.rated_output_torque_nm * nom.rated_output_rpm * std::f64::consts::TAU / 60.0
            ),
            tone: "success".into(),
        },
        CharacteristicKpi {
            label: "峰值系统总效率".into(),
            value: format!("{peak_eff:.1}"),
            unit: "%".into(),
            nominal: format!("额定点效率 {rated_eff:.1}%"),
            tone: "success".into(),
        },
        CharacteristicKpi {
            label: "包络采样网格".into(),
            value: format!("{pt_idx}"),
            unit: "点".into(),
            nominal: format!("{n_spd} 速 x {n_load} 矩"),
            tone: "normal".into(),
        },
    ];
    Ok(format!(
        "T-N 包络 {pt_idx} 点完成: 最大机械功率 {max_mech_w:.1} W, 峰值效率 {peak_eff:.1}% (额定点 {rated_eff:.1}%)"
    ))
}

fn run_char_rated_thermal(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mode = match rig.load_mode {
        LoadRigMode::None | LoadRigMode::LockedRotor => LoadRigMode::DualMotor,
        other => other,
    };
    let _guard = setup_bench(orch, rig, nom, Some(mode))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.65).max(5.0))?;

    let rated_vel_rad_s = (nom.rated_output_rpm * std::f64::consts::TAU / 60.0).max(0.5);
    drive.target(rated_vel_rad_s)?;
    rpc_ok(
        orch,
        "rtlink",
        "bench.apply_load",
        json!({"kind": "opposing_torque", "torqueNm": nom.rated_output_torque_nm}),
    )?;

    let total_dur_s = cfg.rated_duration_s.clamp(1.0, 7200.0);
    let step_ms = ((total_dur_s * 1000.0 / 20.0) as u64).clamp(120, 2000);
    let t0 = Instant::now();
    let mut motor_t_curve = Vec::new();
    let mut inv_t_curve = Vec::new();
    let mut trq_curve = Vec::new();
    let mut init_motor_t = None;
    let mut init_trq = None;
    let mut idx = 0usize;

    while t0.elapsed().as_secs_f64() < total_dur_s {
        idx += 1;
        let snap = sample_bench_averaged(orch, cfg, step_ms, cancel)?;
        let elapsed_s = round3(t0.elapsed().as_secs_f64());
        let mt = snap["motorTempC"].as_f64().unwrap_or(25.0);
        let it = snap["inverterTempC"].as_f64().unwrap_or(25.0);
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();
        let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();

        if init_motor_t.is_none() {
            init_motor_t = Some(mt);
        }
        if init_trq.is_none() && trq > 0.1 {
            init_trq = Some(trq);
        }

        motor_t_curve.push([elapsed_s, round3(mt)]);
        inv_t_curve.push([elapsed_s, round3(it)]);
        trq_curve.push([elapsed_s, round3(trq)]);

        rec.detail = format!(
            "额定连续运行 {elapsed_s:.1}/{total_dur_s:.0} s: 电机 {mt:.1} °C, 驱动板 {it:.1} °C, 力矩 {trq:.2} N·m"
        );
        rec.points.push(CharacteristicPoint {
            index: idx,
            x: elapsed_s,
            y: round3(mt),
            y2: round3(trq),
            current_a: round3(iq),
            torque_nm: round3(trq),
            velocity_rpm: round3(rpm),
            bus_voltage_v: round3(snap["busVoltageV"].as_f64().unwrap_or(0.0)),
            input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
            mech_power_w: round3(snap["mechPowerW"].as_f64().unwrap_or(0.0)),
            efficiency_pct: round3(snap["efficiencyPct"].as_f64().unwrap_or(0.0)),
            motor_temp_c: round3(mt),
            inverter_temp_c: round3(it),
        });
        rec.curves = vec![
            CharacteristicCurve {
                label: "电机绕组温度".into(),
                unit: "°C".into(),
                rgb: [239, 68, 68],
                right_axis: false,
                dashed: false,
                points: motor_t_curve.clone(),
            },
            CharacteristicCurve {
                label: "驱动板温度".into(),
                unit: "°C".into(),
                rgb: [245, 158, 11],
                right_axis: false,
                dashed: true,
                points: inv_t_curve.clone(),
            },
            CharacteristicCurve {
                label: "实测输出力矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: true,
                dashed: false,
                points: trq_curve.clone(),
            },
        ];
        on_progress(rec);

        if motor_t_curve.len() >= 8 && elapsed_s >= 30.0 {
            let back = &motor_t_curve[motor_t_curve.len() - 6];
            let cur = motor_t_curve.last().unwrap();
            let dt_min = ((cur[0] - back[0]) / 60.0).max(1e-3);
            let slope_c_per_min = (cur[1] - back[1]).abs() / dt_min;
            if slope_c_per_min <= cfg.rated_equilibrium_slope_c_per_min
                && elapsed_s >= total_dur_s * 0.5
            {
                break;
            }
        }
    }

    let _ = rpc_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    let start_mt = init_motor_t.unwrap_or(25.0);
    let final_mt = motor_t_curve.last().map(|p| p[1]).unwrap_or(start_mt);
    let final_it = inv_t_curve.last().map(|p| p[1]).unwrap_or(25.0);
    let rise_c = (final_mt - start_mt).max(0.0);
    let final_trq = trq_curve.last().map(|p| p[1]).unwrap_or(0.0);
    let retention_pct = match init_trq {
        Some(t0_val) if t0_val > 0.1 => ((final_trq / t0_val) * 100.0).clamp(0.0, 120.0),
        _ => 100.0,
    };

    rec.kpis = vec![
        CharacteristicKpi {
            label: "绕组最高温度 / 温升".into(),
            value: format!("{final_mt:.1} (+{rise_c:.1})"),
            unit: "°C".into(),
            nominal: format!("红线 {:.0} °C", cfg.max_motor_temp_c),
            tone: if final_mt < cfg.max_motor_temp_c * 0.9 {
                "success"
            } else {
                "warning"
            }
            .into(),
        },
        CharacteristicKpi {
            label: "驱动板稳态温度".into(),
            value: format!("{final_it:.1}"),
            unit: "°C".into(),
            nominal: format!("红线 {:.0} °C", cfg.max_inverter_temp_c),
            tone: "normal".into(),
        },
        CharacteristicKpi {
            label: "热态额定力矩保持率".into(),
            value: format!("{retention_pct:.1}"),
            unit: "%".into(),
            nominal: format!("末态 {final_trq:.2} N·m"),
            tone: "success".into(),
        },
    ];
    Ok(format!(
        "额定工况运行 {:.1} s: 电机稳态 {final_mt:.1} °C (温升 +{rise_c:.1} °C), 板温 {final_it:.1} °C, 力矩保持 {retention_pct:.1}%",
        motor_t_curve.last().map(|p| p[0]).unwrap_or(total_dur_s)
    ))
}

fn run_char_peak_overload(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mode = if rig.load_mode == LoadRigMode::None {
        LoadRigMode::LockedRotor
    } else {
        rig.load_mode
    };
    let _guard = setup_bench(orch, rig, nom, Some(mode))?;
    match mode {
        LoadRigMode::LockedRotor => {
            rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "locked_rotor"}),
            )?;
        }
        LoadRigMode::DualMotor => {
            let hold_v =
                (nom.rated_output_rpm * 0.08 * std::f64::consts::TAU / 60.0).clamp(0.1, 0.8);
            rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "hold_speed", "velocityRadS": hold_v}),
            )?;
        }
        _ => {}
    }

    let idle_snap = rpc_ok(orch, "rtlink", "bench.sample", json!({}))?;
    let idle_vbus = idle_snap["busVoltageV"]
        .as_f64()
        .unwrap_or(nom.nominal_bus_v);

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.max_current_a * 1.25).max(8.0))?;

    let ratios = if cfg.peak_overload_ratios.is_empty() {
        vec![1.0, 1.5, 2.0, 2.5, 3.0]
    } else {
        cfg.peak_overload_ratios.clone()
    };

    let mut peak_trq = 0.0_f64;
    let mut peak_iq = 0.0_f64;
    let mut min_vbus = idle_vbus;
    let mut trq_curve = Vec::new();
    let mut stall_dur_curve = Vec::new();
    let mut stall_rows = Vec::new();
    let mut prev_stall_i = 0.0_f64;
    let mut prev_stall_s = f64::INFINITY;

    for (i_step, &ratio) in ratios.iter().enumerate() {
        let target_i = (nom.rated_current_a * ratio).min(nom.max_current_a);
        if target_i <= prev_stall_i + 0.05 {
            continue;
        }
        let cmd_trq = target_i * nom.nominal_kt_out_nm_per_a;
        if mode == LoadRigMode::ModbusDyno {
            let _ = rpc_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!(
            "峰值过载脉冲第 {} 级 ({:.1}x 额定 = {target_i:.1} A)...",
            i_step + 1,
            target_i / nom.rated_current_a.max(0.1)
        );
        on_progress(rec);

        drive.target(cmd_trq)?;
        let snap = sample_bench_averaged(orch, cfg, cfg.peak_pulse_ms.clamp(120, 3000), cancel)?;
        drive.target(0.0)?;

        let iq = snap["iqA"]
            .as_f64()
            .unwrap_or(0.0)
            .abs()
            .max(target_i * 0.25);
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        let vbus = snap["busVoltageV"].as_f64().unwrap_or(idle_vbus);
        peak_trq = peak_trq.max(trq);
        peak_iq = peak_iq.max(iq);
        min_vbus = min_vbus.min(vbus);

        let mult = (iq / nom.rated_current_a.max(0.1)).max(1.0);
        let allow_s = (60.0 / (mult * mult)).clamp(0.5, 120.0).min(prev_stall_s);
        if round3(iq) > prev_stall_i + 0.05 {
            prev_stall_i = round3(iq);
            prev_stall_s = round3(allow_s);
            stall_rows.push(json!({"currentA": prev_stall_i, "durationS": prev_stall_s}));
            trq_curve.push([prev_stall_i, round3(trq)]);
            stall_dur_curve.push([prev_stall_i, prev_stall_s]);
        }

        rec.points.push(CharacteristicPoint {
            index: i_step + 1,
            x: round3(iq),
            y: round3(trq),
            y2: round3(allow_s),
            current_a: round3(iq),
            torque_nm: round3(trq),
            velocity_rpm: round3(snap["velocityRpm"].as_f64().unwrap_or(0.0)),
            bus_voltage_v: round3(vbus),
            input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
            mech_power_w: round3(snap["mechPowerW"].as_f64().unwrap_or(0.0)),
            efficiency_pct: round3(snap["efficiencyPct"].as_f64().unwrap_or(0.0)),
            motor_temp_c: round3(snap["motorTempC"].as_f64().unwrap_or(0.0)),
            inverter_temp_c: round3(snap["inverterTempC"].as_f64().unwrap_or(0.0)),
        });
        rec.curves = vec![
            CharacteristicCurve {
                label: "峰值输出力矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: trq_curve.clone(),
            },
            CharacteristicCurve {
                label: "允许过载时间 I2t".into(),
                unit: "s".into(),
                rgb: [239, 68, 68],
                right_axis: true,
                dashed: true,
                points: stall_dur_curve.clone(),
            },
        ];
        on_progress(rec);

        if cfg.peak_cooldown_ms > 0 && i_step + 1 < ratios.len() {
            sleep_cancellable(
                Duration::from_millis(cfg.peak_cooldown_ms.clamp(100, 5000)),
                cancel,
            )?;
        }
    }

    drive.disable()?;
    let max_sag_v = (idle_vbus - min_vbus).max(0.0);

    rec.writeback = json!({
        "kind": "stall_and_peak",
        "stallPointer": format!("{}/stallCurve", nom.act_ptr),
        "maxTorquePointer": format!("{}/reducer/maxOutputTorqueNm", nom.act_ptr),
        "stallRows": stall_rows,
        "peakTorqueNm": round3(peak_trq),
        "peakCurrentA": round3(peak_iq),
    });
    rec.kpis = vec![
        CharacteristicKpi {
            label: "实测峰值输出力矩".into(),
            value: format!("{peak_trq:.2}"),
            unit: "N·m".into(),
            nominal: format!("标称 {:.1} N·m", nom.max_output_torque_nm),
            tone: "success".into(),
        },
        CharacteristicKpi {
            label: "实测峰值相电流".into(),
            value: format!("{peak_iq:.2}"),
            unit: "A".into(),
            nominal: format!("标称 {:.1} A", nom.max_current_a),
            tone: "normal".into(),
        },
        CharacteristicKpi {
            label: "母线最大瞬态压降".into(),
            value: format!("{max_sag_v:.2}"),
            unit: "V".into(),
            nominal: format!("最低 {min_vbus:.2} V"),
            tone: if max_sag_v <= 4.0 {
                "success"
            } else {
                "warning"
            }
            .into(),
        },
    ];
    Ok(format!(
        "峰值力矩={peak_trq:.2} N·m (峰值电流 {peak_iq:.2} A), 母线最大压降 {max_sag_v:.2} V"
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn build_characteristic_report_json(
    cases: &[CharacteristicCaseSpec],
    records: &BTreeMap<String, CharacteristicRecord>,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    project_name: &str,
    mcu: &str,
    transport: &str,
    device_sn: &str,
) -> Value {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut pending = 0usize;
    let mut items = Vec::with_capacity(cases.len());
    for c in cases {
        let rec = records.get(&c.id).cloned().unwrap_or_default();
        match rec.status {
            CaseStatus::Pass => passed += 1,
            CaseStatus::Fail => failed += 1,
            _ => pending += 1,
        }
        items.push(json!({
            "id": c.id,
            "group": "characteristic",
            "title": c.title,
            "mode": "auto",
            "optional": false,
            "status": rec.status.code(),
            "seconds": rec.seconds,
            "criteria": c.summary,
            "detail": rec.detail,
            "note": rec.note,
            "kpis": rec.kpis,
            "points": rec.points,
            "curves": rec.curves,
            "writeback": rec.writeback,
        }));
    }
    json!({
        "schema": "abd-foc-hardware-test-report/v2",
        "suiteKind": "characteristic",
        "suiteLabel": "特性测试",
        "timestampEpochSec": ts,
        "suiteTitle": "ABD-FOC 执行器特性测试",
        "project": project_name,
        "mcu": mcu,
        "transport": transport,
        "deviceSn": device_sn,
        "benchRig": rig,
        "characteristicConfig": cfg,
        "summary": {
            "total": cases.len(),
            "passed": passed,
            "failed": failed,
            "skipped": 0,
            "pending": pending,
            "requiredPending": 0,
            "optionalPending": pending,
            "ok": failed == 0 && passed > 0,
        },
        "items": items,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn render_characteristic_report_markdown(
    cases: &[CharacteristicCaseSpec],
    records: &BTreeMap<String, CharacteristicRecord>,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    project_name: &str,
    mcu: &str,
    transport: &str,
    device_sn: &str,
) -> String {
    let report = build_characteristic_report_json(
        cases,
        records,
        rig,
        cfg,
        project_name,
        mcu,
        transport,
        device_sn,
    );
    let sum = &report["summary"];
    let verdict = if sum["failed"].as_u64().unwrap_or(0) > 0 {
        "FAIL"
    } else if sum["passed"].as_u64().unwrap_or(0) > 0 {
        "PASS"
    } else {
        "INCOMPLETE"
    };
    let mut lines = vec![
        format!("# ABD-FOC 执行器特性测试报告 — {project_name} ({verdict})"),
        String::new(),
        format!(
            "- 工程: `{project_name}` | MCU: `{mcu}` | 传输: `{transport}` | 设备 SN: `{}`",
            if device_sn.is_empty() {
                "—"
            } else {
                device_sn
            }
        ),
        format!(
            "- 台架拓扑: 加载 `{}` | 力矩源 `{}` | 功率源 `{}`",
            rig.load_mode.label(),
            rig.torque_source.label(),
            rig.power_source.label()
        ),
        format!(
            "- 汇总: **{} 已完成 / {} 失败 / {} 未测** (共 {} 项)",
            sum["passed"], sum["failed"], sum["pending"], sum["total"]
        ),
        String::new(),
        "| 特性项目 | 状态 | 耗时 | 核心实测指标 |".into(),
        "| --- | :---: | ---: | --- |".into(),
    ];
    for c in cases {
        let rec = records.get(&c.id).cloned().unwrap_or_default();
        let dur = if rec.seconds > 0.0 {
            format!("{:.2} s", rec.seconds)
        } else {
            "-".into()
        };
        let detail = if rec.detail.is_empty() {
            "—".into()
        } else {
            rec.detail.replace('|', "\\|").replace('\n', " ")
        };
        lines.push(format!(
            "| {} (`{}`) | **{}** | {} | {} |",
            c.title,
            c.id,
            rec.status.label(),
            dur,
            detail
        ));
    }
    lines.push(String::new());
    for c in cases {
        let Some(rec) = records.get(&c.id).filter(|r| !r.points.is_empty()) else {
            continue;
        };
        lines.push(format!("## {} (`{}`)", c.title, c.id));
        lines.push(String::new());
        for kpi in &rec.kpis {
            lines.push(format!(
                "- **{}**: `{} {}` ({})",
                kpi.label, kpi.value, kpi.unit, kpi.nominal
            ));
        }
        lines.push(String::new());
        lines.push(
            "| # | 电流 (A) | 力矩 (N·m) | 转速 (rpm) | 母线 (V) | 输入功率 (W) | 机械功率 (W) | 效率 (%) | 电机温度 (°C) |"
                .into(),
        );
        lines.push("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |".into());
        for p in &rec.points {
            lines.push(format!(
                "| {} | {:.3} | {:.3} | {:.1} | {:.2} | {:.1} | {:.1} | {:.1} | {:.1} |",
                p.index,
                p.current_a,
                p.torque_nm,
                p.velocity_rpm,
                p.bus_voltage_v,
                p.input_power_w,
                p.mech_power_w,
                p.efficiency_pct,
                p.motor_temp_c
            ));
        }
        lines.push(String::new());
    }
    lines.join("\n")
}
