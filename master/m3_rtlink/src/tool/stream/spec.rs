use super::waveform::SignalSource;
use crate::tool::ScalarType;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RttSelector {
    Index(u32),
    Name(String),
}

impl RttSelector {
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        if let Ok(idx) = rt_shared::strip_number_separators(trimmed).parse::<u32>() {
            Self::Index(idx)
        } else {
            Self::Name(trimmed.to_owned())
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Index(i) => format!("#{i}"),
            Self::Name(s) => s.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemTargetSpec {
    Symbol(String),
    Address {
        address: u32,
        scalar: ScalarType,
        little_endian: bool,
    },
}

fn parse_hex_u32(raw: &str, label: &str) -> Result<u32, String> {
    let t = rt_shared::strip_number_separators(raw);
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).map_err(|_| format!("无效的{label}十六进制数\"{raw}\""))
    } else {
        t.parse::<u32>()
            .map_err(|_| format!("无效的{label}无符号整数\"{raw}\""))
    }
}

fn parse_hz_suffix(raw: &str, default_hz: Option<f64>) -> Result<(&str, Option<f64>), String> {
    if let Some((head, hz_str)) = raw.rsplit_once('@') {
        let trimmed = hz_str
            .trim()
            .trim_end_matches("Hz")
            .trim_end_matches("hz")
            .trim();
        let hz = rt_shared::strip_number_separators(trimmed)
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or_else(|| format!("无效的频率\"@{hz_str}\""))?;
        Ok((head.trim(), if hz == 0.0 { None } else { Some(hz) }))
    } else {
        Ok((raw.trim(), default_hz))
    }
}

fn parse_mem_target(name_and_rhs: &str) -> Result<(String, MemTargetSpec), String> {
    if let Some((alias, rhs)) = name_and_rhs.split_once('=') {
        let alias = alias.trim();
        let rhs = rhs.trim();
        if alias.is_empty() || rhs.is_empty() {
            return Err(format!("无效的目标定义\"{name_and_rhs}\""));
        }
        if rhs.starts_with("0x") || rhs.starts_with("0X") {
            let parts: Vec<&str> = rhs.split(':').map(str::trim).collect();
            let addr = parse_hex_u32(parts[0], "内存地址")?;
            let scalar = match parts.get(1) {
                Some(t) if !t.is_empty() => {
                    ScalarType::from_name(t).ok_or_else(|| format!("不支持的数据类型\"{t}\""))?
                }
                _ => ScalarType::F32,
            };
            let le = !parts
                .get(2)
                .is_some_and(|e| e.eq_ignore_ascii_case("be") || e.eq_ignore_ascii_case("big"));
            Ok((
                alias.to_owned(),
                MemTargetSpec::Address {
                    address: addr,
                    scalar,
                    little_endian: le,
                },
            ))
        } else {
            Ok((alias.to_owned(), MemTargetSpec::Symbol(rhs.to_owned())))
        }
    } else {
        let trimmed = name_and_rhs.trim();
        if trimmed.is_empty() {
            return Err("变量或地址不能为空".into());
        }
        if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
            let parts: Vec<&str> = trimmed.split(':').map(str::trim).collect();
            let addr = parse_hex_u32(parts[0], "内存地址")?;
            let scalar = match parts.get(1) {
                Some(t) if !t.is_empty() => {
                    ScalarType::from_name(t).ok_or_else(|| format!("不支持的数据类型\"{t}\""))?
                }
                _ => ScalarType::F32,
            };
            let le = !parts
                .get(2)
                .is_some_and(|e| e.eq_ignore_ascii_case("be") || e.eq_ignore_ascii_case("big"));
            Ok((
                format!("mem_{addr:08x}"),
                MemTargetSpec::Address {
                    address: addr,
                    scalar,
                    little_endian: le,
                },
            ))
        } else {
            Ok((
                trimmed.to_owned(),
                MemTargetSpec::Symbol(trimmed.to_owned()),
            ))
        }
    }
}

