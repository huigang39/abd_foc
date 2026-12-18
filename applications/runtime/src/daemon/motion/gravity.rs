use super::*;
use actuator_motion::gravity::{
    GravityIdRunner, GravityStep, MAX_FEEDBACK_GAP_S, POSITION_WINDOW_RAD, STOP_SPEED_RAD_S,
};

#[derive(Default)]
pub(in crate::daemon) struct GravityLink {
    saved_mode: Option<i8>,
    last_frame: Option<Instant>,
    last_sequence: Option<u32>,
    enable_wait_s: Option<f64>,
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn gravity_running(&self) -> bool {
        self.gravity.running()
    }

    pub(in crate::daemon) fn reset_gravity_session(&mut self) {
        if self.gravity_running() {
            self.stop_gravity();
        }
        self.gravity_link = GravityLink::default();
    }

    pub(in crate::daemon) fn stop_gravity(&mut self) {
        self.gravity.stop();
        self.gravity_link.enable_wait_s = None;
        self.rxpdo_values.insert("controlword".into(), json!(6));
        self.rxpdo_values.insert("target".into(), json!(0.0));
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
        if let Some(mode) = self.gravity_link.saved_mode.take() {
            self.rxpdo_values.insert("mode".into(), json!(mode));
        }
    }

    fn abort_gravity(&mut self, reason: impl Into<String>) {
        self.stop_gravity();
        self.push_log("warn", "gravity", reason);
        self.revision += 1;
    }

    // All three transports update this timestamp on a new feedback frame,
    // including when the gravity controller is idle.
    pub(super) fn fresh_feedback(&self, now: Instant) -> bool {
        self.gravity_link
            .last_frame
            .is_some_and(|t| now.saturating_duration_since(t).as_secs_f64() <= MAX_FEEDBACK_GAP_S)
    }

    pub(in crate::daemon) fn check_gravity_timeout(&mut self, now: Instant) {
        if self.gravity_running() && !self.fresh_feedback(now) {
            self.abort_gravity("重力控制反馈超时，已撤销使能请求并清零目标");
        }
    }

    fn gravity_pose(&self) -> Result<(f64, f64), String> {
        let tx = &self.txpdo_values;
        let sw = tx.get("statusword").ok_or("缺少驱动器状态反馈")?;
        if *sw as u16 & 8 != 0 || tx.get("fault_bits").is_some_and(|f| *f != 0.0) {
            return Err("驱动器故障，已中止重力控制".into());
        }
        if let Some(flags) = tx.get("valid_flags") {
            if *flags as u8 & 16 != 0 {
                return Err("驱动器正在校准，不能运行重力控制".into());
            }
            if *flags as u8 & 2 == 0 {
                return Err("输出轴位置反馈无效".into());
            }
        }
        let pos = tx
            .get("output_position_rad")
            .filter(|v| v.is_finite())
            .ok_or("缺少有效的输出轴位置反馈")?;
        let speed = tx
            .get("output_speed_rad_s")
            .or_else(|| tx.get("output_velocity_rad_s"))
            .filter(|v| v.is_finite())
            .ok_or("缺少有效的输出轴速度反馈")?;
        Ok((*pos, *speed))
    }

