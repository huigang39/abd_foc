use super::ensemble::{EnsembleCandidate, EnsembleHost, EnsembleScanConfig, EnsembleTransport};
use super::*;
use rt_shared::sound::{
    BandNote, BandPreset, BandProject, BandRole, BandSynth, BandVocalClip, DrumKind, SoundAxisMode,
    VocalVowel, write_pcm16_mono_wav,
};

pub(in crate::daemon) fn build_ensemble_scan_config(
    state: &RtlinkDaemonState,
    params: &Value,
) -> EnsembleScanConfig {
    let preferred_nic = params
        .get("nic")
        .and_then(Value::as_str)
        .unwrap_or(state.ethercat_nic.as_str())
        .to_owned();
    let preferred_canfd_adapter = params
        .get("canAdapter")
        .and_then(Value::as_str)
        .unwrap_or(state.canfd_adapter.as_str())
        .to_owned();

    let mut skip_ethercat_nics = state.ensemble.active_ethercat_nics();
    let mut existing_candidates = Vec::new();
    if state.connected
        && state.transport == "ethernet"
        && state.ethernet_protocol == "ethercat"
        && !state.ethercat_nic.trim().is_empty()
    {
        let active_nic = state.ethercat_nic.clone();
        if !skip_ethercat_nics.iter().any(|n| n == &active_nic) {
            skip_ethercat_nics.push(active_nic.clone());
        }
        if !state.scanned_slaves.is_empty() {
            for slave in &state.scanned_slaves {
                let Some(pos) = slave["value"].as_u64().map(|v| v as u16) else {
                    continue;
                };
                let raw_name = slave["name"].as_str().unwrap_or("").trim();
                let label = if raw_name.is_empty() {
                    format!("EtherCAT #{pos}")
                } else {
                    raw_name.to_owned()
                };
                let vendor = slave["vendor"].as_u64().unwrap_or(0);
                let product = slave["product"].as_u64().unwrap_or(0);
                let detail =
                    format!("从站 #{pos} · Vendor 0x{vendor:04X} · Product 0x{product:04X}");
                existing_candidates.push(EnsembleCandidate {
                    label,
                    detail,
                    transport: EnsembleTransport::Ethercat {
                        nic: active_nic.clone(),
                        slave_pos: pos,
                    },
                });
            }
        } else {
            let pos = state.ethercat_slave.max(1);
            existing_candidates.push(EnsembleCandidate {
                label: format!("EtherCAT #{pos}"),
                detail: format!("当前在线从站 #{pos}"),
                transport: EnsembleTransport::Ethercat {
                    nic: active_nic,
                    slave_pos: pos,
                },
            });
        }
    }

    let skip_canfd_adapters = state.ensemble.active_canfd_adapters();
    let skip_all_canfd =
        (state.connected && state.transport == "can") || !skip_canfd_adapters.is_empty();
    if state.connected
        && state.transport == "can"
        && state.can_protocol == "canfd"
        && !state.canfd_adapter.trim().is_empty()
    {
        let active_adapter = state.canfd_adapter.clone();
        let mut added_any = false;
        for node in &state.canfd_nodes {
            if let Some(node_id) = node["value"].as_u64().map(|v| v as u8) {
                let detail = format!(
                    "CAN-FD 节点 #{node_id} · {} / {} Mbps",
                    state.canfd_nominal_bps / 1_000_000,
                    state.canfd_data_bps / 1_000_000
                );
                existing_candidates.push(EnsembleCandidate {
                    label: format!("YITA CAN-FD #{node_id}"),
                    detail,
                    transport: EnsembleTransport::CanFd {
                        adapter: active_adapter.clone(),
                        node_id,
                        nominal_bps: state.canfd_nominal_bps,
                        data_bps: state.canfd_data_bps,
                        termination: state.canfd_termination,
                    },
                });
                added_any = true;
            }
        }
        if !added_any {
            let node_id = state.canfd_node_id.max(1);
            let detail = format!(
                "CAN-FD 节点 #{node_id} · {} / {} Mbps",
                state.canfd_nominal_bps / 1_000_000,
                state.canfd_data_bps / 1_000_000
            );
            existing_candidates.push(EnsembleCandidate {
                label: format!("YITA CAN-FD #{node_id}"),
                detail,
                transport: EnsembleTransport::CanFd {
                    adapter: active_adapter,
                    node_id,
                    nominal_bps: state.canfd_nominal_bps,
                    data_bps: state.canfd_data_bps,
                    termination: state.canfd_termination,
                },
            });
        }
    }

    for cand in &state.ensemble.discovered {
        let keep = match &cand.transport {
            EnsembleTransport::Ethercat { nic, .. } => skip_ethercat_nics.iter().any(|n| n == nic),
            EnsembleTransport::CanFd { adapter, .. } => {
                skip_all_canfd || skip_canfd_adapters.iter().any(|a| a == adapter)
            }
            _ => false,
        };
        if keep {
            existing_candidates.push(cand.clone());
        }
    }

    let mut known_jlink_probes = state.probe_serials.clone();
    if let Ok(sn) = state.jlink_probe.trim().parse::<u32>()
        && !known_jlink_probes.contains(&sn)
    {
        known_jlink_probes.push(sn);
    }

    EnsembleScanConfig {
        preferred_nic,
        network_adapters: state.network_adapters.clone(),
        skip_ethercat_nics,
        preferred_canfd_adapter,
        skip_canfd_adapters,
        skip_all_canfd,
        canfd_nominal_bps: state.canfd_nominal_bps,
        canfd_data_bps: state.canfd_data_bps,
        canfd_termination: state.canfd_termination,
        default_jlink_device: state.jlink_device.clone(),
        default_jlink_iface: state.jlink_interface.clone(),
        default_mailbox_addr: state.profile.mailbox_base_address().unwrap_or(0xF020_0000),
        default_pcm_addr: state.pcm_stream_addr().unwrap_or(0),
        known_jlink_probes,
        existing_candidates,
    }
}

