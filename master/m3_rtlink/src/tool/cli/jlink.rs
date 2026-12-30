use super::{
    decode_hex, encode_hex, explicit_jlink_probe, find_option, has_flag, parse_u32,
    required_option, resolve_generic_jlink_spec, resolve_jlink_probe,
};
use crate::tool::{
    DebugInterface, ScalarType,
    jlink::{communication, ffi::Jlink, symbols, tuning},
    profile::DeviceProfile,
    session_share::{ActiveSessionInfo, SessionExtras, SessionIdentity, SessionShareHost},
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

pub(crate) fn session_connection_params(
    active: &ActiveSessionInfo,
    args: &[String],
) -> Result<(u32, String, DebugInterface, u32), String> {
    let probe = active.identity.probe.ok_or_else(|| {
        crate::tool::tr(
            "Active J-Link session has no probe serial",
            "当前 J-Link 会话缺少调试器序列号",
        )
        .to_owned()
    })?;
    let device = find_option(args, "--device")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| active.identity.device.clone());
    let interface = match find_option(args, "--interface") {
        Some(raw) if raw.eq_ignore_ascii_case("swd") || raw.eq_ignore_ascii_case("jtag") => {
            DebugInterface::parse(&raw)?
        }
        _ => active
            .extras
            .interface
            .as_deref()
            .and_then(|s| DebugInterface::parse(s).ok())
            .unwrap_or(DebugInterface::Swd),
    };
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => active.extras.speed_khz.unwrap_or(4_000),
    };
    Ok((probe, device, interface, speed_khz))
}

fn resolve_address_and_type(
    args: &[String],
    active_session: Option<&ActiveSessionInfo>,
) -> Result<(u32, Option<ScalarType>, bool, Option<String>), String> {
    let explicit_type = match find_option(args, "--type") {
        Some(raw) => Some(ScalarType::from_name(&raw).ok_or_else(|| {
            if crate::tool::is_zh() {
                format!(
                    "未知数据类型\"{raw}\". 可选: bool, u8, u16, u32, u64, i8, i16, i32, i64, f32, f64"
                )
            } else {
                format!(
                    "Unknown data type \"{raw}\". Expected: bool, u8, u16, u32, u64, i8, i16, i32, i64, f32, f64"
                )
            }
        })?),
        None => None,
    };
    let big_endian = has_flag(args, "--be") || has_flag(args, "--big-endian");
    if let Some(sym_name) = find_option(args, "--symbol") {
        let profile_arg = find_option(args, "--profile")
            .or_else(|| active_session.and_then(|s| s.extras.profile.clone()));
        let elf_opt = find_option(args, "--elf")
            .map(PathBuf::from)
            .or_else(|| {
                active_session
                    .and_then(|s| s.extras.elf.as_deref())
                    .map(PathBuf::from)
            })
            .or_else(|| {
                DeviceProfile::discover_optional(profile_arg.as_deref())
                    .ok()
                    .flatten()
                    .and_then(|p| p.resolved_elf(None))
            })
            .ok_or_else(|| {
                crate::tool::tr(
                    "Missing --elf <fw.elf> (pass --elf here or when running `rtlink connect`)",
                    "缺少 --elf <fw.elf> (请在当前命令或 `rtlink connect` 时提供)",
                )
                .to_owned()
            })?;
        let elf_display = elf_opt.display().to_string();
        let loaded = symbols::load(&elf_opt)?;
        let found = loaded
            .variables
            .iter()
            .find(|v| v.name == sym_name)
            .or_else(|| {
                loaded
                    .variables
                    .iter()
                    .find(|v| v.name.ends_with(&format!(".{sym_name}")))
            })
            .ok_or_else(|| {
                if crate::tool::is_zh() {
                    format!("在 {elf_display} 中未找到符号\"{sym_name}\"")
                } else {
                    format!("Symbol \"{sym_name}\" not found in {elf_display}")
                }
            })?;
        let le = if big_endian {
            false
        } else {
            found.little_endian
        };
        return Ok((
            found.address,
            Some(explicit_type.unwrap_or(found.scalar)),
            le,
            Some(found.name.clone()),
        ));
    }
    let address = parse_u32(&required_option(args, "--address")?, "--address")?;
    Ok((address, explicit_type, !big_endian, None))
}

pub(crate) fn parse_inline_payload(
    args: &[String],
    inferred_type: Option<ScalarType>,
    little_endian: bool,
) -> Result<Vec<u8>, String> {
    if let Some(input_file) = find_option(args, "--input") {
        let data = std::fs::read(&input_file).map_err(|e| {
            if crate::tool::is_zh() {
                format!("无法读取输入文件 {input_file}: {e}")
            } else {
                format!("Failed to read input file {input_file}: {e}")
            }
        })?;
        if data.is_empty() {
            return Err(crate::tool::tr("Input data file is empty", "输入数据文件为空").into());
        }
        return Ok(data);
    }
    if let Some(hex_str) = find_option(args, "--hex") {
        return decode_hex(&hex_str);
    }
    if let Some(val_str) = find_option(args, "--value") {
        let scalar = inferred_type.ok_or_else(|| {
            crate::tool::tr(
                "When using --value, specify data type via --type <u8|u16|u32|u64|i8|i16|i32|i64|f32|f64|bool> (or --elf + --symbol)",
                "使用 --value 时请通过 --type <u8|u16|u32|u64|i8|i16|i32|i64|f32|f64|bool> (或 --elf + --symbol) 指定数据类型",
            )
            .to_owned()
        })?;
        return scalar.encode(&val_str, little_endian);
    }
    Err(crate::tool::tr(
        "Provide write payload: --type <type> --value <val>, --hex <HEX>, or --input <file.bin>",
        "请提供写入数据: --type <类型> --value <数值>, --hex <十六进制字节> 或 --input <file.bin>",
    )
    .into())
}

