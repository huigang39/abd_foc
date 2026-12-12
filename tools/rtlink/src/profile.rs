use crate::{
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
    pub parameters_address: Option<String>,
    #[serde(default)]
    pub identity_address: Option<String>,
    #[serde(default)]
    pub uid_address: Option<String>,
    #[serde(default)]
    pub uid_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<MailboxProtocolSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canfd: Option<crate::canfd::CanFdProfileSpec>,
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
    #[serde(default, alias = "sdo")]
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
    #[serde(default)]
    pub schema: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub companion_scope_profile: Option<String>,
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
}

pub fn parse_hex_or_u32(raw: &str, label: &str) -> Result<u32, String> {
    let cleaned = raw.trim().replace('_', "");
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedBinding {
    Memory {
        address: u32,
        scalar: ScalarType,
        little_endian: bool,
    },
    BusObject {
        index: u16,
        subindex: u8,
        scalar: ScalarType,
    },
}

impl ObjectEntry {
    pub fn key(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }

    pub fn display_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    pub fn effective_address(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.address.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.address.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn effective_symbol(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.symbol.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.symbol.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn effective_mailbox_offset(&self) -> Option<u32> {
        self.binding.as_ref().and_then(|b| b.mailbox_offset)
    }

    pub fn effective_index(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.index.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.index.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn binding_summary(&self) -> String {
        if let Some(idx) = self.effective_index()
            && let Some(sym) = self.effective_symbol()
        {
            format!("{idx} · {sym}")
        } else if let Some(idx) = self.effective_index() {
            idx.to_owned()
        } else if let Some(sym) = self.effective_symbol() {
            sym.to_owned()
        } else if let Some(addr) = self.effective_address() {
            addr.to_owned()
        } else {
            "-".to_owned()
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim();
        self.key().eq_ignore_ascii_case(q)
            || self.name.eq_ignore_ascii_case(q)
            || self
                .label
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case(q))
            || self
                .effective_symbol()
                .is_some_and(|s| s.eq_ignore_ascii_case(q))
            || self
                .effective_index()
                .is_some_and(|idx| idx.eq_ignore_ascii_case(q))
    }

    pub fn scalar_type(&self) -> Result<ScalarType, String> {
        ScalarType::from_name(&self.data_type).ok_or_else(|| {
            format!(
                "对象\"{}\"的类型\"{}\"不支持",
                self.key(),
                self.data_type
            )
        })
    }

    pub fn raw_to_physical(&self, raw_val: f64) -> f64 {
        let extracted = if self
            .binding
            .as_ref()
            .is_some_and(|b| b.bit_shift.is_some() || b.bit_mask.is_some())
            && raw_val.is_finite()
        {
            let b = self.binding.as_ref().unwrap();
            let mut u = raw_val.round().max(0.0) as u64;
            if let Some(sh) = b.bit_shift {
                u >>= sh.min(63);
            }
            if let Some(mask) = b.bit_mask {
                u &= mask;
            }
            u as f64
        } else {
            raw_val
        };
        let sc = if self.scale == 0.0 { 1.0 } else { self.scale };
        extracted * sc + self.offset
    }

    pub fn decode_from_slice(&self, slice: &[u8]) -> Option<f64> {
        let scalar = self.scalar_type().ok()?;
        let sz = scalar.size();
        if slice.len() < sz {
            return None;
        }
        let raw = scalar.decode(&slice[..sz], self.little_endian)?;
        let phys = self.raw_to_physical(raw);
        phys.is_finite().then_some(phys)
    }

    pub fn physical_to_raw(&self, physical: f64) -> f64 {
        let sc = if self.scale == 0.0 { 1.0 } else { self.scale };
        (physical - self.offset) / sc
    }

    pub fn format_value(&self, physical: f64) -> Value {
        if !physical.is_finite() {
            return Value::Null;
        }
        if self.data_type.eq_ignore_ascii_case("bool") {
            return json!(physical != 0.0);
        }
        if self.format.as_deref() == Some("hex") {
            let width = self.scalar_type().map(|s| s.size() * 2).unwrap_or(8);
            let u = physical.round().max(0.0) as u64;
            return json!(format!("0x{u:0width$X}"));
        }
        let rounded = (physical * 1e6).round() / 1e6;
        if matches!(
            self.scalar_type(),
            Ok(ScalarType::U8
                | ScalarType::I8
                | ScalarType::U16
                | ScalarType::I16
                | ScalarType::U32
                | ScalarType::I32
                | ScalarType::U64
                | ScalarType::I64)
        ) && (self.scale - 1.0).abs() < 1e-9
            && self.offset.abs() < 1e-9
        {
            json!(physical.round() as i64)
        } else {
            json!(rounded)
        }
    }

    pub fn enum_text(&self, physical: f64) -> Option<String> {
        if self.enum_labels.is_empty() || !physical.is_finite() {
            return None;
        }
        let key_int = format!("{}", physical.round() as i64);
        self.enum_labels.get(&key_int).cloned()
    }

    pub fn parse_input_value(&self, raw_input: &str) -> Result<f64, String> {
        let trimmed = raw_input.trim();
        if !self.enum_labels.is_empty() {
            for (k, label) in &self.enum_labels {
                if k.eq_ignore_ascii_case(trimmed) || label.eq_ignore_ascii_case(trimmed) {
                    if let Ok(v) = k.parse::<f64>() {
                        return self.validate_bounds(v);
                    }
                }
            }
        }
        let val = match trimmed.to_ascii_lowercase().as_str() {
            "true" | "on" | "yes" => 1.0,
            "false" | "off" | "no" => 0.0,
            _ => {
                if let Some(hex) = trimmed
                    .strip_prefix("0x")
                    .or_else(|| trimmed.strip_prefix("0X"))
                {
                    u64::from_str_radix(&hex.replace('_', ""), 16)
                        .map(|v| v as f64)
                        .map_err(|_| format!("对象\"{}\"的输入值\"{raw_input}\"无效", self.key()))?
                } else {
                    trimmed
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            format!("对象\"{}\"的输入值\"{raw_input}\"不是有效数值", self.key())
                        })?
                }
            }
        };
        self.validate_bounds(val)
    }

    fn validate_bounds(&self, val: f64) -> Result<f64, String> {
        if let Some(min) = self.min
            && val < min - 1e-9
        {
            return Err(format!(
                "对象\"{}\"输入值 {val} 小于下限 {min}",
                self.key()
            ));
        }
        if let Some(max) = self.max
            && val > max + 1e-9
        {
            return Err(format!(
                "对象\"{}\"输入值 {val} 大于上限 {max}",
                self.key()
            ));
        }
        Ok(val)
    }

    fn resolve_memory_with_mailbox(
        &self,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
        mailbox_base: Option<u32>,
    ) -> Result<Option<ResolvedBinding>, String> {
        let explicit_scalar = ScalarType::from_name(&self.data_type);
        if let Some(addr_raw) = self.effective_address() {
            let address = parse_hex_or_u32(addr_raw, "内存地址")?;
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::Memory {
                address,
                scalar,
                little_endian: self.little_endian,
            }));
        }
        if let Some(sym) = self.effective_symbol() {
            if let Some(vars) = loaded_symbols {
                if let Some(found) = vars
                    .iter()
                    .find(|v| v.name == sym)
                    .or_else(|| vars.iter().find(|v| v.name.ends_with(&format!(".{sym}"))))
                {
                    return Ok(Some(ResolvedBinding::Memory {
                        address: found.address,
                        scalar: explicit_scalar.unwrap_or(found.scalar),
                        little_endian: found.little_endian,
                    }));
                } else if self.effective_mailbox_offset().is_none() || mailbox_base.is_none() {
                    return Err(format!("在 ELF 中未找到符号\"{sym}\""));
                }
            } else if self.effective_mailbox_offset().is_none() || mailbox_base.is_none() {
                return Err(format!(
                    "对象\"{}\"绑定了符号\"{sym}\", 请通过 --elf 或 profile.connection.elf 提供 ELF 文件",
                    self.key()
                ));
            }
        }
        if let (Some(base), Some(off)) = (mailbox_base, self.effective_mailbox_offset()) {
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::Memory {
                address: base.wrapping_add(off),
                scalar,
                little_endian: self.little_endian,
            }));
        }
        Ok(None)
    }

    fn resolve_bus(&self) -> Result<Option<ResolvedBinding>, String> {
        if let Some(idx_raw) = self.effective_index() {
            let (index, subindex) = parse_object_index(idx_raw)?;
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            }));
        }
        Ok(None)
    }

    pub fn resolve(
        &self,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<ResolvedBinding, String> {
        self.resolve_for_transport(None, loaded_symbols)
    }

    pub fn resolve_for_transport(
        &self,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<ResolvedBinding, String> {
        self.resolve_for_transport_with_mailbox(transport, loaded_symbols, None)
    }

    pub fn resolve_for_transport_with_mailbox(
        &self,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
        mailbox_base: Option<u32>,
    ) -> Result<ResolvedBinding, String> {
        match transport {
            Some(TransportKind::Ethercat) => {
                if let Some(bus) = self.resolve_bus()? {
                    return Ok(bus);
                }
                Err(format!(
                    "对象\"{}\"未定义 EtherCAT 对象索引 (index: \"0xINDEX:0xSUB\")",
                    self.key()
                ))
            }
            Some(TransportKind::Jlink) => {
                if let Some(mem) = self.resolve_memory_with_mailbox(loaded_symbols, mailbox_base)? {
                    return Ok(mem);
                }
                Err(format!(
                    "对象\"{}\"未定义 J-Link 内存地址、ELF 符号或邮箱偏移 (address / symbol / mailboxOffset)",
                    self.key()
                ))
            }
            _ => {
                if let Some(mem) = self.resolve_memory_with_mailbox(loaded_symbols, mailbox_base)? {
                    return Ok(mem);
                }
                if let Some(bus) = self.resolve_bus()? {
                    return Ok(bus);
                }
                Err(format!(
                    "对象\"{}\"缺少 address, symbol, mailboxOffset 或 index 绑定定义",
                    self.key()
                ))
            }
        }
    }

    pub fn from_symbol(var: &MemoryVariable, group: &str, writable: bool) -> Self {
        Self {
            id: Some(var.name.clone()),
            name: var.name.clone(),
            label: None,
            layer: None,
            group: Some(group.to_owned()),
            section: None,
            address: Some(format!("0x{:08X}", var.address)),
            symbol: Some(var.name.clone()),
            index: None,
            binding: None,
            data_type: var.scalar.label().to_owned(),
            little_endian: var.little_endian,
            scale: 1.0,
            offset: 0.0,
            min: None,
            exclusive_min: false,
            max: None,
            unit: None,
            writable,
            default_value: None,
            format: None,
            enum_labels: BTreeMap::new(),
            hz: None,
            mode: None,
            signal: None,
            hidden: false,
        }
    }

    pub fn parse_adhoc(
        raw: &str,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("SDO/PDO 对象标识不能为空".into());
        }
        let (alias_opt, rhs) = match trimmed.split_once('=') {
            Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => {
                (Some(a.trim().to_owned()), b.trim())
            }
            _ => (None, trimmed),
        };
        let clean = rhs
            .strip_prefix("sdo:")
            .or_else(|| rhs.strip_prefix("mem:"))
            .unwrap_or(rhs)
            .trim();
        let parts: Vec<&str> = clean.split(':').map(str::trim).collect();

        if (clean.starts_with("0x") || clean.starts_with("0X")) && parts.len() >= 2 {
            if ScalarType::from_name(parts[1]).is_some() {
                let addr_str = parts[0].to_owned();
                let ty_str = parts[1].to_owned();
                let le = !parts
                    .get(2)
                    .is_some_and(|e| e.eq_ignore_ascii_case("be") || e.eq_ignore_ascii_case("big"));
                let name = alias_opt.unwrap_or_else(|| addr_str.clone());
                return Ok(Self {
                    id: Some(name.clone()),
                    name,
                    label: None,
                    layer: None,
                    group: Some("RAM".into()),
                    section: None,
                    address: Some(addr_str),
                    symbol: None,
                    index: None,
                    binding: None,
                    data_type: ty_str,
                    little_endian: le,
                    scale: 1.0,
                    offset: 0.0,
                    min: None,
                    exclusive_min: false,
                    max: None,
                    unit: None,
                    writable: true,
                    default_value: None,
                    format: None,
                    enum_labels: BTreeMap::new(),
                    hz: None,
                    mode: None,
                    signal: None,
                    hidden: false,
                });
            }
            if parse_hex_or_u32(parts[1], "SubIndex").is_ok() {
                let idx_pair = format!("{}:{}", parts[0], parts[1]);
                let _ = parse_object_index(&idx_pair)?;
                let ty_str = parts
                    .get(2)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("u32")
                    .to_owned();
                let _ = ScalarType::from_name(&ty_str)
                    .ok_or_else(|| format!("不支持的对象类型\"{ty_str}\""))?;
                let name = alias_opt.unwrap_or_else(|| idx_pair.clone());
                return Ok(Self {
                    id: Some(name.clone()),
                    name,
                    label: None,
                    layer: None,
                    group: Some("CoE".into()),
                    section: None,
                    address: None,
                    symbol: None,
                    index: Some(idx_pair),
                    binding: None,
                    data_type: ty_str,
                    little_endian: true,
                    scale: 1.0,
                    offset: 0.0,
                    min: None,
                    exclusive_min: false,
                    max: None,
                    unit: None,
                    writable: true,
                    default_value: None,
                    format: None,
                    enum_labels: BTreeMap::new(),
                    hz: None,
                    mode: None,
                    signal: None,
                    hidden: false,
                });
            }
        }

        if (clean.starts_with("0x") || clean.starts_with("0X")) && parts.len() == 1 {
            if transport == Some(TransportKind::Ethercat) {
                let idx_pair = format!("{clean}:0x00");
                let _ = parse_object_index(&idx_pair)?;
                let name = alias_opt.unwrap_or_else(|| idx_pair.clone());
                return Ok(Self {
                    id: Some(name.clone()),
                    name,
                    label: None,
                    layer: None,
                    group: Some("CoE".into()),
                    section: None,
                    address: None,
                    symbol: None,
                    index: Some(idx_pair),
                    binding: None,
                    data_type: "u32".into(),
                    little_endian: true,
                    scale: 1.0,
                    offset: 0.0,
                    min: None,
                    exclusive_min: false,
                    max: None,
                    unit: None,
                    writable: true,
                    default_value: None,
                    format: None,
                    enum_labels: BTreeMap::new(),
                    hz: None,
                    mode: None,
                    signal: None,
                    hidden: false,
                });
            }
            let _ = parse_hex_or_u32(clean, "内存地址")?;
            let name = alias_opt.unwrap_or_else(|| clean.to_owned());
            return Ok(Self {
                id: Some(name.clone()),
                name,
                label: None,
                layer: None,
                group: Some("RAM".into()),
                section: None,
                address: Some(clean.to_owned()),
                symbol: None,
                index: None,
                binding: None,
                data_type: "f32".into(),
                little_endian: true,
                scale: 1.0,
                offset: 0.0,
                min: None,
                exclusive_min: false,
                max: None,
                unit: None,
                writable: true,
                default_value: None,
                format: None,
                enum_labels: BTreeMap::new(),
                hz: None,
                mode: None,
                signal: None,
                hidden: false,
            });
        }

        let (sym_name, explicit_ty) = if parts.len() == 2 && ScalarType::from_name(parts[1]).is_some() {
            (parts[0], Some(parts[1]))
        } else {
            (clean, None)
        };
        if let Some(vars) = loaded_symbols
            && let Some(found) = vars
                .iter()
                .find(|v| v.name == sym_name)
                .or_else(|| vars.iter().find(|v| v.name.ends_with(&format!(".{sym_name}"))))
        {
            let mut entry = Self::from_symbol(found, "ELF", true);
            if let Some(alias) = alias_opt {
                entry.id = Some(alias.clone());
                entry.name = alias;
            }
            if let Some(ty) = explicit_ty {
                entry.data_type = ty.to_owned();
            }
            return Ok(entry);
        }

        let name = alias_opt.unwrap_or_else(|| sym_name.to_owned());
        Ok(Self {
            id: Some(name.clone()),
            name,
            label: None,
            layer: None,
            group: Some("ELF".into()),
            section: None,
            address: None,
            symbol: Some(sym_name.to_owned()),
            index: None,
            binding: None,
            data_type: explicit_ty.unwrap_or("f32").to_owned(),
            little_endian: true,
            scale: 1.0,
            offset: 0.0,
            min: None,
            exclusive_min: false,
            max: None,
            unit: None,
            writable: true,
            default_value: None,
            format: None,
            enum_labels: BTreeMap::new(),
            hz: None,
            mode: None,
            signal: None,
            hidden: false,
        })
    }
}

