mod acoustic;
pub(super) mod band;
mod gravity;
pub(in crate::daemon) mod sound;
mod sysid;

use super::*;

pub(in crate::daemon) fn parse_profile_description(
    params: &Value,
) -> Result<(DeviceProfile, Option<PathBuf>, bool), String> {
    let background = params["background"].as_bool() == Some(true);
    let path_opt = params["path"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let prof = if let Some(ref path) = path_opt {
        DeviceProfile::load_from_path(path)?
    } else {
        let inline_val = params
            .get("profile")
            .cloned()
            .unwrap_or_else(|| params.clone());
        serde_json::from_value::<DeviceProfile>(inline_val)
            .map_err(|e| format!("解析设备描述配置失败: {e}"))?
    };
    if let Some(ver) = prof.schema_version
        && ver != 1
    {
        return Err(format!("不支持的设备描述版本: {ver}"));
    }
    Ok((prof, path_opt, background))
}

pub(in crate::daemon) fn finish_load_description(
    state: &mut RtlinkDaemonState,
    prof: DeviceProfile,
    path_opt: Option<PathBuf>,
    background: bool,
    preloaded_elf: Option<PreloadedElfSymbols>,
) -> Value {
    if !background || !state.should_skip_background_profile(&prof, path_opt.as_deref()) {
        state.apply_profile_with_symbols(prof, path_opt, preloaded_elf);
    }
    state.build_full_state()
}

pub(in crate::daemon) fn apply_discovered_hardware(
    state: &mut RtlinkDaemonState,
    kind: &str,
    probes: Option<Vec<u32>>,
    adapters: Option<Vec<Value>>,
    serials: Option<Vec<crate::serial::SerialPortInfo>>,
    canfds: Option<Vec<crate::canfd::CanFdAdapterInfo>>,
) -> Result<Value, String> {
    let count = match kind {
        "adapters" => {
            state.network_adapters = adapters.unwrap_or_else(HardwareOptions::network_list);
            let count = state.network_adapters.len();
            if !state
                .network_adapters
                .iter()
                .any(|nic| nic["value"] == state.ethercat_nic)
            {
                state.ethercat_nic.clear();
                state.auto_select_ethercat_nic();
            }
            state.push_log(
                "info",
                LogSource::Connect,
                format!("已刷新有线网卡列表 (检测到 {count} 张网卡)"),
            );
            count
        }
        "slaves" => {
            if state.ethercat_nic.trim().is_empty() {
                if state.network_adapters.is_empty() {
                    state.network_adapters = HardwareOptions::network_list();
                }
                state.auto_select_ethercat_nic();
            }
            if state.ethercat_nic.trim().is_empty() {
                return Err("请先选择有线网卡接口, 再扫描从站".into());
            }
            if state.connected && state.ethercat_pdo_active {
                state.scanned_slaves.len()
            } else {
                state.scan_ethercat_slaves()?
            }
        }
        "serial" => {
            let count = match serials {
                Some(list) => state.apply_serial_ports(list),
                None => state.refresh_serial_ports(),
            };
            state.push_log(
                "info",
                LogSource::Connect,
                format!("已刷新串口列表 (检测到 {count} 个端口)"),
            );
            count
        }
        "canfd" => {
            let count = if state.has_active_canfd_session() {
                if state.canfd_adapters.is_empty() {
                    state.refresh_canfd_adapters()
                } else {
                    state.canfd_adapters.len()
                }
            } else if let Some(list) = canfds {
                state.apply_canfd_adapters(list)
            } else {
                state.refresh_canfd_adapters()
            };
            state.push_log(
                "info",
                LogSource::Connect,
                format!("已刷新 CAN-FD 适配器列表 (检测到 {count} 个通道)"),
            );
            count
        }
        "canfd_nodes" => {
            if state.connected && state.transport == "canfd" {
                state.canfd_scan_requested = true;
                state.canfd_nodes.len()
            } else if state.has_active_canfd_session() {
                return Err("CAN-FD 通道正在被多电机合奏会话占用, 请先断开合奏队列再扫描".into());
            } else {
                state.scan_canfd_bus_disconnected()?
            }
        }
        "probes" => {
            let serials_list = probes.unwrap_or_else(list_probes);
            state.probe_serials.clone_from(&serials_list);
            let count = serials_list.len();
            if (state.jlink_probe.is_empty()
                || state.jlink_probe == "auto"
                || !serials_list
                    .iter()
                    .any(|s| s.to_string() == state.jlink_probe))
                && let Some(first) = serials_list.first()
            {
                state.jlink_probe = first.to_string();
            }
            state.push_log(
                "info",
                LogSource::Connect,
                format!("已刷新调试器列表 (检测到 {count} 台 J-Link)"),
            );
            count
        }
        "all" => {
            let serials_list = probes.unwrap_or_else(list_probes);
            state.probe_serials.clone_from(&serials_list);
            if (state.jlink_probe.is_empty()
                || state.jlink_probe == "auto"
                || !serials_list
                    .iter()
                    .any(|s| s.to_string() == state.jlink_probe))
                && let Some(first) = serials_list.first()
            {
                state.jlink_probe = first.to_string();
            }
            state.network_adapters = adapters.unwrap_or_else(HardwareOptions::network_list);
            state.auto_select_ethercat_nic();
            let canfd_n = if state.has_active_canfd_session() {
                if state.canfd_adapters.is_empty() {
                    state.refresh_canfd_adapters()
                } else {
                    state.canfd_adapters.len()
                }
            } else if let Some(list) = canfds {
                state.apply_canfd_adapters(list)
            } else {
                state.refresh_canfd_adapters()
            };
            let serial_n = match serials {
                Some(list) => state.apply_serial_ports(list),
                None => state.refresh_serial_ports(),
            };
            serials_list.len() + state.network_adapters.len() + canfd_n + serial_n
        }
        other => return Err(format!("不支持的设备发现类型: {other}")),
    };
    state.revision += 1;
    Ok(json!({
        "kind": kind,
        "count": count,
        "state": state.build_full_state()
    }))
}

pub(super) fn check_assistant_context(
    state: &RtlinkDaemonState,
    method: &str,
    p: &Value,
) -> Result<(), String> {
    let Some(connected) = p.get("expectedConnected") else {
        return Ok(());
    };
    if connected.as_bool() != Some(state.connected) {
        return Err("连接状态已变化, 请重新核对".into());
    }
    if !state.connected {
        return Ok(());
    }
    if p["expectedSessionId"].as_i64().is_none()
        || state.device_session.as_ref().map(|s| s.id) != p["expectedSessionId"].as_i64()
        || p["expectedMode"].as_i64() != Some(state.motion_mode())
        || p["expectedEnabled"].as_bool() != Some(state.is_drive_enabled())
        || state.jog_deadline.is_some()
    {
        return Err("会话, 模式或运动状态已变化, 未执行".into());
    }
    if matches!(
        method,
        "device.reboot" | "pdo.zero" | "workflow.start" | "sdo.restore"
    ) && (state.disable_available()
        || state.rxpdo_values.get("controlword").and_then(as_f64) == Some(15.))
    {
        return Err("需要先失能".into());
    }
    if matches!(method, "pdo.write" | "workflow.start")
        && (!state.motion_ready(Instant::now())
            || (method == "pdo.write"
                && (!state.is_drive_enabled()
                    || state.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.))))
    {
        return Err("设备反馈无效或有其他运动任务, 未执行".into());
    }
    if (method == "waveform.toggle"
        && p["expectedRunning"].as_bool() != Some(state.waveform_running))
        || (method == "sound.toggle_play"
            && p["expectedPlaying"].as_bool() != Some(state.midi.playing && !state.midi.paused))
        || (method == "gravity.toggle_comp"
            && p["expectedCompensating"].as_bool() != Some(state.gravity.compensating()))
    {
        return Err("执行状态已变化, 未切换".into());
    }
    Ok(())
}
pub fn execute_state_action(
    state: &mut RtlinkDaemonState,
    action: &str,
    params: &Value,
) -> Result<Value, String> {
    execute_with_progress(state, action, params, &|_| {})
}

