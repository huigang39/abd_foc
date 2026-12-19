use super::*;

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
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
            let prev_link = state.midi.speed_link;
            state.midi.set_params(params);
            if state.midi.speed_link != prev_link
                && state.midi.speed_link == actuator_motion::midi::SpeedLinkMode::MusicToSpeed
                && state.connected
                && !matches!(state.motion_mode(), 3 | 9)
            {
                state.push_log(
                    "info",
                    "midi",
                    "已选择「乐动转速」模式，请切换至速度模式 (CSV / PV) 以输出联动转速",
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.toggle_play" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法播放 MIDI".into());
            }
            if state.transport == "ethercat" && !state.has_ethercat_pdo() {
                return Err("当前 EtherCAT 设备不支持周期 PDO 发声".into());
            }
            if state.gravity_running() {
                return Err("重力控制进行中，无法播放 MIDI".into());
            }
            if state.midi.playing && !state.midi.paused {
                state.midi.pause();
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
                state.midi.seek(pos);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        _ => Err(format!("未知 rtlink RPC 方法: {method}")),
    }
}
