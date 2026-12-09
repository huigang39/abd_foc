use super::{
    describe_slave, find_option, has_flag, load_esi_catalog, parse_f64, parse_u8, parse_u16,
    parse_u32, required_option,
};
use crate::ethercat::{self, Master, foe, update};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn decode_hex(raw: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim())
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != ':')
        .collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return Err("十六进制字节串长度必须为非零偶数。".into());
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&cleaned[i..i + 2], 16)
                .map_err(|_| format!("无效的十六进制字节“{}”。", &cleaned[i..i + 2]))
        })
        .collect()
}

fn state_name(state: u16) -> &'static str {
    match state & 0x0F {
        1 => "INIT",
        2 => "PREOP",
        3 => "BOOT",
        4 => "SAFEOP",
        8 => "OP",
        _ => "UNKNOWN",
    }
}

fn serialize_slave(slave: &ethercat::Slave, version: Option<&str>, esi_match: Option<&str>) -> Value {
    json!({
        "position": slave.position,
        "alias": slave.alias,
        "name": slave.name,
        "vendor": format!("0x{:08X}", slave.vendor),
        "product": format!("0x{:08X}", slave.product),
        "revision": format!("0x{:08X}", slave.revision),
        "serial": slave.serial,
        "state": slave.state,
        "stateName": state_name(slave.state),
        "alCode": format!("0x{:04X}", slave.al_code),
        "inputBits": slave.input_bits,
        "outputBits": slave.output_bits,
        "coe": slave.coe(),
        "foe": slave.foe(),
        "softwareVersion": version,
        "matchedEsi": esi_match
    })
}

pub(crate) fn scan_bus(interface: &str, args: &[String]) -> Result<Value, String> {
    let catalog = load_esi_catalog(args)?;
    let mut master = Master::open(interface)?;
    let slaves = master.slaves.clone();
    let mut list = Vec::with_capacity(slaves.len());
    for slave in &slaves {
        let version = if slave.coe() {
            match update::SoftwareVersion::from_sdo(master.sdo_read(slave.position, 0x100A, 0)) {
                update::SoftwareVersion::Value(text) => Some(text),
                update::SoftwareVersion::Unavailable(_) => None,
            }
        } else {
            None
        };
        let matched = catalog
            .matching(slave.vendor, slave.product, slave.revision)
            .map(|desc| desc.name.as_str());
        list.push(serialize_slave(slave, version.as_deref(), matched));
    }
    Ok(json!({
        "interface": interface,
        "slaveCount": list.len(),
        "slaves": list
    }))
}

