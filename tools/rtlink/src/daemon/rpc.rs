use super::*;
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

    let result: Result<Value, String> = (|| match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 5,
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "state.get" | "state.full" => Ok(state.build_full_state()),
        "state.fast" => Ok(state.build_fast_state()),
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
                state.jlink_mode = norm.to_owned();
            }
            if let Some(spd) = as_f64(&params["jlinkSpeedKhz"]) {
                let speed = (spd.round() as u32).clamp(100, 50_000);
                if state.connected
                    && state.transport == "jlink"
                    && speed != state.jlink_speed_khz
                    && let Some(link) = state.live_jlink.as_mut()
                {
                    link.set_speed_khz(speed)?;
                }
                state.jlink_speed_khz = speed;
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
            if let Some(nic) = params["ethercatNic"].as_str() {
                let changed = state.ethercat_nic != nic;
                state.ethercat_nic = nic.to_owned();
                if changed && !state.connected && !nic.trim().is_empty() {
                    let _ = state.scan_ethercat_slaves();
                }
            }
            if let Some(slv) = as_f64(&params["ethercatSlave"]) {
                state.ethercat_slave = (slv.round() as u16).clamp(1, 255);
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
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "conn.disconnect" if !state.connected => Ok(state.build_fast_state()),
        "conn.toggle" | "conn.disconnect" => {
            let mut notice = Value::Null;
            if state.connected {
                state.connected = false;
                state.parameters.reset();
                state.actual_sample_hz = 0.0;
                state.sample_window_count = 0;
                state.mbox_release_requested = true;
                let mut live = state.live_jlink.take();
                state.release_jlink(&mut live);
                state.waveform_running = false;
                state.gravity.id_runner = None;
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                state.midi.stop();
                state.workflow_states.clear();
                state.workflow_active_variant.clear();
                state.workflow_scatter.clear();
                state.diag_poller.reset();
                state.pending_flag_pulses.clear();
                state.pending_ctrl_pulses.clear();
                state.push_log("info", "connect", "已断开设备连接");
            } else if state.transport == "jlink" {
                let selected = state.jlink_probe.parse::<u32>().ok();
                if selected.is_none_or(|serial| !state.probe_serials.contains(&serial)) {
                    state.probe_serials = list_probes();
                }
                let probe_opt = selected.or_else(|| state.probe_serials.first().copied());
                let has_shared = crate::session_share::find_jlink_session(probe_opt)
                    .ok()
                    .flatten()
                    .is_some();
                if has_shared {
                    state.connected = true;
                    state.pending_scope_rows.clear();
                    state.send_to_rtscope("scope.clear", json!({}));
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已接入现有 J-Link 连接（{}，{} kHz）",
                            state.jlink_device, state.jlink_speed_khz
                        ),
                    );
                } else if let Some(serial) = probe_opt {
                    if state.jlink_device.trim().is_empty() {
                        let msg = "请先在「连接设置」中填写目标芯片型号";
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
                            Ok((probe_jl, tuned_khz)) => {
                                if state.has_seqlock_mailbox() {
                                    state.live_jlink = Some(probe_jl);
                                }
                                state.last_hw_error_at = None;
                                state.mbox_release_requested = false;
                                state.jlink_speed_khz = tuned_khz;
                                state.connected = true;
                                state.pending_scope_rows.clear();
                                state.send_to_rtscope("scope.clear", json!({}));
                                state.push_log(
                                    "info",
                                    "connect",
                                    format!(
                                        "已连接 J-Link (S/N {serial} · {} @ {} KHz)",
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
                    let msg = "未检测到 J-Link 探针，请检查 USB 连接与目标板供电";
                    state.push_log("warn", "connect", msg);
                    notice =
                        json!({"tone": "warning", "title": "未检测到 J-Link 探针", "detail": msg});
                }
            } else if state.transport == "canfd" {
                if state.canfd_adapter.trim().is_empty() {
                    state.refresh_canfd_adapters();
                }
                if state.canfd_adapter.trim().is_empty() {
                    let msg = "未检测到 CAN-FD 适配器，请检查 USB 连接与驱动";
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
                let has_shared = crate::session_share::find_ethercat_session_any(
                    (!state.ethercat_nic.is_empty()).then_some(state.ethercat_nic.as_str()),
                )
                .ok()
                .flatten()
                .is_some();
                if has_shared || !state.ethercat_nic.trim().is_empty() {
                    state.connected = true;
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已连接 EtherCAT (网卡 {} · 从站 #{})",
                            state.ethercat_nic, state.ethercat_slave
                        ),
                    );
                } else {
                    let msg = "请先在「连接设置」面板选择专用网卡接口";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未选择专用网卡", "detail": msg});
                }
            }
            state.revision += 1;
            Ok(json!({
                "connected": state.connected,
                "notice": notice,
                "state": state.build_full_state()
            }))
        }
        "conn.toggle_enable" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            let mut writes = serde_json::Map::new();
            if state.is_drive_enabled() {
                state.waveform_running = false;
                state.gravity.id_runner = None;
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                writes.insert("rxpdo.controlword".into(), json!(6));
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "下发失能停机指令");
            } else {
                writes.insert("rxpdo.controlword".into(), json!(15));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "下发使能指令 (0x0F)");
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "conn.refresh_adapters" => {
            state.network_adapters = HardwareOptions::network_list();
            let count = state.network_adapters.len();
            if !state
                .network_adapters
                .iter()
                .any(|nic| nic["value"] == state.ethercat_nic)
                && let Some(id) = state
                    .network_adapters
                    .first()
                    .and_then(|v| v["value"].as_str())
            {
                state.ethercat_nic = id.to_owned();
            }
            state.push_log(
                "info",
                "ethercat",
                format!("已刷新有线网卡列表（检测到 {count} 张网卡）"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.scan_slaves" => {
            if state.ethercat_nic.trim().is_empty() {
                return Err("请先选择有线网卡接口，再扫描从站".into());
            }
            let count = state.scan_ethercat_slaves()?;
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
                format!("已刷新 CAN-FD 适配器列表（检测到 {count} 个通道）"),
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
                format!("已刷新探针列表（检测到 {count} 台 J-Link）"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.clear_fault" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            state.waveform_running = false;
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.midi.stop();
            if state.has_seqlock_mailbox() {
                state.pending_ctrl_pulses.push_back(128);
                state.pending_ctrl_pulses.push_back(128);
                state.pending_ctrl_pulses.push_back(6);
                state.rxpdo_values.insert("controlword".into(), json!(6));
                state.rxpdo_values.insert("target".into(), json!(0.0));
                state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            } else {
                let mut writes = serde_json::Map::new();
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                writes.insert("rxpdo.controlword".into(), json!(128));
                state.apply_declarative_writes(&writes);
                let mut writes_zero = serde_json::Map::new();
                writes_zero.insert("rxpdo.controlword".into(), json!(6));
                state.apply_declarative_writes(&writes_zero);
            }
            state.txpdo_values.insert("fault_bits".into(), 0.0);
            state.push_log("info", "control", "已发送清除故障指令");
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "conn.reboot" | "conn.reset" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            state.rxpdo_values.insert("controlword".into(), json!(6));
            state.rxpdo_values.insert("target".into(), json!(0.0));
            state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            state.excitation_shape = "none".into();
            state.waveform_running = false;
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.midi.stop();
            for phase in state.workflow_states.values_mut() {
                *phase = WorkflowPhase::Idle;
            }
            state.txpdo_values.insert("fault_bits".into(), 0.0);
            if matches!(state.transport.as_str(), "jlink" | "canfd") {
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
        "conn.flash" => {
            progress("[准备] 检查固件与烧录配置");
            if state.connected {
                return Err("请先断开设备在线连接，再执行固件烧录".into());
            }
            let mut target_fw = if let Some(p) = params["path"].as_str().filter(|s| !s.is_empty()) {
                state.firmware_file = p.to_owned();
                p.to_owned()
            } else if !state.firmware_file.trim().is_empty() {
                state.firmware_file.clone()
            } else {
                state.elf_path.clone()
            };
            if Path::new(&target_fw)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
                && let Some(dir) = Path::new(&target_fw).parent()
            {
                for cand in ["foc.hex", "firmware.hex", "rv32.bin", "firmware.bin"] {
                    let alt = dir.join(cand);
                    if alt.is_file() {
                        target_fw = alt.display().to_string();
                        state.firmware_file = target_fw.clone();
                        break;
                    }
                }
            }
            if target_fw.trim().is_empty() {
                Err("请先选择待烧录的固件文件 (.hex / .bin)".into())
            } else if !Path::new(&target_fw).is_file() {
                state.push_log("warn", "flash", format!("未找到固件镜像文件: {target_fw}"));
                Err(format!("未找到固件镜像文件: {target_fw}"))
            } else {
                progress("[探针] 检测 J-Link 探针");
                let probes = list_probes();
                let chosen_probe = (state.jlink_probe != "auto")
                    .then(|| state.jlink_probe.parse::<u32>().ok())
                    .flatten()
                    .or_else(|| probes.first().copied());
                let Some(serial) = chosen_probe else {
                    let msg = "请连接 J-Link 调试器并确认目标板供电后再执行烧录";
                    state.push_log("warn", "flash", msg);
                    state.revision += 1;
                    return Ok(json!({
                        "ok": false,
                        "notice": {
                            "tone": "warning",
                            "title": "未检测到 J-Link 探针",
                            "detail": msg
                        },
                        "state": state.build_full_state()
                    }));
                };
                let flash_addr = state
                    .profile
                    .connection
                    .flash_address
                    .as_deref()
                    .and_then(|s| parse_hex_or_u32(s, "flashAddress").ok());
                let protected = state.profile.protected_ranges().unwrap_or_default();
                let opts = crate::jlink::flash::FlashOptions {
                    probe: Some(serial),
                    speed_khz: state.jlink_speed_khz,
                    device: state.jlink_device.clone(),
                    transport: Some(state.current_debug_interface()),
                    address: flash_addr,
                    protected_regions: protected,
                };
                match crate::jlink::flash::flash_with_progress(
                    Path::new(&target_fw),
                    opts,
                    progress,
                ) {
                    Ok(_) => {
                        let msg = format!(
                            "已通过 J-Link (S/N {serial}) 将固件 {} 校验并烧录至 {}",
                            target_fw, state.jlink_device
                        );
                        state.push_log("info", "flash", &msg);
                        state.revision += 1;
                        Ok(json!({
                            "ok": true,
                            "message": msg,
                            "state": state.build_full_state()
                        }))
                    }
                    Err(e) => {
                        state.push_log("error", "flash", format!("烧录失败: {e}"));
                        Err(e)
                    }
                }
            }
        }
        "control.write" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法下发控制指令".into());
            }
            if let Some(writes) = params["writes"].as_object() {
                if writes.contains_key("rxpdo.mode") || writes.contains_key("mode") {
                    state.waveform_running = false;
                    state.rxpdo_values.insert("target".into(), json!(0.0));
                    state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                    state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                }
                state.apply_declarative_writes(writes);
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
                return Err("尚未连接关节设备，无法启动波形激励".into());
            }
            let want_run = params["running"]
                .as_bool()
                .unwrap_or(!state.waveform_running);
            if want_run {
                let any_enabled = state.wave_target.shape != "none"
                    || state.wave_vel_ff.shape != "none"
                    || state.wave_trq_ff.shape != "none";
                if !any_enabled {
                    return Err("请至少为「目标」或「前馈」通道选择一种波形".into());
                }
                state.waveform_started = Instant::now();
                state.waveform_running = true;
                state.push_log("info", "waveform", "已启动参数化波形发生器");
            } else {
                state.waveform_running = false;
                state.push_log("info", "waveform", "已停止参数化波形发生器");
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.capture_ref" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法采集基准位置".into());
            }
            let pos = state
                .txpdo_values
                .get("output_position_rad")
                .or_else(|| state.txpdo_values.get("motor_position_rad"))
                .copied()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "尚未读取到有效的输出轴位置反馈".to_owned())?;
            state.gravity.reference_rad = Some(pos);
            state.push_log(
                "info",
                "gravity",
                format!(
                    "已采集单摆基准位置: {:.1} deg ({pos:.3} rad)",
                    pos.to_degrees()
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.set_params" => {
            if let Some(v) = params.get("swingDeg").and_then(as_f64) {
                state.gravity.swing_deg = v.clamp(10.0, 150.0);
            }
            if let Some(v) = params.get("rampSpeedRadS").and_then(as_f64) {
                state.gravity.ramp_speed_rad_s = v.clamp(0.05, 1.5);
            }
            if let Some(v) = params.get("holdSeconds").and_then(as_f64) {
                state.gravity.hold_s = v.clamp(0.5, 5.0);
            }
            if let Some(v) = params.get("damping").and_then(as_f64) {
                state.gravity.damping = v.clamp(0.0, 20.0);
            }
            if let Some(v) = params.get("maxEffort").and_then(as_f64) {
                state.gravity.max_effort = v.clamp(0.1, 300.0);
            }
            if let Some(v) = params.get("sinCoeff").and_then(as_f64) {
                state.gravity.manual_sin = v.clamp(-300.0, 300.0);
            }
            if let Some(v) = params.get("cosCoeff").and_then(as_f64) {
                state.gravity.manual_cos = v.clamp(-300.0, 300.0);
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.start_id" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法启动重力辨识".into());
            }
            let center = state
                .gravity
                .reference_rad
                .or_else(|| {
                    state
                        .txpdo_values
                        .get("output_position_rad")
                        .or_else(|| state.txpdo_values.get("motor_position_rad"))
                        .copied()
                        .filter(|v| v.is_finite())
                })
                .ok_or_else(|| "请先连接设备并采集有效的输出轴基准位置".to_owned())?;
            state.gravity.reference_rad = Some(center);
            state.gravity.comp_runner = None;
            state.gravity.pending_model = None;
            state.waveform_running = false;
            let cur_mode = state
                .rxpdo_values
                .get("mode")
                .and_then(as_f64)
                .map(|v| v.round() as i8)
                .unwrap_or(9);
            state.gravity.saved_mode = Some(cur_mode);
            state.gravity.id_runner = Some(crate::gravity::GravityIdRunner::new(
                center,
                state.gravity.swing_deg,
                state.gravity.ramp_speed_rad_s,
                state.gravity.hold_s,
            ));
            state.rxpdo_values.insert("mode".into(), json!(8));
            state.rxpdo_values.insert("controlword".into(), json!(15));
            state.rxpdo_values.insert("target".into(), json!(center));
            state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            state.push_log(
                "info",
                "gravity",
                format!(
                    "已启动单摆重力辨识 (中心 {:.1} deg · 摆角 ±{:.0} deg · 13 个双向驻留点)",
                    center.to_degrees(),
                    state.gravity.swing_deg
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.confirm" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            let Some(m) = state.gravity.pending_model.take() else {
                return Err("当前没有待确认的重力辨识模型".into());
            };
            state.gravity.model = Some(m);
            state.gravity.manual_sin = m.sin_coeff;
            state.gravity.manual_cos = m.cos_coeff;
            state.push_log(
                "info",
                "gravity",
                format!(
                    "已应用单摆重力模型: sin={:.4}, cos={:.4} (下垂零位 {:.1} deg)",
                    m.sin_coeff,
                    m.cos_coeff,
                    m.zero_angle_rad().to_degrees()
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.discard" => {
            state.gravity.pending_model = None;
            state.push_log("warn", "gravity", "已放弃本次重力辨识模型");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.toggle_comp" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法开启重力补偿".into());
            }
            if state.gravity.comp_runner.is_some() {
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                state.rxpdo_values.insert("controlword".into(), json!(6));
                state.rxpdo_values.insert("target".into(), json!(0.0));
                if let Some(prev_m) = state.gravity.saved_mode.take() {
                    state.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                state.push_log("info", "gravity", "已停止重力补偿并失能输出");
            } else {
                let Some(model) = state.gravity.active_model() else {
                    return Err("请先完成重力辨识或设置非零的 sin / cos 重力系数".into());
                };
                state.gravity.id_runner = None;
                state.waveform_running = false;
                let cur_mode = state
                    .rxpdo_values
                    .get("mode")
                    .and_then(as_f64)
                    .map(|v| v.round() as i8)
                    .unwrap_or(9);
                state.gravity.saved_mode = Some(cur_mode);
                let init_eff = state.txpdo_values.get("iq_a").copied().unwrap_or(0.0);
                state.gravity.comp_runner = Some(crate::gravity::GravityCompRunner::new(
                    init_eff,
                    state.gravity.max_effort,
                ));
                let (_, _, _, _, _, _, effort_unit, _, _) = state.compute_mode_capabilities();
                let comp_mode = if effort_unit == "N·m" { 4 } else { 10 };
                state.rxpdo_values.insert("mode".into(), json!(comp_mode));
                state.rxpdo_values.insert("controlword".into(), json!(15));
                state.push_log(
                    "info",
                    "gravity",
                    format!(
                        "已开启重力补偿 (幅值 {:.3} {effort_unit} · 阻尼 {:.3})",
                        model.amplitude(),
                        state.gravity.damping
                    ),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.stop" => {
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.rxpdo_values.insert("controlword".into(), json!(6));
            state.rxpdo_values.insert("target".into(), json!(0.0));
            if let Some(prev_m) = state.gravity.saved_mode.take() {
                state.rxpdo_values.insert("mode".into(), json!(prev_m));
            }
            state.push_log("warn", "gravity", "已停止重力辨识/补偿流程");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.demo" => {
            state.midi.load_demo();
            state.push_log("info", "midi", "已加载内置示例曲目: Nokia Tune");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.load" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少 MIDI 文件路径".to_owned())?;
            state.midi.load_path(Path::new(p))?;
            state.push_log(
                "info",
                "midi",
                format!(
                    "已加载 MIDI 曲目: {} ({} 条轨道)",
                    state.midi.song.name,
                    state.midi.song.tracks.len()
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.set" => {
            if let Some(ti) = params.get("trackIndex").and_then(as_f64) {
                let idx = (ti.round().max(0.0) as usize)
                    .min(state.midi.song.tracks.len().saturating_sub(1));
                if idx != state.midi.track_index {
                    state.midi.track_index = idx;
                    state.midi.position_s = 0.0;
                }
            }
            if let Some(ax) = params.get("torqueAxis").and_then(Value::as_str) {
                state.midi.torque_axis = ax.eq_ignore_ascii_case("q");
            }
            if let Some(hm) = params.get("harmonics").and_then(Value::as_str) {
                state.midi.harmonics = hm.eq_ignore_ascii_case("harmonic");
            }
            if let Some(poly) = params.get("polyphony").and_then(as_f64) {
                let p = match poly.round() as u8 {
                    0 | 1 => 1,
                    2 => 2,
                    _ => 4,
                };
                if state.midi.polyphony != p {
                    state.midi.polyphony = p;
                    state.midi.settings_dirty = true;
                }
            }
            if let Some(v) = params.get("attackMs").and_then(as_f64) {
                state.midi.attack_ms = (v.round() as u8).clamp(2, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("decayMs").and_then(as_f64) {
                state.midi.decay_ms = (v.round() as u8).clamp(2, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("sustain").and_then(as_f64) {
                state.midi.sustain = v.clamp(0.0, 1.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("releaseMs").and_then(as_f64) {
                state.midi.release_ms = (v.round() as u8).clamp(4, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("amplitudeA").and_then(as_f64) {
                state.midi.amplitude_a = v.clamp(0.05, 30.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("rate").and_then(as_f64) {
                state.midi.rate = v.clamp(0.25, 4.0);
            }
            if let Some(v) = params.get("volumePct").and_then(as_f64) {
                state.midi.volume = (v / 100.0).clamp(0.0, 1.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("transpose").and_then(as_f64) {
                state.midi.transpose = (v.round() as i32).clamp(-24, 24);
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.toggle_play" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法播放 MIDI".into());
            }
            if state.midi.playing && !state.midi.paused {
                state.midi.paused = true;
                state.midi.stop_pulse_pending = true;
                state.push_log("info", "midi", "已暂停 MIDI 播放");
            } else {
                if state.midi.position_s >= state.midi.duration_s() - 0.02 {
                    state.midi.position_s = 0.0;
                }
                state.midi.playing = true;
                state.midi.paused = false;
                state.midi.settings_dirty = true;
                state.last_sound_step_at = Instant::now();
                if !state.is_drive_enabled() {
                    let mut writes = serde_json::Map::new();
                    writes.insert("rxpdo.controlword".into(), json!(15));
                    state.apply_declarative_writes(&writes);
                }
                state.push_log(
                    "info",
                    "midi",
                    format!("开始播放 MIDI: {}", state.midi.song.name),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.stop" => {
            state.midi.stop();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.seek" => {
            if let Some(pos) = params.get("positionS").and_then(as_f64) {
                let dur = state.midi.duration_s();
                state.midi.position_s = pos.clamp(0.0, dur.max(0.0));
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "sdo.write" | "sdo.refresh" | "sdo.save_flash" | "sdo.restore_defaults" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法操作 SDO".into());
            }
            if state.has_canfd_pdo() || state.has_seqlock_mailbox() {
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
                return Err("尚未连接关节设备，无法启动校准或辨识流程".into());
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
            Some(p) => state
                .load_profile_file(Path::new(p))
                .map(|()| state.build_full_state()),
            None => Err("缺少 path 参数".into()),
        },
        "profile.apply" => {
            let prof_val = params
                .get("profile")
                .cloned()
                .unwrap_or_else(|| params.clone());
            match serde_json::from_value::<DeviceProfile>(prof_val) {
                Ok(prof) => {
                    state.apply_profile(prof, None);
                    Ok(state.build_full_state())
                }
                Err(e) => Err(format!("解析内联 Profile 失败: {e}")),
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
        _ => Err(format!("未知 rtlink RPC 方法: {method}")),
    })();

    match result {
        Ok(val) => {
            let mut response = json!({"jsonrpc": "2.0", "id": id});
            response["result"] = val;
            response
        }
        Err(err) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}})
        }
    }
}