    fn gravity_effort(&self, unit: &str) -> Result<f64, String> {
        let tx = &self.txpdo_values;
        let (key, mask) = if unit == "A" {
            ("iq_a", 0)
        } else if self
            .profile
            .pdo
            .txpdo
            .iter()
            .any(|e| e.key() == "load_torque_nm")
            || tx.contains_key("load_torque_nm")
        {
            ("load_torque_nm", 4)
        } else {
            ("em_torque_nm", 128)
        };
        if mask != 0 && tx.get("valid_flags").is_some_and(|f| *f as u8 & mask == 0) {
            return Err(format!("反馈标志无效，无法使用 {key} 进行重力辨识"));
        }
        tx.get(key)
            .copied()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("缺少有效的 {key} 反馈"))
    }

    pub(in crate::daemon) fn check_gravity_start(&self) -> Result<(f64, f64), String> {
        if self.gravity_running()
            || self.midi.playing
            || self.waveform_running
            || !self.pending_ctrl_pulses.is_empty()
            || !self.pending_flag_pulses.is_empty()
            || self
                .workflow_states
                .values()
                .any(|s| matches!(s, WorkflowPhase::Running { .. }))
        {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        if !self.connected || !self.fresh_feedback(Instant::now()) {
            return Err("输出轴反馈缺失或已超时".into());
        }
        self.gravity_pose()
    }

    pub(in crate::daemon) fn gravity_reference_position(&self) -> Result<f64, String> {
        let (pos, speed) = self.check_gravity_start()?;
        if speed.abs() > STOP_SPEED_RAD_S {
            return Err("输出轴尚未静止，请等待摆臂稳定".into());
        }
        Ok(pos)
    }

    pub(in crate::daemon) fn prepare_gravity_id(
        &self,
        reference: Option<f64>,
    ) -> Result<(GravityIdRunner, f64), String> {
        let pos = self.gravity_reference_position()?;
        let runner = self.gravity.prepare(reference, pos)?;
        self.gravity_effort(&self.motion_catalog.effort_unit)?;
        Ok((runner, pos))
    }

    pub(in crate::daemon) fn begin_gravity(&mut self, mode: i8, target: f64) {
        self.gravity_link.saved_mode = Some(
            self.rxpdo_values
                .get("mode")
                .and_then(as_f64)
                .map(|v| v.round() as i8)
                .unwrap_or(9),
        );
        self.gravity_link.enable_wait_s = Some(0.0);
        self.waveform_running = false;
        self.excitation_shape = "none".into();
        self.rxpdo_values.insert("mode".into(), json!(mode));
        self.rxpdo_values.insert("controlword".into(), json!(15));
        self.rxpdo_values.insert("target".into(), json!(target));
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
    }

    pub(in crate::daemon) fn step_gravity(&mut self, now: Instant, sequence: Option<u32>) {
        self.check_gravity_timeout(now);
        if sequence.is_some() && sequence == self.gravity_link.last_sequence {
            return;
        }
        self.gravity_link.last_sequence = sequence;
        let Some(last) = self.gravity_link.last_frame.replace(now) else {
            return;
        };
        if !self.gravity_running() {
            return;
        }
        let dt_s = now.saturating_duration_since(last).as_secs_f64();
        if dt_s > 0.0
            && let Err(reason) = self.advance_gravity(dt_s)
        {
            self.abort_gravity(reason);
        }
    }

    fn advance_gravity(&mut self, dt_s: f64) -> Result<(), String> {
        let (pos, speed) = self.gravity_pose()?;
        let unit = self.motion_catalog.effort_unit.as_str();
        let identifying = self.gravity.identifying();
        let effort = if identifying {
            Some(self.gravity_effort(unit)?)
        } else {
            None
        };
        let mode = if identifying {
            8
        } else if unit == "N·m" {
            4
        } else {
            10
        };
        if self.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.0)
            || self.rxpdo_values.get("mode").and_then(as_f64) != Some(mode as f64)
        {
            return Err("控制请求发生变化，已中止重力控制".into());
        }
        let ready = self.is_drive_enabled()
            && self
                .txpdo_values
                .get("feedback_mode")
                .is_none_or(|m| *m == mode as f64);
        if let Some(wait_s) = self.gravity_link.enable_wait_s.as_mut() {
            if identifying {
                let target = self
                    .rxpdo_values
                    .get("target")
                    .and_then(as_f64)
                    .ok_or("缺少位置指令")?;
                if (pos - target).abs() > POSITION_WINDOW_RAD || speed.abs() > STOP_SPEED_RAD_S {
                    return Err("使能过程中输出轴偏移或未静止，已中止重力辨识".into());
                }
            }
            *wait_s += dt_s;
            if *wait_s > 1.0 {
                return Err("等待使能或模式切换超时，已中止重力控制".into());
            }
            if !ready {
                return Ok(());
            }
            self.gravity_link.enable_wait_s = None;
        } else if !ready {
            return Err("驱动器失能或模式改变，已中止重力控制".into());
        }

        match self.gravity.step(dt_s, pos, speed, effort)? {
            GravityStep::Command {
                target,
                waypoint_changed,
            } => {
                self.rxpdo_values.insert("target".into(), json!(target));
                if waypoint_changed {
                    self.revision += 1;
                }
            }
            GravityStep::Completed(model) => {
                let message = format!(
                    "重力辨识采集完成 (幅值 {:.3} {unit} · 下垂零位 {:.1} deg · RMS {:.3})，请点击「写入」或「放弃」",
                    model.amplitude(),
                    model.zero_angle_rad().to_degrees(),
                    model.fit_rms
                );
                self.stop_gravity();
                self.push_log("info", "gravity", message);
                self.revision += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
