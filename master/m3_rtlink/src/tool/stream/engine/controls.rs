use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_gui_write(
    cmd: &crate::tool::gui_bridge::GuiWriteCommand,
    tx_specs: &[TxSpec],
    live_overrides: &mut HashMap<String, f64>,
    profile: Option<&DeviceProfile>,
    transport: Option<TransportKind>,
    loaded_symbols: Option<&[std::sync::Arc<MemoryVariable>]>,
    jlink: Option<&crate::tool::jlink::ffi::Jlink>,
    shared_jlink: Option<&crate::tool::session_share::ActiveSessionInfo>,
    master: Option<&mut Master>,
    slave: u16,
) -> Result<Value, String> {
    let raw_str = match &cmd.value {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    };
    let tx_matched = tx_specs.iter().any(|spec| {
        let n = spec.name();
        n == cmd.key || n == format!("tx_{}", cmd.key)
    });
    if tx_matched
        && let Ok(num) =
            raw_str
                .parse::<f64>()
                .or_else(|_| match raw_str.to_ascii_lowercase().as_str() {
                    "true" | "on" => Ok(1.0),
                    "false" | "off" => Ok(0.0),
                    _ => Err(()),
                })
        && num.is_finite()
    {
        live_overrides.insert(cmd.key.clone(), num);
        if !cmd.key.starts_with("tx_") {
            live_overrides.insert(format!("tx_{}", cmd.key), num);
        }
        return Ok(json!(num));
    }

    let entry_owned;
    let entry = if let Some(found) = profile.and_then(|p| p.find_any(&cmd.key)) {
        found
    } else {
        entry_owned = ObjectEntry::parse_adhoc(&cmd.key, transport, loaded_symbols)?;
        &entry_owned
    };
    if !entry.writable {
        return Err(format!("对象\"{}\"为只读, 不可写入", entry.key()));
    }
    let physical = entry.parse_input_value(&raw_str)?;
    let raw_val = entry.physical_to_raw(physical);
    match entry.resolve_for_transport(transport, loaded_symbols)? {
        ResolvedBinding::Memory {
            address,
            scalar,
            little_endian,
        } => {
            let bytes = scalar.encode_f64(raw_val, little_endian)?;
            if let Some(jl) = jlink {
                jl.write(address, &bytes)?;
            } else if let Some(shared) = shared_jlink {
                crate::tool::session_share::write_memory_shared(
                    shared,
                    "rtlink gui",
                    address,
                    &bytes,
                )?;
            } else {
                return Err("当前采样会话未打开 J-Link 连接".into());
            }
        }
        ResolvedBinding::BusObject {
            index,
            subindex,
            scalar,
        } => {
            let bytes = scalar.encode_f64(raw_val, true)?;
            let m = master.ok_or("当前采样会话未打开 EtherCAT 主站连接")?;
            m.sdo_write(slave, index, subindex, &bytes)?;
        }
    }
    Ok(entry.format_value(physical))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn read_gui_controls_live(
    keys: &[String],
    tx_specs: &[TxSpec],
    live_overrides: &HashMap<String, f64>,
    profile: Option<&DeviceProfile>,
    transport: Option<TransportKind>,
    loaded_symbols: Option<&[std::sync::Arc<MemoryVariable>]>,
    jlink: Option<&crate::tool::jlink::ffi::Jlink>,
    shared_jlink: Option<&crate::tool::session_share::ActiveSessionInfo>,
    mut master: Option<&mut Master>,
    slave: u16,
) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for raw_key in keys {
        let k = raw_key.trim();
        if k.is_empty() || k.starts_with("udp:") {
            continue;
        }
        let tx_matched = tx_specs.iter().any(|spec| {
            let n = spec.name();
            n == k || n == format!("tx_{k}")
        });
        if tx_matched {
            if let Some(&ov) = live_overrides
                .get(k)
                .or_else(|| live_overrides.get(&format!("tx_{k}")))
            {
                out.insert(raw_key.clone(), json!(ov));
            }
            continue;
        }
        let entry_owned;
        let entry = if let Some(found) = profile.and_then(|p| p.find_any(k)) {
            found
        } else {
            let Ok(parsed) = ObjectEntry::parse_adhoc(k, transport, loaded_symbols) else {
                continue;
            };
            entry_owned = parsed;
            &entry_owned
        };
        let Ok(binding) = entry.resolve_for_transport(transport, loaded_symbols) else {
            continue;
        };
        let raw_opt = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let sz = scalar.size();
                if let Some(jl) = jlink {
                    let mut buf = [0u8; 8];
                    if jl.read(address, &mut buf[..sz]).is_ok() {
                        scalar.decode(&buf[..sz], little_endian)
                    } else {
                        None
                    }
                } else if let Some(shared) = shared_jlink {
                    crate::tool::session_share::read_memory_shared(shared, address, sz as u32, None)
                        .ok()
                        .and_then(|buf| scalar.decode(&buf, little_endian))
                } else {
                    None
                }
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                if let Some(m) = master.as_deref_mut() {
                    if let Ok(bytes) = m.sdo_read(slave, index, subindex)
                        && bytes.len() >= scalar.size()
                    {
                        scalar.decode(&bytes[..scalar.size()], true)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        };
        if let Some(raw_val) = raw_opt
            && raw_val.is_finite()
        {
            let phys = entry.raw_to_physical(raw_val);
            out.insert(raw_key.clone(), entry.format_value(phys));
        }
    }
    out
}
