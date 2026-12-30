mod binding;
mod io;
#[cfg(test)]
mod tests;

pub use binding::ResolvedBinding;
pub use io::ObjectIo;

use crate::transport::{
    DebugInterface, LiveAttach, MemoryVariable, ScalarType, TransportKind,
    ethercat::Master,
    jlink::{ffi::Jlink, symbols, tuning},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConnection {
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default)]
    pub interface: Option<DebugInterface>,
    #[serde(default)]
    pub speed_khz: Option<u32>,
    #[serde(default)]
    pub probe: Option<u32>,
    #[serde(default)]
    pub elf: Option<String>,
    #[serde(default)]
    pub ethercat_interface: Option<String>,
    #[serde(default)]
    pub slave: Option<u16>,
    #[serde(default)]
    pub esi: Vec<String>,
    #[serde(default)]
    pub flash_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_vector_address: Option<String>,
    #[serde(default)]
    pub flash_bytes: Option<String>,
    #[serde(default)]
    pub protected_regions: Vec<String>,
    #[serde(default)]
    pub live_attach: Option<LiveAttach>,
    #[serde(default)]
    pub supports_ethercat: bool,
    #[serde(default)]
    pub supports_canfd: bool,
    #[serde(default)]
    pub mailbox_address: Option<String>,
    #[serde(default)]
    pub sdo_mailbox_address: Option<String>,
    #[serde(default)]
    pub identity_address: Option<String>,
    #[serde(default)]
    pub uid_address: Option<String>,
    #[serde(default)]
    pub uid_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<MailboxProtocolSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canfd: Option<crate::transport::canfd::CanFdProfileSpec>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxTargetRoute {
    #[serde(default)]
    pub modes: Vec<i64>,
    pub offset: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxProtocolSpec {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub size: usize,
    #[serde(default)]
    pub magic: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub lease_us: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_timeout_us: Option<u32>,
    #[serde(default)]
    pub enable_sequence: Vec<u16>,
    #[serde(default)]
    pub target_routing: Vec<MailboxTargetRoute>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox_offset: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_shift: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_mask: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEntry {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub symbol: Option<String>,
    #[serde(default)]
    pub index: Option<String>,
    #[serde(default)]
    pub binding: Option<ObjectBinding>,
    #[serde(rename = "type", default = "default_scalar_name")]
    pub data_type: String,
    #[serde(default = "default_little_endian")]
    pub little_endian: bool,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default)]
    pub offset: f64,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub exclusive_min: bool,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default = "default_writable")]
    pub writable: bool,
    #[serde(default)]
    pub default_value: Option<Value>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default, alias = "options")]
    pub enum_labels: BTreeMap<String, String>,
    #[serde(default)]
    pub hz: Option<f64>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub signal: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

fn default_scalar_name() -> String {
    "f32".into()
}

fn default_little_endian() -> bool {
    true
}

fn default_scale() -> f64 {
    1.0
}

fn default_writable() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdoProfile {
    #[serde(default)]
    pub default_hz: Option<f64>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub torque_calibration: Vec<[f32; 2]>,
    #[serde(default)]
    pub txpdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub rxpdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub host_commands: Vec<ObjectEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCustomExtensions {
    #[serde(default)]
    pub sdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub txpdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub rxpdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub host_commands: Vec<ObjectEntry>,
    #[serde(default)]
    pub panels: Vec<Value>,
    #[serde(default)]
    pub workflows: Vec<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_fingerprint: Option<String>,
    #[serde(default)]
    pub schema: Option<String>,
    #[serde(default)]
    pub schema_version: Option<u32>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub companion_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<rt_shared::contracts::DeviceCapabilities>,
    #[serde(default)]
    pub connection: ProfileConnection,
    #[serde(default)]
    pub diagnostics: Value,
    #[serde(default)]
    pub sdo: Vec<ObjectEntry>,
    #[serde(default)]
    pub pdo: PdoProfile,
    #[serde(default)]
    pub panels: Vec<Value>,
    #[serde(default)]
    pub workflows: Vec<Value>,
    #[serde(default)]
    pub custom: ProfileCustomExtensions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project_unsaved: bool,
}

pub fn parse_hex_or_u32(raw: &str, label: &str) -> Result<u32, String> {
    let cleaned = rt_shared::strip_number_separators(raw);
    if let Some(hex) = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).map_err(|_| format!("无效的{label}十六进制数\"{raw}\""))
    } else {
        cleaned
            .parse::<u32>()
            .map_err(|_| format!("无效的{label}整数\"{raw}\""))
    }
}

pub fn parse_object_index(raw: &str) -> Result<(u16, u8), String> {
    let (idx_s, sub_s) = raw
        .trim()
        .split_once(':')
        .ok_or_else(|| format!("对象索引格式须为 0xINDEX:0xSUB (当前: \"{raw}\")"))?;
    let index = u16::try_from(parse_hex_or_u32(idx_s, "Object Index")?)
        .map_err(|_| format!("Object Index 超出 16 位范围: {idx_s}"))?;
    let sub = u8::try_from(parse_hex_or_u32(sub_s, "SubIndex")?)
        .map_err(|_| format!("SubIndex 超出 8 位范围: {sub_s}"))?;
    Ok((index, sub))
}

