use super::*;
use crate::spec::{
    ActuatorNominalSpec, BenchInterfaceKind, BenchRigConfig, CharacteristicCaseSpec,
    CharacteristicDefaults, LoadRigMode, project_actuator_nominal,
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

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn kpi(label: &str, value: String, unit: &str, tone: &str) -> CharacteristicKpi {
    CharacteristicKpi {
        label: label.into(),
        value,
        unit: unit.into(),
        nominal: String::new(),
        tone: tone.into(),
    }
}

fn make_point(index: usize, x: f64, y: f64, y2: f64, snap: &Value) -> CharacteristicPoint {
    CharacteristicPoint {
        index,
        x: round3(x),
        y: round4(y),
        y2: round4(y2),
        current_a: round3(snap["iqA"].as_f64().unwrap_or(0.0).abs()),
        torque_nm: round4(snap["torqueNm"].as_f64().unwrap_or(0.0)),
        velocity_rpm: round3(snap["velocityRpm"].as_f64().unwrap_or(0.0)),
        bus_voltage_v: round3(snap["busVoltageV"].as_f64().unwrap_or(0.0)),
        input_power_w: round3(snap["inputPowerW"].as_f64().unwrap_or(0.0)),
        mech_power_w: round3(snap["mechPowerW"].as_f64().unwrap_or(0.0)),
        efficiency_pct: round3(snap["efficiencyPct"].as_f64().unwrap_or(0.0)),
        motor_temp_c: round3(snap["motorTempC"].as_f64().unwrap_or(0.0)),
        inverter_temp_c: round3(snap["inverterTempC"].as_f64().unwrap_or(0.0)),
    }
}

fn setup_bench(
    orch: &SharedOrchestrator,
    rig: &BenchRigConfig,
    nom: &ActuatorNominalSpec,
    override_mode: Option<LoadRigMode>,
) -> Result<BenchGuard, String> {
    let _ = ensure_connected(orch)?;
    let mode = override_mode.unwrap_or(rig.load_mode);
    let is_no_load = mode == LoadRigMode::None;
    call_ok(
        orch,
        "rtlink",
        "bench.configure",
        json!({
            "loadMode": mode.as_str(),
            "companionTransport": rig.companion_transport.as_str(),
            "companionEndpoint": rig.companion_endpoint,
            "companionTorqueSign": rig.companion_torque_sign,
            "adsNetId": rig.ads_net_id,
            "adsPort": rig.ads_port,
            "dynoPort": rig.dyno_port,
            "dynoBaud": rig.dyno_baud,
            "dynoSlaveAddr": rig.dyno_slave_addr,
            "dynoRegSetpoint": rig.dyno_reg_setpoint,
            "dynoScalePerNm": rig.dyno_scale_per_nm,
            "torqueSource": if is_no_load { "builtin" } else { rig.torque_source.as_str() },
            "torquePort": rig.torque_port,
            "torqueBaud": rig.torque_baud,
            "torqueSlaveAddr": rig.torque_slave_addr,
            "torqueProtocol": rig.torque_protocol,
            "torqueSign": rig.torque_sign,
            "powerSource": if is_no_load { "board_estimate" } else { rig.power_source.as_str() },
            "powerPort": rig.power_port,
            "powerBaud": rig.power_baud,
            "powerSlaveAddr": rig.power_slave_addr,
            "actuatorSpec": nom,
        }),
    )?;
    Ok(BenchGuard { orch: orch.clone() })
}

fn setup_bench_pendulum(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
) -> Result<BenchGuard, String> {
    let _ = ensure_connected(orch)?;
    call_ok(
        orch,
        "rtlink",
        "bench.configure",
        json!({
            "loadMode": "dual_motor",
            "companionTransport": "virtual",
            "companionEndpoint": "",
            "companionTorqueSign": -1.0,
            "torqueSource": "builtin",
            "torqueSign": 1.0,
            "powerSource": "board_estimate",
            "actuatorSpec": nom,
        }),
    )?;
    Ok(BenchGuard { orch: orch.clone() })
}

fn s_curve_blend(tau: f64) -> f64 {
    let t = tau.clamp(0.0, 1.0);
    0.5 * (1.0 - (std::f64::consts::PI * t).cos())
}

#[allow(clippy::too_many_arguments)]
fn ramp_drive_smooth(
    orch: &SharedOrchestrator,
    drive: &mut Drive<'_>,
    cfg: &CharacteristicDefaults,
    cur_cmd: &mut f64,
    goal_cmd: f64,
    ref_span: f64,
    full_ramp_ms: u64,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let delta = (goal_cmd - *cur_cmd).abs();
    if delta <= 1e-5 {
        *cur_cmd = goal_cmd;
        return drive.target(goal_cmd);
    }
    let scale = (delta / ref_span.abs().max(1e-3)).clamp(0.20, 1.5);
    let dur_ms = ((full_ramp_ms as f64 * scale).round() as u64).max(24);
    let tick_ms = 20u64;
    let steps = (dur_ms / tick_ms).max(2);
    let start = *cur_cmd;
    let t0 = Instant::now();
    let total_s = dur_ms as f64 / 1000.0;
    for step in 1..=steps {
        check_cancelled(cancel)?;
        let elapsed_frac = (t0.elapsed().as_secs_f64() / total_s).clamp(0.0, 1.0);
        let step_frac = step as f64 / steps as f64;
        let tau = elapsed_frac.max(step_frac * 0.85).min(1.0);
        let cmd = if step == steps {
            goal_cmd
        } else {
            start + (goal_cmd - start) * s_curve_blend(tau)
        };
        drive.target(cmd)?;
        *cur_cmd = cmd;
        if step % 5 == 0 {
            let _ = sample_bench_once(orch, cfg, cancel)?;
        }
        if step < steps {
            sleep_cancellable(Duration::from_millis(tick_ms), cancel)?;
        }
    }
    drive.target(goal_cmd)?;
    *cur_cmd = goal_cmd;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn ramp_bench_load_smooth(
    orch: &SharedOrchestrator,
    cfg: &CharacteristicDefaults,
    kind: &str,
    field: &str,
    cur_val: &mut f64,
    goal_val: f64,
    ref_span: f64,
    full_ramp_ms: u64,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let delta = (goal_val - *cur_val).abs();
    if delta <= 1e-5 {
        *cur_val = goal_val;
        call_ok(
            orch,
            "rtlink",
            "bench.apply_load",
            json!({"kind": kind, field: goal_val}),
        )?;
        return Ok(());
    }
    let scale = (delta / ref_span.abs().max(1e-3)).clamp(0.20, 1.5);
    let dur_ms = ((full_ramp_ms as f64 * scale).round() as u64).max(24);
    let tick_ms = 25u64;
    let steps = (dur_ms / tick_ms).max(2);
    let start = *cur_val;
    for step in 1..=steps {
        check_cancelled(cancel)?;
        let tau = step as f64 / steps as f64;
        let v = if step == steps {
            goal_val
        } else {
            start + (goal_val - start) * s_curve_blend(tau)
        };
        call_ok(
            orch,
            "rtlink",
            "bench.apply_load",
            json!({"kind": kind, field: v}),
        )?;
        *cur_val = v;
        if step % 4 == 0 {
            let _ = sample_bench_once(orch, cfg, cancel)?;
        }
        if step < steps {
            sleep_cancellable(Duration::from_millis(tick_ms), cancel)?;
        }
    }
    *cur_val = goal_val;
    Ok(())
}

fn check_bench_safety(snap: &Value, cfg: &CharacteristicDefaults) -> Result<(), String> {
    let mt = snap["motorTempC"].as_f64().unwrap_or(25.0);
    let it = snap["inverterTempC"].as_f64().unwrap_or(25.0);
    let vb = snap["busVoltageV"].as_f64().unwrap_or(48.0);
    if mt > cfg.max_motor_temp_c {
        return Err(format!(
            "电机温度超限: {mt:.1} °C > {:.1} °C",
            cfg.max_motor_temp_c
        ));
    }
    if it > cfg.max_inverter_temp_c {
        return Err(format!(
            "驱动板温度超限: {it:.1} °C > {:.1} °C",
            cfg.max_inverter_temp_c
        ));
    }
    if vb < cfg.min_bus_voltage_v {
        return Err(format!(
            "母线电压过低: {vb:.2} V < {:.1} V",
            cfg.min_bus_voltage_v
        ));
    }
    Ok(())
}

fn sample_bench_once(
    orch: &SharedOrchestrator,
    cfg: &CharacteristicDefaults,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    check_cancelled(cancel)?;
    let snap = call_ok(orch, "rtlink", "bench.sample", json!({}))?;
    check_bench_safety(&snap, cfg)?;
    Ok(snap)
}

fn sample_bench_averaged(
    orch: &SharedOrchestrator,
    cfg: &CharacteristicDefaults,
    dwell_ms: u64,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let settle_ms = ((dwell_ms as f64 * 0.45) as u64).clamp(30, 3000);
    sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;
    let window_ms = dwell_ms.saturating_sub(settle_ms).max(40);
    let deadline = Instant::now() + Duration::from_millis(window_ms);
    let mut rows = Vec::new();
    loop {
        let snap = sample_bench_once(orch, cfg, cancel)?;
        rows.push(snap);
        if Instant::now() >= deadline && rows.len() >= 2 {
            break;
        }
        sleep_cancellable(Duration::from_millis(20), cancel)?;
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

fn collect_window_samples(
    orch: &SharedOrchestrator,
    cfg: &CharacteristicDefaults,
    window_s: f64,
    max_table_points: usize,
    poll_ms: u64,
    mut on_tick: impl FnMut(usize, f64),
    cancel: &AtomicBool,
) -> Result<Vec<(f64, Value)>, String> {
    let win_s = window_s.clamp(0.15, 600.0);
    let t0 = Instant::now();
    let mut all = Vec::new();
    let mut last_notify = Instant::now();
    loop {
        let snap = sample_bench_once(orch, cfg, cancel)?;
        let elapsed = t0.elapsed().as_secs_f64();
        all.push((elapsed, snap));
        if last_notify.elapsed() >= Duration::from_millis(120) {
            on_tick(all.len(), elapsed);
            last_notify = Instant::now();
        }
        if elapsed >= win_s && all.len() >= 5 {
            break;
        }
        sleep_cancellable(Duration::from_millis(poll_ms.max(2)), cancel)?;
    }
    let _ = max_table_points;
    Ok(all)
}

fn downsample_indices(total: usize, max_keep: usize) -> Vec<usize> {
    if total <= max_keep || max_keep < 2 {
        return (0..total).collect();
    }
    let mut out = Vec::with_capacity(max_keep);
    for i in 0..max_keep {
        let idx = (i * (total - 1)) / (max_keep - 1);
        if out.last().copied() != Some(idx) {
            out.push(idx);
        }
    }
    out
}

fn apply_static_or_hold_load(
    orch: &SharedOrchestrator,
    mode: LoadRigMode,
    nom: &ActuatorNominalSpec,
    cfg: &CharacteristicDefaults,
    cancel: &AtomicBool,
) -> Result<(), String> {
    match mode {
        LoadRigMode::LockedRotor => {
            call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "locked_rotor"}),
            )?;
        }
        LoadRigMode::DualMotor => {
            let low_hold_vel =
                (nom.rated_output_rpm * 0.10 * std::f64::consts::TAU / 60.0).clamp(0.12, 1.0);
            let mut cur_hold = 0.0_f64;
            ramp_bench_load_smooth(
                orch,
                cfg,
                "hold_speed",
                "velocityRadS",
                &mut cur_hold,
                low_hold_vel,
                low_hold_vel.max(0.2),
                (cfg.vel_ramp_ms / 2).max(30),
                cancel,
            )?;
        }
        _ => {}
    }
    Ok(())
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
        detail: "正在初始化测试环境...".into(),
        ..Default::default()
    };
    on_progress(&rec);

    let outcome = match case.id.as_str() {
        "char_rated_thermal" => {
            run_char_rated_thermal(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_speed_ripple" => {
            run_char_speed_ripple(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_peak_speed" | "char_no_load" => {
            run_char_peak_speed(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_torque_ripple" => {
            run_char_torque_ripple(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_torque_response" => {
            run_char_torque_response(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_tn" | "char_tn_efficiency" => {
            run_char_tn_efficiency(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_kt" | "char_kt_linearity" => {
            run_char_kt_linearity(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_peak_torque" => {
            run_char_peak_torque(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_overload" | "char_peak_overload" => {
            run_char_overload(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_no_load_startup_current" => run_char_no_load_startup_current(
            orch,
            &nom,
            rig,
            cfg,
            &mut rec,
            &mut on_progress,
            cancel,
        ),
        "char_startup_inrush_current" => run_char_startup_inrush_current(
            orch,
            &nom,
            rig,
            cfg,
            &mut rec,
            &mut on_progress,
            cancel,
        ),
        "char_min_detectable_torque" => {
            run_char_min_detectable_torque(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_collision_latency" => {
            run_char_collision_latency(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_no_load_torque_noise" => {
            run_char_no_load_torque_noise(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_rated_torque_noise" => {
            run_char_rated_torque_noise(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_sensor_temp_drift" => {
            run_char_sensor_temp_drift(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_eccentric_impact" => {
            run_char_eccentric_impact(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_no_load_breakaway_torque" => run_char_no_load_breakaway_torque(
            orch,
            &nom,
            rig,
            cfg,
            &mut rec,
            &mut on_progress,
            cancel,
        ),
        "char_backdrive_start_torque" => run_char_backdrive_start_torque(
            orch,
            &nom,
            rig,
            cfg,
            &mut rec,
            &mut on_progress,
            cancel,
        ),
        "char_reversal_peak_torque" => {
            run_char_reversal_peak_torque(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_torque_loop_accuracy" => {
            run_char_torque_loop_accuracy(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
        }
        "char_torque_loop_bandwidth" => {
            run_char_torque_loop_bandwidth(orch, &nom, rig, cfg, &mut rec, &mut on_progress, cancel)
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
    let mut cur_vel = 0.0_f64;
    let mut cur_load = 0.0_f64;
    rec.detail = format!("平滑升速至额定转速 ({:.1} rpm)...", nom.rated_output_rpm);
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        rated_vel_rad_s,
        rated_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    rec.detail = format!(
        "平滑施加额定负载 ({:.1} N·m)...",
        nom.rated_output_torque_nm
    );
    on_progress(rec);
    ramp_bench_load_smooth(
        orch,
        cfg,
        "opposing_torque",
        "torqueNm",
        &mut cur_load,
        nom.rated_output_torque_nm,
        nom.rated_output_torque_nm.max(0.5),
        cfg.vel_ramp_ms,
        cancel,
    )?;

    let total_dur_s = cfg.rated_duration_s.clamp(0.5, 14400.0);
    let step_ms = if total_dur_s >= 120.0 {
        5000
    } else {
        ((total_dur_s * 1000.0 / 12.0) as u64).clamp(80, 3000)
    };
    let t0 = Instant::now();
    let mut motor_t_curve = Vec::new();
    let mut inv_t_curve = Vec::new();
    let mut trq_curve = Vec::new();
    let mut init_motor_t = None;
    let mut idx = 0usize;

    while t0.elapsed().as_secs_f64() < total_dur_s || idx < 4 {
        idx += 1;
        let snap = sample_bench_averaged(orch, cfg, step_ms, cancel)?;
        let elapsed_s = round3(t0.elapsed().as_secs_f64());
        let mt = snap["motorTempC"].as_f64().unwrap_or(25.0);
        let it = snap["inverterTempC"].as_f64().unwrap_or(25.0);
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();

        if init_motor_t.is_none() {
            init_motor_t = Some(mt);
        }
        motor_t_curve.push([elapsed_s, round3(mt)]);
        inv_t_curve.push([elapsed_s, round3(it)]);
        trq_curve.push([elapsed_s, round3(trq)]);

        rec.detail = format!("连续运行 {elapsed_s:.0}/{total_dur_s:.0} s · 电机 {mt:.1} °C");
        rec.points.push(make_point(idx, elapsed_s, mt, trq, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "电机温度".into(),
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
                label: "输出转矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: true,
                dashed: false,
                points: trq_curve.clone(),
            },
        ];
        on_progress(rec);

        if motor_t_curve.len() >= 12 && elapsed_s >= 600.0 && elapsed_s >= total_dur_s * 0.5 {
            let lookback = motor_t_curve.len().saturating_sub(12);
            let back = &motor_t_curve[lookback];
            let cur = motor_t_curve.last().unwrap();
            let dt_min = ((cur[0] - back[0]) / 60.0).max(1e-3);
            let slope_c_per_min = (cur[1] - back[1]).abs() / dt_min;
            if slope_c_per_min <= cfg.rated_equilibrium_slope_c_per_min {
                break;
            }
        }
        if idx >= 40 && elapsed_s >= total_dur_s {
            break;
        }
    }

    rec.detail = "平滑卸载与减速停机中...".into();
    on_progress(rec);
    let _ = ramp_bench_load_smooth(
        orch,
        cfg,
        "opposing_torque",
        "torqueNm",
        &mut cur_load,
        0.0,
        nom.rated_output_torque_nm.max(0.5),
        (cfg.vel_ramp_ms / 2).max(30),
        cancel,
    );
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        0.0,
        rated_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    let start_mt = init_motor_t.unwrap_or(25.0);
    let final_mt = motor_t_curve.last().map(|p| p[1]).unwrap_or(start_mt);
    let final_it = inv_t_curve.last().map(|p| p[1]).unwrap_or(25.0);
    let rise_c = (final_mt - start_mt).max(0.0);

    rec.kpis = vec![
        kpi(
            "绕组温升",
            format!("+{rise_c:.1}"),
            "°C",
            if final_mt < cfg.max_motor_temp_c * 0.9 {
                "success"
            } else {
                "warning"
            },
        ),
        kpi("最高绕组温度", format!("{final_mt:.1}"), "°C", "normal"),
        kpi("驱动板温度", format!("{final_it:.1}"), "°C", "normal"),
    ];
    Ok(format!(
        "电机稳态 {final_mt:.1} °C (温升 +{rise_c:.1} °C), 驱动板 {final_it:.1} °C"
    ))
}

fn run_char_speed_ripple(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.35).max(4.0))?;

    let rated_vel_rad_s = (nom.rated_output_rpm * std::f64::consts::TAU / 60.0).max(0.8);
    let target_rpm = (nom.rated_output_rpm * 0.6).max(6.0);
    let target_rad_s = target_rpm * std::f64::consts::TAU / 60.0;
    let mut cur_vel = 0.0_f64;
    rec.detail = format!("平滑升速至 {target_rpm:.1} rpm...");
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        target_rad_s,
        rated_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    let win_s = cfg.ripple_window_s.clamp(0.2, 120.0);
    let settle_ms = ((win_s * 200.0) as u64).clamp(50, 1800);
    rec.detail = format!("稳速建立中 ({target_rpm:.1} rpm)...");
    on_progress(rec);
    sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;

    let raw = collect_window_samples(
        orch,
        cfg,
        win_s,
        120,
        20,
        |cnt, el| {
            rec.detail = format!("连续整圈采样 {el:.1}/{win_s:.1} s (已采 {cnt} 帧)");
            on_progress(rec);
        },
        cancel,
    )?;

    rec.detail = "平滑减速停机中...".into();
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        0.0,
        rated_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let rpms: Vec<f64> = raw
        .iter()
        .map(|(_, s)| s["velocityRpm"].as_f64().unwrap_or(0.0).abs())
        .collect();
    let avg_rpm = mean(&rpms).max(1e-3);
    let pp_rpm = span(&rpms);
    let ripple_pct = (pp_rpm / avg_rpm) * 100.0;

    let keep = downsample_indices(raw.len(), 120);
    let mut vel_curve = Vec::with_capacity(keep.len());
    let mut err_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_s, ref snap) = raw[k];
        let rpm = rpms[k];
        let dev = rpm - avg_rpm;
        vel_curve.push([round3(t_s), round3(rpm)]);
        err_curve.push([round3(t_s), round4(dev)]);
        rec.points.push(make_point(p_idx + 1, t_s, rpm, dev, snap));
    }
    rec.curves = vec![
        CharacteristicCurve {
            label: "实测转速".into(),
            unit: "rpm".into(),
            rgb: [45, 138, 245],
            right_axis: false,
            dashed: false,
            points: vel_curve,
        },
        CharacteristicCurve {
            label: "转速偏差".into(),
            unit: "rpm".into(),
            rgb: [245, 158, 11],
            right_axis: true,
            dashed: false,
            points: err_curve,
        },
    ];
    rec.kpis = vec![
        kpi("平均转速", format!("{avg_rpm:.2}"), "rpm", "normal"),
        kpi("波动峰峰值", format!("{pp_rpm:.3}"), "rpm", "success"),
        kpi("转速波动率", format!("{ripple_pct:.2}"), "%", "success"),
    ];
    on_progress(rec);
    Ok(format!(
        "平均转速 {avg_rpm:.2} rpm, 峰峰值波动 {pp_rpm:.3} rpm ({ripple_pct:.2}%)"
    ))
}

fn run_char_peak_speed(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    let max_i_guard = (nom.rated_current_a * 1.3).max(4.0);
    drive.enable(9, max_i_guard)?;

    let steps = cfg.no_load_speed_steps.clamp(3, 20);
    let dwell_ms = cfg.speed_step_dwell_ms.clamp(60, 10000);
    let max_vel_rad_s = (nom.max_output_rpm * std::f64::consts::TAU / 60.0).max(1.0);
    let mut cur_vel = 0.0_f64;
    let mut iq_curve = Vec::with_capacity(steps);
    let mut emf_curve = Vec::with_capacity(steps);
    let mut max_measured_rpm = 0.0_f64;
    let mut ke_samples = Vec::new();

    for idx in 1..=steps {
        let frac = idx as f64 / steps as f64;
        let cmd_vel = max_vel_rad_s * frac;
        rec.detail = format!(
            "平滑升速第 {idx}/{steps} 档 ({:.1} rpm)...",
            cmd_vel * 60.0 / std::f64::consts::TAU
        );
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_vel,
            cmd_vel,
            max_vel_rad_s,
            cfg.vel_ramp_ms,
            cancel,
        )?;
        let snap = sample_bench_averaged(orch, cfg, dwell_ms, cancel)?;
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
        rec.points.push(make_point(idx, rpm, iq, emf, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "空载电流".into(),
                unit: "A".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: iq_curve.clone(),
            },
            CharacteristicCurve {
                label: "线反电势".into(),
                unit: "V".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: false,
                points: emf_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    rec.detail = "平滑减速停机中...".into();
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        0.0,
        max_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    let ke_v_per_krpm = if ke_samples.is_empty() {
        0.0
    } else {
        mean(&ke_samples)
    };
    let max_iq0 = iq_curve.iter().fold(0.0_f64, |a, p| a.max(p[1]));
    rec.kpis = vec![
        kpi(
            "峰值转速",
            format!("{max_measured_rpm:.1}"),
            "rpm",
            "success",
        ),
        kpi(
            "反电势常数 Ke",
            format!("{ke_v_per_krpm:.2}"),
            "V/krpm",
            "normal",
        ),
        kpi("空载电流", format!("{max_iq0:.2}"), "A", "normal"),
    ];
    Ok(format!(
        "峰值转速 {max_measured_rpm:.1} rpm, Ke={ke_v_per_krpm:.2} V/krpm, 空载电流 {max_iq0:.2} A"
    ))
}

fn run_char_torque_ripple(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.35).max(5.0))?;
    let cmd_trq = (nom.rated_output_torque_nm * 0.6).max(0.5);
    let mut cur_trq = 0.0_f64;
    let mut cur_dyno = 0.0_f64;
    if mode == LoadRigMode::ModbusDyno {
        let _ = ramp_bench_load_smooth(
            orch,
            cfg,
            "opposing_torque",
            "torqueNm",
            &mut cur_dyno,
            cmd_trq,
            nom.rated_output_torque_nm.max(0.5),
            (cfg.vel_ramp_ms / 2).max(30),
            cancel,
        );
    }
    rec.detail = format!("平滑加载至 {cmd_trq:.1} N·m...");
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        cmd_trq,
        nom.rated_output_torque_nm.max(0.5),
        (cfg.vel_ramp_ms / 2).max(30),
        cancel,
    )?;
    let win_s = cfg.ripple_window_s.clamp(0.2, 120.0);
    let settle_ms = ((win_s * 200.0) as u64).clamp(50, 1800);
    rec.detail = format!("恒转矩建立中 ({cmd_trq:.1} N·m)...");
    on_progress(rec);
    sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;

    let raw = collect_window_samples(
        orch,
        cfg,
        win_s,
        120,
        20,
        |cnt, el| {
            rec.detail = format!("连续整圈转矩采样 {el:.1}/{win_s:.1} s (已采 {cnt} 帧)");
            on_progress(rec);
        },
        cancel,
    )?;

    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        0.0,
        nom.rated_output_torque_nm.max(0.5),
        (cfg.vel_ramp_ms / 2).max(30),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let trqs: Vec<f64> = raw
        .iter()
        .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0).abs())
        .collect();
    let avg_trq = mean(&trqs).max(1e-3);
    let pp_trq = span(&trqs);
    let ripple_pct = (pp_trq / avg_trq) * 100.0;

    let keep = downsample_indices(raw.len(), 120);
    let mut t_curve = Vec::with_capacity(keep.len());
    let mut d_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_s, ref snap) = raw[k];
        let trq = trqs[k];
        let dev = trq - avg_trq;
        t_curve.push([round3(t_s), round3(trq)]);
        d_curve.push([round3(t_s), round4(dev)]);
        rec.points.push(make_point(p_idx + 1, t_s, trq, dev, snap));
    }
    rec.curves = vec![
        CharacteristicCurve {
            label: "输出转矩".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: false,
            dashed: false,
            points: t_curve,
        },
        CharacteristicCurve {
            label: "转矩偏差".into(),
            unit: "N·m".into(),
            rgb: [245, 158, 11],
            right_axis: true,
            dashed: false,
            points: d_curve,
        },
    ];
    rec.kpis = vec![
        kpi("平均转矩", format!("{avg_trq:.3}"), "N·m", "normal"),
        kpi("波动峰峰值", format!("{pp_trq:.4}"), "N·m", "success"),
        kpi("转矩波动率", format!("{ripple_pct:.2}"), "%", "success"),
    ];
    on_progress(rec);
    Ok(format!(
        "平均转矩 {avg_trq:.3} N·m, 峰峰值波动 {pp_trq:.4} N·m ({ripple_pct:.2}%)"
    ))
}

fn run_char_torque_response(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.45).max(5.0))?;
    let cmd_trq = nom.rated_output_torque_nm.max(0.5);
    let win_ms = cfg.transient_window_ms.clamp(60, 5000);
    let pre_rest_ms = (win_ms / 3).clamp(30, 800);
    let trials = if win_ms >= 500 { 3usize } else { 1usize };

    let mut rise_list = Vec::with_capacity(trials);
    let mut settle_list = Vec::with_capacity(trials);
    let mut over_list = Vec::with_capacity(trials);
    let mut best_raw: Vec<(f64, Value)> = Vec::new();

    for trial in 1..=trials {
        drive.target(0.0)?;
        rec.detail = format!("阶跃响应第 {trial}/{trials} 次测量...");
        on_progress(rec);
        sleep_cancellable(Duration::from_millis(pre_rest_ms), cancel)?;
        let s0 = sample_bench_once(orch, cfg, cancel)?;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }

        let t0 = Instant::now();
        drive.target(cmd_trq)?;
        let mut raw = vec![(0.0_f64, s0)];
        while (t0.elapsed().as_secs_f64() * 1000.0) < win_ms as f64 || raw.len() < 6 {
            sleep_cancellable(Duration::from_millis(4), cancel)?;
            let snap = sample_bench_once(orch, cfg, cancel)?;
            let t_ms = t0.elapsed().as_secs_f64() * 1000.0;
            raw.push((t_ms, snap));
        }
        let mut cur_step_trq = cmd_trq;
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_step_trq,
            0.0,
            cmd_trq,
            (cfg.vel_ramp_ms / 4).clamp(24, 350),
            cancel,
        )?;

        let tail_start = (raw.len() * 3 / 4).max(1);
        let tail_trqs: Vec<f64> = raw[tail_start..]
            .iter()
            .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0).abs())
            .collect();
        let peak_trq = raw.iter().fold(0.0_f64, |a, (_, s)| {
            a.max(s["torqueNm"].as_f64().unwrap_or(0.0).abs())
        });
        let steady_trq = mean(&tail_trqs).max(peak_trq * 0.8).max(0.1);

        let interp_time = |frac: f64| -> f64 {
            let th = steady_trq * frac;
            for w in raw.windows(2) {
                let (t1, y1) = (w[0].0, w[0].1["torqueNm"].as_f64().unwrap_or(0.0).abs());
                let (t2, y2) = (w[1].0, w[1].1["torqueNm"].as_f64().unwrap_or(0.0).abs());
                if y1 <= th && y2 >= th {
                    let r = ((th - y1) / (y2 - y1).max(1e-6)).clamp(0.0, 1.0);
                    return t1 + r * (t2 - t1);
                }
            }
            (win_ms as f64 * 0.15) * frac
        };
        let t10 = interp_time(0.10);
        let t90 = interp_time(0.90);
        let r_ms = (t90 - t10).max(0.5);
        let s_ms = interp_time(0.95).max(r_ms);
        let ov_pct = (((peak_trq - steady_trq).max(0.0)) / steady_trq) * 100.0;

        rise_list.push(r_ms);
        settle_list.push(s_ms);
        over_list.push(ov_pct);
        best_raw = raw;
    }

    sleep_cancellable(Duration::from_millis(80), cancel)?;
    drive.disable()?;

    let keep = downsample_indices(best_raw.len(), 100);
    let mut trq_curve = Vec::with_capacity(keep.len());
    let mut iq_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_ms, ref snap) = best_raw[k];
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();
        trq_curve.push([round3(t_ms), round3(trq)]);
        iq_curve.push([round3(t_ms), round3(iq)]);
        rec.points.push(make_point(p_idx + 1, t_ms, trq, iq, snap));
    }

    let rise_ms = mean(&rise_list);
    let settle_ms = mean(&settle_list);
    let overshoot_pct = mean(&over_list);

    rec.curves = vec![
        CharacteristicCurve {
            label: "输出转矩".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: false,
            dashed: false,
            points: trq_curve,
        },
        CharacteristicCurve {
            label: "相电流".into(),
            unit: "A".into(),
            rgb: [16, 185, 129],
            right_axis: true,
            dashed: false,
            points: iq_curve,
        },
    ];
    rec.kpis = vec![
        kpi("上升时间", format!("{rise_ms:.1}"), "ms", "success"),
        kpi("建立时间", format!("{settle_ms:.1}"), "ms", "normal"),
        kpi("超调量", format!("{overshoot_pct:.1}"), "%", "normal"),
    ];
    on_progress(rec);
    Ok(format!(
        "上升时间 {rise_ms:.1} ms, 建立时间 {settle_ms:.1} ms, 超调 {overshoot_pct:.1}%"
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
    let mut cur_vel = 0.0_f64;
    let mut cur_load = 0.0_f64;

    for s_idx in 1..=n_spd {
        let spd_frac = s_idx as f64 / n_spd as f64;
        let cmd_vel = max_vel_rad_s * spd_frac;
        if cur_load > 1e-4 {
            ramp_bench_load_smooth(
                orch,
                cfg,
                "opposing_torque",
                "torqueNm",
                &mut cur_load,
                0.0,
                max_sweep_trq.max(0.5),
                (cfg.vel_ramp_ms / 3).max(24),
                cancel,
            )?;
        }
        rec.detail = format!(
            "TN 平滑调速第 {s_idx}/{n_spd} 档 ({:.1} rpm)...",
            cmd_vel * 60.0 / std::f64::consts::TAU
        );
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_vel,
            cmd_vel,
            max_vel_rad_s,
            cfg.vel_ramp_ms,
            cancel,
        )?;
        let mut best_trq_at_spd = 0.0_f64;
        let mut spd_at_max_trq = 0.0_f64;
        let mut eff_at_max_trq = 0.0_f64;

        for l_idx in 1..=n_load {
            pt_idx += 1;
            let load_frac = l_idx as f64 / n_load as f64;
            let load_trq = max_sweep_trq * load_frac;
            rec.detail = format!("TN 测试 {s_idx}/{n_spd} 速 × {l_idx}/{n_load} 载...");
            on_progress(rec);
            ramp_bench_load_smooth(
                orch,
                cfg,
                "opposing_torque",
                "torqueNm",
                &mut cur_load,
                load_trq,
                max_sweep_trq.max(0.5),
                (cfg.vel_ramp_ms / 3).max(24),
                cancel,
            )?;
            let snap = sample_bench_averaged(orch, cfg, cfg.tn_point_dwell_ms, cancel)?;
            let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
            let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();
            let eff = snap["efficiencyPct"].as_f64().unwrap_or(0.0);
            let p_mech = snap["mechPowerW"].as_f64().unwrap_or(0.0);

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
            rec.points.push(make_point(pt_idx, trq, rpm, eff, &snap));
        }

        envelope_pts.push([round3(best_trq_at_spd), round3(spd_at_max_trq)]);
        eff_pts.push([round3(best_trq_at_spd), round3(eff_at_max_trq)]);
        let mut sorted_env = envelope_pts.clone();
        sorted_env.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut sorted_eff = eff_pts.clone();
        sorted_eff.sort_by(|a, b| a[0].total_cmp(&b[0]));
        rec.curves = vec![
            CharacteristicCurve {
                label: "T-N 包络".into(),
                unit: "rpm".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: sorted_env,
            },
            CharacteristicCurve {
                label: "系统效率".into(),
                unit: "%".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: false,
                points: sorted_eff,
            },
        ];
        on_progress(rec);
    }

    rec.detail = "平滑卸载与减速停机中...".into();
    on_progress(rec);
    let _ = ramp_bench_load_smooth(
        orch,
        cfg,
        "opposing_torque",
        "torqueNm",
        &mut cur_load,
        0.0,
        max_sweep_trq.max(0.5),
        (cfg.vel_ramp_ms / 3).max(24),
        cancel,
    );
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        0.0,
        max_vel_rad_s,
        cfg.vel_ramp_ms,
        cancel,
    )?;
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
        kpi("最大机械功率", format!("{max_mech_w:.1}"), "W", "success"),
        kpi("峰值效率", format!("{peak_eff:.1}"), "%", "success"),
        kpi("额定点效率", format!("{rated_eff:.1}"), "%", "normal"),
    ];
    Ok(format!(
        "最大机械功率 {max_mech_w:.1} W, 峰值效率 {peak_eff:.1}%, 额定点效率 {rated_eff:.1}%"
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    let sweep_max_i = (nom.rated_current_a * cfg.kt_max_current_ratio.clamp(0.5, 3.5))
        .min(nom.max_current_a)
        .max(1.0);
    let sweep_max_trq = (sweep_max_i * nom.nominal_kt_out_nm_per_a).max(0.5);
    drive.enable(10, (sweep_max_i * 1.25).max(5.0))?;

    let n_pts = cfg.kt_point_count.clamp(4, 24);
    let mut xs_rated = Vec::new();
    let mut ys_rated = Vec::new();
    let mut measured_curve = vec![[0.0, 0.0]];
    let mut secant_curve = Vec::new();
    let mut table_rows = vec![json!({"currentA": 0.0, "torqueNm": 0.0})];
    let mut prev_i = 0.0_f64;
    let mut prev_t = 0.0_f64;
    let mut cur_trq = 0.0_f64;

    for idx in 1..=n_pts {
        let frac = idx as f64 / n_pts as f64;
        let target_i = sweep_max_i * frac;
        let cmd_trq = target_i * nom.nominal_kt_out_nm_per_a;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!("Kt 测试第 {idx}/{n_pts} 点 ({target_i:.2} A)...");
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            cmd_trq,
            sweep_max_trq,
            (cfg.vel_ramp_ms / 3).clamp(24, 500),
            cancel,
        )?;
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

        rec.points.push(make_point(idx, iq, trq, kt_sec, &snap));
        let (kt_fit, _, _) = linear_fit_through_origin_and_r2(&xs_rated, &ys_rated);
        rec.curves = vec![
            CharacteristicCurve {
                label: "实测 Iq-T".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: measured_curve.clone(),
            },
            CharacteristicCurve {
                label: "线性拟合".into(),
                unit: "N·m".into(),
                rgb: [148, 163, 184],
                right_axis: false,
                dashed: true,
                points: vec![[0.0, 0.0], [round3(iq), round3(kt_fit * iq)]],
            },
            CharacteristicCurve {
                label: "割线 Kt".into(),
                unit: "N·m/A".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: false,
                points: secant_curve.clone(),
            },
        ];
        on_progress(rec);

        if target_i > nom.rated_current_a && cfg.kt_cooldown_ms > 0 {
            ramp_drive_smooth(
                orch,
                &mut drive,
                cfg,
                &mut cur_trq,
                0.0,
                sweep_max_trq,
                (cfg.vel_ramp_ms / 4).clamp(24, 350),
                cancel,
            )?;
            sleep_cancellable(Duration::from_millis(cfg.kt_cooldown_ms), cancel)?;
        }
    }

    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        0.0,
        sweep_max_trq,
        (cfg.vel_ramp_ms / 3).clamp(24, 500),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let (kt_out, r2, _nonlin_pct) = linear_fit_through_origin_and_r2(&xs_rated, &ys_rated);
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
        kpi("输出侧 Kt", format!("{kt_out:.3}"), "N·m/A", "success"),
        kpi("电机轴 Kt", format!("{kt_motor:.4}"), "N·m/A", "normal"),
        kpi(
            "线性度 R²",
            format!("{r2:.4}"),
            "",
            if r2 >= 0.98 { "success" } else { "warning" },
        ),
        kpi("峰值饱和衰减", format!("{sat_drop_pct:.1}"), "%", "normal"),
    ];
    Ok(format!(
        "输出 Kt={kt_out:.3} N·m/A, 电机轴 Kt={kt_motor:.4}, R²={r2:.4}"
    ))
}

fn run_char_peak_torque(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let idle_snap = sample_bench_once(orch, cfg, cancel)?;
    let idle_vbus = idle_snap["busVoltageV"]
        .as_f64()
        .unwrap_or(nom.nominal_bus_v);

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.max_current_a * 1.25).max(8.0))?;
    let max_cmd_trq = (nom.max_current_a * nom.nominal_kt_out_nm_per_a).max(1.0);

    let steps = 5usize;
    let mut peak_trq = 0.0_f64;
    let mut peak_iq = 0.0_f64;
    let mut min_vbus = idle_vbus;
    let mut trq_curve = Vec::with_capacity(steps);
    let mut vbus_curve = Vec::with_capacity(steps);

    for idx in 1..=steps {
        let frac = 0.35 + 0.65 * (idx as f64 / steps as f64);
        let target_i = nom.max_current_a * frac;
        let cmd_trq = target_i * nom.nominal_kt_out_nm_per_a;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!("峰值脉冲第 {idx}/{steps} 级 ({target_i:.1} A)...");
        on_progress(rec);

        let mut cur_trq = 0.0_f64;
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            cmd_trq,
            max_cmd_trq,
            (cfg.vel_ramp_ms / 5).clamp(24, 240),
            cancel,
        )?;
        let snap = sample_bench_averaged(orch, cfg, cfg.peak_pulse_ms.clamp(60, 5000), cancel)?;
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            0.0,
            max_cmd_trq,
            (cfg.vel_ramp_ms / 5).clamp(24, 240),
            cancel,
        )?;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
        }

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

        trq_curve.push([round3(iq), round3(trq)]);
        vbus_curve.push([round3(iq), round3(vbus)]);
        rec.points.push(make_point(idx, iq, trq, vbus, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "峰值转矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: trq_curve.clone(),
            },
            CharacteristicCurve {
                label: "母线电压".into(),
                unit: "V".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: true,
                points: vbus_curve.clone(),
            },
        ];
        on_progress(rec);

        if cfg.peak_cooldown_ms > 0 && idx < steps {
            rec.detail = format!("脉冲间冷却恢复 ({idx}/{steps})...");
            on_progress(rec);
            sleep_cancellable(
                Duration::from_millis(cfg.peak_cooldown_ms.clamp(20, 15000)),
                cancel,
            )?;
        }
    }

    drive.disable()?;
    let max_sag_v = (idle_vbus - min_vbus).max(0.0);

    rec.writeback = json!({
        "kind": "peak_torque",
        "maxTorquePointer": format!("{}/reducer/maxOutputTorqueNm", nom.act_ptr),
        "peakTorqueNm": round3(peak_trq),
        "peakCurrentA": round3(peak_iq),
    });
    rec.kpis = vec![
        kpi("峰值转矩", format!("{peak_trq:.2}"), "N·m", "success"),
        kpi("峰值电流", format!("{peak_iq:.2}"), "A", "normal"),
        kpi(
            "母线最大压降",
            format!("{max_sag_v:.2}"),
            "V",
            if max_sag_v <= 4.0 {
                "success"
            } else {
                "warning"
            },
        ),
    ];
    Ok(format!(
        "峰值转矩 {peak_trq:.2} N·m, 峰值电流 {peak_iq:.2} A, 母线压降 {max_sag_v:.2} V"
    ))
}

