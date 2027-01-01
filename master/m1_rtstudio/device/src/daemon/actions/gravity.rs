use super::*;

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
        "gravity.capture_ref" => {
            if !state.connected {
                return Err("尚未连接设备, 无法采集基准位置".into());
            }
            let pos = state.gravity_reference_position()?;
            state.gravity.reference_rad = Some(pos);
            state.push_log(
                "info",
                LogSource::Gravity,
                format!(
                    "已采集单摆基准位置: {:.1} deg ({pos:.3} rad)",
                    pos.to_degrees()
                ),
            );
            state.record_gravity_prefs(false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.set_params" => {
            if params.get("idMode").is_some() && state.gravity.identifying() {
                return Err("辨识进行中无法切换辨识模式".into());
            }
            if let Some(value) = params.get("referenceRad") {
                if state.gravity_running() || state.is_drive_enabled() {
                    return Err("请在失能状态恢复重力基准".into());
                }
                let reference = as_f64(value)
                    .filter(|v| v.is_finite())
                    .ok_or("基准位置无效")?;
                state.gravity.reference_rad = Some(reference);
            }
            state.gravity.set_params(params);
            state.record_gravity_prefs(params["fast"] == true);
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "gravity.check_id" => {
            let reference = match params.get("referenceRad") {
                Some(value) => Some(
                    as_f64(value)
                        .filter(|v| v.is_finite())
                        .ok_or("基准位置无效")?,
                ),
                None if state.gravity.mode == rt_shared::gravity::GravityIdMode::FullTurn => None,
                None => state.gravity.reference_rad,
            };
            let result = state.prepare_gravity_id(reference);
            let position = state.txpdo_values.get("output_position_rad").copied();
            Ok(json!({
                "ready": result.is_ok(),
                "reason": result.err(),
                "positionRad": position,
                "referenceRad": reference,
                "errorRad": position.zip(reference).map(|(p, r)| p - r),
                "positionWindowRad": rt_shared::gravity::POSITION_WINDOW_RAD,
                "stopVelocityRadS": rt_shared::gravity::STOP_VELOCITY_RAD_S,
                "maxFeedbackGapS": rt_shared::gravity::MAX_FEEDBACK_GAP_S
            }))
        }
        "gravity.start_id" => {
            if !state.connected {
                return Err("尚未连接设备, 无法启动\"重力辨识\"".into());
            }
            let reference = match state.gravity.mode {
                rt_shared::gravity::GravityIdMode::FullTurn => None,
                rt_shared::gravity::GravityIdMode::Swing => state.gravity.reference_rad,
            };
            let (runner, position) = state.prepare_gravity_id(reference)?;
            let center = runner.center_rad;
            let count = runner.total_waypoints();
            let mode = runner.mode();
            state.gravity.start_identification(runner);
            state.begin_gravity(8, position);
            let message = match mode {
                rt_shared::gravity::GravityIdMode::FullTurn => format!(
                    "已启动整圈慢速重力辨识 (起点 {:.1} deg · 速度 {:.2} rad/s · 360° 均匀采样)",
                    center.to_degrees(),
                    state.gravity.ramp_velocity_rad_s
                ),
                rt_shared::gravity::GravityIdMode::Swing => format!(
                    "已启动单摆重力辨识 (中心 {:.1} deg · 摆角 ±{:.0} deg · {count} 个双向驻留点)",
                    center.to_degrees(),
                    state.gravity.swing_deg
                ),
            };
            state.push_log("info", LogSource::Gravity, message);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.confirm" => {
            if !state.connected {
                return Err("尚未连接设备".into());
            }
            let m = state.gravity.confirm()?;
            state.push_log(
                "info",
                LogSource::Gravity,
                format!(
                    "已应用单摆重力模型: sin={:.4}, cos={:.4} (下垂零位 {:.1} deg)",
                    m.sin_coeff,
                    m.cos_coeff,
                    m.zero_angle_rad().to_degrees()
                ),
            );
            state.record_gravity_prefs(false);
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.discard" => {
            state.gravity.pending_model = None;
            state.push_log("warn", LogSource::Gravity, "已放弃本次重力辨识模型");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.toggle_comp" => {
            if !state.connected {
                return Err("尚未连接设备, 无法开启重力补偿".into());
            }
            if state.gravity.compensating() {
                state.stop_gravity();
                state.push_log("info", LogSource::Gravity, "已停止重力补偿并失能输出");
            } else {
                let Some(model) = state.gravity.active_model() else {
                    return Err("请先完成\"重力辨识\"或设置非零的 sin / cos 重力系数".into());
                };
                state.check_gravity_start()?;
                let effort_unit = state.active_motion_catalog().effort_unit.clone();
                let torque_mode = effort_unit == "N·m";
                let init_key = if torque_mode { "em_torque_nm" } else { "iq_a" };
                let init_eff = state.txpdo_values.get(init_key).copied().unwrap_or(0.0);
                state.gravity.start_compensation(init_eff);
                state.begin_gravity(if torque_mode { 4 } else { 10 }, 0.0);
                state.push_log(
                    "info",
                    LogSource::Gravity,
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
            state.stop_gravity();
            state.push_log("warn", LogSource::Gravity, "已停止重力辨识/补偿流程");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        _ => Err(format!("不支持的重力操作: {method}")),
    }
}