pub fn run_daemon(args: &[String]) -> Result<(), String> {
    let status_file = find_option(args, "--status-file").map(PathBuf::from);
    let write_status = |val: &Value| {
        if let Some(path) = &status_file
            && let Ok(bytes) = serde_json::to_vec(val)
        {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            } else {
                let _ = std::fs::write(path, &bytes);
            }
        }
    };

    type ConnectSpec = (
        u32,
        String,
        DebugInterface,
        u32,
        Option<String>,
        Option<String>,
        Option<crate::tool::LiveAttach>,
    );
    let init_res: Result<ConnectSpec, String> = (|| {
        let profile_raw = find_option(args, "--profile");
        let profile = DeviceProfile::discover_optional(profile_raw.as_deref())?;
        let probe = required_option(args, "--probe").and_then(|s| parse_u32(&s, "--probe"))?;
        let device = required_option(args, "--device")?;
        let interface = match find_option(args, "--interface") {
            Some(raw) => DebugInterface::parse(&raw)?,
            None => DebugInterface::Swd,
        };
        let speed_khz = match find_option(args, "--speed-khz") {
            Some(raw) => parse_u32(&raw, "--speed-khz")?,
            None => 4_000,
        };
        let elf = find_option(args, "--elf");
        let live_attach = profile
            .as_ref()
            .and_then(|p| p.connection.live_attach.clone());
        Ok((
            probe,
            device,
            interface,
            speed_khz,
            elf,
            profile_raw,
            live_attach,
        ))
    })();

    let (probe, device, interface, speed_khz, elf, profile_path, live_attach) = match init_res {
        Ok(v) => v,
        Err(err) => {
            write_status(&json!({"ok": false, "error": err}));
            return Err(err);
        }
    };

    crate::tool::jlink::gate::acknowledge();
    let (opened, used_khz) = match tuning::open_device_with_attach_tuned(
        Some(probe),
        speed_khz,
        &device,
        interface,
        live_attach.clone(),
    ) {
        Ok(pair) => pair,
        Err(err) => {
            write_status(&json!({"ok": false, "error": err}));
            return Err(err);
        }
    };
    let actual_probe = opened.serial().unwrap_or(probe);
    let extras = SessionExtras {
        interface: Some(interface.name().to_ascii_lowercase()),
        slave: None,
        speed_khz: Some(used_khz),
        elf,
        profile: profile_path,
    };
    let host = match SessionShareHost::start_daemon(
        SessionIdentity::jlink(Some(actual_probe), used_khz, &device),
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
            "probe": actual_probe,
            "device": device,
            "interface": interface.name(),
            "speedKhz": used_khz,
            "pid": info.pid,
            "shmPath": info.shm_path,
            "elf": info.extras.elf,
            "profile": info.extras.profile,
        }
    }));

    let mut jlink_opt = Some(opened);
    while !host.disconnect_requested() {
        if let Some(mut lease) = host.take_lease_request() {
            host.begin_lease(lease.caller_pid());
            drop(jlink_opt.take());
            lease.acknowledge_and_wait_release();
            if host.disconnect_requested() {
                lease.notify_resumed();
                break;
            }
            let mut reopened_opt = None;
            for attempt in 0..5 {
                if attempt > 0 {
                    thread::sleep(Duration::from_millis(150));
                }
                if let Ok((reopened, _)) = tuning::open_device_with_attach_tuned(
                    Some(actual_probe),
                    used_khz,
                    &device,
                    interface,
                    live_attach.clone(),
                ) {
                    reopened_opt = Some(reopened);
                    break;
                }
            }
            match reopened_opt {
                Some(reopened) => {
                    jlink_opt = Some(reopened);
                    host.end_lease();
                    lease.notify_resumed();
                }
                None => {
                    lease.notify_resumed();
                    break;
                }
            }
            continue;
        }

        let mut release_for_flash = false;
        for (_, op) in host.take_external_writes() {
            if matches!(op, crate::tool::session_share::WriteOp::ReleaseForFlash) {
                release_for_flash = true;
            }
        }
        if release_for_flash {
            break;
        }

        if let Some(jl) = &jlink_opt {
            host.service_memory(
                |addr, len| {
                    let mut buf = vec![0u8; len];
                    jl.read(addr, &mut buf)?;
                    Ok(buf)
                },
                |addr, bytes| jl.write(addr, bytes),
            );
        }
        host.wait_for_activity(Duration::from_micros(500));
    }
    drop(jlink_opt);
    drop(host);
    Ok(())
}