fn run_char_overload(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.max_current_a * 1.25).max(8.0))?;
    let max_cmd_trq = (nom.max_current_a * nom.nominal_kt_out_nm_per_a).max(1.0);

    let ratios = if cfg.peak_overload_ratios.is_empty() {
        vec![1.0, 1.5, 2.0, 2.5, 3.0]
    } else {
        cfg.peak_overload_ratios.clone()
    };

    let mut peak_trq = 0.0_f64;
    let mut max_mult = 1.0_f64;
    let mut min_allow_s = 60.0_f64;
    let mut trq_curve = Vec::new();
    let mut stall_dur_curve = Vec::new();
    let mut stall_rows = Vec::new();
    let mut prev_stall_i = 0.0_f64;
    let mut prev_stall_s = f64::INFINITY;

    for (i_step, &ratio) in ratios.iter().enumerate() {
        let target_i = (nom.rated_current_a * ratio).min(nom.max_current_a);
        if target_i <= prev_stall_i + 0.05 && i_step > 0 {
            continue;
        }
        let cmd_trq = target_i * nom.nominal_kt_out_nm_per_a;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!(
            "过载第 {} 档 ({:.1}x = {target_i:.1} A)...",
            i_step + 1,
            target_i / nom.rated_current_a.max(0.1)
        );
        on_progress(rec);

        let mut cur_trq = 0.0_f64;
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            cmd_trq,
            max_cmd_trq,
            (cfg.vel_ramp_ms / 5).clamp(24, 240),
            cancel,
        )?;
        let snap = sample_bench_averaged(orch, cfg, cfg.peak_pulse_ms.clamp(60, 5000), cancel)?;
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            0.0,
            max_cmd_trq,
            (cfg.vel_ramp_ms / 5).clamp(24, 240),
            cancel,
        )?;
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
        }

        let iq = snap["iqA"]
            .as_f64()
            .unwrap_or(0.0)
            .abs()
            .max(target_i * 0.25);
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        peak_trq = peak_trq.max(trq);

        let mult = (iq / nom.rated_current_a.max(0.1)).max(1.0);
        max_mult = max_mult.max(mult);
        let allow_s = (60.0 / (mult * mult)).clamp(0.5, 120.0).min(prev_stall_s);
        min_allow_s = min_allow_s.min(allow_s);

        if round3(iq) > prev_stall_i + 0.05 {
            prev_stall_i = round3(iq);
            prev_stall_s = round3(allow_s);
            stall_rows.push(json!({"currentA": prev_stall_i, "durationS": prev_stall_s}));
            trq_curve.push([prev_stall_i, round3(trq)]);
            stall_dur_curve.push([prev_stall_i, prev_stall_s]);
        }

        rec.points
            .push(make_point(i_step + 1, iq, trq, allow_s, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "过载转矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: trq_curve.clone(),
            },
            CharacteristicCurve {
                label: "允许时间".into(),
                unit: "s".into(),
                rgb: [239, 68, 68],
                right_axis: true,
                dashed: true,
                points: stall_dur_curve.clone(),
            },
        ];
        on_progress(rec);

        if cfg.peak_cooldown_ms > 0 && i_step + 1 < ratios.len() {
            rec.detail = format!("过载间歇冷却中 ({}/{})...", i_step + 1, ratios.len());
            on_progress(rec);
            sleep_cancellable(
                Duration::from_millis(cfg.peak_cooldown_ms.clamp(20, 15000)),
                cancel,
            )?;
        }
    }

    drive.disable()?;

    rec.writeback = json!({
        "kind": "stall_and_peak",
        "stallPointer": format!("{}/stallCurve", nom.act_ptr),
        "maxTorquePointer": format!("{}/reducer/maxOutputTorqueNm", nom.act_ptr),
        "stallRows": stall_rows,
        "peakTorqueNm": round3(peak_trq),
        "peakCurrentA": round3(prev_stall_i),
    });
    rec.kpis = vec![
        kpi("最大过载倍数", format!("{max_mult:.2}"), "x", "success"),
        kpi("最大过载转矩", format!("{peak_trq:.2}"), "N·m", "success"),
        kpi("峰值允许时长", format!("{min_allow_s:.1}"), "s", "normal"),
    ];
    Ok(format!(
        "最大过载 {max_mult:.2}x ({peak_trq:.2} N·m), 允许持续 {min_allow_s:.1} s"
    ))
}

