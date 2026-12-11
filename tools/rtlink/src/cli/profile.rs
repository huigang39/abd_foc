use super::{
    collect_options, ethercat_cli, explicit_jlink_probe, find_option, has_flag, jlink_cli,
    parse_f64, parse_u8, parse_u16, parse_u32, required_option,
};
use crate::{
    DebugInterface, TransportKind,
    jlink::symbols,
    profile::{DeviceProfile, ObjectEntry, ObjectIo, ResolvedBinding},
    stream::{RxSpec, StreamConfig, TxSpec, execute_stream},
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn resolve_transport(args: &[String], profile: Option<&DeviceProfile>) -> Option<TransportKind> {
    if let Some(raw) = find_option(args, "--transport") {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ethercat" => return Some(TransportKind::Ethercat),
            "jlink" | "j-link" => return Some(TransportKind::Jlink),
            "canfd" | "can-fd" => return Some(TransportKind::CanFd),
            _ => {}
        }
    }
    if let Some(iface) = find_option(args, "--interface")
        && !iface.eq_ignore_ascii_case("swd")
        && !iface.eq_ignore_ascii_case("jtag")
    {
        return Some(TransportKind::Ethercat);
    }
    if let Some(tr) = profile.and_then(DeviceProfile::default_transport) {
        return Some(tr);
    }
    let has_jlink = crate::session_share::find_jlink_session(None)
        .ok()
        .flatten()
        .is_some();
    let has_ecat = crate::session_share::find_ethercat_session_any(None)
        .ok()
        .flatten()
        .is_some();
    if has_ecat && !has_jlink {
        return Some(TransportKind::Ethercat);
    }
    None
}

fn discover_profile_with_session(args: &[String]) -> Result<Option<DeviceProfile>, String> {
    if let Some(explicit) = find_option(args, "--profile") {
        return DeviceProfile::discover_optional(Some(&explicit));
    }
    if let Some(found) = DeviceProfile::discover_optional(None)? {
        return Ok(Some(found));
    }
    if let Ok(Some(sess)) =
        crate::session_share::find_jlink_session(explicit_jlink_probe(args).ok().flatten())
        && let Some(prof_path) = sess.extras.profile.as_deref()
        && Path::new(prof_path).is_file()
    {
        return DeviceProfile::load_from_path(Path::new(prof_path)).map(Some);
    }
    let explicit_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    if let Ok(Some(sess)) =
        crate::session_share::find_ethercat_session_any(explicit_nic.as_deref())
        && let Some(prof_path) = sess.extras.profile.as_deref()
        && Path::new(prof_path).is_file()
    {
        return DeviceProfile::load_from_path(Path::new(prof_path)).map(Some);
    }
    Ok(None)
}

#[allow(clippy::type_complexity)]
fn resolve_conn(
    args: &[String],
    profile: Option<&DeviceProfile>,
) -> Result<
    (
        Option<TransportKind>,
        Option<u32>,
        Option<String>,
        DebugInterface,
        u32,
        Option<PathBuf>,
        Option<String>,
        u16,
    ),
    String,
> {
    let transport = resolve_transport(args, profile);
    let active_jlink = if transport != Some(TransportKind::Ethercat) {
        crate::session_share::find_jlink_session(explicit_jlink_probe(args)?).ok().flatten()
    } else {
        None
    };
    let probe = explicit_jlink_probe(args)?
        .or_else(|| active_jlink.as_ref().and_then(|s| s.identity.probe))
        .or_else(|| profile.and_then(|p| p.connection.probe));
    let device = find_option(args, "--device")
        .or_else(|| active_jlink.as_ref().map(|s| s.identity.device.clone()))
        .or_else(|| profile.and_then(|p| p.connection.device.clone()));
    let interface = match find_option(args, "--interface") {
        Some(raw) if raw.eq_ignore_ascii_case("swd") || raw.eq_ignore_ascii_case("jtag") => {
            DebugInterface::parse(&raw)?
        }
        _ => active_jlink
            .as_ref()
            .and_then(|s| s.extras.interface.as_deref())
            .and_then(|s| DebugInterface::parse(s).ok())
            .or_else(|| profile.and_then(|p| p.connection.interface))
            .unwrap_or(DebugInterface::Swd),
    };
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => active_jlink
            .as_ref()
            .and_then(|s| s.extras.speed_khz)
            .or_else(|| profile.and_then(|p| p.connection.speed_khz))
            .unwrap_or(4_000),
    };
    let elf_path = match profile {
        Some(p) => p.resolved_elf(find_option(args, "--elf").as_deref()),
        None => find_option(args, "--elf").map(PathBuf::from),
    }
    .or_else(|| {
        active_jlink
            .as_ref()
            .and_then(|s| s.extras.elf.as_deref())
            .map(PathBuf::from)
    });
    let explicit_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    let active_ecat = if transport == Some(TransportKind::Ethercat) || explicit_nic.is_some() {
        crate::session_share::find_ethercat_session_any(explicit_nic.as_deref())
            .ok()
            .flatten()
    } else {
        None
    };
    let ethercat_interface = explicit_nic
        .or_else(|| {
            active_ecat
                .as_ref()
                .and_then(crate::session_share::extract_ethercat_interface)
        })
        .or_else(|| profile.and_then(|p| p.connection.ethercat_interface.clone()));
    let slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => active_ecat
            .as_ref()
            .and_then(crate::session_share::extract_ethercat_slave)
            .or_else(|| profile.and_then(|p| p.connection.slave))
            .unwrap_or(1),
    };
    Ok((
        transport,
        probe,
        device,
        interface,
        speed_khz,
        elf_path,
        ethercat_interface,
        slave,
    ))
}

