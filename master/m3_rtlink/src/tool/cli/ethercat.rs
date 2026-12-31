use super::{
    decode_hex, describe_slave, encode_hex, find_option, has_flag, load_esi_catalog, parse_f64,
    parse_u8, parse_u16, parse_u32, required_option,
};
use crate::tool::{
    ethercat::{self, Master, foe},
    profile::DeviceProfile,
    session_share::{
        ExclusiveLeaseGuard, SessionExtras, SessionIdentity, SessionShareHost,
        acquire_exclusive_lease, disconnect_session, ensure_exclusive_access,
        extract_ethercat_interface, extract_ethercat_slave, find_ethercat_session_any,
        read_sdo_shared, write_sdo_shared,
    },
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn canonical_string(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

fn acquire_bus_lease_if_daemon(
    interface: &str,
    caller: &str,
) -> Result<Option<ExclusiveLeaseGuard>, String> {
    if let Some(active) = find_ethercat_session_any(Some(interface))? {
        if active.owner == "rtlink connect" {
            return acquire_exclusive_lease(&active, caller).map(Some);
        }
        ensure_exclusive_access(&SessionIdentity::ethercat(interface, 1, 0))?;
    }
    Ok(None)
}

pub(crate) fn resolve_ethercat_target(
    args: &[String],
    profile: Option<&DeviceProfile>,
) -> Result<(String, u16), String> {
    let explicit_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    let active_opt = find_ethercat_session_any(explicit_nic.as_deref())?;
    let nic = explicit_nic
        .or_else(|| active_opt.as_ref().and_then(extract_ethercat_interface))
        .or_else(|| profile.and_then(|p| p.connection.ethercat_interface.clone()))
        .ok_or_else(|| {
            crate::tool::tr(
                "EtherCAT adapter required: pass --interface <nic> or run `rtlink connect --transport ethernet --interface <nic>` first",
                "需要指定 EtherCAT 网卡: 请传入 --interface <网卡名> 或先执行 `rtlink connect --transport ethernet --interface <网卡名>`",
            )
            .to_owned()
        })?;
    let slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => active_opt
            .as_ref()
            .and_then(extract_ethercat_slave)
            .or_else(|| profile.and_then(|p| p.connection.slave))
            .unwrap_or(1),
    };
    Ok((nic, slave))
}

pub(crate) fn run_ethercat_daemon(args: &[String]) -> Result<(), String> {
    let status_file = find_option(args, "--status-file").map(PathBuf::from);
    let write_status = |payload: &Value| {
        if let Some(path) = &status_file
            && let Ok(bytes) = serde_json::to_vec_pretty(payload)
        {
            let _ = std::fs::write(path, bytes);
        }
    };

    let init_res: Result<(String, u16, Option<String>), String> = (|| {
        let interface = required_option(args, "--interface")?;
        let slave = match find_option(args, "--slave") {
            Some(raw) => parse_u16(&raw, "--slave")?,
            None => 1,
        };
        let profile_path = find_option(args, "--profile");
        Ok((interface, slave, profile_path))
    })();

    let (interface, slave, profile_path) = match init_res {
        Ok(v) => v,
        Err(err) => {
            write_status(&json!({"ok": false, "error": err}));
            return Err(err);
        }
    };

    let opened = match Master::open(&interface) {
        Ok(m) => m,
        Err(err) => {
            write_status(&json!({"ok": false, "error": err}));
            return Err(err);
        }
    };
    let slave_count = opened.slaves.len();
    let slave_name = opened
        .slaves
        .iter()
        .find(|s| s.position == slave)
        .map(|s| s.name.clone());

    let extras = SessionExtras {
        interface: Some(interface.clone()),
        slave: Some(slave),
        speed_khz: None,
        elf: None,
        profile: profile_path,
    };
    let host = match SessionShareHost::start_daemon(
        SessionIdentity::ethercat(&interface, slave, 0),
        "rtlink connect",
        extras,
    ) {
        Ok(h) => h,
        Err(err) => {
            write_status(&json!({"ok": false, "error": err}));
            return Err(err);
        }
    };

    let info = host.info();
    write_status(&json!({
        "ok": true,
        "session": {
            "status": "connected",
            "transport": "ethernet",
            "protocol": "ethercat",
            "interface": interface,
            "slave": slave,
            "slaveName": slave_name,
            "slaveCount": slave_count,
            "pid": info.pid,
            "shmPath": info.shm_path,
            "profile": info.extras.profile,
        }
    }));

    let mut master_opt = Some(opened);
    while !host.disconnect_requested() {
        if let Some(mut lease) = host.take_lease_request() {
            host.begin_lease(lease.caller_pid());
            drop(master_opt.take());
            lease.acknowledge_and_wait_release();
            if host.disconnect_requested() {
                lease.notify_resumed();
                break;
            }
            match Master::open(&interface) {
                Ok(reopened) => {
                    master_opt = Some(reopened);
                    host.end_lease();
                    lease.notify_resumed();
                }
                Err(_) => {
                    lease.notify_resumed();
                    break;
                }
            }
            continue;
        }

        if let Some(master) = master_opt.as_mut() {
            host.service_ethercat_master(master);
        }
        thread::sleep(Duration::from_millis(2));
    }
    drop(master_opt);
    drop(host);
    Ok(())
}

pub(crate) fn run_connect(args: &[String]) -> Result<Value, String> {
    let explicit_prof = find_option(args, "--profile");
    let profile = DeviceProfile::discover_optional(explicit_prof.as_deref())?;
    let interface = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"))
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|p| p.connection.ethercat_interface.clone())
        })
        .ok_or_else(|| {
            crate::tool::tr(
                "EtherCAT connect requires --interface <nic> (or connection.ethercatInterface in --profile)",
                "EtherCAT 连接需要指定 --interface <网卡名> (或在 --profile 中配置 connection.ethercatInterface)",
            )
            .to_owned()
        })?;
    let slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => profile
            .as_ref()
            .and_then(|p| p.connection.slave)
            .unwrap_or(1),
    };
    let profile_path = if let Some(p) = explicit_prof {
        Some(canonical_string(Path::new(&p)))
    } else if let Ok(env_p) = std::env::var("RTLINK_PROFILE")
        && !env_p.trim().is_empty()
    {
        Some(canonical_string(Path::new(env_p.trim())))
    } else if Path::new("rtlink.profile.json").is_file() {
        Some(canonical_string(Path::new("rtlink.profile.json")))
    } else {
        None
    };

    if let Some(existing) = find_ethercat_session_any(Some(&interface))? {
        if existing.owner == "rtlink connect" {
            let _ = disconnect_session(&existing);
        } else {
            return Err(if crate::tool::is_zh() {
                format!(
                    "EtherCAT ({}) 当前已被 {} (PID {}) 占用",
                    existing.identity.source_label, existing.owner, existing.pid
                )
            } else {
                format!(
                    "EtherCAT ({}) is currently held by {} (PID {})",
                    existing.identity.source_label, existing.owner, existing.pid
                )
            });
        }
    }

    let status_dir = std::env::temp_dir()
        .join("rtlink")
        .join("connect_handshake");
    std::fs::create_dir_all(&status_dir).map_err(|e| e.to_string())?;
    let status_path = status_dir.join(format!(
        "connect_ecat_{}_{}.json",
        std::process::id(),
        slave
    ));
    let _ = std::fs::remove_file(&status_path);

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("__ethercat-daemon")
        .arg("--status-file")
        .arg(&status_path)
        .arg("--interface")
        .arg(&interface)
        .arg("--slave")
        .arg(slave.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(prof_p) = &profile_path {
        cmd.arg("--profile").arg(prof_p);
    }
    if crate::tool::is_zh() {
        cmd.arg("--lang").arg("zh");
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| {
        if crate::tool::is_zh() {
            format!("启动 EtherCAT 驻留会话进程失败: {e}")
        } else {
            format!("Failed to spawn EtherCAT background session daemon: {e}")
        }
    })?;

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if status_path.is_file()
            && let Ok(bytes) = std::fs::read(&status_path)
            && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
        {
            let _ = std::fs::remove_file(&status_path);
            if doc["ok"] == Value::Bool(true) {
                return Ok(doc["session"].clone());
            }
            let err = doc["error"]
                .as_str()
                .unwrap_or("Failed to open EtherCAT connection")
                .to_owned();
            let _ = child.kill();
            return Err(err);
        }
        if let Ok(Some(exit_status)) = child.try_wait() {
            let _ = std::fs::remove_file(&status_path);
            return Err(if crate::tool::is_zh() {
                format!("EtherCAT 会话进程异常退出 ({exit_status})")
            } else {
                format!("EtherCAT session daemon exited unexpectedly ({exit_status})")
            });
        }
        thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = std::fs::remove_file(&status_path);
    Err(crate::tool::tr(
        "Timed out waiting for EtherCAT connection daemon to initialize",
        "等待 EtherCAT 连接初始化超时",
    )
    .into())
}