pub(super) fn execute_with_progress(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
    progress: programming::Progress<'_>,
) -> Result<Value, String> {
    check_assistant_context(state, method, params)?;

    let result: Result<Value, String> = (|| match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": rt_shared::model::status::RTLINK_PROTOCOL_VERSION,
            "jlinkLibrary": crate::transport::jlink::jlink_library(),
            "jlinkExecutable": crate::transport::jlink::jlink_executable(),
            "jlinkVersion": crate::transport::jlink::jlink_version(),
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "device.query" => match params["view"].as_str().unwrap_or("full") {
            "fast" => Ok(state.build_fast_state()),
            "feedback" => Ok(state.build_feedback_state()),
            "capabilities" => Ok(json!({
                "connected": state.connected,
                "capabilities": state.device_capabilities(),
                "deviceCapabilities": state.active_device_capabilities()
            })),
            _ => Ok(state.build_full_state()),
        },
        "device.identify" => Ok(state.identify_device()),
        "pdo.write" | "pdo.tune" | "device.reboot"
            if let Some(id) = params.get("expectedSessionId")
                && (!state.connected
                    || id.as_i64().is_none()
                    || state.device_session.as_ref().map(|s| s.id) != id.as_i64()) =>
        {
            Err("设备会话已切换, 未执行操作".into())
        }
        "scope.set_channels" => {
            let channels = params["channels"]
                .as_array()
                .map(|arr| {
                    let mut out = Vec::new();
                    for v in arr {
                        if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty())
                            && !out.iter().any(|existing: &String| existing == s)
                        {
                            out.push(s.to_owned());
                        }
                    }
                    out
                })
                .unwrap_or_default();
            state.scope_preferred_channels = channels;
            Ok(json!({ "ok": true }))
        }
        "workflow.start"
        | "gravity.start_id"
        | "gravity.toggle_comp"
        | "sysid.start"
        | "sound.toggle_play"
        | "sound.preview_clip"
        | "sound.live_note"
        | "audio.toggle_play"
        | "audio.mic_toggle"
        | "band.toggle_play"
        | "band.live_note"
        | "band.live_drum"
        | "acoustic.start"
        | "waveform.toggle"
        | "pdo.tune"
            if state.jog_deadline.is_some() =>
        {
            Err("限时试转尚未结束, 请先失能".into())
        }
        "device.configure"
        | "device.enable"
        | "pdo.zero"
        | "pdo.tune"
        | "workflow.start"
        | "gravity.start_id"
        | "gravity.toggle_comp"
        | "sysid.start"
        | "sound.toggle_play"
        | "sound.preview_clip"
        | "sound.live_note"
        | "audio.toggle_play"
        | "audio.mic_toggle"
        | "band.toggle_play"
        | "band.live_note"
        | "band.live_drum"
        | "acoustic.start"
        | "waveform.toggle"
        | "device.reboot"
        | "update.transfer"
        | "device.erase_backup"
            if state.fault_reset.is_some() =>
        {
            Err("正在清除故障, 请等待设备确认".into())
        }
        m if state.fault_reset.is_some() && m.starts_with("sdo.") && m != "sdo.read" => {
            Err("正在清除故障, 请等待设备确认".into())
        }
        "pdo.write" if state.fault_reset.is_some() => {
            let word = params["writes"]
                .get("rxpdo.controlword")
                .or_else(|| params["writes"].get("controlword"))
                .and_then(as_f64);
            if let Some(word @ (6.0 | 0.0)) = word {
                state.reset_link_commands();
                state.rxpdo_values.insert("controlword".into(), json!(word));
                Ok(state.build_fast_state())
            } else {
                Err("正在清除故障, 请等待设备确认".into())
            }
        }
        "device.configure" => {
            if [
                "transport",
                "jlinkProbe",
                "jlinkDevice",
                "jlinkInterface",
                "jlinkMode",
            ]
            .iter()
            .any(|k| params.get(*k).is_some())
            {
                state.sdo.reset();
            }
            if let Some(t) = params["transport"].as_str() {
                let changed = state.transport != t;
                state.transport = t.to_owned();
                state.transport_user_set = true;
                state.ethercat_pdo_unsupported = false;
                if !state.connected && changed {
                    if state.transport == "serial" {
                        if state.serial_ports.is_empty() {
                            state.refresh_serial_ports();
                        }
                        state.txpdo_values.clear();
                        state.rxpdo_actual_values.clear();
                        state.external_diagnostic_profile = Some(
                            external_device::preview_for(&state.serial_settings).diagnostic_profile,
                        );
                    } else {
                        state.external_diagnostic_profile = None;
                    }
                    state.sync_scope_profile();
                }
            }
            if let Some(rt) = params["realtimeMode"].as_str() {
                let next = realtime::RealtimeMode::parse(rt);
                if state.realtime_mode != next {
                    state.realtime_mode = next;
                    if next == realtime::RealtimeMode::Normal {
                        state.realtime_core = None;
                    }
                    let msg = match next {
                        realtime::RealtimeMode::Extreme => {
                            if realtime::is_process_elevated() {
                                "已切换至顶级运行模式 (管理员/root 实时优先级 · 锁页内存 · 独占核心)"
                            } else {
                                "已切换至顶级运行模式"
                            }
                        }
                        realtime::RealtimeMode::HighPerformance => {
                            "已切换至性能运行模式 (Pro Audio 实时调度 · 独立性能核心高精度循环)"
                        }
                        realtime::RealtimeMode::Normal => {
                            "已切换至普通运行模式 (反节流高精度定时调度)"
                        }
                    };
                    state.push_log("info", LogSource::Rtlink, msg);
                }
            }
            if let Some(p) = params["jlinkProbe"].as_str() {
                state.jlink_probe = p.to_owned();
            }
            if let Some(d) = params["jlinkDevice"].as_str() {
                let trimmed = d.trim();
                if !trimmed.is_empty() {
                    state.jlink_device = trimmed.to_owned();
                } else if let Some(dev) = state
                    .profile
                    .connection
                    .device
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    state.jlink_device = dev.to_owned();
                }
            }
            if let Some(i) = params["jlinkInterface"].as_str() {
                state.jlink_interface = i.to_owned();
            }
            if let Some(m) = params["jlinkMode"].as_str() {
                let norm = match m.to_ascii_lowercase().as_str() {
                    "hss" => "hss",
                    "rtt" => "rtt",
                    "rtt-plus" | "rtt_plus" => "rtt-plus",
                    _ => "dmr",
                };
                if state.jlink_mode != norm {
                    let mut live = state.live_jlink.take();
                    state.stop_hss_session(live.as_mut());
                    state.live_jlink = live;
                    state.hss_failures = 0;
                    state.hss_retry_after = None;
                }
                state.jlink_mode = norm.to_owned();
            }
            if let Some(spd) = as_f64(&params["jlinkSpeedKhz"]) {
                let speed = (spd.round() as u32).clamp(100, 50_000);
                state.jlink_speed_user_set = true;
                let prev_speed = state.jlink_speed_khz;
                if state.connected
                    && state.transport == "jlink"
                    && speed != prev_speed
                    && let Some(mut link) = state.live_jlink.take()
                {
                    state.stop_hss_session(Some(&mut link));
                    state.sync_mailbox_after_swd_change(&link);
                    let apply_res = link
                        .set_speed_khz(speed)
                        .map_err(|err| (prev_speed, err))
                        .and_then(|()| {
                        if let (Some(mbox_base), Some(spec)) = (
                            state.profile.mailbox_base_address(),
                            state.profile.connection.mailbox.as_ref(),
                        ) && !mailbox_hss::verify_swd_speed(&link, mbox_base, spec)
                        {
                            if speed < prev_speed
                                && let Some(safe) = mailbox_hss::fallback_verified_swd_speed(
                                    &mut link, mbox_base, spec, speed,
                                )
                            {
                                return Ok((safe, true));
                            }
                            let _ = link.set_speed_khz(prev_speed);
                            let restored = if mailbox_hss::verify_swd_speed(&link, mbox_base, spec)
                            {
                                link.actual_speed_khz().unwrap_or(prev_speed)
                            } else if let Some(safe) = mailbox_hss::fallback_verified_swd_speed(
                                &mut link,
                                mbox_base,
                                spec,
                                prev_speed.min(speed),
                            ) {
                                safe
                            } else {
                                let _ = link.set_speed_khz(prev_speed);
                                link.actual_speed_khz().unwrap_or(prev_speed)
                            };
                            return Err((
                                restored,
                                format!(
                                    "目标线路不支持 {speed} kHz SWD 速率, 已自动回退至 {restored} kHz"
                                ),
                            ));
                        }
                        Ok((link.actual_speed_khz().unwrap_or(speed), false))
                    });
                    state.sync_mailbox_after_swd_change(&link);
                    state.live_jlink = Some(link);
                    match apply_res {
                        Ok((actual, fell_back)) => {
                            state.jlink_speed_khz = actual;
                            state.hss_failures = 0;
                            state.hss_retry_after = None;
                            if fell_back {
                                state.push_log(
                                    "warn",
                                    LogSource::Connect,
                                    format!(
                                        "目标线路不支持 {speed} kHz SWD 速率, 已降至稳定的 {actual} kHz"
                                    ),
                                );
                            }
                        }
                        Err((restored, err)) => {
                            state.jlink_speed_khz = restored;
                            return Err(err);
                        }
                    }
                } else {
                    state.jlink_speed_khz = speed;
                }
            }
            if let Some(elf) = params["elfPath"].as_str() {
                state.elf_path = elf.to_owned();
                if !elf.trim().is_empty() && Path::new(elf).is_file() {
                    state.reload_elf_symbols(Path::new(elf));
                }
            }
            if let Some(fw) = params["firmwareFile"].as_str() {
                state.firmware_file = fw.to_owned();
            }
            if let Some(options) = params["flashOptions"].as_array() {
                let selected = |id: &str| options.iter().any(|v| v.as_str() == Some(id));
                state.flash_overwrite_parameters = selected("overwrite_parameters");
                state.flash_clear_calibration = selected("clear_calibration");
                state.flash_clear_logs = selected("clear_logs");
            }
            if let Some(overwrite) = params["flashOverwriteParameters"].as_bool() {
                state.flash_overwrite_parameters = overwrite;
            }
            if let Some(clear) = params["flashClearCalibration"].as_bool() {
                state.flash_clear_calibration = clear;
            }
            if let Some(clear) = params["flashClearLogs"].as_bool() {
                state.flash_clear_logs = clear;
            }
            if let Some(nic) = params["ethercatNic"].as_str() {
                let changed = state.ethercat_nic != nic;
                state.ethercat_nic = nic.to_owned();
                state.ethercat_pdo_unsupported = false;
                if changed && !state.connected && !nic.trim().is_empty() {
                    let _ = state.scan_ethercat_slaves();
                }
            } else if state.transport == "ethercat" && state.ethercat_nic.trim().is_empty() {
                if state.network_adapters.is_empty() {
                    state.network_adapters = HardwareOptions::network_list();
                }
                state.auto_select_ethercat_nic();
            }
            if let Some(slv) = as_f64(&params["ethercatSlave"]) {
                state.ethercat_slave = (slv.round() as u16).clamp(1, 255);
                state.ethercat_pdo_unsupported = false;
            }
            if let Some(pdo_profile) = params["ethercatPdoProfile"].as_str() {
                let normalized = match pdo_profile.trim().to_ascii_lowercase().as_str() {
                    "compact" => "compact",
                    "full" => "full",
                    "slave" => "slave",
                    _ => "auto",
                };
                state.ethercat_pdo_profile = normalized.to_owned();
                state.ethercat_pdo_unsupported = false;
            }
            if let Some(adp) = params["canfdAdapter"].as_str() {
                state.canfd_adapter = adp.to_owned();
            }
            if let Some(nid) = as_f64(&params["canfdNodeId"]) {
                state.canfd_node_id = (nid.round() as u8).clamp(1, 31);
            }
            if let Some(nom) = as_f64(&params["canfdNominalBitrate"]) {
                state.canfd_nominal_bps = (nom.round() as u32).clamp(250_000, 1_000_000);
            }
            if let Some(dat) = as_f64(&params["canfdDataBitrate"]) {
                state.canfd_data_bps = (dat.round() as u32).clamp(1_000_000, 8_000_000);
            }
            if let Some(term) = params["canfdTermination"].as_bool() {
                state.canfd_termination = term;
            }
            if let Some(dev_id) = params["serialDevice"].as_str() {
                state.serial_settings.apply_device_defaults(dev_id);
                if !state.connected && state.transport == "serial" {
                    state.external_diagnostic_profile = Some(
                        external_device::preview_for(&state.serial_settings).diagnostic_profile,
                    );
                    state.sync_scope_profile();
                }
            }
            if let Some(port) = params["serialPort"].as_str() {
                state.serial_settings.port = port.trim().to_owned();
            }
            if let Some(baud) = as_f64(&params["serialBaudRate"]) {
                state.serial_settings.baud_rate = (baud.round() as u32).clamp(300, 5_000_000);
            }
            if let Some(bits) = as_f64(&params["serialDataBits"]) {
                state.serial_settings.data_bits = (bits.round() as u8).clamp(5, 8);
            }
            if let Some(parity) = params["serialParity"].as_str() {
                state.serial_settings.parity = crate::serial::SerialParity::parse(parity);
            }
            if let Some(stop) = params["serialStopBits"].as_str() {
                state.serial_settings.stop_bits = crate::serial::SerialStopBits::parse(stop);
            } else if let Some(stop) = as_f64(&params["serialStopBits"]) {
                state.serial_settings.stop_bits = if stop.round() as u8 == 2 {
                    crate::serial::SerialStopBits::Two
                } else {
                    crate::serial::SerialStopBits::One
                };
            }
            if let Some(addr) = as_f64(&params["serialAddress"]) {
                state.serial_settings.address = (addr.round() as u8).clamp(1, 247);
            }
            if let Some(hz) = as_f64(&params["sampleHz"]) {
                state.configured_sample_hz = hz.clamp(1.0, 50_000.0);
                state.hss_failures = 0;
                state.hss_retry_after = None;
                let ceiling = mailbox_hss::auto_swd_ceiling_khz(state.configured_sample_hz);
                if state.connected
                    && state.transport == "jlink"
                    && matches!(state.jlink_mode.as_str(), "hss" | "dmr")
                    && !state.jlink_speed_user_set
                    && state.jlink_speed_khz < ceiling
                    && let (Some(mut link), Some(mbox_base), Some(spec)) = (
                        state.live_jlink.take(),
                        state.profile.mailbox_base_address(),
                        state.profile.connection.mailbox.clone(),
                    )
                {
                    state.stop_hss_session(Some(&mut link));
                    state.sync_mailbox_after_swd_change(&link);
                    let best = mailbox_hss::negotiate_best_swd_speed_with_keepalive(
                        &mut link,
                        mbox_base,
                        &spec,
                        state.jlink_speed_khz,
                        ceiling,
                        |jl| state.sync_mailbox_after_swd_change(jl),
                    );
                    state.jlink_speed_khz = best;
                    state.sync_mailbox_after_swd_change(&link);
                    state.live_jlink = Some(link);
                }
            }
            state.record_device_configure_prefs(params);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "device.disconnect"
            if params.get("expectedSessionId").is_some()
                && (state.disable_available()
                    || state.jog_deadline.is_some()
                    || state.device_session.as_ref().map(|s| s.id)
                        != params["expectedSessionId"].as_i64()) =>
        {
            Err("设备状态已变化, 请先失能并重新确认".into())
        }
        "device.disconnect" if !state.connected => Ok(state.build_fast_state()),
        "device.connect" if state.connected => Ok(state.build_fast_state()),
        "device.toggle" | "device.connect" | "device.disconnect" => {
            if state.flashing_in_progress {
                return Err("正在执行固件烧录或 Flash 擦除, 请稍候".into());
            }
            let was_connected = state.connected;
            let explicit_label = if !was_connected {
                state.validate_device_sn(&params["deviceSn"])?;
                identify::parse_explicit_label(params)?
            } else {
                None
            };
            let use_uid_identity = params["useUid"] == true || explicit_label.is_some();
            if !was_connected {
                if state.ensemble.is_connected() {
                    state.band.stop();
                    state.ensemble.disconnect();
                    state.push_log(
                        "info",
                        LogSource::Connect,
                        "已释放多电机合奏队列占用通道, 切换至单设备连接",
                    );
                }
                if state.transport != "ethercat" {
                    state.begin_records(&params["deviceSn"])?;
                }
                state.reset_motion_session();
            }
            let mut notice = Value::Null;
            if state.connected {
                state.end_link();
                state.mbox_release_requested = true;
                let mut live = state.live_jlink.take();
                state.release_jlink(&mut live);
                let mut live_ecat = state.live_ethercat.take();
                state.close_ethercat_session(&mut live_ecat);
                state.flush_prefs();
                state.push_log("info", LogSource::Connect, "已断开设备连接");
            } else if state.transport == "virtual" {
                let dev = state.ensure_virtual_device()?;
                if let Err(e) = state.begin_jlink_session(
                    |addr, out| dev.read(addr, out),
                    |addr, data| dev.write(addr, data),
                ) {
                    state.finish_records();
                    return Err(e);
                }
                let uid = state
                    .read_jlink_uid_with(|addr, out| dev.read(addr, out))
                    .or_else(|| identify::format_uid_bytes(&dev.uid_bytes()));
                state.remember_active_uid(uid, explicit_label.clone(), use_uid_identity);
                state.push_log(
                    "info",
                    LogSource::Connect,
                    "已连接虚拟执行器 (内存环回 · Seqlock-v1)",
                );
            } else if state.transport == "jlink" {
                let selected = state.jlink_probe.parse::<u32>().ok();
                if selected.is_none_or(|serial| !state.probe_serials.contains(&serial)) {
                    state.probe_serials = list_probes();
                }
                let probe_opt = selected.or_else(|| state.probe_serials.first().copied());
                if let Some(shared) = crate::session_share::find_jlink_session(probe_opt)
                    .ok()
                    .flatten()
                {
                    let link = mailbox::Link::Shared(&shared);
                    if let Err(e) = state.begin_jlink_session(
                        |addr, out| link.read(addr, out),
                        |addr, data| link.write(addr, data),
                    ) {
                        state.finish_records();
                        return Err(e);
                    }
                    let uid = state.read_jlink_uid_with(|addr, out| link.read(addr, out));
                    state.remember_active_uid(uid, explicit_label.clone(), use_uid_identity);
                    if state.has_seqlock_mailbox() {
                        state.shared_jlink = Some(shared);
                    }
                    state.push_log(
                        "info",
                        LogSource::Connect,
                        format!(
                            "已接入现有 J-Link 连接 ({}, {} kHz)",
                            state.jlink_device, state.jlink_speed_khz
                        ),
                    );
                } else if let Some(serial) = probe_opt {
                    if state.jlink_device.trim().is_empty()
                        && let Some(dev) = state
                            .profile
                            .connection
                            .device
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    {
                        state.jlink_device = dev.to_owned();
                    }
                    if state.jlink_device.trim().is_empty() {
                        let msg = "当前工程未配置目标芯片型号, 请检查工程芯片配置";
                        state.push_log("warn", LogSource::Connect, msg);
                        notice =
                            json!({"tone": "warning", "title": "未配置目标芯片", "detail": msg});
                    } else {
                        let iface = state.current_debug_interface();
                        let attach = state.profile.connection.live_attach.clone();
                        match tuning::open_device_with_attach_tuned(
                            Some(serial),
                            state.jlink_speed_khz,
                            &state.jlink_device,
                            iface,
                            attach,
                        ) {
                            Ok((mut probe_jl, tuned_khz)) => {
                                let mut effective_khz =
                                    probe_jl.actual_speed_khz().unwrap_or(tuned_khz);
                                if !state.jlink_speed_user_set
                                    && let (Some(mbox_base), Some(spec)) = (
                                        state.profile.mailbox_base_address(),
                                        state
                                            .profile
                                            .connection
                                            .mailbox
                                            .clone()
                                            .filter(|m| m.protocol == "seqlock-v1"),
                                    )
                                {
                                    effective_khz = mailbox_hss::negotiate_best_swd_speed(
                                        &mut probe_jl,
                                        mbox_base,
                                        &spec,
                                        effective_khz,
                                        mailbox_hss::auto_swd_ceiling_khz(
                                            state.configured_sample_hz,
                                        ),
                                    );
                                }
                                if let Err(e) = state.begin_jlink_session(
                                    |addr, out| probe_jl.read(addr, out),
                                    |addr, data| probe_jl.write(addr, data),
                                ) {
                                    state.finish_records();
                                    return Err(e);
                                }
                                let uid =
                                    state.read_jlink_uid_with(|addr, out| probe_jl.read(addr, out));
                                state.remember_active_uid(
                                    uid,
                                    explicit_label.clone(),
                                    use_uid_identity,
                                );
                                if state.has_seqlock_mailbox() {
                                    state.live_jlink = Some(probe_jl);
                                }
                                state.jlink_speed_khz = effective_khz;
                                state.push_log(
                                    "info",
                                    LogSource::Connect,
                                    format!(
                                        "已连接 J-Link (S/N {serial} · {} @ {} kHz)",
                                        state.jlink_device, state.jlink_speed_khz
                                    ),
                                );
                            }
                            Err(e) => {
                                let msg = format!("无法连接目标芯片 ({}): {e}", state.jlink_device);
                                state.push_log("warn", LogSource::Connect, &msg);
                                notice = json!({
                                    "tone": "warning",
                                    "title": "无法连接目标芯片",
                                    "detail": msg
                                });
                            }
                        }
                    }
                } else {
                    let msg = "未检测到 J-Link 调试器, 请检查 USB 连接与目标板供电";
                    state.push_log("warn", LogSource::Connect, msg);
                    notice = json!({"tone": "warning", "title": "未检测到 J-Link 调试器", "detail": msg});
                }
            } else if state.transport == "serial" {
                if state.serial_settings.port.trim().is_empty() {
                    state.refresh_serial_ports();
                }
                if state.serial_settings.port.trim().is_empty() {
                    let msg =
                        "未检测到可用串口, 请检查 USB 转 485 适配器连接并在\"连接设置\"中选择串口";
                    state.push_log("warn", LogSource::Connect, msg);
                    notice = json!({"tone": "warning", "title": "未检测到可用串口", "detail": msg});
                } else {
                    match external_device::open_serial_device(&state.serial_settings) {
                        Ok(dev) => {
                            let summary = dev.connection_summary();
                            let scope_prof = dev.scope_profile();
                            state.txpdo_values.replace_map(dev.txpdo_values());
                            state
                                .rxpdo_actual_values
                                .replace_map(dev.rxpdo_actual_values());
                            state.external_diagnostic_profile = Some(dev.diagnostic_profile());
                            state.started = Instant::now();
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope(
                                "scope.configure",
                                json!({ "action": "apply_profile", "profile": scope_prof }),
                            );
                            state.send_to_rtscope("scope.configure", json!({ "action": "clear" }));
                            state.connected = true;
                            state.external_device = Some(dev);
                            state.push_log(
                                "info",
                                LogSource::Connect,
                                format!("已连接外部设备 ({summary})"),
                            );
                        }
                        Err(e) => {
                            state.push_log(
                                "warn",
                                LogSource::Connect,
                                format!("连接串口设备失败: {e}"),
                            );
                            notice = json!({
                                "tone": "warning",
                                "title": "连接串口设备失败",
                                "detail": e
                            });
                        }
                    }
                }
            } else if state.transport == "canfd" {
                if state.canfd_adapter.trim().is_empty() {
                    state.refresh_canfd_adapters();
                }
                if state.canfd_adapter.trim().is_empty() {
                    let msg = "未检测到 CAN-FD 适配器, 请检查 USB 连接与驱动";
                    state.push_log("warn", LogSource::Connect, msg);
                    notice = json!({"tone": "warning", "title": "未检测到 CAN-FD 适配器", "detail": msg});
                } else {
                    let spec = state.profile.connection.canfd.clone().unwrap_or_default();
                    match crate::canfd::ZlgCanFdChannel::open(
                        &state.canfd_adapter,
                        state.canfd_nominal_bps,
                        state.canfd_data_bps,
                        state.canfd_termination,
                    ) {
                        Ok(mut probe_ch) => {
                            let nodes = probe_ch
                                .scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
                            if !nodes.is_empty() {
                                state.canfd_nodes = nodes
                                    .iter()
                                    .map(crate::canfd::CanFdScannedNode::to_option_json)
                                    .collect();
                                if !nodes.iter().any(|n| n.node_id == state.canfd_node_id)
                                    && let Some(first) = nodes.first()
                                {
                                    state.canfd_node_id = first.node_id;
                                }
                            }
                            let uid = nodes
                                .iter()
                                .find(|n| n.node_id == state.canfd_node_id)
                                .and_then(|n| n.mcu_uid.clone())
                                .or_else(|| {
                                    probe_ch.probe_node_uid(
                                        state.canfd_node_id,
                                        spec.sdo_req_cob_base,
                                        spec.sdo_resp_cob_base,
                                    )
                                });
                            let lbl = probe_ch.info.label.clone();
                            drop(probe_ch);
                            state.connected = true;
                            state.remember_active_uid(
                                uid,
                                explicit_label.clone(),
                                use_uid_identity,
                            );
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope("scope.configure", json!({ "action": "clear" }));
                            state.push_log(
                                "info",
                                LogSource::Connect,
                                format!(
                                    "已连接 CAN-FD ({lbl} · {} / {} Mbps · 节点 #{})",
                                    state.canfd_nominal_bps / 1_000_000,
                                    state.canfd_data_bps / 1_000_000,
                                    state.canfd_node_id
                                ),
                            );
                        }
                        Err(e) => {
                            state.push_log(
                                "warn",
                                LogSource::Connect,
                                format!("连接 CAN-FD 失败: {e}"),
                            );
                            notice = json!({"tone": "warning", "title": "连接 CAN-FD 失败", "detail": e});
                        }
                    }
                }
            } else {
                if state.ethercat_nic.trim().is_empty() {
                    if state.network_adapters.is_empty() {
                        state.network_adapters = HardwareOptions::network_list();
                    }
                    state.auto_select_ethercat_nic();
                }
                let has_shared = crate::session_share::find_ethercat_session_any(
                    (!state.ethercat_nic.is_empty()).then_some(state.ethercat_nic.as_str()),
                )
                .ok()
                .flatten()
                .is_some();
                if has_shared {
                    state.ethercat_pdo_unsupported = true;
                    state.begin_records(&params["deviceSn"])?;
                    state.connected = true;
                    let nic_lbl = state
                        .network_adapters
                        .iter()
                        .find(|a| a["value"].as_str() == Some(state.ethercat_nic.as_str()))
                        .and_then(|a| a["label"].as_str())
                        .unwrap_or(state.ethercat_nic.as_str())
                        .to_owned();
                    let slave_lbl = if state.ethercat_slave > 0 {
                        format!(" · 从站 #{}", state.ethercat_slave)
                    } else {
                        String::new()
                    };
                    state.push_log(
                        "info",
                        LogSource::Connect,
                        format!("已接入现有 EtherCAT 共享会话 (网卡 {nic_lbl}{slave_lbl})"),
                    );
                } else if state.ethercat_nic.trim().is_empty() {
                    state.begin_records(&params["deviceSn"])?;
                    let msg = "请先在\"连接设置\"中选择有线网卡接口";
                    state.push_log("warn", LogSource::Connect, msg);
                    notice = json!({"tone": "warning", "title": "未选择有线网卡", "detail": msg});
                } else {
                    let mut stale = state.live_ethercat.take();
                    state.close_ethercat_session(&mut stale);
                    state.ethercat_pdo_unsupported = false;
                    match state.open_ethercat_session_with_identity(
                        &params["deviceSn"],
                        explicit_label.clone(),
                        use_uid_identity,
                    ) {
                        Ok(session_opt) => {
                            if state.device_session.is_none() {
                                state.begin_records(&params["deviceSn"])?;
                            }
                            state.live_ethercat = session_opt;
                            state.connected = true;
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope("scope.configure", json!({ "action": "clear" }));
                            let nic_lbl = state
                                .network_adapters
                                .iter()
                                .find(|a| a["value"].as_str() == Some(state.ethercat_nic.as_str()))
                                .and_then(|a| a["label"].as_str())
                                .unwrap_or(state.ethercat_nic.as_str())
                                .to_owned();
                            let slave_lbl = if state.ethercat_slave > 0 {
                                format!(" · 从站 #{}", state.ethercat_slave)
                            } else {
                                String::new()
                            };
                            state.push_log(
                                "info",
                                LogSource::Connect,
                                format!("已连接 EtherCAT (网卡 {nic_lbl}{slave_lbl})"),
                            );
                        }
                        Err(e) => {
                            if state.device_session.is_none() {
                                let _ = state.begin_records(&params["deviceSn"]);
                            }
                            state.push_log(
                                "warn",
                                LogSource::Connect,
                                format!("连接 EtherCAT 失败: {e}"),
                            );
                            notice = json!({
                                "tone": "warning",
                                "title": "连接 EtherCAT 失败",
                                "detail": e
                            });
                        }
                    }
                }
            }
            if state.connected {
                state.mark_connected();
            } else {
                state.finish_records();
            }
            state.revision += 1;
            let full = state.build_full_state();
            if let Some(session) = state.live_ethercat.as_mut() {
                let _ = session.master.exchange_cycle(2_000);
            }
            Ok(json!({
                "connected": state.connected,
                "notice": notice,
                "state": full
            }))
        }
        "pdo.enable_neutral" | "pdo.jog" => {
            state.guarded_motion(method, params)?;
            Ok(state.build_fast_state())
        }
        "device.enable" | "device.disable" => {
            if method == "device.disable" && !state.connected && state.ensemble.is_connected() {
                state.band.stop();
                state.ensemble.disconnect();
                state.push_log("info", LogSource::Control, "已失能并断开多电机合奏队列");
                state.revision += 1;
                return Ok(state.build_full_state());
            }
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            if state.external_device.is_some() {
                return Err("当前设备不支持使能控制".into());
            }
            if let Some(id) = params.get("expectedSessionId")
                && state.device_session.as_ref().map(|s| s.id)
                    != Some(id.as_i64().ok_or("设备会话无效")?)
            {
                return Err("设备已切换, 请重新确认".into());
            }
            let want_disable = match (method, params["enabled"].as_bool()) {
                ("device.disable", _) => true,
                (_, Some(false)) => true,
                (_, Some(true)) => false,
                _ => state.disable_available(),
            };
            let mut writes = serde_json::Map::new();
            if want_disable {
                state.jog_deadline = None;
                state.waveform_running = false;
                state.excitation_shape = "none".into();
                if let Some(id) = state.running_calibration().map(str::to_owned) {
                    state.pending_flag_pulses.clear();
                    state.discard_workflow(&id);
                } else if state.feedback_calibrating() {
                    state.pending_flag_pulses.clear();
                    writes.insert("rxpdo.cal_command".into(), json!(2));
                }
                if state.gravity_running() {
                    state.stop_gravity();
                }
                if state.sysid_running() {
                    state.stop_sysid(Some("手动失能中止系统辨识".into()));
                }
                state.stop_acoustic_cal(false);
                state.midi.stop();
                state.midi.live_all_off();
                state.midi.stop_pulse_pending = false;
                state.midi_preview_auto_disable = false;
                state.band.stop();
                state.audio.stop();
                if state.ensemble.is_connected() {
                    state.ensemble.disconnect();
                }
                state.pending_sound_frame = None;
                state.sound_frame_dirty = false;
                writes.insert("rxpdo.controlword".into(), json!(6));
                if let Ok(target) = state.neutral_target(state.motion_mode()) {
                    writes.insert("rxpdo.target".into(), json!(target));
                }
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                writes.insert("rxpdo.id_target".into(), json!(0.0));
                state.apply_declarative_writes(&writes);
                state.push_log("info", LogSource::Control, "下发失能指令 (0x06)");
            } else {
                let mode = state.motion_mode();
                if let Some(reason) = state.sensorless_enable_block_reason(mode) {
                    state.push_log("warn", LogSource::Control, reason);
                    state.revision += 1;
                    return Err(reason.into());
                }
                if state.active_motion_catalog().position_target(mode) {
                    let target = state.neutral_target(mode)?;
                    writes.insert("rxpdo.target".into(), json!(target));
                    writes.insert("rxpdo.velocity_ff".into(), json!(0.));
                    writes.insert("rxpdo.torque_ff".into(), json!(0.));
                    state.waveform_running = false;
                    state.excitation_shape = "none".into();
                }
                writes.insert("rxpdo.controlword".into(), json!(15));
                state.apply_declarative_writes(&writes);
                state.pp_setpoint.clear_pending();
                state.push_log("info", LogSource::Control, "下发使能指令 (0x0F)");
            }
            state.revision += 1;
            if state
                .active_motion_catalog()
                .position_target(state.motion_mode())
            {
                state.motion_reset_revision = state.revision;
            }
            Ok(state.build_full_state())
        }
        "device.discover" => {
            let kind = params["kind"].as_str().unwrap_or("probes");
            apply_discovered_hardware(state, kind, None, None, None, None)
        }
        "device.action" | "adapter.exchange" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            let action = params["action"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("read");
            let Some(mut dev) = state.external_device.take() else {
                return Err("当前设备不支持外部适配器交互".into());
            };
            if action == "read" {
                let t_s = state.started.elapsed().as_secs_f64();
                let values = dev.txpdo_values();
                let channels: Vec<Value> = dev
                    .txpdo_entries()
                    .into_iter()
                    .map(|entry| {
                        let id = entry["id"].as_str().unwrap_or("").to_owned();
                        let val = values.get(&id).copied();
                        json!({
                            "id": id,
                            "unit": entry["unit"],
                            "value": val
                        })
                    })
                    .collect();
                let caps = external_device::device_capabilities(dev.descriptor());
                state.external_device = Some(dev);
                return Ok(json!({
                    "ok": true,
                    "timestampS": t_s,
                    "capabilities": caps,
                    "measurements": channels,
                    "txpdo": values
                }));
            }
            let res = dev.exchange(action, params);
            let latest_tx = dev.txpdo_values();
            let latest_rx = dev.rxpdo_actual_values();
            state.external_device = Some(dev);
            let outcome = res?;
            if outcome.samples.is_empty() {
                state.txpdo_values.replace_map(latest_tx);
                state.rxpdo_actual_values.replace_map(latest_rx);
            } else {
                for sample in outcome.samples {
                    state.txpdo_values.replace_map(sample.txpdo);
                    state.rxpdo_actual_values.replace_map(sample.rxpdo_actual);
                    state.record_hardware_sample();
                    state.queue_scope_sample(sample.time_s);
                }
            }
            state.push_log("info", LogSource::Device, &outcome.message);
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "message": outcome.message,
                "state": state.build_full_state()
            }))
        }
        "device.clear_fault" => {
            state.begin_fault_reset(None)?;
            Ok(json!({"pending":true,"state":state.build_full_state()}))
        }
        "device.reboot" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            if state.external_device.is_some() {
                return Err("当前设备不支持重启指令".into());
            }
            state.reset_link_commands();
            state.workflow_states.clear();
            state.workflow_active_variant.clear();
            state.workflow_scatter.clear();
            state.archive.cancel();
            if matches!(
                state.transport.as_str(),
                "jlink" | "ethercat" | "canfd" | "virtual"
            ) {
                state.reboot_requested = true;
            } else {
                let mut writes = serde_json::Map::new();
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                writes.insert("rxpdo.controlword".into(), json!(128));
                state.apply_declarative_writes(&writes);
                state.push_log("info", LogSource::Control, "已发送从站重启与复位指令");
            }
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "update.transfer" => programming::flash(state, params, progress),
        "device.erase_backup" => programming::erase_backup(state, params, progress),
        "pdo.read" => {
            let channels: Vec<rt_shared::contracts::SampleChannelMeta> = state
                .txpdo_values
                .keys()
                .map(|name| rt_shared::contracts::SampleChannelMeta {
                    name: name.clone(),
                    unit: state.channel_unit(name),
                })
                .collect();
            Ok(json!({
                "profile": state.profile.name,
                "connected": state.connected,
                "txpdo": state.txpdo_values,
                "rxpdo": state.rxpdo_values,
                "rxpdoActual": state.rxpdo_actual_values,
                "hostCommands": state.compute_host_command_values(),
                "channels": channels
            }))
        }
        "pdo.zero" => {
            state.reset_target(params)?;
            Ok(state.build_full_state())
        }
        "pdo.tune" => {
            state.apply_pdo_tuning_rpc(params)?;
            Ok(state.build_full_state())
        }
        "pdo.write" => {
            if !state.connected {
                return Err("尚未连接设备, 无法下发控制指令".into());
            }
            if state.external_device.is_some() {
                return Err("当前设备不支持运动控制指令".into());
            }
            if state.jog_deadline.is_some() {
                let writes = &params["writes"];
                let word = writes
                    .get("rxpdo.controlword")
                    .or_else(|| writes.get("controlword"))
                    .and_then(as_f64);
                let zero = writes
                    .get("rxpdo.target")
                    .or_else(|| writes.get("target"))
                    .and_then(as_f64)
                    == Some(0.);
                if !matches!(word, Some(0.0 | 6.0)) && !zero {
                    return Err("限时试转中, 请先失能再更改指令".into());
                }
                state.reset_link_commands();
                if word == Some(0.) {
                    state.rxpdo_values.insert("controlword".into(), json!(0));
                }
                state.revision += 1;
                return Ok(state.build_fast_state());
            }
            if state.gravity_running() {
                let writes = &params["writes"];
                let controlword = writes
                    .get("rxpdo.controlword")
                    .or_else(|| writes.get("controlword"));
                if controlword.and_then(as_f64).is_some_and(|v| v != 15.0) {
                    state.stop_gravity();
                } else {
                    return Err("重力控制进行中, 请先停止再下发运动指令".into());
                }
            }
            if state.sysid_running() {
                let writes = &params["writes"];
                let controlword = writes
                    .get("rxpdo.controlword")
                    .or_else(|| writes.get("controlword"));
                if controlword.and_then(as_f64).is_some_and(|v| v != 15.0) {
                    state.stop_sysid(Some("已失能并中止系统辨识".into()));
                } else {
                    return Err("系统辨识扫频进行中, 请先停止再下发运动指令".into());
                }
            }
            if let Some(writes) = params["writes"].as_object() {
                let mut next_mode = state.motion_mode();
                if let Some(mode) = writes.get("rxpdo.mode").or_else(|| writes.get("mode")) {
                    let mode = as_f64(mode)
                        .filter(|m| m.fract() == 0.)
                        .ok_or("控制模式无效")? as i64;
                    if let Some(tchl) = &state.tchl_active {
                        let cur_mit = tchl.mit_mapped || state.motion_mode() == -6;
                        let next_mit = mode == -6;
                        if cur_mit != next_mit && state.disable_available() {
                            return Err(
                                "切换 MIT 模式需要重映射 EtherCAT PDO, 请先失能后再切换".into()
                            );
                        }
                        if next_mit && !tchl.info.mit_supported {
                            return Err("当前 TCHL 驱动器不支持 MIT 控制模式".into());
                        }
                    }
                    if !writes.contains_key("rxpdo.target") && !writes.contains_key("target") {
                        let target = state.neutral_target(mode)?;
                        state.rxpdo_values.insert("target".into(), json!(target));
                    }
                    state.waveform_running = false;
                    state.excitation_shape = "none".into();
                    state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                    state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                    next_mode = mode;
                }
                let target_bounds = state.motion_target_bounds(next_mode);
                let vel_bounds = state.motion_velocity_bounds();
                let effort_bounds = state.motion_effort_bounds();
                let mut sanitized = serde_json::Map::with_capacity(writes.len());
                let mut clamped_any = false;
                for (k, v) in writes {
                    let short = k.strip_prefix("rxpdo.").unwrap_or(k);
                    let bounds = match short {
                        "target" => Some(target_bounds),
                        "velocity_ff" => Some(vel_bounds),
                        "torque_ff" => Some(effort_bounds),
                        _ => None,
                    };
                    if let Some(opt_bounds) = bounds {
                        let raw = as_f64(v)
                            .filter(|n| n.is_finite())
                            .ok_or("运动指令须为有效数值")?;
                        if let Some((lo, hi)) = opt_bounds {
                            let clamped = raw.clamp(lo, hi);
                            let tol = 1e-3 * hi.abs().max(lo.abs()).max(1.0);
                            if (clamped - raw).abs() > tol {
                                clamped_any = true;
                            }
                            sanitized.insert(k.clone(), json!(clamped));
                        } else {
                            sanitized.insert(k.clone(), json!(raw));
                        }
                    } else {
                        sanitized.insert(k.clone(), v.clone());
                    }
                }
                state.apply_declarative_writes(&sanitized);
                if clamped_any {
                    state.push_log(
                        "warn",
                        LogSource::Control,
                        "运动指令超出设备限幅, 已自动钳位至安全范围",
                    );
                }
            }
            if let Some(exc) = params["excitation"].as_object() {
                if let Some(s) = exc.get("shape").and_then(Value::as_str) {
                    state.excitation_shape = s.to_owned();
                }
                if let Some(a) = exc.get("amplitude").and_then(as_f64) {
                    state.excitation_amp = a;
                }
                if let Some(f) = exc.get("frequencyHz").and_then(as_f64) {
                    state.excitation_freq_hz = f.max(0.01);
                }
            }
            if let Some(lbl) = params["log"].as_str().filter(|s| !s.is_empty()) {
                state.push_log("info", LogSource::Control, lbl);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "waveform.set" => {
            let target_bounds = state.motion_target_bounds(state.motion_mode());
            let vel_bounds = state.motion_velocity_bounds();
            let effort_bounds = state.motion_effort_bounds();
            let clamp_wave = |ch: &mut motion::waveform::ParametricWaveChannel,
                              bounds: Option<(f64, f64)>| {
                if let Some((lo, hi)) = bounds {
                    ch.offset = ch.offset.clamp(lo, hi);
                    ch.amplitude = ch.amplitude.clamp(0.0, (hi - lo) * 0.5);
                }
            };
            if let Some(ch_name) = params["channel"].as_str()
                && let Some(patch) = params
                    .get("patch")
                    .and_then(Value::as_object)
                    .or_else(|| params.as_object())
            {
                match ch_name {
                    "target" => {
                        state.wave_target.update_from_json(patch);
                        clamp_wave(&mut state.wave_target, target_bounds);
                    }
                    "velocityFf" | "velocity_ff" => {
                        state.wave_vel_ff.update_from_json(patch);
                        clamp_wave(&mut state.wave_vel_ff, vel_bounds);
                    }
                    "torqueFf" | "torque_ff" => {
                        state.wave_trq_ff.update_from_json(patch);
                        clamp_wave(&mut state.wave_trq_ff, effort_bounds);
                    }
                    _ => {}
                }
            } else {
                if let Some(p) = params["target"].as_object() {
                    state.wave_target.update_from_json(p);
                    clamp_wave(&mut state.wave_target, target_bounds);
                }
                if let Some(p) = params["velocityFf"].as_object() {
                    state.wave_vel_ff.update_from_json(p);
                    clamp_wave(&mut state.wave_vel_ff, vel_bounds);
                }
                if let Some(p) = params["torqueFf"].as_object() {
                    state.wave_trq_ff.update_from_json(p);
                    clamp_wave(&mut state.wave_trq_ff, effort_bounds);
                }
            }
            state.record_waveform_prefs();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "waveform.capture_offset" => state.capture_waveform_offset(params),
        "waveform.toggle" => {
            if !state.connected {
                return Err("尚未连接设备, 无法启动波形激励".into());
            }
            if state.external_device.is_some() {
                return Err("当前设备不支持波形激励".into());
            }
            let want_run = params["running"]
                .as_bool()
                .unwrap_or(!state.waveform_running);
            if want_run {
                if state.gravity_running() {
                    return Err("重力控制进行中, 无法启动波形激励".into());
                }
                if state.sysid_running() {
                    return Err("系统辨识进行中, 无法启动波形激励".into());
                }
                let any_enabled = state.wave_target.shape != "none"
                    || state.wave_vel_ff.shape != "none"
                    || state.wave_trq_ff.shape != "none";
                if !any_enabled {
                    return Err("请至少为\"目标\"或\"前馈\"通道选择一种波形".into());
                }
                state.waveform_started = Instant::now();
                if state.motion_mode() == 1 && state.desired_controlword() == 15 {
                    state.pp_setpoint.request_trigger();
                }
                state.waveform_running = true;
                state.push_log("info", LogSource::Control, "已启动波形激励");
                state.revision += 1;
            } else {
                state.stop_waveform("已停止波形激励")?;
            }
            Ok(state.build_full_state())
        }
        m if m.starts_with("gravity.") => {
            if state.external_device.is_some() {
                return Err("当前设备不支持重力补偿".into());
            }
            gravity::handle(state, method, params)
        }
        m if m.starts_with("sysid.") => {
            if state.external_device.is_some() {
                return Err("当前设备不支持系统辨识".into());
            }
            sysid::handle(state, method, params)
        }
        m if m.starts_with("sound.") || m.starts_with("audio.") => {
            if state.external_device.is_some() {
                return Err("当前设备不支持电机发声".into());
            }
            sound::handle(state, method, params)
        }
        m if m.starts_with("band.") => {
            if state.external_device.is_some() {
                return Err("当前设备不支持电机乐队".into());
            }
            band::handle(state, method, params)
        }
        m if m.starts_with("acoustic.") => {
            if state.external_device.is_some() {
                return Err("当前设备不支持声学辨识".into());
            }
            acoustic::handle(state, method, params)
        }
        "sdo.write" | "sdo.read" | "sdo.save" | "sdo.restore" => {
            if method == "sdo.save" && !state.device_capabilities().can_sdo_save {
                return Err("当前设备不支持参数掉电保存".into());
            }
            if method == "sdo.restore" && !state.device_capabilities().can_sdo_restore {
                return Err("当前设备不支持恢复出厂默认值".into());
            }
            if !state.connected {
                return Err("尚未连接设备, 无法操作 SDO".into());
            }
            if method == "sdo.write"
                && state.huayan_active.is_some()
                && let Some(key) = params["key"].as_str()
                && ethercat_huayan::catalog::is_virtual_scaling_key(key)
            {
                let value = as_f64(&params["value"])
                    .filter(|v| v.is_finite())
                    .ok_or("参数须为有效数值")?;
                state.apply_huayan_virtual_sdo(key, value, params["silent"] == true)?;
                return Ok(state.build_full_state());
            }
            if sdo::guarded_write(params) {
                return Err("当前接口不支持在线调参, 请重新连接设备".into());
            }
            if state.has_canfd_pdo() || state.has_seqlock_mailbox() || state.has_ethercat_pdo() {
                return Err("当前接口不支持直接访问 SDO 对象".into());
            }
            if method == "sdo.write" {
                let key = params["key"].as_str().ok_or("缺少 SDO key")?;
                let entry = state.profile.find_sdo(key).ok_or("未知 SDO 参数")?;
                let raw = &params["value"];
                let parsed = entry.parse_input_value(
                    &raw.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| raw.to_string()),
                )?;
                let mut io = state.try_open_hardware_io(&[entry])?;
                io.write_entry(entry, parsed, "rtlink-daemon")?;
                let actual = io.read_entry(entry)?;
                let entry_key = entry.key().to_owned();
                state.sdo.confirmed_objects.insert(entry_key.clone());
                state
                    .sdo_values
                    .insert(entry_key.clone(), entry.format_value(actual));
                state.disarm_if_sensorless_switch_disabled(&entry_key);
            } else if method == "sdo.read" {
                let refs: Vec<_> = state
                    .profile
                    .sdo
                    .iter()
                    .filter(|e| e.writable && !e.hidden)
                    .collect();
                if refs.is_empty() {
                    return Err("设备描述中没有可调参数".into());
                }
                let mut io = state.try_open_hardware_io(&refs)?;
                let mut values = BTreeMap::new();
                let mut failure = None;
                for entry in refs {
                    match io.read_entry(entry) {
                        Ok(value) => {
                            values.insert(entry.key().to_owned(), entry.format_value(value));
                        }
                        Err(e) => failure = Some(e),
                    }
                }
                state.sdo.confirmed_objects = values.keys().cloned().collect();
                state.sdo.generation = state.sdo.generation.wrapping_add(1);
                if values.is_empty() {
                    return Err(failure.unwrap_or_else(|| "未读取到可调参数".into()));
                }
                state.sdo_values.extend(values);
                state.sync_tuning_pdo_from_sdo();
            } else {
                return Err("此接口未提供持久化或恢复默认值操作".into());
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "workflow.start" => {
            if !state.connected {
                return Err("尚未连接设备, 无法启动校准或辨识流程".into());
            }
            if state.external_device.is_some() {
                return Err("当前设备不支持校准流程".into());
            }
            if state.gravity_running() {
                return Err("重力控制进行中, 无法启动校准流程".into());
            }
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            let variant_id = params["variant"].as_str().filter(|s| !s.is_empty());
            state.start_workflow(wf_id, variant_id)?;
            Ok(state.build_full_state())
        }
        "workflow.confirm" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            let title = state.confirm_workflow(wf_id)?;
            Ok(json!({
                "ok": true,
                "title": title,
                "state": state.build_full_state()
            }))
        }
        "workflow.discard" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            state.discard_workflow(wf_id);
            Ok(state.build_full_state())
        }
        "logs.clear" => {
            state.clear_logs();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "device.load_description" => {
            let (prof, path_opt, background) = parse_profile_description(params)?;
            Ok(finish_load_description(
                state, prof, path_opt, background, None,
            ))
        }
        "pdo.inject" => {
            let t = params["t"]
                .as_f64()
                .unwrap_or_else(|| state.started.elapsed().as_secs_f64());
            if let Some(conn) = params["connected"].as_bool()
                && state.connected != conn
            {
                state.connected = conn;
                state.revision += 1;
            }
            if let Some(tx_obj) = params["txpdo"].as_object() {
                for (k, v) in tx_obj {
                    if let Some(f) = as_f64(v) {
                        state.txpdo_values.insert(k.clone(), f);
                    }
                }
            }
            if let Some(sdo_obj) = params["sdo"].as_object() {
                for (k, v) in sdo_obj {
                    state.sdo_values.insert(k.clone(), v.clone());
                }
            }
            state.push_frame_to_rtscope(t);
            state.poll_workflows();
            Ok(json!({ "ok": true }))
        }
        "diagnostics.profiling" => {
            let mut doc = state.diagnostics.profiling_snapshot();
            doc["connected"] = json!(state.connected);
            Ok(doc)
        }
        "diagnostics.events" => {
            let domain = params["domain"].as_str();
            let mut doc = state.diagnostics.event_log_snapshot(domain);
            doc["connected"] = json!(state.connected);
            Ok(doc)
        }
        "diagnostics.reset_profiling" => {
            if !state.connected {
                return Err("设备未连接, 无法重置模块耗时统计".into());
            }
            state.diagnostics.queue_reset(1);
            Ok(json!({"ok": true}))
        }
        "diagnostics.clear_event_log" => {
            if !state.connected {
                return Err("设备未连接, 无法清空固件运行事件".into());
            }
            state.diagnostics.queue_reset(2);
            Ok(json!({"ok": true}))
        }
        "device.pause_keepalive" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            let pause_ms = params["pauseMs"].as_u64().unwrap_or(320).clamp(50, 2000);
            state.keepalive_paused_until = Some(Instant::now() + Duration::from_millis(pause_ms));
            Ok(json!({
                "ok": true,
                "pauseMs": pause_ms,
                "timeoutCount": state.comm_timeout_count,
            }))
        }
        "bench.configure" => {
            if state.transport == "virtual" {
                let _ = state.ensure_virtual_device();
            }
            state
                .bench
                .configure(&state.transport, &state.virtual_device, params)
        }
        "bench.apply_load" => {
            if !state.connected {
                return Err("尚未连接被测设备".into());
            }
            state
                .bench
                .apply_load(&state.transport, &state.virtual_device, params)
        }
        "bench.sample" => {
            if !state.connected {
                return Err("尚未连接被测设备".into());
            }
            let now_s = state.started.elapsed().as_secs_f64();
            state.bench.sample(
                &state.transport,
                &state.virtual_device,
                &state.txpdo_values,
                now_s,
            )
        }
        "bench.release" => {
            state.bench.release_all(&state.virtual_device);
            Ok(json!({"ok": true}))
        }
        "test.virtual_state" => {
            let dev = state.ensure_virtual_device()?;
            Ok(dev.snapshot())
        }
        "test.virtual_config" => {
            let dev = state.ensure_virtual_device()?;
            dev.configure(params);
            Ok(dev.snapshot())
        }
        "test.inject_fault" => {
            let dev = state.ensure_virtual_device()?;
            let bits = params["faultBits"]
                .as_u64()
                .or_else(|| {
                    params["faultBits"]
                        .as_str()
                        .and_then(|s| parse_hex_or_u32(s, "faultBits").ok().map(u64::from))
                })
                .unwrap_or(2) as u32;
            let code = params["errorCode"]
                .as_u64()
                .or_else(|| {
                    params["errorCode"]
                        .as_str()
                        .and_then(|s| parse_hex_or_u32(s, "errorCode").ok().map(u64::from))
                })
                .unwrap_or(0x0202) as u16;
            let persistent = params["persistent"].as_bool().unwrap_or(false);
            dev.inject_fault(bits, code, persistent);
            state.push_log(
                "warn",
                LogSource::Device,
                format!(
                    "虚拟执行器注入故障 0x{bits:08X} (error=0x{code:04X}, persistent={persistent})"
                ),
            );
            state.revision += 1;
            Ok(dev.snapshot())
        }
        "test.clear_condition" => {
            let dev = state.ensure_virtual_device()?;
            let bits = params.get("faultBits").and_then(|v| {
                v.as_u64().map(|n| n as u32).or_else(|| {
                    v.as_str()
                        .and_then(|s| parse_hex_or_u32(s, "faultBits").ok())
                })
            });
            dev.clear_condition(bits);
            state.push_log("info", LogSource::Device, "虚拟执行器已清除持久故障条件");
            state.revision += 1;
            Ok(dev.snapshot())
        }
        "test.virtual_reboot" => {
            let dev = state.ensure_virtual_device()?;
            state.reset_link_commands();
            state.sdo.reset();
            state.last_mbox_feedback = None;
            state.mbox_storage_busy = false;
            dev.reboot();
            state.started = Instant::now();
            state.pending_scope_rows.clear();
            state.send_to_rtscope("scope.configure", json!({"action": "clear"}));
            state.push_log("info", LogSource::Device, "虚拟执行器已执行掉电重启");
            state.revision += 1;
            Ok(dev.snapshot())
        }
        _ => Err(format!("不支持的通信服务操作: {method}")),
    })();

    match result {
        Ok(val) => {
            if method.starts_with("sdo.") {
                state.record_parameters(method, &val);
            }
            Ok(val)
        }
        Err(err) => {
            if state.device_session.is_some() {
                state.push_log("error", LogSource::from_action(method), &err);
                if !state.connected {
                    state.finish_records();
                }
            }
            Err(err)
        }
    }
}
