use super::*;

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
        "sound.demo" => {
            state.audio.midi_reset();
            state.audio.unload();
            state.midi.load_demo();
            state.push_log("info", LogSource::Sound, "已加载内置示例曲目: Nokia Tune");
            state.record_sound_prefs(None, Some(("demo", None)), false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.set_notes" => {
            if params.get("unloadAudio").and_then(Value::as_bool) != Some(false) {
                state.audio.unload();
            }
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let mut parsed = Vec::new();
            if let Some(arr) = params.get("notes").and_then(Value::as_array) {
                for item in arr {
                    if let Some(a) = item.as_array()
                        && let (Some(p), Some(s), Some(d)) = (
                            a.first().and_then(Value::as_u64),
                            a.get(1).and_then(as_f64),
                            a.get(2).and_then(as_f64),
                        )
                    {
                        let v = a.get(3).and_then(Value::as_u64).unwrap_or(108) as u8;
                        parsed.push((p as u8, s, d, v));
                    }
                }
            }
            state.audio.midi_reset();
            state.midi.load_notes(name, parsed);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.load" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少 MIDI 文件路径".to_owned())?;
            state.audio.midi_reset();
            state.audio.unload();
            state.midi.load_path(Path::new(p))?;
            state.push_log(
                "info",
                LogSource::Sound,
                format!(
                    "已加载 MIDI 曲目: {} ({} 条轨道)",
                    state.midi.song.name,
                    state.midi.song.tracks.len()
                ),
            );
            state.record_sound_prefs(None, Some(("midi", Some(p))), false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.set" => {
            let prev_link = state.midi.velocity_link;
            let prev_tone = state.midi.tone;
            let prev_rate = state.midi.rate;
            let prev_transpose = state.midi.transpose;
            state.midi.set_params(params);
            if state.midi.tone != prev_tone {
                state.audio.set_tone(state.midi.tone);
            }
            if state.band.active
                && ((state.midi.rate - prev_rate).abs() > 1e-6
                    || state.midi.transpose != prev_transpose)
            {
                state.audio.band_sync_project(
                    &state.band.project,
                    state.band.loop_enabled,
                    state.midi.rate,
                    state.midi.transpose,
                );
            }
            if state.midi.velocity_link != prev_link
                && state.midi.velocity_link == rt_shared::sound::VelocityLinkMode::MusicToVelocity
                && state.connected
                && !matches!(state.motion_mode(), 3 | 9)
            {
                state.push_log(
                    "info",
                    LogSource::Sound,
                    "已选择\"乐动转速\"模式, 请切换至速度模式 (CSV / PV) 以输出联动转速",
                );
            }
            state.record_sound_prefs(Some(params), None, params["fast"] == true);
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "sound.toggle_play" => {
            if !state.connected {
                return Err("尚未连接设备, 无法开启电机发声".into());
            }
            if state.transport == "ethercat"
                && (!state.has_ethercat_pdo()
                    || (state.ethercat_pdo_active && !state.ethercat_has_rx_tuning))
            {
                return Err(
                    if state.ethercat_pdo_active && !state.ethercat_has_rx_tuning {
                        "当前 EtherCAT 协议/PDO 档位不含发声槽位 (请使用 J-Link 或包含调参组的原生 ABD-FOC EtherCAT)".into()
                    } else {
                        "当前 EtherCAT 设备不支持周期 PDO 发声".into()
                    },
                );
            }
            if state.gravity_running() {
                return Err("重力控制进行中, 无法开启电机发声".into());
            }
            state.midi_preview_auto_disable = false;
            state.midi.clip_end_s = None;
            state.midi.live_all_off();
            state.band.stop();
            state.audio.band_stop();
            state.audio.kb_reset();
            state.audio.stop_mic();
            state.audio.pause();
            if state.midi.playing && !state.midi.paused {
                state.midi.pause();
                state.audio.midi_reset();
                state.push_log("info", LogSource::Sound, "已暂停电机发声");
            } else {
                state.auto_enable_drive_safely()?;
                if state.midi.position_s >= state.midi.duration_s() - 0.02 {
                    state.midi.position_s = 0.0;
                }
                state.midi.playing = true;
                state.midi.paused = false;
                state.midi.scrubbing = false;
                state.midi.settings_dirty = true;
                state.last_sound_step_at = Instant::now();
                state.push_log(
                    "info",
                    LogSource::Sound,
                    format!("开始电机发声: {}", state.midi.song.name),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.preview_clip" => {
            if !state.connected {
                return Err("尚未连接设备, 无法试播片段".into());
            }
            if state.transport == "ethercat"
                && (!state.has_ethercat_pdo()
                    || (state.ethercat_pdo_active && !state.ethercat_has_rx_tuning))
            {
                return Err(
                    if state.ethercat_pdo_active && !state.ethercat_has_rx_tuning {
                        "当前 EtherCAT 协议/PDO 档位不含发声槽位 (请使用 J-Link 或包含调参组的原生 ABD-FOC EtherCAT)".into()
                    } else {
                        "当前 EtherCAT 设备不支持周期 PDO 发声".into()
                    },
                );
            }
            if state.gravity_running() {
                return Err("重力控制进行中, 无法开启电机发声".into());
            }
            let dur = state.midi.duration_s();
            if dur <= 0.05 {
                return Err("当前曲目没有可播放的音符".into());
            }
            let start_s = params
                .get("startS")
                .and_then(as_f64)
                .unwrap_or(0.0)
                .clamp(0.0, (dur - 0.05).max(0.0));
            let end_s = params
                .get("endS")
                .and_then(as_f64)
                .unwrap_or(dur)
                .clamp((start_s + 0.05).min(dur), dur);
            let was_disabled = !state.is_drive_enabled()
                && state.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.0);
            state.auto_enable_drive_safely()?;
            state.midi.stop();
            state.audio.midi_reset();
            state.midi.stop_pulse_pending = false;
            state.midi.seek(start_s);
            state.midi.clip_end_s = Some(end_s);
            state.midi.playing = true;
            state.midi.paused = false;
            state.midi.scrubbing = false;
            state.midi.settings_dirty = true;
            state.midi_preview_auto_disable = was_disabled;
            state.last_sound_step_at = Instant::now();
            state.push_log(
                "info",
                LogSource::Sound,
                format!(
                    "试播所选片段: {} ({start_s:.2}s~{end_s:.2}s)",
                    state.midi.song.name
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.stop" => {
            state.midi.stop();
            state.audio.kb_reset();
            state.audio.midi_reset();
            if state.midi_preview_auto_disable {
                state.midi_preview_auto_disable = false;
                state.auto_disable_drive_if_pending();
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sound.seek" => {
            if let Some(pos) = params.get("positionS").and_then(as_f64) {
                state.midi.seek(pos);
            }
            if let Some(scrubbing) = params.get("scrubbing").and_then(Value::as_bool) {
                state.midi.scrubbing = scrubbing && state.midi.playing && !state.midi.paused;
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "sound.live_note" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            if state.transport == "ethercat"
                && (!state.has_ethercat_pdo()
                    || (state.ethercat_pdo_active && !state.ethercat_has_rx_tuning))
            {
                return Err(
                    if state.ethercat_pdo_active && !state.ethercat_has_rx_tuning {
                        "当前 EtherCAT 协议/PDO 档位不含发声槽位 (请使用 J-Link 或包含调参组的原生 ABD-FOC EtherCAT)".into()
                    } else {
                        "当前 EtherCAT 设备不支持周期 PDO 发声".into()
                    },
                );
            }
            if state.gravity_running() {
                return Err("重力控制进行中, 无法演奏".into());
            }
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
            let sustain = params
                .get("sustain")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let use_pcm_kb = state.supports_pcm_audio() && !state.audio.mic_active;
            if on {
                state.auto_enable_drive_safely()?;
                if state.midi.playing && !state.midi.paused {
                    state.midi.pause();
                    state.audio.midi_reset();
                }
                if use_pcm_kb {
                    state.midi.live_all_off();
                    state.audio.set_tone(state.midi.tone);
                    state.audio.kb_note_on(pitch, velocity);
                } else {
                    state.audio.kb_reset();
                    state.midi.live_note_on(pitch, velocity);
                }
            } else {
                if use_pcm_kb || state.audio.is_kb_active() {
                    state.audio.kb_note_off(pitch, sustain);
                }
                state.midi.live_note_off_with_sustain(pitch, sustain);
            }
            Ok(json!({"ok": true}))
        }
        "sound.live_dampen" => {
            state.midi.live_dampen_fading();
            state.audio.kb_dampen_fading();
            Ok(json!({"ok": true}))
        }
        "sound.live_all_off" => {
            state.midi.live_all_off();
            state.audio.kb_all_off();
            Ok(json!({"ok": true}))
        }
        "audio.unload" => {
            state.audio.unload();
            state.record_sound_prefs(None, Some(("demo", None)), false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "audio.toggle_play" => {
            if !state.connected {
                return Err("尚未连接设备, 无法推流播放音频".into());
            }
            if state.gravity_running() {
                return Err("重力控制进行中, 无法播放音频".into());
            }
            if !state.supports_pcm_audio() {
                return Err("当前固件或连接方式不支持实时音频推流, 请使用 J-Link / ABD-FOC EtherCAT / CAN-FD 并烧录最新固件".into());
            }
            state.midi.stop();
            state.band.stop();
            state.audio.band_stop();
            if state.audio.playing && !state.audio.paused {
                state.audio.pause();
                state.push_log("info", LogSource::Sound, "已暂停 MP3 推流播放");
            } else {
                state.auto_enable_drive_safely()?;
                state.audio.resume_or_start()?;
                let name = state
                    .audio
                    .track
                    .as_ref()
                    .map_or("音频", |t| t.name.as_str())
                    .to_owned();
                state.push_log(
                    "info",
                    LogSource::Sound,
                    format!("开始推流播放音频: {name}"),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "audio.stop" => {
            state.audio.stop();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "audio.seek" => {
            if let Some(pos) = params.get("positionS").and_then(as_f64) {
                state.audio.seek(pos);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "audio.mic_stop" => {
            state.audio.stop_mic();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "audio.mic_set" => {
            let gain = params.get("gain").and_then(as_f64).map(|v| v as f32);
            let noise_gate = params.get("noiseGate").and_then(Value::as_bool);
            let source = params
                .get("source")
                .and_then(Value::as_str)
                .map(crate::daemon::mic_capture::AudioSourceKind::parse);
            let device_id = params
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_owned);
            state
                .audio
                .set_mic_params(gain, noise_gate, source, device_id)?;
            state.record_audio_mic_prefs(params["fast"] == true);
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        _ => Err(format!("不支持的发声操作: {method}")),
    }
}

pub(in crate::daemon) fn dispatch_shared(
    shared: &Mutex<RtlinkDaemonState>,
    method: &str,
    params: &Value,
) -> Option<Result<Value, String>> {
    if !matches!(
        method,
        "sound.load"
            | "audio.load"
            | "audio.live_devices"
            | "audio.mic_toggle"
            | "audio.mic_set"
            | "audio.record_start"
            | "audio.record_stop"
    ) {
        return None;
    }
    Some((|| -> Result<Value, String> {
        let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
        super::check_assistant_context(&state, method, params)?;
        if state.external_device.is_some() {
            return Err("当前设备不支持电机发声".into());
        }
        match method {
            "sound.load" => {
                let p = params["path"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| "缺少 MIDI 文件路径".to_owned())?
                    .to_owned();
                drop(state);
                let loaded = rt_shared::sound::MidiSong::load_file(Path::new(&p))?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                state.audio.unload();
                state.midi.load_song(loaded);
                let log_msg = format!(
                    "已加载 MIDI 曲目: {} ({} 条轨道)",
                    state.midi.song.name,
                    state.midi.song.tracks.len()
                );
                state.push_log("info", LogSource::Sound, log_msg);
                state.record_sound_prefs(None, Some(("midi", Some(&p))), false);
                state.revision += 1;
                Ok(state.build_full_state())
            }
            "audio.load" => {
                let p = params["path"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| "缺少音频文件路径".to_owned())?
                    .to_owned();
                drop(state);
                let track = rt_shared::sound::decode_audio_file(Path::new(&p))?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                let summary = format!(
                    "已加载音频: {} ({:.1}s · {} Hz → {} Hz)",
                    track.name, track.duration_s, track.source_sample_rate_hz, track.sample_rate_hz
                );
                state.midi.stop();
                state.audio.load_track(track);
                state.push_log("info", LogSource::Sound, summary);
                state.record_sound_prefs(None, Some(("audio", Some(&p))), false);
                state.revision += 1;
                Ok(state.build_full_state())
            }
            "audio.live_devices" => {
                drop(state);
                let devices = crate::daemon::mic_capture::list_input_devices();
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                state.audio.set_live_devices(devices);
                state.revision += 1;
                Ok(state.build_full_state())
            }
            "audio.mic_toggle" => {
                if state.jog_deadline.is_some() {
                    return Err("限时试转尚未结束, 请先失能".into());
                }
                if state.fault_reset.is_some() {
                    return Err("正在清除故障, 请等待设备确认".into());
                }
                let requested_source = params
                    .get("source")
                    .and_then(Value::as_str)
                    .map(crate::daemon::mic_capture::AudioSourceKind::parse);
                let requested_device = params
                    .get("deviceId")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let switching_source =
                    requested_source.is_some_and(|s| s != state.audio.live_source);
                if state.audio.mic_active && !switching_source {
                    state.audio.stop_mic();
                    state.push_log("info", LogSource::Sound, "已停止电机扬声器/麦克风");
                    state.revision += 1;
                    return Ok(state.build_full_state());
                }
                if !state.connected {
                    return Err("尚未连接设备, 无法开启电机扬声器/麦克风".into());
                }
                if state.gravity_running() {
                    return Err("重力控制进行中, 无法开启实时音频流".into());
                }
                if !state.supports_pcm_audio() {
                    if !state.has_seqlock_mailbox() {
                        return Err("当前固件或连接方式不支持实时音频流, 请使用 J-Link / ABD-FOC EtherCAT / CAN-FD 并烧录最新固件".into());
                    }
                    return Err("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
                }
                state.midi.stop();
                state.band.stop();
                state.audio.band_stop();
                let (src, dev_id, gain, noise_gate, tone, need_devices) = state
                    .audio
                    .prepare_mic_start(requested_source, requested_device);
                let expected_session = state.device_session.as_ref().map(|s| s.id);
                drop(state);
                let devices = need_devices.then(crate::daemon::mic_capture::list_input_devices);
                let cap = crate::daemon::mic_capture::MicCapture::start(
                    src, &dev_id, gain, noise_gate, tone,
                )?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                if let Some(devs) = devices {
                    state.audio.set_live_devices(devs);
                }
                if !state.connected
                    || state.gravity_running()
                    || state.sysid_running()
                    || state.fault_reset.is_some()
                    || state.device_session.as_ref().map(|s| s.id) != expected_session
                {
                    drop(state);
                    drop(cap);
                    return Err("设备状态已变化, 未开启实时音频".into());
                }
                state.auto_enable_drive_safely()?;
                let label = state.audio.attach_mic(cap);
                state.record_audio_mic_prefs(false);
                state.push_log(
                    "info",
                    LogSource::Sound,
                    format!("已开启实时音频 ({label})"),
                );
                state.revision += 1;
                Ok(state.build_full_state())
            }
            "audio.mic_set" => {
                let gain = params.get("gain").and_then(as_f64).map(|v| v as f32);
                let noise_gate = params.get("noiseGate").and_then(Value::as_bool);
                let source = params
                    .get("source")
                    .and_then(Value::as_str)
                    .map(crate::daemon::mic_capture::AudioSourceKind::parse);
                let device_id = params
                    .get("deviceId")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let fast = params["fast"] == true;
                if state
                    .audio
                    .apply_mic_params_no_restart(gain, noise_gate, source, device_id)
                {
                    let (src, dev_id, g, ng, tone, need_devices) =
                        state.audio.prepare_mic_start(None, None);
                    let expected_session = state.device_session.as_ref().map(|s| s.id);
                    drop(state);
                    let devices = need_devices.then(crate::daemon::mic_capture::list_input_devices);
                    let cap =
                        crate::daemon::mic_capture::MicCapture::start(src, &dev_id, g, ng, tone)?;
                    state = shared.lock().map_err(|_| "服务状态不可用")?;
                    if let Some(devs) = devices {
                        state.audio.set_live_devices(devs);
                    }
                    if !state.connected
                        || state.device_session.as_ref().map(|s| s.id) != expected_session
                    {
                        drop(state);
                        drop(cap);
                        return Err("设备状态已变化, 请重试".into());
                    }
                    state.audio.attach_mic(cap);
                }
                state.record_audio_mic_prefs(fast);
                state.revision += 1;
                let res = if fast {
                    state.build_fast_state()
                } else {
                    state.build_full_state()
                };
                Ok(res)
            }
            "audio.record_start" => {
                let dev = params
                    .get("deviceId")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let (dev_id, need_devices) = state.audio.prepare_record_start(dev);
                drop(state);
                let devices = need_devices.then(crate::daemon::mic_capture::list_input_devices);
                let cap = crate::daemon::mic_capture::MicCapture::start_recording(&dev_id)?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                if let Some(devs) = devices {
                    state.audio.set_live_devices(devs);
                }
                let label = state.audio.attach_recorder(cap);
                state.record_audio_mic_prefs(false);
                state.push_log("info", LogSource::Sound, format!("开始录音 ({label})"));
                state.revision += 1;
                Ok(state.build_full_state())
            }
            "audio.record_stop" => {
                let save = params.get("save").and_then(Value::as_bool).unwrap_or(true);
                if !save {
                    state.audio.cancel_recording();
                    state.push_log("info", LogSource::Sound, "已取消录音");
                    state.revision += 1;
                    return Ok(state.build_full_state());
                }
                let Some((cap, seq)) = state.audio.detach_recorder() else {
                    state.revision += 1;
                    return Ok(state.build_full_state());
                };
                drop(state);
                let track =
                    crate::daemon::audio_stream::AudioStreamHost::finalize_recording_capture(
                        cap, seq,
                    )?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                let summary = format!("录音已完成: {} ({:.1}s)", track.name, track.duration_s);
                state.midi.stop();
                state.audio.load_track(track);
                state.push_log("info", LogSource::Sound, summary);
                state.revision += 1;
                Ok(state.build_full_state())
            }
            _ => unreachable!(),
        }
    })())
}
