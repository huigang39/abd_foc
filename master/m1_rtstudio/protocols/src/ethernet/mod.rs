pub mod fsa_v2;
pub mod fsa_v3;
pub mod ota;
pub mod ota_http;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::{Duration, Instant},
};

pub const FSA_DEFAULT_IP: &str = "192.168.137.101";
pub const FSA_DEFAULT_BASE_PORT: u16 = 2333;
pub const FSA_CTRL_PORT: u16 = 2333;
pub const FSA_COMM_PORT: u16 = 2334;
pub const FSA_FAST_PORT: u16 = 2335;
pub const FSA_SUBS_PORT: u16 = 2336;
pub const FSA_RMAIO_PORT: u16 = 2340;
pub const FSA_RMA_DB_PORT: u16 = 2341;
pub const FSA_RMA_SUB_PORT: u16 = 2342;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EthernetProtocol {
    #[default]
    Ethercat,
    FsaV3,
    FsaV2,
}

impl EthernetProtocol {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fsa_v3" | "fsav3" | "v3" | "ethernet_v3" => Self::FsaV3,
            "fsa_v2" | "fsav2" | "v2" | "ethernet_v2" => Self::FsaV2,
            _ => Self::Ethercat,
        }
    }

    pub fn try_parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ethercat" | "ecat" => Some(Self::Ethercat),
            "fsa_v3" | "fsav3" | "v3" | "ethernet_v3" => Some(Self::FsaV3),
            "fsa_v2" | "fsav2" | "v2" | "ethernet_v2" => Some(Self::FsaV2),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ethercat => "ethercat",
            Self::FsaV3 => "fsa_v3",
            Self::FsaV2 => "fsa_v2",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ethercat => "EtherCAT",
            Self::FsaV3 => "Ethernet (FSA v3)",
            Self::FsaV2 => "Ethernet (FSA v2)",
        }
    }

    pub fn is_fsa(self) -> bool {
        matches!(self, Self::FsaV3 | Self::FsaV2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsaEndpointPorts {
    pub base: u16,
    pub ctrl: u16,
    pub comm: u16,
    pub fast: u16,
    pub subs: u16,
    pub rmaio: u16,
    pub rma_db: u16,
    pub rma_sub: u16,
}

impl FsaEndpointPorts {
    pub fn from_base(base: u16) -> Result<Self, String> {
        let rma_sub = base
            .checked_add(9)
            .ok_or_else(|| format!("FSA 起始端口超出范围: {base}"))?;
        Ok(Self {
            base,
            ctrl: base,
            comm: base + 1,
            fast: base + 2,
            subs: base + 3,
            rmaio: base + 7,
            rma_db: base + 8,
            rma_sub,
        })
    }
}

impl Default for FsaEndpointPorts {
    fn default() -> Self {
        Self {
            base: FSA_DEFAULT_BASE_PORT,
            ctrl: FSA_CTRL_PORT,
            comm: FSA_COMM_PORT,
            fast: FSA_FAST_PORT,
            subs: FSA_SUBS_PORT,
            rmaio: FSA_RMAIO_PORT,
            rma_db: FSA_RMA_DB_PORT,
            rma_sub: FSA_RMA_SUB_PORT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FsaEndpoint {
    pub ip: Ipv4Addr,
    pub ports: FsaEndpointPorts,
}

impl FsaEndpoint {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let target = if trimmed.is_empty() {
            FSA_DEFAULT_IP
        } else {
            trimmed
        };
        if let Some((ip_raw, port_raw)) = target.split_once(':') {
            let ip: Ipv4Addr = ip_raw
                .trim()
                .parse()
                .map_err(|_| format!("无效的以太网目标 IPv4 地址: \"{ip_raw}\""))?;
            let base: u16 = port_raw
                .trim()
                .parse()
                .map_err(|_| format!("无效的以太网基础端口: \"{port_raw}\""))?;
            if base == 0 {
                return Err("以太网基础端口不能为 0".into());
            }
            let ports = if base == FSA_COMM_PORT {
                FsaEndpointPorts::default()
            } else {
                FsaEndpointPorts::from_base(base)?
            };
            Ok(Self { ip, ports })
        } else {
            let ip: Ipv4Addr = target
                .parse()
                .map_err(|_| format!("无效的以太网目标 IPv4 地址: \"{target}\""))?;
            Ok(Self {
                ip,
                ports: FsaEndpointPorts::default(),
            })
        }
    }

    pub fn canonical_host(&self) -> String {
        if self.ports.base == FSA_DEFAULT_BASE_PORT {
            self.ip.to_string()
        } else {
            format!("{}:{}", self.ip, self.ports.base)
        }
    }

    pub fn ctrl_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.ctrl)
    }

    pub fn comm_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.comm)
    }

    pub fn fast_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.fast)
    }

    pub fn subs_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.subs)
    }

    pub fn rmaio_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.rmaio)
    }

    pub fn rma_sub_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.ip, self.ports.rma_sub)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaDiscoveredDevice {
    pub ip: String,
    pub endpoint: String,
    pub protocol: String,
    pub name: String,
    pub model: String,
    pub actuator_type: String,
    pub serial_number: String,
    pub uid: String,
    pub mac_address: String,
    pub firmware_version: String,
    pub driver_version: String,
    pub ota_status: String,
    pub ota_driver_status: String,
}

