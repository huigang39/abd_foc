use super::*;

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
        "acoustic.stop" => {
            state.stop_acoustic_cal(true);
            state.push_log("info", LogSource::Sound, "已中止声学辨识");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "acoustic.toggle_comp" => {
            let next = params
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(!state.acoustic.comp_enabled);
            if next && state.acoustic.active_profile.is_none() {
                return Err("尚未完成声学辨识, 暂无可用的声学补偿曲线".into());
            }
            state.acoustic.comp_enabled = next;
            state.acoustic.revision += 1;
            state.sync_acoustic_comp_to_audio();
            state.record_acoustic_prefs(false);
            state.push_log(
                "info",
                LogSource::Sound,
                if next {
                    "已开启声学补偿"
                } else {
                    "已关闭声学补偿 (原声直通)"
                },
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "acoustic.set_params" => {
            let limit_a = state.midi_current_limit_a();
            let recomp = state.acoustic.apply_params(params, limit_a);
            if recomp {
                state.sync_acoustic_comp_to_audio();
            }
            state.record_acoustic_prefs(params["fast"] == true);
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "acoustic.select_profile" => {
            let key = params
                .get("motorKey")
                .and_then(Value::as_str)
                .ok_or_else(|| "缺少电机标识 motorKey".to_owned())?;
            if !state.acoustic.select_profile(key) {
                return Err("未找到对应的声学辨识数据".into());
            }
            state.sync_acoustic_comp_to_audio();
            state.record_acoustic_prefs(false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "acoustic.delete_profile" => {
            let key = params
                .get("motorKey")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| state.acoustic.motor_key.clone());
            state.acoustic.delete_profile(&key);
            state.sync_acoustic_comp_to_audio();
            state.record_acoustic_prefs(false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "acoustic.start" => {
            let (dev_id, need_devices, simulated, motor_key, motor_label, auto_disable) =
                state.prepare_acoustic_start(params)?;
            if need_devices {
                state.audio.refresh_live_devices();
            }
            let mic = if simulated {
                None
            } else {
                Some(crate::daemon::mic_capture::MicCapture::start_acoustic_monitor(&dev_id)?)
            };
            state.begin_acoustic_run(mic, simulated, motor_key, motor_label, auto_disable)?;
            state.revision += 1;
            Ok(state.build_full_state())
        }
        _ => Err(format!("未知声学辨识方法: {method}")),
    }
}
