use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SHARED_MEMORY_CHUNK_MAX: usize = 65_536;
const CLIENT_MEMORY_CHUNK: u32 = 16_384;

static NEXT_CALLER_TOKEN: AtomicU64 = AtomicU64::new(1);

pub fn nan_f64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(f64::NAN))
}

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
    WriteMemory {
        address: u32,
        bytes: Vec<u8>,
    },
    WriteSdo {
        slave: u16,
        index: u16,
        subindex: u8,
        bytes: Vec<u8>,
    },
    ReleaseForFlash,
}

impl WriteOp {
    pub fn label(&self) -> String {
        match self {
            Self::WriteMemory { address, bytes } => {
                if crate::is_zh() {
                    format!("内存写入 0x{address:08X} ({} B)", bytes.len())
                } else {
                    format!("memory write 0x{address:08X} ({} B)", bytes.len())
                }
            }
            Self::WriteSdo {
                slave,
                index,
                subindex,
                bytes,
            } => {
                if crate::is_zh() {
                    format!(
                        "SDO 写入 #{slave} 0x{index:04X}:0x{subindex:02X} ({} B)",
                        bytes.len()
                    )
                } else {
                    format!(
                        "SDO write #{slave} 0x{index:04X}:0x{subindex:02X} ({} B)",
                        bytes.len()
                    )
                }
            }
            Self::ReleaseForFlash => crate::tr(
                "flash programming (releasing connection)",
                "烧录 (暂时释放连接)",
            )
            .into(),
        }
    }
}

pub fn concurrent_write_warning(caller: &CallerIdentity, op: &WriteOp) -> String {
    if crate::is_zh() {
        format!(
            "多调用者写入警告: {} 正在通过共享会话执行 {}",
            caller.display_label(),
            op.label()
        )
    } else {
        format!(
            "Concurrent write notice: {} is performing {} via shared session",
            caller.display_label(),
            op.label()
        )
    }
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
        let safe_nic = sanitize_nic_token(interface);
        Self {
            key: format!("ethercat-{safe_nic}-{slave}"),
            transport: "ethercat".into(),
            probe: None,
            device: format!("slave#{slave}"),
            source_label: format!("ethercat:{interface}#slave{slave}@{cycle_us}us"),
        }
    }
}

fn sanitize_nic_token(interface: &str) -> String {
    interface
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn ethercat_bus_prefix(identity: &SessionIdentity, extras: &SessionExtras) -> Option<String> {
    if identity.transport != "ethercat" {
        return None;
    }
    if let Some(nic) = extras.interface.as_deref().filter(|s| !s.is_empty()) {
        return Some(format!("ethercat-{}-", sanitize_nic_token(nic)));
    }
    if let Some(raw_after) = identity.source_label.strip_prefix("ethercat:")
        && let Some((nic, _)) = raw_after.split_once("#slave")
    {
        return Some(format!("ethercat-{}-", sanitize_nic_token(nic)));
    }
    identity
        .key
        .rsplit_once('-')
        .map(|(prefix, _)| format!("{prefix}-"))
}

pub fn extract_ethercat_interface(info: &ActiveSessionInfo) -> Option<String> {
    if let Some(nic) = info.extras.interface.as_deref().filter(|s| !s.is_empty()) {
        return Some(nic.to_owned());
    }
    if let Some(raw_after) = info.identity.source_label.strip_prefix("ethercat:")
        && let Some((nic, _)) = raw_after.split_once("#slave")
        && !nic.is_empty()
    {
        return Some(nic.to_owned());
    }
    None
}

pub fn extract_ethercat_slave(info: &ActiveSessionInfo) -> Option<u16> {
    if let Some(s) = info.extras.slave.filter(|v| *v > 0) {
        return Some(s);
    }
    info.identity
        .device
        .strip_prefix("slave#")
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|v| *v > 0)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionExtras {
    #[serde(default)]
    pub interface: Option<String>,
    #[serde(default)]
    pub slave: Option<u16>,
    #[serde(default)]
    pub speed_khz: Option<u32>,
    #[serde(default)]
    pub elf: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveSessionInfo {
    pub identity: SessionIdentity,
    pub owner: String,
    pub pid: u32,
    pub port: u16,
    pub allow_shared_reads: bool,
    #[serde(default)]
    pub leased_to_pid: Option<u32>,
    #[serde(flatten, default)]
    pub extras: SessionExtras,
}

#[derive(Serialize, Deserialize)]
enum ShareRequest {
    Ping,
    ReadMemory {
        address: u32,
        len: usize,
    },
    ReadSdo {
        slave: u16,
        index: u16,
        subindex: u8,
    },
    Write {
        caller: CallerIdentity,
        op: WriteOp,
    },
    AcquireLease {
        caller: CallerIdentity,
    },
    Disconnect,
}

#[derive(Serialize, Deserialize)]
enum ShareResponse {
    Pong(ActiveSessionInfo),
    Memory(Vec<u8>),
    Sdo(Vec<u8>),
    Ack,
    Error(String),
}

enum MemoryJob {
    Read {
        address: u32,
        len: usize,
        reply: SyncSender<Result<Vec<u8>, String>>,
    },
    Write {
        caller: CallerIdentity,
        address: u32,
        bytes: Vec<u8>,
        reply: SyncSender<Result<(), String>>,
    },
}

enum SdoJob {
    Read {
        slave: u16,
        index: u16,
        subindex: u8,
        reply: SyncSender<Result<Vec<u8>, String>>,
    },
    Write {
        caller: CallerIdentity,
        slave: u16,
        index: u16,
        subindex: u8,
        bytes: Vec<u8>,
        reply: SyncSender<Result<(), String>>,
    },
}

pub struct LeaseHandle {
    stream: TcpStream,
    caller_pid: u32,
}

impl LeaseHandle {
    pub fn caller_pid(&self) -> u32 {
        self.caller_pid
    }

    pub fn acknowledge_and_wait_release(&mut self) {
        let _ = self.stream.set_write_timeout(Some(Duration::from_secs(3)));
        let _ = self
            .stream
            .set_read_timeout(Some(Duration::from_secs(3600)));
        if let Ok(mut ack) = serde_json::to_string(&ShareResponse::Ack) {
            ack.push('\n');
            if self.stream.write_all(ack.as_bytes()).is_err() || self.stream.flush().is_err() {
                return;
            }
        }
        if let Ok(cloned) = self.stream.try_clone() {
            let mut reader = BufReader::new(cloned);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
        }
    }

    pub fn notify_resumed(mut self) {
        let _ = self.stream.write_all(b"ok\n");
        let _ = self.stream.flush();
    }
}

pub struct ExclusiveLeaseGuard {
    stream: Option<TcpStream>,
}

impl Drop for ExclusiveLeaseGuard {
    fn drop(&mut self) {
        if let Some(mut stream) = self.stream.take() {
            let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
            let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
            if stream.write_all(b"release\n").is_ok() && stream.flush().is_ok() {
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
            }
        }
    }
}

fn sessions_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn session_file_for(key: &str) -> PathBuf {
    let safe: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir().join(format!("{safe}.json"))
}

fn send_request(
    port: u16,
    request: &ShareRequest,
    timeout: Duration,
) -> Result<ShareResponse, String> {
    let mut stream = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(400),
    )
    .map_err(|e| {
        if crate::is_zh() {
            format!("无法连接共享会话端口 {port}: {e}")
        } else {
            format!("Failed to connect to shared session port {port}: {e}")
        }
    })?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| {
        if crate::is_zh() {
            format!("发送共享会话请求失败: {e}")
        } else {
            format!("Failed to send shared session request: {e}")
        }
    })?;
    stream.flush().ok();
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).map_err(|e| {
        if crate::is_zh() {
            format!("读取共享会话响应失败: {e}")
        } else {
            format!("Failed to read shared session response: {e}")
        }
    })?;
    serde_json::from_str(resp_line.trim()).map_err(|e| {
        if crate::is_zh() {
            format!("解析共享会话响应失败: {e}")
        } else {
            format!("Failed to parse shared session response: {e}")
        }
    })
}