fn parse_bus_object_target(
    raw: &str,
    prefix: &str,
) -> Result<(String, u16, u8, ScalarType), String> {
    let (alias_opt, rhs) = match raw.split_once('=') {
        Some((a, b)) => (Some(a.trim().to_owned()), b.trim()),
        None => (None, raw.trim()),
    };
    let parts: Vec<&str> = rhs.split(':').map(str::trim).collect();
    if parts.len() < 2 {
        return Err(format!(
            "对象格式须为 [name=]0xINDEX:0xSUB[:type]@hz (当前: \"{raw}\")"
        ));
    }
    let index = u16::try_from(parse_hex_u32(parts[0], "Object Index")?)
        .map_err(|_| format!("Object Index 超出 16 位范围: {}", parts[0]))?;
    let sub = u8::try_from(parse_hex_u32(parts[1], "SubIndex")?)
        .map_err(|_| format!("SubIndex 超出 8 位范围: {}", parts[1]))?;
    let scalar = match parts.get(2) {
        Some(t) if !t.is_empty() => {
            ScalarType::from_name(t).ok_or_else(|| format!("不支持的对象类型\"{t}\""))?
        }
        _ => ScalarType::U32,
    };
    let name = alias_opt.unwrap_or_else(|| format!("{prefix}_{index:04x}_{sub:02x}"));
    Ok((name, index, sub, scalar))
}

fn extract_alias_name(body: &str) -> String {
    if let Some((alias, _)) = body.split_once('=') {
        alias.trim().to_owned()
    } else if let Some((head, _)) = body.split_once(':')
        && !(body.starts_with("0x") || body.starts_with("0X"))
    {
        head.trim().to_owned()
    } else {
        body.trim().replace(':', "_")
    }
}

fn is_rx_mode_prefix(prefix: &str) -> bool {
    matches!(
        prefix.trim().to_ascii_lowercase().as_str(),
        "hss"
            | "dmr"
            | "rtt"
            | "rtt-plus"
            | "rtt_plus"
            | "rttplus"
            | "pdo"
            | "sdo"
            | "poll"
            | "polling"
    )
}

fn is_tx_mode_prefix(prefix: &str) -> bool {
    matches!(
        prefix.trim().to_ascii_lowercase().as_str(),
        "mem" | "rtt" | "pdo" | "sdo"
    )
}

#[derive(Clone, Debug)]
pub enum RxSpec {
    Auto {
        name: String,
        raw_target: String,
        hz: f64,
    },
    Dmr {
        name: String,
        target: MemTargetSpec,
        hz: f64,
    },
    Hss {
        name: String,
        target: MemTargetSpec,
        hz: f64,
    },
    Rtt {
        channel: RttSelector,
        format: Option<String>,
        names: Vec<String>,
        max_hz: Option<f64>,
    },
    RttPlus {
        name: String,
        target: MemTargetSpec,
        hz: Option<f64>,
    },
    BusPdo {
        name: String,
        index: u16,
        subindex: u8,
        scalar: ScalarType,
        hz: f64,
    },
    Sdo {
        name: String,
        index: u16,
        subindex: u8,
        scalar: ScalarType,
        hz: f64,
    },
}