fn binding_label(binding: Option<&ResolvedBinding>, entry: &ObjectEntry) -> String {
    match binding {
        Some(ResolvedBinding::Memory { address, .. }) => format!("0x{address:08X}"),
        Some(ResolvedBinding::BusObject {
            index, subindex, ..
        }) => format!("0x{index:04X}:0x{subindex:02X}"),
        None => entry
            .address
            .clone()
            .or_else(|| entry.index.clone())
            .or_else(|| entry.symbol.clone())
            .unwrap_or_else(|| "-".into()),
    }
}

fn entry_json(
    entry: &ObjectEntry,
    physical: f64,
    binding: Option<&ResolvedBinding>,
) -> Value {
    json!({
        "id": entry.key(),
        "name": entry.display_name(),
        "group": entry.group,
        "binding": binding_label(binding, entry),
        "type": entry.data_type,
        "value": entry.format_value(physical),
        "rawNumber": if physical.is_finite() { json!((physical * 1e6).round() / 1e6) } else { Value::Null },
        "enumLabel": entry.enum_text(physical),
        "unit": entry.unit,
        "min": entry.min,
        "max": entry.max,
        "writable": entry.writable,
    })
}

pub(crate) fn run_sdo(
    args: &[String],
    _progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let sub = args
        .first()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-'))
        .unwrap_or("list");
    let rest = if args.first().is_some_and(|s| !s.starts_with('-')) {
        &args[1..]
    } else {
        args
    };
    let profile = discover_profile_with_session(rest)?;
    let (transport, probe, device, interface, speed_khz, elf_path, ethercat_interface, slave) =
        resolve_conn(rest, profile.as_ref())?;

    match sub {
        "list" => {
            let group_filter = find_option(rest, "--group").map(|s| s.to_lowercase());
            let kw_filter = find_option(rest, "--filter").map(|s| s.to_lowercase());
            let limit = match find_option(rest, "--limit") {
                Some(raw) => parse_u32(&raw, "--limit")? as usize,
                None => 100,
            };

            let owned_elf_entries: Vec<ObjectEntry>;
            let selected: Vec<&ObjectEntry> = if let Some(prof) = &profile {
                prof.sdo
                    .iter()
                    .filter(|e| {
                        group_filter.as_ref().is_none_or(|g| {
                            e.group
                                .as_deref()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains(g)
                        }) && kw_filter.as_ref().is_none_or(|kw| {
                            e.key().to_lowercase().contains(kw)
                                || e.display_name().to_lowercase().contains(kw)
                        })
                    })
                    .take(limit)
                    .collect()
            } else if let Some(elf) = &elf_path {
                let loaded = symbols::load(elf)?;
                owned_elf_entries = loaded
                    .variables
                    .iter()
                    .filter(|v| {
                        kw_filter
                            .as_ref()
                            .is_none_or(|kw| v.name.to_lowercase().contains(kw))
                    })
                    .take(limit)
                    .map(|v| ObjectEntry::from_symbol(v, "ELF", true))
                    .collect();
                owned_elf_entries.iter().collect()
            } else {
                return Err(crate::tr(
                    "sdo list requires --profile <profile.json> or --elf <fw.elf> (use `rtlink sdo read` / `rtlink sdo write` for ad-hoc access)",
                    "sdo list 需要提供 --profile <profile.json> 或 --elf <fw.elf>(单次读写可直接用 `rtlink sdo read` / `rtlink sdo write`)",
                )
                .into());
            };

            if selected.is_empty() {
                return Ok(json!({
                    "profile": profile.as_ref().map(|p| p.name.as_str()).unwrap_or("elf"),
                    "count": 0,
                    "sdo": []
                }));
            }

            let mut io = ObjectIo::open(
                profile.as_ref(),
                transport,
                probe,
                device,
                interface,
                speed_khz,
                elf_path,
                ethercat_interface,
                slave,
                &selected,
            )?;
            let mut list = Vec::with_capacity(selected.len());
            for entry in selected {
                let b = entry
                    .resolve_for_transport(io.transport, io.symbols.as_deref())
                    .ok();
                let val = io.read_entry(entry)?;
                list.push(entry_json(entry, val, b.as_ref()));
            }
            Ok(json!({
                "profile": profile.as_ref().map(|p| p.name.as_str()).unwrap_or("elf"),
                "count": list.len(),
                "sdo": list
            }))
        }
        "read" | "get" => {
            if let Some(idx_raw) = find_option(rest, "--index") {
                let nic = ethercat_interface.ok_or_else(|| {
                    crate::tr(
                        "Reading CoE SDO via --index requires --interface <nic>",
                        "使用 --index 读取 CoE SDO 需要指定 --interface <网卡名>",
                    )
                    .to_owned()
                })?;
                let index = parse_u16(&idx_raw, "--index")?;
                let sub_idx = match find_option(rest, "--sub") {
                    Some(raw) => parse_u8(&raw, "--sub")?,
                    None => 0,
                };
                let kind = find_option(rest, "--type");
                return ethercat_cli::read_raw_coe_sdo(&nic, slave, index, sub_idx, kind.as_deref());
            }

            let ids = collect_options(rest, "--id");
            if ids.is_empty() {
                return Err(crate::tr(
                    "Specify target SDO object(s) via --id <id|symbol|0xADDR:type|0xINDEX:0xSUB:type> (or --index <0xHEX>)",
                    "请通过 --id <对象ID|符号|0xADDR:type|0xINDEX:0xSUB:type>(或 --index <0xHEX>)指定要读取的 SDO 对象",
                )
                .into());
            }
            let loaded_syms = match &elf_path {
                Some(p) if p.is_file() => Some(symbols::load(p)?.variables),
                _ => None,
            };
            let mut resolved_entries: Vec<ObjectEntry> = Vec::with_capacity(ids.len());
            for id in &ids {
                if let Some(found) = profile.as_ref().and_then(|p| p.find_any(id)) {
                    resolved_entries.push(found.clone());
                } else {
                    resolved_entries.push(ObjectEntry::parse_adhoc(
                        id,
                        transport,
                        loaded_syms.as_deref(),
                    )?);
                }
            }
            let refs: Vec<&ObjectEntry> = resolved_entries.iter().collect();
            let mut io = ObjectIo::open(
                profile.as_ref(),
                transport,
                probe,
                device,
                interface,
                speed_khz,
                elf_path,
                ethercat_interface,
                slave,
                &refs,
            )?;
            let mut list = Vec::with_capacity(refs.len());
            for entry in refs {
                let b = entry
                    .resolve_for_transport(io.transport, io.symbols.as_deref())
                    .ok();
                let val = io.read_entry(entry)?;
                list.push(entry_json(entry, val, b.as_ref()));
            }
            Ok(json!({
                "profile": profile.as_ref().map(|p| p.name.as_str()).unwrap_or("adhoc"),
                "count": list.len(),
                "sdo": list
            }))
        }
        "write" | "set" => {
            if let Some(idx_raw) = find_option(rest, "--index") {
                let nic = ethercat_interface.ok_or_else(|| {
                    crate::tr(
                        "Writing CoE SDO via --index requires --interface <nic>",
                        "使用 --index 写入 CoE SDO 需要指定 --interface <网卡名>",
                    )
                    .to_owned()
                })?;
                let index = parse_u16(&idx_raw, "--index")?;
                let sub_idx = match find_option(rest, "--sub") {
                    Some(raw) => parse_u8(&raw, "--sub")?,
                    None => 0,
                };
                let kind = required_option(rest, "--type")?;
                let val_str = required_option(rest, "--value")?;
                return ethercat_cli::write_raw_coe_sdo(&nic, slave, index, sub_idx, &kind, &val_str);
            }

            let mut pairs: Vec<(String, String)> = Vec::new();
            if let Some(file) = find_option(rest, "--apply-file") {
                let bytes = std::fs::read(&file)
                    .map_err(|e| format!("无法读取 SDO 预设文件 {file}: {e}"))?;
                let doc: Value = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("SDO 预设 JSON 解析失败: {e}"))?;
                if let Some(obj) = doc
                    .get("values")
                    .and_then(Value::as_object)
                    .or_else(|| doc.as_object())
                {
                    for (k, v) in obj {
                        let s = match v {
                            Value::String(st) => st.clone(),
                            other => other.to_string(),
                        };
                        pairs.push((k.clone(), s));
                    }
                }
            }
            for spec in collect_options(rest, "--set") {
                let (k, v) = spec
                    .rsplit_once('=')
                    .ok_or_else(|| format!("无效的 --set 表达式\"{spec}\"(应为 target=value)"))?;
                pairs.push((k.trim().to_owned(), v.trim().to_owned()));
            }
            if pairs.is_empty() {
                return Err(crate::tr(
                    "Specify SDO write(s) via --set <target=value>, --apply-file <preset.json>, or --index/--value",
                    "请通过 --set <target=value>, --apply-file <preset.json> 或 --index/--value 指定要写入的 SDO 对象",
                )
                .into());
            }

            let loaded_syms = match &elf_path {
                Some(p) if p.is_file() => Some(symbols::load(p)?.variables),
                _ => None,
            };
            let mut resolved_writes: Vec<(ObjectEntry, f64)> = Vec::with_capacity(pairs.len());
            for (k, raw_v) in &pairs {
                let entry = if let Some(found) = profile.as_ref().and_then(|p| p.find_any(k)) {
                    found.clone()
                } else {
                    ObjectEntry::parse_adhoc(k, transport, loaded_syms.as_deref())?
                };
                let physical = entry.parse_input_value(raw_v)?;
                resolved_writes.push((entry, physical));
            }
            let refs: Vec<&ObjectEntry> = resolved_writes.iter().map(|(e, _)| e).collect();
            let mut io = ObjectIo::open(
                profile.as_ref(),
                transport,
                probe,
                device,
                interface,
                speed_khz,
                elf_path,
                ethercat_interface,
                slave,
                &refs,
            )?;
            let mut applied = Vec::with_capacity(resolved_writes.len());
            for (entry, physical) in &resolved_writes {
                io.write_entry(entry, *physical, "rtlink sdo write")?;
                let readback = io.read_entry(entry).unwrap_or(*physical);
                let b = entry
                    .resolve_for_transport(io.transport, io.symbols.as_deref())
                    .ok();
                applied.push(entry_json(entry, readback, b.as_ref()));
            }
            Ok(json!({
                "status": "applied",
                "profile": profile.as_ref().map(|p| p.name.as_str()).unwrap_or("adhoc"),
                "appliedCount": applied.len(),
                "applied": applied
            }))
        }
        "export" => {
            let prof = profile.as_ref().ok_or_else(|| {
                crate::tr(
                    "sdo export requires --profile <profile.json>",
                    "sdo export 需要通过 --profile <profile.json> 指定对象字典",
                )
                .to_owned()
            })?;
            let output_path = required_option(rest, "--output")?;
            let refs: Vec<&ObjectEntry> = prof.sdo.iter().collect();
            let mut io = ObjectIo::open(
                Some(prof),
                transport,
                probe,
                device,
                interface,
                speed_khz,
                elf_path,
                ethercat_interface,
                slave,
                &refs,
            )?;
            let mut map = serde_json::Map::new();
            for entry in &prof.sdo {
                if !entry.writable {
                    continue;
                }
                let val = io.read_entry(entry)?;
                map.insert(entry.key().to_owned(), entry.format_value(val));
            }
            let payload = json!({
                "profile": prof.name,
                "values": map
            });
            if let Some(parent) = Path::new(&output_path).parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(
                &output_path,
                serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "exported",
                "profile": prof.name,
                "output": output_path,
                "count": payload["values"].as_object().map_or(0, |m| m.len())
            }))
        }
        _ => Err(if crate::is_zh() {
            format!("未知 sdo 子命令\"{sub}\". 可选: list, read, write, export")
        } else {
            format!("Unknown sdo subcommand \"{sub}\". Expected: list, read, write, export")
        }),
    }
}