impl DeviceProfile {
    pub fn normalized(mut self) -> Self {
        for item in std::mem::take(&mut self.custom.sdo) {
            if let Some(pos) = self.sdo.iter().position(|e| e.key() == item.key()) {
                self.sdo[pos] = item;
            } else {
                self.sdo.push(item);
            }
        }
        for item in std::mem::take(&mut self.custom.txpdo) {
            if let Some(pos) = self.pdo.txpdo.iter().position(|e| e.key() == item.key()) {
                self.pdo.txpdo[pos] = item;
            } else {
                self.pdo.txpdo.push(item);
            }
        }
        for item in std::mem::take(&mut self.custom.rxpdo) {
            if let Some(pos) = self.pdo.rxpdo.iter().position(|e| e.key() == item.key()) {
                self.pdo.rxpdo[pos] = item;
            } else {
                self.pdo.rxpdo.push(item);
            }
        }
        for p in std::mem::take(&mut self.custom.panels) {
            let pid = p["id"].as_str().unwrap_or("");
            if !pid.is_empty()
                && let Some(pos) = self.panels.iter().position(|x| x["id"].as_str() == Some(pid))
            {
                self.panels[pos] = p;
            } else {
                self.panels.push(p);
            }
        }
        for w in std::mem::take(&mut self.custom.workflows) {
            let wid = w["id"].as_str().unwrap_or("");
            if !wid.is_empty()
                && let Some(pos) = self
                    .workflows
                    .iter()
                    .position(|x| x["id"].as_str() == Some(wid))
            {
                self.workflows[pos] = w;
            } else {
                self.workflows.push(w);
            }
        }
        self
    }