impl RxSpec {
    pub fn parse(raw: &str, default_hz: f64) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("TxPDO 通道定义不能为空".into());
        }
        if let Some((mode_raw, rest)) = trimmed.split_once(':')
            && is_rx_mode_prefix(mode_raw)
        {
            let mode = mode_raw.trim().to_ascii_lowercase();
            let (body, hz_opt) = parse_hz_suffix(rest, None)?;
            return match mode.as_str() {
                "hss" => {
                    let (name, target) = parse_mem_target(body)?;
                    let hz = hz_opt.unwrap_or(default_hz).clamp(0.1, 50_000.0);
                    Ok(Self::Hss { name, target, hz })
                }
                "dmr" => {
                    let (name, target) = parse_mem_target(body)?;
                    let hz = hz_opt.unwrap_or(default_hz).clamp(0.1, 50_000.0);
                    Ok(Self::Dmr { name, target, hz })
                }
                "rtt" => {
                    let parts: Vec<&str> = body.split(':').map(str::trim).collect();
                    let channel = if parts.is_empty() || parts[0].is_empty() {
                        RttSelector::Name("JScope_".into())
                    } else {
                        RttSelector::parse(parts[0])
                    };
                    let (names, format) = if parts.len() >= 3 {
                        (
                            parts[1]
                                .split(',')
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToOwned::to_owned)
                                .collect(),
                            Some(parts[2].to_owned()),
                        )
                    } else if parts.len() == 2 {
                        (
                            parts[1]
                                .split(',')
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToOwned::to_owned)
                                .collect(),
                            None,
                        )
                    } else {
                        (Vec::new(), None)
                    };
                    Ok(Self::Rtt {
                        channel,
                        format,
                        names,
                        max_hz: hz_opt,
                    })
                }
                "rtt-plus" | "rtt_plus" | "rttplus" => {
                    let (name, target) = parse_mem_target(body)?;
                    Ok(Self::RttPlus {
                        name,
                        target,
                        hz: hz_opt,
                    })
                }
                "pdo" => {
                    let (name, index, subindex, scalar) = parse_bus_object_target(body, "pdo")?;
                    let hz = hz_opt.unwrap_or(default_hz).clamp(0.1, 10_000.0);
                    Ok(Self::BusPdo {
                        name,
                        index,
                        subindex,
                        scalar,
                        hz,
                    })
                }
                "sdo" => {
                    let (name, index, subindex, scalar) = parse_bus_object_target(body, "sdo")?;
                    let hz = hz_opt.unwrap_or(50.0).clamp(0.1, 2_000.0);
                    Ok(Self::Sdo {
                        name,
                        index,
                        subindex,
                        scalar,
                        hz,
                    })
                }
                "poll" | "polling" => Err("POLL 已改名为 DMR, 请使用 dmr:<变量>@<频率>".into()),
                other => Err(format!("未知 TxPDO 采样模式\"{other}\"")),
            };
        }

        let (body, hz_opt) = parse_hz_suffix(trimmed, None)?;
        if body.is_empty() {
            return Err(format!("无效的 TxPDO 通道定义\"{raw}\""));
        }
        let hz = hz_opt.unwrap_or(default_hz).clamp(0.1, 50_000.0);
        let name = extract_alias_name(body);
        Ok(Self::Auto {
            name,
            raw_target: body.to_owned(),
            hz,
        })
    }

    pub fn from_json(item: &Value, default_hz: f64) -> Result<Self, String> {
        if let Some(s) = item.as_str() {
            return Self::parse(s, default_hz);
        }
        let hz_opt = item.get("hz").and_then(Value::as_f64).filter(|v| *v > 0.0);
        let Some(mode_raw) = item.get("mode").and_then(Value::as_str) else {
            let target_str = item
                .get("target")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("symbol"))
                .or_else(|| item.get("index"))
                .and_then(Value::as_str)
                .ok_or("TxPDO JSON 条目缺少 \"target\" / \"id\" / \"symbol\" / \"index\"")?;
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| extract_alias_name(target_str));
            return Ok(Self::Auto {
                name,
                raw_target: target_str.to_owned(),
                hz: hz_opt.unwrap_or(default_hz),
            });
        };
        let mode = mode_raw.to_ascii_lowercase();
        match mode.as_str() {
            "auto" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("id"))
                    .or_else(|| item.get("symbol"))
                    .and_then(Value::as_str)
                    .ok_or("auto 通道缺少 \"target\" 或 \"id\"")?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| extract_alias_name(target_str));
                Ok(Self::Auto {
                    name,
                    raw_target: target_str.to_owned(),
                    hz: hz_opt.unwrap_or(default_hz),
                })
            }
            "hss" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("symbol"))
                    .and_then(Value::as_str)
                    .ok_or("hss 通道缺少 \"target\" 或 \"symbol\"")?;
                let (inferred_name, target) = parse_mem_target(target_str)?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or(inferred_name);
                Ok(Self::Hss {
                    name,
                    target,
                    hz: hz_opt.unwrap_or(default_hz),
                })
            }
            "dmr" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("symbol"))
                    .and_then(Value::as_str)
                    .ok_or("dmr 通道缺少 \"target\" 或 \"symbol\"")?;
                let (inferred_name, target) = parse_mem_target(target_str)?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or(inferred_name);
                Ok(Self::Dmr {
                    name,
                    target,
                    hz: hz_opt.unwrap_or(default_hz),
                })
            }
            "rtt" => {
                let channel = match item.get("channel") {
                    Some(Value::Number(n)) => RttSelector::Index(n.as_u64().unwrap_or(1) as u32),
                    Some(Value::String(s)) => RttSelector::parse(s),
                    _ => RttSelector::Name("JScope_".into()),
                };
                let names = item
                    .get("names")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let format = item
                    .get("format")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                Ok(Self::Rtt {
                    channel,
                    format,
                    names,
                    max_hz: hz_opt,
                })
            }
            "rtt-plus" | "rtt_plus" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("symbol"))
                    .and_then(Value::as_str)
                    .ok_or("rtt-plus 通道缺少 \"target\" 或 \"symbol\"")?;
                let (inferred_name, target) = parse_mem_target(target_str)?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or(inferred_name);
                Ok(Self::RttPlus {
                    name,
                    target,
                    hz: hz_opt,
                })
            }
            "pdo" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("index"))
                    .and_then(Value::as_str)
                    .ok_or("pdo 通道缺少 \"target\" 或 \"index\" (例如 0x6064:0x00:i32)")?;
                let (inferred, index, subindex, scalar) =
                    parse_bus_object_target(target_str, "pdo")?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or(inferred);
                Ok(Self::BusPdo {
                    name,
                    index,
                    subindex,
                    scalar,
                    hz: hz_opt.unwrap_or(default_hz),
                })
            }
            "sdo" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("index"))
                    .and_then(Value::as_str)
                    .ok_or("sdo 通道缺少 \"target\" (例如 0x6077:0x00:i16)")?;
                let (inferred, index, subindex, scalar) =
                    parse_bus_object_target(target_str, "sdo")?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or(inferred);
                Ok(Self::Sdo {
                    name,
                    index,
                    subindex,
                    scalar,
                    hz: hz_opt.unwrap_or(50.0),
                })
            }
            other => Err(format!("未知 JSON TxPDO 模式\"{other}\"")),
        }
    }
}

