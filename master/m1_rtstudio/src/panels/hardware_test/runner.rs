mod feedback;
mod storage;

pub use storage::{PowerCycleStage, stage_power_cycle_sdo, verify_power_cycle_sdo};
use storage::{mutation_context, run_sdo_flash_reboot};

use super::spec::{SuiteDefaults, TestCaseSpec, TestSuiteSpec};
use crate::ui::cli_client::SharedOrchestrator;
use feedback::Drive;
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
    chrono::Local::now().format("%H:%M:%S").to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteAttachmentKind {
    Image,
    Video,
    File,
}

impl NoteAttachmentKind {
    pub fn from_path(path: &std::path::Path) -> Self {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" => Self::Image,
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "m4v" => Self::Video,
            _ => Self::File,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "图片",
            Self::Video => "视频",
            Self::File => "文件",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteAttachment {
    pub file_name: String,
    pub path: String,
    pub kind: NoteAttachmentKind,
    #[serde(default)]
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseRecord {
    pub status: CaseStatus,
    pub seconds: f64,
    pub detail: String,
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<NoteAttachment>,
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
            attachments: Vec::new(),
            overridden: false,
            auto_verdict: None,
            metrics: Value::Null,
            transport_results: BTreeMap::new(),
            history: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AutoOutcome {
    pub passed: bool,
    pub seconds: f64,
    pub detail: String,
    pub metrics: Value,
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
            "scope.configure",
            json!({"action": "set_trigger_mode", "mode": self.trig_mode}),
        );
        if !self.trig_channel.is_empty() {
            let _ = self.orch.call(
                "rtscope",
                "scope.configure",
                json!({"action": "set_trigger_channel", "channel": self.trig_channel}),
            );
        }
        let _ = self.orch.call(
            "rtscope",
            "scope.configure",
            json!({"action": "set_trigger_level", "level": self.trig_level}),
        );
        let _ = self.orch.call(
            "rtscope",
            "scope.configure",
            json!({"action": "set_trigger_edge", "edge": self.trig_edge}),
        );
        if self.was_paused
            && let Ok(diag) =
                self.orch
                    .call("rtscope", "scope.read", json!({"view": "diagnostics"}))
            && diag["paused"] != true
        {
            let _ = self.orch.call(
                "rtscope",
                "scope.configure",
                json!({"action": "toggle_pause"}),
            );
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
                if (err.contains(rt_shared::diagnostics::SDO_BUSY)
                    || (method == "sdo.read" && err.contains("超时")))
                    && Instant::now() < deadline =>
            {
                sleep_cancellable(Duration::from_millis(50), cancel)?;
            }
            Err(err) => return Err(err),
        }
    }
}

fn ensure_connected(orch: &SharedOrchestrator) -> Result<Value, String> {
    let fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    if fast["connected"] != true {
        return Err("尚未连接关节设备, 请先在顶部连接设备".into());
    }
    Ok(fast)
}

fn ensure_disabled(orch: &SharedOrchestrator, cancel: &AtomicBool) -> Result<(), String> {
    Drive::idle(orch, cancel).map(|_| ())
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
        "comm_sdo_test" => run_comm_sdo_test(orch, cancel),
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
        "comm_sdo_test" => run_comm_sdo_test(orch, cancel),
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
    let fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    let cur_transport = fast["transport"].as_str().unwrap_or("");
    let connected = fast["connected"] == true;
    if connected && cur_transport == target_transport {
        return Ok(fast);
    }
    if connected {
        ensure_disabled(orch, cancel)?;
        rpc_ok(orch, "rtlink", "device.disconnect", json!({}))?;
        sleep_cancellable(Duration::from_millis(120), cancel)?;
    }
    if cur_transport != target_transport {
        rpc_ok(
            orch,
            "rtlink",
            "device.configure",
            json!({"transport": target_transport}),
        )?;
        sleep_cancellable(Duration::from_millis(80), cancel)?;
    }
    let conn = orch.call("rtlink", "device.connect", json!({}))?;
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
        let st = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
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
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("board_power_thermal", 0.5);
    let [vbus_vals, iq_vals, m_temps, i_temps] = drive.sample(
        Duration::from_secs_f64(dur),
        8,
        ["bus_voltage_v", "iq_a", "motor_temp_c", "inverter_temp_c"],
    )?;
    let vbus = mean(&vbus_vals);
    let iq_rms = rms(&iq_vals);
    let mt = mean(&m_temps);
    let it = mean(&i_temps);
    let m_span = span(&m_temps);
    let i_span = span(&i_temps);

    if !iq_rms.is_finite() || iq_rms > d.max_zero_current_rms {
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

    let detail = format!(
        "Iq RMS={iq_rms:.3} A, Vbus={vbus:.2} V, 电机={mt:.1} °C, 驱动板={it:.1} °C (持续 {dur:.1}s)"
    );
    let metrics = json!({
        "samples": iq_vals.len(),
        "durationS": dur,
        "idleCurrentRms": (iq_rms * 1000.0).round() / 1000.0,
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
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("sensor_static", 0.5);
    let [out_pos, mot_pos] = drive.sample(
        Duration::from_secs_f64(dur),
        8,
        ["output_position_rad", "motor_position_rad"],
    )?;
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
        out_pos.len()
    );
    let metrics = json!({
        "samples": out_pos.len(),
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
    let drive = Drive::idle(orch, cancel)?;
    sleep_cancellable(Duration::from_millis(140), cancel)?;
    let dur = d.duration_for("torque_sensor_static", 0.5);
    let [torques] = drive.sample(Duration::from_secs_f64(dur), 8, ["load_torque_nm"])?;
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
        torques.len()
    );
    let metrics = json!({
        "samples": torques.len(),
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
    struct TuningGuard<'a> {
        orch: &'a SharedOrchestrator,
        velocity_kp: Option<f64>,
    }

    impl Drop for TuningGuard<'_> {
        fn drop(&mut self) {
            if let Some(orig) = self.velocity_kp.take() {
                let _ = self.orch.call(
                    "rtlink",
                    "pdo.tune",
                    json!({"values": {"velocity_kp": orig}}),
                );
            }
        }
    }

    rpc_ok(
        orch,
        "rtlink",
        "pdo.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    let fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    let mut notes = Vec::new();
    let mut guard = TuningGuard {
        orch,
        velocity_kp: None,
    };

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
        guard.velocity_kp = Some(orig);
        rpc_ok(
            orch,
            "rtlink",
            "pdo.tune",
            json!({"values": {"velocity_kp": probe}}),
        )?;
        sleep_cancellable(Duration::from_millis(100), cancel)?;
        rpc_ok(
            orch,
            "rtlink",
            "pdo.tune",
            json!({"values": {"velocity_kp": orig}}),
        )?;
        guard.velocity_kp = None;
        notes.push("PDO调参".into());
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
        fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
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
        fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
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
    let eligible =
        |e: &&Value| e["writable"] == true && e["type"] == "f32" && e["requiresReboot"] != true;
    let found = entries
        .iter()
        .filter(eligible)
        .find(|e| e["id"].as_str() == Some(preferred))
        .or_else(|| {
            entries
                .iter()
                .filter(eligible)
                .find(|e| e["integer"] != true)
        })
        .ok_or("设备 SDO 表中无可用的非重启生效数值参数")?;
    let id = found["id"].as_str().ok_or("缺少 SDO 参数编号")?.to_owned();
    let val = found["value"].as_f64().ok_or("SDO 当前值无效")?;
    let min_v = found["min"].as_f64().ok_or("缺少 SDO 参数下限")?;
    let max_v = found["max"].as_f64().ok_or("缺少 SDO 参数上限")?;
    let is_integer = found["integer"] == true;
    Ok((id, val, min_v, max_v, is_integer))
}

fn sdo_entry_numeric(entry: &Value) -> Option<f64> {
    entry["value"]
        .as_f64()
        .or_else(|| entry["value"].as_bool().map(|b| f64::from(u8::from(b))))
}

fn valid_sdo_range(original: f64, min_v: f64, max_v: f64) -> bool {
    [original, min_v, max_v]
        .iter()
        .all(|v| (*v as f32).is_finite())
        && min_v <= original
        && original <= max_v
}

fn sdo_probe_candidates(
    original: f64,
    min_v: f64,
    max_v: f64,
    is_bool: bool,
    is_integer: bool,
) -> Vec<f64> {
    let mut out = Vec::new();
    if !valid_sdo_range(original, min_v, max_v) {
        return out;
    }
    let mut push_unique = |cand: f64| {
        if !cand.is_finite() || cand < min_v || cand > max_v {
            return;
        }
        let cand_f32 = cand as f32;
        if !cand_f32.is_finite()
            || cand_f32 == original as f32
            || cand_f32 < min_v as f32
            || cand_f32 > max_v as f32
        {
            return;
        }
        let val = f64::from(cand_f32);
        if !out.contains(&val) {
            out.push(val);
        }
    };

    if is_bool {
        push_unique(if original == 0.0 { 1.0 } else { 0.0 });
        return out;
    }

    if is_integer {
        let base = original.round();
        if max_v >= 100_000.0 && base >= 9_600.0 {
            for cand in [
                2_500_000.0,
                2_000_000.0,
                1_000_000.0,
                500_000.0,
                250_000.0,
                115_200.0,
            ] {
                if (cand - base).abs() >= 1.0 {
                    push_unique(cand);
                }
            }
        }
        for delta in [1.0, -1.0, 2.0, -2.0] {
            let cand = base + delta;
            if (cand - base).abs() >= 1.0 {
                push_unique(cand);
            }
        }
        return out;
    }

    let span = (max_v - min_v).abs();
    let (step, small) = if original.abs() > 1e-6 {
        (
            (original.abs() * 0.05).max(1e-4),
            (original.abs() * 0.01).max(1e-4),
        )
    } else {
        (
            (span * 0.01).clamp(1e-4, 0.5),
            (span * 0.002).clamp(1e-4, 0.1),
        )
    };
    for raw in [
        original + step,
        original - step,
        original + small,
        original - small,
    ] {
        push_unique(raw.clamp(min_v, max_v));
    }
    out
}

fn sdo_readback_matches(
    readback: f64,
    expected: f64,
    original: f64,
    is_bool: bool,
    is_integer: bool,
    expect_changed: bool,
) -> bool {
    if !(readback as f32).is_finite() || !(expected as f32).is_finite() {
        return false;
    }
    if is_bool || is_integer {
        return readback == expected && (!expect_changed || readback != original);
    }
    let expected = expected as f32;
    let readback = readback as f32;
    let original = original as f32;
    if !expect_changed {
        return readback == expected;
    }
    let tolerance = (expected.abs() * 4.0 * f32::EPSILON).min((expected - original).abs() * 0.25);
    readback != original && (readback - expected).abs() <= tolerance
}

fn is_sdo_constraint_rejection(err: &str) -> bool {
    err.contains("设备拒绝了参数或参数组合") || err.contains("超出设备参数范围")
}

fn probe_write_params(context: &Value, key: &str, expected: f64, value: f64) -> Value {
    let mut params = context.clone();
    params["key"] = json!(key);
    params["value"] = json!(value);
    params["expectedValue"] = json!(expected);
    params["silent"] = json!(true);
    params["singleReadback"] = json!(true);
    params["compact"] = json!(true);
    params
}

fn compute_sdo_probe_value(
    original: f64,
    min_v: f64,
    max_v: f64,
    is_integer: bool,
    prefer_alt: bool,
) -> Result<f64, String> {
    if !valid_sdo_range(original, min_v, max_v) || (is_integer && original.fract() != 0.0) {
        return Err("SDO 参数范围或原值无效".into());
    }
    if is_integer {
        let base = original.round();
        let candidates = if prefer_alt {
            [base + 2.0, base - 2.0, base + 1.0, base - 1.0]
        } else {
            [base + 1.0, base - 1.0, base + 2.0, base - 2.0]
        };
        for cand in candidates {
            if cand >= min_v && cand <= max_v && cand as f32 != original as f32 {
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
    if target < min_v || target > max_v || target as f32 == original as f32 {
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

fn find_sdo_value(resp: &Value, key: &str) -> Option<f64> {
    resp["sdoEntries"]
        .as_array()?
        .iter()
        .find(|e| e["id"].as_str() == Some(key))
        .and_then(sdo_entry_numeric)
}

fn run_comm_sdo_test(
    orch: &SharedOrchestrator,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let transport = fast["transport"].as_str().unwrap_or("unknown").to_owned();
    ensure_disabled(orch, cancel)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let refresh = json!({"silent": true, "expectedSessionId": session});
    let full = call_sdo_retry(orch, "sdo.read", refresh.clone(), cancel)?;
    let mut context = mutation_context(&full, session)?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;
    let entry_count = entries.len();
    if entry_count == 0 {
        return Err("设备 SDO 参数字典为空".into());
    }

    struct WritableTarget {
        key: String,
        original: f64,
        min_v: f64,
        max_v: f64,
        is_bool: bool,
        is_integer: bool,
    }

    let mut readonly_count = 0usize;
    let mut reboot_skipped_count = 0usize;
    let mut targets = Vec::new();
    for entry in entries {
        if entry["writable"] != true {
            if entry["value"].is_null() {
                let id = entry["id"].as_str().unwrap_or("unknown");
                return Err(format!("只读 SDO 参数 {id} 缺少有效值"));
            }
            readonly_count += 1;
            continue;
        }
        if entry["requiresReboot"] == true {
            reboot_skipped_count += 1;
            continue;
        }
        let key = entry["id"].as_str().ok_or("可写 SDO 参数缺少编号")?;
        let Some(original) = sdo_entry_numeric(entry) else {
            return Err(format!("可写 SDO 参数 {key} 当前值无效"));
        };
        let is_bool = entry["type"].as_str() == Some("bool");
        let is_integer = is_bool || entry["integer"] == true;
        let min_v = entry["min"]
            .as_f64()
            .or(is_bool.then_some(0.0))
            .ok_or("缺少 SDO 参数下限")?;
        let max_v = entry["max"]
            .as_f64()
            .or(is_bool.then_some(1.0))
            .ok_or("缺少 SDO 参数上限")?;
        if !valid_sdo_range(original, min_v, max_v) || (is_integer && original.fract() != 0.0) {
            return Err(format!("SDO {key} 参数范围或原值无效"));
        }
        targets.push(WritableTarget {
            key: key.to_owned(),
            original,
            min_v,
            max_v,
            is_bool,
            is_integer,
        });
    }

    let writable_count = targets.len();
    if writable_count == 0 {
        return Err("设备 SDO 表中无可用可写参数".into());
    }

    let mut tested_count = 0usize;
    let mut constrained_count = 0usize;
    for target in &targets {
        check_cancelled(cancel)?;
        let candidates = sdo_probe_candidates(
            target.original,
            target.min_v,
            target.max_v,
            target.is_bool,
            target.is_integer,
        );
        let mut probed = false;
        for cand in candidates {
            check_cancelled(cancel)?;
            let write_res = call_sdo_retry(
                orch,
                "sdo.write",
                probe_write_params(&context, &target.key, target.original, cand),
                cancel,
            );
            let after_write = match write_res {
                Ok(resp) => resp,
                Err(err) if is_sdo_constraint_rejection(&err) => continue,
                Err(err) => return Err(format!("写入 SDO {} 失败: {err}", target.key)),
            };

            let context_after = mutation_context(&after_write, session)?;
            let cleanup = AtomicBool::new(false);
            let Some(readback) = find_sdo_value(&after_write, &target.key) else {
                let _ = call_sdo_retry(
                    orch,
                    "sdo.write",
                    probe_write_params(&context_after, &target.key, cand, target.original),
                    &cleanup,
                );
                return Err(format!(
                    "无法核验 SDO {} 的回读, 已尝试还原原值 {}",
                    target.key, target.original
                ));
            };
            let matched = sdo_readback_matches(
                readback,
                cand,
                target.original,
                target.is_bool,
                target.is_integer,
                true,
            );
            let after_restore = call_sdo_retry(
                orch,
                "sdo.write",
                probe_write_params(&context_after, &target.key, readback, target.original),
                &cleanup,
            )
            .map_err(|err| format!("还原 SDO {} 为 {} 失败: {err}", target.key, target.original))?;
            context = mutation_context(&after_restore, session)?;
            if !matched {
                return Err(format!(
                    "SDO {} 回读不一致: 原值 {}, 写入 {}, 读回 {}",
                    target.key, target.original, cand, readback
                ));
            }
            let restored = find_sdo_value(&after_restore, &target.key)
                .ok_or_else(|| format!("还原后找不到参数 {}", target.key))?;
            if !sdo_readback_matches(
                restored,
                target.original,
                target.original,
                target.is_bool,
                target.is_integer,
                false,
            ) {
                return Err(format!(
                    "SDO {} 还原不一致: 期望 {}, 读回 {}",
                    target.key,
                    format_sdo_value(target.original, target.is_integer),
                    format_sdo_value(restored, target.is_integer),
                ));
            }
            tested_count += 1;
            probed = true;
            break;
        }
        if !probed {
            constrained_count += 1;
        }
    }

    if tested_count == 0 {
        return Err("设备 SDO 表中没有可完成读写校验的参数".into());
    }

    let final_full = call_sdo_retry(orch, "sdo.read", refresh, cancel)?;
    mutation_context(&final_full, session)?;
    let final_entries = final_full["sdoEntries"]
        .as_array()
        .filter(|arr| arr.len() == entry_count)
        .ok_or("还原后 SDO 参数表缺失或数量变化")?;
    let restored: BTreeMap<_, _> = final_entries
        .iter()
        .filter_map(|e| Some((e["id"].as_str()?, sdo_entry_numeric(e)?)))
        .collect();
    for target in &targets {
        if !restored.get(target.key.as_str()).is_some_and(|current| {
            sdo_readback_matches(
                *current,
                target.original,
                target.original,
                target.is_bool,
                target.is_integer,
                false,
            )
        }) {
            return Err(format!(
                "最终回读未能确认 SDO {} 已还原为 {}",
                target.key, target.original
            ));
        }
    }

    let detail = if constrained_count == 0 {
        format!(
            "{transport}, SDO 全量 {entry_count} 项通过 (可写 {tested_count}/{writable_count} 项读写回读并还原, 只读 {readonly_count} 项读取正常)"
        )
    } else {
        format!(
            "{transport}, SDO 全量 {entry_count} 项通过 (可写 {tested_count}/{writable_count} 项读写回读并还原, {constrained_count} 项受组合约束跳过, 只读 {readonly_count} 项读取正常)"
        )
    };
    let metrics = json!({
        "transport": transport,
        "entryCount": entry_count,
        "writableCount": writable_count,
        "testedCount": tested_count,
        "constrainedCount": constrained_count,
        "rebootSkippedCount": reboot_skipped_count,
        "readonlyCount": readonly_count
    });
    Ok((detail, metrics))
}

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

fn run_position_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    case_id: &str,
    mode_code: i64,
    label: &str,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let dur = d.duration_for(case_id, 0.5);
    let fwd_dur = Duration::from_secs_f64((dur * 0.55).max(0.2));
    let back_dur = Duration::from_secs_f64((dur * 0.45).max(0.2));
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
    let peak_iq = peak_abs(&fwd_iq).max(peak_abs(&back_iq));
    let detail = format!(
        "{label}({mode_code}) 回显正常, 指令 +{delta_cmd:.2} rad, 实测位移 {moved:+.3} rad, 峰值 Iq={peak_iq:.2} A"
    );
    let metrics = json!({
        "mode": mode_code,
        "durationS": dur,
        "commandDeltaRad": delta_cmd,
        "measuredDeltaRad": (moved * 10000.0).round() / 10000.0,
        "returnErrorRad": return_error,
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
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = (d.low_velocity_rad_s.abs() * 0.7).clamp(0.15, 0.5);
    let dur = d.duration_for("ctrl_mode_pv", 0.5);
    drive.enable(mode_code, d.max_low_velocity_current_a)?;
    drive.target(vel)?;
    let [velocitys, currents] = drive.sample(
        Duration::from_secs_f64(dur),
        8,
        ["output_velocity_rad_s", "iq_a"],
    )?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.disable()?;
    let mean_vel = mean(&velocitys[velocitys.len() / 2..]);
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
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_csv_mode(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let vel = d.low_velocity_rad_s.abs().max(0.1);
    let dur = d.duration_for("ctrl_mode_csv", 0.6);
    drive.enable(9, d.max_low_velocity_current_a)?;
    sleep_cancellable(Duration::from_millis(160), cancel)?;
    let signals = ["output_velocity_rad_s", "iq_a"];
    let [zero_velocitys, zero_iqs] = drive.sample(Duration::from_millis(450), 8, signals)?;
    let zero_vel_rms = rms(&zero_velocitys);
    let zero_iq_rms = rms(&zero_iqs);
    if !zero_vel_rms.is_finite() || zero_vel_rms > d.max_zero_velocity_rms {
        return Err(format!(
            "零速稳态速度 RMS 超限: {zero_vel_rms:.4} rad/s > {:.3}",
            d.max_zero_velocity_rms
        ));
    }
    if !zero_iq_rms.is_finite() || zero_iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "零速电流 RMS 超限: {zero_iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }

    drive.target(vel)?;
    let [forward, fwd_iq] = drive.sample(Duration::from_secs_f64(dur), 10, signals)?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    drive.target(-vel)?;
    let [reverse, rev_iq] = drive.sample(Duration::from_secs_f64(dur), 10, signals)?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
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
        "peakCurrentA": (peak_iq * 100.0).round() / 100.0
    });
    Ok((detail, metrics))
}

fn run_safety_state_guard(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    let sw_idle = drive.statusword()?;
    drive.enable(9, d.max_low_velocity_current_a)?;
    sleep_cancellable(Duration::from_millis(120), cancel)?;
    let sw_en = drive.statusword()?;
    if sw_en & 0x006f != 0x0027 {
        return Err(format!("未进入 CiA 402 运行使能状态: 0x{sw_en:04X}"));
    }
    drive.disable()?;
    sleep_cancellable(Duration::from_millis(160), cancel)?;
    let [iqs] = drive.sample(Duration::from_millis(240), 5, ["iq_a"])?;
    let iq_rms = rms(&iqs);
    if !iq_rms.is_finite() || iq_rms > d.max_zero_current_rms {
        return Err(format!(
            "失能后电流未归零: Iq RMS={iq_rms:.3} A > {:.2} A",
            d.max_zero_current_rms
        ));
    }

    let detail =
        format!("就绪 0x{sw_idle:04X} → 使能 0x{sw_en:04X} → 失能 Iq RMS={iq_rms:.3} A, 无故障");
    let metrics = json!({
        "statuswordIdle": sw_idle,
        "statuswordEnabled": sw_en,
        "faultBits": 0,
        "disabledCurrentRms": (iq_rms * 1000.0).round() / 1000.0
    });
    Ok((detail, metrics))
}

fn run_scope_live_stream(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    let min_frames = d.min_scope_frames.max(1);
    let init = rpc_ok(
        orch,
        "rtscope",
        "scope.read",
        json!({"view": "diagnostics"}),
    )?;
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
            "scope.configure",
            json!({"action": "toggle_pause"}),
        )?;
    }

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut diag = init;
    let mut delta_samples = 0u64;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        diag = rpc_ok(
            orch,
            "rtscope",
            "scope.read",
            json!({"view": "diagnostics"}),
        )?;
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
        "scope.configure",
        json!({"action": "set_trigger_mode", "mode": "normal"}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.configure",
        json!({"action": "set_trigger_channel", "channel": trigger_ch}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.configure",
        json!({"action": "set_trigger_level", "level": 0.2}),
    )?;
    rpc_ok(
        orch,
        "rtscope",
        "scope.configure",
        json!({"action": "set_trigger_edge", "edge": "rising"}),
    )?;

    let verify = rpc_ok(
        orch,
        "rtscope",
        "scope.read",
        json!({"view": "diagnostics"}),
    )?;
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
            "attachments": rec.attachments,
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
            let note_cell = note_table_summary(&rec.note, rec.attachments.len());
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
    let noted: Vec<(&TestCaseSpec, String, Vec<NoteAttachment>)> = active_cases
        .iter()
        .filter_map(|case| {
            let rec = records.get(&case.id)?;
            let text = rec.note.trim();
            if text.is_empty() && rec.attachments.is_empty() {
                None
            } else {
                Some((case, text.to_owned(), rec.attachments.clone()))
            }
        })
        .collect();
    if !noted.is_empty() {
        lines.push("## 详细备注".into());
        lines.push(String::new());
        for (case, note, attachments) in noted {
            lines.push(format!("### {} (`{}`)", case.title, case.id));
            lines.push(String::new());
            if !note.is_empty() {
                lines.push(note);
                lines.push(String::new());
            }
            for att in attachments {
                let link_path = att.path.replace('\\', "/").replace(' ', "%20");
                match att.kind {
                    NoteAttachmentKind::Image => {
                        lines.push(format!("![{}]({link_path})", att.file_name));
                    }
                    NoteAttachmentKind::Video => {
                        lines.push(format!("- [视频: {}]({link_path})", att.file_name));
                    }
                    NoteAttachmentKind::File => {
                        lines.push(format!("- [附件: {}]({link_path})", att.file_name));
                    }
                }
            }
            lines.push(String::new());
        }
    }
    lines.join("\n")
}

fn note_table_summary(note: &str, attachment_count: usize) -> String {
    let trimmed = note.trim();
    let badge = if attachment_count > 0 {
        format!("[{attachment_count} 附件]")
    } else {
        String::new()
    };
    if trimmed.is_empty() {
        return if badge.is_empty() {
            "—".into()
        } else {
            badge
        };
    }
    let first = trimmed.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let cleaned = first.trim().replace('|', "\\|");
    let text_part = if trimmed.contains('\n') {
        format!("{cleaned} ...")
    } else {
        cleaned
    };
    if badge.is_empty() {
        text_part
    } else {
        format!("{text_part} {badge}")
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
    fn report_includes_note_attachments_in_json_and_markdown() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut recs = BTreeMap::new();
        recs.insert(
            "ctrl_mode_csv".into(),
            CaseRecord {
                status: CaseStatus::Pass,
                note: "现场录屏与波形截图".into(),
                attachments: vec![
                    NoteAttachment {
                        file_name: "wave.png".into(),
                        path: "rep_attachments/ctrl_mode_csv/wave.png".into(),
                        kind: NoteAttachmentKind::Image,
                        bytes: 1024,
                    },
                    NoteAttachment {
                        file_name: "run.mp4".into(),
                        path: "rep_attachments/ctrl_mode_csv/run.mp4".into(),
                        kind: NoteAttachmentKind::Video,
                        bytes: 4096,
                    },
                    NoteAttachment {
                        file_name: "trace.csv".into(),
                        path: "rep_attachments/ctrl_mode_csv/trace.csv".into(),
                        kind: NoteAttachmentKind::File,
                        bytes: 512,
                    },
                ],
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
            "SN-03",
        );
        let item = j["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|it| it["id"] == "ctrl_mode_csv")
            .unwrap();
        assert_eq!(item["attachments"].as_array().unwrap().len(), 3);
        assert_eq!(item["attachments"][0]["kind"], "image");
        assert_eq!(item["attachments"][1]["kind"], "video");
        assert_eq!(item["attachments"][2]["kind"], "file");

        let md = render_report_markdown(
            &suite,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "jlink",
            "SN-03",
        );
        assert!(md.contains("[3 附件]"));
        assert!(md.contains("![wave.png](rep_attachments/ctrl_mode_csv/wave.png)"));
        assert!(md.contains("[视频: run.mp4](rep_attachments/ctrl_mode_csv/run.mp4)"));
        assert!(md.contains("[附件: trace.csv](rep_attachments/ctrl_mode_csv/trace.csv)"));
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
            json!({"id": "sdo.4301", "writable": true, "type": "f32", "integer": true, "value": 1.0, "min": 1.0, "max": 16.0}),
            json!({"id": "sdo.3102", "writable": true, "type": "f32", "integer": false, "value": 1200.0, "min": 0.001, "max": 10000.0}),
        ];
        let (id_int, orig_int, min_int, max_int, is_int) =
            pick_sdo_test_entry(&entries, "sdo.4301").unwrap();
        assert_eq!(id_int, "sdo.4301");
        assert!(is_int);
        let probe_int = compute_sdo_probe_value(orig_int, min_int, max_int, is_int, false).unwrap();
        assert_eq!(probe_int.fract(), 0.0);
        assert_eq!(probe_int, 2.0);
        let probe_upper = compute_sdo_probe_value(16.0, 1.0, 16.0, true, false).unwrap();
        assert_eq!(probe_upper, 15.0);

        let (id_fb, orig_fb, min_fb, max_fb, is_fb_int) =
            pick_sdo_test_entry(&entries, "sdo.9999").unwrap();
        assert_eq!(id_fb, "sdo.3102");
        assert!(!is_fb_int);
        let probe_fb = compute_sdo_probe_value(orig_fb, min_fb, max_fb, is_fb_int, false).unwrap();
        assert_eq!(probe_fb, 1200.5);

        assert_eq!(sdo_probe_candidates(0.0, 0.0, 1.0, true, true), vec![1.0]);
        assert_eq!(sdo_probe_candidates(1.0, 0.0, 1.0, true, true), vec![0.0]);
        let baud_cands = sdo_probe_candidates(2_500_000.0, 9_600.0, 6_250_000.0, false, true);
        assert!(baud_cands.contains(&2_000_000.0));
        assert!(!baud_cands.contains(&2_500_000.0));
        let tiny_cands = sdo_probe_candidates(0.00012, 0.0, 1.0, false, false);
        assert!(!tiny_cands.is_empty());
        assert!(sdo_readback_matches(
            tiny_cands[0],
            tiny_cands[0],
            0.00012,
            false,
            false,
            true
        ));
        assert!(!sdo_readback_matches(
            0.00012,
            tiny_cands[0],
            0.00012,
            false,
            false,
            true
        ));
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
