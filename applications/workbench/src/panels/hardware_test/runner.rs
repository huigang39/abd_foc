use super::spec::{SuiteDefaults, TestCaseSpec, TestSuiteSpec};
use rtstudio_ui::cli_client::SharedOrchestrator;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    Pending,
    Running,
    WaitingJudge,
    Pass,
    Fail,
    Skip,
}

impl CaseStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "待测",
            Self::Running => "测试中",
            Self::WaitingJudge => "待判定",
            Self::Pass => "通过",
            Self::Fail => "失败",
            Self::Skip => "跳过",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Running => "RUNNING",
            Self::WaitingJudge => "WAITING",
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Skip => "SKIP",
        }
    }

    pub fn tone(self) -> &'static str {
        match self {
            Self::Pass => "success",
            Self::Fail => "danger",
            Self::Running => "info",
            Self::WaitingJudge => "warning",
            Self::Skip | Self::Pending => "neutral",
        }
    }
}

pub const COMM_TRANSPORTS: &[(&str, &str)] = &[
    ("jlink", "J-Link"),
    ("ethercat", "EtherCAT"),
    ("canfd", "CAN-FD"),
];

pub fn transport_label(id: &str) -> &str {
    COMM_TRANSPORTS
        .iter()
        .find(|&&(k, _)| k == id)
        .map(|&(_, lbl)| lbl)
        .unwrap_or(id)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportResult {
    pub status: CaseStatus,
    pub seconds: f64,
    pub detail: String,
    #[serde(default)]
    pub metrics: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseLogEntry {
    pub timestamp: String,
    pub status: CaseStatus,
    pub seconds: f64,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<String>,
}

pub fn now_hms() -> String {
    thread_local! {
        static CLOCK_DB: Option<rusqlite::Connection> = rusqlite::Connection::open_in_memory().ok();
    }
    CLOCK_DB.with(|conn| {
        conn.as_ref()
            .and_then(|db| {
                db.query_row(
                    "SELECT strftime('%H:%M:%S', 'now', 'localtime')",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .ok()
            })
            .unwrap_or_else(|| {
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
                    % 86_400;
                format!(
                    "{:02}:{:02}:{:02}",
                    secs / 3600,
                    (secs % 3600) / 60,
                    secs % 60
                )
            })
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseRecord {
    pub status: CaseStatus,
    pub seconds: f64,
    pub detail: String,
    pub note: String,
    pub overridden: bool,
    pub auto_verdict: Option<CaseStatus>,
    #[serde(default)]
    pub metrics: Value,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transport_results: BTreeMap<String, TransportResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<CaseLogEntry>,
}

impl CaseRecord {
    pub fn push_log(
        &mut self,
        status: CaseStatus,
        seconds: f64,
        detail: impl Into<String>,
        transport: Option<String>,
    ) {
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
                transport,
            },
        );
        if self.history.len() > 30 {
            self.history.truncate(30);
        }
    }
}

impl Default for CaseRecord {
    fn default() -> Self {
        Self {
            status: CaseStatus::Pending,
            seconds: 0.0,
            detail: String::new(),
            note: String::new(),
            overridden: false,
            auto_verdict: None,
            metrics: Value::Null,
            transport_results: BTreeMap::new(),
            history: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PowerCycleStage {
    pub key: String,
    pub original_val: f64,
    pub target_val: f64,
    pub device_sn: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AutoOutcome {
    pub passed: bool,
    pub seconds: f64,
    pub detail: String,
    pub metrics: Value,
}

struct DisableGuard {
    orch: SharedOrchestrator,
}

impl Drop for DisableGuard {
    fn drop(&mut self) {
        let _ = self
            .orch
            .call("rtlink", "waveform.toggle", json!({"running": false}));
        let _ = self.orch.call(
            "rtlink",
            "control.write",
            json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
        );
        let _ = self.orch.call("rtlink", "conn.disable", json!({}));
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            if let Ok(st) = self.orch.call("rtlink", "state.fast", json!({}))
                && st["enabled"] != true
            {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
}

struct ScopeRestoreGuard {
    orch: SharedOrchestrator,
    was_paused: bool,
    trig_mode: String,
    trig_channel: String,
    trig_level: f64,
    trig_edge: String,
}

impl Drop for ScopeRestoreGuard {
    fn drop(&mut self) {
        let _ = self.orch.call(
            "rtscope",
            "scope.action",
            json!({"action": "set_trigger_mode", "mode": self.trig_mode}),
        );
        if !self.trig_channel.is_empty() {
            let _ = self.orch.call(
                "rtscope",
                "scope.action",
                json!({"action": "set_trigger_channel", "channel": self.trig_channel}),
            );
        }
        let _ = self.orch.call(
            "rtscope",
            "scope.action",
            json!({"action": "set_trigger_level", "level": self.trig_level}),
        );
        let _ = self.orch.call(
            "rtscope",
            "scope.action",
            json!({"action": "set_trigger_edge", "edge": self.trig_edge}),
        );
        if self.was_paused
            && let Ok(diag) = self.orch.call("rtscope", "scope.diagnostics", json!({}))
            && diag["paused"] != true
        {
            let _ = self
                .orch
                .call("rtscope", "scope.action", json!({"action": "toggle_pause"}));
        }
    }
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("测试已被用户中止".into())
    } else {
        Ok(())
    }
}

fn sleep_cancellable(duration: Duration, cancel: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let remain = deadline.saturating_duration_since(Instant::now());
        thread::sleep(remain.min(Duration::from_millis(25)));
    }
    Ok(())
}

fn rpc_ok(
    orch: &SharedOrchestrator,
    service: &str,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let data = orch.call(service, method, params)?;
    if data["ok"] == false || matches!(data["notice"]["tone"].as_str(), Some("danger" | "error")) {
        let reason = data["notice"]["detail"]
            .as_str()
            .or_else(|| data["notice"]["title"].as_str())
            .or_else(|| data["message"].as_str())
            .unwrap_or("操作失败");
        return Err(reason.to_owned());
    }
    Ok(data)
}

fn call_sdo_retry(
    orch: &SharedOrchestrator,
    method: &str,
    params: Value,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        check_cancelled(cancel)?;
        match rpc_ok(orch, "rtlink", method, params.clone()) {
            Ok(v) => return Ok(v),
            Err(err)
                if (err.contains("正在读写") || err.contains("超时"))
                    && Instant::now() < deadline =>
            {
                sleep_cancellable(Duration::from_millis(50), cancel)?;
            }
            Err(err) => return Err(err),
        }
    }
}

fn ensure_connected(orch: &SharedOrchestrator) -> Result<Value, String> {
    let fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    if fast["connected"] != true {
        return Err("尚未连接关节设备, 请先在顶部连接设备".into());
    }
    Ok(fast)
}

fn ensure_disabled(orch: &SharedOrchestrator, cancel: &AtomicBool) -> Result<(), String> {
    let _ = orch.call("rtlink", "waveform.toggle", json!({"running": false}));
    let _ = orch.call("rtlink", "conn.disable", json!({}));
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        if fast["enabled"] != true {
            return Ok(());
        }
        sleep_cancellable(Duration::from_millis(40), cancel)?;
    }
    Err("等待驱动进入失能状态超时".into())
}

fn ensure_enabled(orch: &SharedOrchestrator, cancel: &AtomicBool) -> Result<(), String> {
    let fast = ensure_connected(orch)?;
    if fast["enabled"] == true {
        return Ok(());
    }
    rpc_ok(orch, "rtlink", "conn.toggle_enable", json!({}))?;
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let st = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        if st["enabled"] == true {
            return Ok(());
        }
        let faults = st["txpdoValues"]["fault_bits"].as_f64().unwrap_or(0.0) as u64;
        if faults != 0 {
            return Err(format!("使能期间触发故障: fault_bits=0x{faults:08X}"));
        }
        sleep_cancellable(Duration::from_millis(40), cancel)?;
    }
    Err("驱动未在规定时间内进入使能状态".into())
}

fn sample_telemetry(
    orch: &SharedOrchestrator,
    duration: Duration,
    min_samples: usize,
    cancel: &AtomicBool,
) -> Result<Vec<BTreeMap<String, f64>>, String> {
    let mut samples = Vec::new();
    let started = Instant::now();
    let deadline = started + duration;
    let hard_deadline = started + duration.max(Duration::from_secs(2));
    while Instant::now() < deadline
        || (samples.len() < min_samples && Instant::now() < hard_deadline)
    {
        check_cancelled(cancel)?;
        let st = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        if st["connected"] != true {
            return Err("采样期间设备已断开连接".into());
        }
        if let Some(obj) = st["txpdoValues"].as_object() {
            let mut frame = BTreeMap::new();
            for (k, v) in obj {
                if let Some(num) = v.as_f64()
                    && num.is_finite()
                {
                    frame.insert(k.clone(), num);
                }
            }
            if !frame.is_empty() {
                samples.push(frame);
            }
        }
        sleep_cancellable(Duration::from_millis(35), cancel)?;
    }
    Ok(samples)
}

fn rms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let sum: f64 = values.iter().map(|v| v * v).sum();
    (sum / values.len() as f64).sqrt()
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

fn span(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - values.iter().copied().fold(f64::INFINITY, f64::min)
}

pub fn run_auto_case(
    orch: &SharedOrchestrator,
    case_id: &str,
    defaults: &SuiteDefaults,
    cancel: &AtomicBool,
) -> AutoOutcome {
    let started = Instant::now();
    let res = match case_id {
        "board_power_thermal" => run_board_power_thermal(orch, defaults, cancel),
        "sensor_static" => run_sensor_static(orch, defaults, cancel),
        "torque_sensor_static" => run_torque_sensor_static(orch, defaults, cancel),
        "comm_pdo_test" => run_comm_pdo_test(orch, defaults, cancel),
        "comm_sdo_test" => run_comm_sdo_test(orch, defaults, cancel),
        "ctrl_mode_pp" => run_position_mode(orch, defaults, "ctrl_mode_pp", 1, "PP", cancel),
        "ctrl_mode_pv" => run_velocity_mode(orch, defaults, 3, "PV", cancel),
        "ctrl_mode_pt" => run_torque_mode(orch, defaults, "ctrl_mode_pt", 4, "PT", cancel),
        "ctrl_mode_csp" => run_position_mode(orch, defaults, "ctrl_mode_csp", 8, "CSP", cancel),
        "ctrl_mode_csv" => run_csv_mode(orch, defaults, cancel),
        "ctrl_mode_cst" => run_torque_mode(orch, defaults, "ctrl_mode_cst", 10, "CST", cancel),
        "ctrl_mode_pd" => run_position_mode(orch, defaults, "ctrl_mode_pd", -128, "PD", cancel),
        "safety_state_guard" => run_safety_state_guard(orch, defaults, cancel),
        "sdo_flash_reboot" => run_sdo_flash_reboot(orch, defaults, cancel),
        "scope_live_stream" => run_scope_live_stream(orch, defaults, cancel),
        other => Err(format!("未知自动测试项: {other}")),
    };
    let seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    match res {
        Ok((detail, metrics)) => AutoOutcome {
            passed: true,
            seconds,
            detail,
            metrics,
        },
        Err(err) => AutoOutcome {
            passed: false,
            seconds,
            detail: err,
            metrics: Value::Null,
        },
    }
}

pub fn run_comm_case_for_transport(
    orch: &SharedOrchestrator,
    case_id: &str,
    transport: &str,
    defaults: &SuiteDefaults,
    cancel: &AtomicBool,
) -> AutoOutcome {
    let started = Instant::now();
    let res = ensure_transport_connected(orch, transport, cancel).and_then(|_| match case_id {
        "comm_pdo_test" => run_comm_pdo_test(orch, defaults, cancel),
        "comm_sdo_test" => run_comm_sdo_test(orch, defaults, cancel),
        other => Err(format!("不支持按通信方式运行的测试项: {other}")),
    });
    let seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    match res {
        Ok((detail, metrics)) => AutoOutcome {
            passed: true,
            seconds,
            detail,
            metrics,
        },
        Err(err) => AutoOutcome {
            passed: false,
            seconds,
            detail: err,
            metrics: json!({"transport": transport}),
        },
    }
}

fn ensure_transport_connected(
    orch: &SharedOrchestrator,
    target_transport: &str,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    check_cancelled(cancel)?;
    let fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    let cur_transport = fast["transport"].as_str().unwrap_or("");
    let connected = fast["connected"] == true;
    if connected && cur_transport == target_transport {
        return Ok(fast);
    }
    if connected {
        ensure_disabled(orch, cancel)?;
        rpc_ok(orch, "rtlink", "conn.disconnect", json!({}))?;
        sleep_cancellable(Duration::from_millis(120), cancel)?;
    }
    if cur_transport != target_transport {
        rpc_ok(
            orch,
            "rtlink",
            "conn.set",
            json!({"transport": target_transport}),
        )?;
        sleep_cancellable(Duration::from_millis(80), cancel)?;
    }
    let conn = orch.call("rtlink", "conn.connect", json!({}))?;
    if conn["connected"] != true {
        let label = transport_label(target_transport);
        let reason = conn["notice"]["detail"]
            .as_str()
            .or_else(|| conn["notice"]["title"].as_str())
            .or_else(|| conn["message"].as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("请检查通信线缆, 供电与连接设置");
        return Err(format!("{label} 连接失败: {reason}"));
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let st = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        if st["connected"] == true && st["transport"].as_str() == Some(target_transport) {
            return Ok(st);
        }
        sleep_cancellable(Duration::from_millis(50), cancel)?;
    }
    Err(format!(
        "{} 连接超时, 未收到设备就绪状态",
        transport_label(target_transport)
    ))
}

fn run_board_power_thermal(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("board_power_thermal", 0.5);
    let samples = sample_telemetry(orch, Duration::from_secs_f64(dur), 8, cancel)?;

    let vbus_vals: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("bus_voltage_v").copied())
        .collect();
    let iq_vals: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("iq_a").copied())
        .collect();
    let m_temps: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("motor_temp_c").copied())
        .collect();
    let i_temps: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("inverter_temp_c").copied())
        .collect();

    if vbus_vals.is_empty() {
        return Err("缺少母线电压遥测通道".into());
    }
    if m_temps.is_empty() || i_temps.is_empty() {
        return Err("缺少电机或驱动板温度遥测通道".into());
    }

    let vbus = mean(&vbus_vals);
    let iq_rms = rms(&iq_vals);
    let mt = mean(&m_temps);
    let it = mean(&i_temps);
    let m_span = span(&m_temps);
    let i_span = span(&i_temps);

    if iq_rms.is_finite() && iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能静止电流偏大: Iq RMS={iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }
    if !vbus.is_finite() || vbus < d.min_bus_v || vbus > d.max_bus_v {
        return Err(format!(
            "母线电压超出安全范围: {vbus:.2} V (期望 {:.0}–{:.0} V)",
            d.min_bus_v, d.max_bus_v
        ));
    }
    if mt < d.min_temp_c || mt > d.max_temp_c {
        return Err(format!(
            "电机温度超出基线范围: {mt:.1} °C (期望 {:.0}–{:.0} °C)",
            d.min_temp_c, d.max_temp_c
        ));
    }
    if it < d.min_temp_c || it > d.max_temp_c {
        return Err(format!(
            "驱动板温度超出基线范围: {it:.1} °C (期望 {:.0}–{:.0} °C)",
            d.min_temp_c, d.max_temp_c
        ));
    }
    if m_span > 5.0 || i_span > 5.0 {
        return Err(format!(
            "温度读数跳变异常: 电机波动 {m_span:.2} °C, 驱动板波动 {i_span:.2} °C"
        ));
    }

    let iq_val = if iq_rms.is_finite() { iq_rms } else { 0.0 };
    let detail = format!(
        "Iq RMS={iq_val:.3} A, Vbus={vbus:.2} V, 电机={mt:.1} °C, 驱动板={it:.1} °C (持续 {dur:.1}s)"
    );
    let metrics = json!({
        "samples": samples.len(),
        "durationS": dur,
        "idleCurrentRms": (iq_val * 1000.0).round() / 1000.0,
        "busVoltageV": (vbus * 100.0).round() / 100.0,
        "motorTempC": (mt * 100.0).round() / 100.0,
        "inverterTempC": (it * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_sensor_static(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("sensor_static", 0.5);
    let samples = sample_telemetry(orch, Duration::from_secs_f64(dur), 8, cancel)?;

    let out_pos: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("output_position_rad").copied())
        .collect();
    let mot_pos: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("motor_position_rad").copied())
        .collect();

    if out_pos.len() < 5 {
        return Err("输出轴编码器遥测帧不足".into());
    }
    if mot_pos.len() < 5 {
        return Err("电机轴编码器遥测帧不足".into());
    }

    let out_jitter = span(&out_pos);
    let mot_jitter = span(&mot_pos);

    if out_jitter > d.max_encoder_jitter_rad {
        return Err(format!(
            "输出轴编码器静止抖动超限: {out_jitter:.5} rad > {:.4} rad (持续 {dur:.1}s)",
            d.max_encoder_jitter_rad
        ));
    }

    let detail = format!(
        "输出轴抖动={out_jitter:.5} rad, 电机轴抖动={mot_jitter:.5} rad (持续 {dur:.1}s, {} 帧)",
        samples.len()
    );
    let metrics = json!({
        "samples": samples.len(),
        "durationS": dur,
        "outputPosJitterRad": (out_jitter * 1_000_000.0).round() / 1_000_000.0,
        "motorPosJitterRad": (mot_jitter * 1_000_000.0).round() / 1_000_000.0
    });
    Ok((detail, metrics))
}

fn run_torque_sensor_static(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("torque_sensor_static", 0.5);
    let samples = sample_telemetry(orch, Duration::from_secs_f64(dur), 8, cancel)?;

    let torques: Vec<f64> = samples
        .iter()
        .filter_map(|s| s.get("load_torque_nm").copied())
        .collect();

    if torques.len() < 5 {
        return Err("缺少负载力矩传感器遥测通道或有效帧不足".into());
    }

    let trq_mean = mean(&torques);
    let trq_jitter = span(&torques);
    if !trq_mean.is_finite() || trq_mean.abs() > d.max_torque_static_abs_nm {
        return Err(format!(
            "空载静止力矩读数异常: {trq_mean:+.3} N·m (期望 |T| ≤ {:.1} N·m)",
            d.max_torque_static_abs_nm
        ));
    }
    if trq_jitter > d.max_torque_jitter_nm {
        return Err(format!(
            "力矩传感器静止抖动超限: {trq_jitter:.4} N·m > {:.2} N·m (持续 {dur:.1}s)",
            d.max_torque_jitter_nm
        ));
    }

    let detail = format!(
        "均值={trq_mean:+.4} N·m, 静止抖动={trq_jitter:.4} N·m (持续 {dur:.1}s, {} 帧)",
        samples.len()
    );
    let metrics = json!({
        "samples": samples.len(),
        "durationS": dur,
        "loadTorqueMeanNm": (trq_mean * 10000.0).round() / 10000.0,
        "loadTorqueJitterNm": (trq_jitter * 10000.0).round() / 10000.0
    });
    Ok((detail, metrics))
}

fn check_pdo_switches_tuning(
    orch: &SharedOrchestrator,
    cancel: &AtomicBool,
) -> Result<Vec<String>, String> {
    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    let fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    let mut notes = Vec::new();

    if fast["pdoTuningSupported"] == true {
        let orig = fast["rxpdoValues"]["velocity_kp"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.8);
        let probe = if orig + 0.25 <= 50.0 {
            orig + 0.25
        } else {
            (orig - 0.25).max(0.1)
        };
        rpc_ok(
            orch,
            "rtlink",
            "control.tune",
            json!({"values": {"velocity_kp": probe}}),
        )?;
        sleep_cancellable(Duration::from_millis(100), cancel)?;
        rpc_ok(
            orch,
            "rtlink",
            "control.tune",
            json!({"values": {"velocity_kp": orig}}),
        )?;
        notes.push("PDO调参".into());
    }

    if fast["torqueLoop"]["available"] == true {
        let orig_tl = fast["torqueLoop"]["enabled"] == true;
        rpc_ok(
            orch,
            "rtlink",
            "control.set_torque_loop",
            json!({"enabled": !orig_tl}),
        )?;
        sleep_cancellable(Duration::from_millis(100), cancel)?;
        rpc_ok(
            orch,
            "rtlink",
            "control.set_torque_loop",
            json!({"enabled": orig_tl}),
        )?;
        notes.push("力矩闭环开关".into());
    }

    if fast["sensorless"]["available"] == true {
        let orig_sl = fast["sensorless"]["enabled"] == true;
        rpc_ok(
            orch,
            "rtlink",
            "control.set_sensorless",
            json!({"enabled": !orig_sl}),
        )?;
        sleep_cancellable(Duration::from_millis(100), cancel)?;
        rpc_ok(
            orch,
            "rtlink",
            "control.set_sensorless",
            json!({"enabled": orig_sl}),
        )?;
        notes.push("无感开关".into());
    }

    if notes.is_empty() {
        notes.push("RxPDO控制指令".into());
    }

    Ok(notes)
}

fn run_comm_pdo_test(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let dur = d.duration_for("comm_pdo_test", 0.5);
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut fast = Value::Null;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        let hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
        if hz >= d.min_sample_hz && fast["txpdoValues"].is_object() {
            break;
        }
        sleep_cancellable(Duration::from_millis(60), cancel)?;
    }

    let hold_deadline = Instant::now() + Duration::from_secs_f64(dur);
    let mut min_hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
    let mut sum_hz = min_hz;
    let mut hz_count = 1usize;
    let mut min_ch = fast["txpdoValues"].as_object().map_or(0, |m| m.len());
    while Instant::now() < hold_deadline {
        check_cancelled(cancel)?;
        sleep_cancellable(Duration::from_millis(50), cancel)?;
        fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        if fast["connected"] != true {
            return Err("PDO 持续校验期间设备已断开连接".into());
        }
        let cur_hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
        let cur_ch = fast["txpdoValues"].as_object().map_or(0, |m| m.len());
        min_hz = min_hz.min(cur_hz);
        sum_hz += cur_hz;
        hz_count += 1;
        min_ch = min_ch.min(cur_ch);
    }

    let hz = sum_hz / hz_count as f64;
    let transport = fast["transport"].as_str().unwrap_or("unknown");
    let ch_count = min_ch;

    if min_hz < d.min_sample_hz {
        return Err(format!(
            "实时采样率偏低: 最低 {min_hz:.1} Hz (均值 {hz:.1} Hz) < {:.0} Hz",
            d.min_sample_hz
        ));
    }
    if ch_count < 3 {
        return Err(format!("TxPDO 遥测通道数不足: {ch_count}"));
    }

    let checked = check_pdo_switches_tuning(orch, cancel)?;
    let detail = format!(
        "{transport}, {hz:.0} Hz (持续 {dur:.1}s), TxPDO {ch_count} 通道, {}",
        checked.join(" / ")
    );
    let metrics = json!({
        "transport": transport,
        "durationS": dur,
        "sampleHz": (hz * 10.0).round() / 10.0,
        "txpdoChannels": ch_count,
        "checked": checked
    });
    Ok((detail, metrics))
}

fn pick_sdo_test_entry(
    entries: &[Value],
    preferred: &str,
) -> Result<(String, f64, f64, f64, bool), String> {
    let found = entries
        .iter()
        .find(|e| {
            e["id"].as_str() == Some(preferred) && e["writable"] == true && e["type"] == "f32"
        })
        .or_else(|| {
            entries
                .iter()
                .find(|e| e["writable"] == true && e["type"] == "f32" && e["integer"] != true)
        })
        .or_else(|| {
            entries
                .iter()
                .find(|e| e["writable"] == true && e["type"] == "f32")
        })
        .ok_or("设备 SDO 表中无可用可写数值参数")?;
    let id = found["id"].as_str().unwrap_or(preferred).to_owned();
    let val = found["value"].as_f64().ok_or("SDO 当前值无效")?;
    let min_v = found["min"].as_f64().unwrap_or(val - 10.0);
    let max_v = found["max"].as_f64().unwrap_or(val + 10.0);
    let is_integer = found["integer"] == true;
    Ok((id, val, min_v, max_v, is_integer))
}

fn compute_sdo_probe_value(
    original: f64,
    min_v: f64,
    max_v: f64,
    is_integer: bool,
    prefer_alt: bool,
) -> Result<f64, String> {
    if is_integer {
        let base = original.round();
        let candidates = if prefer_alt {
            [base + 2.0, base - 2.0, base + 1.0, base - 1.0]
        } else {
            [base + 1.0, base - 1.0, base + 2.0, base - 2.0]
        };
        for cand in candidates {
            if cand >= min_v && cand <= max_v && (cand - base).abs() >= 1.0 {
                return Ok(cand);
            }
        }
        return Err("整数参数范围过窄, 无法执行步进校验".into());
    }
    let span = (max_v - min_v).abs();
    let step = if span >= 20.0 {
        if prefer_alt { 0.75 } else { 0.5 }
    } else if prefer_alt {
        0.07
    } else {
        0.05
    };
    let delta = if original + step <= max_v {
        step
    } else if original - step >= min_v {
        -step
    } else {
        let small = (span * 0.1).max(1e-3);
        if original + small <= max_v {
            small
        } else {
            -small
        }
    };
    let target = (((original + delta).clamp(min_v, max_v)) * 10000.0).round() / 10000.0;
    if (target - original).abs() <= 1e-6 {
        return Err("参数范围过窄, 无法执行步进校验".into());
    }
    Ok(target)
}

fn format_sdo_value(value: f64, is_integer: bool) -> String {
    if is_integer {
        format!("{value:.0}")
    } else {
        format!("{value:.4}")
    }
}

fn run_comm_sdo_test(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let transport = fast["transport"].as_str().unwrap_or("unknown").to_owned();
    ensure_disabled(orch, cancel)?;
    let full = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;
    let entry_count = entries.len();
    if entry_count == 0 {
        return Err("设备 SDO 参数字典为空".into());
    }
    let (sdo_key, original, min_v, max_v, is_integer) =
        pick_sdo_test_entry(entries, &d.sdo_test_key)?;
    let target = compute_sdo_probe_value(original, min_v, max_v, is_integer, false)?;

    let result = (|| -> Result<(String, Value), String> {
        call_sdo_retry(
            orch,
            "sdo.write",
            json!({"key": sdo_key, "value": target}),
            cancel,
        )?;
        let after = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
        let readback = after["sdoEntries"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["id"].as_str() == Some(sdo_key.as_str()))
            })
            .and_then(|e| e["value"].as_f64())
            .ok_or_else(|| format!("回读找不到参数 {sdo_key}"))?;
        let expected = f64::from(target as f32);
        if (readback - expected).abs() > 1e-3 {
            return Err(format!(
                "SDO 回读不一致: 写入 {}, 读回 {}",
                format_sdo_value(target, is_integer),
                format_sdo_value(readback, is_integer)
            ));
        }
        let detail = format!(
            "{transport}, SDO {entry_count} 项, {sdo_key}: {} → {} → 回读 {} → 已还原",
            format_sdo_value(original, is_integer),
            format_sdo_value(target, is_integer),
            format_sdo_value(readback, is_integer)
        );
        let metrics = json!({
            "transport": transport,
            "entryCount": entry_count,
            "key": sdo_key,
            "original": original,
            "written": target,
            "readback": readback
        });
        Ok((detail, metrics))
    })();

    let _ = orch.call(
        "rtlink",
        "sdo.write",
        json!({"key": sdo_key, "value": original}),
    );
    result
}

fn wait_feedback_mode(
    orch: &SharedOrchestrator,
    expected_mode: i64,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let st = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
        let fb = st["txpdoValues"]["feedback_mode"]
            .as_f64()
            .or_else(|| st["effectiveMode"].as_f64())
            .map(|v| v.round() as i64);
        if fb == Some(expected_mode) {
            return Ok(st);
        }
        sleep_cancellable(Duration::from_millis(40), cancel)?;
    }
    Err(format!("切换控制模式 {expected_mode} 未收到设备回显"))
}

