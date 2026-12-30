use super::{
    catalog::MotionQuantity,
    waveform::{format_offset_number, round_captured_offset},
    *,
};
use rt_shared::sysid::{SysIdPreset, SysIdStepEvent};

#[derive(Default)]
pub(in crate::daemon) struct SysIdLink {
    saved_mode: Option<i8>,
    enable_wait_s: Option<f64>,
    post_enable_hold_s: f64,
    base_target: f64,
    base_id_a: f64,
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn sysid_running(&self) -> bool {
        self.sysid.running()
    }

    pub(in crate::daemon) fn sysid_sweeping(&self) -> bool {
        self.sysid.running() && self.sysid.phase == "running"
    }

    pub(in crate::daemon) fn sysid_torque_loop_enabled(&self) -> Option<bool> {
        self.sdo
            .entries
            .as_deref()
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry["id"] == "sdo.4202")
                    .and_then(|entry| {
                        let raw = if entry["activeValue"].is_null() {
                            &entry["value"]
                        } else {
                            &entry["activeValue"]
                        };
                        raw.as_bool().or_else(|| as_f64(raw).map(|v| v.abs() > 0.5))
                    })
            })
            .or_else(|| {
                self.sdo_values
                    .get("sdo.4202")
                    .and_then(|v| v.as_bool().or_else(|| as_f64(v).map(|n| n.abs() > 0.5)))
            })
    }

    pub(in crate::daemon) fn sysid_id_command(&self, now_s: f64) -> f64 {
        if !self.sysid.running() || self.sysid.config.preset != SysIdPreset::IdClosed {
            let mode = self.motion_mode();
            if self.mode_supports_id_target(mode) && self.is_drive_enabled() {
                let mut id_a = self
                    .manual_ramp
                    .eval_id_at(Instant::now())
                    .unwrap_or_else(|| {
                        self.rxpdo_values
                            .get("id_target")
                            .and_then(as_f64)
                            .filter(|v| v.is_finite())
                            .unwrap_or(0.0)
                    });
                if let Some((lo, hi)) = self.motion_id_bounds() {
                    id_a = id_a.clamp(lo, hi);
                }
                return id_a;
            }
            return 0.0;
        }
        if let Some(runner) = &self.sysid.runner
            && self.sysid.phase == "running"
        {
            return runner.excitation_at(now_s);
        }
        self.sysid_link.base_id_a
    }

    pub(in crate::daemon) fn sysid_preferred_channels(&self) -> Vec<String> {
        if !self.sysid_running() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(2);
        let y = self.sysid.config.output_signal.trim();
        if !y.is_empty() {
            out.push(y.to_owned());
        }
        let u = self.sysid.config.input_signal.trim();
        if !u.is_empty() && u != "excitation" && !out.iter().any(|k| k == u) {
            out.push(u.to_owned());
        }
        out
    }

    pub(in crate::daemon) fn sysid_motion_commands(&self, now_s: f64) -> (f64, f64, f64) {
        if self.sysid.config.preset == SysIdPreset::IdClosed {
            return (0.0, 0.0, 0.0);
        }
        let mut t = self.sysid_link.base_target;
        if let Some(runner) = &self.sysid.runner
            && self.sysid.phase == "running"
        {
            t = runner.excitation_at(now_s);
        }
        (t, 0.0, 0.0)
    }

    pub(in crate::daemon) fn reset_sysid_session(&mut self) {
        if self.sysid_running() {
            self.stop_sysid(None);
        }
        self.sysid_link = SysIdLink::default();
    }

    pub(in crate::daemon) fn stop_sysid(&mut self, aborted_reason: Option<String>) {
        let auto_disable = self.sysid.config.auto_disable || aborted_reason.is_some();
        let mode = i64::from(self.sysid.config.mode);
        self.sysid.stop(aborted_reason);
        self.sysid_link.enable_wait_s = None;
        if auto_disable {
            self.rxpdo_values.insert("controlword".into(), json!(6));
            self.rxpdo_values.insert("target".into(), json!(0.0));
            self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            if let Some(saved) = self.sysid_link.saved_mode.take() {
                self.rxpdo_values.insert("mode".into(), json!(saved));
            }
        } else {
            let neutral = if self.active_motion_catalog().position_target(mode) {
                self.neutral_target(mode)
                    .unwrap_or_else(|_| self.sysid_link.base_target * self.target_shaft_scale(mode))
            } else {
                0.0
            };
            self.rxpdo_values.insert("target".into(), json!(neutral));
            self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            self.sysid_link.saved_mode = None;
        }
    }

    fn abort_sysid(&mut self, reason: impl Into<String>) {
        let msg = reason.into();
        self.stop_sysid(Some(msg.clone()));
        self.push_log("warn", LogSource::SysId, msg);
        self.revision += 1;
    }

    pub(in crate::daemon) fn check_sysid_timeout(&mut self, now: Instant) {
        if self.sysid_running() && !self.fresh_feedback(now) {
            self.abort_sysid("系统辨识反馈超时, 已停止扫频并失能");
        }
    }

    fn check_sysid_drive_health(&self) -> Result<(), String> {
        let tx = &self.txpdo_values;
        let sw = tx.get("statusword").ok_or("缺少驱动器状态反馈")?;
        if *sw as u16 & 8 != 0 || rt_shared::drive_error::words_any(&self.txpdo_fault_words()) {
            return Err("驱动器故障, 已中止系统辨识".into());
        }
        if let Some(flags) = tx.get("valid_flags")
            && (*flags as u8 & 16 != 0)
        {
            return Err("驱动器正在校准, 不能运行系统辨识".into());
        }
        Ok(())
    }

    fn read_signal_from_state(&self, key: &str, t_s: f64) -> Option<f64> {
        if key == "excitation" {
            return self.sysid.runner.as_ref().map(|r| r.excitation_at(t_s));
        }
        self.txpdo_values
            .get(key)
            .or_else(|| self.rxpdo_actual_values.get(key))
            .copied()
            .filter(|v| v.is_finite())
    }

    fn validate_signal_available(&self, key: &str, role: &str) -> Result<(), String> {
        if key == "excitation" {
            return Ok(());
        }
        let live_loaded = !self.txpdo_values.is_empty() || !self.rxpdo_actual_values.is_empty();
        let exists = if live_loaded {
            self.txpdo_values.contains_key(key) || self.rxpdo_actual_values.contains_key(key)
        } else {
            self.profile.pdo.txpdo.iter().any(|e| e.key() == key)
                || self.profile.pdo.rxpdo.iter().any(|e| e.key() == key)
        };
        if !exists {
            return Err(format!("当前设备或通信模式未提供{role}信号 {key}"));
        }
        Ok(())
    }

    pub(in crate::daemon) fn begin_sysid(&mut self) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接设备, 无法启动系统辨识".into());
        }
        if self.external_device.is_some() {
            return Err("当前设备不支持系统辨识".into());
        }
        if self.sysid_running()
            || self.gravity_running()
            || self.sound_injection_busy()
            || self.waveform_running
            || self.manual_ramp.running
            || self.trajectory.running
            || !self.pending_ctrl_pulses.is_empty()
            || !self.pending_flag_pulses.is_empty()
            || self
                .workflow_states
                .values()
                .any(|s| matches!(s, WorkflowPhase::Running { .. }))
        {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        if !self.fresh_feedback(Instant::now()) {
            return Err("设备反馈缺失或已超时, 无法启动系统辨识".into());
        }
        self.check_sysid_drive_health()?;

        self.sysid.config.sanitize();
        let cfg = self.sysid.config.clone();
        match cfg.preset {
            SysIdPreset::TorqueClosed => {
                if self.sysid_torque_loop_enabled() != Some(true) {
                    return Err("力矩环辨识需开启力矩闭环, 请先在控制面板开启力矩闭环".into());
                }
            }
            SysIdPreset::IqClosed | SysIdPreset::IdClosed => {
                if self.sysid_torque_loop_enabled() == Some(true) {
                    return Err("电流环辨识需关闭力矩闭环, 请先在控制面板关闭力矩闭环".into());
                }
            }
            SysIdPreset::PositionClosed | SysIdPreset::VelocityClosed => {}
        }
        let mode = i64::from(cfg.mode);
        self.validate_signal_available(&cfg.input_signal, "输入")?;
        self.validate_signal_available(&cfg.output_signal, "输出")?;

        let pos_mode = cfg.preset == SysIdPreset::PositionClosed;
        let mut base_target = 0.0;
        let mut base_id_a = 0.0;
        if pos_mode {
            let current_pos = self.neutral_target(mode)?;
            if (current_pos - cfg.offset).abs() > 0.35 {
                let aligned = round_captured_offset(current_pos);
                self.sysid.config.offset = aligned;
                self.push_log(
                    "info",
                    LogSource::SysId,
                    format!(
                        "位置扫频偏置已自动对齐到当前位置 {} rad",
                        format_offset_number(aligned)
                    ),
                );
            }
            base_target = self.sysid.config.offset;
        } else if cfg.preset == SysIdPreset::IdClosed {
            base_id_a = cfg.offset;
        } else {
            base_target = cfg.offset;
        }

        let post_enable_hold_s = if self.is_drive_enabled() { 0.0 } else { 0.32 };
        self.sysid_link = SysIdLink {
            saved_mode: Some(self.motion_mode().clamp(-128, 127) as i8),
            enable_wait_s: Some(0.0),
            post_enable_hold_s,
            base_target,
            base_id_a,
        };
        self.waveform_running = false;
        self.manual_ramp.stop();
        self.trajectory.running = false;
        self.excitation_shape = "none".into();
        self.rxpdo_values.insert("mode".into(), json!(cfg.mode));
        self.rxpdo_values.insert("controlword".into(), json!(15));
        self.rxpdo_values.insert(
            "target".into(),
            json!(base_target * self.target_shaft_scale(i64::from(cfg.mode))),
        );
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
        self.sysid.start();
        self.record_sysid_prefs(false);
        self.revision += 1;
        Ok(())
    }

    pub(super) fn step_sysid(&mut self, dt_s: f64) {
        if let Err(reason) = self.advance_sysid(dt_s) {
            self.abort_sysid(reason);
        }
    }

    fn advance_sysid(&mut self, dt_s: f64) -> Result<(), String> {
        self.check_sysid_drive_health()?;
        let mode = self.sysid.config.mode;
        if self.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.0)
            || self.rxpdo_values.get("mode").and_then(as_f64) != Some(f64::from(mode))
        {
            return Err("控制状态已改变, 已中止系统辨识".into());
        }
        let ready = self.is_drive_enabled()
            && self
                .txpdo_values
                .get("feedback_mode")
                .is_none_or(|m| m.round() as i8 == mode);
        if let Some(wait_s) = self.sysid_link.enable_wait_s.as_mut() {
            *wait_s += dt_s;
            if *wait_s > 2.0 {
                return Err("等待使能或模式切换超时, 已中止系统辨识".into());
            }
            if !ready {
                return Ok(());
            }
            if self.sysid_link.post_enable_hold_s > 0.0 {
                self.sysid_link.post_enable_hold_s =
                    (self.sysid_link.post_enable_hold_s - dt_s).max(0.0);
                if self.sysid_link.post_enable_hold_s > 0.0 {
                    return Ok(());
                }
            }
            self.sysid_link.enable_wait_s = None;
            let now_s = self.started.elapsed().as_secs_f64();
            if let Some(runner) = self.sysid.runner.as_mut() {
                runner.anchor_start(now_s);
            }
            self.sysid.phase = "running".into();
            self.sysid.revision = self.sysid.revision.wrapping_add(1);
            self.revision += 1;
        } else if !ready {
            return Err("驱动器已失能或模式改变, 已中止系统辨识".into());
        }
        Ok(())
    }

    pub(in crate::daemon) fn ingest_sysid_from_state(&mut self, t_s: f64) {
        if !self.sysid_sweeping() {
            return;
        }
        let u_key = self.sysid.config.input_signal.clone();
        let y_key = self.sysid.config.output_signal.clone();
        let u_val = self.read_signal_from_state(&u_key, t_s);
        let y_val = self.read_signal_from_state(&y_key, t_s);
        self.ingest_sysid_sample(t_s, u_val, y_val);
    }

    pub(in crate::daemon) fn ingest_sysid_from_scope_row(&mut self, t_s: f64, values: &[f64]) {
        if !self.sysid_sweeping() {
            return;
        }
        let u_val = if self.sysid.config.input_signal == "excitation" {
            self.sysid.runner.as_ref().map(|r| r.excitation_at(t_s))
        } else {
            self.scope_layout
                .channels
                .iter()
                .position(|c| c == &self.sysid.config.input_signal)
                .and_then(|idx| values.get(idx).copied())
                .filter(|v| v.is_finite())
        };
        let y_val = self
            .scope_layout
            .channels
            .iter()
            .position(|c| c == &self.sysid.config.output_signal)
            .and_then(|idx| values.get(idx).copied())
            .filter(|v| v.is_finite());
        self.ingest_sysid_sample(t_s, u_val, y_val);
    }

    fn ingest_sysid_sample(&mut self, t_s: f64, u_val: Option<f64>, y_val: Option<f64>) {
        let (Some(u), Some(y)) = (u_val, y_val) else {
            return;
        };
        let event = match self.sysid.runner.as_mut() {
            Some(runner) => runner.push_sample(t_s, u, y),
            None => return,
        };
        match event {
            SysIdStepEvent::None => {}
            SysIdStepEvent::PointMeasured(_) => {
                self.sysid.revision = self.sysid.revision.wrapping_add(1);
                self.revision += 1;
            }
            SysIdStepEvent::Completed(points) => {
                let metrics = rt_shared::sysid::compute_metrics(&points);
                let bw = metrics
                    .bandwidth_3db_hz
                    .map(|f| format!(" · -3dB 带宽 {f:.2} Hz"))
                    .unwrap_or_default();
                let pm = metrics
                    .phase_margin_deg
                    .map(|p| format!(" · 相位裕度 {p:.1}°"))
                    .unwrap_or_default();
                let coh = metrics
                    .mean_coherence
                    .map(|c| format!(" · 平均相干度 {c:.2}"))
                    .unwrap_or_default();
                let msg = format!(
                    "系统辨识扫频完成 (共 {} 个有效频点{bw}{pm}{coh})",
                    points.len()
                );
                self.stop_sysid(None);
                self.push_log("info", LogSource::SysId, msg);
                self.revision += 1;
            }
        }
    }

    pub(in crate::daemon) fn capture_sysid_offset(&mut self) -> Result<Value, String> {
        if !self.connected {
            return Err("尚未连接设备, 无法读取当前值".into());
        }
        if !self.fresh_feedback(Instant::now()) {
            return Err("当前反馈缺失或已超时, 未修改偏置".into());
        }
        if self.feedback_calibrating() {
            return Err("设备正在校准, 当前反馈无效, 未修改偏置".into());
        }
        let (raw_val, unit, value_label) = match self.sysid.config.preset {
            SysIdPreset::PositionClosed => {
                let (v, _, lbl) =
                    self.read_live_quantity_feedback(MotionQuantity::Position, "rad")?;
                (v, "rad", lbl)
            }
            SysIdPreset::VelocityClosed => {
                let (v, _, lbl) =
                    self.read_live_quantity_feedback(MotionQuantity::Velocity, "rad/s")?;
                (v, "rad/s", lbl)
            }
            SysIdPreset::TorqueClosed => {
                let (v, _, lbl) =
                    self.read_live_quantity_feedback(MotionQuantity::Effort, "N·m")?;
                (v, "N·m", lbl)
            }
            SysIdPreset::IqClosed => {
                let (v, _, lbl) = self.read_live_quantity_feedback(MotionQuantity::Effort, "A")?;
                (v, "A", lbl)
            }
            SysIdPreset::IdClosed => {
                let id_a = self
                    .txpdo_values
                    .get("id_a")
                    .copied()
                    .filter(|v| v.is_finite())
                    .ok_or("未读取到 d 轴电流反馈, 无法设为偏置")?;
                (id_a, "A", "当前 d 轴电流")
            }
        };
        let offset = round_captured_offset(raw_val);
        self.sysid.config.offset = offset;
        self.sysid.revision = self.sysid.revision.wrapping_add(1);
        self.record_sysid_prefs(false);
        self.revision += 1;
        let formatted = format_offset_number(offset);
        let text = if unit.is_empty() {
            formatted
        } else {
            format!("{formatted} {unit}")
        };
        self.push_log(
            "info",
            LogSource::SysId,
            format!("已将扫频直流偏置设为{value_label} {text}"),
        );
        Ok(json!({
            "ok": true,
            "offset": offset,
            "message": format!("偏置已设为 {text}"),
            "state": self.build_fast_state()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_state() -> RtlinkDaemonState {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.txpdo_values.insert("statusword".into(), 0x0027 as f64);
        s.txpdo_values.insert("feedback_mode".into(), 9.0);
        s.txpdo_values.insert("valid_flags".into(), 0x07 as f64);
        s.txpdo_values.insert("output_velocity_rad_s".into(), 0.0);
        s.txpdo_values.insert("output_position_rad".into(), 0.25);
        s.txpdo_values.insert("iq_a".into(), 0.0);
        s.observe_motion_feedback(Instant::now(), Some(1));
        s
    }

    #[test]
    fn sysid_actions_run_closed_loop_sweep_and_pin_and_export() {
        let mut s = connected_state();
        execute_state_action(
            &mut s,
            "sysid.set_params",
            &json!({
                "preset": "velocity_closed",
                "spacing": "linear",
                "startHz": 2.0,
                "endHz": 6.0,
                "stepHz": 2.0,
                "settleS": 0.1,
                "dwellS": 0.5,
                "amplitude": 2.0,
                "offset": 0.0
            }),
        )
        .unwrap();
        assert_eq!(s.sysid.config.frequency_grid(), vec![2.0, 4.0, 6.0]);

        execute_state_action(&mut s, "sysid.start", &json!({})).unwrap();
        assert!(s.sysid_running());
        assert_eq!(s.sysid.phase, "enabling");

        s.step_sysid(0.01);
        assert_eq!(s.sysid.phase, "running");

        let t_base = s.started.elapsed().as_secs_f64();
        let fc = 4.0;
        let dt = 0.002;
        let alpha = dt / (1.0 / (std::f64::consts::TAU * fc) + dt);
        let mut vel = 0.0;
        for step in 0..2500 {
            if !s.sysid_running() {
                break;
            }
            let t = t_base + step as f64 * dt;
            let (u_cmd, _, _) = s.compute_effective_motion_commands(0x0027, t);
            vel += alpha * (u_cmd - vel);
            s.txpdo_values.insert("output_velocity_rad_s".into(), vel);
            s.queue_scope_sample(t);
        }

        assert!(!s.sysid_running());
        assert_eq!(s.sysid.phase, "completed");
        assert_eq!(s.sysid.points.len(), 3);
        assert!((s.sysid.points[1].mag_db + 3.01).abs() < 0.4);
        assert!(s.sysid.metrics.bandwidth_3db_hz.is_some());

        execute_state_action(&mut s, "sysid.pin_reference", &json!({"label": "基线"})).unwrap();
        assert_eq!(s.sysid.reference.as_ref().unwrap().label, "基线");

        let csv_resp = execute_state_action(&mut s, "sysid.export_csv", &json!({})).unwrap();
        let exported = PathBuf::from(csv_resp["path"].as_str().unwrap());
        assert!(exported.is_file());
        let _ = fs::remove_file(&exported);
    }

    #[test]
    fn disabling_drive_aborts_running_sysid() {
        let mut s = connected_state();
        execute_state_action(&mut s, "sysid.start", &json!({})).unwrap();
        assert!(s.sysid_running());

        let blocked = execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes": {"rxpdo.target": 5.0}}),
        );
        assert!(blocked.is_err());
        assert!(s.sysid_running());

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes": {"rxpdo.controlword": 6}}),
        )
        .unwrap();
        assert!(!s.sysid_running());
        assert_eq!(s.sysid.phase, "aborted");
    }

    #[test]
    fn d_axis_current_and_torque_loop_guards_route_correctly() {
        let mut s = connected_state();
        s.txpdo_values.insert("id_a".into(), 0.0);
        s.txpdo_values.insert("load_torque_nm".into(), 0.0);
        s.txpdo_values.insert("feedback_mode".into(), 10.0);

        let _ = execute_state_action(
            &mut s,
            "sysid.set_params",
            &json!({"preset": "torque_closed"}),
        );
        let blocked_torque = execute_state_action(&mut s, "sysid.start", &json!({}));
        assert!(blocked_torque.is_err());

        s.sdo_values.insert("sdo.4202".into(), json!(1));
        let _ = execute_state_action(&mut s, "sysid.set_params", &json!({"preset": "id_closed"}));
        let blocked_id = execute_state_action(&mut s, "sysid.start", &json!({}));
        assert!(blocked_id.is_err());

        s.sdo_values.insert("sdo.4202".into(), json!(0));
        let _ = execute_state_action(
            &mut s,
            "sysid.set_params",
            &json!({
                "preset": "id_closed",
                "spacing": "linear",
                "startHz": 5.0,
                "endHz": 10.0,
                "stepHz": 5.0,
                "settleS": 0.0,
                "dwellS": 0.2,
                "amplitude": 1.0,
                "offset": 0.5
            }),
        );
        execute_state_action(&mut s, "sysid.start", &json!({})).unwrap();
        s.step_sysid(0.01);
        let t_now = s.started.elapsed().as_secs_f64();
        assert_eq!(
            s.compute_effective_motion_commands(0x0027, t_now),
            (0.0, 0.0, 0.0)
        );
        assert!((s.sysid_id_command(t_now) - 0.5).abs() < 0.25);
    }
}