pub fn is_generic_device_model(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return true;
    }
    matches!(
        t.to_ascii_lowercase().as_str(),
        "actuator"
            | "fsa"
            | "fsa actuator"
            | "fsa_actuator"
            | "fsa-actuator"
            | "fsa_v3"
            | "fsa_v2"
            | "fsav3"
            | "fsav2"
            | "ethernet (fsa v3)"
            | "ethernet (fsa v2)"
            | "motor"
            | "driver"
            | "device"
            | "joint"
            | "unknown"
            | "unnamed"
            | "default"
            | "null"
            | "none"
            | "n/a"
            | "canopen"
    )
}

pub fn clean_device_model(raw: &str) -> Option<&str> {
    let t = raw.trim();
    (!is_generic_device_model(t)).then_some(t)
}

impl FsaDiscoveredDevice {
    pub fn effective_model(&self) -> Option<&str> {
        clean_device_model(&self.model)
            .or_else(|| clean_device_model(&self.actuator_type))
            .or_else(|| clean_device_model(&self.name))
    }

    pub fn version_summary(&self) -> String {
        if self.protocol == "fsa_v2" {
            let comm = if self.firmware_version.is_empty() {
                "-"
            } else {
                &self.firmware_version
            };
            let drv = if self.driver_version.is_empty() {
                "-"
            } else {
                &self.driver_version
            };
            format!("通信 {comm} · 驱动 {drv}")
        } else if !self.firmware_version.is_empty() {
            format!("MCU {}", self.firmware_version)
        } else {
            "-".into()
        }
    }

    pub fn display_label(&self) -> String {
        let proto_tag = if self.protocol == "fsa_v3" {
            "FSA v3"
        } else {
            "FSA v2"
        };
        let title = self
            .effective_model()
            .or_else(|| (!self.name.trim().is_empty()).then_some(self.name.trim()))
            .or_else(|| {
                (!self.actuator_type.trim().is_empty()).then_some(self.actuator_type.trim())
            })
            .unwrap_or("Actuator");
        format!("{} · {} · {}", self.endpoint, proto_tag, title)
    }
}