fn run_position_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let _guard = DisableGuard { orch: orch.clone() };
    let dur = d.duration_for(case_id, 0.5);
    let fwd_dur = Duration::from_secs_f64((dur * 0.55).max(0.2));
    let back_dur = Duration::from_secs_f64((dur * 0.45).max(0.2));

    let start_pos =
        rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["output_position_rad"]
            .as_f64()
            .unwrap_or(0.0);
    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": start_pos}}),
    )?;
    ensure_enabled(orch, cancel)?;
    wait_feedback_mode(orch, mode_code, cancel)?;

    let delta_cmd = 0.08_f64;
    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": start_pos + delta_cmd}}),
    )?;
    let seg_fwd = sample_telemetry(orch, fwd_dur, 6, cancel)?;
    let end_pos = seg_fwd
        .last()
        .and_then(|s| s.get("output_position_rad").copied())
        .unwrap_or(start_pos);

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": start_pos}}),
    )?;
    let seg_back = sample_telemetry(orch, back_dur, 5, cancel)?;

    let peak_iq = seg_fwd
        .iter()
        .chain(seg_back.iter())
        .filter_map(|s| s.get("iq_a").map(|v| v.abs()))
        .fold(0.0_f64, f64::max);
    let faults = rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;
    if faults != 0 {
        return Err(format!(
            "{label} 运行期间触发故障: fault_bits=0x{faults:08X}"
        ));
    }
    if peak_iq > d.max_low_speed_current_a {
        return Err(format!(
            "{label} 峰值电流超限: {peak_iq:.2} A > {:.1} A",
            d.max_low_speed_current_a
        ));
    }

    let moved = end_pos - start_pos;
    let detail = format!(
        "{label}({mode_code}) 回显正常, 指令 +{delta_cmd:.2} rad, 实测位移 {moved:+.3} rad, 峰值Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandDeltaRad": delta_cmd,
        "measuredDeltaRad": (moved * 10000.0).round() / 10000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_velocity_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let _guard = DisableGuard { orch: orch.clone() };
    let spd = (d.low_speed_rad_s.abs() * 0.7).clamp(0.15, 0.5);
    let dur = d.duration_for("ctrl_mode_pv", 0.5);

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": 0.0}}),
    )?;
    ensure_enabled(orch, cancel)?;
    wait_feedback_mode(orch, mode_code, cancel)?;

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": spd}}),
    )?;
    let fwd = sample_telemetry(orch, Duration::from_secs_f64(dur), 8, cancel)?;
    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": 0.0}}),
    )?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;

    let tail: Vec<f64> = fwd[fwd.len() / 2..]
        .iter()
        .filter_map(|s| s.get("output_speed_rad_s").copied())
        .collect();
    let mean_spd = mean(&tail);
    let peak_iq = fwd
        .iter()
        .filter_map(|s| s.get("iq_a").map(|v| v.abs()))
        .fold(0.0_f64, f64::max);
    let faults = rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;

    if faults != 0 {
        return Err(format!(
            "{label} 运行期间触发故障: fault_bits=0x{faults:08X}"
        ));
    }
    if !mean_spd.is_finite() || mean_spd < spd * 0.45 {
        return Err(format!(
            "{label} 速度跟踪不足: mean={mean_spd:.3} rad/s (指令 +{spd:.2})"
        ));
    }
    if peak_iq > d.max_low_speed_current_a {
        return Err(format!(
            "{label} 峰值电流超限: {peak_iq:.2} A > {:.1} A",
            d.max_low_speed_current_a
        ));
    }

    let detail = format!(
        "{label}({mode_code}) 回显正常, 指令 +{spd:.2} → 实测 {mean_spd:+.3} rad/s, 峰值Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandRadS": (spd * 1000.0).round() / 1000.0,
        "meanSpeedRadS": (mean_spd * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_torque_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let _guard = DisableGuard { orch: orch.clone() };
    let cmd_trq = 0.25_f64;
    let dur = d.duration_for(case_id, 0.5);

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": 0.0}}),
    )?;
    ensure_enabled(orch, cancel)?;
    wait_feedback_mode(orch, mode_code, cancel)?;

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": cmd_trq}}),
    )?;
    let samples = sample_telemetry(orch, Duration::from_secs_f64(dur), 6, cancel)?;
    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": mode_code, "rxpdo.target": 0.0}}),
    )?;
    sleep_cancellable(Duration::from_millis(100), cancel)?;

    let peak_iq = samples
        .iter()
        .filter_map(|s| s.get("iq_a").map(|v| v.abs()))
        .fold(0.0_f64, f64::max);
    let mean_iq = mean(
        &samples
            .iter()
            .filter_map(|s| s.get("iq_a").copied())
            .collect::<Vec<_>>(),
    );
    let faults = rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;

    if faults != 0 {
        return Err(format!(
            "{label} 运行期间触发故障: fault_bits=0x{faults:08X}"
        ));
    }
    if peak_iq > d.max_low_speed_current_a {
        return Err(format!(
            "{label} 峰值电流超限: {peak_iq:.2} A > {:.1} A",
            d.max_low_speed_current_a
        ));
    }

    let iq_val = if mean_iq.is_finite() { mean_iq } else { 0.0 };
    let detail = format!(
        "{label}({mode_code}) 回显正常, 目标 {cmd_trq:.2}, 均值Iq={iq_val:+.3} A, 峰值Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandTorque": cmd_trq,
        "meanCurrentA": (iq_val * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_csv_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let _guard = DisableGuard { orch: orch.clone() };
    let spd = d.low_speed_rad_s.abs().max(0.1);
    let dur = d.duration_for("ctrl_mode_csv", 0.6);

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    ensure_enabled(orch, cancel)?;
    wait_feedback_mode(orch, 9, cancel)?;
    sleep_cancellable(Duration::from_millis(160), cancel)?;

    let zero_samples = sample_telemetry(orch, Duration::from_millis(450), 8, cancel)?;
    let zero_speeds: Vec<f64> = zero_samples
        .iter()
        .filter_map(|s| s.get("output_speed_rad_s").copied())
        .collect();
    let zero_iqs: Vec<f64> = zero_samples
        .iter()
        .filter_map(|s| s.get("iq_a").copied())
        .collect();
    let zero_spd_rms = rms(&zero_speeds);
    let zero_iq_rms = rms(&zero_iqs);
    if !zero_spd_rms.is_finite() || zero_spd_rms > d.max_zero_speed_rms {
        return Err(format!(
            "零速稳态速度 RMS 超限: {zero_spd_rms:.4} rad/s > {:.3}",
            d.max_zero_speed_rms
        ));
    }
    if !zero_iq_rms.is_finite() || zero_iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "零速电流 RMS 超限: {zero_iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": spd}}),
    )?;
    let fwd = sample_telemetry(orch, Duration::from_secs_f64(dur), 10, cancel)?;

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": -spd}}),
    )?;
    let rev = sample_telemetry(orch, Duration::from_secs_f64(dur), 10, cancel)?;

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;

    let fwd_tail: Vec<f64> = fwd[fwd.len() / 2..]
        .iter()
        .filter_map(|s| s.get("output_speed_rad_s").copied())
        .collect();
    let rev_tail: Vec<f64> = rev[rev.len() / 2..]
        .iter()
        .filter_map(|s| s.get("output_speed_rad_s").copied())
        .collect();
    let fwd_mean = mean(&fwd_tail);
    let rev_mean = mean(&rev_tail);
    let peak_iq = fwd
        .iter()
        .chain(rev.iter())
        .filter_map(|s| s.get("iq_a").map(|v| v.abs()))
        .fold(0.0_f64, f64::max);

    let faults = rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;
    if faults != 0 {
        return Err(format!("闭环运行期间触发故障: fault_bits=0x{faults:08X}"));
    }
    if !fwd_mean.is_finite() || fwd_mean < spd * 0.45 {
        return Err(format!(
            "正向低速跟踪不足: mean={fwd_mean:.3} rad/s (指令 +{spd:.2})"
        ));
    }
    if !rev_mean.is_finite() || rev_mean > -spd * 0.45 {
        return Err(format!(
            "反向低速跟踪不足: mean={rev_mean:.3} rad/s (指令 -{spd:.2})"
        ));
    }
    if peak_iq > d.max_low_speed_current_a {
        return Err(format!(
            "低速峰值电流超限: {peak_iq:.2} A > {:.1} A",
            d.max_low_speed_current_a
        ));
    }
    let detail = format!(
        "零速RMS={zero_spd_rms:.4} rad/s ({zero_iq_rms:.2} A), 正转={fwd_mean:+.3}, 反转={rev_mean:+.3} rad/s, 峰值Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "commandRadS": spd,
        "durationS": dur,
        "zeroSpeedRms": (zero_spd_rms * 10000.0).round() / 10000.0,
        "zeroCurrentRms": (zero_iq_rms * 1000.0).round() / 1000.0,
        "forwardMeanRadS": (fwd_mean * 1000.0).round() / 1000.0,
        "reverseMeanRadS": (rev_mean * 1000.0).round() / 1000.0,
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_safety_state_guard(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let _guard = DisableGuard { orch: orch.clone() };

    let idle_fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    let sw_idle = idle_fast["txpdoValues"]["statusword"]
        .as_f64()
        .unwrap_or(0.0) as u64;
    let faults_idle = idle_fast["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;
    if sw_idle == 0 {
        return Err("状态字为 0, CiA 402 状态机反馈未就绪".into());
    }
    if faults_idle != 0 {
        return Err(format!("设备存在活动故障: fault_bits=0x{faults_idle:08X}"));
    }

    rpc_ok(
        orch,
        "rtlink",
        "control.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    ensure_enabled(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let en_fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    let sw_en = en_fast["txpdoValues"]["statusword"].as_f64().unwrap_or(0.0) as u64;
    let faults_en = en_fast["txpdoValues"]["fault_bits"].as_f64().unwrap_or(0.0) as u64;
    if faults_en != 0 {
        return Err(format!("使能切换触发故障: fault_bits=0x{faults_en:08X}"));
    }

    ensure_disabled(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(160), cancel)?;
    let post = sample_telemetry(orch, Duration::from_millis(240), 5, cancel)?;
    let iqs: Vec<f64> = post.iter().filter_map(|s| s.get("iq_a").copied()).collect();
    let iq_rms = rms(&iqs);
    if iq_rms.is_finite() && iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能后电流未归零: Iq RMS={iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }

    let final_faults = rpc_ok(orch, "rtlink", "state.fast", json!({}))?["txpdoValues"]["fault_bits"]
        .as_f64()
        .unwrap_or(0.0) as u64;
    if final_faults != 0 {
        return Err(format!(
            "失能后存在活动故障: fault_bits=0x{final_faults:08X}"
        ));
    }

    let iq_val = if iq_rms.is_finite() { iq_rms } else { 0.0 };
    let detail =
        format!("就绪 0x{sw_idle:04X} → 使能 0x{sw_en:04X} → 失能 Iq RMS={iq_val:.3} A, 无故障");
    let metrics = json!({
        "statuswordIdle": sw_idle,
        "statuswordEnabled": sw_en,
        "faultBits": final_faults,
        "disabledCurrentRms": (iq_val * 1000.0).round() / 1000.0
    });
    Ok((detail, metrics))
}

fn run_sdo_flash_reboot(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let is_virtual = fast["transport"].as_str() == Some("virtual");
    ensure_disabled(orch, cancel)?;

    let full = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;
    let (sdo_key, original, min_v, max_v, is_integer) =
        pick_sdo_test_entry(entries, &d.sdo_test_key)?;
    let target = compute_sdo_probe_value(original, min_v, max_v, is_integer, false)?;

    let result = (|| -> Result<(String, Value), String> {
        call_sdo_retry(
            orch,
            "sdo.write",
            json!({"key": sdo_key, "value": target}),
            cancel,
        )?;
        call_sdo_retry(orch, "sdo.save_flash", json!({}), cancel)?;
        rpc_ok(orch, "rtlink", "conn.reboot", json!({}))?;
        sleep_cancellable(
            Duration::from_millis(if is_virtual { 300 } else { 1800 }),
            cancel,
        )?;

        let after = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
        let readback = after["sdoEntries"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|e| e["id"].as_str() == Some(sdo_key.as_str()))
            })
            .and_then(|e| e["value"].as_f64())
            .ok_or_else(|| format!("重启后找不到参数 {sdo_key}"))?;
        let expected = f64::from(target as f32);
        if (readback - expected).abs() > 1e-3 {
            return Err(format!(
                "重启回读不一致: 写入 {}, 读回 {}",
                format_sdo_value(target, is_integer),
                format_sdo_value(readback, is_integer)
            ));
        }
        let detail = format!(
            "Flash {sdo_key}: {} → {} → 重启回读 {} → 已还原",
            format_sdo_value(original, is_integer),
            format_sdo_value(target, is_integer),
            format_sdo_value(readback, is_integer)
        );
        let metrics = json!({
            "key": sdo_key,
            "original": original,
            "written": target,
            "readback": readback
        });
        Ok((detail, metrics))
    })();

    let _ = orch.call(
        "rtlink",
        "sdo.write",
        json!({"key": sdo_key, "value": original}),
    );
    let _ = orch.call("rtlink", "sdo.save_flash", json!({}));
    result
}

fn run_scope_live_stream(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    let min_frames = d.min_scope_frames.max(1);
    let init = rpc_ok(orch, "rtscope", "scope.diagnostics", json!({}))?;
    let was_paused = init["paused"] == true;
    let orig_mode = init["trigger"]["mode"].as_str().unwrap_or("off").to_owned();
    let orig_channel = init["trigger"]["channel"].as_str().unwrap_or("").to_owned();
    let orig_level = init["trigger"]["level"].as_f64().unwrap_or(0.0);
    let orig_edge = init["trigger"]["edge"]
        .as_str()
        .unwrap_or("rising")
        .to_owned();
    let seq_before = init["sampleSeq"].as_u64().unwrap_or(0);

    let _guard = ScopeRestoreGuard {
        orch: orch.clone(),
        was_paused,
        trig_mode: orig_mode,
        trig_channel: orig_channel,
        trig_level: orig_level,
        trig_edge: orig_edge,
    };

    if was_paused {
        rpc_ok(
            orch,
            "rtscope",
            "scope.action",
            json!({"action": "toggle_pause"}),
        )?;
    }

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut diag = init;
    let mut delta_samples = 0u64;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        diag = rpc_ok(orch, "rtscope", "scope.diagnostics", json!({}))?;
        let seq_now = diag["sampleSeq"].as_u64().unwrap_or(0);
        delta_samples = seq_now.saturating_sub(seq_before);
        let rows = diag["bufferedRows"].as_u64().unwrap_or(0);
        let stats_len = diag["channelStats"].as_object().map_or(0, |m| m.len());
        if delta_samples >= min_frames && rows >= min_frames && stats_len > 0 {
            break;
        }
        sleep_cancellable(Duration::from_millis(60), cancel)?;
    }

    let buffered = diag["bufferedRows"].as_u64().unwrap_or(0);
    let stats_len = diag["channelStats"].as_object().map_or(0, |m| m.len());
    if delta_samples < min_frames || buffered < min_frames || stats_len == 0 {
        return Err(format!(
            "示波器实时数据流未就绪 (新增 {delta_samples}/{min_frames} 帧, 缓存 {buffered} 行, 有效通道 {stats_len})"
        ));
    }

    let channels: Vec<String> = diag["channels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let trigger_ch = channels
        .iter()
        .find(|c| c.as_str() == "iq_a")
        .or_else(|| channels.first())
        .cloned()
        .ok_or("示波器通道列表为空")?;

    rpc_ok(
        orch,
        "rtscope",
        "scope.action",
        json!({"action": "set_trigger_mode", "mode": "normal"}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.action",
        json!({"action": "set_trigger_channel", "channel": trigger_ch}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.action",
        json!({"action": "set_trigger_level", "level": 0.2}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.action",
        json!({"action": "set_trigger_edge", "edge": "rising"}),
    )?;

    let verify = rpc_ok(orch, "rtscope", "scope.diagnostics", json!({}))?;
    if verify["trigger"]["mode"].as_str() != Some("normal")
        || verify["trigger"]["channel"].as_str() != Some(trigger_ch.as_str())
    {
        return Err("示波器触发参数回读校验失败".into());
    }

    let detail = format!(
        "实时采集 +{delta_samples} 帧 (缓存 {buffered} 行, {stats_len} 通道), 触发联动 ({trigger_ch}) 正常"
    );
    let metrics = json!({
        "deltaSamples": delta_samples,
        "bufferedRows": buffered,
        "channelCount": stats_len,
        "triggerChannel": trigger_ch
    });
    Ok((detail, metrics))
}

pub fn stage_power_cycle_sdo(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(PowerCycleStage, String), String> {
    let fast = ensure_connected(orch)?;
    let device_sn = fast["deviceSn"].as_str().map(str::to_owned);
    ensure_disabled(orch, cancel)?;
    let full = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;
    let (key, original_val, min_v, max_v, is_integer) =
        pick_sdo_test_entry(entries, &d.sdo_test_key)?;
    let target_val = compute_sdo_probe_value(original_val, min_v, max_v, is_integer, true)?;
    call_sdo_retry(
        orch,
        "sdo.write",
        json!({"key": key, "value": target_val}),
        cancel,
    )?;
    call_sdo_retry(orch, "sdo.save_flash", json!({}), cancel)?;
    rpc_ok(orch, "rtlink", "conn.disconnect", json!({}))?;
    let msg = format!(
        "已写入并保存 {key} = {} 且断开连接. 请物理断电再上电, 然后点击\"重连并核验回读\".",
        format_sdo_value(target_val, is_integer)
    );
    Ok((
        PowerCycleStage {
            key,
            original_val,
            target_val,
            device_sn,
        },
        msg,
    ))
}

pub fn verify_power_cycle_sdo(
    orch: &SharedOrchestrator,
    stage: &PowerCycleStage,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let params = match &stage.device_sn {
        Some(sn) => json!({"deviceSn": sn}),
        None => json!({}),
    };
    let fast = rpc_ok(orch, "rtlink", "state.fast", json!({}))?;
    if fast["connected"] != true {
        rpc_ok(orch, "rtlink", "conn.connect", params)?;
        sleep_cancellable(Duration::from_millis(300), cancel)?;
    }
    let after = call_sdo_retry(orch, "sdo.refresh", json!({}), cancel)?;
    let readback = after["sdoEntries"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|e| e["id"].as_str() == Some(stage.key.as_str()))
        })
        .and_then(|e| e["value"].as_f64())
        .ok_or_else(|| format!("重连后找不到参数 {}", stage.key))?;
    let matched = (readback - stage.target_val).abs() <= 1e-3;
    let _ = orch.call(
        "rtlink",
        "sdo.write",
        json!({"key": stage.key, "value": stage.original_val}),
    );
    let _ = orch.call("rtlink", "sdo.save_flash", json!({}));
    if !matched {
        return Err(format!(
            "掉电回读不一致: 期望 {:.4}, 实测 {readback:.4} (已尝试还原原值 {:.4})",
            stage.target_val, stage.original_val
        ));
    }
    Ok(format!(
        "掉电重连核验一致 ({} = {readback:.4}), 已自动还原原值 {:.4}, 请点击\"通过\"确认.",
        stage.key, stage.original_val
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn build_report_json(
    suite: &TestSuiteSpec,
    active_cases: &[TestCaseSpec],
    records: &BTreeMap<String, CaseRecord>,
    thresholds: &SuiteDefaults,
    criteria_overrides: &BTreeMap<String, String>,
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
    let mut skipped = 0usize;
    let mut pending = 0usize;
    let mut required_pending = 0usize;
    let mut optional_pending = 0usize;
    let mut items = Vec::with_capacity(active_cases.len());
    for case in active_cases {
        let rec = records.get(&case.id).cloned().unwrap_or_default();
        match rec.status {
            CaseStatus::Pass => passed += 1,
            CaseStatus::Fail => failed += 1,
            CaseStatus::Skip => skipped += 1,
            _ => {
                pending += 1;
                if case.optional {
                    optional_pending += 1;
                } else {
                    required_pending += 1;
                }
            }
        }
        let custom_criteria = criteria_overrides
            .get(&case.id)
            .map(String::as_str)
            .unwrap_or("");
        items.push(json!({
            "id": case.id,
            "group": case.group,
            "title": case.title,
            "mode": case.mode,
            "optional": case.optional,
            "status": rec.status.code(),
            "overridden": rec.overridden,
            "seconds": rec.seconds,
            "criteria": if custom_criteria.is_empty() { &case.summary } else { custom_criteria },
            "detail": rec.detail,
            "note": rec.note,
            "metrics": rec.metrics,
            "transports": rec.transport_results,
        }));
    }
    json!({
        "schema": "abd-foc-hardware-test-report/v1",
        "timestampEpochSec": ts,
        "suiteTitle": suite.title,
        "project": project_name,
        "mcu": mcu,
        "transport": transport,
        "deviceSn": device_sn,
        "thresholds": thresholds,
        "summary": {
            "total": active_cases.len(),
            "passed": passed,
            "failed": failed,
            "skipped": skipped,
            "pending": pending,
            "requiredPending": required_pending,
            "optionalPending": optional_pending,
            "ok": failed == 0 && required_pending == 0,
        },
        "items": items
    })
}

#[allow(clippy::too_many_arguments)]
pub fn render_report_markdown(
    suite: &TestSuiteSpec,
    active_cases: &[TestCaseSpec],
    records: &BTreeMap<String, CaseRecord>,
    thresholds: &SuiteDefaults,
    criteria_overrides: &BTreeMap<String, String>,
    project_name: &str,
    mcu: &str,
    transport: &str,
    device_sn: &str,
) -> String {
    let report = build_report_json(
        suite,
        active_cases,
        records,
        thresholds,
        criteria_overrides,
        project_name,
        mcu,
        transport,
        device_sn,
    );
    let sum = &report["summary"];
    let failed = sum["failed"].as_u64().unwrap_or(0);
    let req_pending = sum["requiredPending"].as_u64().unwrap_or(0);
    let opt_pending = sum["optionalPending"].as_u64().unwrap_or(0);
    let verdict = if failed > 0 {
        "FAIL"
    } else if req_pending > 0 {
        "INCOMPLETE"
    } else {
        "PASS"
    };
    let opt_note = if opt_pending > 0 {
        format!(", 含选测待测 {opt_pending} 项不阻断 PASS")
    } else {
        String::new()
    };
    let mut lines = vec![
        format!("# ABD-FOC 实机验收测试报告 — {project_name} ({verdict})"),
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
            "- 汇总: **{} 通过 / {} 失败 / {} 跳过 / {} 待测** (共 {} 项{opt_note})",
            sum["passed"], sum["failed"], sum["skipped"], sum["pending"], sum["total"]
        ),
        String::new(),
    ];
    for group in &suite.groups {
        let g_cases: Vec<&TestCaseSpec> = active_cases
            .iter()
            .filter(|c| c.group == group.id)
            .collect();
        if g_cases.is_empty() {
            continue;
        }
        lines.push(format!("## {}", group.title));
        lines.push(String::new());
        lines.push("| 测试项 | 类型 | 状态 | 耗时 | 实测结果 | 备注 |".into());
        lines.push("| --- | :---: | :---: | ---: | --- | --- |".into());
        for case in g_cases {
            let rec = records.get(&case.id).cloned().unwrap_or_default();
            let status_txt = if rec.overridden {
                format!("**{}** (人工覆写)", rec.status.label())
            } else {
                format!("**{}**", rec.status.label())
            };
            let mode_txt = if case.optional {
                format!("{} · 选测", case.mode.label())
            } else {
                case.mode.label().to_owned()
            };
            let dur = if rec.seconds > 0.0 {
                format!("{:.2}s", rec.seconds)
            } else {
                "—".into()
            };
            let detail = if !rec.transport_results.is_empty() {
                let mut parts = Vec::new();
                for &(tid, label) in COMM_TRANSPORTS {
                    if let Some(tr) = rec.transport_results.get(tid) {
                        parts.push(format!(
                            "{label}: {} ({})",
                            tr.status.label(),
                            tr.detail.replace('|', "\\|").replace('\n', " ")
                        ));
                    }
                }
                if parts.is_empty() {
                    rec.detail.replace('|', "\\|").replace('\n', " ")
                } else {
                    parts.join("; ")
                }
            } else {
                rec.detail.replace('|', "\\|").replace('\n', " ")
            };
            let note_cell = note_table_summary(&rec.note);
            lines.push(format!(
                "| {} (`{}`) | {} | {} | {} | {} | {} |",
                case.title,
                case.id,
                mode_txt,
                status_txt,
                dur,
                if detail.is_empty() { "—" } else { &detail },
                note_cell,
            ));
        }
        lines.push(String::new());
    }
    let noted: Vec<(&TestCaseSpec, String)> = active_cases
        .iter()
        .filter_map(|case| {
            let text = records.get(&case.id)?.note.trim();
            if text.is_empty() {
                None
            } else {
                Some((case, text.to_owned()))
            }
        })
        .collect();
    if !noted.is_empty() {
        lines.push("## 详细备注".into());
        lines.push(String::new());
        for (case, note) in noted {
            lines.push(format!("### {} (`{}`)", case.title, case.id));
            lines.push(String::new());
            lines.push(note);
            lines.push(String::new());
        }
    }
    lines.join("\n")
}

fn note_table_summary(note: &str) -> String {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return "—".into();
    }
    let first = trimmed.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let cleaned = first.trim().replace('|', "\\|");
    if trimmed.contains('\n') {
        format!("{cleaned} ...")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::hardware_test::spec::DEFAULT_CATALOG_JSON;

    #[test]
    fn report_markdown_and_json_reflect_verdicts_and_overrides() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut recs = BTreeMap::new();
        recs.insert(
            "comm_pdo_test".into(),
            CaseRecord {
                status: CaseStatus::Pass,
                seconds: 0.42,
                detail: "200 Hz, TxPDO 12 通道".into(),
                note: String::new(),
                overridden: false,
                auto_verdict: Some(CaseStatus::Pass),
                metrics: json!({"sampleHz": 200.0}),
                ..Default::default()
            },
        );
        recs.insert(
            "ctrl_mode_csv".into(),
            CaseRecord {
                status: CaseStatus::Fail,
                seconds: 1.5,
                detail: "反转异响".into(),
                note: "输出端轴承有轻微杂音".into(),
                overridden: true,
                auto_verdict: Some(CaseStatus::Pass),
                metrics: Value::Null,
                ..Default::default()
            },
        );
        let empty_criteria = BTreeMap::new();
        let j = build_report_json(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "jlink",
            "SN-01",
        );
        assert_eq!(j["summary"]["passed"], 1);
        assert_eq!(j["summary"]["failed"], 1);
        assert_eq!(j["summary"]["ok"], false);

        let md = render_report_markdown(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "jlink",
            "SN-01",
        );
        assert!(md.contains("NEO_75H_LD (FAIL)"));
        assert!(md.contains("人工覆写"));
        assert!(md.contains("输出端轴承有轻微杂音"));
    }

    #[test]
    fn optional_pending_cases_do_not_block_pass_verdict() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut recs = BTreeMap::new();
        let optional_total = suite.cases.iter().filter(|c| c.optional).count();
        for case in &suite.cases {
            if !case.optional {
                recs.insert(
                    case.id.clone(),
                    CaseRecord {
                        status: CaseStatus::Pass,
                        ..Default::default()
                    },
                );
            }
        }
        let empty_criteria = BTreeMap::new();
        let j = build_report_json(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "jlink",
            "SN-02",
        );
        assert_eq!(j["summary"]["requiredPending"], 0);
        assert_eq!(j["summary"]["optionalPending"], optional_total);
        assert_eq!(j["summary"]["ok"], true);

        let md = render_report_markdown(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "jlink",
            "SN-02",
        );
        assert!(md.contains("NEO_75H_LD (PASS)"));
    }

    #[test]
    fn sdo_probe_handles_integer_and_float_entries() {
        let entries = vec![
            json!({"id": "param.4310", "writable": true, "type": "f32", "integer": true, "value": 1.0, "min": 1.0, "max": 16.0}),
            json!({"id": "param.3110", "writable": true, "type": "f32", "integer": false, "value": 1200.0, "min": 0.001, "max": 10000.0}),
        ];
        let (id_int, orig_int, min_int, max_int, is_int) =
            pick_sdo_test_entry(&entries, "param.4310").unwrap();
        assert_eq!(id_int, "param.4310");
        assert!(is_int);
        let probe_int = compute_sdo_probe_value(orig_int, min_int, max_int, is_int, false).unwrap();
        assert_eq!(probe_int.fract(), 0.0);
        assert_eq!(probe_int, 2.0);
        let probe_upper = compute_sdo_probe_value(16.0, 1.0, 16.0, true, false).unwrap();
        assert_eq!(probe_upper, 15.0);

        let (id_fb, orig_fb, min_fb, max_fb, is_fb_int) =
            pick_sdo_test_entry(&entries, "param.9999").unwrap();
        assert_eq!(id_fb, "param.3110");
        assert!(!is_fb_int);
        let probe_fb = compute_sdo_probe_value(orig_fb, min_fb, max_fb, is_fb_int, false).unwrap();
        assert_eq!(probe_fb, 1200.5);
    }

    #[test]
    fn comm_transport_results_export_in_markdown_and_json() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut tr = BTreeMap::new();
        tr.insert(
            "jlink".into(),
            TransportResult {
                status: CaseStatus::Pass,
                seconds: 0.3,
                detail: "jlink, 996 Hz, TxPDO 24 通道".into(),
                metrics: json!({"transport": "jlink", "sampleHz": 996.0}),
            },
        );
        tr.insert(
            "ethercat".into(),
            TransportResult {
                status: CaseStatus::Pass,
                seconds: 0.4,
                detail: "ethercat, 1000 Hz, TxPDO 24 通道".into(),
                metrics: json!({"transport": "ethercat", "sampleHz": 1000.0}),
            },
        );
        tr.insert(
            "canfd".into(),
            TransportResult {
                status: CaseStatus::Fail,
                seconds: 0.2,
                detail: "CAN-FD 连接失败".into(),
                metrics: json!({"transport": "canfd"}),
            },
        );
        let mut recs = BTreeMap::new();
        recs.insert(
            "comm_pdo_test".into(),
            CaseRecord {
                status: CaseStatus::Fail,
                seconds: 0.2,
                detail: "CAN-FD 连接失败".into(),
                transport_results: tr,
                ..Default::default()
            },
        );
        let empty = BTreeMap::new();
        let j = build_report_json(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty,
            "NEO_75H_LD",
            "STM32H745",
            "canfd",
            "SN-03",
        );
        let pdo = j["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == "comm_pdo_test")
            .unwrap();
        assert_eq!(pdo["transports"]["jlink"]["status"], "pass");
        assert_eq!(pdo["transports"]["ethercat"]["status"], "pass");
        assert_eq!(pdo["transports"]["canfd"]["status"], "fail");
        let md = render_report_markdown(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty,
            "NEO_75H_LD",
            "STM32H745",
            "canfd",
            "SN-03",
        );
        assert!(md.contains("J-Link: 通过"));
        assert!(md.contains("EtherCAT: 通过"));
        assert!(md.contains("CAN-FD: 失败"));
    }

    #[test]
    fn case_record_push_log_orders_newest_first_and_caps_len() {
        let mut rec = CaseRecord::default();
        rec.push_log(CaseStatus::Pass, 0.1, "   ", None);
        assert!(rec.history.is_empty());
        for i in 0..35 {
            let tr = if i == 34 {
                Some("J-Link".to_owned())
            } else {
                None
            };
            rec.push_log(CaseStatus::Fail, i as f64, format!("entry-{i}"), tr);
        }
        assert_eq!(rec.history.len(), 30);
        assert_eq!(rec.history[0].detail, "entry-34");
        assert_eq!(rec.history[0].transport.as_deref(), Some("J-Link"));
        assert_eq!(rec.history[29].detail, "entry-5");
        assert_eq!(rec.history[0].timestamp.len(), 8);
    }
}