pub(crate) fn run_pdo(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let sub = args
        .first()
        .map(String::as_str)
        .filter(|s| !s.starts_with('-'))
        .unwrap_or("run");
    let rest = if args.first().is_some_and(|s| !s.starts_with('-')) {
        &args[1..]
    } else {
        args
    };

    match sub {
        "map" | "inspect" => {
            let profile = discover_profile_with_session(rest)?;
            let (transport, _, _, _, _, elf_path, ethercat_interface, slave) =
                resolve_conn(rest, profile.as_ref())?;
            if transport == Some(TransportKind::Ethercat)
                && (profile.is_none() || has_flag(rest, "--bus"))
            {
                let nic = ethercat_interface.ok_or_else(|| {
                    crate::tr(
                        "Inspecting EtherCAT slave PDO mapping requires --interface <nic>",
                        "查看 EtherCAT 从站硬件 PDO 映射需要传入 --interface <网卡名>",
                    )
                    .to_owned()
                })?;
                return ethercat_cli::inspect_bus_pdo(&nic, slave, rest);
            }
            let prof = profile.ok_or_else(|| {
                crate::tr(
                    "Pass --profile <profile.json> to inspect PDO mapping, or pass --interface <nic> to inspect live EtherCAT slave PDOs",
                    "查看 PDO 映射请传入 --profile <profile.json>, 或传入 --interface <网卡名> 查看 EtherCAT 从站 PDO 映射",
                )
                .to_owned()
            })?;
            let loaded_syms = match &elf_path {
                Some(p) if p.is_file() => Some(symbols::load(p)?.variables),
                _ => None,
            };
            let describe_list = |items: &[ObjectEntry]| -> Vec<Value> {
                items
                    .iter()
                    .map(|e| {
                        let jlink_b = e
                            .resolve_for_transport(
                                Some(TransportKind::Jlink),
                                loaded_syms.as_deref(),
                            )
                            .ok();
                        let bus_b = e
                            .resolve_for_transport(Some(TransportKind::Ethercat), None)
                            .ok();
                        json!({
                            "id": e.key(),
                            "name": e.display_name(),
                            "group": e.group,
                            "type": e.data_type,
                            "unit": e.unit,
                            "jlink": jlink_b.map(|b| binding_label(Some(&b), e)),
                            "bus": bus_b.map(|b| binding_label(Some(&b), e)),
                            "hz": e.hz.or(prof.pdo.default_hz),
                        })
                    })
                    .collect()
            };
            Ok(json!({
                "profile": prof.name,
                "defaultHz": prof.pdo.default_hz.unwrap_or(1000.0),
                "mode": prof.pdo.mode.as_deref().unwrap_or("hss"),
                "txpdo": describe_list(&prof.pdo.txpdo),
                "rxpdo": describe_list(&prof.pdo.rxpdo),
            }))
        }
        "read" => {
            let profile = discover_profile_with_session(rest)?;
            let (transport, probe, device, interface, speed_khz, elf_path, ethercat_interface, slave) =
                resolve_conn(rest, profile.as_ref())?;
            let loaded_syms = match &elf_path {
                Some(p) if p.is_file() => Some(symbols::load(p)?.variables),
                _ => None,
            };
            let cli_tx = collect_options(rest, "--txpdo");
            let mut entries: Vec<ObjectEntry> = Vec::new();
            if !cli_tx.is_empty() {
                for spec in &cli_tx {
                    let head = spec.rsplit_once('@').map(|(h, _)| h).unwrap_or(spec.as_str());
                    if let Some(found) = profile.as_ref().and_then(|p| p.find_any(head)) {
                        entries.push(found.clone());
                    } else {
                        entries.push(ObjectEntry::parse_adhoc(
                            head,
                            transport,
                            loaded_syms.as_deref(),
                        )?);
                    }
                }
            } else if let Some(prof) = &profile {
                entries.extend(prof.pdo.txpdo.clone());
            }
            if entries.is_empty() {
                return Err(crate::tr(
                    "pdo read requires at least one TxPDO entry via --txpdo <target>... or --profile <profile.json>",
                    "pdo read 需要通过 --txpdo <对象>... 或 --profile <profile.json> 提供至少一个 TxPDO 条目",
                )
                .into());
            }
            let refs: Vec<&ObjectEntry> = entries.iter().collect();
            let mut io = ObjectIo::open(
                profile.as_ref(),
                transport,
                probe,
                device,
                interface,
                speed_khz,
                elf_path,
                ethercat_interface,
                slave,
                &refs,
            )?;
            let mut items = Vec::with_capacity(refs.len());
            for entry in refs {
                let b = entry
                    .resolve_for_transport(io.transport, io.symbols.as_deref())
                    .ok();
                let val = io.read_entry(entry)?;
                items.push(entry_json(entry, val, b.as_ref()));
            }
            Ok(json!({
                "profile": profile.as_ref().map(|p| p.name.as_str()).unwrap_or("adhoc"),
                "count": items.len(),
                "txpdo": items
            }))
        }
        "run" => run_pdo_stream(rest, false, progress),
        _ => Err(if crate::is_zh() {
            format!("未知 pdo 子命令\"{sub}\". 可选: map, read, run")
        } else {
            format!("Unknown pdo subcommand \"{sub}\". Expected: map, read, run")
        }),
    }
}