fn run_connect(args: &[String]) -> Result<Value, String> {
    crate::tool::jlink::gate::check_connect()?;
    let explicit_prof = find_option(args, "--profile");
    let profile = DeviceProfile::discover_optional(explicit_prof.as_deref())?;
    let probe = resolve_jlink_probe(args)?;
    let (device, interface) = resolve_generic_jlink_spec(args)?;
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => profile
            .as_ref()
            .and_then(|p| p.connection.speed_khz)
            .unwrap_or(4_000),
    };
    let elf_resolved = match &profile {
        Some(p) => p.resolved_elf(find_option(args, "--elf").as_deref()),
        None => find_option(args, "--elf").map(PathBuf::from),
    };
    if let Some(elf_p) = &elf_resolved
        && !elf_p.is_file()
    {
        return Err(if crate::tool::is_zh() {
            format!("指定的 ELF 文件不存在: {}", elf_p.display())
        } else {
            format!("ELF file does not exist: {}", elf_p.display())
        });
    }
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

    if let Some(existing) = crate::tool::session_share::find_jlink_session(Some(probe))? {
        if existing.owner == "rtlink connect" {
            let _ = crate::tool::session_share::disconnect_session(&existing);
        } else {
            return Err(if crate::tool::is_zh() {
                format!(
                    "J-Link ({}) 当前已被 {} (PID {}) 占用",
                    existing.identity.source_label, existing.owner, existing.pid
                )
            } else {
                format!(
                    "J-Link ({}) is currently held by {} (PID {})",
                    existing.identity.source_label, existing.owner, existing.pid
                )
            });
        }
    }

    let status_dir = std::env::temp_dir()
        .join("rtlink")
        .join("connect_handshake");
    std::fs::create_dir_all(&status_dir).map_err(|e| e.to_string())?;
    let status_path = status_dir.join(format!("connect_{}_{}.json", std::process::id(), probe));
    let _ = std::fs::remove_file(&status_path);

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("__jlink-daemon")
        .arg("--status-file")
        .arg(&status_path)
        .arg("--probe")
        .arg(probe.to_string())
        .arg("--device")
        .arg(&device)
        .arg("--interface")
        .arg(interface.name().to_ascii_lowercase())
        .arg("--speed-khz")
        .arg(speed_khz.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(elf_p) = &elf_resolved {
        cmd.arg("--elf").arg(canonical_string(elf_p));
    }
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
            format!("启动 J-Link 驻留会话进程失败: {e}")
        } else {
            format!("Failed to spawn J-Link background session daemon: {e}")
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
                .unwrap_or("Failed to open J-Link connection")
                .to_owned();
            let _ = child.kill();
            return Err(err);
        }
        if let Ok(Some(exit_status)) = child.try_wait() {
            let _ = std::fs::remove_file(&status_path);
            return Err(if crate::tool::is_zh() {
                format!("J-Link 会话进程异常退出 ({exit_status})")
            } else {
                format!("J-Link session daemon exited unexpectedly ({exit_status})")
            });
        }
        thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = std::fs::remove_file(&status_path);
    Err(crate::tool::tr(
        "Timed out waiting for J-Link connection daemon to initialize",
        "等待 J-Link 连接初始化超时",
    )
    .into())
}

pub(crate) fn run_disconnect(args: &[String]) -> Result<Value, String> {
    let explicit_probe = explicit_jlink_probe(args)?;
    let explicit_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    let explicit_tr = find_option(args, "--transport").map(|s| s.to_ascii_lowercase());
    let disconnect_all = has_flag(args, "--all");
    let active_list: Vec<ActiveSessionInfo> = crate::tool::session_share::list_active_sessions()
        .into_iter()
        .filter(|s| match explicit_tr.as_deref() {
            Some("debugger") => s.identity.transport == "debugger",
            Some("ethernet") => s.identity.transport == "ethernet",
            _ => true,
        })
        .filter(|s| {
            explicit_probe.is_none_or(|p| s.identity.probe == Some(p))
                && explicit_nic.as_deref().is_none_or(|nic| {
                    crate::tool::session_share::extract_ethercat_interface(s).as_deref()
                        == Some(nic)
                })
        })
        .collect();

    if active_list.is_empty() {
        return Ok(json!({
            "status": "not_connected",
            "disconnectedCount": 0
        }));
    }
    if active_list.len() > 1
        && explicit_probe.is_none()
        && explicit_nic.is_none()
        && !disconnect_all
    {
        return Err(crate::tool::tr(
            "Multiple active sessions found; pass --probe <serial>, --interface <nic>, --transport <debugger|ethernet>, or --all",
            "存在多个已连接的会话, 请传入 --probe <序列号>, --interface <网卡名>, --transport <debugger|ethernet> 或 --all",
        )
        .into());
    }

    let mut disconnected = Vec::new();
    for sess in &active_list {
        crate::tool::session_share::disconnect_session(sess)?;
        disconnected.push(json!({
            "transport": sess.identity.transport,
            "probe": sess.identity.probe,
            "interface": crate::tool::session_share::extract_ethercat_interface(sess),
            "device": sess.identity.device,
            "pid": sess.pid
        }));
    }
    Ok(json!({
        "status": "disconnected",
        "disconnectedCount": disconnected.len(),
        "sessions": disconnected
    }))
}