impl DeviceProfile {
    pub fn normalized(mut self) -> Self {
        for (entries, overrides) in [
            (&mut self.sdo, &mut self.custom.sdo),
            (&mut self.pdo.txpdo, &mut self.custom.txpdo),
            (&mut self.pdo.rxpdo, &mut self.custom.rxpdo),
            (&mut self.pdo.host_commands, &mut self.custom.host_commands),
        ] {
            for item in std::mem::take(overrides) {
                if let Some(pos) = entries.iter().position(|e| e.key() == item.key()) {
                    entries[pos] = item;
                } else {
                    entries.push(item);
                }
            }
        }
        for (entries, overrides) in [
            (&mut self.panels, &mut self.custom.panels),
            (&mut self.workflows, &mut self.custom.workflows),
        ] {
            for item in std::mem::take(overrides) {
                let id = item["id"].as_str().unwrap_or("");
                if !id.is_empty()
                    && let Some(pos) = entries.iter().position(|e| e["id"].as_str() == Some(id))
                {
                    entries[pos] = item;
                } else {
                    entries.push(item);
                }
            }
        }
        self
    }

    pub fn mailbox_base_address(&self) -> Option<u32> {
        let raw = self.connection.mailbox_address.as_deref()?.trim();
        parse_hex_or_u32(raw, "mailboxAddress").ok()
    }

    pub fn uid_spec(&self) -> Option<(u32, usize)> {
        let raw = self.connection.uid_address.as_deref()?.trim();
        let addr = parse_hex_or_u32(raw, "uidAddress").ok()?;
        let bytes = self.connection.uid_bytes?;
        (addr != 0 && (1..=32).contains(&bytes)).then_some((addr, bytes))
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("无法读取 Profile 文件 {}: {e}", path.display()))?;
        let mut profile: Self = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Profile JSON 解析失败 ({}): {e}", path.display()))?;
        profile = profile.normalized();
        profile.base_dir = path.parent().map(Path::to_path_buf);
        Ok(profile)
    }

    pub fn discover_optional(explicit: Option<&str>) -> Result<Option<Self>, String> {
        if let Some(p) = explicit {
            return Self::load_from_path(Path::new(p)).map(Some);
        }
        if let Ok(env_path) = std::env::var("RTLINK_PROFILE")
            && !env_path.trim().is_empty()
        {
            return Self::load_from_path(Path::new(env_path.trim())).map(Some);
        }
        let local = Path::new("rtlink.profile.json");
        if local.is_file() {
            return Self::load_from_path(local).map(Some);
        }
        Ok(None)
    }

    pub fn resolved_elf(&self, cli_elf: Option<&str>) -> Option<PathBuf> {
        if let Some(p) = cli_elf {
            return Some(PathBuf::from(p));
        }
        let rel = self.connection.elf.as_deref()?.trim();
        if rel.is_empty() {
            return None;
        }
        let path = PathBuf::from(rel);
        if path.is_absolute() {
            Some(path)
        } else if let Some(base) = &self.base_dir {
            Some(base.join(path))
        } else {
            Some(path)
        }
    }

    pub fn resolved_esi_files(&self) -> Vec<PathBuf> {
        self.connection
            .esi
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|rel| {
                let p = PathBuf::from(rel.trim());
                if p.is_absolute() {
                    p
                } else if let Some(base) = &self.base_dir {
                    base.join(p)
                } else {
                    p
                }
            })
            .collect()
    }

    pub fn default_transport(&self) -> Option<TransportKind> {
        match self
            .connection
            .transport
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("ethernet") => Some(TransportKind::Ethernet),
            Some("debugger") => Some(TransportKind::Debugger),
            Some("can") => Some(TransportKind::Can),
            Some("serial" | "rs485" | "uart") => Some(TransportKind::Serial),
            _ => None,
        }
    }

    pub fn protected_ranges(&self) -> Result<Vec<Range<u32>>, String> {
        let mut out = Vec::new();
        for spec in &self.connection.protected_regions {
            let (s_raw, e_raw) = spec
                .split_once(':')
                .or_else(|| spec.split_once(".."))
                .ok_or_else(|| format!("Profile 保护区间\"{spec}\"格式无效, 应为 0xSTART:0xEND"))?;
            let start = parse_hex_or_u32(s_raw, "保护起始地址")?;
            let end = parse_hex_or_u32(e_raw, "保护结束地址")?;
            if end <= start {
                return Err(format!("Profile 保护区间\"{spec}\"结束地址须大于起始地址"));
            }
            out.push(start..end);
        }
        Ok(out)
    }

    pub fn find_sdo(&self, query: &str) -> Option<&ObjectEntry> {
        self.sdo.iter().find(|e| e.matches_query(query))
    }

    pub fn find_any(&self, query: &str) -> Option<&ObjectEntry> {
        self.find_sdo(query)
            .or_else(|| self.pdo.txpdo.iter().find(|e| e.matches_query(query)))
            .or_else(|| self.pdo.rxpdo.iter().find(|e| e.matches_query(query)))
    }
}