pub fn parse_root_json_to_device(
    endpoint: FsaEndpoint,
    val: &Value,
) -> Option<FsaDiscoveredDevice> {
    let obj = val.as_object()?;
    let fw = obj
        .get("firmware_version")
        .or_else(|| obj.get("mcu_fw_version"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let drv = obj
        .get("driver_version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let proto_ver = obj.get("protocol_version").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    });
    let has_v2_fields = obj.contains_key("driver_version")
        || obj.contains_key("OTAstatus")
        || obj.contains_key("OTADriverstatus");
    let is_v3 = proto_ver == Some(3)
        || obj.contains_key("mcu_fw_version")
        || (!has_v2_fields && fw.starts_with("3."));
    if fw.is_empty() && drv.is_empty() && !obj.contains_key("type") && !obj.contains_key("model") {
        return None;
    }
    let protocol = if is_v3 { "fsa_v3" } else { "fsa_v2" }.to_owned();
    let str_field = |k: &str| {
        obj.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let raw_model = str_field("model");
    let model = clean_device_model(&raw_model)
        .map(str::to_owned)
        .unwrap_or_default();
    Some(FsaDiscoveredDevice {
        ip: endpoint.ip.to_string(),
        endpoint: endpoint.canonical_host(),
        protocol,
        name: str_field("name"),
        model,
        actuator_type: str_field("type"),
        serial_number: str_field("sn"),
        uid: str_field("uid"),
        mac_address: str_field("mac_address"),
        firmware_version: fw,
        driver_version: drv,
        ota_status: str_field("OTAstatus"),
        ota_driver_status: str_field("OTADriverstatus"),
    })
}

pub fn probe_fsa_device(
    endpoint: FsaEndpoint,
    timeout: Duration,
) -> Result<FsaDiscoveredDevice, String> {
    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
        .map_err(|e| format!("绑定以太网探测 UDP 套接字失败: {e}"))?;
    let _ = sock.set_read_timeout(Some(timeout.max(Duration::from_millis(40))));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(300)));
    let req_root = serde_json::to_vec(&json!({
        "property": "COMM_GET_ROOT",
        "method": "GET",
        "reqTarget": "/"
    }))
    .unwrap_or_default();
    let req_bcast = serde_json::to_vec(&json!({
        "method": "GET",
        "reqTarget": "/broadcast",
        "property": ""
    }))
    .unwrap_or_default();

    let target = SocketAddr::V4(endpoint.comm_addr());
    let _ = sock.send_to(&req_root, target);
    let _ = sock.send_to(&req_bcast, target);

    let deadline = Instant::now() + timeout.max(Duration::from_millis(50));
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, src)) if n > 0 => {
                let slice = trim_c_json_bytes(&buf[..n]);
                if let Ok(val) = serde_json::from_slice::<Value>(slice) {
                    let ep = if let SocketAddr::V4(v4) = src {
                        if endpoint.ports.base == FSA_DEFAULT_BASE_PORT {
                            FsaEndpoint {
                                ip: *v4.ip(),
                                ports: FsaEndpointPorts::default(),
                            }
                        } else {
                            endpoint
                        }
                    } else {
                        endpoint
                    };
                    if let Some(mut dev) = parse_root_json_to_device(ep, &val) {
                        if dev.protocol == "fsa_v3"
                            && clean_device_model(&dev.model).is_none()
                            && let Some(rma_model) =
                                fsa_v3::query_v3_rma_model(ep, Duration::from_millis(80))
                        {
                            dev.model = rma_model.clone();
                            if clean_device_model(&dev.actuator_type).is_none() {
                                dev.actuator_type = rma_model;
                            }
                        }
                        return Ok(dev);
                    }
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    Err(format!(
        "未在 {} (UDP 端口 {}) 检测到 FSA 执行器响应",
        endpoint.canonical_host(),
        endpoint.ports.comm
    ))
}

pub fn discover_fsa_devices(
    target_hint: Option<&str>,
    protocol_filter: Option<EthernetProtocol>,
    timeout: Duration,
) -> Vec<FsaDiscoveredDevice> {
    let mut found: BTreeMap<String, FsaDiscoveredDevice> = BTreeMap::new();
    let per_wait = timeout.clamp(Duration::from_millis(60), Duration::from_millis(600));

    if let Some(hint) = target_hint.map(str::trim).filter(|s| !s.is_empty())
        && let Ok(ep) = FsaEndpoint::parse(hint)
        && let Ok(dev) = probe_fsa_device(ep, per_wait)
        && protocol_filter.is_none_or(|f| dev.protocol == f.as_str())
    {
        found.insert(dev.endpoint.clone(), dev);
    }

    if let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) {
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(45)));
        let req_bcast = serde_json::to_vec(&json!({
            "method": "GET",
            "reqTarget": "/broadcast",
            "property": ""
        }))
        .unwrap_or_default();
        let req_root = serde_json::to_vec(&json!({
            "property": "COMM_GET_ROOT",
            "method": "GET",
            "reqTarget": "/"
        }))
        .unwrap_or_default();

        let mut targets = vec![
            SocketAddrV4::new(Ipv4Addr::BROADCAST, FSA_COMM_PORT),
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 137, 255), FSA_COMM_PORT),
            SocketAddrV4::new(Ipv4Addr::new(192, 168, 137, 101), FSA_COMM_PORT),
        ];
        if let Ok(outbound) =
            discover_outbound_ipv4(Ipv4Addr::new(192, 168, 137, 101), FSA_COMM_PORT)
            && !outbound.is_loopback()
        {
            let oct = outbound.octets();
            let subnet_bcast =
                SocketAddrV4::new(Ipv4Addr::new(oct[0], oct[1], oct[2], 255), FSA_COMM_PORT);
            if !targets.contains(&subnet_bcast) {
                targets.push(subnet_bcast);
            }
        }
        for dst in &targets {
            let _ = sock.send_to(&req_bcast, SocketAddr::V4(*dst));
            let _ = sock.send_to(&req_root, SocketAddr::V4(*dst));
        }

        let deadline = Instant::now() + per_wait;
        let mut buf = [0u8; 2048];
        while Instant::now() < deadline {
            match sock.recv_from(&mut buf) {
                Ok((n, SocketAddr::V4(src))) if n > 0 => {
                    let slice = trim_c_json_bytes(&buf[..n]);
                    if let Ok(val) = serde_json::from_slice::<Value>(slice) {
                        let ep = FsaEndpoint {
                            ip: *src.ip(),
                            ports: FsaEndpointPorts::default(),
                        };
                        if let Some(dev) = parse_root_json_to_device(ep, &val)
                            && protocol_filter.is_none_or(|f| dev.protocol == f.as_str())
                        {
                            found.insert(dev.endpoint.clone(), dev);
                        }
                    }
                }
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }
    }

    for dev in found.values_mut() {
        if dev.protocol == "fsa_v3"
            && clean_device_model(&dev.model).is_none()
            && let Ok(ep) = FsaEndpoint::parse(&dev.endpoint)
            && let Some(rma_model) = fsa_v3::query_v3_rma_model(ep, Duration::from_millis(80))
        {
            dev.model = rma_model.clone();
            if clean_device_model(&dev.actuator_type).is_none() {
                dev.actuator_type = rma_model;
            }
        }
    }

    found.into_values().collect()
}