pub(crate) fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("");
    match subcommand {
        "connect" => run_connect(&args[1..]),
        "disconnect" => run_disconnect(&args[1..]),
        "symbols" => {
            let elf_path = required_option(&args[1..], "--elf")?;
            let filter = find_option(&args[1..], "--filter").map(|text| text.to_ascii_lowercase());
            let limit = match find_option(&args[1..], "--limit") {
                Some(raw) => parse_u32(&raw, "--limit")? as usize,
                None => 200,
            };
            let loaded = symbols::load(Path::new(&elf_path))?;
            let rtt_cb = symbols::find_raw_symbol_address(
                Path::new(&elf_path),
                &["_SEGGER_RTT", "SEGGER_RTT"],
            );
            let mut matched = Vec::new();
            let mut total_matched = 0usize;
            for variable in &loaded.variables {
                if let Some(needle) = &filter
                    && !variable.name.to_ascii_lowercase().contains(needle)
                {
                    continue;
                }
                total_matched += 1;
                if matched.len() < limit {
                    matched.push(json!({
                        "name": variable.name,
                        "address": format!("0x{:08X}", variable.address),
                        "type": variable.scalar.label(),
                        "bytes": variable.scalar.size(),
                        "littleEndian": variable.little_endian
                    }));
                }
            }
            Ok(json!({
                "elf": elf_path,
                "sha256": loaded.sha256,
                "rttControlBlock": rtt_cb.map(|a| format!("0x{a:08X}")),
                "totalVariables": loaded.variables.len(),
                "omittedVariables": loaded.omitted,
                "matchedVariables": total_matched,
                "returned": matched.len(),
                "variables": matched
            }))
        }
        "mem-read" => {
            let rest = &args[1..];
            let explicit_probe = explicit_jlink_probe(rest)?;
            let active = crate::tool::session_share::require_jlink_session(explicit_probe)?;
            let (address, inferred_type, little_endian, resolved_symbol) =
                resolve_address_and_type(rest, Some(&active))?;
            let byte_count = match find_option(rest, "--bytes") {
                Some(raw) => parse_u32(&raw, "--bytes")?,
                None => inferred_type.map(|sc| sc.size() as u32).ok_or_else(|| {
                    crate::tool::tr(
                        "Missing --bytes <len> (or specify --type / --symbol to infer byte length)",
                        "缺少参数 --bytes <字节数> (或指定 --type / --symbol 自动推导长度)",
                    )
                    .to_owned()
                })?,
            };
            let data = crate::tool::session_share::read_memory_shared(
                &active, address, byte_count, progress,
            )?;
            if let Some(output_path) = find_option(rest, "--output") {
                if let Some(parent) = Path::new(&output_path).parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                std::fs::write(&output_path, &data).map_err(|error| error.to_string())?;
            }
            let preview_len = data.len().min(4096);
            let mut response = json!({
                "probe": active.identity.probe.unwrap_or(0),
                "device": active.identity.device,
                "interface": active.extras.interface.as_deref().unwrap_or("swd").to_ascii_uppercase(),
                "symbol": resolved_symbol,
                "address": format!("0x{:08X}", address),
                "bytes": data.len(),
                "truncatedPreview": data.len() > preview_len,
                "hex": encode_hex(&data[..preview_len])
            });
            if let Some(sc) = inferred_type {
                let elem_sz = sc.size();
                if data.len() == elem_sz {
                    response["type"] = json!(sc.label());
                    response["value"] = json!(sc.decode(&data, little_endian));
                } else if data.len() >= elem_sz && data.len().is_multiple_of(elem_sz) {
                    let vals: Vec<Option<f64>> = data[..preview_len - (preview_len % elem_sz)]
                        .chunks_exact(elem_sz)
                        .map(|chunk| sc.decode(chunk, little_endian))
                        .collect();
                    response["type"] = json!(sc.label());
                    response["values"] = json!(vals);
                }
            }
            if has_flag(rest, "--words") {
                let words: Vec<String> = data[..preview_len - (preview_len % 4)]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|chunk| {
                        format!(
                            "0x{:08X}",
                            u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                        )
                    })
                    .collect();
                response["wordsLe"] = json!(words);
            }
            if let Some(output_path) = find_option(rest, "--output") {
                response["output"] = json!(output_path);
            }
            Ok(response)
        }
        "mem-write" => {
            let rest = &args[1..];
            let explicit_probe = explicit_jlink_probe(rest)?;
            let active = crate::tool::session_share::require_jlink_session(explicit_probe)?;
            let (address, inferred_type, little_endian, resolved_symbol) =
                resolve_address_and_type(rest, Some(&active))?;
            let payload = parse_inline_payload(rest, inferred_type, little_endian)?;
            if payload.len() > 16 * 1024 * 1024 {
                return Err(crate::tool::tr(
                    "Single mem-write payload cannot exceed 16 MiB",
                    "单次 mem-write 写入长度不能超过 16 MiB",
                )
                .into());
            }
            address
                .checked_add((payload.len() - 1) as u32)
                .ok_or_else(|| {
                    crate::tool::tr(
                        "Write address range overflows 32-bit space",
                        "写入地址范围溢出 32 位地址空间",
                    )
                    .to_owned()
                })?;
            let mut offset = 0usize;
            while offset < payload.len() {
                let chunk = (payload.len() - offset).min(65_536);
                crate::tool::session_share::write_memory_shared(
                    &active,
                    "rtlink mem-write",
                    address + offset as u32,
                    &payload[offset..offset + chunk],
                )?;
                offset += chunk;
            }
            let verified = if has_flag(rest, "--verify") {
                let readback = crate::tool::session_share::read_memory_shared(
                    &active,
                    address,
                    payload.len() as u32,
                    progress,
                )?;
                if readback != payload {
                    return Err(if crate::tool::is_zh() {
                        format!(
                            "写入校验不一致 (目标地址 0x{address:08X} 可能位于只读区或被固件实时覆写; 若写入 Flash 请使用 `rtlink flash-write`)"
                        )
                    } else {
                        format!(
                            "Write verification mismatch at 0x{address:08X} (target may be read-only or overwritten by firmware; use `rtlink flash-write` for Flash)"
                        )
                    });
                }
                Some(true)
            } else {
                None
            };
            let preview_len = payload.len().min(256);
            Ok(json!({
                "status": "written",
                "probe": active.identity.probe.unwrap_or(0),
                "device": active.identity.device,
                "interface": active.extras.interface.as_deref().unwrap_or("swd").to_ascii_uppercase(),
                "symbol": resolved_symbol,
                "address": format!("0x{:08X}", address),
                "bytes": payload.len(),
                "verified": verified,
                "hex": encode_hex(&payload[..preview_len])
            }))
        }
        "reset" => {
            let rest = &args[1..];
            let active =
                crate::tool::session_share::require_jlink_session(explicit_jlink_probe(rest)?)?;
            let (probe, device, interface, speed_khz) = session_connection_params(&active, rest)?;
            let _lease =
                crate::tool::session_share::acquire_exclusive_lease(&active, "rtlink reset")?;
            crate::tool::jlink::gate::acknowledge();
            let mut jlink = Jlink::open_device(Some(probe), speed_khz, &device, interface)?;
            jlink.reset_and_run()?;
            drop(jlink);
            Ok(json!({
                "status": "reset_and_running",
                "probe": probe,
                "device": device,
                "interface": interface.name()
            }))
        }
        "rtt-channels" => {
            let rest = &args[1..];
            let active =
                crate::tool::session_share::require_jlink_session(explicit_jlink_probe(rest)?)?;
            let (probe, device, interface, speed_khz) = session_connection_params(&active, rest)?;
            let timeout_ms = match find_option(rest, "--timeout-ms") {
                Some(raw) => u64::from(parse_u32(&raw, "--timeout-ms")?),
                None => 2000,
            };
            let rtt_addr = match find_option(rest, "--rtt-addr") {
                Some(raw) => Some(parse_u32(&raw, "--rtt-addr")?),
                None => None,
            };
            let elf_opt = find_option(rest, "--elf")
                .or_else(|| active.extras.elf.clone())
                .map(PathBuf::from);
            let _lease = crate::tool::session_share::acquire_exclusive_lease(
                &active,
                "rtlink rtt-channels",
            )?;
            crate::tool::jlink::gate::acknowledge();
            communication::inspect_rtt_channels(
                probe,
                &device,
                interface,
                speed_khz,
                rtt_addr,
                find_option(rest, "--rtt-search-range").as_deref(),
                elf_opt.as_deref(),
                timeout_ms,
            )
        }
        _ => Err(if crate::tool::is_zh() {
            format!(
                "未知子命令\"{subcommand}\". 可选: connect, disconnect, symbols, mem-read, mem-write, reset, rtt-channels"
            )
        } else {
            format!(
                "Unknown subcommand \"{subcommand}\". Expected: connect, disconnect, symbols, mem-read, mem-write, reset, rtt-channels"
            )
        }),
    }
}

