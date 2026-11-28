use crate::{
    CalibrationBackup, CalibrationStore, CommissioningAction, CommissioningCapabilities,
    ControlMode, ControlModes,
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const CALIBRATION_TIMEOUT: Duration = Duration::from_secs(120);
const ENABLE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(2);
const STATUSWORD_STATE_MASK: u16 = 0x6F;
const OPERATION_ENABLED: u16 = 0x27;
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 100;
pub const MAX_SAMPLE_RATE_HZ: u32 = 1000;

mod sampling;
use sampling::SamplingClock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Disconnected,
    Connected,
    Calibrating,
    Ready,
    Enabled,
    Fault,
}

impl DeviceState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disconnected => crate::tr!("connection.disconnected"),
            Self::Connected => crate::tr!("runtime.connected_uncalibrated"),
            Self::Calibrating => crate::tr!("runtime.calibrating"),
            Self::Ready => crate::tr!("runtime.ready_disabled"),
            Self::Enabled => crate::tr!("runtime.output_enabled"),
            Self::Fault => crate::tr!("runtime.fault_latched"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sample {
    /// Indexed channels supplied by a non-device source (e.g. a simulation).
    pub channels: Arc<[f64]>,
    pub variables: Arc<[crate::VariableReading]>,
    pub session: u64,
    pub time: f64,
    pub iq_a: f64,
    pub speed_rpm: f64,
    pub target_rpm: f64,
    pub bus_v: f64,
    pub motor_position_rad: f64,
    pub output_position_rad: f64,
    pub position_rad: Option<f64>,
    pub electromagnetic_torque_nm: Option<f64>,
    pub load_torque_nm: Option<f64>,
    pub inverter_temperature_c: Option<f64>,
    pub motor_temperature_c: Option<f64>,
    pub temperature_protection: u32,
    pub temperature_warnings: u32,
    pub command_speed_rpm: Option<f64>,
    pub command_iq_a: Option<f64>,
    pub command_mode: Option<i8>,
    pub command_controlword: Option<u16>,
    pub command_sequence: Option<u32>,
    pub command_live: Option<bool>,
    pub device_sequence: u32,
    pub device_time_us: u32,
}

#[derive(Clone, Debug)]
pub struct RuntimeEvent {
    pub sequence: u64,
    pub level: EventLevel,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct RuntimeSnapshot {
    pub parameters: crate::ParameterSnapshot,
    pub state: DeviceState,
    pub source: String,
    pub mode: ControlMode,
    pub target: f64,
    pub telemetry: Sample,
    pub fault: Option<String>,
    pub logs: VecDeque<RuntimeEvent>,
    pub sequence: u64,
    pub calibration_progress: f32,
    pub commissioning: CommissioningCapabilities,
    pub control_modes: ControlModes,
    pub active_calibration: Option<CommissioningAction>,
    pub calibration_backup: Option<CalibrationBackup>,
    pub calibration_restore_available: bool,
    pub backup_status: String,
}

impl Default for RuntimeSnapshot {
    fn default() -> Self {
        Self {
            parameters: crate::ParameterSnapshot::default(),
            state: DeviceState::Disconnected,
            source: String::new(),
            mode: ControlMode::Speed,
            target: 0.0,
            telemetry: Sample::default(),
            fault: None,
            logs: VecDeque::new(),
            sequence: 0,
            calibration_progress: 0.0,
            commissioning: CommissioningCapabilities::default(),
            control_modes: ControlModes::default(),
            active_calibration: None,
            calibration_backup: None,
            calibration_restore_available: false,
            backup_status: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DeviceReport {
    pub commissioning: CommissioningCapabilities,
    pub control_modes: ControlModes,
    pub faults: u32,
    pub statusword: u16,
    pub mode: i8,
    pub valid: u8,
    pub calibrating: bool,
    pub calibrated: bool,
    pub calibration_progress: f32,
    pub calibration_error: u8,
}

pub const FAULT_ELECTRICAL_OFFSET: u32 = 2048;

#[derive(Clone, Copy, Debug)]
pub struct RuntimeSettings {
    pub mode: ControlMode,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            mode: ControlMode::Current,
        }
    }
}

pub trait DevicePort: Send + 'static {
    fn parameters(&mut self, _: crate::ParameterAction) -> Result<(), String> {
        Err("当前连接未提供在线配参，请使用支持配参的 J-Link 固件。".into())
    }
    fn parameter_snapshot(&self) -> crate::ParameterSnapshot {
        crate::ParameterSnapshot::default()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String>;
    fn disconnect(&mut self);
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64);
    fn poll(&mut self, dt: f64) -> Option<Sample>;
    fn take_error(&mut self) -> Option<String> {
        None
    }
    fn commission(&mut self, _: CommissioningAction) -> Result<(), String> {
        Err("当前固件未提供此操作。".into())
    }
    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn read_calibration(&mut self) -> Result<Option<CalibrationBackup>, String> {
        Ok(None)
    }
    fn restore_calibration(&mut self, _: &CalibrationBackup) -> Result<(), String> {
        Err("当前固件不支持校准恢复。".into())
    }
    fn reset_fault(&mut self) {}
    fn observe(&self) -> Option<DeviceReport> {
        None
    }
    fn set_connection(&mut self, _probe: Option<u32>, _speed_khz: u32) {}
    fn set_watches(&mut self, _variables: Vec<Arc<crate::MemoryVariable>>) {}
    fn set_mode(&mut self, _mode: ControlMode) -> Result<(), String> {
        Err("当前通信方式不支持在线切换模式。".into())
    }
}

pub trait SampleSink: Send + 'static {
    fn record(&mut self, sample: Sample) -> Result<(), String>;
}

pub enum AppCommand {
    Parameters(crate::ParameterAction),
    SetWatches(Vec<Arc<crate::MemoryVariable>>),
    SetSampleSink(Box<dyn SampleSink>),
    SetSampleRate(u32),
    SetCalibrationStore(Box<dyn CalibrationStore>),
    RestoreCalibration(CalibrationBackup),
    Connect(RuntimeSettings),
    SetConnection { probe: Option<u32>, speed_khz: u32 },
    Disconnect,
    Commission(CommissioningAction),
    Enable,
    Disable,
    SetTarget(f64),
    SetMode(ControlMode),
    ResetFault,
    Shutdown,
}

pub struct CoreHandle {
    tx: SyncSender<AppCommand>,
    snapshot: Arc<Mutex<RuntimeSnapshot>>,
    samples: Arc<Mutex<VecDeque<Sample>>>,
    worker: Option<JoinHandle<()>>,
}

impl CoreHandle {
    pub fn start(device: Box<dyn DevicePort>) -> Self {
        let (tx, rx) = mpsc::sync_channel(32);
        let snapshot = Arc::new(Mutex::new(RuntimeSnapshot::default()));
        let samples = Arc::new(Mutex::new(VecDeque::new()));
        let state = snapshot.clone();
        let frames = samples.clone();
        let worker = thread::Builder::new()
            .name("rtcore-session".into())
            .spawn(move || run(device, rx, state, frames))
            .expect("start core worker");
        Self {
            tx,
            snapshot,
            samples,
            worker: Some(worker),
        }
    }
    pub fn send(&self, cmd: AppCommand) -> Result<(), String> {
        self.tx.try_send(cmd).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => crate::tr!("runtime.queue_busy").into(),
            mpsc::TrySendError::Disconnected(_) => {
                "设备通信已停止，请重新启动程序后连接设备。".into()
            }
        })
    }
    pub fn snapshot(&self) -> RuntimeSnapshot {
        self.snapshot.lock().unwrap().clone()
    }
    pub fn drain_samples(&self) -> Vec<Sample> {
        self.samples.lock().unwrap().drain(..).collect()
    }
}