fn ping_port(port: u16) -> Option<ActiveSessionInfo> {
    match send_request(port, &ShareRequest::Ping, Duration::from_millis(400)).ok()? {
        ShareResponse::Pong(info) => Some(info),
        _ => None,
    }
}

pub fn list_active_sessions() -> Vec<ActiveSessionInfo> {
    let Ok(entries) = fs::read_dir(sessions_dir()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(saved) = serde_json::from_slice::<ActiveSessionInfo>(&bytes) else {
            continue;
        };
        if let Some(live) = ping_port(saved.port) {
            out.push(live);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
    out
}

pub fn find_jlink_session(probe: Option<u32>) -> Result<Option<ActiveSessionInfo>, String> {
    let jlink_sessions: Vec<_> = list_active_sessions()
        .into_iter()
        .filter(|s| s.identity.transport == "jlink")
        .collect();
    if let Some(serial) = probe {
        return Ok(jlink_sessions
            .into_iter()
            .find(|s| s.identity.probe == Some(serial) || s.identity.probe.is_none()));
    }
    match jlink_sessions.len() {
        0 => Ok(None),
        1 => Ok(jlink_sessions.into_iter().next()),
        _ => Err(crate::tr(
            "Multiple active J-Link sessions detected; specify target probe via --probe <serial>",
            "检测到多个活动的 J-Link 会话, 请通过 --probe <序列号> 指定目标探针",
        )
        .into()),
    }
}

pub fn require_jlink_session(probe: Option<u32>) -> Result<ActiveSessionInfo, String> {
    find_jlink_session(probe)?.ok_or_else(|| {
        crate::tr(
            "No active J-Link connection. Run `rtlink connect --device <chip> --confirm-core-halt` (or `rtlink connect --profile <profile.json> --confirm-core-halt`) first",
            "当前没有已连接的 J-Link 会话, 请先执行 `rtlink connect --device <芯片型号> --confirm-core-halt` (或 `rtlink connect --profile <profile.json> --confirm-core-halt`)",
        )
        .to_owned()
    })
}

pub fn disconnect_session(info: &ActiveSessionInfo) -> Result<(), String> {
    match send_request(info.port, &ShareRequest::Disconnect, Duration::from_secs(4))? {
        ShareResponse::Ack => {}
        ShareResponse::Error(err) => return Err(err),
        _ => {
            return Err(crate::tr(
                "Unexpected response while disconnecting shared session",
                "断开共享会话时收到异常响应",
            )
            .into());
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if ping_port(info.port).is_none() {
            let _ = fs::remove_file(session_file_for(&info.identity.key));
            return Ok(());
        }
        thread::sleep(Duration::from_millis(35));
    }
    Err(if crate::is_zh() {
        format!("会话 {} (PID {}) 未在 5 s 内退出", info.owner, info.pid)
    } else {
        format!(
            "Session {} (PID {}) did not exit within 5 s",
            info.owner, info.pid
        )
    })
}

pub fn acquire_exclusive_lease(
    info: &ActiveSessionInfo,
    owner: &str,
) -> Result<ExclusiveLeaseGuard, String> {
    let mut stream = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], info.port)),
        Duration::from_millis(500),
    )
    .map_err(|e| {
        if crate::is_zh() {
            format!("无法连接共享会话宿主端口 {}: {e}", info.port)
        } else {
            format!(
                "Failed to connect to shared session host port {}: {e}",
                info.port
            )
        }
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let req = ShareRequest::AcquireLease {
        caller: CallerIdentity::new(owner),
    };
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().ok();
    let cloned = stream.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(cloned);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| e.to_string())?;
    match serde_json::from_str::<ShareResponse>(resp_line.trim()).map_err(|e| e.to_string())? {
        ShareResponse::Ack => Ok(ExclusiveLeaseGuard {
            stream: Some(stream),
        }),
        ShareResponse::Error(err) => Err(err),
        _ => Err(crate::tr(
            "Unexpected response when acquiring exclusive session lease",
            "请求独占会话租约时收到异常响应",
        )
        .into()),
    }
}

