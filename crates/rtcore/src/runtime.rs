use crate::{ControlMode, Project, Severity, validate};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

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
            Self::Enabled => crate::tr!("runtime.simulated_output_enabled"),
            Self::Fault => crate::tr!("runtime.fault_latched"),
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub session: u64,
    pub time: f64,
    pub iq_a: f64,
    pub speed_rpm: f64,
    pub target_rpm: f64,
    pub bus_v: f64,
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
    pub state: DeviceState,
    pub source: String,
    pub config_digest: String,
    pub mode: ControlMode,
    pub target: f64,
    pub telemetry: Sample,
    pub fault: Option<String>,
    pub logs: VecDeque<RuntimeEvent>,
    pub sequence: u64,
    pub calibration_progress: f32,
}
impl Default for RuntimeSnapshot {
    fn default() -> Self {
        Self {
            state: DeviceState::Disconnected,
            source: String::new(),
            config_digest: String::new(),
            mode: ControlMode::Speed,
            target: 0.0,
            telemetry: Sample::default(),
            fault: None,
            logs: VecDeque::new(),
            sequence: 0,
            calibration_progress: 0.0,
        }
    }
}

pub trait DevicePort: Send + 'static {
    fn connect(&mut self, project: &Project) -> Result<(), String>;
    fn disconnect(&mut self);
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64);
    fn poll(&mut self, dt: f64) -> Sample;
}
pub enum AppCommand {
    Connect(Box<Project>),
    Disconnect,
    Calibrate,
    Enable,
    Disable,
    SetTarget(f64),
    InjectFault,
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
        self.tx
            .try_send(cmd)
            .map_err(|_| crate::tr!("runtime.queue_busy").into())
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
    let mut config: Option<Project> = None;
    let mut calibration: Option<Instant> = None;
    let mut last = Instant::now();
    let mut start = Instant::now();
    let mut session = 0;
    let mut running = true;
    while running {
        for _ in 0..32 {
            let Ok(command) = rx.try_recv() else { break };
            match command {
                AppCommand::Shutdown => {
                    running = false;
                    break;
                }
                AppCommand::Connect(project) => {
                    if state.state != DeviceState::Disconnected {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.disconnect_first"),
                        );
                        continue;
                    }
                    if validate(&project)
                        .iter()
                        .any(|i| i.severity == Severity::Error)
                    {
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.connection_rejected"),
                        );
                        continue;
                    }
                    match device.connect(&project) {
                        Ok(()) => {
                            state.state = DeviceState::Connected;
                            state.config_digest = project.digest();
                            state.mode = project.control.mode;
                            state.fault = None;
                            state.target = 0.0;
                            state.calibration_progress = 0.0;
                            config = Some(*project);
                            start = Instant::now();
                            session += 1;
                            samples.lock().unwrap().clear();
                            log(
                                &mut state,
                                EventLevel::Success,
                                crate::tr!("runtime.connected_log"),
                            );
                        }
                        Err(e) => log(&mut state, EventLevel::Error, e),
                    }
                }
                AppCommand::Disconnect => {
                    device.set_output(false, state.mode, 0.0);
                    device.disconnect();
                    state.state = DeviceState::Disconnected;
                    state.target = 0.0;
                    state.telemetry = Sample::default();
                    calibration = None;
                    config = None;
                    log(
                        &mut state,
                        EventLevel::Info,
                        crate::tr!("runtime.disconnected_log"),
                    );
                }
                AppCommand::Calibrate => {
                    if matches!(state.state, DeviceState::Connected | DeviceState::Ready) {
                        state.state = DeviceState::Calibrating;
                        state.calibration_progress = 0.0;
                        calibration = Some(Instant::now());
                        log(
                            &mut state,
                            EventLevel::Info,
                            crate::tr!("runtime.calibration_started"),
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
                    if state.state == DeviceState::Ready {
                        state.state = DeviceState::Enabled;
                        device.set_output(true, state.mode, state.target);
                        log(
                            &mut state,
                            EventLevel::Success,
                            crate::tr!("runtime.output_enabled_log"),
                        );
                    } else {
                        log(
                            &mut state,
                            EventLevel::Warning,
                            crate::tr!("runtime.enable_rejected"),
                        );
                    }
                }
                AppCommand::Disable => {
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
                AppCommand::SetTarget(value) => {
                    let limit = config
                        .as_ref()
                        .map(|p| {
                            if state.mode == ControlMode::Speed {
                                p.motor.max_speed_rpm
                            } else {
                                p.control.iq_limit_a
                            }
                        })
                        .unwrap_or(0.0);
                    if !matches!(state.state, DeviceState::Ready | DeviceState::Enabled)
                        || !value.is_finite()
                        || value.abs() > limit
                    {
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.target_rejected"),
                        );
                        continue;
                    }
                    state.target = value;
                    device.set_output(state.state == DeviceState::Enabled, state.mode, value);
                    log(
                        &mut state,
                        EventLevel::Success,
                        crate::tr!("runtime.target_accepted", value = format!("{:.2}", value)),
                    );
                }
                AppCommand::InjectFault => {
                    if state.state != DeviceState::Disconnected {
                        device.set_output(false, state.mode, 0.0);
                        state.state = DeviceState::Fault;
                        state.target = 0.0;
                        state.fault = Some(crate::tr!("runtime.simulated_overcurrent").into());
                        calibration = None;
                        log(
                            &mut state,
                            EventLevel::Error,
                            crate::tr!("runtime.overcurrent_injected"),
                        );
                    }
                }
                AppCommand::ResetFault => {
                    if state.state == DeviceState::Fault {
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
            let progress = (at.elapsed().as_secs_f32() / 1.5).min(1.0);
            state.calibration_progress = progress;
            if progress >= 1.0 {
                calibration = None;
                state.state = DeviceState::Ready;
                log(
                    &mut state,
                    EventLevel::Success,
                    crate::tr!("runtime.calibration_completed"),
                );
            }
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64().min(0.1);
        last = now;
        if state.state != DeviceState::Disconnected {
            let mut sample = device.poll(dt);
            sample.time = start.elapsed().as_secs_f64();
            sample.session = session;
            state.telemetry = sample;
            let mut queue = samples.lock().unwrap();
            if queue.len() >= 6000 {
                queue.pop_front();
            }
            queue.push_back(sample);
        }
        *shared.lock().unwrap() = state.clone();
        thread::sleep(Duration::from_millis(10));
    }
    device.set_output(false, state.mode, 0.0);
    device.disconnect();
}