impl Drop for CoreHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(AppCommand::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

fn log(s: &mut RuntimeSnapshot, level: EventLevel, message: impl Into<String>) {
    s.sequence += 1;
    s.logs.push_back(RuntimeEvent {
        sequence: s.sequence,
        level,
        message: message.into(),
    });
    while s.logs.len() > 80 {
        s.logs.pop_front();
    }
}

fn run(
    mut device: Box<dyn DevicePort>,
    rx: Receiver<AppCommand>,
    shared: Arc<Mutex<RuntimeSnapshot>>,
    samples: Arc<Mutex<VecDeque<Sample>>>,
) {
    let mut state = RuntimeSnapshot::default();
    let mut calibration: Option<Instant> = None;
    let mut calibration_seen = false;
    let mut output_requested = false;
    let mut enable_deadline: Option<Instant> = None;
    let mut last = Instant::now();
    let mut start = Instant::now();
    let mut session = 0;
    let mut running = true;
    let mut recorder: Option<Box<dyn SampleSink>> = None;
    let mut calibration_store: Option<Box<dyn CalibrationStore>> = None;
    let mut parameter_error: Option<String> = None;
    let mut sampling = SamplingClock::new(Instant::now());
    while running {
        for _ in 0..32 {
            let Ok(command) = rx.try_recv() else { break };
            match command {
                AppCommand::Parameters(action) => {
                    parameter_error = None;
                    if state.state == DeviceState::Disconnected {
                        state.parameters.error = Some("请先连接设备。".into());
                    } else if let Err(error) = device.parameters(action) {
                        parameter_error = Some(error.clone());
                        state.parameters.error = Some(error);
                    } else {
                        state.parameters = device.parameter_snapshot();
                    }
                }
                AppCommand::SetWatches(variables) => device.set_watches(variables),
                AppCommand::SetSampleSink(sink) => recorder = Some(sink),
                AppCommand::SetSampleRate(hz) => {
                    if !sampling.set_rate(hz, Instant::now()) {
                        log(&mut state, EventLevel::Error, "采样频率应为 1～1000 Hz。");
                    }
                }
                AppCommand::SetCalibrationStore(store) => calibration_store = Some(store),
                AppCommand::RestoreCalibration(backup) => {
                    if state.parameters.busy {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请等待参数操作完成后恢复校准。",
                        );
                        continue;
                    }
                    if !matches!(state.state, DeviceState::Connected | DeviceState::Ready)
                        || output_requested
                    {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请先连接设备并失能，再恢复校准。",
                        );
                        continue;
                    }
                    let result = backup
                        .validate()
                        .and_then(|_| device.restore_calibration(&backup));
                    match result {
                        Ok(()) => {
                            parameter_error = None;
                            state.state = DeviceState::Ready;
                            state.target = 0.0;
                            capture_calibration(
                                &mut *device,
                                &mut state,
                                calibration_store.as_deref(),
                            );
                            log(
                                &mut state,
                                EventLevel::Success,
                                "校准已恢复，设备保持失能。",
                            );
                        }
                        Err(error) => log(&mut state, EventLevel::Error, error),
                    }
                }
                AppCommand::Shutdown => {
                    running = false;
                    break;
                }
                AppCommand::Connect(request) => {
                    if state.state != DeviceState::Disconnected {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.disconnect_first"),
                        );
                        continue;
                    }
                    match device.connect(&request) {
                        Ok(()) => {
                            state.parameters = crate::ParameterSnapshot::default();
                            match device.parameters(crate::ParameterAction::Refresh) {
                                Ok(()) => state.parameters = device.parameter_snapshot(),
                                Err(error) => {
                                    parameter_error = Some(error.clone());
                                    state.parameters.error = Some(error);
                                }
                            }
                            restore_saved_calibration(
                                &mut *device,
                                &mut state,
                                calibration_store.as_deref(),
                            );
                            state.commissioning = device
                                .observe()
                                .map(|report| report.commissioning)
                                .unwrap_or_default();
                            state.control_modes = device
                                .observe()
                                .map(|report| report.control_modes)
                                .unwrap_or_default();
                            state.active_calibration = None;
                            state.state = if device.observe().is_some_and(|report| {
                                report.calibrated && !report.calibrating && report.faults == 0
                            }) {
                                DeviceState::Ready
                            } else {
                                DeviceState::Connected
                            };
                            state.mode = match device.observe().map(|report| report.mode) {
                                Some(9) => ControlMode::Speed,
                                Some(-10) => ControlMode::Current,
                                _ => request.mode,
                            };
                            state.fault = None;
                            state.target = 0.0;
                            state.calibration_progress = 0.0;
                            output_requested = false;
                            enable_deadline = None;
                            calibration = None;
                            calibration_seen = false;
                            start = Instant::now();
                            static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
                            session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
                            samples.lock().unwrap().clear();
                            log(
                                &mut state,
                                EventLevel::Success,
                                crate::tr!("runtime.connected_log"),
                            );
                        }
                        Err(e) => {
                            device.set_output(false, request.mode, 0.0);
                            device.disconnect();
                            log(&mut state, EventLevel::Error, e);
                        }
                    }
                }
                AppCommand::SetConnection { probe, speed_khz } => {
                    device.set_connection(probe, speed_khz);
                }
                AppCommand::Disconnect => {
                    parameter_error = None;
                    state.parameters = crate::ParameterSnapshot::default();
                    output_requested = false;
                    enable_deadline = None;
                    device.set_output(false, state.mode, 0.0);
                    device.disconnect();
                    state.state = DeviceState::Disconnected;
                    state.target = 0.0;
                    state.telemetry = Sample::default();
                    state.commissioning = CommissioningCapabilities::default();
                    state.control_modes = ControlModes::default();
                    state.active_calibration = None;
                    calibration = None;
                    log(
                        &mut state,
                        EventLevel::Info,
                        crate::tr!("runtime.disconnected_log"),
                    );
                }
                AppCommand::Commission(action) => {
                    if state.parameters.busy {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请等待参数操作完成后校准。",
                        );
                        continue;
                    }
                    if matches!(state.state, DeviceState::Connected | DeviceState::Ready)
                        && !output_requested
                    {
                        state.commissioning = device
                            .observe()
                            .map(|report| report.commissioning)
                            .unwrap_or_default();
                        if !state.commissioning.supports(action) {
                            log(
                                &mut state,
                                EventLevel::Warning,
                                format!("当前固件未启用{}。", action.label()),
                            );
                            continue;
                        }
                        if let Err(error) = device.commission(action) {
                            log(&mut state, EventLevel::Error, error);
                            continue;
                        }
                        if action.is_calibration() {
                            state.state = DeviceState::Calibrating;
                            state.calibration_progress = 0.0;
                            state.active_calibration = Some(action);
                            calibration = Some(Instant::now());
                            calibration_seen = false;
                        }
                        log(
                            &mut state,
                            EventLevel::Info,
                            format!("已发送{}请求。", action.label()),
                        );
                    } else {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.calibration_requires_disabled"),
                        );
                    }
                }
                AppCommand::Enable => {
                    if state.parameters.busy {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请等待参数操作完成后使能。",
                        );
                        continue;
                    }
                    if !state.control_modes.supports(state.mode) {
                        log(&mut state, EventLevel::Warning, "设备未确认此控制模式。");
                        continue;
                    }
                    if state.state == DeviceState::Ready && !output_requested {
                        output_requested = true;
                        enable_deadline = Some(Instant::now() + ENABLE_CONFIRM_TIMEOUT);
                        device.set_output(true, state.mode, state.target);
                    } else {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.enable_rejected"),
                        );
                    }
                }
                AppCommand::Disable => {
                    output_requested = false;
                    enable_deadline = None;
                    device.set_output(false, state.mode, 0.0);
                    state.target = 0.0;
                    if state.state == DeviceState::Enabled {
                        state.state = DeviceState::Ready;
                    }
                    if state.state == DeviceState::Calibrating {
                        state.state = DeviceState::Connected;
                        calibration = None;
                        state.calibration_progress = 0.0;
                    }
                    log(
                        &mut state,
                        EventLevel::Info,
                        crate::tr!("runtime.output_disabled_log"),
                    );
                }
                AppCommand::SetMode(mode) => {
                    if !state.control_modes.supports(mode) {
                        log(&mut state, EventLevel::Warning, "设备未提供此控制模式。");
                        continue;
                    }
                    if !matches!(state.state, DeviceState::Connected | DeviceState::Ready)
                        || output_requested
                    {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请先停止输出，再切换控制模式。",
                        );
                        continue;
                    }
                    state.target = 0.0;
                    device.set_output(false, state.mode, 0.0);
                    match device.set_mode(mode) {
                        Ok(()) => {
                            state.mode = mode;
                            log(
                                &mut state,
                                EventLevel::Success,
                                "控制模式已切换，目标已归零。",
                            );
                        }
                        Err(error) => log(&mut state, EventLevel::Error, error),
                    }
                }
                AppCommand::SetTarget(value) => {
                    if !state.control_modes.supports(state.mode) {
                        log(&mut state, EventLevel::Warning, "设备未确认此控制模式。");
                        continue;
                    }
                    if !matches!(
                        state.state,
                        DeviceState::Connected | DeviceState::Ready | DeviceState::Enabled
                    ) || !value.is_finite()
                        || value.abs() > f32::MAX as f64
                    {
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.target_rejected"),
                        );
                        continue;
                    }
                    state.target = value;
                    device.set_output(output_requested, state.mode, value);
                    log(
                        &mut state,
                        EventLevel::Success,
                        crate::tr!("runtime.target_accepted", value = format!("{:.2}", value)),
                    );
                }
                AppCommand::ResetFault => {
                    if state.state == DeviceState::Fault {
                        device.reset_fault();
                        output_requested = false;
                        enable_deadline = None;
                        state.fault = None;
                        state.state = DeviceState::Connected;
                        state.calibration_progress = 0.0;
                        log(
                            &mut state,
                            EventLevel::Success,
                            crate::tr!("runtime.fault_reset"),
                        );
                    }
                }
            }
        }
        if let Some(at) = calibration {
            let mut outcome = None;
            if let Some(report) = device.observe() {
                calibration_seen |= report.calibrating;
                state.calibration_progress = report.calibration_progress;
                if report.calibration_error != 0 {
                    outcome = Some(Err((report.calibration_error, report.faults)));
                } else if calibration_seen
                    && !report.calibrating
                    && (report.calibration_progress >= 1.0
                        || (state.active_calibration == Some(CommissioningAction::ElectricalZero)
                            && report.calibrated))
                {
                    outcome = Some(Ok(report.calibrated));
                }
            }
            match outcome {
                Some(Ok(aligned)) => {
                    calibration = None;
                    state.calibration_progress = 1.0;
                    state.state = if aligned {
                        DeviceState::Ready
                    } else {
                        DeviceState::Connected
                    };
                    let action = state.active_calibration.take();
                    if action == Some(CommissioningAction::ElectricalZero) {
                        capture_calibration(&mut *device, &mut state, calibration_store.as_deref());
                    }
                    log(
                        &mut state,
                        EventLevel::Success,
                        format!(
                            "{}已完成。",
                            action.map_or("校准", CommissioningAction::label)
                        ),
                    );
                }
                Some(Err((code, faults))) => {
                    calibration = None;
                    output_requested = false;
                    enable_deadline = None;
                    device.set_output(false, state.mode, 0.0);
                    state.calibration_progress = 0.0;
                    state.state = DeviceState::Fault;
                    state.fault = Some(if faults == 0 {
                        crate::diagnostics::calibration_failure(code)
                    } else {
                        crate::diagnostics::drive_fault_with_calibration(faults, code)
                    });
                    let message = state.fault.clone().unwrap_or_default();
                    log(&mut state, EventLevel::Error, message);
                }
                None if at.elapsed() > CALIBRATION_TIMEOUT => {
                    output_requested = false;
                    enable_deadline = None;
                    device.set_output(false, state.mode, 0.0);
                    calibration = None;
                    state.calibration_progress = 0.0;
                    state.state = DeviceState::Connected;
                    log(
                        &mut state,
                        EventLevel::Error,
                        crate::tr!("runtime.calibration_timeout"),
                    );
                }
                None => {}
            }
        }
        if state.state != DeviceState::Calibrating {
            state.active_calibration = None;
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64().min(0.1);
        last = now;
        if state.state != DeviceState::Disconnected && sampling.poll_due(now) {
            let sample = device.poll(dt);
            if let Some(error) = device.take_error() {
                device.set_output(false, state.mode, 0.0);
                device.disconnect();
                state.state = DeviceState::Disconnected;
                state.target = 0.0;
                state.telemetry = Sample::default();
                state.fault = None;
                state.calibration_progress = 0.0;
                state.commissioning = CommissioningCapabilities::default();
                state.control_modes = ControlModes::default();
                state.active_calibration = None;
                output_requested = false;
                enable_deadline = None;
                calibration = None;
                log(
                    &mut state,
                    EventLevel::Error,
                    crate::diagnostics::message(
                        "设备通信已中断。",
                        "请检查设备供电和连接线，然后重新连接。",
                        error,
                    ),
                );
                *shared.lock().unwrap() = state.clone();
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            let Some(mut sample) = sample else {
                *shared.lock().unwrap() = state.clone();
                thread::sleep(sampling.wait(Instant::now()));
                continue;
            };
            sample.time = start.elapsed().as_secs_f64();
            sample.session = session;
            let changed_warnings =
                sample.temperature_warnings ^ state.telemetry.temperature_warnings;
            for (bit, title) in [
                (crate::temperature::MOTOR_FAULT, "电机"),
                (crate::temperature::INVERTER_FAULT, "逆变器"),
            ] {
                if changed_warnings & bit != 0 {
                    let active = sample.temperature_warnings & bit != 0;
                    log(
                        &mut state,
                        if active {
                            EventLevel::Warning
                        } else {
                            EventLevel::Info
                        },
                        if active {
                            format!("{title}温度达到警告阈值。")
                        } else {
                            format!("{title}温度已降至恢复温度。")
                        },
                    );
                }
            }
            state.telemetry = sample.clone();
            let record_sample = sampling.record_due(Instant::now());
            if record_sample
                && let Some(sink) = &mut recorder
                && let Err(error) = sink.record(sample.clone())
            {
                log(&mut state, EventLevel::Error, error);
                recorder = None;
            }
            if let Some(report) = device.observe() {
                state.commissioning = report.commissioning;
                state.control_modes = report.control_modes;
                let hard_faults = report.faults & !FAULT_ELECTRICAL_OFFSET;
                let operation_enabled =
                    report.statusword & STATUSWORD_STATE_MASK == OPERATION_ENABLED;
                if hard_faults != 0 && state.state != DeviceState::Fault {
                    output_requested = false;
                    enable_deadline = None;
                    device.set_output(false, state.mode, 0.0);
                    state.state = DeviceState::Fault;
                    state.fault = Some(crate::diagnostics::drive_fault_with_calibration(
                        hard_faults,
                        report.calibration_error,
                    ));
                    state.target = 0.0;
                    calibration = None;
                    state.calibration_progress = 0.0;
                    let message = state.fault.clone().unwrap_or_default();
                    log(&mut state, EventLevel::Error, message);
                } else if state.state != DeviceState::Fault {
                    if state.state == DeviceState::Connected
                        && !output_requested
                        && !operation_enabled
                        && report.calibrated
                        && !report.calibrating
                        && report.faults == 0
                    {
                        state.state = DeviceState::Ready;
                        state.calibration_progress = 1.0;
                        capture_calibration(&mut *device, &mut state, calibration_store.as_deref());
                        log(
                            &mut state,
                            EventLevel::Success,
                            "校准结果有效，设备已就绪。",
                        );
                    } else if output_requested
                        && state.state == DeviceState::Ready
                        && operation_enabled
                    {
                        state.state = DeviceState::Enabled;
                        enable_deadline = None;
                        log(
                            &mut state,
                            EventLevel::Success,
                            crate::tr!("runtime.output_enabled_log"),
                        );
                    } else if state.state == DeviceState::Enabled && !operation_enabled {
                        output_requested = false;
                        device.set_output(false, state.mode, 0.0);
                        state.target = 0.0;
                        state.state = DeviceState::Ready;
                        let status = format!("{:04X}", report.statusword);
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.output_dropped", status = status),
                        );
                    } else if output_requested
                        && state.state == DeviceState::Ready
                        && enable_deadline.is_some_and(|deadline| Instant::now() > deadline)
                    {
                        output_requested = false;
                        enable_deadline = None;
                        device.set_output(false, state.mode, 0.0);
                        let status = format!("{:04X}", report.statusword);
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.enable_not_confirmed", status = status),
                        );
                    }
                }
            }
            if record_sample {
                let mut queue = samples.lock().unwrap();
                if queue.len() >= 6000 {
                    queue.pop_front();
                }
                queue.push_back(sample);
            }
        }
        if state.state == DeviceState::Disconnected {
            state.parameters = crate::ParameterSnapshot::default();
        } else {
            let parameters = device.parameter_snapshot();
            if parameters.operation > 0 {
                state.parameters = parameters;
            }
            if let Some(error) = &parameter_error {
                state.parameters.error = Some(error.clone());
            }
        }
        *shared.lock().unwrap() = state.clone();
        thread::sleep(if state.state == DeviceState::Disconnected {
            Duration::from_millis(10)
        } else {
            sampling.wait(Instant::now())
        });
    }
    device.set_output(false, state.mode, 0.0);
    device.disconnect();
}