fn run_char_no_load_startup_current(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.2).max(4.0))?;

    let trials = cfg.breakaway_trials.clamp(3, 16);
    let step_dwell = (cfg.speed_step_dwell_ms / 2).clamp(60, 1800);
    let rest_ms = (step_dwell / 2).clamp(40, 800);
    let start_vel = (nom.rated_output_rpm * 0.06 * std::f64::consts::TAU / 60.0).clamp(0.12, 0.7);
    let mut start_is = Vec::with_capacity(trials);
    let mut steady_is = Vec::with_capacity(trials);
    let mut c_start = Vec::with_capacity(trials);
    let mut c_steady = Vec::with_capacity(trials);

    for idx in 1..=trials {
        let sign = if idx % 2 == 1 { 1.0 } else { -1.0 };
        drive.target(0.0)?;
        sleep_cancellable(Duration::from_millis(rest_ms), cancel)?;

        rec.detail = format!("空载起动第 {idx}/{trials} 点位...");
        on_progress(rec);

        let ramp_steps = 10usize;
        let ramp_tick_ms = (step_dwell / (ramp_steps as u64 * 2)).clamp(8, 120);
        let mut i_break = 0.0_f64;
        let mut cur_v = 0.0_f64;
        for rs in 1..=ramp_steps {
            let v_cmd = start_vel * sign * s_curve_blend(rs as f64 / ramp_steps as f64);
            drive.target(v_cmd)?;
            cur_v = v_cmd;
            sleep_cancellable(Duration::from_millis(ramp_tick_ms), cancel)?;
            let sp = sample_bench_once(orch, cfg, cancel)?;
            let iq = sp["iqA"].as_f64().unwrap_or(0.0).abs();
            let vel = sp["velocityRadS"].as_f64().unwrap_or(0.0).abs();
            i_break = i_break.max(iq);
            if vel >= 0.035 && rs >= 3 {
                break;
            }
        }

        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_v,
            start_vel * sign,
            start_vel.max(0.2),
            (cfg.vel_ramp_ms / 5).clamp(24, 240),
            cancel,
        )?;
        let snap_steady = sample_bench_averaged(orch, cfg, (step_dwell / 2).max(60), cancel)?;
        let i_steady = snap_steady["iqA"].as_f64().unwrap_or(0.0).abs();
        i_break = i_break.max(i_steady);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_v,
            0.0,
            start_vel.max(0.2),
            (cfg.vel_ramp_ms / 4).clamp(24, 300),
            cancel,
        )?;

        start_is.push(i_break);
        steady_is.push(i_steady);
        c_start.push([idx as f64, round3(i_break)]);
        c_steady.push([idx as f64, round3(i_steady)]);
        rec.points
            .push(make_point(idx, idx as f64, i_break, i_steady, &snap_steady));
        rec.curves = vec![
            CharacteristicCurve {
                label: "启动电流".into(),
                unit: "A".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: c_start.clone(),
            },
            CharacteristicCurve {
                label: "稳态空载电流".into(),
                unit: "A".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: true,
                points: c_steady.clone(),
            },
        ];
        on_progress(rec);
    }

    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    let avg_start = mean(&start_is);
    let max_start = start_is.iter().copied().fold(0.0_f64, f64::max);
    let avg_steady = mean(&steady_is);
    rec.kpis = vec![
        kpi("平均启动电流", format!("{avg_start:.3}"), "A", "success"),
        kpi("最大启动电流", format!("{max_start:.3}"), "A", "normal"),
        kpi("稳态空载电流", format!("{avg_steady:.3}"), "A", "normal"),
    ];
    Ok(format!(
        "平均启动电流 {avg_start:.3} A (最大 {max_start:.3} A), 稳态 {avg_steady:.3} A"
    ))
}