fn decode_sdo_value(bytes: &[u8], kind: Option<&str>) -> Value {
    let chosen = kind.unwrap_or("auto").to_ascii_lowercase();
    match chosen.as_str() {
        "u8" if !bytes.is_empty() => json!(bytes[0]),
        "i8" if !bytes.is_empty() => json!(bytes[0] as i8),
        "u16" if bytes.len() >= 2 => json!(u16::from_le_bytes([bytes[0], bytes[1]])),
        "i16" if bytes.len() >= 2 => json!(i16::from_le_bytes([bytes[0], bytes[1]])),
        "u32" if bytes.len() >= 4 => {
            json!(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        }
        "i32" if bytes.len() >= 4 => {
            json!(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        }
        "f32" if bytes.len() >= 4 => {
            json!(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        }
        "string" | "utf8" => {
            let trimmed = bytes.split(|byte| *byte == 0).next().unwrap_or(bytes);
            json!(String::from_utf8_lossy(trimmed).into_owned())
        }
        "hex" => json!(encode_hex(bytes)),
        _ => match bytes.len() {
            1 => json!({"u8": bytes[0], "i8": bytes[0] as i8}),
            2 => {
                let raw = [bytes[0], bytes[1]];
                json!({"u16": u16::from_le_bytes(raw), "i16": i16::from_le_bytes(raw)})
            }
            4 => {
                let raw = [bytes[0], bytes[1], bytes[2], bytes[3]];
                json!({
                    "u32": u32::from_le_bytes(raw),
                    "i32": i32::from_le_bytes(raw),
                    "f32": f32::from_le_bytes(raw)
                })
            }
            _ => {
                let trimmed = bytes.split(|byte| *byte == 0).next().unwrap_or(bytes);
                if let Ok(text) = std::str::from_utf8(trimmed)
                    && text.chars().all(|ch| !ch.is_control())
                {
                    json!(text)
                } else {
                    json!(encode_hex(bytes))
                }
            }
        },
    }
}

fn encode_sdo_value(kind: &str, value_str: &str) -> Result<Vec<u8>, String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "u8" => Ok(vec![parse_u8(value_str, "--value")?]),
        "i8" => {
            let value: i8 = value_str
                .trim()
                .parse()
                .map_err(|_| format!("无效的 i8 数值“{value_str}”。"))?;
            Ok(vec![value as u8])
        }
        "u16" => Ok(parse_u16(value_str, "--value")?.to_le_bytes().to_vec()),
        "i16" => {
            let value: i16 = value_str
                .trim()
                .parse()
                .map_err(|_| format!("无效的 i16 数值“{value_str}”。"))?;
            Ok(value.to_le_bytes().to_vec())
        }
        "u32" => Ok(parse_u32(value_str, "--value")?.to_le_bytes().to_vec()),
        "i32" => {
            let value: i32 = value_str
                .trim()
                .parse()
                .map_err(|_| format!("无效的 i32 数值“{value_str}”。"))?;
            Ok(value.to_le_bytes().to_vec())
        }
        "f32" => {
            let value = parse_f64(value_str, "--value")? as f32;
            Ok(value.to_le_bytes().to_vec())
        }
        "string" | "utf8" => Ok(value_str.as_bytes().to_vec()),
        "hex" | "bytes" => decode_hex(value_str),
        _ => Err(format!(
            "未知 SDO 数据类型“{kind}”。可选：u8、i8、u16、i16、u32、i32、f32、string、hex。"
        )),
    }
}

fn serialize_layout(layout: &ethercat::Layout) -> Value {
    json!({
        "byteLength": layout.bytes(),
        "bitLength": layout.bits,
        "entries": layout.entries.iter().map(|entry| json!({
            "index": format!("0x{:04X}", entry.index),
            "subindex": format!("0x{:02X}", entry.subindex),
            "name": entry.name,
            "bitOffset": entry.bit_offset,
            "bitLength": entry.bit_length
        })).collect::<Vec<_>>()
    })
}

pub(crate) fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("adapters");
    let rest = if args.is_empty() { args } else { &args[1..] };
    match subcommand {
        "adapters" => {
            let adapters = ethercat::adapters()?;
            Ok(json!({
                "available": ethercat::available(),
                "adapters": adapters.iter().map(|adapter| json!({
                    "name": adapter.name,
                    "description": adapter.description
                })).collect::<Vec<_>>()
            }))
        }
        "scan" => {
            let interface = required_option(rest, "--interface")?;
            scan_bus(&interface, rest)
        }
        "sdo-read" => {
            let interface = required_option(rest, "--interface")?;
            let slave = match find_option(rest, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let index = parse_u16(&required_option(rest, "--index")?, "--index")?;
            let sub = match find_option(rest, "--sub") {
                Some(raw) => parse_u8(&raw, "--sub")?,
                None => 0,
            };
            let kind = find_option(rest, "--type");
            let mut master = Master::open(&interface)?;
            let bytes = master.sdo_read(slave, index, sub)?;
            Ok(json!({
                "interface": interface,
                "slave": slave,
                "index": format!("0x{:04X}", index),
                "subindex": format!("0x{:02X}", sub),
                "bytes": bytes.len(),
                "hex": encode_hex(&bytes),
                "value": decode_sdo_value(&bytes, kind.as_deref())
            }))
        }
        "sdo-write" => {
            let interface = required_option(rest, "--interface")?;
            let slave = match find_option(rest, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let index = parse_u16(&required_option(rest, "--index")?, "--index")?;
            let sub = match find_option(rest, "--sub") {
                Some(raw) => parse_u8(&raw, "--sub")?,
                None => 0,
            };
            let kind = required_option(rest, "--type")?;
            let value_str = required_option(rest, "--value")?;
            let payload = encode_sdo_value(&kind, &value_str)?;
            let mut master = Master::open(&interface)?;
            master.sdo_write(slave, index, sub, &payload)?;
            Ok(json!({
                "status": "written",
                "interface": interface,
                "slave": slave,
                "index": format!("0x{:04X}", index),
                "subindex": format!("0x{:02X}", sub),
                "bytes": payload.len(),
                "hex": encode_hex(&payload)
            }))
        }
        "alias" => {
            let interface = required_option(rest, "--interface")?;
            let slave_pos = match find_option(rest, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let new_alias = match find_option(rest, "--set") {
                Some(raw) => Some(parse_u16(&raw, "--set")?),
                None => None,
            };
            let mut master = Master::open(&interface)?;
            let expected = master
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_pos)
                .cloned()
                .ok_or_else(|| format!("未找到从站 {slave_pos}。"))?;
            let result = master.station_alias(&expected, new_alias)?;
            Ok(json!({
                "interface": interface,
                "position": result.position,
                "activeAlias": result.active,
                "storedAlias": result.stored,
                "rebootRequired": result.active != result.stored
            }))
        }
        "pdo" => {
            let interface = required_option(rest, "--interface")?;
            let slave_pos = match find_option(rest, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let catalog = load_esi_catalog(rest)?;
            let mut master = Master::open(&interface)?;
            let slave = master
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_pos)
                .cloned()
                .ok_or_else(|| format!("未找到从站 {slave_pos}。"))?;
            let description = describe_slave(&catalog, &slave)?;
            let rx = master.layout(slave_pos, true, &description)?;
            let tx = master.layout(slave_pos, false, &description)?;
            Ok(json!({
                "interface": interface,
                "slave": slave_pos,
                "device": description.name,
                "rxPdo": serialize_layout(&rx),
                "txPdo": serialize_layout(&tx)
            }))
        }
        "foe-ota" => {
            let interface = required_option(rest, "--interface")?;
            let slave_pos = match find_option(rest, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let file_path = required_option(rest, "--file")?;
            let firmware = foe::Firmware::read(Path::new(&file_path))?;
            let remote_name = find_option(rest, "--remote-name").unwrap_or_else(|| {
                Path::new(&file_path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("ota.bin")
                    .to_owned()
            });
            let password = match find_option(rest, "--password") {
                Some(raw) => parse_u32(&raw, "--password")?,
                None => 0,
            };
            let timeout_ms = match find_option(rest, "--timeout-ms") {
                Some(raw) => parse_u32(&raw, "--timeout-ms")?,
                None => 5000,
            };
            let options = foe::Options {
                remote_name: remote_name.clone(),
                password,
                bootstrap: !has_flag(rest, "--no-bootstrap"),
                response_timeout: Duration::from_millis(u64::from(timeout_ms)),
            };
            let mut master = Master::open(&interface)?;
            let target_slave = master
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_pos)
                .cloned()
                .ok_or_else(|| format!("未找到从站 {slave_pos}。"))?;
            let image_info = update::preflight(&target_slave, &firmware, &options)?;
            let version_before = if target_slave.coe() {
                update::SoftwareVersion::from_sdo(master.sdo_read(slave_pos, 0x100A, 0))
                    .label()
                    .to_owned()
            } else {
                "不可读取".into()
            };
            let mut last_percent = 0usize;
            master.download(slave_pos, &firmware, &options, |step| {
                if let Some(report) = progress
                    && step.total > 0
                {
                    let percent = step.acknowledged * 100 / step.total;
                    if percent >= last_percent + 10 || step.acknowledged == step.total {
                        last_percent = percent;
                        report(&format!(
                            "[FoE] {:?} {}/{} ({percent}%)",
                            step.stage, step.acknowledged, step.total
                        ));
                    }
                }
                true
            })?;
            let version_after = if target_slave.coe() {
                update::SoftwareVersion::from_sdo(master.sdo_read(slave_pos, 0x100A, 0))
                    .label()
                    .to_owned()
            } else {
                "不可读取".into()
            };
            Ok(json!({
                "status": "transferred",
                "interface": interface,
                "slave": slave_pos,
                "file": file_path,
                "remoteName": remote_name,
                "bootstrap": options.bootstrap,
                "bytes": firmware.bytes.len(),
                "sha256": firmware.sha256,
                "image": {
                    "description": image_info.description,
                    "details": image_info.details
                },
                "versionBefore": version_before,
                "versionAfter": version_after
            }))
        }
        _ => Err(format!(
            "未知 ethercat 子命令“{subcommand}”。可选：adapters、scan、sdo-read、sdo-write、alias、pdo、foe-ota。"
        )),
    }
}
