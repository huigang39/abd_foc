use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use iroh::EndpointAddr;
use iroh_base::{EndpointId, RelayUrl, TransportAddr};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::SocketAddr,
    str::FromStr,
};

pub const TICKET_PREFIX: &str = "rtlink1:";
const MAX_TICKET_INFLATED_BYTES: usize = 65_536;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemotePermission {
    #[default]
    Control,
    Readonly,
}

impl RemotePermission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::Readonly => "readonly",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Control => "协同控制",
            Self::Readonly => "只读观摩",
        }
    }

    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("readonly" | "read_only" | "view" | "observe") => Self::Readonly,
            _ => Self::Control,
        }
    }

    pub fn validate_remote_action(self, action: &str) -> Result<(), String> {
        if is_forbidden_remote_action(action) {
            return Err(format!("安全策略已禁止远端执行此高危或本机操作 ({action})"));
        }
        if is_readonly_safe_action(action) {
            return Ok(());
        }
        match self {
            Self::Control => Ok(()),
            Self::Readonly => Err("主机当前为只读观摩模式, 远端无权下发控制或改参指令".into()),
        }
    }
}

pub fn is_forbidden_remote_action(action: &str) -> bool {
    action.starts_with("remote.")
        || matches!(
            action,
            "update.transfer"
                | "device.erase_backup"
                | "device.load_description"
                | "server.shutdown"
                | "daemon.shutdown"
                | "records.characteristic"
                | "pdo.inject"
                | "test.virtual_config"
                | "test.inject_fault"
                | "test.clear_condition"
                | "test.virtual_reboot"
        )
}

pub fn is_readonly_safe_action(action: &str) -> bool {
    matches!(
        action,
        "ping"
            | "daemon.info"
            | "device.query"
            | "device.identify"
            | "pdo.read"
            | "sdo.read"
            | "diagnostics.profiling"
            | "diagnostics.events"
            | "bench.sample"
            | "test.virtual_state"
    )
}

pub fn is_motion_lease_action(action: &str) -> bool {
    matches!(
        action,
        "device.enable"
            | "pdo.enable_neutral"
            | "pdo.write"
            | "pdo.jog"
            | "waveform.toggle"
            | "trajectory.toggle"
            | "workflow.start"
            | "gravity.start_id"
            | "gravity.toggle_comp"
            | "sysid.start"
            | "sound.toggle_play"
            | "audio.toggle_play"
            | "audio.mic_toggle"
            | "band.toggle_play"
            | "acoustic.start"
    )
}

pub fn should_audit_log_action(action: &str) -> bool {
    !is_readonly_safe_action(action)
        && !matches!(
            action,
            "pdo.write"
                | "pdo.tune"
                | "sound.live_note"
                | "band.live_note"
                | "band.live_drum"
                | "scope.set_channels"
        )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTicket {
    pub version: u8,
    pub endpoint_id: String,
    pub addrs: Vec<String>,
    pub relays: Vec<String>,
    pub token: String,
    pub permission: RemotePermission,
    pub host_label: String,
}

impl RemoteTicket {
    pub fn from_endpoint(
        addr: &EndpointAddr,
        token: String,
        permission: RemotePermission,
        host_label: String,
    ) -> Self {
        let mut addrs: Vec<String> = addr.ip_addrs().map(ToString::to_string).collect();
        addrs.sort();
        addrs.dedup();
        let mut relays: Vec<String> = addr.relay_urls().map(ToString::to_string).collect();
        relays.sort();
        relays.dedup();
        Self {
            version: 1,
            endpoint_id: addr.id.to_string(),
            addrs,
            relays,
            token,
            permission,
            host_label,
        }
    }

    pub fn encode(&self) -> Result<String, String> {
        let json_bytes =
            serde_json::to_vec(self).map_err(|e| format!("序列化远程连接码失败: {e}"))?;
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        encoder
            .write_all(&json_bytes)
            .map_err(|e| format!("压缩远程连接码失败: {e}"))?;
        let compressed = encoder
            .finish()
            .map_err(|e| format!("生成远程连接码失败: {e}"))?;
        Ok(format!(
            "{TICKET_PREFIX}{}",
            URL_SAFE_NO_PAD.encode(&compressed)
        ))
    }

    pub fn decode(raw: &str) -> Result<Self, String> {
        let extracted = extract_ticket_body(raw).ok_or_else(|| "连接码无效".to_owned())?;
        let compressed = URL_SAFE_NO_PAD
            .decode(extracted)
            .map_err(|_| "连接码格式损坏, 请重新复制完整的 rtlink1: 连接码".to_owned())?;
        let mut decoder =
            DeflateDecoder::new(&compressed[..]).take((MAX_TICKET_INFLATED_BYTES + 1) as u64);
        let mut json_bytes = Vec::new();
        decoder
            .read_to_end(&mut json_bytes)
            .map_err(|_| "连接码校验失败, 请确认双方软件版本一致".to_owned())?;
        if json_bytes.len() > MAX_TICKET_INFLATED_BYTES {
            return Err("连接码数据超出安全上限".into());
        }
        let parsed: Self = serde_json::from_slice(&json_bytes)
            .map_err(|_| "解析连接码内容失败, 请核对连接码是否完整".to_owned())?;
        if parsed.version != 1 {
            return Err(format!(
                "不支持的连接码协议版本 (v{}), 请升级上位机版本",
                parsed.version
            ));
        }
        let _ = EndpointId::from_str(parsed.endpoint_id.trim())
            .map_err(|_| "连接码中的节点公钥无效".to_owned())?;
        if parsed.token.trim().len() < 16 {
            return Err("连接码缺少有效的会话鉴权密钥".into());
        }
        Ok(parsed)
    }

    pub fn to_endpoint_addr(&self) -> Result<EndpointAddr, String> {
        let id = EndpointId::from_str(self.endpoint_id.trim())
            .map_err(|_| "连接码中的节点公钥无效".to_owned())?;
        let ip_iter = self
            .addrs
            .iter()
            .filter_map(|s| SocketAddr::from_str(s.trim()).ok())
            .map(TransportAddr::Ip);
        let relay_iter = self
            .relays
            .iter()
            .filter_map(|s| RelayUrl::from_str(s.trim()).ok())
            .map(TransportAddr::Relay);
        Ok(EndpointAddr::from_parts(id, ip_iter.chain(relay_iter)))
    }
}

fn extract_ticket_body(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let idx = trimmed.find(TICKET_PREFIX)?;
    let after = &trimmed[idx + TICKET_PREFIX.len()..];
    let len = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
        .count();
    (len >= 12).then_some(&after[..len])
}

pub fn generate_session_token() -> Result<String, String> {
    let rng = SystemRandom::new();
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes)
        .map_err(|_| "生成会话随机密钥失败".to_owned())?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

pub fn tokens_equal_ct(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn default_machine_label() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ABD-FOC".into())
}