pub(crate) mod flash {
    use super::super::{
        collect_options, explicit_jlink_probe, find_option, has_flag, parse_u32, required_option,
    };
    use super::{parse_inline_payload, session_connection_params};
    use crate::tool::{
        ScalarType,
        flash::{
            FlashOptions, erase_with_progress, flash_with_progress, jlink_executable, read_image,
        },
        profile::{DeviceProfile, parse_hex_or_u32},
    };
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{ops::Range, path::PathBuf};

    fn sha256_hex(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    fn parse_range(spec: &str) -> Result<Range<u32>, String> {
        let (start_raw, end_raw) = spec
            .split_once(':')
            .or_else(|| spec.split_once(".."))
            .ok_or_else(|| {
                if crate::tool::is_zh() {
                    format!("保护区间\"{spec}\"格式无效, 应为 0xSTART:0xEND")
                } else {
                    format!("Invalid protected range \"{spec}\"; expected 0xSTART:0xEND")
                }
            })?;
        let start = parse_u32(start_raw, "protect start")?;
        let end = parse_u32(end_raw, "protect end")?;
        if end <= start {
            return Err(if crate::tool::is_zh() {
                format!("保护区间\"{spec}\"结束地址必须大于起始地址")
            } else {
                format!("Protected range \"{spec}\" end address must be greater than start")
            });
        }
        Ok(start..end)
    }

    fn inspect_file(args: &[String]) -> Result<Value, String> {
        let path_str = required_option(args, "--file")?;
        let path = PathBuf::from(&path_str);
        let address = match find_option(args, "--address") {
            Some(raw) => Some(parse_u32(&raw, "--address")?),
            None => None,
        };
        let image = read_image(&path, address)?;
        let total_bytes: usize = image
            .segments
            .iter()
            .map(|segment| segment.bytes.len())
            .sum();
        Ok(json!({
            "file": path.display().to_string(),
            "format": if image.binary { "bin" } else { "hex" },
            "fileSha256": sha256_hex(&image.bytes),
            "totalPayloadBytes": total_bytes,
            "segments": image.segments.iter().map(|segment| json!({
                "address": format!("0x{:08X}", segment.address),
                "endAddress": format!("0x{:08X}", segment.address as u64 + segment.bytes.len() as u64),
                "bytes": segment.bytes.len(),
                "sha256": sha256_hex(&segment.bytes)
            })).collect::<Vec<_>>()
        }))
    }

    fn backup_flash(
        args: &[String],
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let output_path = PathBuf::from(required_option(args, "--output")?);
        let active =
            crate::tool::session_share::require_jlink_session(explicit_jlink_probe(args)?)?;
        let prof_arg = find_option(args, "--profile").or_else(|| active.extras.profile.clone());
        let profile = DeviceProfile::discover_optional(prof_arg.as_deref())?;
        let (probe, device, interface, _) = session_connection_params(&active, args)?;
        let address = match find_option(args, "--address") {
            Some(raw) => parse_u32(&raw, "--address")?,
            None => profile
                .as_ref()
                .and_then(|p| p.connection.flash_address.as_deref())
                .map(|s| parse_hex_or_u32(s, "flashAddress"))
                .transpose()?
                .ok_or_else(|| {
                    crate::tool::tr(
                        "Specify Flash backup start address via --address <0xHEX>",
                        "请通过 --address <0xHEX> 指定 Flash 备份起始地址",
                    )
                    .to_owned()
                })?,
        };
        let total_bytes = match find_option(args, "--bytes") {
            Some(raw) => parse_u32(&raw, "--bytes")?,
            None => profile
                .as_ref()
                .and_then(|p| p.connection.flash_bytes.as_deref())
                .map(|s| parse_hex_or_u32(s, "flashBytes"))
                .transpose()?
                .ok_or_else(|| {
                    crate::tool::tr(
                        "Specify Flash backup length via --bytes <len>",
                        "请通过 --bytes <长度> 指定 Flash 备份字节数",
                    )
                    .to_owned()
                })?,
        };
        let data = crate::tool::session_share::read_memory_shared(
            &active,
            address,
            total_bytes,
            progress,
        )?;
        if let Some(parent) = output_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&output_path, &data).map_err(|error| error.to_string())?;
        Ok(json!({
            "status": "backed_up",
            "probe": probe,
            "device": device,
            "interface": interface.name(),
            "address": format!("0x{:08X}", address),
            "bytes": data.len(),
            "sha256": sha256_hex(&data),
            "output": output_path.display().to_string()
        }))
    }

