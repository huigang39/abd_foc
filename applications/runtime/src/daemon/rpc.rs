mod gravity;
mod midi;

use super::*;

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
        "conn.reboot" | "control.zero" | "workflow.start" | "sdo.restore_defaults"
    ) && (state.disable_available()
        || state.rxpdo_values.get("controlword").and_then(as_f64) == Some(15.))
    {
        return Err("需要先失能".into());
    }
    if matches!(method, "control.write" | "workflow.start")
        && (!state.motion_ready(Instant::now())
            || (method == "control.write"
                && (!state.is_drive_enabled()
                    || state.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.))))
    {
        return Err("设备反馈无效或有其他运动任务, 未执行".into());
    }
    if (method == "waveform.toggle"
        && p["expectedRunning"].as_bool() != Some(state.waveform_running))
        || (method == "midi.toggle_play"
            && p["expectedPlaying"].as_bool() != Some(state.midi.playing && !state.midi.paused))
        || (method == "gravity.toggle_comp"
            && p["expectedCompensating"].as_bool() != Some(state.gravity.compensating()))
    {
        return Err("执行状态已变化, 未切换".into());
    }
    Ok(())
}
pub fn handle_rpc_request(state: &mut RtlinkDaemonState, req: &Value) -> Value {
    handle_with_progress(state, req, &|_| {})
}