pub(in crate::daemon) fn dispatch(
    shared: &crate::daemon::StateMutex,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
    super::check_assistant_context(&state, method, params)?;
    if state.external_device.is_some() {
        return Err("当前设备不支持电机乐队".into());
    }

    match method {
        "band.load_midi" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少 MIDI 文件路径".to_owned())?
                .to_owned();
            drop(state);
            let proj = BandProject::from_midi_file(Path::new(&p))?;
            let title = proj.name.clone();
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.band.load_project(proj);
            state.audio.band_stop();
            sync_band_audio(&mut state);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("已从 MIDI 自动分轨导入乐队: {title}"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.load_project" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少乐队工程文件路径".to_owned())?
                .to_owned();
            drop(state);
            let proj = BandProject::load_json(Path::new(&p))?;
            let title = proj.name.clone();
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.band.load_project(proj);
            state.audio.band_stop();
            sync_band_audio(&mut state);
            state.push_log("info", LogSource::Sound, format!("已打开乐队工程: {title}"));
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.save_project" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少保存路径".to_owned())?
                .to_owned();
            let project = state.band.project.clone();
            drop(state);
            project.save_json(Path::new(&p))?;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.push_log("info", LogSource::Sound, format!("已保存乐队工程: {p}"));
            Ok(json!({"ok": true, "path": p}))
        }
        "band.export_wav" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少导出 WAV 路径".to_owned())?
                .to_owned();
            let sr = params["sampleRateHz"]
                .as_u64()
                .unwrap_or(44_100)
                .clamp(8_000, 48_000) as u32;
            let project = state.band.project.clone();
            let tone = state.midi.tone;
            drop(state);
            let pcm = BandSynth::render_offline_mono(&project, sr, tone);
            write_pcm16_mono_wav(Path::new(&p), &pcm, sr)?;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.push_log(
                "info",
                LogSource::Sound,
                format!(
                    "已导出乐队混音 WAV: {p} ({:.1}s · {sr} Hz)",
                    pcm.len() as f64 / f64::from(sr)
                ),
            );
            Ok(json!({"ok": true, "path": p}))
        }
        "band.vocal_record_start" => {
            let dev = params
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let (dev_id, need_devices) = state.audio.prepare_band_vocal_record_start(dev);
            drop(state);
            let devices = need_devices.then(crate::daemon::mic_capture::list_input_devices);
            let cap = crate::daemon::mic_capture::MicCapture::start_recording(&dev_id)?;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if let Some(devs) = devices {
                state.audio.set_live_devices(devs);
            }
            let label = state.audio.attach_recorder(cap);
            state.record_audio_mic_prefs(false);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("开始录制乐队人声 ({label})"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_record_stop" => {
            let save = params.get("save").and_then(Value::as_bool).unwrap_or(true);
            if !save {
                state.audio.cancel_recording();
                state.push_log("info", LogSource::Sound, "已取消人声录制");
                state.revision += 1;
                return Ok(state.build_full_state());
            }
            let Some((cap, seq)) = state.audio.detach_recorder() else {
                return Ok(state.build_full_state());
            };
            let offset_s = params
                .get("offsetS")
                .and_then(as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            drop(state);
            let track =
                crate::daemon::audio_stream::AudioStreamHost::finalize_recording_capture(cap, seq)?;
            let mut clip = BandVocalClip::from_audio_track(track);
            clip.offset_s = offset_s;
            let summary = format!(
                "已录制成乐队人声轨: {} ({:.1}s)",
                clip.name, clip.duration_s
            );
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.band.project.set_vocal_clip(Some(clip));
            state.band.bump_revision();
            sync_band_audio(&mut state);
            state.push_log("info", LogSource::Sound, summary);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_load" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少人声音频路径".to_owned())?
                .to_owned();
            let offset_s = params
                .get("offsetS")
                .and_then(as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            let gain = params.get("gain").and_then(as_f64).unwrap_or(1.0);
            drop(state);
            let track = rt_shared::sound::decode_audio_file(Path::new(&p))?;
            let mut clip = BandVocalClip::from_audio_track(track);
            clip.offset_s = offset_s;
            clip.gain = gain.clamp(0.0, 2.0);
            let summary = format!("已导入人声音频轨: {} ({:.1}s)", clip.name, clip.duration_s);
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            state.band.project.set_vocal_clip(Some(clip));
            state.band.bump_revision();
            sync_band_audio(&mut state);
            state.push_log("info", LogSource::Sound, summary);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_scan" => {
            let cfg = build_ensemble_scan_config(&state, params);
            drop(state);
            let found = EnsembleHost::probe_candidates(&cfg);
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            let count = state.ensemble.set_discovered(found);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("多电机合奏扫描完成: 发现 {count} 台候选电机"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_remove" => {
            let member_id = params["id"].as_u64().unwrap_or(0) as u8;
            let (removed, detached) = state.ensemble.remove_member_detached(member_id);
            if removed {
                let s = &mut *state;
                s.ensemble.sync_project_motor_targets(&mut s.band.project);
                s.revision += 1;
            }
            let full = state.build_full_state();
            drop(state);
            if let Some(hw) = detached {
                hw.close();
            }
            Ok(full)
        }
        "band.ensemble_connect" => {
            let mut detached_jlink = None;
            if state.connected && state.ensemble.overlaps_single_transport(&state.transport) {
                if state.fault_reset.is_some() {
                    return Err("正在清除故障, 请等待设备确认".into());
                }
                let mut live_ecat = state.live_ethercat.take();
                state.close_ethercat_session(&mut live_ecat);
                detached_jlink = state.live_jlink.take();
                state.end_link();
                state.push_log(
                    "info",
                    LogSource::Sound,
                    "已释放单电机占用通道, 切换至多电机同步合奏总线",
                );
            }
            let (old_hw, plan, expected_rev) = state.ensemble.prepare_connect()?;
            drop(state);
            drop(detached_jlink);
            old_hw.close();
            let outcome = EnsembleHost::open_plan(plan);
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            match state.ensemble.commit_connect(expected_rev, outcome) {
                Ok(count) => {
                    sync_band_audio(&mut state);
                    state.push_log(
                        "info",
                        LogSource::Sound,
                        format!("多电机同步合奏已连接 ({count} 台电机在线)"),
                    );
                    state.revision += 1;
                    Ok(state.build_full_state())
                }
                Err((err, leftover_hw)) => {
                    state.revision += 1;
                    drop(state);
                    leftover_hw.close();
                    Err(err)
                }
            }
        }
        "band.ensemble_disconnect" => {
            state.band.stop();
            let hw = state.ensemble.detach_hardware();
            state.push_log("info", LogSource::Sound, "已断开多电机同步合奏");
            state.revision += 1;
            let full = state.build_full_state();
            drop(state);
            hw.close();
            Ok(full)
        }
        _ => execute_state_action(&mut state, method, params),
    }
}

fn sync_band_audio(state: &mut RtlinkDaemonState) {
    let rate = state.midi.rate;
    let transpose = state.midi.transpose;
    state.audio.set_tone(state.midi.tone);
    state.audio.band_sync_project(
        &state.band.project,
        state.band.loop_enabled,
        rate,
        transpose,
    );
    state.ensemble.sync_project(
        &state.band.project,
        state.band.loop_enabled,
        rate,
        transpose,
        state.midi.tone,
    );
    state.sync_acoustic_comp_to_audio();
}

fn ensure_band_playback_ready(state: &RtlinkDaemonState) -> Result<(), String> {
    if state.ensemble.is_connected() {
        return Ok(());
    }
    if !state.connected {
        return Err("尚未连接设备, 请连接单电机或连接多电机合奏队列".into());
    }
    if state.gravity_running()
        || state.sysid_running()
        || state.feedback_calibrating()
        || state.running_calibration().is_some()
    {
        return Err("请先停止正在执行的控制或校准流程".into());
    }
    if !state.supports_pcm_audio() {
        if state.transport == "ethernet"
            && state.ethernet_protocol == "ethercat"
            && state.ethercat_pdo_active
            && !state.ethercat_has_rx_tuning
        {
            return Err("当前 EtherCAT PDO 档位不含发声槽位 (请选择含调参组的原生 ABD-FOC EtherCAT 或 调试器 / CAN-FD)".into());
        }
        return Err("当前固件或连接方式不支持实时 PCM 音频流, 请烧录最新固件或使用 调试器 / ABD-FOC EtherCAT / CAN-FD".into());
    }
    Ok(())
}

fn parse_u32_hex_or_dec(val: &Value, default: u32) -> u32 {
    if let Some(n) = val.as_u64() {
        return n as u32;
    }
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if let Some(hex) = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
        {
            return u32::from_str_radix(hex, 16).unwrap_or(default);
        }
        return trimmed.parse::<u32>().unwrap_or(default);
    }
    default
}

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
        "band.set_mode" => {
            let active = params["active"].as_bool().unwrap_or(!state.band.active);
            state.band.active = active;
            if !active && state.band.playing {
                state.band.stop();
                state.audio.band_stop();
                state.ensemble.stop();
            } else if active {
                if state.midi.playing {
                    state.midi.stop();
                    state.audio.midi_reset();
                }
                if state.audio.playing {
                    state.audio.pause();
                }
                sync_band_audio(state);
            }
            state.band.bump_revision();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.load_demo" => {
            let id = params["id"].as_str().unwrap_or("rock");
            state.band.load_project(BandProject::demo(id));
            state.audio.band_stop();
            sync_band_audio(state);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("已加载乐队示例工程: {}", state.band.project.name),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.set_params" => {
            let mut structural = false;
            if let Some(bpm) = params.get("bpm").and_then(as_f64) {
                state.band.project.bpm = bpm.clamp(
                    rt_shared::sound::BAND_MIN_BPM,
                    rt_shared::sound::BAND_MAX_BPM,
                );
            }
            if let Some(bars) = params.get("bars").and_then(Value::as_u64) {
                state.band.project.bars = (bars as u16).clamp(1, rt_shared::sound::BAND_MAX_BARS);
                structural = true;
            }
            if let Some(l) = params.get("loop").and_then(Value::as_bool) {
                state.band.loop_enabled = l;
                structural = true;
            }
            if let Some(name) = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                state.band.project.name = name.to_owned();
                structural = true;
            }
            if let Some(tr) = params
                .get("activeTrack")
                .and_then(Value::as_str)
                .and_then(BandRole::parse)
            {
                state.band.active_track = tr;
                structural = true;
            }
            if let Some(v) = params
                .get("activeVowel")
                .and_then(Value::as_str)
                .and_then(VocalVowel::parse)
            {
                state.band.active_vowel = v;
                structural = true;
            }
            let fast_only = params["fast"] == true && !structural;
            if fast_only {
                let bpm = state.band.project.bpm;
                state.audio.band_set_live_bpm(bpm);
                state.ensemble.set_live_bpm(bpm);
            } else {
                state.band.bump_revision();
                sync_band_audio(state);
            }
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "band.set_track" => {
            let role_s = params["role"]
                .as_str()
                .ok_or_else(|| "缺少声部 role 参数".to_owned())?;
            let role = BandRole::parse(role_s).ok_or_else(|| format!("未知声部: {role_s}"))?;
            let mut structural = false;
            let tr = state.band.project.track_mut(role);
            if let Some(p) = params.get("preset").and_then(Value::as_str)
                && let Some(preset) = BandPreset::parse(p)
            {
                tr.preset = preset;
                structural = true;
            }
            if let Some(v) = params.get("volumePct").and_then(as_f64) {
                tr.volume = (v / 100.0).clamp(0.0, 1.5);
            } else if let Some(v) = params.get("volume").and_then(as_f64) {
                tr.volume = v.clamp(0.0, 1.5);
            }
            if let Some(m) = params.get("mute").and_then(Value::as_bool) {
                tr.mute = m;
                structural = true;
            }
            if let Some(s) = params.get("solo").and_then(Value::as_bool) {
                tr.solo = s;
                structural = true;
            }
            if let Some(oct) = params.get("octaveShift").and_then(Value::as_i64) {
                tr.octave_shift = oct.clamp(-2, 2) as i8;
                structural = true;
            }
            if let Some(mt) = params.get("motorTarget") {
                if mt.is_null() {
                    tr.motor_target = None;
                } else if let Some(idx) = mt.as_u64() {
                    tr.motor_target = Some(idx.min(31) as u8);
                }
                structural = true;
            }
            let fast_only = params["fast"] == true && !structural;
            if fast_only {
                let vol = state.band.project.track_mut(role).volume;
                state.audio.band_set_live_track_volume(role, vol);
                state.ensemble.set_live_track_volume(role, vol);
            } else {
                state.band.bump_revision();
                sync_band_audio(state);
            }
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "band.set_notes" => {
            let role_s = params["role"]
                .as_str()
                .ok_or_else(|| "缺少声部 role 参数".to_owned())?;
            let role = BandRole::parse(role_s).ok_or_else(|| format!("未知声部: {role_s}"))?;
            if role == BandRole::Drums {
                return Err("鼓轨请使用 band.toggle_drum_step 或 band.apply_drum_pattern".into());
            }
            let total_beats = state.band.project.total_beats();
            let mut notes = Vec::new();
            if let Some(arr) = params.get("notes").and_then(Value::as_array) {
                for item in arr {
                    if let Some(a) = item.as_array()
                        && let (Some(p), Some(s), Some(d)) = (
                            a.first().and_then(Value::as_u64),
                            a.get(1).and_then(as_f64),
                            a.get(2).and_then(as_f64),
                        )
                    {
                        let v = a
                            .get(3)
                            .and_then(Value::as_u64)
                            .unwrap_or(104)
                            .clamp(1, 127) as u8;
                        let vowel = a
                            .get(4)
                            .and_then(Value::as_str)
                            .and_then(VocalVowel::parse)
                            .unwrap_or(VocalVowel::A);
                        let start = s.clamp(0.0, (total_beats - 0.125).max(0.0));
                        let dur = d.clamp(0.125, (total_beats - start).max(0.125));
                        notes.push(BandNote {
                            pitch: p.clamp(21, 108) as u8,
                            start_beat: start,
                            duration_beat: dur,
                            velocity: v,
                            vowel,
                        });
                    }
                }
            }
            let tr = state.band.project.track_mut(role);
            tr.notes = notes;
            tr.sort_events();
            state.band.bump_revision();
            sync_band_audio(state);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.toggle_drum_step" => {
            let kind_code = params["kind"].as_u64().unwrap_or(0) as u8;
            let kind = DrumKind::from_code(kind_code).ok_or_else(|| "无效鼓件类型".to_owned())?;
            let step = params["step"].as_u64().unwrap_or(0) as usize;
            let vel = params["velocity"].as_u64().unwrap_or(114).clamp(1, 127) as u8;
            state.band.project.toggle_drum_step(kind, step, vel);
            state.band.bump_revision();
            sync_band_audio(state);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.apply_drum_pattern" => {
            let pattern = params["pattern"].as_str().unwrap_or("rock");
            state.band.project.apply_drum_pattern(pattern);
            state.band.bump_revision();
            sync_band_audio(state);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.apply_vocal_phrasing" => {
            let style = params["style"].as_str().unwrap_or("lyric");
            state.band.project.apply_vocal_phrasing(style);
            state.band.bump_revision();
            sync_band_audio(state);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.toggle_play" => {
            ensure_band_playback_ready(state)?;
            state.midi.stop();
            state.midi.live_all_off();
            state.audio.kb_reset();
            state.audio.midi_reset();
            state.audio.stop_mic();
            state.audio.pause();
            let use_ensemble = state.ensemble.is_connected();
            if state.band.playing && !state.band.paused {
                state.band.pause();
                if use_ensemble {
                    state.ensemble.pause();
                } else {
                    state.audio.band_pause();
                }
                state.push_log("info", LogSource::Sound, "已暂停电机乐队演奏");
            } else if use_ensemble {
                let dur = state.band.project.duration_s();
                if state.band.position_s >= dur - 0.02 {
                    state.band.position_s = 0.0;
                }
                state.band.active = true;
                state.band.playing = true;
                state.band.paused = false;
                sync_band_audio(state);
                state.audio.band_stop();
                state.ensemble.start_or_resume(state.band.position_s);
                let cnt = state
                    .ensemble
                    .members
                    .iter()
                    .filter(|m| m.connected)
                    .count();
                state.push_log(
                    "info",
                    LogSource::Sound,
                    format!("开始 {cnt} 台多电机同步合奏: {}", state.band.project.name),
                );
            } else {
                state.auto_enable_drive_safely()?;
                let dur = state.band.project.duration_s();
                if state.band.position_s >= dur - 0.02 {
                    state.band.position_s = 0.0;
                }
                state.band.active = true;
                state.band.playing = true;
                state.band.paused = false;
                sync_band_audio(state);
                state.audio.band_start_or_resume(state.band.position_s);
                state.push_log(
                    "info",
                    LogSource::Sound,
                    format!("开始电机乐队演奏: {}", state.band.project.name),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.stop" => {
            state.band.stop();
            state.audio.band_stop();
            state.ensemble.stop();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.seek" => {
            if let Some(pos) = params.get("positionS").and_then(as_f64) {
                state.band.seek(pos);
                state.audio.band_seek(state.band.position_s);
                state.ensemble.seek(state.band.position_s);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "band.live_note" => {
            ensure_band_playback_ready(state)?;
            let role = params
                .get("role")
                .and_then(Value::as_str)
                .and_then(BandRole::parse)
                .unwrap_or(state.band.active_track);
            let pitch = params
                .get("pitch")
                .and_then(Value::as_u64)
                .ok_or_else(|| "缺少音高 pitch 参数".to_owned())?
                .clamp(21, 108) as u8;
            let on = params.get("on").and_then(Value::as_bool).unwrap_or(true);
            let velocity = params
                .get("velocity")
                .and_then(Value::as_u64)
                .unwrap_or(108)
                .clamp(1, 127) as u8;
            let vowel = params
                .get("vowel")
                .and_then(Value::as_str)
                .and_then(VocalVowel::parse)
                .unwrap_or(state.band.active_vowel);
            sync_band_audio(state);
            if state.ensemble.is_connected() {
                if on {
                    state.ensemble.live_note_on(role, pitch, velocity, vowel);
                } else {
                    state.ensemble.live_note_off(role, pitch);
                }
            } else if on {
                state.auto_enable_drive_safely()?;
                state.audio.band_live_note_on(role, pitch, velocity, vowel);
            } else {
                state.audio.band_live_note_off(role, pitch);
            }
            Ok(json!({ "ok": true }))
        }
        "band.live_drum" => {
            ensure_band_playback_ready(state)?;
            let kind_code = params["kind"].as_u64().unwrap_or(0) as u8;
            let kind = DrumKind::from_code(kind_code).ok_or_else(|| "无效鼓件类型".to_owned())?;
            let velocity = params
                .get("velocity")
                .and_then(Value::as_u64)
                .unwrap_or(114)
                .clamp(1, 127) as u8;
            sync_band_audio(state);
            if state.ensemble.is_connected() {
                state.ensemble.live_drum(kind, velocity);
            } else {
                state.auto_enable_drive_safely()?;
                state.audio.band_live_drum(kind, velocity);
            }
            Ok(json!({ "ok": true }))
        }
        "band.vocal_record_start" => {
            let dev = params
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let (dev_id, need_devices) = state.audio.prepare_band_vocal_record_start(dev);
            if need_devices {
                state.audio.refresh_live_devices();
            }
            let cap = crate::daemon::mic_capture::MicCapture::start_recording(&dev_id)?;
            let label = state.audio.attach_recorder(cap);
            state.record_audio_mic_prefs(false);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("开始录制乐队人声 ({label})"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_record_stop" => {
            let save = params.get("save").and_then(Value::as_bool).unwrap_or(true);
            if !save {
                state.audio.cancel_recording();
                state.push_log("info", LogSource::Sound, "已取消人声录制");
                state.revision += 1;
                return Ok(state.build_full_state());
            }
            let Some((cap, seq)) = state.audio.detach_recorder() else {
                return Ok(state.build_full_state());
            };
            let track =
                crate::daemon::audio_stream::AudioStreamHost::finalize_recording_capture(cap, seq)?;
            let offset_s = params
                .get("offsetS")
                .and_then(as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            let mut clip = BandVocalClip::from_audio_track(track);
            clip.offset_s = offset_s;
            let summary = format!(
                "已录制成乐队人声轨: {} ({:.1}s)",
                clip.name, clip.duration_s
            );
            state.band.project.set_vocal_clip(Some(clip));
            state.band.bump_revision();
            sync_band_audio(state);
            state.push_log("info", LogSource::Sound, summary);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_load" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少人声音频路径".to_owned())?;
            let track = rt_shared::sound::decode_audio_file(Path::new(p))?;
            let offset_s = params
                .get("offsetS")
                .and_then(as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            let gain = params.get("gain").and_then(as_f64).unwrap_or(1.0);
            let mut clip = BandVocalClip::from_audio_track(track);
            clip.offset_s = offset_s;
            clip.gain = gain.clamp(0.0, 2.0);
            let summary = format!("已导入人声音频轨: {} ({:.1}s)", clip.name, clip.duration_s);
            state.band.project.set_vocal_clip(Some(clip));
            state.band.bump_revision();
            sync_band_audio(state);
            state.push_log("info", LogSource::Sound, summary);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_set" => {
            let offset_s = params.get("offsetS").and_then(as_f64);
            let gain = params.get("gain").and_then(as_f64);
            if let Some(off) = offset_s {
                state.band.project.vocal_clip_offset_s = off.clamp(0.0, 600.0);
            }
            if let Some(g) = gain {
                state.band.project.vocal_clip_gain = g.clamp(0.0, 2.0);
            }
            if let Some(clip) = &mut state.band.project.vocal_clip {
                if let Some(off) = offset_s {
                    clip.offset_s = off.clamp(0.0, 600.0);
                }
                if let Some(g) = gain {
                    clip.gain = g.clamp(0.0, 2.0);
                }
            }
            sync_band_audio(state);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.vocal_clear" => {
            state.band.project.set_vocal_clip(None);
            sync_band_audio(state);
            state.push_log("info", LogSource::Sound, "已清除人声音频轨");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_scan" => {
            let nic = params
                .get("nic")
                .and_then(Value::as_str)
                .unwrap_or(state.ethercat_nic.as_str())
                .to_owned();
            let canfd_adapter = params
                .get("canAdapter")
                .and_then(Value::as_str)
                .unwrap_or(state.canfd_adapter.as_str())
                .to_owned();
            let adapters = state.network_adapters.clone();
            let nom = state.canfd_nominal_bps;
            let data = state.canfd_data_bps;
            let term = state.canfd_termination;
            let jdev = state.jlink_device.clone();
            let jif = state.jlink_interface.clone();
            let mbox = state.profile.mailbox_base_address().unwrap_or(0xF020_0000);
            let pcm = state.pcm_stream_addr().unwrap_or(0);
            let found = state.ensemble.scan_candidates(
                &nic,
                &adapters,
                &canfd_adapter,
                nom,
                data,
                term,
                &jdev,
                &jif,
                mbox,
                pcm,
            );
            state.push_log(
                "info",
                LogSource::Sound,
                format!("多电机合奏扫描完成: 发现 {} 台候选电机", found.len()),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_add" => {
            let kind = params["transport"].as_str().unwrap_or("ethernet");
            let transport = match kind {
                "ethernet" => {
                    let nic = params["nic"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(state.ethercat_nic.as_str())
                        .to_owned();
                    let slave_pos = params["slavePos"].as_u64().unwrap_or(1).clamp(1, 255) as u16;
                    EnsembleTransport::Ethercat { nic, slave_pos }
                }
                "can" => {
                    let adapter = params["adapter"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(state.canfd_adapter.as_str())
                        .to_owned();
                    let node_id = params["nodeId"].as_u64().unwrap_or(1).clamp(1, 31) as u8;
                    let nominal_bps = params["nominalBps"]
                        .as_u64()
                        .unwrap_or(u64::from(state.canfd_nominal_bps))
                        as u32;
                    let data_bps = params["dataBps"]
                        .as_u64()
                        .unwrap_or(u64::from(state.canfd_data_bps))
                        as u32;
                    let termination = params["termination"]
                        .as_bool()
                        .unwrap_or(state.canfd_termination);
                    EnsembleTransport::CanFd {
                        adapter,
                        node_id,
                        nominal_bps,
                        data_bps,
                        termination,
                    }
                }
                "debugger" => {
                    let probe_serial = params["probeSerial"]
                        .as_str()
                        .unwrap_or(state.jlink_probe.as_str())
                        .to_owned();
                    let device = params["device"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(state.jlink_device.as_str())
                        .to_owned();
                    let interface = params["interface"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(state.jlink_interface.as_str())
                        .to_owned();
                    let speed_khz = params["speedKhz"]
                        .as_u64()
                        .unwrap_or(u64::from(state.jlink_speed_khz))
                        .clamp(100, 50_000) as u32;
                    let default_mbox = state.profile.mailbox_base_address().unwrap_or(0xF020_0000);
                    let default_pcm = state.pcm_stream_addr().unwrap_or(0);
                    let mailbox_addr = parse_u32_hex_or_dec(&params["mailboxAddr"], default_mbox);
                    let pcm_addr = parse_u32_hex_or_dec(&params["pcmAddr"], default_pcm);
                    EnsembleTransport::Jlink {
                        probe_serial,
                        device,
                        interface,
                        speed_khz,
                        mailbox_addr,
                        pcm_addr,
                    }
                }
                "virtual" => EnsembleTransport::Virtual,
                other => return Err(format!("不支持的合奏传输类型: {other}")),
            };
            let label = params["label"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| transport.badge());
            let track_mask = params
                .get("trackMask")
                .and_then(Value::as_u64)
                .map(|v| v as u8);
            let amplitude_a = params.get("amplitudeA").and_then(as_f64);
            let axis_mode = params
                .get("axisMode")
                .and_then(Value::as_str)
                .and_then(SoundAxisMode::parse);
            let latency_offset_ms = params.get("latencyOffsetMs").and_then(as_f64);
            let id = state.ensemble.add_member(
                label.clone(),
                transport,
                track_mask,
                amplitude_a,
                axis_mode,
                latency_offset_ms,
            );
            state
                .ensemble
                .sync_project_motor_targets(&mut state.band.project);
            sync_band_audio(state);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("已添加合奏电机 #{id}: {label}"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_remove" => {
            let id = params["id"].as_u64().unwrap_or(0) as u8;
            if state.ensemble.remove_member(id) {
                state
                    .ensemble
                    .sync_project_motor_targets(&mut state.band.project);
                state.revision += 1;
            }
            Ok(state.build_full_state())
        }
        "band.ensemble_update" => {
            let id = params["id"].as_u64().unwrap_or(0) as u8;
            let label = params
                .get("label")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let track_mask = params
                .get("trackMask")
                .and_then(Value::as_u64)
                .map(|v| v as u8);
            let amplitude_a = params.get("amplitudeA").and_then(as_f64);
            let axis_mode = params
                .get("axisMode")
                .and_then(Value::as_str)
                .and_then(SoundAxisMode::parse);
            let latency_offset_ms = params.get("latencyOffsetMs").and_then(as_f64);
            let enabled = params.get("enabled").and_then(Value::as_bool);
            state.ensemble.update_member(
                id,
                label,
                track_mask,
                amplitude_a,
                axis_mode,
                latency_offset_ms,
                enabled,
            )?;
            state
                .ensemble
                .sync_project_motor_targets(&mut state.band.project);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_auto_assign" => {
            state.ensemble.auto_assign_tracks(&mut state.band.project);
            state.band.bump_revision();
            state.push_log("info", LogSource::Sound, "已自动分配 5 声部至各合奏电机");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_connect" => {
            if state.connected && state.ensemble.overlaps_single_transport(&state.transport) {
                let mut live_ecat = state.live_ethercat.take();
                state.close_ethercat_session(&mut live_ecat);
                state.live_jlink = None;
                state.end_link();
                state.push_log(
                    "info",
                    LogSource::Sound,
                    "已释放单电机占用通道, 切换至多电机同步合奏总线",
                );
            }
            let count = state.ensemble.connect()?;
            sync_band_audio(state);
            state.push_log(
                "info",
                LogSource::Sound,
                format!("多电机同步合奏已连接 ({count} 台电机在线)"),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "band.ensemble_disconnect" => {
            state.band.stop();
            state.ensemble.disconnect();
            state.push_log("info", LogSource::Sound, "已断开多电机同步合奏");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        _ => Err(format!("不支持的乐队操作: {method}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_config_skips_active_ethercat_and_canfd_buses_and_keeps_known_candidates() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "ethernet".into();
        s.ethernet_protocol = "ethercat".into();
        s.ethercat_nic = "nic_active".into();
        s.scanned_slaves = vec![json!({
            "value": 1,
            "name": "YITA_100P_C",
            "vendor": 0x1234u32,
            "product": 0x5678u32
        })];
        s.probe_serials = vec![609021416];
        let cfg = build_ensemble_scan_config(&s, &json!({}));
        assert!(cfg.skip_ethercat_nics.iter().any(|n| n == "nic_active"));
        assert!(!cfg.skip_all_canfd);
        assert!(cfg.known_jlink_probes.contains(&609021416));
        assert!(cfg.existing_candidates.iter().any(|c| matches!(
            &c.transport,
            EnsembleTransport::Ethercat { nic, slave_pos } if nic == "nic_active" && *slave_pos == 1
        )));

        s.transport = "can".into();
        s.can_protocol = "canfd".into();
        s.canfd_adapter = "zlg0".into();
        s.canfd_nodes = vec![json!({"value": 3, "label": "节点 #3"})];
        let cfg_can = build_ensemble_scan_config(&s, &json!({}));
        assert!(cfg_can.skip_all_canfd);
        assert!(cfg_can.existing_candidates.iter().any(|c| matches!(
            &c.transport,
            EnsembleTransport::CanFd { adapter, node_id, .. } if adapter == "zlg0" && *node_id == 3
        )));
    }

    #[test]
    fn offlock_band_dispatch_handles_ensemble_and_file_ops_without_deadlock() {
        let shared = crate::daemon::StateMutex::new(RtlinkDaemonState::initialize(None, None));
        let added = sdo::dispatch(
            &shared,
            "band.ensemble_add",
            &json!({"transport": "virtual", "label": "虚拟测试电机"}),
        )
        .unwrap();
        let mid = added["sound"]["band"]["ensemble"]["members"][0]["id"]
            .as_u64()
            .unwrap();

        let conn = sdo::dispatch(&shared, "band.ensemble_connect", &json!({})).unwrap();
        assert_eq!(conn["sound"]["band"]["ensemble"]["connected"], true);

        let tmp = std::env::temp_dir().join(format!("rtlink_band_test_{}", std::process::id()));
        let proj_path = tmp.with_extension("json");
        let wav_path = tmp.with_extension("wav");

        sdo::dispatch(
            &shared,
            "band.save_project",
            &json!({"path": proj_path.to_string_lossy()}),
        )
        .unwrap();
        assert!(proj_path.is_file());

        sdo::dispatch(
            &shared,
            "band.load_project",
            &json!({"path": proj_path.to_string_lossy()}),
        )
        .unwrap();

        sdo::dispatch(
            &shared,
            "band.export_wav",
            &json!({"path": wav_path.to_string_lossy(), "sampleRateHz": 8000}),
        )
        .unwrap();
        assert!(wav_path.is_file());

        let _ = fs::remove_file(&proj_path);
        let _ = fs::remove_file(&wav_path);

        let disc = sdo::dispatch(&shared, "band.ensemble_disconnect", &json!({})).unwrap();
        assert_eq!(disc["sound"]["band"]["ensemble"]["connected"], false);

        let rem = sdo::dispatch(&shared, "band.ensemble_remove", &json!({"id": mid})).unwrap();
        assert_eq!(
            rem["sound"]["band"]["ensemble"]["members"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );
    }
}