pub fn find_ethercat_session(interface: &str, slave: u16) -> Option<ActiveSessionInfo> {
    let target = SessionIdentity::ethercat(interface, slave, 0);
    let prefix = format!("ethercat-{}-", sanitize_nic_token(interface));
    list_active_sessions().into_iter().find(|s| {
        s.identity.key == target.key
            || (s.identity.transport == "ethercat"
                && (s.extras.interface.as_deref() == Some(interface)
                    || s.identity.key.starts_with(&prefix)))
    })
}

pub fn find_ethercat_session_any(
    interface: Option<&str>,
) -> Result<Option<ActiveSessionInfo>, String> {
    let ecat_sessions: Vec<_> = list_active_sessions()
        .into_iter()
        .filter(|s| s.identity.transport == "ethercat")
        .collect();
    if let Some(nic) = interface.map(str::trim).filter(|s| !s.is_empty()) {
        let prefix = format!("ethercat-{}-", sanitize_nic_token(nic));
        return Ok(ecat_sessions.into_iter().find(|s| {
            extract_ethercat_interface(s).as_deref() == Some(nic)
                || s.identity.key.starts_with(&prefix)
        }));
    }
    match ecat_sessions.len() {
        0 => Ok(None),
        1 => Ok(ecat_sessions.into_iter().next()),
        _ => Err(crate::tr(
            "Multiple active EtherCAT sessions detected; specify target adapter via --interface <nic>",
            "检测到多个活动的 EtherCAT 会话, 请通过 --interface <网卡名> 指定目标网卡",
        )
        .into()),
    }
}

pub fn require_ethercat_session(interface: Option<&str>) -> Result<ActiveSessionInfo, String> {
    find_ethercat_session_any(interface)?.ok_or_else(|| {
        crate::tr(
            "No active EtherCAT session. Run `rtlink connect --transport ethercat --interface <nic>` or pass `--interface <nic>`",
            "当前没有已连接的 EtherCAT 共享会话, 请先执行 `rtlink connect --transport ethercat --interface <网卡名>` 或传入 `--interface <网卡名>`",
        )
        .to_owned()
    })
}

pub fn ensure_exclusive_access(identity: &SessionIdentity) -> Result<(), String> {
    let target_ecat_prefix = ethercat_bus_prefix(identity, &SessionExtras::default());
    for active in list_active_sessions() {
        let same_ecat = target_ecat_prefix.is_some()
            && target_ecat_prefix == ethercat_bus_prefix(&active.identity, &active.extras);
        let same = active.identity.key == identity.key
            || same_ecat
            || (identity.transport == "jlink"
                && active.identity.transport == "jlink"
                && (identity.probe.is_none()
                    || active.identity.probe.is_none()
                    || identity.probe == active.identity.probe));
        if same
            && active.pid != std::process::id()
            && active.leased_to_pid != Some(std::process::id())
        {
            return Err(if crate::is_zh() {
                format!(
                    "设备 ({}) 当前已被 {} (PID {}) 占用",
                    active.identity.source_label, active.owner, active.pid
                )
            } else {
                format!(
                    "Device ({}) is currently held by {} (PID {})",
                    active.identity.source_label, active.owner, active.pid
                )
            });
        }
    }
    Ok(())
}