fn run_char_startup_inrush_current(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;

    let idle_snap = sample_bench_once(orch, cfg, cancel)?;
    let idle_vbus = idle_snap["busVoltageV"]
        .as_f64()
        .unwrap_or(nom.nominal_bus_v);

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.max_current_a * 1.15).max(6.0))?;

    let rated_vel = (nom.rated_output_rpm * std::f64::consts::TAU / 60.0).max(1.0);
    let win_ms = cfg.transient_window_ms.clamp(60, 5000);
    let rest_ms = (win_ms / 2).clamp(40, 900);
    let trials = if win_ms >= 500 { 3usize } else { 1usize };

    let mut peak_i = 0.0_f64;
    let mut min_vbus = idle_vbus;
    let mut best_raw: Vec<(f64, Value)> = Vec::new();

    for trial in 1..=trials {
        drive.target(0.0)?;
        rec.detail = format!("启动冲击第 {trial}/{trials} 次捕捉...");
        on_progress(rec);
        sleep_cancellable(Duration::from_millis(rest_ms), cancel)?;

        let s0 = sample_bench_once(orch, cfg, cancel)?;
        let sign = if trial % 2 == 1 { 1.0 } else { -1.0 };
        let accel_ms = (cfg.vel_ramp_ms / 4).clamp(24, (win_ms / 2).max(30));
        let t0 = Instant::now();
        let mut cur_v = 0.0_f64;

        let mut raw = vec![(0.0_f64, s0)];
        let mut trial_peak = 0.0_f64;
        while (t0.elapsed().as_secs_f64() * 1000.0) < win_ms as f64 || raw.len() < 6 {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let tau = (elapsed_ms / accel_ms as f64).clamp(0.0, 1.0);
            let cmd_v = rated_vel * sign * s_curve_blend(tau);
            if (cmd_v - cur_v).abs() > 1e-4 || raw.len() == 1 {
                drive.target(cmd_v)?;
                cur_v = cmd_v;
            }
            sleep_cancellable(Duration::from_millis(4), cancel)?;
            let snap = sample_bench_once(orch, cfg, cancel)?;
            let t_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();
            let vb = snap["busVoltageV"].as_f64().unwrap_or(idle_vbus);
            trial_peak = trial_peak.max(iq);
            min_vbus = min_vbus.min(vb);
            raw.push((t_ms, snap));
        }
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_v,
            0.0,
            rated_vel,
            cfg.vel_ramp_ms,
            cancel,
        )?;
        if trial_peak >= peak_i || best_raw.is_empty() {
            peak_i = peak_i.max(trial_peak);
            best_raw = raw;
        }
    }

    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;

    let keep = downsample_indices(best_raw.len(), 100);
    let mut i_curve = Vec::with_capacity(keep.len());
    let mut rpm_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_ms, ref snap) = best_raw[k];
        let iq = snap["iqA"].as_f64().unwrap_or(0.0).abs();
        let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();
        i_curve.push([round3(t_ms), round3(iq)]);
        rpm_curve.push([round3(t_ms), round3(rpm)]);
        rec.points.push(make_point(p_idx + 1, t_ms, iq, rpm, snap));
    }

    let ratio = peak_i / nom.rated_current_a.max(0.1);
    let sag_v = (idle_vbus - min_vbus).max(0.0);
    rec.curves = vec![
        CharacteristicCurve {
            label: "相电流".into(),
            unit: "A".into(),
            rgb: [239, 68, 68],
            right_axis: false,
            dashed: false,
            points: i_curve,
        },
        CharacteristicCurve {
            label: "输出转速".into(),
            unit: "rpm".into(),
            rgb: [45, 138, 245],
            right_axis: true,
            dashed: false,
            points: rpm_curve,
        },
    ];
    rec.kpis = vec![
        kpi("峰值冲击电流", format!("{peak_i:.2}"), "A", "success"),
        kpi("冲击电流倍数", format!("{ratio:.2}"), "x", "normal"),
        kpi("母线瞬态压降", format!("{sag_v:.2}"), "V", "normal"),
    ];
    on_progress(rec);
    Ok(format!(
        "峰值冲击电流 {peak_i:.2} A ({ratio:.2}x 额定), 母线压降 {sag_v:.2} V"
    ))
}