    pub fn mailbox_base_address(&self) -> Option<u32> {
        let raw = self.connection.mailbox_address.as_deref()?.trim();
        parse_hex_or_u32(raw, "mailboxAddress").ok()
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
            Some("ethercat") => Some(TransportKind::Ethercat),
            Some("jlink" | "j-link") => Some(TransportKind::Jlink),
            Some("canfd" | "can-fd") => Some(TransportKind::CanFd),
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

pub struct ObjectIo {
    pub transport: Option<TransportKind>,
    pub mailbox_base: Option<u32>,
    pub symbols: Option<Vec<Arc<MemoryVariable>>>,
    pub shared_jlink: Option<crate::session_share::ActiveSessionInfo>,
    pub shared_ethercat: Option<crate::session_share::ActiveSessionInfo>,
    pub jlink: Option<Jlink>,
    pub master: Option<Master>,
    pub slave: u16,
}

impl ObjectIo {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        profile: Option<&DeviceProfile>,
        transport: Option<TransportKind>,
        probe: Option<u32>,
        device: Option<String>,
        interface: DebugInterface,
        speed_khz: u32,
        elf_path: Option<PathBuf>,
        ethercat_interface: Option<String>,
        slave: u16,
        entries: &[&ObjectEntry],
    ) -> Result<Self, String> {
        let mailbox_base = profile.and_then(DeviceProfile::mailbox_base_address);
        let need_symbols = entries.iter().any(|e| {
            e.effective_symbol().is_some()
                && e.effective_address().is_none()
                && (e.effective_mailbox_offset().is_none() || mailbox_base.is_none())
                && transport != Some(TransportKind::Ethercat)
        });
        let loaded_symbols = if let Some(path) = &elf_path
            && path.is_file()
        {
            Some(symbols::load(path)?.variables)
        } else if need_symbols {
            return Err("解析符号对象需要通过 --elf <fw.elf> 或 profile.connection.elf 提供 ELF 文件".into());
        } else {
            None
        };

        let mut needs_memory = false;
        let mut needs_bus = false;
        for entry in entries {
            match entry.resolve_for_transport_with_mailbox(
                transport,
                loaded_symbols.as_deref(),
                mailbox_base,
            )? {
                ResolvedBinding::Memory { .. } => needs_memory = true,
                ResolvedBinding::BusObject { .. } => needs_bus = true,
            }
        }

        let mut shared_jlink = None;
        let mut jlink = None;
        if needs_memory {
            if crate::jlink::gate::is_enabled() {
                let active = crate::session_share::require_jlink_session(probe)?;
                shared_jlink = Some(active);
            } else if let Some(active) = crate::session_share::find_jlink_session(probe)?
                && active.allow_shared_reads
            {
                shared_jlink = Some(active);
            } else {
                let dev = device.ok_or_else(|| {
                    crate::tr(
                        "J-Link access requires target device name (--device <chip> or profile connection.device)",
                        "J-Link 访问需要目标芯片名称: 请传入 --device <型号> 或在 profile.json 的 connection.device 中指定",
                    )
                    .to_owned()
                })?;
                let serial = match probe {
                    Some(s) => s,
                    None => {
                        let probes = crate::jlink::list_probes();
                        match probes.as_slice() {
                            [only] => *only,
                            [] => {
                                return Err(crate::tr(
                                    "No USB J-Link probe detected",
                                    "未检测到任何 USB J-Link 调试器",
                                )
                                .into());
                            }
                            _ => {
                                return Err(if crate::is_zh() {
                                    format!("检测到多个 J-Link ({probes:?}), 请通过 --probe <S/N> 指定")
                                } else {
                                    format!("Multiple J-Link probes detected ({probes:?}); pass --probe <S/N>")
                                });
                            }
                        }
                    }
                };
                let live_attach = profile.and_then(|p| p.connection.live_attach.clone());
                let (opened, _) = tuning::open_device_with_attach_tuned(
                    Some(serial),
                    speed_khz,
                    &dev,
                    interface,
                    live_attach,
                )?;
                jlink = Some(opened);
            }
        }

        let mut shared_ethercat = None;
        let mut eff_slave = slave;
        let master = if needs_bus {
            if let Some(active) =
                crate::session_share::find_ethercat_session_any(ethercat_interface.as_deref())?
                && active.allow_shared_reads
            {
                if eff_slave == 1
                    && let Some(s) = crate::session_share::extract_ethercat_slave(&active)
                {
                    eff_slave = s;
                }
                shared_ethercat = Some(active);
                None
            } else {
                let nic = ethercat_interface.ok_or_else(|| {
                    crate::tr(
                        "EtherCAT access requires adapter name (--interface <nic>, profile connection.ethercatInterface, or `rtlink connect --transport ethercat --interface <nic>`)",
                        "EtherCAT 访问需要网卡名称: 请传入 --interface <网卡>, 在 profile.json 中指定 ethercatInterface, 或先执行 `rtlink connect --transport ethercat --interface <网卡>`",
                    )
                    .to_owned()
                })?;
                crate::session_share::ensure_exclusive_access(
                    &crate::session_share::SessionIdentity::ethercat(&nic, eff_slave, 0),
                )?;
                Some(Master::open(&nic)?)
            }
        } else {
            None
        };

        Ok(Self {
            transport,
            mailbox_base,
            symbols: loaded_symbols,
            shared_jlink,
            shared_ethercat,
            jlink,
            master,
            slave: eff_slave,
        })
    }

    pub fn read_raw_memory(&self, address: u32, buf: &mut [u8]) -> Result<(), String> {
        if let Some(active) = &self.shared_jlink {
            let bytes =
                crate::session_share::read_memory_shared(active, address, buf.len() as u32, None)?;
            if bytes.len() < buf.len() {
                return Err("J-Link 读取字节数不足".into());
            }
            buf.copy_from_slice(&bytes[..buf.len()]);
            Ok(())
        } else if let Some(jl) = &self.jlink {
            jl.read(address, buf)
        } else {
            Err("J-Link 会话未打开".into())
        }
    }

    pub fn write_raw_memory(
        &self,
        address: u32,
        bytes: &[u8],
        caller_label: &str,
    ) -> Result<(), String> {
        if let Some(active) = &self.shared_jlink {
            crate::session_share::write_memory_shared(active, caller_label, address, bytes)
        } else if let Some(jl) = &self.jlink {
            jl.write(address, bytes)
        } else {
            Err("J-Link 会话未打开".into())
        }
    }

    pub fn read_entry(&mut self, entry: &ObjectEntry) -> Result<f64, String> {
        let binding = entry.resolve_for_transport_with_mailbox(
            self.transport,
            self.symbols.as_deref(),
            self.mailbox_base,
        )?;
        let raw_val = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let sz = scalar.size();
                let bytes = if let Some(active) = &self.shared_jlink {
                    crate::session_share::read_memory_shared(active, address, sz as u32, None)?
                } else if let Some(jl) = &self.jlink {
                    let mut buf = vec![0u8; sz];
                    jl.read(address, &mut buf)?;
                    buf
                } else {
                    return Err("J-Link 会话未打开".into());
                };
                scalar
                    .decode(&bytes, little_endian)
                    .ok_or_else(|| format!("对象\"{}\"读取到的原始数值无效 (NaN/Inf)", entry.key()))?
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                let bytes = if let Some(active) = &self.shared_ethercat {
                    crate::session_share::read_sdo_shared(active, self.slave, index, subindex)?
                } else {
                    let master = self.master.as_mut().ok_or("EtherCAT 主站未打开")?;
                    master.sdo_read(self.slave, index, subindex)?
                };
                if bytes.len() < scalar.size() {
                    return Err(format!(
                        "SDO 0x{index:04X}:0x{subindex:02X} 返回长度 {} 小于类型 {} 所需 {} 字节",
                        bytes.len(),
                        scalar.label(),
                        scalar.size()
                    ));
                }
                scalar
                    .decode(&bytes[..scalar.size()], true)
                    .ok_or_else(|| format!("SDO 0x{index:04X}:0x{subindex:02X} 解码无效"))?
            }
        };
        Ok(entry.raw_to_physical(raw_val))
    }

    pub fn write_entry(
        &mut self,
        entry: &ObjectEntry,
        physical_value: f64,
        caller_label: &str,
    ) -> Result<(), String> {
        if !entry.writable {
            return Err(format!("对象\"{}\"为只读属性, 禁止写入", entry.key()));
        }
        let validated = entry.validate_bounds(physical_value)?;
        let raw_val = entry.physical_to_raw(validated);
        let binding = entry.resolve_for_transport_with_mailbox(
            self.transport,
            self.symbols.as_deref(),
            self.mailbox_base,
        )?;
        match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let bytes = scalar.encode_f64(raw_val, little_endian)?;
                if let Some(active) = &self.shared_jlink {
                    crate::session_share::write_memory_shared(active, caller_label, address, &bytes)
                } else if let Some(jl) = &self.jlink {
                    jl.write(address, &bytes)
                } else {
                    Err("J-Link 会话未打开".into())
                }
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                let bytes = scalar.encode_f64(raw_val, true)?;
                if let Some(active) = &self.shared_ethercat {
                    crate::session_share::write_sdo_shared(
                        active,
                        caller_label,
                        self.slave,
                        index,
                        subindex,
                        &bytes,
                    )
                } else {
                    let master = self.master.as_mut().ok_or("EtherCAT 主站未打开")?;
                    master.sdo_write(self.slave, index, subindex, &bytes)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_profile_resolves_dual_jlink_and_ethercat_bindings() {
        let raw = r#"{
            "name": "dual_drive",
            "connection": { "device": "STM32H745II", "interface": "swd", "speedKhz": 8000 },
            "sdo": [
                {
                    "id": "kp",
                    "name": "比例增益",
                    "address": "0x24000100",
                    "index": "0x2001:0x01",
                    "type": "f32",
                    "min": 0.0,
                    "max": 50.0,
                    "writable": true
                },
                {
                    "id": "mode",
                    "name": "运行模式",
                    "address": "0x24000104",
                    "index": "0x6060:0x00",
                    "type": "u8",
                    "enumLabels": { "0": "关闭", "1": "闭环" }
                }
            ],
            "pdo": {
                "defaultHz": 1000,
                "txpdo": [
                    { "id": "iq_a", "name": "电流", "address": "0x3800019C", "index": "0x6077:0x00", "type": "f32" }
                ],
                "rxpdo": [
                    { "id": "iq_ref", "name": "目标电流", "address": "0x38000120", "index": "0x6071:0x00", "type": "f32" }
                ]
            }
        }"#;
        let profile: DeviceProfile = serde_json::from_str(raw).unwrap();
        assert_eq!(profile.sdo.len(), 2);
        assert_eq!(profile.pdo.txpdo.len(), 1);
        assert_eq!(profile.pdo.rxpdo.len(), 1);

        let kp = profile.find_sdo("kp").unwrap();
        assert_eq!(
            kp.resolve_for_transport(Some(TransportKind::Jlink), None).unwrap(),
            ResolvedBinding::Memory {
                address: 0x2400_0100,
                scalar: ScalarType::F32,
                little_endian: true,
            }
        );
        assert_eq!(
            kp.resolve_for_transport(Some(TransportKind::Ethercat), None).unwrap(),
            ResolvedBinding::BusObject {
                index: 0x2001,
                subindex: 0x01,
                scalar: ScalarType::F32,
            }
        );

        let adhoc_mem = ObjectEntry::parse_adhoc("0x20000100:f32", None, None).unwrap();
        assert_eq!(adhoc_mem.address.as_deref(), Some("0x20000100"));
        assert_eq!(adhoc_mem.data_type, "f32");

        let adhoc_coe = ObjectEntry::parse_adhoc("0x6041:0x00:u16", None, None).unwrap();
        assert_eq!(adhoc_coe.index.as_deref(), Some("0x6041:0x00"));
        assert_eq!(adhoc_coe.data_type, "u16");
    }

    #[test]
    fn v3_yita_rtlink_profile_resolves_3_mode_bindings() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let prof = DeviceProfile::load_from_path(&root.join("projects/YITA_100P/YITA_100P.rtlink.json"))
            .expect("load YITA_100P.rtlink.json");
        assert_eq!(prof.schema.as_deref(), Some("rtlink-profile/v3"));
        assert_eq!(
            prof.companion_scope_profile.as_deref(),
            Some("YITA_100P.rtscope.json")
        );
        let mbox = prof.mailbox_base_address().expect("mailbox base");
        assert_eq!(mbox, 0xF020_0000);

        let iq = prof.find_any("iq_a").expect("find iq_a txpdo");
        // Without ELF loaded, J-Link falls back seamlessly to mailboxAddress + mailboxOffset!
        assert_eq!(
            iq.resolve_for_transport_with_mailbox(Some(TransportKind::Jlink), None, Some(mbox))
                .unwrap(),
            ResolvedBinding::Memory {
                address: 0xF020_0000 + iq.effective_mailbox_offset().unwrap_or(0),
                scalar: ScalarType::F32,
                little_endian: true,
            }
        );
        // With ELF symbol loaded, DWARF symbol address takes priority when symbol is bound!
        let mut iq_with_sym = iq.clone();
        iq_with_sym.symbol = Some("g_pdo_tx.iq_a".into());
        let fake_syms = vec![Arc::new(MemoryVariable {
            id: 1,
            name: "g_pdo_tx.iq_a".into(),
            address: 0x0008_1234,
            scalar: ScalarType::F32,
            little_endian: true,
        })];
        assert_eq!(
            iq_with_sym
                .resolve_for_transport_with_mailbox(
                    Some(TransportKind::Jlink),
                    Some(&fake_syms),
                    Some(mbox),
                )
                .unwrap(),
            ResolvedBinding::Memory {
                address: 0x0008_1234,
                scalar: ScalarType::F32,
                little_endian: true,
            }
        );
        // EtherCAT CoE index resolves simultaneously!
        assert_eq!(
            iq.resolve_for_transport_with_mailbox(Some(TransportKind::Ethercat), None, Some(mbox))
                .unwrap(),
            ResolvedBinding::BusObject {
                index: 0x2601,
                subindex: 0x03,
                scalar: ScalarType::F32,
            }
        );
    }
}