pub fn read_memory_shared(
    info: &ActiveSessionInfo,
    address: u32,
    total_bytes: u32,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Vec<u8>, String> {
    if !info.allow_shared_reads {
        return Err(if crate::is_zh() {
            format!(
                "当前持有连接的 {} (PID {}) 正在执行独占操作, 暂不支持并发读取",
                info.owner, info.pid
            )
        } else {
            format!(
                "{} (PID {}) is performing an exclusive operation; concurrent reads are temporarily unavailable",
                info.owner, info.pid
            )
        });
    }
    let mut output = Vec::with_capacity(total_bytes as usize);
    let mut offset = 0u32;
    while offset < total_bytes {
        let chunk = (total_bytes - offset).min(CLIENT_MEMORY_CHUNK);
        let current = address.checked_add(offset).ok_or_else(|| {
            crate::tr(
                "Shared memory read address overflow",
                "共享内存读取地址溢出",
            )
            .to_owned()
        })?;
        match send_request(
            info.port,
            &ShareRequest::ReadMemory {
                address: current,
                len: chunk as usize,
            },
            Duration::from_secs(5),
        )? {
            ShareResponse::Memory(bytes) => output.extend_from_slice(&bytes),
            ShareResponse::Error(err) => return Err(err),
            _ => {
                return Err(crate::tr(
                    "Unexpected response during shared memory read",
                    "共享内存读取返回了非预期响应",
                )
                .into());
            }
        }
        offset += chunk;
        if let Some(cb) = progress
            && (offset == total_bytes || offset.is_multiple_of(256 * 1024))
        {
            if crate::is_zh() {
                cb(&format!(
                    "[共享读取] 0x{current:08X} ({}KB/{}KB)",
                    offset / 1024,
                    total_bytes / 1024
                ));
            } else {
                cb(&format!(
                    "[shared-read] 0x{current:08X} ({}KB/{}KB)",
                    offset / 1024,
                    total_bytes / 1024
                ));
            }
        }
    }
    Ok(output)
}

pub fn write_memory_shared(
    info: &ActiveSessionInfo,
    owner: &str,
    address: u32,
    bytes: &[u8],
) -> Result<(), String> {
    if !info.allow_shared_reads {
        return Err(if crate::is_zh() {
            format!(
                "当前持有连接的 {} (PID {}) 正在执行独占操作, 暂不支持并发写入",
                info.owner, info.pid
            )
        } else {
            format!(
                "{} (PID {}) is performing an exclusive operation; concurrent writes are temporarily unavailable",
                info.owner, info.pid
            )
        });
    }
    let caller = CallerIdentity::new(owner);
    match send_request(
        info.port,
        &ShareRequest::Write {
            caller,
            op: WriteOp::WriteMemory {
                address,
                bytes: bytes.to_vec(),
            },
        },
        Duration::from_secs(5),
    )? {
        ShareResponse::Ack => Ok(()),
        ShareResponse::Error(err) => Err(err),
        _ => Err(crate::tr(
            "Unexpected response during shared memory write",
            "共享内存写入返回了非预期响应",
        )
        .into()),
    }
}

pub fn read_sdo_shared(
    info: &ActiveSessionInfo,
    slave: u16,
    index: u16,
    subindex: u8,
) -> Result<Vec<u8>, String> {
    if !info.allow_shared_reads {
        return Err(if crate::is_zh() {
            format!(
                "当前持有 EtherCAT 连接的 {} (PID {}) 正在执行独占操作, 暂不支持并发 SDO 读取",
                info.owner, info.pid
            )
        } else {
            format!(
                "{} (PID {}) is performing an exclusive EtherCAT operation; concurrent SDO reads are temporarily unavailable",
                info.owner, info.pid
            )
        });
    }
    match send_request(
        info.port,
        &ShareRequest::ReadSdo {
            slave,
            index,
            subindex,
        },
        Duration::from_secs(5),
    )? {
        ShareResponse::Sdo(bytes) | ShareResponse::Memory(bytes) => Ok(bytes),
        ShareResponse::Error(err) => Err(err),
        _ => Err(crate::tr(
            "Unexpected response during shared EtherCAT SDO read",
            "共享 EtherCAT SDO 读取返回了非预期响应",
        )
        .into()),
    }
}

pub fn write_sdo_shared(
    info: &ActiveSessionInfo,
    owner: &str,
    slave: u16,
    index: u16,
    subindex: u8,
    bytes: &[u8],
) -> Result<(), String> {
    if !info.allow_shared_reads {
        return Err(if crate::is_zh() {
            format!(
                "当前持有 EtherCAT 连接的 {} (PID {}) 正在执行独占操作, 暂不支持并发 SDO 写入",
                info.owner, info.pid
            )
        } else {
            format!(
                "{} (PID {}) is performing an exclusive EtherCAT operation; concurrent SDO writes are temporarily unavailable",
                info.owner, info.pid
            )
        });
    }
    let caller = CallerIdentity::new(owner);
    match send_request(
        info.port,
        &ShareRequest::Write {
            caller,
            op: WriteOp::WriteSdo {
                slave,
                index,
                subindex,
                bytes: bytes.to_vec(),
            },
        },
        Duration::from_secs(5),
    )? {
        ShareResponse::Ack => Ok(()),
        ShareResponse::Error(err) => Err(err),
        _ => Err(crate::tr(
            "Unexpected response during shared EtherCAT SDO write",
            "共享 EtherCAT SDO 写入返回了非预期响应",
        )
        .into()),
    }
}

pub fn request_release_for_flash(info: &ActiveSessionInfo, owner: &str) -> Result<(), String> {
    let caller = CallerIdentity::new(owner);
    match send_request(
        info.port,
        &ShareRequest::Write {
            caller,
            op: WriteOp::ReleaseForFlash,
        },
        Duration::from_secs(5),
    )? {
        ShareResponse::Ack => {}
        ShareResponse::Error(err) => return Err(err),
        _ => {
            return Err(crate::tr(
                "Unexpected response when requesting flash release",
                "请求释放连接的响应异常",
            )
            .into());
        }
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if ping_port(info.port).is_none() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(if crate::is_zh() {
        format!("{} 未在 8 s 内释放连接", info.owner)
    } else {
        format!("{} did not release connection within 8 s", info.owner)
    })
}

struct HostInner {
    info: Mutex<ActiveSessionInfo>,
    supports_lease: bool,
    disconnect_requested: AtomicBool,
    lease_jobs: Mutex<VecDeque<(TcpStream, u32)>>,
    memory_jobs: Mutex<VecDeque<MemoryJob>>,
    sdo_jobs: Mutex<VecDeque<SdoJob>>,
    external_writes: Mutex<VecDeque<(CallerIdentity, WriteOp)>>,
    running: AtomicBool,
}

pub struct SessionShareHost {
    inner: Arc<HostInner>,
    file_path: PathBuf,
    worker: Option<JoinHandle<()>>,
}

impl SessionShareHost {
    pub fn start(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
    ) -> Result<Self, String> {
        Self::start_full(
            identity,
            owner,
            allow_shared_reads,
            SessionExtras::default(),
            false,
        )
    }

    pub fn start_with_extras(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
        extras: SessionExtras,
    ) -> Result<Self, String> {
        Self::start_full(identity, owner, allow_shared_reads, extras, false)
    }

    pub fn start_daemon(
        identity: SessionIdentity,
        owner: impl Into<String>,
        extras: SessionExtras,
    ) -> Result<Self, String> {
        Self::start_full(identity, owner, true, extras, true)
    }

    fn start_full(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
        extras: SessionExtras,
        supports_lease: bool,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| {
            if crate::is_zh() {
                format!("无法绑定本地共享会话端口: {e}")
            } else {
                format!("Failed to bind local shared session port: {e}")
            }
        })?;
        let _ = listener.set_nonblocking(true);
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let info = ActiveSessionInfo {
            identity: identity.clone(),
            owner: owner.into(),
            pid: std::process::id(),
            port,
            allow_shared_reads,
            leased_to_pid: None,
            extras,
        };
        let file_path = session_file_for(&identity.key);
        if let Ok(json_bytes) = serde_json::to_vec_pretty(&info) {
            let _ = fs::write(&file_path, json_bytes);
        }
        let inner = Arc::new(HostInner {
            info: Mutex::new(info),
            supports_lease,
            disconnect_requested: AtomicBool::new(false),
            lease_jobs: Mutex::new(VecDeque::new()),
            memory_jobs: Mutex::new(VecDeque::new()),
            sdo_jobs: Mutex::new(VecDeque::new()),
            external_writes: Mutex::new(VecDeque::new()),
            running: AtomicBool::new(true),
        });
        let thread_inner = inner.clone();
        let worker = thread::spawn(move || {
            while thread_inner.running.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let client_inner = thread_inner.clone();
                        thread::spawn(move || handle_client(stream, &client_inner));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(12));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            inner,
            file_path,
            worker: Some(worker),
        })
    }

    pub fn info(&self) -> ActiveSessionInfo {
        self.inner
            .info
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn set_allow_shared_reads(&self, allow: bool) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.allow_shared_reads = allow;
        }
    }

    pub fn begin_lease(&self, caller_pid: u32) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.allow_shared_reads = false;
            guard.leased_to_pid = Some(caller_pid);
        }
        self.restore_session_file();
    }

    pub fn end_lease(&self) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.leased_to_pid = None;
            guard.allow_shared_reads = true;
        }
        self.restore_session_file();
    }

    pub fn restore_session_file(&self) {
        let info = self.info();
        if let Ok(json_bytes) = serde_json::to_vec_pretty(&info) {
            let _ = fs::write(&self.file_path, json_bytes);
        }
    }

    pub fn disconnect_requested(&self) -> bool {
        self.inner.disconnect_requested.load(Ordering::Relaxed)
    }

    pub fn take_lease_request(&self) -> Option<LeaseHandle> {
        let mut guard = self.inner.lease_jobs.lock().ok()?;
        guard
            .pop_front()
            .map(|(stream, caller_pid)| LeaseHandle { stream, caller_pid })
    }

    pub fn take_external_writes(&self) -> Vec<(CallerIdentity, WriteOp)> {
        let Ok(mut guard) = self.inner.external_writes.lock() else {
            return Vec::new();
        };
        guard.drain(..).collect()
    }

    pub fn service_memory(
        &self,
        mut read_fn: impl FnMut(u32, usize) -> Result<Vec<u8>, String>,
        mut write_fn: impl FnMut(u32, &[u8]) -> Result<(), String>,
    ) {
        let jobs: Vec<MemoryJob> = {
            let Ok(mut guard) = self.inner.memory_jobs.lock() else {
                return;
            };
            guard.drain(..).collect()
        };
        for job in jobs {
            match job {
                MemoryJob::Read {
                    address,
                    len,
                    reply,
                } => {
                    let _ = reply.send(read_fn(address, len));
                }
                MemoryJob::Write {
                    caller,
                    address,
                    bytes,
                    reply,
                } => {
                    let res = write_fn(address, &bytes);
                    if res.is_ok()
                        && let Ok(mut ext) = self.inner.external_writes.lock()
                    {
                        ext.push_back((caller, WriteOp::WriteMemory { address, bytes }));
                    }
                    let _ = reply.send(res);
                }
            }
        }
    }

    pub fn service_ethercat(
        &self,
        mut handler: impl FnMut(u16, u16, u8, Option<&[u8]>) -> Result<Vec<u8>, String>,
    ) {
        let jobs: Vec<SdoJob> = {
            let Ok(mut guard) = self.inner.sdo_jobs.lock() else {
                return;
            };
            guard.drain(..).collect()
        };
        for job in jobs {
            match job {
                SdoJob::Read {
                    slave,
                    index,
                    subindex,
                    reply,
                } => {
                    let _ = reply.send(handler(slave, index, subindex, None));
                }
                SdoJob::Write {
                    caller,
                    slave,
                    index,
                    subindex,
                    bytes,
                    reply,
                } => {
                    let res = handler(slave, index, subindex, Some(&bytes)).map(|_| ());
                    if res.is_ok()
                        && let Ok(mut ext) = self.inner.external_writes.lock()
                    {
                        ext.push_back((
                            caller,
                            WriteOp::WriteSdo {
                                slave,
                                index,
                                subindex,
                                bytes,
                            },
                        ));
                    }
                    let _ = reply.send(res);
                }
            }
        }
    }

    pub fn service_ethercat_master(&self, master: &mut crate::ethercat::Master) {
        self.service_ethercat(|sl, idx, sub, write_opt| match write_opt {
            None => master.sdo_read(sl, idx, sub),
            Some(bytes) => master.sdo_write(sl, idx, sub, bytes).map(|()| Vec::new()),
        });
    }
}