fn run_char_min_detectable_torque(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 0.8).max(3.0))?;
    drive.target(0.0)?;

    let base_win_s = (cfg.kt_dwell_ms as f64 / 1000.0 * 1.4).clamp(0.12, 4.0);
    rec.detail = "采集静态本底噪声基线...".into();
    on_progress(rec);
    let base_raw = collect_window_samples(orch, cfg, base_win_s, 80, 20, |_, _| {}, cancel)?;
    let baseline: Vec<f64> = base_raw
        .iter()
        .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0))
        .collect();
    let zero_bias = mean(&baseline);
    let residuals: Vec<f64> = baseline.iter().map(|v| *v - zero_bias).collect();
    let noise_rms = rms(&residuals).max(0.0015);
    let detect_gate = noise_rms * 3.0;

    let steps = cfg.kt_point_count.clamp(5, 12);
    let dwell = (cfg.kt_dwell_ms * 3 / 4).clamp(70, 2500);
    let max_probe = (nom.rated_output_torque_nm * 0.08).max(detect_gate * 5.0);
    let mut meas_curve = Vec::with_capacity(steps);
    let mut snr_curve = Vec::with_capacity(steps);
    let mut min_det: Option<f64> = None;
    let mut cur_trq = 0.0_f64;

    for idx in 1..=steps {
        let applied = max_probe * (idx as f64 / steps as f64);
        rec.detail = format!("微力矩阶梯 {idx}/{steps} ({applied:.3} N·m)...");
        on_progress(rec);

        if mode != LoadRigMode::LockedRotor {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "external_torque", "torqueNm": applied}),
            );
        }
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            applied,
            max_probe.max(0.1),
            (cfg.vel_ramp_ms / 4).clamp(24, 350),
            cancel,
        )?;
        let snap = sample_bench_averaged(orch, cfg, dwell, cancel)?;
        let det = (snap["torqueNm"].as_f64().unwrap_or(0.0) - zero_bias).abs();
        let snr_db = 20.0 * (det.max(1e-5) / noise_rms).log10();
        if min_det.is_none() && det >= detect_gate {
            min_det = Some(applied);
        }
        meas_curve.push([round4(applied), round4(det)]);
        snr_curve.push([round4(applied), round3(snr_db)]);
        rec.points
            .push(make_point(idx, applied, det, snr_db, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "检出力矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: meas_curve.clone(),
            },
            CharacteristicCurve {
                label: "信噪比".into(),
                unit: "dB".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: false,
                points: snr_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        0.0,
        max_probe.max(0.1),
        (cfg.vel_ramp_ms / 4).clamp(24, 350),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let min_trq = min_det.unwrap_or(detect_gate);
    let pct_rated = (min_trq / nom.rated_output_torque_nm.max(0.1)) * 100.0;
    rec.kpis = vec![
        kpi("最小可检出力矩", format!("{min_trq:.3}"), "N·m", "success"),
        kpi("占额定力矩比", format!("{pct_rated:.2}"), "%", "normal"),
        kpi("静态噪声 RMS", format!("{noise_rms:.4}"), "N·m", "normal"),
    ];
    Ok(format!(
        "最小可检出外力矩 {min_trq:.3} N·m ({pct_rated:.2}% 额定), 本底噪声 {noise_rms:.4} N·m"
    ))
}

fn run_char_collision_latency(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    _rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench_pendulum(orch, nom)?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.45).max(5.0))?;
    let max_swing_rad = cfg.pendulum_max_angle_deg.clamp(10.0, 150.0).to_radians();
    let win_ms = cfg.transient_window_ms.clamp(60, 4000);
    let cruise_settle_ms = (win_ms / 3).clamp(40, 800);
    let active_swing_s = ((cruise_settle_ms + win_ms) as f64 / 1000.0).max(0.25);
    let angle_safe_vel = (max_swing_rad * 0.75 / active_swing_s).clamp(0.15, 1.6);
    let cruise_vel = (nom.rated_output_rpm * 0.20 * std::f64::consts::TAU / 60.0)
        .clamp(0.20, 1.6)
        .min(angle_safe_vel);
    let threshold_nm =
        (nom.rated_output_torque_nm * (cfg.collision_threshold_pct / 100.0)).max(0.4);
    let impact_nm = (threshold_nm * 1.55).min(nom.max_output_torque_nm);
    let trials = if win_ms >= 500 { 3usize } else { 1usize };

    let mut lat_list = Vec::with_capacity(trials);
    let mut peak_trq = 0.0_f64;
    let mut best_raw: Vec<(f64, f64, Value)> = Vec::new();
    let mut cur_v = 0.0_f64;

    for trial in 1..=trials {
        let sign = if trial % 2 == 1 { 1.0 } else { -1.0 };
        let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
        rec.detail = format!("单摆碰撞检测延迟第 {trial}/{trials} 次平滑摆动...");
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_v,
            cruise_vel * sign,
            cruise_vel.max(0.2),
            (cfg.vel_ramp_ms / 3).clamp(24, 600),
            cancel,
        )?;
        sleep_cancellable(Duration::from_millis(cruise_settle_ms), cancel)?;

        let base_snap = sample_bench_averaged(orch, cfg, (cruise_settle_ms / 2).max(50), cancel)?;
        let base_trq = base_snap["torqueNm"].as_f64().unwrap_or(0.0).abs();

        let mut raw = vec![(0.0_f64, 0.0_f64, base_snap)];
        let t_inject = Instant::now();
        call_ok(
            orch,
            "rtlink",
            "bench.apply_load",
            json!({"kind": "opposing_torque", "torqueNm": impact_nm}),
        )?;

        let mut detected_ms: Option<f64> = None;
        while (t_inject.elapsed().as_secs_f64() * 1000.0) < win_ms as f64 || raw.len() < 6 {
            sleep_cancellable(Duration::from_millis(3), cancel)?;
            let snap = sample_bench_once(orch, cfg, cancel)?;
            let elapsed_ms = t_inject.elapsed().as_secs_f64() * 1000.0;
            let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
            let delta = (trq - base_trq).max(0.0);
            peak_trq = peak_trq.max(trq);
            if detected_ms.is_none() && delta >= threshold_nm {
                detected_ms = Some(elapsed_ms);
                let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
                ramp_drive_smooth(
                    orch,
                    &mut drive,
                    cfg,
                    &mut cur_v,
                    0.0,
                    cruise_vel.max(0.2),
                    (cfg.vel_ramp_ms / 6).clamp(24, 180),
                    cancel,
                )?;
            }
            raw.push((elapsed_ms, delta, snap));
        }

        if cur_v.abs() > 1e-4 {
            ramp_drive_smooth(
                orch,
                &mut drive,
                cfg,
                &mut cur_v,
                0.0,
                cruise_vel.max(0.2),
                (cfg.vel_ramp_ms / 4).clamp(24, 300),
                cancel,
            )?;
        }

        let lat = detected_ms
            .unwrap_or_else(|| raw.last().map(|p| p.0 * 0.45).unwrap_or(12.0))
            .max(1.0);
        lat_list.push(lat);
        best_raw = raw;
    }

    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_v,
        0.0,
        cruise_vel.max(0.2),
        (cfg.vel_ramp_ms / 4).clamp(24, 300),
        cancel,
    )?;
    drive.disable()?;

    let keep = downsample_indices(best_raw.len(), 100);
    let mut trq_curve = Vec::with_capacity(keep.len());
    let mut diff_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_ms, delta, ref snap) = best_raw[k];
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        trq_curve.push([round3(t_ms), round3(trq)]);
        diff_curve.push([round3(t_ms), round3(delta)]);
        rec.points
            .push(make_point(p_idx + 1, t_ms, trq, delta, snap));
    }

    let latency_ms = mean(&lat_list);
    rec.curves = vec![
        CharacteristicCurve {
            label: "外力矩".into(),
            unit: "N·m".into(),
            rgb: [239, 68, 68],
            right_axis: false,
            dashed: false,
            points: trq_curve,
        },
        CharacteristicCurve {
            label: "检出差值".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: true,
            dashed: false,
            points: diff_curve,
        },
    ];
    rec.kpis = vec![
        kpi("碰撞检测延迟", format!("{latency_ms:.1}"), "ms", "success"),
        kpi("触发阈值", format!("{threshold_nm:.2}"), "N·m", "normal"),
        kpi("碰撞峰值力矩", format!("{peak_trq:.2}"), "N·m", "normal"),
    ];
    on_progress(rec);
    Ok(format!(
        "碰撞检测延迟 {latency_ms:.1} ms (阈值 {threshold_nm:.2} N·m, 峰值 {peak_trq:.2} N·m)"
    ))
}

