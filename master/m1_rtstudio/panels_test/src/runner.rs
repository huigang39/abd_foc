mod board_actuator;
pub mod characteristic;
mod control_loops;
mod feedback;
mod storage;
mod system_audit;

pub use characteristic::{
    CharacteristicPoint, CharacteristicRecord, build_characteristic_report_json,
    render_characteristic_report_markdown, run_characteristic_case,
};
pub use storage::{PowerCycleStage, stage_power_cycle_sdo, verify_power_cycle_sdo};
use storage::{mutation_context, run_factory_audit, run_partitions_crc, run_sdo_flash_reboot};

use super::spec::{SuiteDefaults, TestCaseSpec, TestSuiteKind, TestSuiteSpec};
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
    ("debugger", "调试器"),
    ("ethernet", "以太网"),
    ("can", "CAN"),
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

fn call_ok(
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
        match call_ok(orch, "rtlink", method, params.clone()) {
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
    let fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    if fast["connected"] != true {
        return Err("尚未连接设备, 请先在顶部连接设备".into());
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

#[cfg(test)]
pub const SUPPORTED_AUTO_CASES: &[&str] = &[
    "board_mcu_clock",
    "board_current_sampling",
    "board_voltage_sampling",
    "board_temp_sampling",
    "board_pwm_gate",
    "act_motor_ntc",
    "act_motor_encoder",
    "act_output_encoder",
    "act_reducer_kinematics",
    "act_torque_sensor",
    "cur_id_tracking",
    "cur_iq_tracking",
    "cur_dq_decoupling",
    "ctrl_velocity_source",
    "ctrl_velocity_loop",
    "ctrl_position_loop",
    "ctrl_pd_loop",
    "ctrl_torque_loop",
    "mod_svpwm_sectors",
    "flt_temp_lowpass",
    "flt_torque_lowpass",
    "sched_foc_isr_timing",
    "sched_periodic_tasks",
    "state_cia402_fsm",
    "state_mode_switch_guard",
    "state_mode_pp",
    "state_mode_pv",
    "state_mode_pt",
    "state_mode_csp",
    "state_mode_csv",
    "state_mode_cst",
    "state_mode_pd",
    "comm_pdo_link",
    "comm_sdo_fast",
    "comm_sdo_defense",
    "comm_watchdog_timeout",
    "fault_words_thresholds",
    "build_factory_audit",
    "build_flash_reboot",
    "build_partitions_crc",
];

pub fn run_auto_case(
    orch: &SharedOrchestrator,
    case_id: &str,
    suite_kind: TestSuiteKind,
    code: &Value,
    defaults: &SuiteDefaults,
    cancel: &AtomicBool,
) -> AutoOutcome {
    let started = Instant::now();
    let res = match case_id {
        "board_mcu_clock" => board_actuator::run_board_mcu_clock(orch, defaults, cancel),
        "board_current_sampling" => {
            board_actuator::run_board_current_sampling(orch, defaults, cancel)
        }
        "board_voltage_sampling" => {
            board_actuator::run_board_voltage_sampling(orch, defaults, cancel)
        }
        "board_temp_sampling" => board_actuator::run_board_temp_sampling(orch, defaults, cancel),
        "board_pwm_gate" => board_actuator::run_board_pwm_gate(orch, defaults, cancel),
        "act_motor_ntc" => board_actuator::run_act_motor_ntc(orch, defaults, cancel),
        "act_motor_encoder" => board_actuator::run_act_motor_encoder(orch, defaults, cancel),
        "act_output_encoder" => board_actuator::run_act_output_encoder(orch, defaults, cancel),
        "act_reducer_kinematics" => {
            board_actuator::run_act_reducer_kinematics(orch, code, defaults, cancel)
        }
        "act_torque_sensor" => board_actuator::run_act_torque_sensor(orch, defaults, cancel),
        "cur_id_tracking" => control_loops::run_cur_id_tracking(orch, defaults, cancel),
        "cur_iq_tracking" => control_loops::run_cur_iq_tracking(orch, defaults, cancel),
        "cur_dq_decoupling" => control_loops::run_cur_dq_decoupling(orch, defaults, cancel),
        "ctrl_velocity_source" => control_loops::run_ctrl_velocity_source(orch, defaults, cancel),
        "ctrl_velocity_loop" => {
            control_loops::run_csv_mode(orch, defaults, "ctrl_velocity_loop", cancel)
        }
        "ctrl_position_loop" => control_loops::run_position_mode(
            orch,
            defaults,
            "ctrl_position_loop",
            8,
            "位置环",
            cancel,
        ),
        "ctrl_pd_loop" => {
            control_loops::run_position_mode(orch, defaults, "ctrl_pd_loop", -128, "PD环", cancel)
        }
        "ctrl_torque_loop" => control_loops::run_ctrl_torque_loop(orch, defaults, cancel),
        "mod_svpwm_sectors" => control_loops::run_mod_svpwm_sectors(orch, code, defaults, cancel),
        "flt_temp_lowpass" => board_actuator::run_flt_temp_lowpass(orch, code, defaults, cancel),
        "flt_torque_lowpass" => board_actuator::run_flt_torque_lowpass(orch, defaults, cancel),
        "sched_foc_isr_timing" => system_audit::run_sched_foc_isr_timing(orch, defaults, cancel),
        "sched_periodic_tasks" => system_audit::run_sched_periodic_tasks(orch, defaults, cancel),
        "state_cia402_fsm" => {
            control_loops::run_state_cia402_fsm(orch, suite_kind, defaults, cancel)
        }
        "state_mode_switch_guard" => {
            control_loops::run_state_mode_switch_guard(orch, defaults, cancel)
        }
        "state_mode_pp" => {
            control_loops::run_position_mode(orch, defaults, "state_mode_pp", 1, "PP", cancel)
        }
        "state_mode_pv" => {
            control_loops::run_velocity_mode(orch, defaults, "state_mode_pv", 3, "PV", cancel)
        }
        "state_mode_pt" => {
            control_loops::run_torque_mode(orch, defaults, "state_mode_pt", 4, "PT", cancel)
        }
        "state_mode_csp" => {
            control_loops::run_position_mode(orch, defaults, "state_mode_csp", 8, "CSP", cancel)
        }
        "state_mode_csv" => control_loops::run_csv_mode(orch, defaults, "state_mode_csv", cancel),
        "state_mode_cst" => {
            control_loops::run_torque_mode(orch, defaults, "state_mode_cst", 10, "CST", cancel)
        }
        "state_mode_pd" => {
            control_loops::run_position_mode(orch, defaults, "state_mode_pd", -128, "PD", cancel)
        }
        "comm_pdo_link" => system_audit::run_comm_pdo_link(orch, defaults, cancel),
        "comm_sdo_fast" => system_audit::run_comm_sdo_fast(orch, defaults, cancel),
        "comm_sdo_defense" => system_audit::run_comm_sdo_defense(orch, defaults, cancel),
        "comm_watchdog_timeout" => system_audit::run_comm_watchdog_timeout(orch, defaults, cancel),
        "fault_words_thresholds" => system_audit::run_fault_words_thresholds(orch, cancel),
        "build_factory_audit" => run_factory_audit(orch, code, cancel),
        "build_flash_reboot" => run_sdo_flash_reboot(orch, defaults, cancel),
        "build_partitions_crc" => run_partitions_crc(orch, cancel),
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
        "comm_pdo_link" => system_audit::run_comm_pdo_link(orch, defaults, cancel),
        "comm_sdo_fast" => system_audit::run_comm_sdo_fast(orch, defaults, cancel),
        "comm_sdo_defense" => system_audit::run_comm_sdo_defense(orch, defaults, cancel),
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
    let fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    let cur_transport = fast["transport"].as_str().unwrap_or("");
    let connected = fast["connected"] == true;
    if connected && cur_transport == target_transport {
        return Ok(fast);
    }
    if connected {
        ensure_disabled(orch, cancel)?;
        call_ok(orch, "rtlink", "device.disconnect", json!({}))?;
        sleep_cancellable(Duration::from_millis(120), cancel)?;
    }
    if cur_transport != target_transport {
        call_ok(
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
        let st = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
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

#[allow(clippy::too_many_arguments)]
pub fn build_report_json(
    suite: &TestSuiteSpec,
    suite_kind: TestSuiteKind,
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
        "schema": "abd-foc-hardware-test-report/v2",
        "suiteKind": suite_kind.as_str(),
        "suiteLabel": suite_kind.label(),
        "timestampEpochSec": ts,
        "suiteTitle": format!("{} · {}", suite.title, suite_kind.label()),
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
    suite_kind: TestSuiteKind,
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
        suite_kind,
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
        format!(
            "# ABD-FOC {}报告 — {project_name} ({verdict})",
            suite_kind.label()
        ),
        String::new(),
        format!(
            "- 板块: `{}` | 工程: `{project_name}` | MCU: `{mcu}` | 传输: `{transport}` | 设备 SN: `{}`",
            suite_kind.label(),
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
                format!("{:.2} s", rec.seconds)
            } else {
                "-".into()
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
    use crate::spec::{DEFAULT_CATALOG_JSON, TestMode};
    use std::collections::BTreeSet;

    #[test]
    fn every_catalog_auto_case_is_wired_in_runner() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let catalog_auto: BTreeSet<&str> = suite
            .cases
            .iter()
            .filter(|c| c.mode == TestMode::Auto)
            .map(|c| c.id.as_str())
            .collect();
        let supported: BTreeSet<&str> = SUPPORTED_AUTO_CASES.iter().copied().collect();
        assert_eq!(catalog_auto, supported);
    }

    #[test]
    fn report_markdown_and_json_reflect_verdicts_and_overrides() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut recs = BTreeMap::new();
        recs.insert(
            "comm_pdo_link".into(),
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
            "ctrl_velocity_loop".into(),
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
            TestSuiteKind::Release,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "debugger",
            "SN-01",
        );
        assert_eq!(j["suiteKind"], "release");
        assert_eq!(j["summary"]["passed"], 1);
        assert_eq!(j["summary"]["failed"], 1);
        assert_eq!(j["summary"]["ok"], false);

        let md = render_report_markdown(
            &suite,
            TestSuiteKind::Release,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "debugger",
            "SN-01",
        );
        assert!(md.contains("发版测试报告 — NEO_75H_LD (FAIL)"));
        assert!(md.contains("人工覆写"));
        assert!(md.contains("输出端轴承有轻微杂音"));
    }

    #[test]
    fn report_includes_note_attachments_in_json_and_markdown() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut recs = BTreeMap::new();
        recs.insert(
            "ctrl_velocity_loop".into(),
            CaseRecord {
                status: CaseStatus::Pass,
                note: "现场录屏与波形截图".into(),
                attachments: vec![
                    NoteAttachment {
                        file_name: "wave.png".into(),
                        path: "rep_attachments/ctrl_velocity_loop/wave.png".into(),
                        kind: NoteAttachmentKind::Image,
                        bytes: 1024,
                    },
                    NoteAttachment {
                        file_name: "run.mp4".into(),
                        path: "rep_attachments/ctrl_velocity_loop/run.mp4".into(),
                        kind: NoteAttachmentKind::Video,
                        bytes: 4096,
                    },
                    NoteAttachment {
                        file_name: "trace.csv".into(),
                        path: "rep_attachments/ctrl_velocity_loop/trace.csv".into(),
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
            TestSuiteKind::Factory,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "debugger",
            "SN-03",
        );
        let item = j["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|it| it["id"] == "ctrl_velocity_loop")
            .unwrap();
        assert_eq!(item["attachments"].as_array().unwrap().len(), 3);
        let md = render_report_markdown(
            &suite,
            TestSuiteKind::Factory,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "debugger",
            "SN-03",
        );
        assert!(md.contains("出厂测试报告"));
        assert!(md.contains("[3 附件]"));
        assert!(md.contains("![wave.png](rep_attachments/ctrl_velocity_loop/wave.png)"));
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
            TestSuiteKind::Release,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty_criteria,
            "NEO_75H_LD",
            "STM32H745",
            "debugger",
            "SN-02",
        );
        assert_eq!(j["summary"]["requiredPending"], 0);
        assert_eq!(j["summary"]["optionalPending"], optional_total);
        assert_eq!(j["summary"]["ok"], true);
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
    }

    #[test]
    fn comm_transport_results_export_in_markdown_and_json() {
        let suite: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        let mut tr = BTreeMap::new();
        tr.insert(
            "debugger".into(),
            TransportResult {
                status: CaseStatus::Pass,
                seconds: 0.3,
                detail: "debugger, 996 Hz, TxPDO 24 通道".into(),
                metrics: json!({"transport": "debugger", "sampleHz": 996.0}),
            },
        );
        tr.insert(
            "can".into(),
            TransportResult {
                status: CaseStatus::Fail,
                seconds: 0.2,
                detail: "CAN 连接失败".into(),
                metrics: json!({"transport": "can"}),
            },
        );
        let mut recs = BTreeMap::new();
        recs.insert(
            "comm_pdo_link".into(),
            CaseRecord {
                status: CaseStatus::Fail,
                seconds: 0.2,
                detail: "CAN 连接失败".into(),
                transport_results: tr,
                ..Default::default()
            },
        );
        let empty = BTreeMap::new();
        let j = build_report_json(
            &suite,
            TestSuiteKind::Release,
            &suite.cases,
            &recs,
            &suite.defaults,
            &empty,
            "NEO_75H_LD",
            "STM32H745",
            "can",
            "SN-03",
        );
        let pdo = j["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == "comm_pdo_link")
            .unwrap();
        assert_eq!(pdo["transports"]["debugger"]["status"], "pass");
        assert_eq!(pdo["transports"]["can"]["status"], "fail");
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
        assert_eq!(rec.history[29].detail, "entry-5");
    }
}