impl Drop for SessionShareHost {
    fn drop(&mut self) {
        self.inner.running.store(false, Ordering::Relaxed);
        if let Ok(bytes) = fs::read(&self.file_path)
            && let Ok(saved) = serde_json::from_slice::<ActiveSessionInfo>(&bytes)
            && saved.pid == std::process::id()
        {
            let _ = fs::remove_file(&self.file_path);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn handle_client(mut stream: TcpStream, host: &HostInner) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }
    let current_info = host
        .info
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    let stop_listener_after_reply = matches!(
        serde_json::from_str::<ShareRequest>(line.trim()),
        Ok(ShareRequest::Disconnect) if host.supports_lease
    );
    let response = match serde_json::from_str::<ShareRequest>(line.trim()) {
        Ok(ShareRequest::Ping) => ShareResponse::Pong(current_info),
        Ok(ShareRequest::Disconnect) => {
            if host.supports_lease {
                host.disconnect_requested.store(true, Ordering::Relaxed);
                ShareResponse::Ack
            } else {
                ShareResponse::Error(
                    crate::tr(
                        "Active session is managed by an external host application; close or disconnect it from that application",
                        "当前会话由外部宿主程序持有, 请在该程序中关闭或断开连接",
                    )
                    .into(),
                )
            }
        }
        Ok(ShareRequest::AcquireLease { caller }) => {
            if !host.supports_lease {
                ShareResponse::Error(if crate::is_zh() {
                    format!(
                        "当前连接由 {} (PID {}) 持有, 不支持独占切换",
                        current_info.owner, current_info.pid
                    )
                } else {
                    format!(
                        "Session is currently held by {} (PID {}) and cannot yield exclusive lease",
                        current_info.owner, current_info.pid
                    )
                })
            } else if let Ok(mut leases) = host.lease_jobs.lock() {
                leases.push_back((stream, caller.pid));
                return;
            } else {
                ShareResponse::Error("Lease queue unavailable".into())
            }
        }
        Ok(ShareRequest::ReadSdo {
            slave,
            index,
            subindex,
        }) => {
            if !current_info.allow_shared_reads {
                ShareResponse::Error(
                    crate::tr(
                        "Session is temporarily in exclusive mode; concurrent SDO reads unavailable",
                        "当前会话处于独占操作状态, 暂不支持共享 SDO 读取",
                    )
                    .into(),
                )
            } else {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut queue) = host.sdo_jobs.lock() {
                    queue.push_back(SdoJob::Read {
                        slave,
                        index,
                        subindex,
                        reply: tx,
                    });
                }
                match rx.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(bytes)) => ShareResponse::Sdo(bytes),
                    Ok(Err(err)) => ShareResponse::Error(err),
                    Err(_) => ShareResponse::Error(
                        crate::tr(
                            "Timed out waiting for session host to read EtherCAT SDO",
                            "等待宿主会话读取 EtherCAT SDO 超时",
                        )
                        .into(),
                    ),
                }
            }
        }
        Ok(ShareRequest::ReadMemory { address, len }) => {
            if !current_info.allow_shared_reads {
                ShareResponse::Error(
                    crate::tr(
                        "Session is temporarily in exclusive mode; concurrent memory reads unavailable",
                        "当前会话处于独占操作状态, 暂不支持共享内存读取",
                    )
                    .into(),
                )
            } else if len == 0 || len > SHARED_MEMORY_CHUNK_MAX {
                ShareResponse::Error(format!(
                    "Shared memory read size must be within 1..={SHARED_MEMORY_CHUNK_MAX}"
                ))
            } else {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut queue) = host.memory_jobs.lock() {
                    queue.push_back(MemoryJob::Read {
                        address,
                        len,
                        reply: tx,
                    });
                }
                match rx.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(bytes)) => ShareResponse::Memory(bytes),
                    Ok(Err(err)) => ShareResponse::Error(err),
                    Err(_) => ShareResponse::Error(
                        crate::tr(
                            "Timed out waiting for session host to read memory",
                            "等待宿主会话读取内存超时",
                        )
                        .into(),
                    ),
                }
            }
        }
        Ok(ShareRequest::Write { caller, op }) => match op {
            WriteOp::ReleaseForFlash => {
                if let Ok(mut ext) = host.external_writes.lock() {
                    ext.push_back((caller, WriteOp::ReleaseForFlash));
                }
                ShareResponse::Ack
            }
            WriteOp::WriteMemory { address, bytes } => {
                if !current_info.allow_shared_reads {
                    ShareResponse::Error(
                        crate::tr(
                            "Session is temporarily in exclusive mode; concurrent memory writes unavailable",
                            "当前会话处于独占操作状态, 暂不支持共享内存写入",
                        )
                        .into(),
                    )
                } else if bytes.is_empty() || bytes.len() > SHARED_MEMORY_CHUNK_MAX {
                    ShareResponse::Error(
                        crate::tr("Invalid shared memory write length", "共享内存写入长度无效")
                            .into(),
                    )
                } else {
                    let (tx, rx) = mpsc::sync_channel(1);
                    if let Ok(mut queue) = host.memory_jobs.lock() {
                        queue.push_back(MemoryJob::Write {
                            caller,
                            address,
                            bytes,
                            reply: tx,
                        });
                    }
                    match rx.recv_timeout(Duration::from_secs(4)) {
                        Ok(Ok(())) => ShareResponse::Ack,
                        Ok(Err(err)) => ShareResponse::Error(err),
                        Err(_) => ShareResponse::Error(
                            crate::tr(
                                "Timed out waiting for session host to write memory",
                                "等待宿主会话写入内存超时",
                            )
                            .into(),
                        ),
                    }
                }
            }
            WriteOp::WriteSdo {
                slave,
                index,
                subindex,
                bytes,
            } => {
                if !current_info.allow_shared_reads {
                    ShareResponse::Error(
                        crate::tr(
                            "Session is temporarily in exclusive mode; concurrent SDO writes unavailable",
                            "当前会话处于独占操作状态, 暂不支持共享 SDO 写入",
                        )
                        .into(),
                    )
                } else if bytes.is_empty() || bytes.len() > SHARED_MEMORY_CHUNK_MAX {
                    ShareResponse::Error(
                        crate::tr("Invalid shared SDO write length", "共享 SDO 写入长度无效")
                            .into(),
                    )
                } else {
                    let (tx, rx) = mpsc::sync_channel(1);
                    if let Ok(mut queue) = host.sdo_jobs.lock() {
                        queue.push_back(SdoJob::Write {
                            caller,
                            slave,
                            index,
                            subindex,
                            bytes,
                            reply: tx,
                        });
                    }
                    match rx.recv_timeout(Duration::from_secs(4)) {
                        Ok(Ok(())) => ShareResponse::Ack,
                        Ok(Err(err)) => ShareResponse::Error(err),
                        Err(_) => ShareResponse::Error(
                            crate::tr(
                                "Timed out waiting for session host to write EtherCAT SDO",
                                "等待宿主会话写入 EtherCAT SDO 超时",
                            )
                            .into(),
                        ),
                    }
                }
            }
        },
        Err(err) => ShareResponse::Error(format!("Request parse error: {err}")),
    };
    if let Ok(mut encoded) = serde_json::to_string(&response) {
        encoded.push('\n');
        let _ = stream.write_all(encoded.as_bytes());
        let _ = stream.flush();
    }
    if stop_listener_after_reply {
        host.running.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_read_and_write_forward_through_host() {
        let id = SessionIdentity::jlink(Some(999_999_991), 4000, "TEST_MCU");
        let host = SessionShareHost::start_daemon(
            id,
            "rtlink connect",
            SessionExtras {
                interface: Some("swd".into()),
                slave: None,
                speed_khz: Some(4000),
                elf: Some("test.elf".into()),
                profile: None,
            },
        )
        .unwrap();
        let active = ping_port(host.info().port).unwrap();
        assert_eq!(active.extras.elf.as_deref(), Some("test.elf"));
        let mem = Arc::new(Mutex::new(vec![0x11u8, 0x22, 0x33, 0x44]));
        let mem_worker = mem.clone();
        let running = Arc::new(AtomicBool::new(true));
        let run_flag = running.clone();
        let host_arc = Arc::new(host);
        let host_srv = host_arc.clone();
        let lease_cycles = Arc::new(AtomicU64::new(0));
        let lease_counter = lease_cycles.clone();
        let srv = thread::spawn(move || {
            while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
                if let Some(mut lease) = host_srv.take_lease_request() {
                    host_srv.begin_lease(lease.caller_pid());
                    lease.acknowledge_and_wait_release();
                    host_srv.end_lease();
                    lease.notify_resumed();
                    lease_counter.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                host_srv.service_memory(
                    |addr, len| {
                        let buf = mem_worker.lock().unwrap();
                        let start = (addr - 0x2000_0000) as usize;
                        Ok(buf[start..start + len].to_vec())
                    },
                    |addr, bytes| {
                        let mut buf = mem_worker.lock().unwrap();
                        let start = (addr - 0x2000_0000) as usize;
                        buf[start..start + bytes.len()].copy_from_slice(bytes);
                        Ok(())
                    },
                );
                thread::sleep(Duration::from_millis(5));
            }
        });
        let read_back = read_memory_shared(&active, 0x2000_0000, 4, None).unwrap();
        assert_eq!(read_back, vec![0x11, 0x22, 0x33, 0x44]);
        write_memory_shared(&active, "unit-writer", 0x2000_0000, &[0xAA, 0xBB]).unwrap();
        {
            let _lease = acquire_exclusive_lease(&active, "unit-pdo").unwrap();
            let during = ping_port(active.port).unwrap();
            assert!(!during.allow_shared_reads);
        }
        thread::sleep(Duration::from_millis(25));
        assert_eq!(lease_cycles.load(Ordering::Relaxed), 1);
        let read_after = read_memory_shared(&active, 0x2000_0000, 4, None).unwrap();
        assert_eq!(read_after, vec![0xAA, 0xBB, 0x33, 0x44]);
        disconnect_session(&active).unwrap();
        running.store(false, Ordering::Relaxed);
        srv.join().unwrap();
    }

    #[test]
    fn concurrent_ethercat_sdo_read_and_write_forward_through_host() {
        let nic = "\\Device\\NPF_{UNIT_TEST_ECAT_991}";
        let id = SessionIdentity::ethercat(nic, 1, 1000);
        let host = SessionShareHost::start_daemon(
            id,
            "rtlink connect",
            SessionExtras {
                interface: Some(nic.into()),
                slave: Some(1),
                speed_khz: None,
                elf: None,
                profile: None,
            },
        )
        .unwrap();
        let active = find_ethercat_session(nic, 2).unwrap();
        assert_eq!(extract_ethercat_interface(&active).as_deref(), Some(nic));
        assert_eq!(extract_ethercat_slave(&active), Some(1));

        let sdo_store = Arc::new(Mutex::new(std::collections::HashMap::<
            (u16, u16, u8),
            Vec<u8>,
        >::new()));
        sdo_store
            .lock()
            .unwrap()
            .insert((1, 0x6041, 0), vec![0x37, 0x02]);
        let store_worker = sdo_store.clone();
        let running = Arc::new(AtomicBool::new(true));
        let run_flag = running.clone();
        let host_arc = Arc::new(host);
        let host_srv = host_arc.clone();
        let srv = thread::spawn(move || {
            while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
                host_srv.service_ethercat(|slave, index, sub, write_opt| match write_opt {
                    None => store_worker
                        .lock()
                        .unwrap()
                        .get(&(slave, index, sub))
                        .cloned()
                        .ok_or_else(|| "SDO object not found".to_owned()),
                    Some(bytes) => {
                        store_worker
                            .lock()
                            .unwrap()
                            .insert((slave, index, sub), bytes.to_vec());
                        Ok(Vec::new())
                    }
                });
                thread::sleep(Duration::from_millis(4));
            }
        });

        let status = read_sdo_shared(&active, 1, 0x6041, 0).unwrap();
        assert_eq!(status, vec![0x37, 0x02]);
        write_sdo_shared(&active, "unit-ecat-writer", 1, 0x6040, 0, &[0x0F, 0x00]).unwrap();
        let cw = read_sdo_shared(&active, 1, 0x6040, 0).unwrap();
        assert_eq!(cw, vec![0x0F, 0x00]);
        disconnect_session(&active).unwrap();
        running.store(false, Ordering::Relaxed);
        srv.join().unwrap();
    }

    #[test]
    fn cross_process_lease_grants_exclusive_access_to_lessee_without_deadlock() {
        let id = SessionIdentity::jlink(Some(999_999_992), 4000, "HPM5E31xGNx");
        let host = SessionShareHost::start_daemon(
            id.clone(),
            "rtlink connect",
            SessionExtras {
                interface: Some("jtag".into()),
                slave: None,
                speed_khz: Some(4000),
                elf: Some("motor_drive.elf".into()),
                profile: None,
            },
        )
        .unwrap();
        let fake_daemon_pid = std::process::id().wrapping_add(10_000);
        if let Ok(mut g) = host.inner.info.lock() {
            g.pid = fake_daemon_pid;
        }
        host.restore_session_file();

        let blocked_before = ensure_exclusive_access(&id);
        assert!(blocked_before.is_err());

        let active = ping_port(host.info().port).unwrap();
        assert_eq!(active.pid, fake_daemon_pid);

        let running = Arc::new(AtomicBool::new(true));
        let run_flag = running.clone();
        let host_arc = Arc::new(host);
        let host_srv = host_arc.clone();
        let srv = thread::spawn(move || {
            while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
                if let Some(mut lease) = host_srv.take_lease_request() {
                    host_srv.begin_lease(lease.caller_pid());
                    lease.acknowledge_and_wait_release();
                    host_srv.end_lease();
                    lease.notify_resumed();
                    continue;
                }
                thread::sleep(Duration::from_millis(4));
            }
        });

        {
            let _lease = acquire_exclusive_lease(&active, "rtlink pdo").unwrap();
            let during = ping_port(active.port).unwrap();
            assert!(!during.allow_shared_reads);
            assert_eq!(during.leased_to_pid, Some(std::process::id()));
            ensure_exclusive_access(&id).expect("lessee PID must pass ensure_exclusive_access");
        }

        thread::sleep(Duration::from_millis(25));
        let blocked_after = ensure_exclusive_access(&id);
        assert!(blocked_after.is_err());

        if let Ok(mut g) = host_arc.inner.info.lock() {
            g.pid = std::process::id();
        }
        host_arc.restore_session_file();
        disconnect_session(&active).unwrap();
        running.store(false, Ordering::Relaxed);
        srv.join().unwrap();
    }
}