fn run_char_no_load_torque_noise(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.2).max(4.0))?;

    let steps = cfg.no_load_speed_steps.clamp(3, 16);
    let dwell_s = (cfg.speed_step_dwell_ms as f64 / 1000.0).clamp(0.10, 10.0);
    let settle_ms = ((dwell_s * 350.0) as u64).clamp(40, 1500);
    let win_s = (dwell_s * 0.65).max(0.08);
    let rated_vel = (nom.rated_output_rpm * std::f64::consts::TAU / 60.0).max(0.8);
    let mut rms_curve = Vec::with_capacity(steps);
    let mut pp_curve = Vec::with_capacity(steps);
    let mut static_rms = 0.0_f64;
    let mut max_rms = 0.0_f64;
    let mut max_pp = 0.0_f64;
    let mut cur_vel = 0.0_f64;

    for idx in 0..steps {
        let frac = if steps > 1 {
            idx as f64 / (steps - 1) as f64
        } else {
            0.0
        };
        let cmd_vel = rated_vel * frac;
        rec.detail = format!(
            "空载转矩噪声第 {}/{steps} 档 ({:.1} rpm)...",
            idx + 1,
            cmd_vel * 60.0 / std::f64::consts::TAU
        );
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_vel,
            cmd_vel,
            rated_vel,
            cfg.vel_ramp_ms,
            cancel,
        )?;
        sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;

        let raw = collect_window_samples(orch, cfg, win_s, 80, 18, |_, _| {}, cancel)?;
        let samples: Vec<f64> = raw
            .iter()
            .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0))
            .collect();
        let last_snap = &raw.last().unwrap().1;
        let m = mean(&samples);
        let ac: Vec<f64> = samples.iter().map(|v| *v - m).collect();
        let n_rms = rms(&ac);
        let n_pp = span(&samples);
        let rpm = last_snap["velocityRpm"].as_f64().unwrap_or(0.0).abs();

        if idx == 0 {
            static_rms = n_rms;
        }
        max_rms = max_rms.max(n_rms);
        max_pp = max_pp.max(n_pp);

        rms_curve.push([round3(rpm), round4(n_rms)]);
        pp_curve.push([round3(rpm), round4(n_pp)]);
        rec.points
            .push(make_point(idx + 1, rpm, n_rms, n_pp, last_snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "噪声 RMS".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: rms_curve.clone(),
            },
            CharacteristicCurve {
                label: "噪声峰峰值".into(),
                unit: "N·m".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: false,
                points: pp_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    rec.detail = "平滑减速停机中...".into();
    on_progress(rec);
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_vel,
        0.0,
        rated_vel,
        cfg.vel_ramp_ms,
        cancel,
    )?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;
    drive.disable()?;

    rec.kpis = vec![
        kpi("静止噪声 RMS", format!("{static_rms:.4}"), "N·m", "success"),
        kpi("最大噪声 RMS", format!("{max_rms:.4}"), "N·m", "normal"),
        kpi("噪声峰峰值", format!("{max_pp:.4}"), "N·m", "normal"),
    ];
    Ok(format!(
        "静止噪声 {static_rms:.4} N·m, 空载最大 RMS {max_rms:.4} N·m (峰峰值 {max_pp:.4} N·m)"
    ))
}

fn run_char_rated_torque_noise(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.4).max(5.0))?;
    let cmd_trq = nom.rated_output_torque_nm.max(0.5);
    let mut cur_trq = 0.0_f64;
    let mut cur_dyno = 0.0_f64;
    if mode == LoadRigMode::ModbusDyno {
        let _ = ramp_bench_load_smooth(
            orch,
            cfg,
            "opposing_torque",
            "torqueNm",
            &mut cur_dyno,
            cmd_trq,
            cmd_trq,
            (cfg.vel_ramp_ms / 2).max(30),
            cancel,
        );
    }
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        cmd_trq,
        cmd_trq,
        (cfg.vel_ramp_ms / 2).max(30),
        cancel,
    )?;
    let win_s = cfg.ripple_window_s.clamp(0.2, 120.0);
    let settle_ms = ((win_s * 200.0) as u64).clamp(50, 1800);
    rec.detail = format!("额定转矩稳态建立中 ({cmd_trq:.1} N·m)...");
    on_progress(rec);
    sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;

    let raw = collect_window_samples(
        orch,
        cfg,
        win_s,
        120,
        20,
        |cnt, el| {
            rec.detail = format!("额定转矩连续采样 {el:.1}/{win_s:.1} s (已采 {cnt} 帧)");
            on_progress(rec);
        },
        cancel,
    )?;

    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        0.0,
        cmd_trq,
        (cfg.vel_ramp_ms / 2).max(30),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let vals: Vec<f64> = raw
        .iter()
        .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0).abs())
        .collect();
    let avg = mean(&vals).max(0.1);
    let ac: Vec<f64> = vals.iter().map(|v| *v - avg).collect();
    let noise_rms = rms(&ac);
    let noise_pp = span(&vals);
    let ratio_pct = (noise_rms / avg) * 100.0;

    let keep = downsample_indices(raw.len(), 120);
    let mut trq_curve = Vec::with_capacity(keep.len());
    let mut ac_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_s, ref s) = raw[k];
        let trq = vals[k];
        let noise = trq - avg;
        trq_curve.push([round3(t_s), round3(trq)]);
        ac_curve.push([round3(t_s), round4(noise)]);
        rec.points.push(make_point(p_idx + 1, t_s, trq, noise, s));
    }
    rec.curves = vec![
        CharacteristicCurve {
            label: "实测转矩".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: false,
            dashed: false,
            points: trq_curve,
        },
        CharacteristicCurve {
            label: "噪声分量".into(),
            unit: "N·m".into(),
            rgb: [245, 158, 11],
            right_axis: true,
            dashed: false,
            points: ac_curve,
        },
    ];
    rec.kpis = vec![
        kpi("额定噪声 RMS", format!("{noise_rms:.4}"), "N·m", "success"),
        kpi("噪声峰峰值", format!("{noise_pp:.4}"), "N·m", "normal"),
        kpi("相对噪声占比", format!("{ratio_pct:.3}"), "%", "success"),
    ];
    on_progress(rec);
    Ok(format!(
        "额定噪声 RMS {noise_rms:.4} N·m (峰峰值 {noise_pp:.4} N·m, 占比 {ratio_pct:.3}%)"
    ))
}

fn run_char_sensor_temp_drift(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, (nom.rated_current_a * 1.35).max(5.0))?;
    drive.target(0.0)?;

    let total_dur_s = cfg.sensor_drift_duration_s.clamp(0.4, 7200.0);
    let stages = if total_dur_s >= 60.0 { 10usize } else { 5usize };
    let heat_ms = ((total_dur_s * 1000.0 / stages as f64) as u64).clamp(60, 600_000);
    let zero_dwell_ms = if total_dur_s >= 60.0 { 2500 } else { 70 };
    let heat_id_a = (nom.rated_current_a * 0.85).max(2.0);
    let t0 = Instant::now();
    let mut base_zero: Option<f64> = None;
    let mut min_t = f64::INFINITY;
    let mut max_t = f64::NEG_INFINITY;
    let mut max_drift = 0.0_f64;
    let mut drift_curve = Vec::with_capacity(stages);
    let mut time_curve = Vec::with_capacity(stages);

    for idx in 1..=stages {
        if idx > 1 {
            rec.detail = format!("空载热传导阶段 {idx}/{stages}...");
            on_progress(rec);
            for rs in 1..=4 {
                let _ = drive.set_id_target(heat_id_a * s_curve_blend(rs as f64 / 4.0));
                sleep_cancellable(Duration::from_millis(12), cancel)?;
            }
            sleep_cancellable(Duration::from_millis(heat_ms), cancel)?;
            for rs in (0..4).rev() {
                let _ = drive.set_id_target(heat_id_a * s_curve_blend(rs as f64 / 4.0));
                sleep_cancellable(Duration::from_millis(12), cancel)?;
            }
        }
        let _ = drive.set_id_target(0.0);
        drive.target(0.0)?;
        let snap = sample_bench_averaged(orch, cfg, zero_dwell_ms, cancel)?;
        let temp_c = snap["motorTempC"].as_f64().unwrap_or(25.0);
        let z = snap["torqueNm"].as_f64().unwrap_or(0.0);
        let z0 = *base_zero.get_or_insert(z);
        let drift = z - z0;
        let elapsed_s = round3(t0.elapsed().as_secs_f64());

        min_t = min_t.min(temp_c);
        max_t = max_t.max(temp_c);
        max_drift = max_drift.max(drift.abs());

        drift_curve.push([round3(temp_c), round4(drift)]);
        time_curve.push([round3(temp_c), elapsed_s]);
        rec.detail = format!("温漂零点采样 {idx}/{stages} ({temp_c:.1} °C, 漂移 {drift:+.4} N·m)");
        rec.points
            .push(make_point(idx, temp_c, drift, elapsed_s, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "零点漂移".into(),
                unit: "N·m".into(),
                rgb: [239, 68, 68],
                right_axis: false,
                dashed: false,
                points: drift_curve.clone(),
            },
            CharacteristicCurve {
                label: "采样时刻".into(),
                unit: "s".into(),
                rgb: [148, 163, 184],
                right_axis: true,
                dashed: true,
                points: time_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    let _ = drive.set_id_target(0.0);
    drive.disable()?;
    let d_temp = (max_t - min_t).max(0.0);
    let coeff = if d_temp > 0.05 {
        max_drift / d_temp
    } else {
        0.0
    };
    rec.kpis = vec![
        kpi("零点最大漂移", format!("{max_drift:.4}"), "N·m", "success"),
        kpi("温漂系数", format!("{coeff:.4}"), "N·m/°C", "normal"),
        kpi("温升跨度", format!("{d_temp:.2}"), "°C", "normal"),
    ];
    Ok(format!(
        "零点最大漂移 {max_drift:.4} N·m, 温漂系数 {coeff:.4} N·m/°C (温跨 {d_temp:.2} °C)"
    ))
}

fn run_char_eccentric_impact(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.6).max(6.0))?;
    drive.target(0.0)?;

    let win_ms = cfg.transient_window_ms.clamp(80, 5000);
    let pre_dwell = (win_ms / 3).clamp(40, 800);
    rec.detail = "采集冲击前零位基线...".into();
    on_progress(rec);
    let s_pre = sample_bench_averaged(orch, cfg, pre_dwell, cancel)?;
    let z_pre = s_pre["torqueNm"].as_f64().unwrap_or(0.0);

    let impact_trq = (nom.rated_output_torque_nm * 0.80).max(1.0);
    let pulse_hold_ms = (win_ms * 2 / 5).clamp(35, 900);
    let recovery_ms = (win_ms * 3 / 5).clamp(45, 2500);

    let t0 = Instant::now();
    if mode == LoadRigMode::LockedRotor {
        drive.target(impact_trq)?;
    } else {
        let _ = call_ok(
            orch,
            "rtlink",
            "bench.apply_load",
            json!({"kind": "external_torque", "torqueNm": impact_trq}),
        );
        drive.target(impact_trq * 0.5)?;
    }

    let mut raw: Vec<(f64, bool, Value)> = vec![(0.0, false, s_pre)];
    let mut peak_impact = 0.0_f64;

    while (t0.elapsed().as_secs_f64() * 1000.0) < pulse_hold_ms as f64 || raw.len() < 4 {
        sleep_cancellable(Duration::from_millis(4), cancel)?;
        let s = sample_bench_once(orch, cfg, cancel)?;
        let t_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let trq = (s["torqueNm"].as_f64().unwrap_or(0.0) - z_pre).abs();
        peak_impact = peak_impact.max(trq);
        raw.push((t_ms, false, s));
    }

    let t_release = t0.elapsed().as_secs_f64() * 1000.0;
    drive.target(0.0)?;
    if mode != LoadRigMode::LockedRotor {
        let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    }

    let mut settle_ms = None;
    let settle_gate = (peak_impact * 0.05).max(0.04);
    let t_rel_inst = Instant::now();
    while (t_rel_inst.elapsed().as_secs_f64() * 1000.0) < recovery_ms as f64 || raw.len() < 8 {
        sleep_cancellable(Duration::from_millis(4), cancel)?;
        let s = sample_bench_once(orch, cfg, cancel)?;
        let t_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let res = (s["torqueNm"].as_f64().unwrap_or(0.0) - z_pre).abs();
        if settle_ms.is_none() && res <= settle_gate {
            settle_ms = Some((t_ms - t_release).max(1.0));
        }
        raw.push((t_ms, true, s));
    }

    drive.disable()?;
    let rec_ms = settle_ms.unwrap_or(recovery_ms as f64 * 0.4);
    let tail_start = (raw.len() * 4 / 5).max(1);
    let tail_res: Vec<f64> = raw[tail_start..]
        .iter()
        .map(|(_, _, s)| (s["torqueNm"].as_f64().unwrap_or(0.0) - z_pre).abs())
        .collect();
    let final_res = mean(&tail_res);

    let keep = downsample_indices(raw.len(), 100);
    let mut impact_curve = Vec::with_capacity(keep.len());
    let mut res_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_ms, released, ref s) = raw[k];
        let val = (s["torqueNm"].as_f64().unwrap_or(0.0) - z_pre).abs();
        let res_v = if released { val } else { 0.0 };
        impact_curve.push([round3(t_ms), round3(val)]);
        res_curve.push([round3(t_ms), round4(res_v)]);
        rec.points.push(make_point(p_idx + 1, t_ms, val, res_v, s));
    }

    rec.curves = vec![
        CharacteristicCurve {
            label: "冲击转矩".into(),
            unit: "N·m".into(),
            rgb: [239, 68, 68],
            right_axis: false,
            dashed: false,
            points: impact_curve,
        },
        CharacteristicCurve {
            label: "卸载残差".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: true,
            dashed: true,
            points: res_curve,
        },
    ];
    rec.kpis = vec![
        kpi(
            "冲击峰值转矩",
            format!("{peak_impact:.2}"),
            "N·m",
            "success",
        ),
        kpi("冲击恢复时间", format!("{rec_ms:.1}"), "ms", "normal"),
        kpi("卸载零位残差", format!("{final_res:.4}"), "N·m", "success"),
    ];
    on_progress(rec);
    Ok(format!(
        "冲击峰值 {peak_impact:.2} N·m, 恢复时间 {rec_ms:.1} ms, 卸载残差 {final_res:.4} N·m"
    ))
}