    fn verify_flash(
        args: &[String],
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let firmware_path = PathBuf::from(required_option(args, "--file")?);
        let address = match find_option(args, "--address") {
            Some(raw) => Some(parse_u32(&raw, "--address")?),
            None => None,
        };
        let image = read_image(&firmware_path, address)?;
        let active =
            crate::tool::session_share::require_jlink_session(explicit_jlink_probe(args)?)?;
        let (probe, device, _, _) = session_connection_params(&active, args)?;
        let mut segment_reports = Vec::new();
        let mut all_matched = true;
        for segment in &image.segments {
            let actual = crate::tool::session_share::read_memory_shared(
                &active,
                segment.address,
                segment.bytes.len() as u32,
                progress,
            )?;
            let mismatch = segment
                .bytes
                .iter()
                .zip(actual.iter())
                .enumerate()
                .find(|(_, (expected_byte, actual_byte))| expected_byte != actual_byte);
            if let Some((offset, (expected_byte, actual_byte))) = mismatch {
                all_matched = false;
                segment_reports.push(json!({
                    "address": format!("0x{:08X}", segment.address),
                    "bytes": segment.bytes.len(),
                    "matched": false,
                    "firstMismatchAddress": format!("0x{:08X}", segment.address + offset as u32),
                    "expectedByte": format!("0x{:02X}", expected_byte),
                    "actualByte": format!("0x{:02X}", actual_byte)
                }));
            } else {
                segment_reports.push(json!({
                    "address": format!("0x{:08X}", segment.address),
                    "bytes": segment.bytes.len(),
                    "matched": true,
                    "sha256": sha256_hex(&actual)
                }));
            }
        }
        if !all_matched {
            return Err(serde_json::to_string(&json!({
                "verified": false,
                "probe": probe,
                "device": device,
                "segments": segment_reports
            }))
            .map_err(|error| error.to_string())?);
        }
        Ok(json!({
            "status": "verified",
            "verified": true,
            "probe": probe,
            "device": device,
            "segments": segment_reports
        }))
    }