fn capture_calibration(
    device: &mut dyn DevicePort,
    state: &mut RuntimeSnapshot,
    store: Option<&dyn CalibrationStore>,
) {
    let result = device.read_calibration().and_then(|backup| {
        let Some(backup) = backup else {
            state.backup_status = "固件未提供校准备份".into();
            return Ok(());
        };
        backup.validate()?;
        state.calibration_backup = Some(backup.clone());
        state.calibration_restore_available = true;
        if let Some(store) = store {
            store.save(&backup)?;
            state.backup_status = "已自动备份到本机".into();
        } else {
            state.backup_status = "可导出备份".into();
        }
        Ok(())
    });
    if let Err(error) = result {
        state.backup_status = "备份失败".into();
        log(
            state,
            EventLevel::Warning,
            format!("校准有效，但备份失败：{error}"),
        );
    }
}

fn restore_saved_calibration(
    device: &mut dyn DevicePort,
    state: &mut RuntimeSnapshot,
    store: Option<&dyn CalibrationStore>,
) {
    state.calibration_backup = None;
    state.calibration_restore_available = false;
    state.backup_status.clear();
    if device
        .observe()
        .is_some_and(|r| r.calibrated && !r.calibrating)
    {
        capture_calibration(device, state, store);
        return;
    }
    let result = (|| {
        let Some(key) = device.calibration_key()? else {
            state.backup_status = "固件未提供校准备份".into();
            return Ok(());
        };
        state.calibration_restore_available = true;
        let Some(store) = store else {
            return Ok(());
        };
        let Some(backup) = store.load(&key)? else {
            state.backup_status = "无匹配备份".into();
            return Ok(());
        };
        backup.validate()?;
        device.restore_calibration(&backup)?;
        state.calibration_backup = Some(backup);
        state.backup_status = "已恢复本机备份".into();
        log(state, EventLevel::Success, "校准备份已恢复，设备保持失能。");
        Ok::<(), String>(())
    })();
    if let Err(error) = result {
        state.backup_status = "恢复失败".into();
        log(
            state,
            EventLevel::Warning,
            format!("校准备份未恢复：{error}"),
        );
    }
}