fn read_sdo_utf8(master: &mut Master, slave: u16, index: u16, subindex: u8) -> Option<String> {
    let bytes = master.sdo_read(slave, index, subindex).ok()?;
    let trimmed = bytes.split(|b| *b == 0).next().unwrap_or(&bytes);
    let text = String::from_utf8_lossy(trimmed).trim().to_owned();
    (!text.is_empty()).then_some(text)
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

fn serialize_slave(
    slave: &ethercat::Slave,
    version: Option<&str>,
    esi_match: Option<&str>,
) -> Value {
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
    let _lease = acquire_bus_lease_if_daemon(interface, "rtlink discover")?;
    let mut master = Master::open(interface)?;
    let slaves = master.slaves.clone();
    let mut list = Vec::with_capacity(slaves.len());
    for slave in &slaves {
        let version = if slave.coe() {
            read_sdo_utf8(&mut master, slave.position, 0x100A, 0)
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
            let value: i8 = value_str.trim().parse().map_err(|_| {
                if crate::tool::is_zh() {
                    format!("无效的 i8 数值\"{value_str}\"")
                } else {
                    format!("Invalid i8 value \"{value_str}\"")
                }
            })?;
            Ok(vec![value as u8])
        }
        "u16" => Ok(parse_u16(value_str, "--value")?.to_le_bytes().to_vec()),
        "i16" => {
            let value: i16 = value_str.trim().parse().map_err(|_| {
                if crate::tool::is_zh() {
                    format!("无效的 i16 数值\"{value_str}\"")
                } else {
                    format!("Invalid i16 value \"{value_str}\"")
                }
            })?;
            Ok(value.to_le_bytes().to_vec())
        }
        "u32" => Ok(parse_u32(value_str, "--value")?.to_le_bytes().to_vec()),
        "i32" => {
            let value: i32 = value_str.trim().parse().map_err(|_| {
                if crate::tool::is_zh() {
                    format!("无效的 i32 数值\"{value_str}\"")
                } else {
                    format!("Invalid i32 value \"{value_str}\"")
                }
            })?;
            Ok(value.to_le_bytes().to_vec())
        }
        "f32" => {
            let value = parse_f64(value_str, "--value")? as f32;
            Ok(value.to_le_bytes().to_vec())
        }
        "string" | "utf8" => Ok(value_str.as_bytes().to_vec()),
        "hex" | "bytes" => decode_hex(value_str),
        _ => Err(if crate::tool::is_zh() {
            format!(
                "未知 SDO 数据类型\"{kind}\". 可选: u8, i8, u16, i16, u32, i32, f32, string, hex"
            )
        } else {
            format!(
                "Unknown SDO data type \"{kind}\". Expected: u8, i8, u16, i16, u32, i32, f32, string, hex"
            )
        }),
    }
}

pub(crate) fn read_raw_coe_sdo(
    interface: &str,
    slave: u16,
    index: u16,
    sub: u8,
    kind: Option<&str>,
) -> Result<Value, String> {
    let bytes = if let Some(active) = find_ethercat_session_any(Some(interface))?
        && active.allow_shared_reads
    {
        read_sdo_shared(&active, slave, index, sub)?
    } else {
        ensure_exclusive_access(&SessionIdentity::ethercat(interface, slave, 0))?;
        let mut master = Master::open(interface)?;
        master.sdo_read(slave, index, sub)?
    };
    Ok(json!({
        "interface": interface,
        "slave": slave,
        "index": format!("0x{:04X}", index),
        "subindex": format!("0x{:02X}", sub),
        "bytes": bytes.len(),
        "hex": encode_hex(&bytes),
        "value": decode_sdo_value(&bytes, kind)
    }))
}

pub(crate) fn write_raw_coe_sdo(
    interface: &str,
    slave: u16,
    index: u16,
    sub: u8,
    kind: &str,
    value_str: &str,
) -> Result<Value, String> {
    let payload = encode_sdo_value(kind, value_str)?;
    if let Some(active) = find_ethercat_session_any(Some(interface))?
        && active.allow_shared_reads
    {
        write_sdo_shared(&active, "rtlink sdo write", slave, index, sub, &payload)?;
    } else {
        ensure_exclusive_access(&SessionIdentity::ethercat(interface, slave, 0))?;
        let mut master = Master::open(interface)?;
        master.sdo_write(slave, index, sub, &payload)?;
    }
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

pub(crate) fn inspect_bus_pdo(
    interface: &str,
    slave_pos: u16,
    args: &[String],
) -> Result<Value, String> {
    let catalog = load_esi_catalog(args)?;
    let _lease = acquire_bus_lease_if_daemon(interface, "rtlink pdo map")?;
    let mut master = Master::open(interface)?;
    let slave = master
        .slaves
        .iter()
        .find(|candidate| candidate.position == slave_pos)
        .cloned()
        .ok_or_else(|| {
            if crate::tool::is_zh() {
                format!("未找到从站 {slave_pos}")
            } else {
                format!("Slave {slave_pos} not found on bus")
            }
        })?;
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

pub(crate) fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("");
    let rest = if args.is_empty() { args } else { &args[1..] };
    match subcommand {
        "alias" => {
            let (interface, slave_pos) = resolve_ethercat_target(rest, None)?;
            let new_alias = match find_option(rest, "--set") {
                Some(raw) => Some(parse_u16(&raw, "--set")?),
                None => None,
            };
            let _lease = acquire_bus_lease_if_daemon(&interface, "rtlink alias")?;
            let mut master = Master::open(&interface)?;
            let expected = master
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_pos)
                .cloned()
                .ok_or_else(|| {
                    if crate::tool::is_zh() {
                        format!("未找到从站 {slave_pos}")
                    } else {
                        format!("Slave {slave_pos} not found on bus")
                    }
                })?;
            let result = master.station_alias(&expected, new_alias)?;
            Ok(json!({
                "interface": interface,
                "position": result.position,
                "activeAlias": result.active,
                "storedAlias": result.stored,
                "rebootRequired": result.active != result.stored
            }))
        }
        "foe-ota" => {
            let (interface, slave_pos) = resolve_ethercat_target(rest, None)?;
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
            let _lease = acquire_bus_lease_if_daemon(&interface, "rtlink foe-ota")?;
            let mut master = Master::open(&interface)?;
            let target_slave = master
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_pos)
                .cloned()
                .ok_or_else(|| {
                    if crate::tool::is_zh() {
                        format!("未找到从站 {slave_pos}")
                    } else {
                        format!("Slave {slave_pos} not found on bus")
                    }
                })?;
            if !target_slave.foe() {
                return Err(if crate::tool::is_zh() {
                    format!("从站 {slave_pos} 未开启 FoE 固件升级支持")
                } else {
                    format!("Slave {slave_pos} does not advertise FoE firmware upgrade support")
                });
            }
            let unreadable = crate::tool::tr("unreadable", "不可读取");
            let version_before = if target_slave.coe() {
                read_sdo_utf8(&mut master, slave_pos, 0x100A, 0)
                    .unwrap_or_else(|| unreadable.into())
            } else {
                unreadable.into()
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
                read_sdo_utf8(&mut master, slave_pos, 0x100A, 0)
                    .unwrap_or_else(|| unreadable.into())
            } else {
                unreadable.into()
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
                "versionBefore": version_before,
                "versionAfter": version_after
            }))
        }
        _ => Err(if crate::tool::is_zh() {
            format!("未知子命令\"{subcommand}\". 可选: alias, foe-ota")
        } else {
            format!("Unknown subcommand \"{subcommand}\". Expected: alias, foe-ota")
        }),
    }
}