#[derive(Clone, Debug)]
pub enum TxSpec {
    Auto {
        name: String,
        raw_target: String,
        hz: f64,
        signal: SignalSource,
    },
    Mem {
        name: String,
        target: MemTargetSpec,
        hz: f64,
        signal: SignalSource,
    },
    Rtt {
        name: String,
        channel: RttSelector,
        scalar: ScalarType,
        hz: f64,
        signal: SignalSource,
    },
    BusPdo {
        name: String,
        index: u16,
        subindex: u8,
        scalar: ScalarType,
        hz: f64,
        signal: SignalSource,
    },
    Sdo {
        name: String,
        index: u16,
        subindex: u8,
        scalar: ScalarType,
        hz: f64,
        signal: SignalSource,
    },
}

impl TxSpec {
    pub fn name(&self) -> &str {
        match self {
            Self::Auto { name, .. }
            | Self::Mem { name, .. }
            | Self::Rtt { name, .. }
            | Self::BusPdo { name, .. }
            | Self::Sdo { name, .. } => name,
        }
    }

    pub fn mode_str(&self) -> &'static str {
        match self {
            Self::Auto { .. } => "auto",
            Self::Mem { .. } => "mem",
            Self::Rtt { .. } => "rtt",
            Self::BusPdo { .. } => "pdo",
            Self::Sdo { .. } => "sdo",
        }
    }

    pub fn hz(&self) -> f64 {
        match *self {
            Self::Auto { hz, .. }
            | Self::Mem { hz, .. }
            | Self::Rtt { hz, .. }
            | Self::BusPdo { hz, .. }
            | Self::Sdo { hz, .. } => hz,
        }
    }

    pub fn signal(&self) -> &SignalSource {
        match self {
            Self::Auto { signal, .. }
            | Self::Mem { signal, .. }
            | Self::Rtt { signal, .. }
            | Self::BusPdo { signal, .. }
            | Self::Sdo { signal, .. } => signal,
        }
    }

    pub fn parse(raw: &str, default_hz: f64) -> Result<Self, String> {
        let (left_and_hz, sig_raw) = raw.trim().rsplit_once('=').ok_or_else(|| {
            format!(
                "无效的 --rxpdo 定义\"{raw}\" (缺少 '=<信号>'). 示例: g_iq_ref@500=sine(0,2,5) | 0x6071:00:i16@1000=live(0) | rtt:0:cmd:f32@200=step(0,1,500)"
            )
        })?;
        let signal = SignalSource::parse(sig_raw)?;
        let (left, hz_opt) = parse_hz_suffix(left_and_hz, Some(default_hz))?;
        let hz = hz_opt.unwrap_or(default_hz).clamp(0.1, 20_000.0);

        if let Some((mode_raw, body)) = left.split_once(':')
            && is_tx_mode_prefix(mode_raw)
        {
            let mode = mode_raw.trim().to_ascii_lowercase();
            return match mode.as_str() {
                "mem" => {
                    let (name, target) = parse_mem_target(body)?;
                    Ok(Self::Mem {
                        name: format!("tx_{name}"),
                        target,
                        hz,
                        signal,
                    })
                }
                "rtt" => {
                    let parts: Vec<&str> = body.split(':').map(str::trim).collect();
                    if parts.is_empty() || parts[0].is_empty() {
                        return Err(format!(
                            "RTT 下行通道格式: rtt:<ch>[:name][:type]@hz=signal (当前: \"{raw}\")"
                        ));
                    }
                    let channel = RttSelector::parse(parts[0]);
                    let (name, scalar) = match parts.len() {
                        1 => (format!("tx_rtt_{}", parts[0]), ScalarType::F32),
                        2 => {
                            if let Some(sc) = ScalarType::from_name(parts[1]) {
                                (format!("tx_rtt_{}", parts[0]), sc)
                            } else {
                                (format!("tx_{}", parts[1]), ScalarType::F32)
                            }
                        }
                        _ => {
                            let sc = ScalarType::from_name(parts[2]).ok_or_else(|| {
                                format!("不支持的 RTT 下行数据类型\"{}\"", parts[2])
                            })?;
                            (format!("tx_{}", parts[1]), sc)
                        }
                    };
                    Ok(Self::Rtt {
                        name,
                        channel,
                        scalar,
                        hz,
                        signal,
                    })
                }
                "pdo" => {
                    let (name, index, subindex, scalar) = parse_bus_object_target(body, "pdo")?;
                    Ok(Self::BusPdo {
                        name: format!("tx_{name}"),
                        index,
                        subindex,
                        scalar,
                        hz: hz.clamp(0.1, 10_000.0),
                        signal,
                    })
                }
                "sdo" => {
                    let (name, index, subindex, scalar) = parse_bus_object_target(body, "sdo")?;
                    Ok(Self::Sdo {
                        name: format!("tx_{name}"),
                        index,
                        subindex,
                        scalar,
                        hz: hz.clamp(0.1, 2_000.0),
                        signal,
                    })
                }
                other => Err(format!("未知 RxPDO 发送模式\"{other}\"")),
            };
        }

        let base = extract_alias_name(left);
        Ok(Self::Auto {
            name: format!("tx_{base}"),
            raw_target: left.to_owned(),
            hz,
            signal,
        })
    }

    pub fn from_json(item: &Value, default_hz: f64) -> Result<Self, String> {
        if let Some(s) = item.as_str() {
            return Self::parse(s, default_hz);
        }
        let hz = item
            .get("hz")
            .and_then(Value::as_f64)
            .filter(|v| *v > 0.0)
            .unwrap_or(default_hz);
        let sig_val = item
            .get("signal")
            .or_else(|| item.get("value"))
            .ok_or("RxPDO JSON 缺少 \"signal\" 或 \"value\" 字段")?;
        let signal = SignalSource::from_json(sig_val)?;
        let Some(mode_raw) = item.get("mode").and_then(Value::as_str) else {
            let target_str = item
                .get("target")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("symbol"))
                .or_else(|| item.get("index"))
                .and_then(Value::as_str)
                .ok_or("RxPDO JSON 缺少 \"target\" / \"id\" / \"symbol\" / \"index\"")?;
            let base = extract_alias_name(target_str);
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("tx_{base}"));
            return Ok(Self::Auto {
                name,
                raw_target: target_str.to_owned(),
                hz,
                signal,
            });
        };
        let mode = mode_raw.to_ascii_lowercase();
        match mode.as_str() {
            "auto" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("id"))
                    .and_then(Value::as_str)
                    .ok_or("auto 发送通道缺少 \"target\" 或 \"id\"")?;
                let base = extract_alias_name(target_str);
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("tx_{base}"));
                Ok(Self::Auto {
                    name,
                    raw_target: target_str.to_owned(),
                    hz,
                    signal,
                })
            }
            "mem" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("symbol"))
                    .and_then(Value::as_str)
                    .ok_or("mem 发送通道缺少 \"target\" 或 \"symbol\"")?;
                let (inferred, target) = parse_mem_target(target_str)?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("tx_{inferred}"));
                Ok(Self::Mem {
                    name,
                    target,
                    hz,
                    signal,
                })
            }
            "rtt" => {
                let channel = match item.get("channel") {
                    Some(Value::Number(n)) => RttSelector::Index(n.as_u64().unwrap_or(0) as u32),
                    Some(Value::String(s)) => RttSelector::parse(s),
                    _ => RttSelector::Index(0),
                };
                let sc_str = item.get("type").and_then(Value::as_str).unwrap_or("f32");
                let scalar = ScalarType::from_name(sc_str)
                    .ok_or_else(|| format!("不支持的 RTT 发送类型\"{sc_str}\""))?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("tx_rtt_{}", channel.label()));
                Ok(Self::Rtt {
                    name,
                    channel,
                    scalar,
                    hz,
                    signal,
                })
            }
            "pdo" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("index"))
                    .and_then(Value::as_str)
                    .ok_or("pdo 发送通道缺少 \"target\" 或 \"index\"")?;
                let (inferred, index, subindex, scalar) =
                    parse_bus_object_target(target_str, "pdo")?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("tx_{inferred}"));
                Ok(Self::BusPdo {
                    name,
                    index,
                    subindex,
                    scalar,
                    hz,
                    signal,
                })
            }
            "sdo" => {
                let target_str = item
                    .get("target")
                    .or_else(|| item.get("index"))
                    .and_then(Value::as_str)
                    .ok_or("sdo 发送通道缺少 \"target\"")?;
                let (inferred, index, subindex, scalar) =
                    parse_bus_object_target(target_str, "sdo")?;
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("tx_{inferred}"));
                Ok(Self::Sdo {
                    name,
                    index,
                    subindex,
                    scalar,
                    hz,
                    signal,
                })
            }
            other => Err(format!("未知 JSON RxPDO 模式\"{other}\"")),
        }
    }
}
