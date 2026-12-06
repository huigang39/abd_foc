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
    time::{Duration, Instant, SystemTime},
};

const CALIBRATION_START_TIMEOUT: Duration = Duration::from_secs(3);
const ENABLE_CONFIRM_TIMEOUT: Duration = Duration::from_secs(2);
const STATUSWORD_STATE_MASK: u16 = 0x6F;
const OPERATION_ENABLED: u16 = 0x27;
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 100;
pub const MAX_SAMPLE_RATE_HZ: u32 = 50_000;

mod recording;
use recording::Journal;
mod sampling;
mod sampling_status;
use sampling::SamplingClock;
pub use sampling_status::SamplingStatus;
pub mod wait;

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
    pub captured_at: Option<Instant>,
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
    pub command_position_rad: Option<f64>,
    pub command_torque_nm: Option<f64>,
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
    pub timestamp: SystemTime,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct MotionFeedforward {
    pub velocity_rpm: f64,
    pub effort: f64,
}

impl MotionFeedforward {
    pub fn validate(self, mode: ControlMode) -> Result<(), String> {
        if [self.velocity_rpm, self.effort].iter().any(|v| !v.is_finite() || v.abs() > f32::MAX as f64) {
            return Err("前馈必须是可表示的有限数值。".into());
        }
        let position = matches!(mode, ControlMode::Pp | ControlMode::Csp | ControlMode::Pd);
        let velocity = matches!(mode, ControlMode::Speed | ControlMode::Pv);
        if (!position && self.velocity_rpm != 0.0) || (!position && !velocity && self.effort != 0.0) {
            return Err("当前模式不支持这些前馈。".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeSnapshot {
    pub sampling: SamplingStatus,
    pub driver_diagnostics: crate::driver_diagnostics::DriverDiagnostics,
    pub parameters: crate::ParameterSnapshot,
    pub state: DeviceState,
    pub source: String,
    pub mode: ControlMode,
    pub target: f64,
    pub feedforward: MotionFeedforward,
    pub waveform: Option<crate::waveform::Status>,
    pub sound: Option<crate::sound::Status>,
    pub sound_supported: bool,
    pub sensorless: bool,
    pub sensorless_supported: bool,
    pub sound_options_supported: bool,
    pub sound_synthesis_supported: bool,
    pub firmware_build: Option<String>,
    pub telemetry: Sample,
    pub fault: Option<String>,
    pub logs: VecDeque<RuntimeEvent>,
    pub sequence: u64,
    pub calibration_progress: f32,
    pub calibration_started: bool,
    pub commissioning: CommissioningCapabilities,
    pub control_modes: ControlModes,
    pub active_calibration: Option<CommissioningAction>,
    pub mode_switching: bool,
    pub calibration_backup: Option<CalibrationBackup>,
    pub calibration_restore_available: bool,
    pub backup_status: String,
}

impl Default for RuntimeSnapshot {
    fn default() -> Self {
        Self {
            sampling: SamplingStatus::default(),
            driver_diagnostics: crate::driver_diagnostics::DriverDiagnostics::default(),
            parameters: crate::ParameterSnapshot::default(),
            state: DeviceState::Disconnected,
            source: String::new(),
            mode: ControlMode::Speed,
            target: 0.0,
            feedforward: MotionFeedforward::default(),
            waveform: None,
            sound: None,
            sound_supported: false,
            sensorless: false,
            sensorless_supported: false,
            sound_options_supported: false,
            sound_synthesis_supported: false,
            firmware_build: None,
            telemetry: Sample::default(),
            fault: None,
            logs: VecDeque::new(),
            sequence: 0,
            calibration_progress: 0.0,
            calibration_started: false,
            commissioning: CommissioningCapabilities::default(),
            control_modes: ControlModes::default(),
            active_calibration: None,
            mode_switching: false,
            calibration_backup: None,
            calibration_restore_available: false,
            backup_status: String::new(),
        }
    }
}

impl RuntimeSnapshot {
    pub fn sound_amplitude_limit(&self) -> f32 {
        let limit = self.driver_diagnostics.sound.map_or(2.0, |sound| sound.limit_a);
        self.parameters.entries.iter().find(|entry| entry.key.id == 0x7102)
            .map(|entry| entry.value.number() as f32).filter(|v| v.is_finite() && *v > 0.0)
            .map_or(limit, |value| limit.min(value))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    fn firmware_build(&mut self) -> Option<String> { None }
    fn sensorless_supported(&self) -> bool { false }
    fn sensorless(&self) -> bool { false }
    fn set_sensorless(&mut self, _enabled: bool) -> Result<(), String> { Err("当前固件未提供无感运行。".into()) }
    fn sound_supported(&self) -> bool { false }
    fn sound_options_supported(&self) -> bool { false }
    fn sound_synthesis_supported(&self) -> bool { false }
    fn set_sound(&mut self, tone: Option<crate::sound::Tone>) -> Result<(), String> {
        if tone.is_some() { Err("当前通信固件未提供MIDI 播放。".into()) } else { Ok(()) }
    }
    fn calibration_status_supported(&self) -> bool { true }
    fn set_high_speed_sampling(&mut self, _enabled: bool) {}
    fn set_sample_rate(&mut self, _hz: u32) {}
    fn set_sampling_channels(&mut self, _channels: Vec<String>) {}
    fn sampling_status(&self) -> SamplingStatus {
        SamplingStatus::default()
    }
    fn sampling_poll_interval(&self) -> Option<Duration> {
        None
    }
    fn take_sample_batch(&mut self) -> Option<Vec<Sample>> {
        None
    }
    fn driver_diagnostics(&self) -> crate::driver_diagnostics::DriverDiagnostics {
        crate::driver_diagnostics::DriverDiagnostics::default()
    }
    fn parameters(&mut self, _: crate::ParameterAction) -> Result<(), String> {
        Err("当前连接未提供在线配参，请使用支持配参的 J-Link 固件。".into())
    }
    fn parameter_snapshot(&self) -> crate::ParameterSnapshot {
        crate::ParameterSnapshot::default()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String>;
    fn disconnect(&mut self);
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64);
    fn set_feedforward(&mut self, mode: ControlMode, value: MotionFeedforward) -> Result<(), String> {
        value.validate(mode)?;
        if value != MotionFeedforward::default() { return Err("当前连接未提供前馈控制。".into()); }
        Ok(())
    }
    fn poll(&mut self, dt: f64) -> Option<Sample>;
    fn take_error(&mut self) -> Option<String> {
        None
    }
    fn fault_message(&self) -> Option<String> {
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
    fn reset_target(&mut self) -> Result<(), String> {
        Err("当前通信固件未提供重启指令。".into())
    }
    fn reset_label(&self) -> &'static str {
        "重启"
    }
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
    SetHighSpeedSampling(bool),
    SetSamplingChannels(Vec<String>),
    Parameters(crate::ParameterAction),
    SetWatches(Vec<Arc<crate::MemoryVariable>>),
    SetSampleSink(Box<dyn SampleSink>),
    SetSessionSink(Arc<dyn crate::SessionSink>),
    SetSampleRate(u32),
    SetDisplayUnits(crate::units::DisplayUnits),
    SetCalibrationStore(Box<dyn CalibrationStore>),
    RestoreCalibration(CalibrationBackup),
    Connect(RuntimeSettings),
    SetConnection { probe: Option<u32>, speed_khz: u32 },
    Disconnect,
    Commission(CommissioningAction),
    Enable,
    Disable,
    SetTarget(f64),
    SetMotionTarget { target: f64, feedforward: MotionFeedforward },
    SetFeedforward(MotionFeedforward),
    StartWaveform(crate::waveform::Config),
    StopWaveform,
    StartSound(crate::sound::Playback),
    SeekSound(u64),
    SetSoundAmplitude(f32),
    SetSoundPaused(bool),
    SetSoundInjection(crate::sound::Injection),
    SetSoundSynthesis(crate::sound::Synthesis),
    SetSoundRate(f64),
    SetSoundVolume(f32),
    SetSoundTranspose(i8),
    StopSound,
    SetMode(ControlMode),
    SetSensorless(bool),
    ResetFault,
    ResetTarget,
    Shutdown,
}

pub struct CoreHandle {
    tx: SyncSender<AppCommand>,
    snapshot: Arc<Mutex<RuntimeSnapshot>>,
    samples: Arc<Mutex<VecDeque<Sample>>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct CoreClient {
    tx: SyncSender<AppCommand>,
    snapshot: Arc<Mutex<RuntimeSnapshot>>,
}

impl CoreClient {
    pub fn send(&self, command: AppCommand) -> Result<(), String> {
        self.tx.try_send(command).map_err(|error| error.to_string())
    }

    pub fn snapshot(&self) -> RuntimeSnapshot {
        self.snapshot.lock().unwrap().clone()
    }
}

impl CoreHandle {
    pub fn client(&self) -> CoreClient {
        CoreClient { tx: self.tx.clone(), snapshot: self.snapshot.clone() }
    }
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
        timestamp: SystemTime::now(),
        level,
        message: message.into(),
    });
    while s.logs.len() > 80 {
        s.logs.pop_front();
    }
}

fn stop_sound(device: &mut dyn DevicePort, state: &mut RuntimeSnapshot, journal: &mut Journal) {
    state.sound = None;
    let result = device.set_sound(None);
    state.target = 0.0;
    state.feedforward = MotionFeedforward::default();
    journal.output(false, state.mode, 0.0);
    device.set_output(false, state.mode, 0.0);
    if state.state == DeviceState::Enabled { state.state = DeviceState::Ready; }
    if let Err(error) = result { log(state, EventLevel::Error, error); }
}

fn run(
    mut device: Box<dyn DevicePort>,
    rx: Receiver<AppCommand>,
    shared: Arc<Mutex<RuntimeSnapshot>>,
    samples: Arc<Mutex<VecDeque<Sample>>>,
) {
    let mut state = RuntimeSnapshot::default();
    let mut journal = Journal::default();
    let mut calibration: Option<Instant> = None;
    let mut prior_calibration_error = 0;
    let mut reported_faults = 0;
    let mut reported_calibration_error = 0;
    let mut output_requested = false;
    let mut enable_deadline: Option<Instant> = None;
    let mut mode_switch: Option<(ControlMode, bool, Instant, Option<f64>)> = None;
    let mut last = Instant::now();
    let mut start = Instant::now();
    let mut session = 0;
    let mut running = true;
    let mut recorder: Option<Box<dyn SampleSink>> = None;
    let mut calibration_store: Option<Box<dyn CalibrationStore>> = None;
    let mut parameter_error: Option<String> = None;
    let mut display_units = crate::units::DisplayUnits::default();
    let mut waveform_started: Option<Instant> = None;
    let mut sound_packet = 0usize;
    let mut sound: Option<(crate::sound::Playback, f64, Instant)> = None;
    let mut sampling = SamplingClock::new(Instant::now());
    let waiter = wait::DeadlineWaiter::new();
    let mut restart_connection: Option<(Instant, Instant, RuntimeSettings)> = None;
    let mut restart_error = String::new();
    while running {
        for _ in 0..32 {
            let (command, automatic_connect) = if let Ok(command) = rx.try_recv() {
                if matches!(&command, AppCommand::Disconnect | AppCommand::Shutdown | AppCommand::Connect(_) | AppCommand::SetConnection { .. }) {
                    restart_connection = None;
                }
                (command, false)
            } else if let Some((deadline, next, settings)) = restart_connection {
                if Instant::now() >= deadline {
                    restart_connection = None;
                    log(&mut state, EventLevel::Error, format!("自动重连失败：{restart_error}"));
                    break;
                }
                if Instant::now() < next { break; }
                (AppCommand::Connect(settings), true)
            } else { break };
            if state.mode_switching
                && matches!(
                    &command,
                    AppCommand::Enable
                        | AppCommand::SetMode(_)
                        | AppCommand::SetTarget(_)
                        | AppCommand::SetMotionTarget { .. }
                        | AppCommand::SetFeedforward(_)
                        | AppCommand::StartWaveform(_)
                        | AppCommand::StartSound(_)
                        | AppCommand::Parameters(_)
                        | AppCommand::RestoreCalibration(_)
                        | AppCommand::Commission(_)
                )
            {
                log(&mut state, EventLevel::Warning, "正在切换控制模式。");
                continue;
            }
            if matches!(
                &command,
                AppCommand::Disable
                    | AppCommand::StopSound
                    | AppCommand::Disconnect
                    | AppCommand::Shutdown
                    | AppCommand::ResetFault
                    | AppCommand::ResetTarget
                    | AppCommand::Connect(_)
            ) {
                mode_switch = None;
                state.mode_switching = false;
            }
            journal.publish(&state, device.observe());
            journal.command(&command, state.mode);
            if sound.is_some() && matches!(&command, AppCommand::Disable | AppCommand::Disconnect
                | AppCommand::Shutdown | AppCommand::ResetFault | AppCommand::ResetTarget
                | AppCommand::Connect(_) | AppCommand::Commission(_)
                | AppCommand::RestoreCalibration(_) | AppCommand::StartWaveform(_)
                ) || sound.is_some() && matches!(&command, AppCommand::Parameters(action) if !action.is_read_only())
            {
                sound = None;
                output_requested = false;
                enable_deadline = None;
                stop_sound(&mut *device, &mut state, &mut journal);
            }
            let requested_feedforward = match &command {
                AppCommand::SetMotionTarget { feedforward, .. } => *feedforward,
                _ => state.feedforward,
            };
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
                AppCommand::SetSamplingChannels(channels) => device.set_sampling_channels(channels),
                AppCommand::SetSampleSink(sink) => recorder = Some(sink),
                AppCommand::SetSessionSink(sink) => journal.install(sink),
                AppCommand::SetDisplayUnits(units) => display_units = units,
                AppCommand::SetSampleRate(hz) => {
                    if !sampling.set_rate(hz, Instant::now()) {
                        log(
                            &mut state,
                            EventLevel::Error,
                            format!("采样频率应为 1～{MAX_SAMPLE_RATE_HZ} Hz。"),
                        );
                    } else {
                        device.set_sample_rate(hz);
                    }
                }
                AppCommand::SetHighSpeedSampling(enabled) => device.set_high_speed_sampling(enabled),
                AppCommand::SetCalibrationStore(store) => calibration_store = Some(store),
                AppCommand::RestoreCalibration(backup) => {
                    if state.parameters.writing {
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
                    state.feedforward = MotionFeedforward::default();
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
                    state.waveform = None;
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
                            restart_connection = None;
                            state.firmware_build = device.firmware_build();
                            device.set_output(false, request.mode, 0.0);
                            state.sampling = SamplingStatus::default();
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
                                (report.calibrated || !device.calibration_status_supported()) && !report.calibrating && report.faults == 0
                            }) {
                                DeviceState::Ready
                            } else {
                                DeviceState::Connected
                            };
                            state.mode = device
                                .observe()
                                .and_then(|report| ControlMode::from_code(report.mode))
                                .unwrap_or(request.mode);
                            state.fault = None;
                            state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                            state.calibration_progress = 0.0;
                            output_requested = false;
                            enable_deadline = None;
                            calibration = None;
                            state.calibration_started = false;
                            reported_faults = 0;
                            reported_calibration_error = 0;
                            start = Instant::now();
                            static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
                            session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
                            samples.lock().unwrap().clear();
                            log(
                                &mut state,
                                EventLevel::Success,
                                if automatic_connect { "自动重连成功，输出保持失能" } else { crate::tr!("runtime.connected_log") },
                            );
                        }
                        Err(e) => {
                            journal.output(false, request.mode, 0.0);
                            device.set_output(false, request.mode, 0.0);
                            device.disconnect();
                            if automatic_connect {
                                restart_error = e;
                                if let Some((_, next, _)) = restart_connection.as_mut() {
                                    *next = Instant::now() + Duration::from_millis(500);
                                }
                            } else {
                                log(&mut state, EventLevel::Error, e);
                            }
                        }
                    }
                }
                AppCommand::SetConnection { probe, speed_khz } => {
                    device.set_connection(probe, speed_khz);
                }
                AppCommand::Disconnect | AppCommand::ResetTarget => {
                    let reset = matches!(command, AppCommand::ResetTarget);
                    let reset_label = device.reset_label();
                    if reset && (state.parameters.writing || device.parameter_snapshot().writing) {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            format!("请等待参数操作完成后{reset_label}。"),
                        );
                        continue;
                    }
                    state.waveform = None;
                    waveform_started = None;
                    parameter_error = None;
                    state.parameters = crate::ParameterSnapshot::default();
                    output_requested = false;
                    enable_deadline = None;
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                    let reset_result = reset.then(|| device.reset_target());
                    device.disconnect();
                    state.state = DeviceState::Disconnected;
                    state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                    state.telemetry = Sample::default();
                    state.commissioning = CommissioningCapabilities::default();
                    state.control_modes = ControlModes::default();
                    state.active_calibration = None;
                    state.calibration_progress = 0.0;
                    state.calibration_started = false;
                    state.sampling = SamplingStatus::default();
                    state.fault = None;
                    calibration = None;
                    match reset_result {
                        Some(Ok(())) => {
                            let now = Instant::now();
                            restart_connection = Some((now + Duration::from_secs(15), now + Duration::from_millis(500), RuntimeSettings { mode: state.mode }));
                            restart_error = "设备未恢复通信。".into();
                            log(&mut state, EventLevel::Info, format!("{reset_label}指令已发送，正在自动重连"));
                        }
                        Some(Err(error)) => log(&mut state, EventLevel::Error, error),
                        None => log(
                            &mut state,
                            EventLevel::Info,
                            crate::tr!("runtime.disconnected_log"),
                        ),
                    }
                }
                AppCommand::Commission(action) => {
                    if state.parameters.writing {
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
                        let report = device.observe();
                        state.commissioning = report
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
                        if action == CommissioningAction::OutputZero
                            && !report.is_some_and(|report| report.valid & 2 != 0)
                        {
                            log(&mut state, EventLevel::Error, "位置反馈无效，无法标零。请检查编码器状态。");
                            continue;
                        }
                        if let Err(error) = device.commission(action) {
                            log(&mut state, EventLevel::Error, error);
                            continue;
                        }
                        if action.requires_completion() {
                            prior_calibration_error = report.map_or(0, |r| r.calibration_error);
                            state.state = DeviceState::Calibrating;
                            state.calibration_progress = 0.0;
                            state.active_calibration = Some(action);
                            calibration = Some(Instant::now());
                            state.calibration_started = false;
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
                    if state.parameters.writing {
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
                        if let Err(error) = device.set_feedforward(state.mode, state.feedforward) {
                            log(&mut state, EventLevel::Error, error);
                            continue;
                        }
                        output_requested = true;
                        enable_deadline = Some(Instant::now() + ENABLE_CONFIRM_TIMEOUT);
                        journal.output(true, state.mode, state.target);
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
                    state.waveform = None;
                    waveform_started = None;
                    output_requested = false;
                    enable_deadline = None;
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                    state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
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
                AppCommand::SetSensorless(enabled) => {
                    if !matches!(state.state, DeviceState::Connected | DeviceState::Ready | DeviceState::Fault)
                        || state.parameters.writing || output_requested || calibration.is_some() || sound.is_some() {
                        log(&mut state, EventLevel::Warning, "请先失能并结束当前操作。" );
                        continue;
                    }
                    match device.set_sensorless(enabled) {
                        Ok(()) => {
                            state.sensorless = enabled;
                            state.target = 0.0;
                            state.feedforward = MotionFeedforward::default();
                            log(&mut state, EventLevel::Success, if enabled { "已切换无感。" } else { "已切换有感。" });
                        }
                        Err(error) => log(&mut state, EventLevel::Error, error),
                    }
                }
                AppCommand::SetMode(mode) => {
                    if !state.control_modes.supports(mode) {
                        log(&mut state, EventLevel::Warning, "设备未提供此控制模式。");
                        continue;
                    }
                    if mode == state.mode {
                        continue;
                    }
                    if !matches!(
                        state.state,
                        DeviceState::Connected | DeviceState::Ready | DeviceState::Enabled
                    ) || state.parameters.writing
                        || calibration.is_some()
                    {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请先结束校准或参数操作并清除故障。",
                        );
                        continue;
                    }
                    if sound.is_some() {
                        if matches!(mode, ControlMode::If | ControlMode::Vf | ControlMode::Asc | ControlMode::Hm) {
                            log(&mut state, EventLevel::Warning, format!("{} 模式不支持 MIDI，请先停止播放。", mode.label()));
                            continue;
                        }
                        if let Err(error) = device.set_sound(None) {
                            sound = None;
                            output_requested = false;
                            enable_deadline = None;
                            stop_sound(&mut *device, &mut state, &mut journal);
                            log(&mut state, EventLevel::Error, error);
                            continue;
                        }
                        if let Some((_, _, previous)) = &mut sound { *previous = Instant::now(); }
                        if let Some(status) = &mut state.sound { status.frequency_hz = 0.0; }
                    }
                    state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                    state.waveform = None;
                    waveform_started = None;
                    mode_switch = Some((
                        mode,
                        output_requested || state.state == DeviceState::Enabled,
                        Instant::now(),
                        None,
                    ));
                    state.mode_switching = true;
                    output_requested = false;
                    enable_deadline = None;
                    if state.state == DeviceState::Enabled {
                        state.state = DeviceState::Ready;
                    }
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                }
                AppCommand::SetFeedforward(value) => {
                    if !matches!(state.state, DeviceState::Connected | DeviceState::Ready | DeviceState::Enabled) || !state.control_modes.supports(state.mode) {
                        log(&mut state, EventLevel::Warning, "设备尚未就绪。");
                        continue;
                    }
                    if let Err(error) = value.validate(state.mode).and_then(|_| device.set_feedforward(state.mode, value)) {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    state.feedforward = value;
                    device.set_output(output_requested, state.mode, state.target);
                }
                AppCommand::SetTarget(value) | AppCommand::SetMotionTarget { target: value, .. } => {
                    if !state.mode.has_target() {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "此模式通过启用/失能控制，没有数值给定。",
                        );
                        continue;
                    }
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
                    if let Err(error) = requested_feedforward.validate(state.mode).and_then(|_| device.set_feedforward(state.mode, requested_feedforward)) {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    state.feedforward = requested_feedforward;
                    if state.waveform.take().is_some() {
                        waveform_started = None;
                        log(&mut state, EventLevel::Info, "波形已停止，已切换为手动。");
                    }
                    state.target = value;
                    journal.output(output_requested, state.mode, value);
                    device.set_output(output_requested, state.mode, value);
                    let message = if state.mode.effort_target() {
                        format!(
                            "{} 给定已发送：{value:.2} {}",
                            state.mode.label(),
                            state.control_modes.effort_unit()
                        )
                    } else {
                        display_units.target_message(state.mode, value)
                    };
                    log(&mut state, EventLevel::Success, message);
                }
                AppCommand::StartSound(playback) => {
                    if playback.injection.code() != 0 && !device.sound_options_supported() {
                        log(&mut state, EventLevel::Warning, "当前固件仅支持 d 轴正弦注入。");
                        continue;
                    }
                    if !matches!(state.state, DeviceState::Ready | DeviceState::Enabled) || state.parameters.writing
                        || state.waveform.is_some() || !device.sound_supported()
                        || sound.is_some() || !state.control_modes.supports(state.mode)
                        || matches!(state.mode, ControlMode::If | ControlMode::Vf | ControlMode::Asc | ControlMode::Hm)
                    {
                        log(&mut state, EventLevel::Warning, "请等待设备就绪，选择闭环控制模式并停止波形给定。");
                        continue;
                    }
                    if let Err(error) = playback.validate() {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    if playback.amplitude_a > state.sound_amplitude_limit() {
                        let limit = state.sound_amplitude_limit();
                        log(&mut state, EventLevel::Error, format!("MIDI 幅值不能超过当前电流上限 {limit:.2} A。"));
                        continue;
                    }
                    let enabled = state.state == DeviceState::Enabled;
                    let position = state.telemetry.position_rad.filter(|value| value.is_finite());
                    if !enabled && state.mode.position_target() && position.is_none() {
                        log(&mut state, EventLevel::Warning, "位置反馈无效，无法保持当前位置播放 MIDI。");
                        continue;
                    }
                    if let Err(error) = device.set_sound(None).and_then(|_| {
                        if enabled { Ok(()) } else { device.set_feedforward(state.mode, MotionFeedforward::default()) }
                    }) {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    if !enabled {
                        state.feedforward = MotionFeedforward::default();
                        state.target = if state.mode.position_target() { position.unwrap() } else { 0.0 };
                    }
                    output_requested = true;
                    enable_deadline = (state.state != DeviceState::Enabled)
                        .then(|| Instant::now() + ENABLE_CONFIRM_TIMEOUT);
                    journal.output(true, state.mode, state.target);
                    device.set_output(true, state.mode, state.target);
                    state.sound = Some(crate::sound::Status { name: playback.name.clone(),
                        injection: playback.injection,
                        duration_us: if device.sound_synthesis_supported() { playback.duration_us() } else { playback.track.duration_us }, rate: playback.rate,
                        amplitude_a: playback.amplitude_a,
                        volume: playback.volume, transpose: playback.transpose, ..Default::default() });
                    log(&mut state, EventLevel::Info, format!("播放 MIDI：{} · {}", playback.name, playback.track.name));
                    sound_packet = 0;
                    sound = Some((playback, 0.0, Instant::now()));
                }
                AppCommand::SeekSound(position_us) => {
                    let Some((playback, elapsed, previous)) = &mut sound else { continue; };
                    let position_us = position_us.min(playback.track.duration_us);
                    *elapsed = position_us as f64;
                    *previous = Instant::now();
                    let finished = position_us == playback.track.duration_us;
                    if let Some(status) = &mut state.sound {
                        status.elapsed_us = position_us;
                        status.frequency_hz = 0.0;
                    }
                    let result = device.set_sound(None);
                    if finished || result.is_err() {
                        mode_switch = None;
                        state.mode_switching = false;
                        sound = None;
                        output_requested = false;
                        enable_deadline = None;
                        stop_sound(&mut *device, &mut state, &mut journal);
                        match result {
                            Ok(()) => log(&mut state, EventLevel::Success, "播放完成，输出已失能。"),
                            Err(error) => log(&mut state, EventLevel::Error, error),
                        }
                    }
                }
                AppCommand::SetSoundAmplitude(amplitude_a) => {
                    let limit = state.sound_amplitude_limit();
                    if !amplitude_a.is_finite() || amplitude_a < 0.01 || amplitude_a > limit {
                        log(&mut state, EventLevel::Error, format!("电流幅值应为 0.01～{limit:.2} A。"));
                        continue;
                    }
                    if let Some((playback, _, _)) = &mut sound { playback.amplitude_a = amplitude_a; }
                    if let Some(status) = &mut state.sound { status.amplitude_a = amplitude_a; }
                }
                AppCommand::SetSoundPaused(paused) => {
                    if let Some((_, _, previous)) = &mut sound { *previous = Instant::now(); }
                    if let Some(status) = &mut state.sound {
                        status.paused = paused;
                        if paused { status.frequency_hz = 0.0; }
                    }
                    if paused && sound.is_some() && let Err(error) = device.set_sound(None) {
                        mode_switch = None;
                        state.mode_switching = false;
                        sound = None;
                        output_requested = false;
                        enable_deadline = None;
                        stop_sound(&mut *device, &mut state, &mut journal);
                        log(&mut state, EventLevel::Error, error);
                    }
                }
                AppCommand::SetSoundSynthesis(settings) => {
                    if let Err(error) = settings.validate() {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    if !device.sound_synthesis_supported() { continue; }
                    if let Some((playback, _, _)) = &mut sound {
                        playback.synthesis = settings;
                        if let Some(status) = &mut state.sound { status.duration_us = playback.duration_us(); }
                    }
                }
                AppCommand::SetSoundInjection(injection) => {
                    if injection.code() != 0 && !device.sound_options_supported() {
                        log(&mut state, EventLevel::Warning, "当前固件仅支持 d 轴正弦注入。");
                        continue;
                    }
                    if let Some((playback, _, _)) = &mut sound { playback.injection = injection; }
                    if let Some(status) = &mut state.sound { status.injection = injection; }
                }
                AppCommand::SetSoundRate(rate) => {
                    if !rate.is_finite() || !(0.25..=4.0).contains(&rate) {
                        log(&mut state, EventLevel::Error, "倍速应为 0.25～4。" );
                        continue;
                    }
                    if let Some((playback, elapsed, previous)) = &mut sound {
                        let now = Instant::now();
                        if state.state == DeviceState::Enabled && !state.sound.as_ref().is_some_and(|s| s.paused) {
                            *elapsed += now.duration_since(*previous).as_secs_f64() * 1_000_000.0 * playback.rate;
                        }
                        *previous = now;
                        playback.rate = rate;
                    }
                    if let Some(status) = &mut state.sound { status.rate = rate; }
                }
                AppCommand::SetSoundVolume(volume) => {
                    if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
                        log(&mut state, EventLevel::Error, "音量应为 0%～100%。");
                        continue;
                    }
                    if let Some((playback, _, _)) = &mut sound { playback.volume = volume; }
                    if let Some(status) = &mut state.sound { status.volume = volume; }
                }
                AppCommand::SetSoundTranspose(transpose) => {
                    if let Some((playback, _, _)) = &mut sound {
                        if let Err(error) = playback.set_transpose(transpose) {
                            log(&mut state, EventLevel::Error, error);
                            continue;
                        }
                        if let Some(status) = &mut state.sound { status.transpose = transpose; }
                    }
                }
                AppCommand::StopSound => {
                    if sound.take().is_some() {
                        output_requested = false;
                        enable_deadline = None;
                        stop_sound(&mut *device, &mut state, &mut journal);
                        log(&mut state, EventLevel::Info, "MIDI 已停止，输出已失能。");
                    }
                }
                AppCommand::StartWaveform(config) => {
                    if state.state != DeviceState::Enabled
                        || !output_requested
                        || state.parameters.writing
                        || !state.control_modes.supports(state.mode)
                    {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请先使能并等待参数操作完成，再开始波形。",
                        );
                        continue;
                    }
                    if state.waveform.is_some() {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            "请先停止当前波形，再开始新的波形。",
                        );
                        continue;
                    }
                    if let Err(error) = config.validate() {
                        log(&mut state, EventLevel::Error, error);
                        continue;
                    }
                    if !state.mode.has_target() {
                        log(&mut state, EventLevel::Error, "此模式没有波形给定。");
                        continue;
                    }
                    let (scale, unit) = if state.mode.speed_target() {
                        (display_units.speed.scale(), display_units.speed.label())
                    } else {
                        (1.0, state.mode.target_unit(state.control_modes))
                    };
                    let message = format!(
                        "{}开始：幅值 {:.3} {unit}，偏置 {:.3} {unit}，频率 {:.3} Hz。",
                        config.shape.label(),
                        config.amplitude * scale,
                        config.offset * scale,
                        config.frequency_hz
                    );
                    state.waveform = Some(crate::waveform::Status {
                        config,
                        elapsed_s: 0.0,
                        value: 0.0,
                        updates: 0,
                        actual_update_hz: 0.0,
                    });
                    waveform_started = Some(Instant::now());
                    log(&mut state, EventLevel::Success, message);
                }
                AppCommand::StopWaveform => {
                    if state.waveform.take().is_some() {
                        waveform_started = None;
                        state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                        journal.output(output_requested, state.mode, 0.0);
                        device.set_output(output_requested, state.mode, 0.0);
                        log(&mut state, EventLevel::Info, "波形已停止，给定已归零。");
                    }
                }
                AppCommand::ResetFault => {
                    if state.state == DeviceState::Fault
                        || (matches!(state.state, DeviceState::Connected | DeviceState::Ready)
                            && state.fault.is_some())
                    {
                        device.reset_fault();
                        output_requested = false;
                        enable_deadline = None;
                        log(
                            &mut state,
                            EventLevel::Info,
                            "已发送清除故障请求。",
                        );
                    }
                }
            }
        }
        if mode_switch.is_some_and(|(_, _, started, _)| started.elapsed() >= ENABLE_CONFIRM_TIMEOUT)
        {
            mode_switch = None;
            state.mode_switching = false;
            log(
                &mut state,
                EventLevel::Error,
                "设备未确认模式切换，输出保持失能。",
            );
        }
        if let Some(at) = calibration {
            let mut outcome = None;
            let report = device.observe();
            if let Some(report) = report {
                state.calibration_started |= report.calibrating;
                state.calibration_progress = report.calibration_progress;
                if report.calibration_error == 0 {
                    prior_calibration_error = 0;
                }
                if report.calibration_error != 0
                    && (state.calibration_started
                        || report.calibration_error != prior_calibration_error)
                {
                    outcome = Some(Err((report.calibration_error, report.faults)));
                } else if state.calibration_started
                    && !report.calibrating
                    && (report.calibration_progress >= 1.0
                        || (matches!(state.active_calibration, Some(CommissioningAction::ElectricalZero | CommissioningAction::OriginalEncoder))
                            && report.calibrated && report.faults == 0))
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
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                    state.calibration_progress = 0.0;
                    state.state = DeviceState::Fault;
                    let message = crate::diagnostics::calibration_failure_with_faults(code, faults);
                    state.fault = Some(crate::diagnostics::split(&message).0.to_owned());
                    log(&mut state, EventLevel::Error, message);
                }
                None if (!state.calibration_started
                    && at.elapsed() > CALIBRATION_START_TIMEOUT)
                    || (state.calibration_started && report.is_some_and(|r| !r.calibrating))
                    || at.elapsed()
                        > state
                            .active_calibration
                            .unwrap_or(CommissioningAction::ElectricalZero)
                            .timeout() =>
                {
                    let summary = if !state.calibration_started {
                        "设备未确认校准启动，已取消本次请求。"
                    } else if report.is_some_and(|r| !r.calibrating) {
                        "校准已停止，但设备未报告完成。"
                    } else {
                        crate::tr!("runtime.calibration_timeout")
                    };
                    output_requested = false;
                    enable_deadline = None;
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                    calibration = None;
                    state.calibration_progress = 0.0;
                    state.state = DeviceState::Connected;
                    log(
                        &mut state,
                        EventLevel::Error,
                        crate::diagnostics::message(
                            summary,
                            "请检查驱动器状态后重新发起校准。",
                            report.map_or_else(
                                || "设备未提供校准反馈。".into(),
                                |r| format!(
                                    "状态字 0x{:04X}，反馈标志 0x{:02X}，故障 0x{:08X}；校准运行 {}，进度 {:.1}%。",
                                    r.statusword, r.valid, r.faults, r.calibrating,
                                    r.calibration_progress * 100.0
                                ),
                            ),
                        ),
                    );
                }
                None => {}
            }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64().min(0.1);
        last = now;
        state.sensorless_supported = device.sensorless_supported();
        state.sensorless = device.sensorless();
        state.sound_supported = device.sound_supported();
        state.sound_options_supported = device.sound_options_supported();
        state.sound_synthesis_supported = device.sound_synthesis_supported();
        let sound_waiting = sound.is_some()
            && ((state.mode_switching && matches!(state.state, DeviceState::Ready | DeviceState::Enabled))
                || (state.state == DeviceState::Ready && output_requested
                    && enable_deadline.is_some_and(|deadline| now < deadline)));
        if sound_waiting {
            if let Some((_, _, previous)) = &mut sound { *previous = now; }
        } else if sound.is_some() && (state.state != DeviceState::Enabled || !output_requested) {
            sound = None;
            let enable_timed_out = enable_deadline.is_some_and(|deadline| now >= deadline);
            output_requested = false;
            enable_deadline = None;
            stop_sound(&mut *device, &mut state, &mut journal);
            if enable_timed_out { log(&mut state, EventLevel::Error, "设备未确认使能，已取消播放并失能。"); }
        }
        let sound_paused = state.sound.as_ref().is_some_and(|status| status.paused);
        if sound_paused && let Some((_, _, previous)) = &mut sound { *previous = now; }
        sampling.set_batch_interval(device.sampling_poll_interval());
        sampling.set_control_rate(
            state.waveform.as_ref().map(|wave| wave.config.update_hz)
                .or_else(|| sound.as_ref().map(|_| crate::sound::UPDATE_HZ as u32)),
            now,
        );
        if state.state != DeviceState::Disconnected && sampling.poll_due(now) {
            if sound.is_some() && !sound_waiting && !sound_paused && sampling.control_due(now) {
                let (playback, elapsed, previous) = sound.as_mut().unwrap();
                *elapsed += now.duration_since(*previous).as_secs_f64() * 1_000_000.0 * playback.rate;
                *previous = now;
                let tone = if device.sound_synthesis_supported() {
                    let tone = playback.packet_at(*elapsed as u64, sound_packet);
                    sound_packet = sound_packet.wrapping_add(1);
                    tone
                } else { playback.tone_at(*elapsed as u64) };
                if let Some(status) = &mut state.sound {
                    status.elapsed_us = (*elapsed as u64).min(status.duration_us);
                    status.frequency_hz = playback.tone_at(*elapsed as u64).map_or(0.0, |tone| tone.frequency_hz);
                }
                let result = device.set_sound(tone);
                if tone.is_none() || result.is_err() {
                    sound = None;
                    output_requested = false;
                    enable_deadline = None;
                    stop_sound(&mut *device, &mut state, &mut journal);
                    match result {
                        Ok(()) => log(&mut state, EventLevel::Success, "播放完成，输出已失能。"),
                        Err(error) => log(&mut state, EventLevel::Error, error),
                    }
                }
            }
            if let (Some(wave), Some(started)) = (&mut state.waveform, waveform_started) {
                wave.elapsed_s = now.duration_since(started).as_secs_f64();
                if let Some(value) = wave.config.value_at(wave.elapsed_s) {
                    if sampling.control_due(now) {
                        wave.value = value;
                        wave.updates += 1;
                        wave.actual_update_hz = wave.updates as f64 / wave.elapsed_s.max(0.001);
                        state.target = value;
                        journal.output(output_requested, state.mode, value);
                        device.set_output(output_requested, state.mode, value);
                    }
                } else {
                    let finish = wave.config.finish;
                    state.target = if finish == crate::waveform::Finish::Hold {
                        wave.value
                    } else {
                        0.0
                    };
                    if finish == crate::waveform::Finish::Disable {
                        output_requested = false;
                        enable_deadline = None;
                        state.state = DeviceState::Ready;
                    }
                    journal.output(output_requested, state.mode, state.target);
                    device.set_output(output_requested, state.mode, state.target);
                    state.waveform = None;
                    waveform_started = None;
                    log(
                        &mut state,
                        EventLevel::Success,
                        format!("波形已完成，{}。", finish.label()),
                    );
                }
            }
            let sample = device.poll(dt);
            let display_dropped = state.sampling.display_dropped;
            state.sampling = device.sampling_status();
            state.sampling.display_dropped = display_dropped;
            let batch = device.take_sample_batch();
            let streaming = batch.is_some();
            if let Some(error) = device.take_error() {
                mode_switch = None;
                state.mode_switching = false;
                state.waveform = None;
                waveform_started = None;
                journal.output(false, state.mode, 0.0);
                device.set_output(false, state.mode, 0.0);
                device.disconnect();
                state.state = DeviceState::Disconnected;
                state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                state.telemetry = Sample::default();
                state.fault = None;
                state.calibration_progress = 0.0;
                state.commissioning = CommissioningCapabilities::default();
                state.control_modes = ControlModes::default();
                state.active_calibration = None;
                state.calibration_started = false;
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
                journal.publish(&state, device.observe());
                *shared.lock().unwrap() = state.clone();
                thread::sleep(Duration::from_millis(10));
                continue;
            }
            if let Some(batch) = batch {
                let mut queue = samples.lock().unwrap();
                for mut sample in batch {
                    sample.time = sample
                        .captured_at
                        .unwrap_or_else(Instant::now)
                        .saturating_duration_since(start)
                        .as_secs_f64();
                    sample.session = session;
                    journal.sample(sample.clone());
                    if let Some(sink) = &mut recorder
                        && let Err(error) = sink.record(sample.clone())
                    {
                        log(&mut state, EventLevel::Error, error);
                        recorder = None;
                    }
                    if queue.len() >= MAX_SAMPLE_RATE_HZ as usize * 2 {
                        queue.pop_front();
                        state.sampling.display_dropped += 1;
                    }
                    queue.push_back(sample);
                }
            }
            let Some(mut sample) = sample else {
                journal.publish(&state, device.observe());
                *shared.lock().unwrap() = state.clone();
                waiter.wait(sampling.wait(Instant::now()));
                continue;
            };
            sample.time = start.elapsed().as_secs_f64();
            sample.captured_at.get_or_insert_with(Instant::now);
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
            let record_sample = !streaming && sampling.record_due(Instant::now());
            if record_sample {
                journal.sample(sample.clone());
            }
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
                if state.state == DeviceState::Fault && hard_faults == 0
                    && (report.faults == FAULT_ELECTRICAL_OFFSET
                        || !matches!(report.statusword & STATUSWORD_STATE_MASK, 8 | 15))
                    && !operation_enabled
                {
                    state.fault = None;
                    state.state = DeviceState::Connected;
                    log(&mut state, EventLevel::Success, if report.faults == 0 {
                        "故障已解除。"
                    } else {
                        "运行故障已解除，等待校准。"
                    });
                }
                if hard_faults != 0 && state.state != DeviceState::Fault {
                    output_requested = false;
                    enable_deadline = None;
                    journal.output(false, state.mode, 0.0);
                    device.set_output(false, state.mode, 0.0);
                    state.state = DeviceState::Fault;
                    let message = if let Some(message) = device.fault_message() {
                        message
                    } else if calibration.is_some() && report.calibration_error != 0 {
                        crate::diagnostics::calibration_failure_with_faults(
                            report.calibration_error,
                            report.faults,
                        )
                    } else {
                        crate::diagnostics::drive_fault_with_calibration(
                            report.faults,
                            report.calibration_error,
                        )
                    };
                    state.fault = Some(crate::diagnostics::split(&message).0.to_owned());
                    state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                    calibration = None;
                    state.calibration_progress = 0.0;
                    log(&mut state, EventLevel::Error, message);
                } else if state.state == DeviceState::Fault
                    && report.calibration_error != 0
                    && report.calibration_error != reported_calibration_error
                    && crate::diagnostics::gongwang_calibration_reason(report.calibration_error)
                        .is_some()
                {
                    let message = crate::diagnostics::calibration_failure_with_faults(
                        report.calibration_error,
                        report.faults,
                    );
                    state.fault = Some(message.clone());
                    log(&mut state, EventLevel::Error, message);
                } else if state.state != DeviceState::Fault {
                    state.fault = (report.faults != 0).then(|| {
                        device.fault_message().unwrap_or_else(|| crate::diagnostics::drive_fault_with_calibration(
                            report.faults,
                            report.calibration_error,
                        ))
                    });
                    if report.faults != reported_faults
                        && let Some(message) = state.fault.clone()
                    {
                        log(&mut state, EventLevel::Error, message);
                    }
                    if report.faults == FAULT_ELECTRICAL_OFFSET
                        && matches!(state.state, DeviceState::Ready | DeviceState::Enabled)
                    {
                        output_requested = false;
                        enable_deadline = None;
                        journal.output(false, state.mode, 0.0);
                        device.set_output(false, state.mode, 0.0);
                        state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
                        state.state = DeviceState::Connected;
                    }
                    if state.state == DeviceState::Connected
                        && !output_requested
                        && !operation_enabled
                        && (report.calibrated || !device.calibration_status_supported())
                        && !report.calibrating
                        && report.faults == 0
                    {
                        state.state = DeviceState::Ready;
                        if device.calibration_status_supported() {
                            capture_calibration(&mut *device, &mut state, calibration_store.as_deref());
                        }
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
                        journal.output(false, state.mode, 0.0);
                        device.set_output(false, state.mode, 0.0);
                        state.target = 0.0;
                    state.feedforward = MotionFeedforward::default();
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
                        journal.output(false, state.mode, 0.0);
                        device.set_output(false, state.mode, 0.0);
                        let status = format!("{:04X}", report.statusword);
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.enable_not_confirmed", status = status),
                        );
                    }
                }
                reported_faults = report.faults;
                reported_calibration_error = report.calibration_error;
            }
            if let Some((mode, resume, started, accepted_target)) = mode_switch {
                if matches!(state.state, DeviceState::Disconnected | DeviceState::Fault) {
                    mode_switch = None;
                } else if started.elapsed() >= ENABLE_CONFIRM_TIMEOUT {
                    mode_switch = None;
                    log(
                        &mut state,
                        EventLevel::Error,
                        "设备未确认失能，模式切换已取消。",
                    );
                } else if device.observe().is_some_and(|report| {
                    matches!(
                        report.statusword & STATUSWORD_STATE_MASK,
                        0x40 | 0x21 | 0x23
                    ) && !report.calibrating
                        && (report.faults == 0
                            || (!resume && report.faults == FAULT_ELECTRICAL_OFFSET))
                }) {
                    if let Some(target) = accepted_target {
                        mode_switch = None;
                        let target = if mode.position_target() {
                            sample.position_rad.filter(|value| value.is_finite())
                        } else {
                            Some(target)
                        };
                        if let Some(target) = target {
                            state.target = target;
                            output_requested = resume;
                            enable_deadline =
                                resume.then(|| Instant::now() + ENABLE_CONFIRM_TIMEOUT);
                            journal.output(resume, mode, target);
                            device.set_output(resume, mode, target);
                        } else {
                            log(
                                &mut state,
                                EventLevel::Error,
                                "位置反馈无效，输出保持失能。",
                            );
                        }
                    } else {
                        let target = if resume && mode.position_target() {
                            sample
                                .position_rad
                                .filter(|value| value.is_finite())
                                .ok_or_else(|| {
                                    "位置反馈无效，模式切换已取消，输出保持失能。".to_owned()
                                })
                        } else {
                            Ok(0.0)
                        };
                        match target.and_then(|target| {
                            device.set_mode(mode)?;
                            if resume
                                && !device
                                    .observe()
                                    .is_some_and(|report| report.faults == 0 && !report.calibrating)
                            {
                                return Err("新模式未就绪，输出保持失能。".into());
                            }
                            Ok(target)
                        }) {
                            Ok(target) => {
                                state.mode = mode;
                                state.target = target;
                                journal.output(false, mode, target);
                                device.set_output(false, mode, target);
                                mode_switch =
                                    resume.then(|| (mode, resume, Instant::now(), Some(target)));
                                log(
                                    &mut state,
                                    EventLevel::Success,
                                    if resume && mode.position_target() {
                                        "控制模式已切换，位置给定设为当前位置。"
                                    } else {
                                        "控制模式已切换，目标已归零。"
                                    },
                                );
                            }
                            Err(error) => {
                                mode_switch = None;
                                log(&mut state, EventLevel::Error, error);
                            }
                        }
                    }
                }
                state.mode_switching = mode_switch.is_some();
            }
            if record_sample {
                let mut queue = samples.lock().unwrap();
                if queue.len() >= 6000 {
                    queue.pop_front();
                }
                queue.push_back(sample);
            }
        }
        if state.state != DeviceState::Enabled
            && state.waveform.take_if(|_| !output_requested).is_some()
        {
            waveform_started = None;
            log(&mut state, EventLevel::Info, "波形已停止。");
        }
        if state.state == DeviceState::Disconnected {
            state.parameters = crate::ParameterSnapshot::default();
            if state.driver_diagnostics.updated.is_some() {
                state.driver_diagnostics.error = Some("设备已断开，显示最后一次统计。".into());
            }
        } else {
            state.driver_diagnostics = device.driver_diagnostics();
            let parameters = device.parameter_snapshot();
            if parameters.operation > 0 {
                state.parameters = parameters;
            }
            if let Some(error) = &parameter_error {
                state.parameters.error = Some(error.clone());
            }
        }
        if state.state != DeviceState::Calibrating {
            state.active_calibration = None;
            state.calibration_started = false;
        }
        journal.publish(&state, device.observe());
        *shared.lock().unwrap() = state.clone();
        waiter.wait(if state.state == DeviceState::Disconnected {
            Duration::from_millis(10)
        } else {
            sampling.wait(Instant::now())
        });
    }
    journal.output(false, state.mode, 0.0);
    device.set_output(false, state.mode, 0.0);
    device.disconnect();
    state.state = DeviceState::Disconnected;
    journal.publish(&state, None);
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
            format!("读取校准备份失败：{error}"),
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