pub(crate) fn run_gui(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    run_pdo_stream(args, true, progress)
}

fn run_pdo_stream(
    args: &[String],
    force_gui: bool,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let use_gui = force_gui || has_flag(args, "--gui");
    let mut plan_json = Value::Null;
    if let Some(plan_path) = find_option(args, "--plan") {
        let bytes = std::fs::read(&plan_path)
            .map_err(|e| format!("无法读取 PDO 方案文件 {plan_path}: {e}"))?;
        plan_json =
            serde_json::from_slice(&bytes).map_err(|e| format!("PDO 方案 JSON 格式错误: {e}"))?;
    }

    let profile = if let Some(p) = find_option(args, "--profile").or_else(|| {
        plan_json
            .get("profile")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
    }) {
        DeviceProfile::discover_optional(Some(&p))?
    } else {
        discover_profile_with_session(args)?
    };

    let transport = resolve_transport(args, profile.as_ref());
    let duration_ms = match find_option(args, "--duration-ms") {
        Some(raw) => u64::from(parse_u32(&raw, "--duration-ms")?),
        None => plan_json
            .get("durationMs")
            .and_then(Value::as_u64)
            .unwrap_or(if use_gui { 0 } else { 2000 }),
    };
    let default_hz = match find_option(args, "--hz") {
        Some(raw) => parse_f64(&raw, "--hz")?,
        None => plan_json
            .get("hz")
            .and_then(Value::as_f64)
            .or_else(|| profile.as_ref().and_then(|p| p.pdo.default_hz))
            .unwrap_or(1000.0),
    };

    let mut rx_specs = Vec::new();
    if let Some(arr) = plan_json
        .get("txpdo")
        .or_else(|| plan_json.get("rx"))
        .and_then(Value::as_array)
    {
        for item in arr {
            rx_specs.push(RxSpec::from_json(item, default_hz)?);
        }
    }
    for raw in collect_options(args, "--txpdo") {
        rx_specs.push(RxSpec::parse(&raw, default_hz)?);
    }

    let mut tx_specs = Vec::new();
    if let Some(arr) = plan_json
        .get("rxpdo")
        .or_else(|| plan_json.get("tx"))
        .and_then(Value::as_array)
    {
        for item in arr {
            tx_specs.push(TxSpec::from_json(item, default_hz)?);
        }
    }
    for raw in collect_options(args, "--rxpdo") {
        tx_specs.push(TxSpec::parse(&raw, default_hz)?);
    }

    if rx_specs.is_empty()
        && tx_specs.is_empty()
        && let Some(prof) = &profile
    {
        for e in &prof.pdo.txpdo {
            rx_specs.push(RxSpec::Auto {
                name: e.key().to_owned(),
                raw_target: e.key().to_owned(),
                hz: e.hz.unwrap_or(default_hz),
            });
        }
        for e in &prof.pdo.rxpdo {
            if let Some(sig_raw) = e.signal.as_deref().filter(|s| !s.trim().is_empty()) {
                tx_specs.push(TxSpec::Auto {
                    name: format!("tx_{}", e.key()),
                    raw_target: e.key().to_owned(),
                    hz: e.hz.unwrap_or(default_hz),
                    signal: crate::stream::SignalSource::parse(sig_raw)?,
                });
            }
        }
    }

    let mut auto_widget_seeded = false;
    let mut gui_controls = Vec::new();
    if use_gui {
        if let Some(ctrl_path) = find_option(args, "--controls") {
            let text = std::fs::read_to_string(&ctrl_path)
                .map_err(|e| format!("无法读取 --controls 文件 {ctrl_path}: {e}"))?;
            let parsed: Value = serde_json::from_str(&text)
                .map_err(|e| format!("--controls JSON 格式错误: {e}"))?;
            gui_controls.extend(crate::gui_bridge::normalize_controls_json(&parsed)?);
        }
        for spec in collect_options(args, "--widget") {
            gui_controls.push(crate::gui_bridge::parse_widget_spec(&spec)?);
        }
        if let Some(prof) = &profile {
            let existing: std::collections::HashSet<String> = gui_controls
                .iter()
                .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_owned))
                .collect();
            for ctrl in crate::gui_bridge::controls_from_profile(prof) {
                if let Some(k) = ctrl.get("key").and_then(Value::as_str)
                    && !existing.contains(k)
                {
                    gui_controls.push(ctrl);
                }
            }
        }
        if rx_specs.is_empty() && tx_specs.is_empty() {
            for ctrl in gui_controls.iter().take(12) {
                if let Some(k) = ctrl.get("key").and_then(Value::as_str) {
                    rx_specs.push(RxSpec::Auto {
                        name: k.to_owned(),
                        raw_target: k.to_owned(),
                        hz: 50.0,
                    });
                    auto_widget_seeded = true;
                }
            }
        }
    }

    if rx_specs.is_empty() && tx_specs.is_empty() {
        return Err(crate::tr(
            "Specify at least one PDO channel via --txpdo <target[@hz]>, --rxpdo <target[@hz]=signal>, --profile <profile.json>, --widget <spec>, or --plan <plan.json>",
            "请通过 --txpdo <目标[@hz]>, --rxpdo <目标[@hz]=信号>, --profile <profile.json>, --widget <控件> 或 --plan <plan.json> 指定至少一个通道",
        )
        .into());
    }

    let eff_transport = transport.unwrap_or(TransportKind::Jlink);
    let explicit_jlink = rx_specs.iter().any(|r| {
        matches!(
            r,
            RxSpec::Hss { .. } | RxSpec::Dmr { .. } | RxSpec::Rtt { .. } | RxSpec::RttPlus { .. }
        )
    }) || tx_specs
        .iter()
        .any(|t| matches!(t, TxSpec::Mem { .. } | TxSpec::Rtt { .. }));
    let auto_on_jlink = eff_transport == TransportKind::Jlink
        && (rx_specs.iter().any(|r| matches!(r, RxSpec::Auto { .. }))
            || tx_specs.iter().any(|t| matches!(t, TxSpec::Auto { .. })));

    let (active_jlink_opt, probe, device, debug_interface, default_speed_khz) =
        if explicit_jlink || auto_on_jlink {
            let active =
                crate::session_share::require_jlink_session(explicit_jlink_probe(args)?)?;
            let (p, dev, iface, khz) = jlink_cli::session_connection_params(&active, args)?;
            (Some(active), Some(p), Some(dev), iface, khz)
        } else {
            (None, None, None, DebugInterface::Swd, 4_000)
        };

    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => plan_json
            .get("speedKhz")
            .and_then(Value::as_u64)
            .map(|v| v as u32)
            .or_else(|| profile.as_ref().and_then(|p| p.connection.speed_khz))
            .unwrap_or(default_speed_khz),
    };
    let elf_path = find_option(args, "--elf")
        .or_else(|| {
            plan_json
                .get("elf")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .map(PathBuf::from)
        .or_else(|| profile.as_ref().and_then(|p| p.resolved_elf(None)))
        .or_else(|| {
            active_jlink_opt
                .as_ref()
                .and_then(|s| s.extras.elf.as_deref())
                .map(PathBuf::from)
        });
    let rtt_address = match find_option(args, "--rtt-addr") {
        Some(raw) => Some(parse_u32(&raw, "--rtt-addr")?),
        None => None,
    };
    let timestamp_hz = match find_option(args, "--timestamp-hz") {
        Some(raw) => u64::from(parse_u32(&raw, "--timestamp-hz")?),
        None => plan_json
            .get("timestampHz")
            .and_then(Value::as_u64)
            .unwrap_or(1_000_000),
    };
    let explicit_ecat_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"))
        .or_else(|| {
            plan_json
                .get("interface")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        });
    let active_ecat_opt = if eff_transport == TransportKind::Ethercat || explicit_ecat_nic.is_some()
    {
        crate::session_share::find_ethercat_session_any(explicit_ecat_nic.as_deref())?
    } else {
        None
    };
    let ethercat_interface = explicit_ecat_nic
        .or_else(|| {
            active_ecat_opt
                .as_ref()
                .and_then(crate::session_share::extract_ethercat_interface)
        })
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|p| p.connection.ethercat_interface.clone())
        });
    let ethercat_slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => plan_json
            .get("slave")
            .and_then(Value::as_u64)
            .map(|v| v as u16)
            .or_else(|| {
                active_ecat_opt
                    .as_ref()
                    .and_then(crate::session_share::extract_ethercat_slave)
            })
            .or_else(|| profile.as_ref().and_then(|p| p.connection.slave))
            .unwrap_or(1),
    };
    let esi_files: Vec<PathBuf> = collect_options(args, "--esi")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let csv_path = find_option(args, "--csv")
        .or_else(|| {
            plan_json
                .get("csv")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .map(PathBuf::from);
    let udp_target = find_option(args, "--udp").or_else(|| {
        plan_json
            .get("udp")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
    });
    let listen_udp_port = match find_option(args, "--listen-udp") {
        Some(raw) => Some(parse_u16(&raw, "--listen-udp")?),
        None => plan_json
            .get("listenUdp")
            .and_then(Value::as_u64)
            .map(|v| v as u16),
    };

    let force_dmr = has_flag(args, "--dmr")
        || auto_widget_seeded
        || plan_json
            .get("mode")
            .and_then(Value::as_str)
            .is_some_and(|m| m.eq_ignore_ascii_case("dmr"))
        || profile
            .as_ref()
            .and_then(|p| p.pdo.mode.as_deref())
            .is_some_and(|m| m.eq_ignore_ascii_case("dmr"));

    let needs_exclusive_jlink = !force_dmr
        && (rx_specs.iter().any(|r| match r {
            RxSpec::Hss { .. } | RxSpec::Rtt { .. } | RxSpec::RttPlus { .. } => true,
            RxSpec::Auto { raw_target, .. } if eff_transport == TransportKind::Jlink => {
                let entry_mode = profile
                    .as_ref()
                    .and_then(|p| p.find_any(raw_target))
                    .and_then(|e| e.mode.as_deref());
                !entry_mode.is_some_and(|m| m.eq_ignore_ascii_case("dmr"))
            }
            _ => false,
        }) || tx_specs.iter().any(|t| matches!(t, TxSpec::Rtt { .. })));

    let use_shared_jlink = !needs_exclusive_jlink
        && active_jlink_opt
            .as_ref()
            .is_some_and(|active| active.allow_shared_reads);

    let _lease = match &active_jlink_opt {
        Some(active) if !use_shared_jlink && active.owner == "rtlink connect" => Some(
            crate::session_share::acquire_exclusive_lease(active, "rtlink pdo")?,
        ),
        _ => None,
    };
    let _ecat_lease = match &active_ecat_opt {
        Some(active) if active.owner == "rtlink connect" => Some(
            crate::session_share::acquire_exclusive_lease(active, "rtlink pdo")?,
        ),
        _ => None,
    };
    if active_jlink_opt.is_some() {
        crate::jlink::gate::acknowledge();
    }
    let shared_jlink = if use_shared_jlink {
        active_jlink_opt.clone()
    } else {
        None
    };

    let gui = if use_gui {
        let explicit_gui_port = match find_option(args, "--gui-port") {
            Some(raw) => Some(parse_u16(&raw, "--gui-port")?),
            None => None,
        };
        let port = crate::gui_bridge::ensure_gui_running(!has_flag(args, "--no-open"), explicit_gui_port)?;
        let panels: Vec<Vec<String>> = collect_options(args, "--panel")
            .into_iter()
            .map(|spec| {
                spec.split(',')
                    .map(|s| s.split(':').next().unwrap_or(s).trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|list| !list.is_empty())
            .collect();
        let window_s = match find_option(args, "--window-s") {
            Some(raw) => parse_f64(&raw, "--window-s")?,
            None => 10.0,
        };
        let source = if let Some(title) = find_option(args, "--title") {
            title
        } else if let Some(prof) = &profile
            && !prof.name.is_empty()
        {
            format!("rtlink | {}", prof.name)
        } else if let Some(dev) = &device {
            format!("rtlink | {dev}")
        } else if let Some(nic) = &ethercat_interface {
            format!("rtlink | {nic}#{ethercat_slave}")
        } else {
            "rtlink gui".into()
        };
        Some(crate::gui_bridge::GuiStreamConfig {
            port,
            source,
            panels,
            controls: gui_controls,
            window_s,
        })
    } else {
        None
    };

    execute_stream(
        StreamConfig {
            transport,
            duration_ms,
            default_hz,
            rx: rx_specs,
            tx: tx_specs,
            probe,
            device,
            debug_interface,
            speed_khz,
            elf_path,
            rtt_address,
            rtt_search_ranges: find_option(args, "--rtt-search-range"),
            timestamp_hz,
            reset_target: !has_flag(args, "--no-reset"),
            ethercat_interface,
            ethercat_slave,
            esi_files,
            csv_path,
            hold_values: use_gui
                || has_flag(args, "--hold")
                || plan_json.get("holdValues").and_then(Value::as_bool) == Some(true),
            udp_target,
            listen_udp_port,
            profile,
            gui,
            force_dmr,
            shared_jlink,
        },
        progress,
    )
}
