mod backend;
mod capture;
mod firmware;
use super::telemetry::{self, Decoder, Mapping};
use crate::ethercat::profile::{Action, ControlMode, Kind, Profile};
use crate::ethercat::{DeviceDescription, Layout, Master, Slave, foe, update};
use backend::Bus;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub connected: bool,
    pub running: bool,
    pub busy: bool,
    pub slaves: Vec<Slave>,
    pub selected: u16,
    pub rx: Layout,
    pub tx: Layout,
    pub outputs: Vec<u8>,
    pub output_revision: u64,
    pub inputs: Vec<u8>,
    pub cycles: u64,
    pub exchange_stats: super::master::ExchangeStats,
    pub cycle_us: u32,
    pub notice_id: u64,
    pub message: String,
    pub error: bool,
    pub sdo_value: Vec<u8>,
    pub sdo_revision: u64,
    pub progress: Option<foe::Progress>,
    pub firmware_sha256: Option<String>,
    pub update: Option<update::Receipt>,
    pub profile: Kind,
    pub telemetry: rtcore::Sample,
    pub mappings: Vec<Mapping>,
    pub recording_error: Option<String>,
}
pub enum Command {
    Runtime(super::device::Request, SyncSender<Result<u64, String>>),
    Scan(String),
    Disconnect,
    Start {
        slave: u16,
        description: DeviceDescription,
        cycle_us: u32,
        dc: bool,
    },
    Stop,
    Outputs(Vec<(usize, String)>),
    Read {
        slave: u16,
        index: u16,
        sub: u8,
    },
    Write {
        slave: u16,
        index: u16,
        sub: u8,
        data: Vec<u8>,
    },
    Drive(Action),
    EnableControl(ControlMode),
    Target(f64),
    SetTelemetry(Vec<Mapping>),
    Update {
        interface: String,
        expected: Slave,
        topology: Vec<Slave>,
        path: PathBuf,
        expected_sha256: String,
        options: foe::Options,
    },
    CheckUpdate(Box<update::Receipt>),
    Shutdown,
}
pub struct Controller {
    tx: SyncSender<Command>,
    shared: Arc<Mutex<Snapshot>>,
    cancel: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    capture: Arc<Mutex<capture::Capture>>,
}
fn notice(state: &mut Snapshot, message: impl Into<String>, error: bool) {
    state.notice_id += 1;
    state.message = message.into();
    state.error = error;
}
impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}
impl Controller {
    pub fn new() -> Self {
        Self::with_factory(Master::open)
    }
    fn with_factory<B: Bus + 'static>(
        mut open: impl FnMut(&str) -> Result<B, String> + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel(32);
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (state, abort, stop) = (shared.clone(), cancel.clone(), shutdown.clone());
        let capture = Arc::new(Mutex::new(capture::Capture::default()));
        let recording = capture.clone();
        let worker = thread::Builder::new()
            .name("ethercat-master".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(rx, &state, &abort, &stop, &mut open, &recording)
                }));
                if result.is_err() {
                    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                    s.connected = false;
                    s.running = false;
                    s.busy = false;
                    s.outputs.fill(0);
                    s.inputs.clear();
                    notice(&mut s, "EtherCAT 任务意外中断，请重新启动程序。", true);
                }
            });
        let worker = match worker {
            Ok(worker) => Some(worker),
            Err(error) => {
                notice(
                    &mut shared.lock().unwrap(),
                    format!("无法启动 EtherCAT：{error}"),
                    true,
                );
                None
            }
        };
        Self {
            tx,
            shared,
            cancel,
            shutdown,
            worker,
            capture,
        }
    }
    pub fn set_sample_sink(&self, sink: Box<dyn rtcore::SampleSink>) {
        self.capture.lock().unwrap().sink = Some(sink);
    }
    pub fn drain_samples(&self) -> Vec<rtcore::Sample> {
        self.capture.lock().unwrap().samples.drain(..).collect()
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn send(&self, command: Command) -> Result<(), String> {
        let mut state = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if state.busy {
            return Err("当前操作尚未完成。".into());
        }
        self.cancel.store(false, Ordering::Release);
        self.tx
            .try_send(command)
            .map_err(|_| "EtherCAT 操作队列不可用，请稍后重试。")?;
        state.busy = true;
        Ok(())
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.cancel();
        self.shutdown.store(true, Ordering::Release);
        let _ = self.tx.try_send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn run<B: Bus>(
    rx: mpsc::Receiver<Command>,
    shared: &Mutex<Snapshot>,
    cancel: &AtomicBool,
    shutdown: &AtomicBool,
    open: &mut impl FnMut(&str) -> Result<B, String>,
    capture: &Mutex<capture::Capture>,
) {
    let mut master: Option<B> = None;
    let mut profile: Option<Profile> = None;
    let mut decoder: Option<Decoder> = None;
    let mut state = Snapshot::default();
    let mut next = Instant::now();
    let mut published = Instant::now();
    while !shutdown.load(Ordering::Acquire) {
        let wait = if state.running {
            next.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(10))
        } else {
            Duration::from_millis(20)
        };
        if let Ok(command) = rx.recv_timeout(wait) {
            if matches!(command, Command::Shutdown) {
                break;
            }
            let updating = matches!(&command, Command::Update { .. });
            let checking = matches!(&command, Command::CheckUpdate(_));
            let state_change = matches!(
                &command,
                Command::Start { .. }
                    | Command::Stop
                    | Command::Update { .. }
                    | Command::CheckUpdate(_)
            );
            state.busy = true;
            *shared.lock().unwrap() = state.clone();
            let result = (|| -> Result<(), String> {
                match command {
                    Command::Runtime(request, reply) => {
                        let result = (|| {
                            if !state.running {
                                return Err("EtherCAT 通信已停止。".into());
                            }
                            let profile = profile.as_mut().ok_or("设备控制未初始化。")?;
                            match request {
                                super::device::Request::Mode(mode) => {
                                    profile.runtime_mode(mode, &state.inputs, &mut state.outputs)
                                }
                                super::device::Request::Output {
                                    settings,
                                    enabled,
                                    target,
                                } => profile.runtime_output(
                                    settings,
                                    enabled,
                                    target,
                                    &state.inputs,
                                    &mut state.outputs,
                                ),
                                super::device::Request::Action(action) => {
                                    profile.action(action, &state.inputs)
                                }
                            }
                        })();
                        if result.is_ok() {
                            state.output_revision += 1;
                        }
                        let _ = reply.send(result.clone().map(|()| state.cycles));
                        result?;
                    }
                    Command::Scan(interface) => {
                        if state.running {
                            return Err("请先停止周期通信。".into());
                        }
                        master = None;
                        state.connected = false;
                        state.slaves.clear();
                        state.rx = Layout::default();
                        state.tx = Layout::default();
                        state.inputs.clear();
                        state.telemetry = telemetry::empty();
                        state.mappings.clear();
                        state.outputs.clear();
                        state.progress = None;
                        let opened = open(&interface)?;
                        state.slaves = opened.slaves().to_vec();
                        state.connected = true;
                        master = Some(opened);
                        notice(&mut state, "扫描完成", false);
                    }
                    Command::Disconnect => {
                        master = None;
                        state.connected = false;
                        state.running = false;
                        state.inputs.clear();
                        state.outputs.fill(0);
                        notice(&mut state, "已断开", false);
                    }
                    Command::Start {
                        slave,
                        description,
                        cycle_us,
                        dc,
                    } => {
                        if state.running {
                            return Err("周期通信已启动。".into());
                        }
                        if !(250..=100_000).contains(&cycle_us) {
                            return Err("周期须为 250～100000 μs。".into());
                        }
                        let m = master.as_mut().ok_or("请先扫描设备。")?;
                        let found = m
                            .slaves()
                            .iter()
                            .find(|s| s.position == slave)
                            .ok_or("请选择有效从站。")?;
                        validate_start(found, &description)?;
                        for command in description
                            .init_commands
                            .iter()
                            .filter(|c| c.transition != "SO")
                        {
                            m.sdo_write(slave, command.index, command.subindex, &command.data)?;
                        }
                        let outputs = m.layout(slave, true, &description)?;
                        let inputs = m.layout(slave, false, &description)?;
                        m.map()?;
                        let found = m
                            .slaves()
                            .iter()
                            .find(|s| s.position == slave)
                            .ok_or("从站已离线。")?;
                        if found.input_bits != inputs.bits || found.output_bits != outputs.bits {
                            return Err("ESI／SDO 映射与设备实际 PDO 长度不一致。".into());
                        }
                        state.outputs = vec![0; outputs.bytes()];
                        state.inputs = vec![0; inputs.bytes()];
                        state.rx = outputs;
                        state.tx = inputs;
                        state.selected = slave;
                        let adapter =
                            Profile::new(&description, state.rx.clone(), state.tx.clone());
                        adapter.initialize(&mut state.outputs)?;
                        state.profile = adapter.kind;
                        decoder = Some(Decoder::new(adapter.kind, state.tx.clone(), &[])?);
                        state.mappings.clear();
                        state.telemetry = telemetry::empty();
                        profile = Some(adapter);
                        m.write_outputs(slave, &state.outputs)?;
                        m.dc(slave, cycle_us, dc)?;
                        m.safe_op()?;
                        for command in description
                            .init_commands
                            .iter()
                            .filter(|c| c.transition == "SO")
                        {
                            m.sdo_write(slave, command.index, command.subindex, &command.data)?;
                        }
                        m.start()?;
                        capture.lock().unwrap().begin();
                        state.running = true;
                        state.cycle_us = cycle_us;
                        state.cycles = 0;
                        state.exchange_stats = Default::default();
                        next = Instant::now();
                        notice(&mut state, "周期通信已启动", false);
                    }
                    Command::Stop => {
                        let m = master.as_mut().ok_or("请先连接设备。")?;
                        m.stop()?;
                        state.running = false;
                        state.outputs.fill(0);
                        for s in &mut state.slaves {
                            s.state = 2;
                        }
                        notice(&mut state, "周期通信已停止", false);
                    }
                    Command::Outputs(changes) => {
                        if let Some(profile) = &profile {
                            profile.require_manual()?;
                        }
                        if !state.running {
                            return Err("请先启动周期通信。".into());
                        }
                        let bytes = state.rx.edited(&state.outputs, &changes)?;
                        let manual = changes.iter().any(|(index, _)| {
                            let entry = &state.rx.entries[*index];
                            entry.subindex == 0
                                && (entry.index == 0x6040
                                    || (state.profile == Kind::AbdFoc && entry.index == 0x2100))
                        });
                        master
                            .as_mut()
                            .ok_or("设备已断开。")?
                            .write_outputs(state.selected, &bytes)?;
                        state.outputs = bytes;
                        state.output_revision += 1;
                        notice(&mut state, "输出已提交", false);
                        if manual && let Some(profile) = profile.as_mut() {
                            profile.manual();
                        }
                    }
                    Command::Drive(action) => {
                        if let Some(profile) = &profile {
                            profile.require_manual()?;
                        }
                        if !state.running {
                            return Err("请先启动周期通信。".into());
                        }
                        profile
                            .as_mut()
                            .ok_or("设备没有运动控制适配。")?
                            .action(action, &state.inputs)?;
                        notice(&mut state, "控制指令已提交", false);
                    }
                    Command::EnableControl(mode) => {
                        if let Some(profile) = &profile {
                            profile.require_manual()?;
                        }
                        if !state.running {
                            return Err("请先启动周期通信。".into());
                        }
                        profile
                            .as_mut()
                            .ok_or("设备没有运动控制适配。")?
                            .enable_control(mode, &state.inputs, &mut state.outputs)?;
                        state.output_revision += 1;
                        notice(&mut state, "正在等待设备确认模式和启用状态", false);
                    }
                    Command::Target(value) => {
                        if let Some(profile) = &profile {
                            profile.require_manual()?;
                        }
                        if !state.running {
                            return Err("请先启动周期通信。".into());
                        }
                        profile
                            .as_mut()
                            .ok_or("设备没有运动控制适配。")?
                            .set_target(value, &state.inputs, &mut state.outputs)?;
                        state.output_revision += 1;
                        notice(&mut state, "目标值已提交", false);
                    }
                    Command::SetTelemetry(mappings) => {
                        if !state.running {
                            return Err("请先启动通信再设置波形映射。".into());
                        }
                        let next_decoder =
                            Decoder::new(state.profile, state.tx.clone(), &mappings)?;
                        decoder = Some(next_decoder);
                        state.mappings = mappings;
                        state.telemetry = telemetry::empty();
                        capture.lock().unwrap().begin();
                        notice(&mut state, "波形映射已更新，开始新的记录", false);
                    }
                    Command::Read { slave, index, sub } => {
                        state.sdo_value = master
                            .as_mut()
                            .ok_or("请先扫描设备。")?
                            .sdo_read(slave, index, sub)?;
                        state.sdo_revision += 1;
                        notice(&mut state, "SDO 读取完成", false);
                    }
                    Command::Write {
                        slave,
                        index,
                        sub,
                        data,
                    } => {
                        master
                            .as_mut()
                            .ok_or("请先扫描设备。")?
                            .sdo_write(slave, index, sub, &data)?;
                        state.sdo_value = data;
                        state.sdo_revision += 1;
                        notice(&mut state, "SDO 写入完成", false);
                    }
                    Command::Update {
                        interface,
                        expected,
                        topology,
                        path,
                        expected_sha256,
                        options,
                    } => {
                        state.progress = None;
                        state.firmware_sha256 = None;
                        state.update = None;
                        if state.running {
                            return Err("请先停止周期通信。".into());
                        }
                        options.validate()?;
                        let firmware = foe::Firmware::read(&path)?;
                        firmware.verify(&expected_sha256)?;
                        let image = update::preflight(&expected, &firmware, &options)?;
                        if cancel.load(Ordering::Acquire) || shutdown.load(Ordering::Acquire) {
                            return Err("升级已取消。".into());
                        }
                        state.firmware_sha256 = Some(firmware.sha256.clone());
                        state.progress = Some(foe::Progress {
                            stage: foe::Stage::Preparing,
                            acknowledged: 0,
                            total: firmware.bytes.len(),
                        });
                        state.update = Some(update::Receipt {
                            started_unix_secs: std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs(),
                            interface: interface.clone(),
                            slave: expected.clone(),
                            path,
                            remote_name: options.remote_name.clone(),
                            bootstrap: options.bootstrap,
                            sha256: firmware.sha256.clone(),
                            total: firmware.bytes.len(),
                            acknowledged: 0,
                            image,
                            version_before: update::SoftwareVersion::Unavailable(
                                "尚未读取设备版本。".into(),
                            ),
                            version_after: None,
                            transferred: false,
                            transfer_error: None,
                            check_error: None,
                        });
                        master = None;
                        state.connected = false;
                        *shared.lock().unwrap() = state.clone();
                        let mut update = open(&interface)?;
                        validate_topology(update.slaves(), &topology, &expected)?;
                        state.update.as_mut().unwrap().version_before =
                            firmware::read_version(&mut update, &expected);
                        if cancel.load(Ordering::Acquire) || shutdown.load(Ordering::Acquire) {
                            return Err("升级已取消。".into());
                        }
                        update.download(expected.position, &firmware, &options, |progress| {
                            let receipt = state.update.as_mut().unwrap();
                            receipt.acknowledged = progress.acknowledged;
                            receipt.transferred = progress.stage == foe::Stage::Transferred;
                            state.progress = Some(progress);
                            *shared.lock().unwrap() = state.clone();
                            !cancel.load(Ordering::Acquire) && !shutdown.load(Ordering::Acquire)
                        })?;
                        notice(
                            &mut state,
                            "文件已传输，升级未确认。请按厂商要求重启，再核对版本。",
                            false,
                        );
                    }
                    Command::CheckUpdate(receipt) => {
                        if state.running {
                            return Err("请先停止周期通信。".into());
                        }
                        if !receipt.transferred {
                            return Err("上次传输未完成，无法核对升级结果。".into());
                        }
                        state.update = Some(*receipt);
                        let receipt = state.update.as_mut().unwrap();
                        receipt.version_after = None;
                        receipt.check_error = None;
                        master = None;
                        state.connected = false;
                        *shared.lock().unwrap() = state.clone();
                        firmware::check_version(state.update.as_mut().unwrap(), open)?;
                        let receipt = state.update.as_ref().unwrap();
                        let message = receipt.status();
                        let error = receipt.verification() != update::Verification::Changed;
                        notice(&mut state, message, error);
                    }
                    Command::Shutdown => {}
                }
                Ok(())
            })();
            if let Err(error) = result {
                if let Some(receipt) = &mut state.update {
                    if updating {
                        receipt.transfer_error = Some(error.clone());
                    }
                    if checking {
                        receipt.check_error = Some(error.clone());
                    }
                }
                if updating
                    && let Some(progress) = &mut state.progress
                    && progress.stage != foe::Stage::Transferred
                {
                    progress.stage = if cancel.load(Ordering::Acquire) {
                        foe::Stage::Cancelled
                    } else {
                        foe::Stage::Failed
                    };
                }
                notice(&mut state, error, true);
                if state_change {
                    master = None;
                    state.connected = false;
                    state.running = false;
                    state.outputs.fill(0);
                }
            }
            state.busy = false;
            *shared.lock().unwrap() = state.clone();
        }
        if state.running && Instant::now() >= next {
            let result: Result<_, String> = (|| {
                let m = master.as_mut().ok_or("EtherCAT 会话已关闭。")?;
                if let Some(profile) = profile.as_mut() {
                    profile.update(&state.inputs, &mut state.outputs)?;
                }
                m.write_outputs(state.selected, &state.outputs)?;
                let result = m.exchange();
                state.exchange_stats = m.exchange_stats();
                result?;
                let inputs = m.inputs(state.selected)?;
                let sample = decoder
                    .as_ref()
                    .ok_or("波形采集未初始化。")?
                    .decode(&inputs)?;
                Ok((inputs, sample))
            })();
            match result {
                Ok((inputs, sample)) => {
                    state.inputs = inputs;
                    state.cycles += 1;
                    let (sample, error) = capture.lock().unwrap().record(sample);
                    state.telemetry = sample;
                    if let Some(error) = error {
                        state.recording_error = Some(error.clone());
                        notice(&mut state, error, true);
                    }
                }
                Err(error) => {
                    master = None;
                    state.connected = false;
                    state.running = false;
                    state.outputs.fill(0);
                    notice(&mut state, error, true);
                }
            }
            let period = Duration::from_micros(state.cycle_us as u64);
            next += period;
            let now = Instant::now();
            if next <= now {
                next = now + period;
            }
            if !state.running || published.elapsed() >= Duration::from_millis(20) {
                let mut shared = shared.lock().unwrap();
                let mut snapshot = state.clone();
                snapshot.busy |= shared.busy;
                *shared = snapshot;
                published = Instant::now();
            }
        }
    }
}

fn validate_start(slave: &Slave, description: &DeviceDescription) -> Result<(), String> {
    if !description
        .identity
        .matches(slave.vendor, slave.product, slave.revision)
    {
        return Err("ESI 型号或版本与设备不匹配。".into());
    }
    if let Some(error) = &description.startup_error {
        return Err(error.clone());
    }
    if !slave.coe() && !description.init_commands.is_empty() {
        return Err("设备未声明支持 CoE，无法执行 ESI 启动命令。".into());
    }
    Ok(())
}
fn validate_topology(actual: &[Slave], expected: &[Slave], target: &Slave) -> Result<(), String> {
    if actual.len() != expected.len()
        || !actual.iter().zip(expected).all(|(a, b)| a.same_device(b))
        || !actual.iter().any(|s| s.same_device(target))
    {
        return Err("设备或链路已变化，请重新扫描后升级。".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