pub(super) fn handle_with_progress(
    state: &mut RtlinkDaemonState,
    req: &Value,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);
    if let Err(err) = check_assistant_context(state, method, params) {
        return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":err}});
    }

    let result: Result<Value, String> = (|| match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": actuator_model::status::RTLINK_PROTOCOL_VERSION,
            "jlinkLibrary": rtlink_transport::jlink::jlink_library(),
            "jlinkExecutable": rtlink_transport::jlink::jlink_executable(),
            "jlinkVersion": rtlink_transport::jlink::jlink_version(),
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "state.get" | "state.full" => Ok(state.build_full_state()),
        "state.fast" => Ok(state.build_fast_state()),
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
        | "midi.toggle_play"
        | "midi.live_note"
        | "audio.toggle_play"
        | "audio.mic_toggle"
        | "waveform.toggle"
        | "control.set_sensorless"
        | "control.set_torque_loop"
        | "control.tune"
            if state.jog_deadline.is_some() =>
        {
            Err("限时试转尚未结束, 请先失能".into())
        }
        "conn.set"
        | "conn.toggle_enable"
        | "control.zero"
        | "control.set_sensorless"
        | "control.set_torque_loop"
        | "control.tune"
        | "workflow.start"
        | "gravity.start_id"
        | "gravity.toggle_comp"
        | "midi.toggle_play"
        | "midi.live_note"
        | "audio.toggle_play"
        | "audio.mic_toggle"
        | "waveform.toggle"
        | "conn.reboot"
        | "conn.reset"
        | "conn.flash"
        | "conn.erase_backup"
            if state.fault_reset.is_some() =>
        {
            Err("正在清除故障, 请等待设备确认".into())
        }
        m if state.fault_reset.is_some() && m.starts_with("sdo.") && m != "sdo.refresh" => {
            Err("正在清除故障, 请等待设备确认".into())
        }
        "control.write" if state.fault_reset.is_some() => {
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
        "conn.set" => {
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
                state.parameters.reset();
            }
            if let Some(t) = params["transport"].as_str() {
                state.transport = t.to_owned();
                state.transport_user_set = true;
                state.ethercat_pdo_unsupported = false;
            }
            if let Some(p) = params["jlinkProbe"].as_str() {
                state.jlink_probe = p.to_owned();
            }
            if let Some(d) = params["jlinkDevice"].as_str() {
                state.jlink_device = d.to_owned();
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
                            } else {
                                mailbox_hss::fallback_verified_swd_speed(
                                    &mut link,
                                    mbox_base,
                                    spec,
                                    prev_speed.min(speed),
                                )
                                .unwrap_or(prev_speed)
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
                                    "jlink",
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
                    let best = mailbox_hss::negotiate_best_swd_speed(
                        &mut link,
                        mbox_base,
                        &spec,
                        state.jlink_speed_khz,
                        ceiling,
                    );
                    state.jlink_speed_khz = best;
                    state.sync_mailbox_after_swd_change(&link);
                    state.live_jlink = Some(link);
                }
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "conn.disconnect"
            if params.get("expectedSessionId").is_some()
                && (state.disable_available()
                    || state.jog_deadline.is_some()
                    || state.device_session.as_ref().map(|s| s.id)
                        != params["expectedSessionId"].as_i64()) =>
        {
            Err("设备状态已变化, 请先失能并重新确认".into())
        }
        "conn.disconnect" if !state.connected => Ok(state.build_fast_state()),
        "conn.connect" if state.connected => Ok(state.build_fast_state()),
        "conn.toggle" | "conn.connect" | "conn.disconnect" => {
            let was_connected = state.connected;
            if !was_connected {
                state.begin_records(&params["deviceSn"])?;
                state.reset_gravity_session();
            }
            let mut notice = Value::Null;
            if state.connected {
                state.end_link();
                state.mbox_release_requested = true;
                let mut live = state.live_jlink.take();
                state.release_jlink(&mut live);
                let mut live_ecat = state.live_ethercat.take();
                state.close_ethercat_session(&mut live_ecat);
                state.push_log("info", "connect", "已断开设备连接");
            } else if state.transport == "virtual" {
                let dev = state.ensure_virtual_device()?;
                if let Err(e) = state.begin_jlink_session(
                    |addr, out| dev.read(addr, out),
                    |addr, data| dev.write(addr, data),
                ) {
                    state.finish_records();
                    return Err(e);
                }
                state.push_log(
                    "info",
                    "connect",
                    "已连接虚拟执行器 (内存环回 · Seqlock-v4)",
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
                    if state.has_seqlock_mailbox() {
                        state.shared_jlink = Some(shared);
                    }
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已接入现有 J-Link 连接 ({}, {} kHz)",
                            state.jlink_device, state.jlink_speed_khz
                        ),
                    );
                } else if let Some(serial) = probe_opt {
                    if state.jlink_device.trim().is_empty() {
                        let msg = "请先在\"连接设置\"中填写目标芯片型号";
                        state.push_log("warn", "connect", msg);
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
                                if let Err(e) = state.begin_jlink_session(
                                    |addr, out| probe_jl.read(addr, out),
                                    |addr, data| probe_jl.write(addr, data),
                                ) {
                                    state.finish_records();
                                    return Err(e);
                                }
                                let mut effective_khz =
                                    probe_jl.actual_speed_khz().unwrap_or(tuned_khz);
                                if !state.jlink_speed_user_set
                                    && let (Some(mbox_base), Some(spec)) = (
                                        state.profile.mailbox_base_address(),
                                        state.profile.connection.mailbox.clone(),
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
                                    state.sync_mailbox_after_swd_change(&probe_jl);
                                }
                                if state.has_seqlock_mailbox() {
                                    state.live_jlink = Some(probe_jl);
                                }
                                state.jlink_speed_khz = effective_khz;
                                state.push_log(
                                    "info",
                                    "connect",
                                    format!(
                                        "已连接 J-Link (S/N {serial} · {} @ {} kHz)",
                                        state.jlink_device, state.jlink_speed_khz
                                    ),
                                );
                            }
                            Err(e) => {
                                let msg = format!("无法连接目标芯片 ({}): {e}", state.jlink_device);
                                state.push_log("warn", "connect", &msg);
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
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未检测到 J-Link 调试器", "detail": msg});
                }
            } else if state.transport == "canfd" {
                if state.canfd_adapter.trim().is_empty() {
                    state.refresh_canfd_adapters();
                }
                if state.canfd_adapter.trim().is_empty() {
                    let msg = "未检测到 CAN-FD 适配器, 请检查 USB 连接与驱动";
                    state.push_log("warn", "connect", msg);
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
                            let lbl = probe_ch.info.label.clone();
                            drop(probe_ch);
                            state.connected = true;
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope("scope.clear", json!({}));
                            state.push_log(
                                "info",
                                "connect",
                                format!(
                                    "已连接 CAN-FD ({lbl} · {}M/{}M · 节点 #{})",
                                    state.canfd_nominal_bps / 1_000_000,
                                    state.canfd_data_bps / 1_000_000,
                                    state.canfd_node_id
                                ),
                            );
                        }
                        Err(e) => {
                            state.push_log("warn", "connect", format!("连接 CAN-FD 失败: {e}"));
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
                        "connect",
                        format!("已接入现有 EtherCAT 共享会话 (网卡 {nic_lbl}{slave_lbl})"),
                    );
                } else if state.ethercat_nic.trim().is_empty() {
                    let msg = "请先在\"连接设置\"面板选择有线网卡接口";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未选择有线网卡", "detail": msg});
                } else {
                    let mut stale = state.live_ethercat.take();
                    state.close_ethercat_session(&mut stale);
                    state.ethercat_pdo_unsupported = false;
                    match state.open_ethercat_session() {
                        Ok(session_opt) => {
                            state.live_ethercat = session_opt;
                            state.connected = true;
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope("scope.clear", json!({}));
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
                                "connect",
                                format!("已连接 EtherCAT (网卡 {nic_lbl}{slave_lbl})"),
                            );
                        }
                        Err(e) => {
                            state.push_log("warn", "connect", format!("连接 EtherCAT 失败: {e}"));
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
            Ok(json!({
                "connected": state.connected,
                "notice": notice,
                "state": state.build_full_state()
            }))
        }
        "control.enable_neutral" | "control.jog" => {
            state.guarded_motion(method, params)?;
            Ok(state.build_fast_state())
        }
        "conn.toggle_enable" | "conn.disable" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            if let Some(id) = params.get("expectedSessionId")
                && state.device_session.as_ref().map(|s| s.id)
                    != Some(id.as_i64().ok_or("设备会话无效")?)
            {
                return Err("设备已切换, 请重新确认".into());
            }
            let mut writes = serde_json::Map::new();
            if method == "conn.disable" || state.disable_available() {
                state.jog_deadline = None;
                state.waveform_running = false;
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
                writes.insert("rxpdo.controlword".into(), json!(6));
                if let Ok(target) = state.neutral_target(state.motion_mode()) {
                    writes.insert("rxpdo.target".into(), json!(target));
                }
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "下发失能指令 (0x06)");
            } else {
                let mode = state.motion_mode();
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
                state.push_log("info", "control", "下发使能指令 (0x0F)");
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
        "conn.refresh_adapters" => {
            state.network_adapters = HardwareOptions::network_list();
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
                "ethercat",
                format!("已刷新有线网卡列表 (检测到 {count} 张网卡)"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.scan_slaves" => {
            if state.ethercat_nic.trim().is_empty() {
                if state.network_adapters.is_empty() {
                    state.network_adapters = HardwareOptions::network_list();
                }
                state.auto_select_ethercat_nic();
            }
            if state.ethercat_nic.trim().is_empty() {
                return Err("请先选择有线网卡接口, 再扫描从站".into());
            }
            let count = if state.connected && state.ethercat_pdo_active {
                state.scanned_slaves.len()
            } else {
                state.scan_ethercat_slaves()?
            };
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.refresh_canfd" => {
            let count = if state.connected && state.transport == "canfd" {
                state.canfd_adapters.len()
            } else {
                state.refresh_canfd_adapters()
            };
            state.push_log(
                "info",
                "canfd",
                format!("已刷新 CAN-FD 适配器列表 (检测到 {count} 个通道)"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.scan_canfd_nodes" => {
            let count = if state.connected && state.transport == "canfd" {
                state.canfd_scan_requested = true;
                state.canfd_nodes.len()
            } else {
                state.scan_canfd_bus_disconnected()?
            };
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.refresh_probes" => {
            let serials = list_probes();
            state.probe_serials.clone_from(&serials);
            let count = serials.len();
            if (state.jlink_probe.is_empty()
                || state.jlink_probe == "auto"
                || !serials.iter().any(|s| s.to_string() == state.jlink_probe))
                && let Some(first) = serials.first()
            {
                state.jlink_probe = first.to_string();
            }
            state.push_log(
                "info",
                "jlink",
                format!("已刷新调试器列表 (检测到 {count} 台 J-Link)"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.clear_fault" => {
            state.begin_fault_reset(None)?;
            Ok(json!({"pending":true,"state":state.build_full_state()}))
        }
        "conn.reboot" | "conn.reset" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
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
                state.push_log("info", "control", "已发送从站重启与复位指令");
            }
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "conn.flash" => programming::flash(state, params, progress),
        "conn.erase_backup" => programming::erase_backup(state, params, progress),
        "control.zero" => {
            state.reset_target(params)?;
            Ok(state.build_full_state())
        }
        "control.set_sensorless" => {
            state.set_sensorless(params)?;
            Ok(state.build_fast_state())
        }
        "control.set_torque_loop" => {
            state.set_torque_loop(params)?;
            Ok(state.build_fast_state())
        }
        "control.tune" => {
            state.apply_pdo_tuning_rpc(params)?;
            Ok(state.build_full_state())
        }
        "control.write" => {
            if !state.connected {
                return Err("尚未连接关节设备, 无法下发控制指令".into());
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
            if let Some(writes) = params["writes"].as_object() {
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
                }
                let mode_changed = writes.contains_key("rxpdo.mode") || writes.contains_key("mode");
                state.apply_declarative_writes(writes);
                if mode_changed {
                    state.reconcile_sensorless(true);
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
                state.push_log("info", "control", lbl);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "waveform.set" => {
            if let Some(ch_name) = params["channel"].as_str()
                && let Some(patch) = params
                    .get("patch")
                    .and_then(Value::as_object)
                    .or_else(|| params.as_object())
            {
                match ch_name {
                    "target" => state.wave_target.update_from_json(patch),
                    "velocityFf" | "velocity_ff" => state.wave_vel_ff.update_from_json(patch),
                    "torqueFf" | "torque_ff" => state.wave_trq_ff.update_from_json(patch),
                    _ => {}
                }
            } else {
                if let Some(p) = params["target"].as_object() {
                    state.wave_target.update_from_json(p);
                }
                if let Some(p) = params["velocityFf"].as_object() {
                    state.wave_vel_ff.update_from_json(p);
                }
                if let Some(p) = params["torqueFf"].as_object() {
                    state.wave_trq_ff.update_from_json(p);
                }
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "waveform.toggle" => {
            if !state.connected {
                return Err("尚未连接关节设备, 无法启动波形激励".into());
            }
            let want_run = params["running"]
                .as_bool()
                .unwrap_or(!state.waveform_running);
            if want_run {
                if state.gravity_running() {
                    return Err("重力控制进行中, 无法启动波形激励".into());
                }
                let any_enabled = state.wave_target.shape != "none"
                    || state.wave_vel_ff.shape != "none"
                    || state.wave_trq_ff.shape != "none";
                if !any_enabled {
                    return Err("请至少为\"目标\"或\"前馈\"通道选择一种波形".into());
                }
                state.waveform_started = Instant::now();
                state.pp_hold = Default::default();
                state.waveform_running = true;
                state.push_log("info", "waveform", "已启动波形激励");
            } else {
                let mode = state.motion_mode();
                if state.waveform_running && state.active_motion_catalog().position_target(mode) {
                    match state.neutral_target(mode) {
                        Ok(position) => state.apply_neutral_target(mode, position, false),
                        Err(reason) => {
                            state.waveform_running = false;
                            state.excitation_shape = "none".into();
                            let disable = json!({"rxpdo.controlword":6,"rxpdo.velocity_ff":0.,"rxpdo.torque_ff":0.});
                            state.apply_declarative_writes(disable.as_object().unwrap());
                            state.revision += 1;
                            return Err(format!("{reason}, 已停止波形并请求失能"));
                        }
                    }
                    state.motion_reset_revision = state.revision + 1;
                }
                state.waveform_running = false;
                state.push_log("info", "waveform", "已停止波形激励");
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        m if m.starts_with("gravity.") => gravity::handle(state, method, params),
        m if m.starts_with("midi.") || m.starts_with("audio.") => {
            midi::handle(state, method, params)
        }
        "sdo.write" | "sdo.refresh" | "sdo.save_flash" | "sdo.restore_defaults" => {
            if !state.connected {
                return Err("尚未连接关节设备, 无法操作 SDO".into());
            }
            if method == "sdo.write" && parameters::guarded_write(params) {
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
                state
                    .parameters
                    .confirmed_objects
                    .insert(entry.key().to_owned());
                state
                    .sdo_values
                    .insert(entry.key().to_owned(), entry.format_value(actual));
            } else if method == "sdo.refresh" {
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
                state.parameters.confirmed_objects = values.keys().cloned().collect();
                state.parameters.generation = state.parameters.generation.wrapping_add(1);
                if values.is_empty() {
                    return Err(failure.unwrap_or_else(|| "未读取到可调参数".into()));
                }
                state.sdo_values.extend(values);
            } else {
                return Err("此接口未提供持久化或恢复默认值操作".into());
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "workflow.start" => {
            if !state.connected {
                return Err("尚未连接关节设备, 无法启动校准或辨识流程".into());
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
                return Err("尚未连接关节设备".into());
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
                return Err("尚未连接关节设备".into());
            }
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            state.discard_workflow(wf_id);
            Ok(state.build_full_state())
        }
        "logs.clear" => {
            state.logs.clear();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "profile.load" => match params["path"].as_str() {
            Some(p) => {
                let path = Path::new(p);
                let background = params["background"].as_bool() == Some(true);
                if background {
                    let prof = DeviceProfile::load_from_path(path)?;
                    if !state.should_skip_background_profile(&prof, Some(path)) {
                        state.apply_profile(prof, Some(path.to_path_buf()));
                    }
                    Ok(state.build_full_state())
                } else {
                    state
                        .load_profile_file(path)
                        .map(|()| state.build_full_state())
                }
            }
            None => Err("缺少文件路径参数".into()),
        },
        "profile.apply" => {
            let background = params["background"].as_bool() == Some(true);
            let prof_val = params
                .get("profile")
                .cloned()
                .unwrap_or_else(|| params.clone());
            match serde_json::from_value::<DeviceProfile>(prof_val) {
                Ok(prof) => {
                    if !background || !state.should_skip_background_profile(&prof, None) {
                        state.apply_profile(prof, None);
                    }
                    Ok(state.build_full_state())
                }
                Err(e) => Err(format!("解析设备描述配置失败: {e}")),
            }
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
        "cli.sdo_list" => Ok(json!({
            "profile": state.profile.name,
            "sdo": state.sdo_values
        })),
        "cli.sdo_write" => {
            let caller = CallerIdentity::new(params["caller"].as_str().unwrap_or("rtlink-cli"));
            let key = params["key"].as_str().unwrap_or("");
            let val = params.get("value").cloned().unwrap_or(Value::Null);
            let mut map = serde_json::Map::new();
            map.insert(format!("sdo.{key}"), val.clone());
            state.apply_declarative_writes(&map);
            let warn = share::concurrent_write_warning(
                &caller,
                &share::WriteOp::WriteMemory {
                    address: 0,
                    bytes: vec![0; 4],
                },
            );
            state.push_log("info", "cli-share", format!("{warn} -> {key}={val}"));
            state.revision += 1;
            Ok(json!({"ok": true, "key": key, "value": val}))
        }
        "cli.pdo_snapshot" => Ok(json!({
            "profile": state.profile.name,
            "txpdo": state.txpdo_values,
            "rxpdo": state.rxpdo_values
        })),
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
                .unwrap_or(0x2310) as u16;
            let persistent = params["persistent"].as_bool().unwrap_or(false);
            dev.inject_fault(bits, code, persistent);
            state.push_log(
                "warn",
                "virtual-test",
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
            state.push_log("info", "virtual-test", "虚拟执行器已清除持久故障条件");
            state.revision += 1;
            Ok(dev.snapshot())
        }
        "test.virtual_reboot" => {
            let dev = state.ensure_virtual_device()?;
            state.reset_link_commands();
            state.parameters.reset();
            state.last_mbox_feedback = None;
            state.mbox_storage_busy = false;
            dev.reboot();
            state.started = Instant::now();
            state.pending_scope_rows.clear();
            state.send_to_rtscope("scope.clear", json!({}));
            state.push_log("info", "virtual-test", "虚拟执行器已执行掉电重启");
            state.revision += 1;
            Ok(dev.snapshot())
        }
        _ => Err(format!("不支持的通信服务方法: {method}")),
    })();

    match result {
        Ok(val) => {
            if method.starts_with("sdo.") {
                state.record_parameters(method, &val);
            }
            let mut response = json!({"jsonrpc": "2.0", "id": id});
            response["result"] = val;
            response
        }
        Err(err) => {
            if state.device_session.is_some() {
                state.push_log("error", method, &err);
                if !state.connected {
                    state.finish_records();
                }
            }
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}})
        }
    }
}