pub fn discover_outbound_ipv4(target_ip: Ipv4Addr, target_port: u16) -> Result<Ipv4Addr, String> {
    if target_ip.is_loopback() {
        return Ok(Ipv4Addr::LOCALHOST);
    }
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| format!("无法创建本机路由探测套接字: {e}"))?;
    sock.connect(SocketAddrV4::new(target_ip, target_port.max(1)))
        .map_err(|e| format!("无法确定通往 {target_ip} 的本机网卡 IP: {e}"))?;
    match sock
        .local_addr()
        .map_err(|e| format!("读取本机网卡地址失败: {e}"))?
    {
        SocketAddr::V4(v4) if !v4.ip().is_unspecified() => Ok(*v4.ip()),
        _ => Err(format!("通往 {target_ip} 的本机 IPv4 地址无效")),
    }
}

pub fn trim_c_json_bytes(raw: &[u8]) -> &[u8] {
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    let trimmed = &raw[..end];
    let start = trimmed
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(0);
    &trimmed[start..]
}

pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub fn build_fsa_v3_ota_image(payload_body: &[u8]) -> Vec<u8> {
    let crc = crc32_ieee(payload_body);
    let mut out = Vec::with_capacity(4 + payload_body.len());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(payload_body);
    out
}

pub fn encode_rmaio_frame_head_for_test(frame_type: u32, cnt: u16) -> [u8; 4] {
    let head = ((frame_type & 0xF) << 4) | (u32::from(cnt) << 16);
    head.to_le_bytes()
}

pub fn verify_fsa_v3_ota_image(image: &[u8]) -> Result<u32, String> {
    if image.len() < 16 {
        return Err(format!(
            "FSA v3 OTA 固件长度过短 ({} B), 不是有效的 fsav3_ota.bin 镜像",
            image.len()
        ));
    }
    let expected = u32::from_le_bytes([image[0], image[1], image[2], image[3]]);
    let actual = crc32_ieee(&image[4..]);
    if expected != actual {
        return Err(format!(
            "FSA v3 OTA 固件 CRC32 校验失败 (头部 0x{expected:08X} != 实际 0x{actual:08X})"
        ));
    }
    Ok(actual)
}

fn parse_version_segment(seg: &str) -> (u64, &str) {
    let trimmed = seg.trim().trim_start_matches(['v', 'V']);
    let digit_end = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let num = trimmed[..digit_end].parse::<u64>().unwrap_or(0);
    let suffix = &trimmed[digit_end..];
    (num, suffix)
}

pub fn compare_dotted_versions(a: &str, b: &str) -> Ordering {
    let sa: Vec<&str> = a.trim().trim_start_matches(['v', 'V']).split('.').collect();
    let sb: Vec<&str> = b.trim().trim_start_matches(['v', 'V']).split('.').collect();
    let len = sa.len().max(sb.len());
    for idx in 0..len {
        let (na, sufa) = sa
            .get(idx)
            .copied()
            .map(parse_version_segment)
            .unwrap_or((0, ""));
        let (nb, sufb) = sb
            .get(idx)
            .copied()
            .map(parse_version_segment)
            .unwrap_or((0, ""));
        match na.cmp(&nb) {
            Ordering::Equal => match sufa.cmp(sufb) {
                Ordering::Equal => continue,
                other => return other,
            },
            other => return other,
        }
    }
    Ordering::Equal
}
