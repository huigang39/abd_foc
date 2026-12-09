use crate::{
    CalibrationBackup, CommissioningAction, ControlMode, DevicePort, DeviceReport, MemoryVariable,
    MotionFeedforward, ParameterAction, ParameterSnapshot, RuntimeSettings, Sample, SamplingStatus,
    VariableReading, driver_diagnostics::DriverDiagnostics,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SHARED_MEMORY_CHUNK_MAX: usize = 65_536;
const CLIENT_MEMORY_CHUNK: u32 = 16_384;

static NEXT_CALLER_TOKEN: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerIdentity {
    pub token: u64,
    pub owner: String,
    pub pid: u32,
}

impl CallerIdentity {
    pub fn new(owner: impl Into<String>) -> Self {
        let pid = std::process::id();
        let seq = NEXT_CALLER_TOKEN.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let token = nanos ^ ((pid as u64) << 32) ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        Self {
            token: if token == 0 { 1 } else { token },
            owner: owner.into(),
            pid,
        }
    }

    pub fn display_label(&self) -> String {
        format!("{} (PID {})", self.owner, self.pid)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum WriteOp {
    Commission(CommissioningAction),
    Disable,
    ResetFault,
    Parameter(ParameterAction),
    ReleaseForFlash,
}

impl WriteOp {
    pub fn label(&self) -> String {
        match self {
            Self::Commission(action) => action.label().to_owned(),
            Self::Disable => "失能/取消".into(),
            Self::ResetFault => "清除故障".into(),
            Self::Parameter(_) => "参数写入".into(),
            Self::ReleaseForFlash => "烧录 (暂时释放连接)".into(),
        }
    }
}

pub fn request_release_for_flash(info: &ActiveSessionInfo, owner: &str) -> Result<(), String> {
    let caller = CallerIdentity::new(owner);
    match send_request(
        info.port,
        &ShareRequest::Write { caller, op: WriteOp::ReleaseForFlash },
        Duration::from_secs(5),
    )? {
        ShareResponse::Accepted(_) | ShareResponse::Ack => {}
        _ => return Err("请求释放连接的响应异常".into()),
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if ping_port(info.port).is_none() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("{} 未在 8 s 内释放连接", info.owner))
}

pub fn concurrent_write_warning(caller: &CallerIdentity, op: &WriteOp) -> String {
    format!(
        "多调用者写入警告: {} 正在通过共享会话执行 {}, 请确认没有其他调用者同时控制设备",
        caller.display_label(),
        op.label()
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionIdentity {
    pub key: String,
    pub transport: String,
    pub probe: Option<u32>,
    pub device: String,
    pub source_label: String,
}

impl SessionIdentity {
    pub fn jlink(probe: Option<u32>, speed_khz: u32, device: impl Into<String>) -> Self {
        let device = device.into();
        let key = match probe {
            Some(serial) => format!("jlink-{serial}"),
            None => "jlink-auto".into(),
        };
        let source_label = match probe {
            Some(serial) => format!("jlink:{serial}@{speed_khz}kHz({device})"),
            None => format!("jlink:auto@{speed_khz}kHz({device})"),
        };
        Self {
            key,
            transport: "jlink".into(),
            probe,
            device,
            source_label,
        }
    }

    pub fn ethercat(interface: &str, slave: u16, cycle_us: u32) -> Self {
        let clean: String = interface
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch.to_ascii_lowercase() } else { '_' })
            .collect();
        let tail = if clean.len() > 24 {
            &clean[clean.len() - 24..]
        } else {
            &clean
        };
        Self {
            key: format!("ethercat-s{slave}-{tail}"),
            transport: "ethercat".into(),
            probe: None,
            device: format!("slave-{slave}"),
            source_label: format!("ethercat:{interface}#slave{slave}@{cycle_us}us"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSessionInfo {
    pub identity: SessionIdentity,
    pub owner: String,
    pub pid: u32,
    pub port: u16,
    pub allow_shared_reads: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SharedSample {
    #[serde(deserialize_with = "nan_vec")]
    pub channels: Vec<f64>,
    pub variables: Vec<VariableReading>,
    pub session: u64,
    #[serde(deserialize_with = "nan_f64")]
    pub time: f64,
    #[serde(deserialize_with = "nan_f64")]
    pub iq_a: f64,
    #[serde(deserialize_with = "nan_f64")]
    pub speed_rpm: f64,
    #[serde(deserialize_with = "nan_f64")]
    pub target_rpm: f64,
    #[serde(deserialize_with = "nan_f64")]
    pub bus_v: f64,
    #[serde(deserialize_with = "nan_f64")]
    pub motor_position_rad: f64,
    #[serde(deserialize_with = "nan_f64")]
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

impl From<&Sample> for SharedSample {
    fn from(sample: &Sample) -> Self {
        Self {
            channels: sample.channels.to_vec(),
            variables: sample.variables.to_vec(),
            session: sample.session,
            time: sample.time,
            iq_a: sample.iq_a,
            speed_rpm: sample.speed_rpm,
            target_rpm: sample.target_rpm,
            bus_v: sample.bus_v,
            motor_position_rad: sample.motor_position_rad,
            output_position_rad: sample.output_position_rad,
            position_rad: sample.position_rad,
            electromagnetic_torque_nm: sample.electromagnetic_torque_nm,
            load_torque_nm: sample.load_torque_nm,
            inverter_temperature_c: sample.inverter_temperature_c,
            motor_temperature_c: sample.motor_temperature_c,
            temperature_protection: sample.temperature_protection,
            temperature_warnings: sample.temperature_warnings,
            command_speed_rpm: sample.command_speed_rpm,
            command_iq_a: sample.command_iq_a,
            command_position_rad: sample.command_position_rad,
            command_torque_nm: sample.command_torque_nm,
            command_mode: sample.command_mode,
            command_controlword: sample.command_controlword,
            command_sequence: sample.command_sequence,
            command_live: sample.command_live,
            device_sequence: sample.device_sequence,
            device_time_us: sample.device_time_us,
        }
    }
}

impl SharedSample {
    pub fn into_sample(self) -> Sample {
        Sample {
            captured_at: Some(Instant::now()),
            channels: self.channels.into(),
            variables: self.variables.into(),
            session: self.session,
            time: self.time,
            iq_a: self.iq_a,
            speed_rpm: self.speed_rpm,
            target_rpm: self.target_rpm,
            bus_v: self.bus_v,
            motor_position_rad: self.motor_position_rad,
            output_position_rad: self.output_position_rad,
            position_rad: self.position_rad,
            electromagnetic_torque_nm: self.electromagnetic_torque_nm,
            load_torque_nm: self.load_torque_nm,
            inverter_temperature_c: self.inverter_temperature_c,
            motor_temperature_c: self.motor_temperature_c,
            temperature_protection: self.temperature_protection,
            temperature_warnings: self.temperature_warnings,
            command_speed_rpm: self.command_speed_rpm,
            command_iq_a: self.command_iq_a,
            command_position_rad: self.command_position_rad,
            command_torque_nm: self.command_torque_nm,
            command_mode: self.command_mode,
            command_controlword: self.command_controlword,
            command_sequence: self.command_sequence,
            command_live: self.command_live,
            device_sequence: self.device_sequence,
            device_time_us: self.device_time_us,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedState {
    pub info: ActiveSessionInfo,
    pub firmware_build: Option<String>,
    pub sensorless_supported: bool,
    pub sound_supported: bool,
    pub report: Option<DeviceReport>,
    pub telemetry: Option<SharedSample>,
    pub sampling: SamplingStatus,
    pub diagnostics: DriverDiagnostics,
    pub parameters: ParameterSnapshot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum ShareRequest {
    Ping,
    PollState,
    ParameterAction(ParameterAction),
    ParameterSnapshot,
    ReadCalibration,
    ReadMemory { address: u32, bytes: u32 },
    OpenSampleStream { requested_hz: u32, watches: Vec<MemoryVariable> },
    Write { caller: CallerIdentity, op: WriteOp },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum ShareResponse {
    Pong(ActiveSessionInfo),
    Ack,
    State(Box<SharedState>),
    Parameters(Box<ParameterSnapshot>),
    Calibration {
        key: Option<String>,
        backup: Option<CalibrationBackup>,
    },
    Memory(Vec<u8>),
    Accepted(String),
    Error(String),
}

pub fn nan_f64<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(f64::NAN))
}

pub fn nan_vec<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<f64>, D::Error> {
    Ok(Vec::<Option<f64>>::deserialize(deserializer)?
        .into_iter()
        .map(|v| v.unwrap_or(f64::NAN))
        .collect())
}

pub fn sessions_directory() -> PathBuf {
    std::env::var_os("ABD_FOC_SESSION_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::paths::data_directory().join("runtime-sessions"))
}

fn session_file_path(key: &str) -> PathBuf {
    let safe: String = key
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    sessions_directory().join(format!("{safe}.json"))
}

fn send_request(port: u16, request: &ShareRequest, timeout: Duration) -> Result<ShareResponse, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(120))
        .map_err(|error| format!("无法连接本地共享会话 127.0.0.1:{port}: {error}"))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let mut encoded = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    encoded.push(b'\n');
    stream
        .write_all(&encoded)
        .and_then(|_| stream.flush())
        .map_err(|error| format!("发送共享会话请求失败: {error}"))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let count = reader
        .read_line(&mut line)
        .map_err(|error| format!("读取共享会话响应失败: {error}"))?;
    if count == 0 {
        return Err("共享会话已关闭".into());
    }
    let response: ShareResponse =
        serde_json::from_str(line.trim()).map_err(|error| format!("共享会话响应格式无效: {error}"))?;
    match response {
        ShareResponse::Error(error) => Err(error),
        other => Ok(other),
    }
}

fn ping_port(port: u16) -> Option<ActiveSessionInfo> {
    match send_request(port, &ShareRequest::Ping, Duration::from_millis(180)).ok()? {
        ShareResponse::Pong(info) => Some(info),
        _ => None,
    }
}

pub fn list_active_sessions() -> Vec<ActiveSessionInfo> {
    let dir = sessions_directory();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut active = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(recorded) = serde_json::from_slice::<ActiveSessionInfo>(&bytes) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if let Some(live) = ping_port(recorded.port)
            && live.identity.key == recorded.identity.key
        {
            if !active.iter().any(|item: &ActiveSessionInfo| item.port == live.port) {
                active.push(live);
            }
        } else {
            let _ = fs::remove_file(&path);
        }
    }
    active
}

pub fn find_matching_session(identity: &SessionIdentity) -> Option<ActiveSessionInfo> {
    list_active_sessions().into_iter().find(|item| {
        if item.identity.key == identity.key {
            return true;
        }
        identity.transport == "jlink"
            && item.identity.transport == "jlink"
            && (identity.probe.is_none()
                || item.identity.probe.is_none()
                || identity.probe == item.identity.probe)
    })
}

pub fn find_jlink_session(probe: Option<u32>) -> Result<Option<ActiveSessionInfo>, String> {
    let sessions: Vec<ActiveSessionInfo> = list_active_sessions()
        .into_iter()
        .filter(|item| item.identity.transport == "jlink")
        .collect();
    if let Some(serial) = probe {
        return Ok(sessions
            .into_iter()
            .find(|item| item.identity.probe == Some(serial) || item.identity.probe.is_none()));
    }
    match sessions.len() {
        0 => Ok(None),
        1 => Ok(sessions.into_iter().next()),
        _ => Err("检测到多个活动 J-Link 会话, 请通过 --probe <序列号> 明确指定".into()),
    }
}

pub fn find_ethercat_session(interface: &str, slave: u16) -> Option<ActiveSessionInfo> {
    let target = SessionIdentity::ethercat(interface, slave, 1000);
    list_active_sessions()
        .into_iter()
        .find(|item| item.identity.key == target.key)
}

pub fn exclusive_busy_message(active: &ActiveSessionInfo) -> String {
    format!(
        "设备 ({}) 当前已被 {} (PID {}) 连接占用, 仅允许并发读取; 如需执行写入、控制或烧录, 请先断开现有连接",
        active.identity.source_label, active.owner, active.pid
    )
}

pub fn ensure_exclusive_access(identity: &SessionIdentity) -> Result<(), String> {
    if let Some(active) = find_matching_session(identity) {
        return Err(exclusive_busy_message(&active));
    }
    Ok(())
}

struct StreamSubscriber {
    requested_hz: u32,
    watches: Vec<Arc<MemoryVariable>>,
    tx: SyncSender<Vec<SharedSample>>,
}

type PendingCall = (ShareRequest, SyncSender<ShareResponse>);

pub struct SessionShareHost {
    info: ActiveSessionInfo,
    file_path: PathBuf,
    stopped: Arc<AtomicBool>,
    requests: Receiver<PendingCall>,
    subscribers: Arc<Mutex<Vec<StreamSubscriber>>>,
    listener_thread: Option<JoinHandle<()>>,
    external_writes: Mutex<Vec<(CallerIdentity, WriteOp)>>,
}

impl SessionShareHost {
    pub fn take_external_writes(&self) -> Vec<(CallerIdentity, WriteOp)> {
        std::mem::take(&mut *self.external_writes.lock().unwrap())
    }

    pub fn start(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|error| format!("无法创建本地会话共享服务: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let info = ActiveSessionInfo {
            identity,
            owner: owner.into(),
            pid: std::process::id(),
            port,
            allow_shared_reads,
        };
        let dir = sessions_directory();
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let file_path = session_file_path(&info.identity.key);
        let payload = serde_json::to_vec_pretty(&info).map_err(|error| error.to_string())?;
        fs::write(&file_path, payload).map_err(|error| error.to_string())?;

        let stopped = Arc::new(AtomicBool::new(false));
        let subscribers = Arc::new(Mutex::new(Vec::<StreamSubscriber>::new()));
        let (req_tx, req_rx) = mpsc::sync_channel::<PendingCall>(64);

        let thread_stopped = stopped.clone();
        let thread_info = info.clone();
        let thread_subs = subscribers.clone();
        let listener_thread = thread::Builder::new()
            .name("abd_core-share-host".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if thread_stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = incoming else {
                        continue;
                    };
                    let conn_stopped = thread_stopped.clone();
                    let conn_info = thread_info.clone();
                    let conn_subs = thread_subs.clone();
                    let conn_tx = req_tx.clone();
                    let _ = thread::Builder::new()
                        .name("abd_core-share-conn".into())
                        .spawn(move || {
                            handle_client_connection(
                                stream,
                                &conn_stopped,
                                &conn_info,
                                &conn_subs,
                                &conn_tx,
                            );
                        });
                }
            })
            .map_err(|error| error.to_string())?;

        Ok(Self {
            info,
            file_path,
            stopped,
            requests: req_rx,
            subscribers,
            listener_thread: Some(listener_thread),
            external_writes: Mutex::new(Vec::new()),
        })
    }

    pub fn info(&self) -> &ActiveSessionInfo {
        &self.info
    }

    pub fn max_subscriber_hz(&self) -> Option<u32> {
        let subs = self.subscribers.lock().unwrap();
        subs.iter().map(|sub| sub.requested_hz).max()
    }

    pub fn publish_samples(&self, device: &mut dyn DevicePort, samples: &[Sample]) {
        if samples.is_empty() {
            return;
        }
        let mut subs = self.subscribers.lock().unwrap();
        if subs.is_empty() {
            return;
        }
        subs.retain(|sub| {
            let mut extra_readings = Vec::new();
            for watch in &sub.watches {
                let already_present = samples
                    .last()
                    .is_some_and(|s| s.variables.iter().any(|v| v.variable.id == watch.id));
                if !already_present
                    && let Ok(bytes) = device.read_memory(watch.address, watch.scalar.size())
                    && let Some(val) = watch.scalar.decode(&bytes, watch.little_endian)
                {
                    extra_readings.push(VariableReading {
                        variable: watch.clone(),
                        value: val,
                    });
                }
            }
            let mut batch: Vec<SharedSample> = samples.iter().map(SharedSample::from).collect();
            if !extra_readings.is_empty() {
                for item in &mut batch {
                    for extra in &extra_readings {
                        if !item.variables.iter().any(|v| v.variable.id == extra.variable.id) {
                            item.variables.push(extra.clone());
                        }
                    }
                }
            }
            match sub.tx.try_send(batch) {
                Ok(()) | Err(mpsc::TrySendError::Full(_)) => true,
                Err(mpsc::TrySendError::Disconnected(_)) => false,
            }
        });
    }

    pub fn service(
        &self,
        device: &mut dyn DevicePort,
        cached_telemetry: Option<&Sample>,
        cached_firmware_build: Option<&str>,
        cached_backup: Option<&CalibrationBackup>,
    ) {
        for _ in 0..16 {
            let Ok((request, reply_tx)) = self.requests.try_recv() else {
                break;
            };
            let response = match request {
                ShareRequest::Ping => ShareResponse::Pong(self.info.clone()),
                ShareRequest::PollState => {
                    let firmware_build = cached_firmware_build
                        .map(str::to_owned)
                        .or_else(|| device.firmware_build());
                    let state = SharedState {
                        info: self.info.clone(),
                        firmware_build,
                        sensorless_supported: device.sensorless_supported(),
                        sound_supported: device.sound_supported(),
                        report: device.observe(),
                        telemetry: cached_telemetry.map(SharedSample::from),
                        sampling: device.sampling_status(),
                        diagnostics: device.driver_diagnostics(),
                        parameters: device.parameter_snapshot(),
                    };
                    ShareResponse::State(Box::new(state))
                }
                ShareRequest::ParameterAction(action) => {
                    if !action.is_read_only() {
                        ShareResponse::Error("共享只读连接不允许修改参数".into())
                    } else if device.parameter_snapshot().busy
                        && matches!(action, ParameterAction::Refresh | ParameterAction::Diagnostics)
                    {
                        ShareResponse::Ack
                    } else {
                        match device.parameters(action) {
                            Ok(()) => ShareResponse::Ack,
                            Err(error) => ShareResponse::Error(error),
                        }
                    }
                }
                ShareRequest::ParameterSnapshot => {
                    ShareResponse::Parameters(Box::new(device.parameter_snapshot()))
                }
                ShareRequest::ReadCalibration => match device.calibration_key() {
                    Ok(key) => {
                        let backup_res = match cached_backup {
                            Some(existing) => Ok(Some(existing.clone())),
                            None => device.read_calibration(),
                        };
                        match backup_res {
                            Ok(backup) => ShareResponse::Calibration { key, backup },
                            Err(error) => ShareResponse::Error(error),
                        }
                    }
                    Err(error) => ShareResponse::Error(error),
                },
                ShareRequest::ReadMemory { address, bytes } => {
                    let len = (bytes as usize).min(SHARED_MEMORY_CHUNK_MAX);
                    match device.read_memory(address, len) {
                        Ok(data) => ShareResponse::Memory(data),
                        Err(error) => ShareResponse::Error(error),
                    }
                }
                ShareRequest::OpenSampleStream { .. } => ShareResponse::Ack,
                ShareRequest::Write { caller, op } => {
                    let warning = format!(
                        "{} 当前也连接着该设备, 写入将与其共享执行",
                        self.info.owner
                    );
                    self.external_writes.lock().unwrap().push((caller, op));
                    ShareResponse::Accepted(warning)
                }
            };
            let _ = reply_tx.send(response);
        }
    }
}

impl Drop for SessionShareHost {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Ok(bytes) = fs::read(&self.file_path)
            && let Ok(recorded) = serde_json::from_slice::<ActiveSessionInfo>(&bytes)
            && recorded.port == self.info.port
        {
            let _ = fs::remove_file(&self.file_path);
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], self.info.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(30));
        self.subscribers.lock().unwrap().clear();
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
    }
}

fn write_json_line<T: Serialize>(stream: &mut TcpStream, value: &T) -> Result<(), std::io::Error> {
    let mut encoded = serde_json::to_vec(value)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    encoded.push(b'\n');
    stream.write_all(&encoded)?;
    stream.flush()
}

fn handle_client_connection(
    mut stream: TcpStream,
    stopped: &AtomicBool,
    info: &ActiveSessionInfo,
    subscribers: &Mutex<Vec<StreamSubscriber>>,
    requests: &SyncSender<PendingCall>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    let Ok(read_len) = reader.read_line(&mut line) else {
        return;
    };
    if read_len == 0 {
        return;
    }
    let Ok(request) = serde_json::from_str::<ShareRequest>(line.trim()) else {
        let _ = write_json_line(&mut stream, &ShareResponse::Error("无效的共享请求".into()));
        return;
    };
    if matches!(request, ShareRequest::Ping) {
        let _ = write_json_line(&mut stream, &ShareResponse::Pong(info.clone()));
        return;
    }
    if !info.allow_shared_reads {
        let _ = write_json_line(
            &mut stream,
            &ShareResponse::Error(format!(
                "设备 ({}) 正在执行独占操作 ({}), 请等待完成后再试",
                info.identity.source_label, info.owner
            )),
        );
        return;
    }
    if let ShareRequest::OpenSampleStream {
        requested_hz,
        watches,
    } = request
    {
        let (tx, rx) = mpsc::sync_channel::<Vec<SharedSample>>(64);
        subscribers.lock().unwrap().push(StreamSubscriber {
            requested_hz: requested_hz.clamp(1, 50_000),
            watches: watches.into_iter().map(Arc::new).collect(),
            tx,
        });
        if write_json_line(&mut stream, &ShareResponse::Ack).is_err() {
            return;
        }
        while !stopped.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(batch) => {
                    if write_json_line(&mut stream, &batch).is_err() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        return;
    }
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if requests.try_send((request, reply_tx)).is_err() {
        let _ = write_json_line(&mut stream, &ShareResponse::Error("设备共享队列繁忙".into()));
        return;
    }
    match reply_rx.recv_timeout(Duration::from_secs(6)) {
        Ok(response) => {
            let _ = write_json_line(&mut stream, &response);
        }
        Err(_) => {
            let _ = write_json_line(&mut stream, &ShareResponse::Error("等待设备会话响应超时".into()));
        }
    }
}

pub fn read_memory_shared(
    info: &ActiveSessionInfo,
    base_address: u32,
    total_bytes: u32,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Vec<u8>, String> {
    if !info.allow_shared_reads {
        return Err(format!(
            "设备 ({}) 正在执行独占操作 ({}), 请等待完成后再试",
            info.identity.source_label, info.owner
        ));
    }
    let mut output = Vec::with_capacity(total_bytes as usize);
    let mut offset = 0u32;
    while offset < total_bytes {
        let chunk = (total_bytes - offset).min(CLIENT_MEMORY_CHUNK);
        let address = base_address
            .checked_add(offset)
            .ok_or_else(|| "内存读取地址溢出".to_owned())?;
        match send_request(
            info.port,
            &ShareRequest::ReadMemory {
                address,
                bytes: chunk,
            },
            Duration::from_secs(6),
        )? {
            ShareResponse::Memory(data) => {
                if data.is_empty() {
                    return Err(format!("读取共享内存 0x{address:08X} 返回空数据"));
                }
                offset = offset.saturating_add(data.len() as u32);
                output.extend_from_slice(&data);
                if let Some(cb) = progress {
                    cb(&format!(
                        "[共享读取] 0x{:08X} ({}/{})",
                        address, offset, total_bytes
                    ));
                }
            }
            _ => return Err("共享内存读取响应异常".into()),
        }
    }
    output.truncate(total_bytes as usize);
    Ok(output)
}

pub struct SharedReadPort {
    info: ActiveSessionInfo,
    state: SharedState,
    last_state_poll: Instant,
    requested_hz: u32,
    watches: Vec<MemoryVariable>,
    stream_dirty: bool,
    stream_rx: Option<Receiver<Vec<Sample>>>,
    stream_stop: Arc<AtomicBool>,
    pending_batch: Vec<Sample>,
    last_error: Option<String>,
    writer: Option<CallerIdentity>,
}

impl SharedReadPort {
    pub fn with_writer(mut self, owner: impl Into<String>) -> Self {
        self.writer = Some(CallerIdentity::new(owner));
        self
    }

    pub fn host_info(&self) -> &ActiveSessionInfo {
        &self.info
    }

    fn submit_write(&mut self, op: WriteOp) -> Result<(), String> {
        let Some(caller) = self.writer.clone() else {
            return Err(exclusive_busy_message(&self.info));
        };
        match send_request(
            self.info.port,
            &ShareRequest::Write { caller, op },
            Duration::from_secs(5),
        )? {
            ShareResponse::Accepted(_) | ShareResponse::Ack => {
                self.last_state_poll = Instant::now() - Duration::from_secs(1);
                Ok(())
            }
            _ => Err("共享写入响应异常".into()),
        }
    }

    pub fn connect(info: ActiveSessionInfo) -> Result<Self, String> {
        if !info.allow_shared_reads {
            return Err(format!(
                "设备 ({}) 正在执行独占操作 ({}), 请等待完成后再读取",
                info.identity.source_label, info.owner
            ));
        }
        let state = match send_request(info.port, &ShareRequest::PollState, Duration::from_secs(3))? {
            ShareResponse::State(state) => *state,
            _ => return Err("共享会话未返回有效状态".into()),
        };
        Ok(Self {
            info,
            state,
            last_state_poll: Instant::now(),
            requested_hz: 100,
            watches: Vec::new(),
            stream_dirty: true,
            stream_rx: None,
            stream_stop: Arc::new(AtomicBool::new(false)),
            pending_batch: Vec::new(),
            last_error: None,
            writer: None,
        })
    }

    fn refresh_state(&mut self) -> Result<(), String> {
        match send_request(
            self.info.port,
            &ShareRequest::PollState,
            Duration::from_secs(3),
        )? {
            ShareResponse::State(state) => {
                self.state = *state;
                self.last_state_poll = Instant::now();
                Ok(())
            }
            _ => Err("共享会话状态响应无效".into()),
        }
    }

    fn ensure_stream(&mut self) -> Result<(), String> {
        if !self.stream_dirty && self.stream_rx.is_some() {
            return Ok(());
        }
        self.close_stream();
        let addr = SocketAddr::from(([127, 0, 0, 1], self.info.port));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(200))
            .map_err(|error| format!("连接共享采样流失败: {error}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        write_json_line(
            &mut stream,
            &ShareRequest::OpenSampleStream {
                requested_hz: self.requested_hz,
                watches: self.watches.clone(),
            },
        )
        .map_err(|error| format!("订阅共享采样流失败: {error}"))?;
        let mut reader = BufReader::new(stream);
        let mut ack_line = String::new();
        reader
            .read_line(&mut ack_line)
            .map_err(|error| format!("读取采样流确认失败: {error}"))?;
        match serde_json::from_str::<ShareResponse>(ack_line.trim())
            .map_err(|error| error.to_string())?
        {
            ShareResponse::Ack => {}
            ShareResponse::Error(error) => return Err(error),
            _ => return Err("共享采样流握手异常".into()),
        }
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let (tx, rx) = mpsc::sync_channel::<Vec<Sample>>(128);
        let _ = thread::Builder::new()
            .name("abd_core-share-stream".into())
            .spawn(move || {
                let mut line = String::new();
                while !thread_stop.load(Ordering::Relaxed) {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            match serde_json::from_str::<Vec<SharedSample>>(line.trim()) {
                                Ok(raw_batch) => {
                                    if std::env::var_os("ABD_SHARE_DEBUG").is_some() {
                                        eprintln!(
                                            "[share] batch {} samples, vars {}",
                                            raw_batch.len(),
                                            raw_batch.last().map_or(0, |s| s.variables.len())
                                        );
                                    }
                                    let samples: Vec<Sample> =
                                        raw_batch.into_iter().map(SharedSample::into_sample).collect();
                                    if !samples.is_empty() && tx.send(samples).is_err() {
                                        break;
                                    }
                                }
                                Err(error) => {
                                    if std::env::var_os("ABD_SHARE_DEBUG").is_some() {
                                        eprintln!("[share] parse error {error} len {}", line.len());
                                    }
                                }
                            }
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(_) => break,
                    }
                }
            });
        self.stream_stop = stop;
        self.stream_rx = Some(rx);
        self.stream_dirty = false;
        Ok(())
    }

    fn close_stream(&mut self) {
        self.stream_stop.store(true, Ordering::Relaxed);
        self.stream_rx = None;
    }

    fn read_watches_direct(&self) -> Vec<VariableReading> {
        let Some(start) = self.watches.iter().map(|w| w.address).min() else {
            return Vec::new();
        };
        let end = self
            .watches
            .iter()
            .map(|w| w.address.saturating_add(w.scalar.size() as u32))
            .max()
            .unwrap_or(start);
        let mut readings = Vec::with_capacity(self.watches.len());
        if end - start <= 4096 {
            let Ok(block) = read_memory_shared(&self.info, start, end - start, None) else {
                return Vec::new();
            };
            for watch in &self.watches {
                let offset = (watch.address - start) as usize;
                if let Some(bytes) = block.get(offset..)
                    && let Some(value) = watch.scalar.decode(bytes, watch.little_endian)
                {
                    readings.push(VariableReading { variable: Arc::new(watch.clone()), value });
                }
            }
        } else {
            for watch in &self.watches {
                if let Ok(bytes) =
                    read_memory_shared(&self.info, watch.address, watch.scalar.size() as u32, None)
                    && let Some(value) = watch.scalar.decode(&bytes, watch.little_endian)
                {
                    readings.push(VariableReading { variable: Arc::new(watch.clone()), value });
                }
            }
        }
        readings
    }
}

impl Drop for SharedReadPort {
    fn drop(&mut self) {
        self.close_stream();
    }
}

impl DevicePort for SharedReadPort {
    fn session_identity(&self) -> Option<SessionIdentity> {
        Some(self.info.identity.clone())
    }

    fn firmware_build(&mut self) -> Option<String> {
        self.state.firmware_build.clone()
    }

    fn sensorless_supported(&self) -> bool {
        self.state.sensorless_supported
    }

    fn sound_supported(&self) -> bool {
        self.state.sound_supported
    }

    fn set_high_speed_sampling(&mut self, _enabled: bool) {}

    fn set_sample_rate(&mut self, hz: u32) {
        let clamped = hz.clamp(1, 50_000);
        if self.requested_hz != clamped {
            self.requested_hz = clamped;
            self.stream_dirty = true;
        }
    }

    fn sampling_status(&self) -> SamplingStatus {
        self.state.sampling.clone()
    }

    fn sampling_poll_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(2))
    }

    fn take_sample_batch(&mut self) -> Option<Vec<Sample>> {
        if self.pending_batch.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.pending_batch))
        }
    }

    fn driver_diagnostics(&self) -> DriverDiagnostics {
        self.state.diagnostics.clone()
    }

    fn parameters(&mut self, action: ParameterAction) -> Result<(), String> {
        if !action.is_read_only() {
            return self.submit_write(WriteOp::Parameter(action));
        }
        send_request(
            self.info.port,
            &ShareRequest::ParameterAction(action),
            Duration::from_secs(5),
        )?;
        let _ = self.refresh_state();
        Ok(())
    }

    fn parameter_snapshot(&self) -> ParameterSnapshot {
        self.state.parameters.clone()
    }

    fn connect(&mut self, _settings: &RuntimeSettings) -> Result<(), String> {
        self.refresh_state()
    }

    fn disconnect(&mut self) {
        self.close_stream();
    }

    fn set_output(&mut self, enabled: bool, _mode: ControlMode, _target: f64) {
        if !enabled
            && self.writer.is_some()
            && let Err(error) = self.submit_write(WriteOp::Disable)
        {
            self.last_error = Some(error);
        }
    }

    fn reset_fault(&mut self) {
        if let Err(error) = self.submit_write(WriteOp::ResetFault) {
            self.last_error = Some(error);
        }
    }

    fn poll(&mut self, _dt: f64) -> Option<Sample> {
        if let Err(error) = self.ensure_stream() {
            self.last_error = Some(error);
            return None;
        }
        let poll_interval = if self.state.parameters.busy {
            Duration::from_millis(10)
        } else {
            Duration::from_millis(40)
        };
        if self.last_state_poll.elapsed() >= poll_interval
            && let Err(error) = self.refresh_state()
        {
            self.last_error = Some(error);
            return None;
        }
        let mut collected = Vec::new();
        if let Some(rx) = &self.stream_rx {
            while let Ok(batch) = rx.try_recv() {
                collected.extend(batch);
            }
        }
        let needs_watch = !self.watches.is_empty()
            && collected
                .last()
                .is_none_or(|s: &Sample| s.variables.len() < self.watches.len());
        if needs_watch && !collected.is_empty() {
            let readings = self.read_watches_direct();
            if !readings.is_empty() {
                let shared: Arc<[VariableReading]> = readings.into();
                for sample in &mut collected {
                    if sample.variables.len() < shared.len() {
                        sample.variables = shared.clone();
                    }
                }
            }
        }
        if !collected.is_empty() {
            let latest = collected.last().cloned();
            if collected.len() > 1 {
                self.pending_batch.extend(collected);
            }
            return latest;
        }
        self.state.telemetry.take().map(SharedSample::into_sample)
    }

    fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn commission(&mut self, action: CommissioningAction) -> Result<(), String> {
        self.submit_write(WriteOp::Commission(action))
    }

    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        match send_request(
            self.info.port,
            &ShareRequest::ReadCalibration,
            Duration::from_secs(5),
        )? {
            ShareResponse::Calibration { key, .. } => Ok(key),
            _ => Err("读取共享校准键失败".into()),
        }
    }

    fn read_calibration(&mut self) -> Result<Option<CalibrationBackup>, String> {
        match send_request(
            self.info.port,
            &ShareRequest::ReadCalibration,
            Duration::from_secs(5),
        )? {
            ShareResponse::Calibration { backup, .. } => Ok(backup),
            _ => Err("读取共享校准备份失败".into()),
        }
    }

    fn restore_calibration(&mut self, _backup: &CalibrationBackup) -> Result<(), String> {
        Err(exclusive_busy_message(&self.info))
    }

    fn observe(&self) -> Option<DeviceReport> {
        self.state.report
    }

    fn set_watches(&mut self, variables: Vec<Arc<MemoryVariable>>) {
        let plain: Vec<MemoryVariable> = variables.into_iter().map(|v| (*v).clone()).collect();
        if self.watches != plain {
            self.watches = plain;
            self.stream_dirty = true;
        }
    }

    fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String> {
        read_memory_shared(&self.info, address, len as u32, None)
    }
}

pub struct HostedDevicePort {
    inner: Box<dyn DevicePort>,
    host: Option<SessionShareHost>,
    owner_label: String,
    latest_sample: Option<Sample>,
    cached_build: Option<String>,
}

impl HostedDevicePort {
    pub fn new(
        inner: Box<dyn DevicePort>,
        host: Option<SessionShareHost>,
        owner_label: impl Into<String>,
    ) -> Self {
        Self {
            inner,
            host,
            owner_label: owner_label.into(),
            latest_sample: None,
            cached_build: None,
        }
    }

    fn service_host(&mut self) {
        if let Some(host) = &self.host {
            host.service(
                &mut *self.inner,
                self.latest_sample.as_ref(),
                self.cached_build.as_deref(),
                None,
            );
            for (caller, op) in host.take_external_writes() {
                eprintln!("[警告] {}", concurrent_write_warning(&caller, &op));
                let result = match op {
                    WriteOp::Commission(action) => self.inner.commission(action),
                    WriteOp::Disable => {
                        self.inner.set_output(false, ControlMode::Current, 0.0);
                        Ok(())
                    }
                    WriteOp::ResetFault => {
                        self.inner.reset_fault();
                        Ok(())
                    }
                    WriteOp::Parameter(action) => self.inner.parameters(action),
                    WriteOp::ReleaseForFlash => Err("命令行会话不支持为烧录释放连接".into()),
                };
                if let Err(error) = result {
                    eprintln!("[错误] 共享写入失败: {error}");
                }
            }
        }
    }
}

impl DevicePort for HostedDevicePort {
    fn session_identity(&self) -> Option<SessionIdentity> {
        self.inner.session_identity()
    }
    fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String> {
        self.inner.read_memory(address, len)
    }
    fn firmware_build(&mut self) -> Option<String> {
        if self.cached_build.is_none() {
            self.cached_build = self.inner.firmware_build();
        }
        self.cached_build.clone()
    }
    fn sensorless_supported(&self) -> bool {
        self.inner.sensorless_supported()
    }
    fn sensorless(&self) -> bool {
        self.inner.sensorless()
    }
    fn set_sensorless(&mut self, enabled: bool) -> Result<(), String> {
        self.inner.set_sensorless(enabled)
    }
    fn sound_supported(&self) -> bool {
        self.inner.sound_supported()
    }
    fn sound_options_supported(&self) -> bool {
        self.inner.sound_options_supported()
    }
    fn sound_synthesis_supported(&self) -> bool {
        self.inner.sound_synthesis_supported()
    }
    fn set_sound(&mut self, tone: Option<crate::sound::Tone>) -> Result<(), String> {
        self.inner.set_sound(tone)
    }
    fn calibration_status_supported(&self) -> bool {
        self.inner.calibration_status_supported()
    }
    fn set_high_speed_sampling(&mut self, enabled: bool) {
        self.inner.set_high_speed_sampling(enabled);
    }
    fn set_sample_rate(&mut self, hz: u32) {
        self.inner.set_sample_rate(hz);
    }
    fn set_sampling_channels(&mut self, channels: Vec<String>) {
        self.inner.set_sampling_channels(channels);
    }
    fn sampling_status(&self) -> SamplingStatus {
        self.inner.sampling_status()
    }
    fn sampling_poll_interval(&self) -> Option<Duration> {
        self.inner.sampling_poll_interval()
    }
    fn take_sample_batch(&mut self) -> Option<Vec<Sample>> {
        let batch = self.inner.take_sample_batch();
        if let (Some(host), Some(items)) = (&self.host, batch.as_ref()) {
            host.publish_samples(&mut *self.inner, items);
        }
        batch
    }
    fn driver_diagnostics(&self) -> DriverDiagnostics {
        self.inner.driver_diagnostics()
    }
    fn parameters(&mut self, action: ParameterAction) -> Result<(), String> {
        let res = self.inner.parameters(action);
        self.service_host();
        res
    }
    fn parameter_snapshot(&self) -> ParameterSnapshot {
        self.inner.parameter_snapshot()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        if let Some(identity) = self.inner.session_identity() {
            ensure_exclusive_access(&identity)?;
        }
        self.inner.connect(settings)?;
        self.cached_build = self.inner.firmware_build();
        if self.host.is_none()
            && let Some(identity) = self.inner.session_identity()
        {
            self.host = SessionShareHost::start(identity, self.owner_label.clone(), true).ok();
        }
        Ok(())
    }
    fn disconnect(&mut self) {
        self.host = None;
        self.inner.disconnect();
    }
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        self.inner.set_output(enabled, mode, target);
    }
    fn set_pd_override(&mut self, gains: Option<(f32, f32)>) -> bool {
        self.inner.set_pd_override(gains)
    }
    fn set_feedforward(&mut self, mode: ControlMode, value: MotionFeedforward) -> Result<(), String> {
        self.inner.set_feedforward(mode, value)
    }
    fn poll(&mut self, dt: f64) -> Option<Sample> {
        let sample = self.inner.poll(dt);
        if let Some(item) = &sample {
            self.latest_sample = Some(item.clone());
            if let Some(host) = &self.host {
                host.publish_samples(&mut *self.inner, std::slice::from_ref(item));
            }
        }
        self.service_host();
        sample
    }
    fn take_error(&mut self) -> Option<String> {
        self.inner.take_error()
    }
    fn fault_message(&self) -> Option<String> {
        self.inner.fault_message()
    }
    fn commission(&mut self, action: CommissioningAction) -> Result<(), String> {
        self.inner.commission(action)
    }
    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        self.inner.calibration_key()
    }
    fn read_calibration(&mut self) -> Result<Option<CalibrationBackup>, String> {
        self.inner.read_calibration()
    }
    fn restore_calibration(&mut self, backup: &CalibrationBackup) -> Result<(), String> {
        self.inner.restore_calibration(backup)
    }
    fn reset_fault(&mut self) {
        self.inner.reset_fault();
    }
    fn reset_target(&mut self) -> Result<(), String> {
        self.inner.reset_target()
    }
    fn reset_label(&self) -> &'static str {
        self.inner.reset_label()
    }
    fn observe(&self) -> Option<DeviceReport> {
        self.inner.observe()
    }
    fn set_connection(&mut self, probe: Option<u32>, speed_khz: u32) {
        self.inner.set_connection(probe, speed_khz);
    }
    fn set_watches(&mut self, variables: Vec<Arc<MemoryVariable>>) {
        self.inner.set_watches(variables);
    }
    fn set_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        self.inner.set_mode(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    struct DummyDevice {
        identity: SessionIdentity,
        connected: bool,
        seq: AtomicU32,
        params: ParameterSnapshot,
        memory: Vec<u8>,
    }

    impl DummyDevice {
        fn new(serial: u32) -> Self {
            Self {
                identity: SessionIdentity::jlink(Some(serial), 4000, "STM32H745II"),
                connected: false,
                seq: AtomicU32::new(1),
                params: ParameterSnapshot {
                    available: true,
                    revision: 7,
                    saved_revision: 7,
                    ..Default::default()
                },
                memory: (0..256).map(|b| b as u8).collect(),
            }
        }
    }

    impl DevicePort for DummyDevice {
        fn session_identity(&self) -> Option<SessionIdentity> {
            Some(self.identity.clone())
        }
        fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, String> {
            let start = (address as usize).min(self.memory.len());
            let end = (start + len).min(self.memory.len());
            Ok(self.memory[start..end].to_vec())
        }
        fn firmware_build(&mut self) -> Option<String> {
            Some("deadbeef".into())
        }
        fn parameters(&mut self, action: ParameterAction) -> Result<(), String> {
            if !action.is_read_only() {
                self.params.revision += 1;
            }
            Ok(())
        }
        fn parameter_snapshot(&self) -> ParameterSnapshot {
            self.params.clone()
        }
        fn connect(&mut self, _settings: &RuntimeSettings) -> Result<(), String> {
            self.connected = true;
            Ok(())
        }
        fn disconnect(&mut self) {
            self.connected = false;
        }
        fn set_output(&mut self, _enabled: bool, _mode: ControlMode, _target: f64) {}
        fn poll(&mut self, _dt: f64) -> Option<Sample> {
            if !self.connected {
                return None;
            }
            let seq = self.seq.fetch_add(1, Ordering::Relaxed);
            Some(Sample {
                bus_v: 48.0,
                iq_a: 0.25,
                speed_rpm: 120.0,
                device_sequence: seq,
                device_time_us: seq * 1000,
                ..Default::default()
            })
        }
        fn observe(&self) -> Option<DeviceReport> {
            self.connected.then_some(DeviceReport {
                statusword: 0x0021,
                calibrated: true,
                ..Default::default()
            })
        }
    }

    #[test]
    fn concurrent_read_succeeds_while_concurrent_write_is_blocked() {
        let temp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("ABD_FOC_SESSION_DIR", temp.path());
        }
        let mut owner = HostedDevicePort::new(Box::new(DummyDevice::new(999_001)), None, "ABD-FOC App");
        owner.connect(&RuntimeSettings::default()).unwrap();
        let _ = owner.poll(0.01);

        let running = Arc::new(AtomicBool::new(true));
        let bg_running = running.clone();
        let owner_thread = thread::spawn(move || {
            while bg_running.load(Ordering::Relaxed) {
                let _ = owner.poll(0.005);
                thread::sleep(Duration::from_millis(5));
            }
            owner
        });

        let identity = SessionIdentity::jlink(Some(999_001), 20_000, "STM32H745II");
        let write_attempt = ensure_exclusive_access(&identity);
        assert!(write_attempt.is_err());

        let active = find_jlink_session(Some(999_001)).unwrap().expect("active session");
        let mut reader = SharedReadPort::connect(active.clone()).unwrap();
        assert_eq!(reader.firmware_build().as_deref(), Some("deadbeef"));
        assert_eq!(reader.parameter_snapshot().revision, 7);
        assert!(reader.parameters(ParameterAction::Refresh).is_ok());
        assert!(reader
            .parameters(ParameterAction::Save { revision: 7 })
            .is_err());
        let sample = reader.poll(0.01).expect("shared sample");
        assert!((sample.bus_v - 48.0).abs() < 1e-6);

        let mem = read_memory_shared(&active, 16, 8, None).unwrap();
        assert_eq!(mem, vec![16, 17, 18, 19, 20, 21, 22, 23]);
        reader.disconnect();

        running.store(false, Ordering::Relaxed);
        let mut owner = owner_thread.join().unwrap();
        owner.disconnect();

        assert!(ensure_exclusive_access(&identity).is_ok());
    }
}