    fn write_flash(
        args: &[String],
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let active =
            crate::tool::session_share::require_jlink_session(explicit_jlink_probe(args)?)?;
        let prof_arg = find_option(args, "--profile").or_else(|| active.extras.profile.clone());
        let profile = DeviceProfile::discover_optional(prof_arg.as_deref())?;
        let (probe, device, interface, speed_khz) = session_connection_params(&active, args)?;

        let mut temp_patch_path: Option<PathBuf> = None;
        let firmware_path = if let Some(file) = find_option(args, "--file") {
            PathBuf::from(file)
        } else if find_option(args, "--hex").is_some() || find_option(args, "--value").is_some() {
            if find_option(args, "--address").is_none() {
                return Err(crate::tool::tr(
                    "Direct hex/value Flash write requires --address <0xHEX>",
                    "直接写入十六进制或数值到 Flash 时必须指定 --address <0xHEX>",
                )
                .into());
            }
            let inferred_type = match find_option(args, "--type") {
                Some(raw) => Some(ScalarType::from_name(&raw).ok_or_else(|| {
                    if crate::tool::is_zh() {
                        format!("未知数据类型\"{raw}\"")
                    } else {
                        format!("Unknown data type \"{raw}\"")
                    }
                })?),
                None => None,
            };
            let little_endian = !(has_flag(args, "--be") || has_flag(args, "--big-endian"));
            let bytes = parse_inline_payload(args, inferred_type, little_endian)?;
            let dir = std::env::temp_dir().join("rtlink").join("flash_patch");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let patch = dir.join(format!("patch_{}.bin", std::process::id()));
            std::fs::write(&patch, &bytes).map_err(|e| e.to_string())?;
            temp_patch_path = Some(patch.clone());
            patch
        } else {
            return Err(crate::tool::tr(
                "Specify Flash content via --file <fw.hex|fw.bin> or --address <0xHEX> (--hex / --type --value)",
                "请通过 --file <fw.hex|fw.bin> 或 --address <0xHEX> (--hex / --type --value) 指定要写入 Flash 的内容",
            )
            .into());
        };

        let address = match find_option(args, "--address") {
            Some(raw) => Some(parse_u32(&raw, "--address")?),
            None => profile
                .as_ref()
                .and_then(|p| p.connection.flash_address.as_deref())
                .map(|s| parse_hex_or_u32(s, "flashAddress"))
                .transpose()?,
        };
        let mut protected_ranges = match &profile {
            Some(p) => p.protected_ranges()?,
            None => Vec::new(),
        };
        for spec in collect_options(args, "--protect") {
            protected_ranges.push(parse_range(&spec)?);
        }

        let image = read_image(&firmware_path, address)?;
        let backup_summary = if let Some(backup_file) = find_option(args, "--backup") {
            let min_seg = image
                .segments
                .iter()
                .map(|s| s.address)
                .min()
                .ok_or_else(|| {
                    crate::tool::tr("Firmware image is empty", "固件镜像为空").to_owned()
                })?;
            let max_seg_end = image
                .segments
                .iter()
                .map(|s| s.address.saturating_add(s.bytes.len() as u32))
                .max()
                .unwrap_or(min_seg);
            let backup_address = match find_option(args, "--backup-address") {
                Some(raw) => parse_u32(&raw, "--backup-address")?,
                None => min_seg,
            };
            let backup_bytes = match find_option(args, "--backup-bytes") {
                Some(raw) => parse_u32(&raw, "--backup-bytes")?,
                None => max_seg_end.saturating_sub(backup_address).max(1),
            };
            let bytes = crate::tool::session_share::read_memory_shared(
                &active,
                backup_address,
                backup_bytes,
                progress,
            )?;
            let backup_path = PathBuf::from(&backup_file);
            if let Some(parent) = backup_path.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(&backup_path, &bytes).map_err(|error| error.to_string())?;
            Some(json!({
                "path": backup_path.display().to_string(),
                "address": format!("0x{:08X}", backup_address),
                "bytes": bytes.len(),
                "sha256": sha256_hex(&bytes)
            }))
        } else {
            None
        };

        let _lease = if active.owner == "rtlink connect" {
            Some(crate::tool::session_share::acquire_exclusive_lease(
                &active,
                "rtlink flash-write",
            )?)
        } else {
            crate::tool::session_share::request_release_for_flash(&active, "rtlink flash-write")?;
            None
        };
        crate::tool::jlink::gate::acknowledge();

        let options = FlashOptions {
            probe: Some(probe),
            speed_khz,
            device: device.clone(),
            transport: Some(interface),
            address,
            protected_regions: protected_ranges.clone(),
            erase_regions: Vec::new(),
        };
        fn silent(_: &str) {}
        let callback: &(dyn Fn(&str) + Send + Sync) = progress.unwrap_or(&silent);
        let log_path = flash_with_progress(&firmware_path, options, callback)?;
        if let Some(patch) = temp_patch_path {
            let _ = std::fs::remove_file(patch);
        }
        Ok(json!({
            "status": "flashed",
            "probe": probe,
            "device": device,
            "speedKhz": speed_khz,
            "file": firmware_path.display().to_string(),
            "jlinkExecutable": jlink_executable().map(|path| path.display().to_string()),
            "log": log_path.display().to_string(),
            "backup": backup_summary,
            "protectedRegions": protected_ranges.iter().map(|range| json!({
                "start": format!("0x{:08X}", range.start),
                "end": format!("0x{:08X}", range.end)
            })).collect::<Vec<_>>(),
            "segments": image.segments.iter().map(|segment| json!({
                "address": format!("0x{:08X}", segment.address),
                "bytes": segment.bytes.len(),
                "sha256": sha256_hex(&segment.bytes)
            })).collect::<Vec<_>>()
        }))
    }

