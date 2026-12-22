mod host;
pub use host::SessionShareHost;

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
#[serde(rename_all = "camelCase")]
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
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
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
                if crate::transport::is_zh() {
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
                if crate::transport::is_zh() {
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
            Self::ReleaseForFlash => crate::transport::tr(
                "flash programming (releasing connection)",
                "烧录 (暂时释放连接)",
            )
            .into(),
        }
    }
}

pub fn concurrent_write_warning(caller: &CallerIdentity, op: &WriteOp) -> String {
    if crate::transport::is_zh() {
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
#[serde(rename_all = "camelCase")]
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
#[serde(rename_all = "camelCase")]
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
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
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
#[serde(rename_all = "snake_case")]
enum ShareResponse {
    Pong(Box<ActiveSessionInfo>),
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
        if crate::transport::is_zh() {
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
        if crate::transport::is_zh() {
            format!("发送共享会话请求失败: {e}")
        } else {
            format!("Failed to send shared session request: {e}")
        }
    })?;
    stream.flush().ok();
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).map_err(|e| {
        if crate::transport::is_zh() {
            format!("读取共享会话响应失败: {e}")
        } else {
            format!("Failed to read shared session response: {e}")
        }
    })?;
    serde_json::from_str(resp_line.trim()).map_err(|e| {
        if crate::transport::is_zh() {
            format!("解析共享会话响应失败: {e}")
        } else {
            format!("Failed to parse shared session response: {e}")
        }
    })
}

fn ping_port(port: u16) -> Option<ActiveSessionInfo> {
    match send_request(port, &ShareRequest::Ping, Duration::from_millis(400)).ok()? {
        ShareResponse::Pong(info) => Some(*info),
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
        _ => Err(crate::transport::tr(
            "Multiple active J-Link sessions detected; specify target probe via --probe <serial>",
            "检测到多个活动的 J-Link 会话, 请通过 --probe <序列号> 指定目标调试器",
        )
        .into()),
    }
}

pub fn require_jlink_session(probe: Option<u32>) -> Result<ActiveSessionInfo, String> {
    find_jlink_session(probe)?.ok_or_else(|| {
        crate::transport::tr(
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
            return Err(crate::transport::tr(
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
    Err(if crate::transport::is_zh() {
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
        if crate::transport::is_zh() {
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
        _ => Err(crate::transport::tr(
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
        _ => Err(crate::transport::tr(
            "Multiple active EtherCAT sessions detected; specify target adapter via --interface <nic>",
            "检测到多个活动的 EtherCAT 会话, 请通过 --interface <网卡名> 指定目标网卡",
        )
        .into()),
    }
}

pub fn require_ethercat_session(interface: Option<&str>) -> Result<ActiveSessionInfo, String> {
    find_ethercat_session_any(interface)?.ok_or_else(|| {
        crate::transport::tr(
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
            return Err(if crate::transport::is_zh() {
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
        return Err(if crate::transport::is_zh() {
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
            crate::transport::tr(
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
                return Err(crate::transport::tr(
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
            if crate::transport::is_zh() {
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
        return Err(if crate::transport::is_zh() {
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
        _ => Err(crate::transport::tr(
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
        return Err(if crate::transport::is_zh() {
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
        _ => Err(crate::transport::tr(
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
        return Err(if crate::transport::is_zh() {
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
        _ => Err(crate::transport::tr(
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
            return Err(crate::transport::tr(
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
    Err(if crate::transport::is_zh() {
        format!("{} 未在 8 s 内释放连接", info.owner)
    } else {
        format!("{} did not release connection within 8 s", info.owner)
    })
}