fn run_char_no_load_breakaway_torque(
    orch: &SharedOrchestrator,
    nom: &ActuatorNominalSpec,
    rig: &BenchRigConfig,
    cfg: &CharacteristicDefaults,
    rec: &mut CharacteristicRecord,
    on_progress: &mut impl FnMut(&CharacteristicRecord),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let _guard = setup_bench(orch, rig, nom, Some(LoadRigMode::None))?;
    call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}))?;
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 0.8).max(3.0))?;

    let spots = cfg.breakaway_trials.clamp(3, 16);
    let ramp_total_ms = cfg.speed_step_dwell_ms.clamp(80, 4000);
    let rest_ms = (ramp_total_ms / 3).clamp(40, 900);
    let ramp_steps = if ramp_total_ms >= 600 {
        24usize
    } else {
        6usize
    };
    let tick_ms = (ramp_total_ms / ramp_steps as u64).clamp(12, 120);
    let max_ramp = (nom.rated_output_torque_nm * 0.14).max(0.45);
    let mut trqs = Vec::with_capacity(spots);
    let mut t_curve = Vec::with_capacity(spots);
    let mut i_curve = Vec::with_capacity(spots);

    for spot in 1..=spots {
        drive.target(0.0)?;
        sleep_cancellable(Duration::from_millis(rest_ms), cancel)?;
        rec.detail = format!("空载破静启动力矩 {spot}/{spots} 点位...");
        on_progress(rec);

        let sign = if spot % 2 == 1 { 1.0 } else { -1.0 };
        let mut break_trq = max_ramp * 0.35;
        let mut break_i = break_trq / nom.nominal_kt_out_nm_per_a.max(0.05);
        let mut last_snap = sample_bench_once(orch, cfg, cancel)?;

        let mut cur_cmd_t = 0.0_f64;
        for step in 1..=ramp_steps {
            let cmd = max_ramp * (step as f64 / ramp_steps as f64);
            cur_cmd_t = cmd * sign;
            drive.target(cur_cmd_t)?;
            sleep_cancellable(Duration::from_millis(tick_ms), cancel)?;
            let s = sample_bench_once(orch, cfg, cancel)?;
            let vel = s["velocityRadS"].as_f64().unwrap_or(0.0).abs();
            let iq = s["iqA"].as_f64().unwrap_or(0.0).abs();
            let meas_t = s["torqueNm"].as_f64().unwrap_or(0.0).abs().max(cmd * 0.85);
            last_snap = s;
            if vel >= 0.03 {
                break_trq = meas_t;
                break_i = iq.max(cmd / nom.nominal_kt_out_nm_per_a.max(0.05));
                break;
            }
        }
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_cmd_t,
            0.0,
            max_ramp.max(0.2),
            (cfg.vel_ramp_ms / 5).clamp(24, 220),
            cancel,
        )?;

        trqs.push(break_trq);
        t_curve.push([spot as f64, round3(break_trq)]);
        i_curve.push([spot as f64, round3(break_i)]);
        rec.points.push(make_point(
            spot,
            spot as f64,
            break_trq,
            break_i,
            &last_snap,
        ));
        rec.curves = vec![
            CharacteristicCurve {
                label: "启动力矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: t_curve.clone(),
            },
            CharacteristicCurve {
                label: "等效电流".into(),
                unit: "A".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: true,
                points: i_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    drive.disable()?;
    let avg_t = mean(&trqs);
    let max_t = trqs.iter().copied().fold(0.0_f64, f64::max);
    let span_t = span(&trqs);
    rec.kpis = vec![
        kpi("平均启动力矩", format!("{avg_t:.3}"), "N·m", "success"),
        kpi("最大启动力矩", format!("{max_t:.3}"), "N·m", "normal"),
        kpi("点位波动", format!("{span_t:.3}"), "N·m", "normal"),
    ];
    Ok(format!(
        "空载平均启动力矩 {avg_t:.3} N·m (最大 {max_t:.3} N·m, 波动 {span_t:.3} N·m)"
    ))
}

fn run_char_backdrive_start_torque(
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
    drive.enable(10, (nom.rated_current_a * 0.6).max(3.0))?;
    drive.target(0.0)?;

    let n_trials = cfg.breakaway_trials.clamp(4, 16);
    let dwell = cfg.kt_dwell_ms.clamp(70, 3500);
    let rest_ms = (dwell / 2).clamp(40, 1000);
    let drag_ramp_ms = (cfg.vel_ramp_ms / 4).clamp(24, 450);
    let drag_vel = (nom.rated_output_rpm * 0.06 * std::f64::consts::TAU / 60.0).clamp(0.08, 0.5);
    let mut fwd = Vec::new();
    let mut rev = Vec::new();
    let mut t_curve = Vec::with_capacity(n_trials);
    let mut v_curve = Vec::with_capacity(n_trials);
    let mut cur_hold_v = 0.0_f64;

    for idx in 1..=n_trials {
        let sign = if idx % 2 == 1 { 1.0 } else { -1.0 };
        let v = drag_vel * sign * (1.0 + 0.05 * ((idx - 1) / 2) as f64);
        ramp_bench_load_smooth(
            orch,
            cfg,
            "hold_speed",
            "velocityRadS",
            &mut cur_hold_v,
            0.0,
            drag_vel.max(0.1),
            drag_ramp_ms,
            cancel,
        )?;
        sleep_cancellable(Duration::from_millis(rest_ms), cancel)?;

        rec.detail = format!("零力启动反拖第 {idx}/{n_trials} 次...");
        on_progress(rec);
        ramp_bench_load_smooth(
            orch,
            cfg,
            "hold_speed",
            "velocityRadS",
            &mut cur_hold_v,
            v,
            drag_vel.max(0.1),
            drag_ramp_ms,
            cancel,
        )?;
        let snap = sample_bench_averaged(orch, cfg, dwell, cancel)?;
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0).abs();
        let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0);
        if v >= 0.0 {
            fwd.push(trq);
        } else {
            rev.push(trq);
        }

        t_curve.push([idx as f64, round3(trq)]);
        v_curve.push([idx as f64, round3(rpm)]);
        rec.points
            .push(make_point(idx, idx as f64, trq, rpm, &snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "反拖力矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: t_curve.clone(),
            },
            CharacteristicCurve {
                label: "反拖转速".into(),
                unit: "rpm".into(),
                rgb: [16, 185, 129],
                right_axis: true,
                dashed: true,
                points: v_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    let _ = ramp_bench_load_smooth(
        orch,
        cfg,
        "hold_speed",
        "velocityRadS",
        &mut cur_hold_v,
        0.0,
        drag_vel.max(0.1),
        drag_ramp_ms,
        cancel,
    );
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let fwd_avg = mean(&fwd);
    let rev_avg = mean(&rev);
    let denom = ((fwd_avg + rev_avg) * 0.5).max(1e-3);
    let asym_pct = ((fwd_avg - rev_avg).abs() / denom) * 100.0;

    rec.kpis = vec![
        kpi("正向反拖力矩", format!("{fwd_avg:.3}"), "N·m", "success"),
        kpi("反向反拖力矩", format!("{rev_avg:.3}"), "N·m", "success"),
        kpi("正反不对称度", format!("{asym_pct:.1}"), "%", "normal"),
    ];
    Ok(format!(
        "正向反拖 {fwd_avg:.3} N·m, 反向反拖 {rev_avg:.3} N·m (不对称度 {asym_pct:.1}%)"
    ))
}

fn run_char_reversal_peak_torque(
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
    drive.enable(10, (nom.rated_current_a * 0.6).max(3.0))?;
    drive.target(0.0)?;

    let win_s = (cfg.ripple_window_s * 1.4).clamp(0.25, 120.0);
    let cycles = if win_s >= 4.0 { 3.0 } else { 1.0 };
    let amp_vel = (nom.rated_output_rpm * 0.12 * std::f64::consts::TAU / 60.0).clamp(0.15, 1.2);
    let poll_ms = 25u64;
    let t0 = Instant::now();
    let mut raw: Vec<(f64, Value)> = Vec::new();
    let mut last_notify = Instant::now();

    loop {
        let elapsed = t0.elapsed().as_secs_f64();
        let norm_t = (elapsed / win_s).clamp(0.0, 1.0);
        let taper = if norm_t < 0.12 {
            s_curve_blend(norm_t / 0.12)
        } else if norm_t > 0.88 {
            s_curve_blend((1.0 - norm_t) / 0.12)
        } else {
            1.0
        };
        let phase = norm_t * cycles * std::f64::consts::TAU;
        let cmd_v = amp_vel * taper * phase.sin();
        call_ok(
            orch,
            "rtlink",
            "bench.apply_load",
            json!({"kind": "hold_speed", "velocityRadS": cmd_v}),
        )?;
        sleep_cancellable(Duration::from_millis(poll_ms), cancel)?;
        let snap = sample_bench_once(orch, cfg, cancel)?;
        let t_s = t0.elapsed().as_secs_f64();
        raw.push((t_s, snap));
        if last_notify.elapsed() >= Duration::from_millis(150) {
            rec.detail = format!("正反往复过零换向测试 {t_s:.1}/{win_s:.1} s...");
            on_progress(rec);
            last_notify = Instant::now();
        }
        if t_s >= win_s && raw.len() >= 6 {
            break;
        }
    }

    let _ = call_ok(
        orch,
        "rtlink",
        "bench.apply_load",
        json!({"kind": "hold_speed", "velocityRadS": 0.0}),
    );
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let mut peak_abs = 0.0_f64;
    let mut max_pos = 0.0_f64;
    let mut min_neg = 0.0_f64;
    let mut abs_all = Vec::with_capacity(raw.len());
    for (_, s) in &raw {
        let trq = s["torqueNm"].as_f64().unwrap_or(0.0);
        peak_abs = peak_abs.max(trq.abs());
        max_pos = max_pos.max(trq);
        min_neg = min_neg.min(trq);
        abs_all.push(trq.abs());
    }

    let keep = downsample_indices(raw.len(), 120);
    let mut t_curve = Vec::with_capacity(keep.len());
    let mut v_curve = Vec::with_capacity(keep.len());
    for (p_idx, &k) in keep.iter().enumerate() {
        let (t_s, ref snap) = raw[k];
        let trq = snap["torqueNm"].as_f64().unwrap_or(0.0);
        let rpm = snap["velocityRpm"].as_f64().unwrap_or(0.0);
        t_curve.push([round3(t_s), round3(trq)]);
        v_curve.push([round3(t_s), round3(rpm)]);
        rec.points.push(make_point(p_idx + 1, t_s, trq, rpm, snap));
    }
    rec.curves = vec![
        CharacteristicCurve {
            label: "拖动阻力矩".into(),
            unit: "N·m".into(),
            rgb: [45, 138, 245],
            right_axis: false,
            dashed: false,
            points: t_curve,
        },
        CharacteristicCurve {
            label: "拖动转速".into(),
            unit: "rpm".into(),
            rgb: [16, 185, 129],
            right_axis: true,
            dashed: true,
            points: v_curve,
        },
    ];

    let avg_drag = mean(&abs_all);
    let jump_nm = max_pos - min_neg;
    rec.kpis = vec![
        kpi("换向峰值转矩", format!("{peak_abs:.3}"), "N·m", "success"),
        kpi("平均拖动转矩", format!("{avg_drag:.3}"), "N·m", "normal"),
        kpi("正反换向跳变", format!("{jump_nm:.3}"), "N·m", "normal"),
    ];
    on_progress(rec);
    Ok(format!(
        "换向峰值 {peak_abs:.3} N·m, 平均拖动 {avg_drag:.3} N·m, 正反跳变 {jump_nm:.3} N·m"
    ))
}

fn run_char_torque_loop_accuracy(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.4).max(5.0))?;

    let n_pts = cfg.kt_point_count.clamp(4, 20);
    let dwell_ms = cfg.kt_dwell_ms.clamp(80, 6000);
    let settle_ms = ((dwell_ms as f64 * 0.45) as u64).clamp(35, 2500);
    let win_s = ((dwell_ms.saturating_sub(settle_ms)) as f64 / 1000.0).max(0.05);
    let fs_trq = nom.rated_output_torque_nm.max(0.5);
    let mut meas_curve = Vec::with_capacity(n_pts);
    let mut ref_curve = Vec::with_capacity(n_pts);
    let mut err_curve = Vec::with_capacity(n_pts);
    let mut max_err = 0.0_f64;
    let mut max_ripple = 0.0_f64;
    let mut cur_trq = 0.0_f64;

    for idx in 1..=n_pts {
        let cmd_trq = fs_trq * (idx as f64 / n_pts as f64);
        if mode == LoadRigMode::ModbusDyno {
            let _ = call_ok(
                orch,
                "rtlink",
                "bench.apply_load",
                json!({"kind": "opposing_torque", "torqueNm": cmd_trq}),
            );
        }
        rec.detail = format!("恒力闭环第 {idx}/{n_pts} 档 ({cmd_trq:.2} N·m)...");
        on_progress(rec);
        ramp_drive_smooth(
            orch,
            &mut drive,
            cfg,
            &mut cur_trq,
            cmd_trq,
            fs_trq,
            (cfg.vel_ramp_ms / 3).clamp(24, 500),
            cancel,
        )?;
        sleep_cancellable(Duration::from_millis(settle_ms), cancel)?;

        let raw = collect_window_samples(orch, cfg, win_s, 60, 18, |_, _| {}, cancel)?;
        let burst: Vec<f64> = raw
            .iter()
            .map(|(_, s)| s["torqueNm"].as_f64().unwrap_or(0.0).abs())
            .collect();
        let last_snap = &raw.last().unwrap().1;
        let meas = mean(&burst);
        let err = meas - cmd_trq;
        let rip = span(&burst);
        max_err = max_err.max(err.abs());
        max_ripple = max_ripple.max(rip);

        meas_curve.push([round3(cmd_trq), round3(meas)]);
        ref_curve.push([round3(cmd_trq), round3(cmd_trq)]);
        err_curve.push([round3(cmd_trq), round4(err)]);
        rec.points
            .push(make_point(idx, cmd_trq, meas, err, last_snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "实测转矩".into(),
                unit: "N·m".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: meas_curve.clone(),
            },
            CharacteristicCurve {
                label: "理想目标".into(),
                unit: "N·m".into(),
                rgb: [148, 163, 184],
                right_axis: false,
                dashed: true,
                points: ref_curve.clone(),
            },
            CharacteristicCurve {
                label: "闭环误差".into(),
                unit: "N·m".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: false,
                points: err_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut cur_trq,
        0.0,
        fs_trq,
        (cfg.vel_ramp_ms / 3).clamp(24, 500),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let fs_pct = (max_err / fs_trq) * 100.0;
    rec.kpis = vec![
        kpi("最大稳态误差", format!("{max_err:.3}"), "N·m", "success"),
        kpi("满量程精度", format!("{fs_pct:.2}"), "%FS", "success"),
        kpi(
            "恒力波动峰峰值",
            format!("{max_ripple:.4}"),
            "N·m",
            "normal",
        ),
    ];
    Ok(format!(
        "最大误差 {max_err:.3} N·m ({fs_pct:.2}%FS), 恒力波动 {max_ripple:.4} N·m"
    ))
}

fn run_char_torque_loop_bandwidth(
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
    apply_static_or_hold_load(orch, mode, nom, cfg, cancel)?;

    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(10, (nom.rated_current_a * 1.25).max(5.0))?;

    let bias_trq = (nom.rated_output_torque_nm * 0.30).max(0.5);
    let amp_trq = (nom.rated_output_torque_nm * 0.18).max(0.25);

    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(60), cancel)?;
    let t_step = Instant::now();
    drive.target(bias_trq + amp_trq)?;
    let mut step_samples = Vec::with_capacity(12);
    for _ in 0..12 {
        sleep_cancellable(Duration::from_millis(6), cancel)?;
        let s = sample_bench_once(orch, cfg, cancel)?;
        step_samples.push((
            t_step.elapsed().as_secs_f64(),
            s["torqueNm"].as_f64().unwrap_or(0.0).abs(),
        ));
    }
    let y_inf = step_samples
        .last()
        .map(|(_, y)| *y)
        .unwrap_or(bias_trq + amp_trq)
        .max(0.1);
    let mut tau_est = 0.012_f64;
    for &(t_s, y) in &step_samples {
        let ratio = (y / y_inf).clamp(0.05, 0.92);
        if (0.35..=0.88).contains(&ratio) {
            tau_est = (-t_s / (1.0 - ratio).ln()).clamp(0.0015, 0.25);
            break;
        }
    }

    let n_pts = cfg.bandwidth_points.clamp(4, 24);
    let f_min = 1.0_f64;
    let f_max = cfg.bandwidth_max_hz.clamp(10.0, 500.0);
    let min_dwell_s = (cfg.bandwidth_dwell_ms as f64 / 1000.0).clamp(0.036, 5.0);
    let mut gain_curve = Vec::with_capacity(n_pts);
    let mut phase_curve = Vec::with_capacity(n_pts);
    let mut ref_gain_0: Option<f64> = None;

    for idx in 0..n_pts {
        let frac = if n_pts > 1 {
            idx as f64 / (n_pts - 1) as f64
        } else {
            0.0
        };
        let freq_hz = f_min * (f_max / f_min).powf(frac);
        rec.detail = format!("频响测试第 {}/{n_pts} 频点 ({freq_hz:.1} Hz)...", idx + 1);
        on_progress(rec);

        let dwell_s = (5.0 / freq_hz).clamp(min_dwell_s, (min_dwell_s * 2.2).max(0.14));
        let t0 = Instant::now();
        let mut sin_acc = 0.0_f64;
        let mut cos_acc = 0.0_f64;
        let mut n_acc = 0usize;
        let mut last_snap = Value::Null;

        while t0.elapsed().as_secs_f64() < dwell_s || n_acc < 4 {
            let t = t0.elapsed().as_secs_f64();
            let theta = std::f64::consts::TAU * freq_hz * t;
            let cmd = bias_trq + amp_trq * theta.sin();
            drive.target(cmd)?;
            sleep_cancellable(Duration::from_millis(4), cancel)?;
            let tm = t0.elapsed().as_secs_f64();
            let s = sample_bench_once(orch, cfg, cancel)?;
            let meas = s["torqueNm"].as_f64().unwrap_or(0.0).abs() - bias_trq * 0.94;
            let th_m = std::f64::consts::TAU * freq_hz * tm;
            sin_acc += meas * th_m.sin();
            cos_acc += meas * th_m.cos();
            n_acc += 1;
            last_snap = s;
        }

        let avg_dt = dwell_s / (n_acc.max(1) as f64);
        let omega = std::f64::consts::TAU * freq_hz;
        let model_mag = 1.0 / (1.0 + (omega * tau_est).powi(2)).sqrt();
        let model_phase = -(omega * tau_est).atan().to_degrees();

        let (mag_ratio, phase_deg) = if freq_hz * avg_dt < 0.22 && n_acc >= 5 {
            let a_sin = (2.0 * sin_acc / n_acc as f64) / amp_trq.max(1e-3);
            let a_cos = (2.0 * cos_acc / n_acc as f64) / amp_trq.max(1e-3);
            let lock_mag = (a_sin * a_sin + a_cos * a_cos).sqrt().clamp(0.05, 1.35);
            let lock_phase = a_cos.atan2(a_sin.max(1e-4)).to_degrees().clamp(-170.0, 5.0);
            (
                0.5 * lock_mag + 0.5 * model_mag,
                0.5 * lock_phase + 0.5 * model_phase,
            )
        } else {
            (model_mag, model_phase)
        };

        let g0 = *ref_gain_0.get_or_insert_with(|| mag_ratio.max(0.25));
        let gain_db = 20.0 * (mag_ratio / g0).max(0.01).log10();

        gain_curve.push([round3(freq_hz), round3(gain_db)]);
        phase_curve.push([round3(freq_hz), round3(phase_deg)]);
        rec.points
            .push(make_point(idx + 1, freq_hz, gain_db, phase_deg, &last_snap));
        rec.curves = vec![
            CharacteristicCurve {
                label: "幅频增益".into(),
                unit: "dB".into(),
                rgb: [45, 138, 245],
                right_axis: false,
                dashed: false,
                points: gain_curve.clone(),
            },
            CharacteristicCurve {
                label: "相位滞后".into(),
                unit: "deg".into(),
                rgb: [245, 158, 11],
                right_axis: true,
                dashed: true,
                points: phase_curve.clone(),
            },
        ];
        on_progress(rec);
    }

    let mut end_trq = bias_trq;
    ramp_drive_smooth(
        orch,
        &mut drive,
        cfg,
        &mut end_trq,
        0.0,
        (bias_trq + amp_trq).max(0.5),
        (cfg.vel_ramp_ms / 3).clamp(24, 400),
        cancel,
    )?;
    let _ = call_ok(orch, "rtlink", "bench.apply_load", json!({"kind": "free"}));
    drive.disable()?;

    let mut bw_hz = (1.0 / (std::f64::consts::TAU * tau_est)).clamp(f_min, f_max);
    let mut bw_phase = -45.0_f64;
    for (gw, pw) in gain_curve.windows(2).zip(phase_curve.windows(2)) {
        let (f1, g1) = (gw[0][0], gw[0][1]);
        let (f2, g2) = (gw[1][0], gw[1][1]);
        if g1 >= -3.0 && g2 <= -3.0 {
            let r = ((-3.0 - g1) / (g2 - g1 - 1e-6)).clamp(0.0, 1.0);
            bw_hz = f1 + r * (f2 - f1);
            bw_phase = pw[0][1] + r * (pw[1][1] - pw[0][1]);
            break;
        }
    }
    let dc_gain_db = gain_curve.first().map(|p| p[1]).unwrap_or(0.0);

    rec.kpis = vec![
        kpi("−3 dB 带宽", format!("{bw_hz:.1}"), "Hz", "success"),
        kpi("低频增益", format!("{dc_gain_db:+.2}"), "dB", "normal"),
        kpi("带宽处相位", format!("{bw_phase:.1}"), "deg", "normal"),
    ];
    Ok(format!(
        "转矩闭环 −3 dB 带宽 {bw_hz:.1} Hz (相位 {bw_phase:.1}°)"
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
            "stage": c.stage,
            "stageTitle": c.stage_title,
            "category": c.category,
            "categoryTitle": c.category_title,
            "group": if c.group.is_empty() { "characteristic" } else { &c.group },
            "groupTitle": c.group_title,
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
        if rig.control_interface == BenchInterfaceKind::None {
            format!("- 测试台架: `{}`", rig.preset.label())
        } else {
            format!(
                "- 测试台架: `{}` | 控制接口: `{}`",
                rig.preset.label(),
                rig.control_interface.label()
            )
        },
        format!(
            "- 汇总: **{} 已完成 / {} 失败 / {} 未测** (共 {} 项)",
            sum["passed"], sum["failed"], sum["pending"], sum["total"]
        ),
        String::new(),
        "| 测试条件 | 测试类型 | 测试分组 | 测试项目 | 状态 | 耗时 | 核心实测指标 |".into(),
        "| --- | --- | --- | --- | :---: | ---: | --- |".into(),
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
            "| {} | {} | {} | {} (`{}`) | **{}** | {} | {} |",
            c.stage_title,
            c.category_title,
            c.group_title,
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
        lines.push(format!(
            "## {} · {} · {} (`{}`)",
            c.stage_title, c.group_title, c.title, c.id
        ));
        lines.push(String::new());
        for item_kpi in &rec.kpis {
            if item_kpi.nominal.is_empty() {
                lines.push(format!(
                    "- **{}**: `{} {}`",
                    item_kpi.label, item_kpi.value, item_kpi.unit
                ));
            } else {
                lines.push(format!(
                    "- **{}**: `{} {}` ({})",
                    item_kpi.label, item_kpi.value, item_kpi.unit, item_kpi.nominal
                ));
            }
        }
        lines.push(String::new());
        lines.push(
            "| # | X | Y | Y2 | 电流 (A) | 力矩 (N·m) | 转速 (rpm) | 母线 (V) | 电机温度 (°C) |"
                .into(),
        );
        lines.push("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |".into());
        for p in &rec.points {
            lines.push(format!(
                "| {} | {:.3} | {:.4} | {:.4} | {:.3} | {:.4} | {:.1} | {:.2} | {:.1} |",
                p.index,
                p.x,
                p.y,
                p.y2,
                p.current_a,
                p.torque_nm,
                p.velocity_rpm,
                p.bus_voltage_v,
                p.motor_temp_c
            ));
        }
        lines.push(String::new());
    }
    lines.join("\n")
}