    pub(crate) fn run(
        args: &[String],
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let subcommand = args.first().map(String::as_str).unwrap_or("write");
        if subcommand.starts_with('-') {
            return write_flash(args, progress);
        }
        match subcommand {
            "inspect" | "image-info" => inspect_file(&args[1..]),
            "write" | "program" => write_flash(&args[1..], progress),
            "erase" => erase_flash(&args[1..], progress),
            "backup" | "dump" => backup_flash(&args[1..], progress),
            "verify" => verify_flash(&args[1..], progress),
            _ => Err(if crate::tool::is_zh() {
                format!(
                    "未知 flash 子命令\"{subcommand}\". 可选: inspect, write, erase, backup, verify"
                )
            } else {
                format!(
                    "Unknown flash subcommand \"{subcommand}\". Expected: inspect, write, erase, backup, verify"
                )
            }),
        }
    }

    fn erase_flash(
        args: &[String],
        progress: Option<&(dyn Fn(&str) + Send + Sync)>,
    ) -> Result<Value, String> {
        let full_chip = has_flag(args, "--chip");
        let range = if full_chip {
            None
        } else {
            let start = parse_u32(
                &required_option(args, "--address").map_err(|_| {
                    crate::tool::tr(
                        "Specify erase range via --address <0xSTART> --bytes <len>, or pass --chip for full chip erase",
                        "请通过 --address <0xSTART> --bytes <长度> 指定擦除区间, 或显式使用 --chip 全片擦除",
                    )
                    .to_owned()
                })?,
                "--address",
            )?;
            let len = parse_u32(&required_option(args, "--bytes")?, "--bytes")?;
            if len == 0 {
                return Err(
                    crate::tool::tr("--bytes must be greater than 0", "--bytes 须大于 0").into(),
                );
            }
            let end = start.checked_add(len - 1).ok_or_else(|| {
                crate::tool::tr(
                    "Erase end address overflows 32-bit space",
                    "擦除结束地址溢出 32 位地址空间",
                )
                .to_owned()
            })?;
            Some((start, end))
        };
        let active =
            crate::tool::session_share::require_jlink_session(explicit_jlink_probe(args)?)?;
        let (probe, device, interface, speed_khz) = session_connection_params(&active, args)?;
        let mut protected_regions = Vec::new();
        for spec in collect_options(args, "--protect") {
            protected_regions.push(parse_range(&spec)?);
        }
        let _lease = if active.owner == "rtlink connect" {
            Some(crate::tool::session_share::acquire_exclusive_lease(
                &active,
                "rtlink flash-erase",
            )?)
        } else {
            crate::tool::session_share::request_release_for_flash(&active, "rtlink flash-erase")?;
            None
        };
        crate::tool::jlink::gate::acknowledge();

        let options = FlashOptions {
            probe: Some(probe),
            speed_khz,
            device: device.clone(),
            transport: Some(interface),
            address: range.map(|(s, _)| s),
            protected_regions,
            erase_regions: Vec::new(),
        };
        fn silent(_: &str) {}
        let callback: &(dyn Fn(&str) + Send + Sync) = progress.unwrap_or(&silent);
        let log = erase_with_progress(options, range, callback)?;
        Ok(json!({
            "status": "erased",
            "probe": probe,
            "device": device,
            "interface": interface.name(),
            "scope": match range {
                Some((s, e)) => format!("0x{s:08X}..=0x{e:08X}"),
                None => "full_chip".into()
            },
            "log": log.display().to_string()
        }))
    }
}
