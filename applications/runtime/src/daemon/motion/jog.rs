//! One-shot commands. A timed jog is revoked by the transport loop, not by the chat or UI.
use super::*;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn motion_ready(&self, now: Instant) -> bool {
        self.connected
            && self.fresh_feedback(now)
            && self
                .txpdo_values
                .get("statusword")
                .is_some_and(|s| s.is_finite() && (*s as u16 & 8) == 0)
            && self.txpdo_values.get("fault_bits").is_none_or(|f| *f == 0.)
            && self.fault_reset.is_none()
            && !self.gravity_running()
            && !self.midi.playing
            && !self.feedback_calibrating()
            && self.running_calibration().is_none()
            && !self.waveform_running
            && self.excitation_shape == "none"
            && self.pending_ctrl_pulses.is_empty()
            && self.pending_flag_pulses.is_empty()
    }

    pub(in crate::daemon) fn guarded_motion(
        &mut self,
        method: &str,
        p: &Value,
    ) -> Result<(), String> {
        let session = p["expectedSessionId"].as_i64().ok_or("缺少设备会话")?;
        let mode = self.motion_mode();
        if self.device_session.as_ref().map(|s| s.id) != Some(session)
            || p["expectedMode"].as_i64() != Some(mode)
            || !self.motion_ready(Instant::now())
            || self.jog_deadline.is_some()
        {
            return Err("设备、模式或反馈状态不符，未下发运动指令".into());
        }
        let (unit, span) = self.motion_catalog.target(mode);
        match method {
            "control.enable_neutral" => {
                if self.disable_available()
                    || self.rxpdo_values.get("controlword").and_then(as_f64) == Some(15.)
                    || unit.is_empty()
                {
                    return Err("驱动器状态不允许重新使能".into());
                }
                let target = self.neutral_target(mode)?;
                self.apply_neutral_target(mode, target, false);
                self.rxpdo_values.insert("controlword".into(), json!(15));
                self.push_log(
                    "info",
                    "control",
                    "AI 助手 · 已确认使能，使用中性目标并清零前馈",
                );
            }
            "control.jog" => {
                if mode != 9
                    || unit != "rad/s"
                    || !self.is_drive_enabled()
                    || self.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.)
                    || ["target", "velocity_ff", "torque_ff"]
                        .iter()
                        .any(|k| self.rxpdo_values.get(*k).and_then(as_f64).unwrap_or(0.) != 0.)
                {
                    return Err("试转要求 CSV 已使能，目标和前馈均为零".into());
                }
                let speed = p["speed"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v != 0. && v.abs() <= span)
                    .ok_or("试转速度超出当前模式范围")?;
                let ms = p["durationMs"]
                    .as_u64()
                    .filter(|n| (100..=60000).contains(n))
                    .ok_or("单次试转时长应为 100 至 60000 ms")?;
                self.apply_neutral_target(mode, speed, false);
                self.jog_deadline = Some(Instant::now() + Duration::from_millis(ms));
                self.push_log(
                    "info",
                    "control",
                    format!("AI 助手 · 已确认试转 {speed} rad/s，{ms} ms 后失能"),
                );
            }
            _ => return Err("未知运动指令".into()),
        }
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        Ok(())
    }

    pub(in crate::daemon) fn check_jog(&mut self, now: Instant) {
        let Some(deadline) = self.jog_deadline else {
            return;
        };
        if now < deadline
            && self.motion_ready(now)
            && self.is_drive_enabled()
            && self.motion_mode() == 9
        {
            return;
        }
        self.jog_deadline = None;
        let mode = self.motion_mode();
        if let Ok(target) = self.neutral_target(mode) {
            self.apply_neutral_target(mode, target, false);
        }
        self.rxpdo_values.insert("controlword".into(), json!(6));
        self.last_cmd_write_at = None;
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        self.push_log("info", "control", "限时试转结束，已撤销使能并清零速度");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jog_is_session_bound_never_enables_and_expires_in_the_transport_loop() {
        let root = tempfile::tempdir().unwrap();
        let mut s = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.base_dir = Some(root.path().to_owned());
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":9,"unit":"rad/s","quantity":"velocity","defaultSpan":1.0}
            ]}]}));
        s.apply_profile(profile, None);
        s.begin_records(&json!("2")).unwrap();
        s.connected = true;
        s.rxpdo_values.insert("mode".into(), json!(9));
        s.txpdo_values.insert("statusword".into(), 35.);
        s.step_gravity(Instant::now(), Some(1));
        let id = s.device_session.as_ref().unwrap().id;
        let mut p = json!({"expectedSessionId":id,"expectedMode":9,"speed":0.01,"durationMs":2000});
        assert!(s.guarded_motion("control.jog", &p).is_err());
        s.guarded_motion("control.enable_neutral", &p).unwrap();
        assert_eq!(s.rxpdo_values["target"], 0.);
        s.txpdo_values.insert("statusword".into(), 39.);
        for (key, invalid) in [
            ("expectedSessionId", json!(id + 1)),
            ("expectedMode", json!(8)),
            ("durationMs", json!(0)),
            ("durationMs", json!(60001)),
            ("speed", json!(-2.0)),
        ] {
            let saved = p[key].clone();
            p[key] = invalid;
            assert!(s.guarded_motion("control.jog", &p).is_err());
            p[key] = saved;
        }
        s.step_gravity(Instant::now(), Some(2));
        s.guarded_motion("control.jog", &p).unwrap();
        assert_eq!(s.rxpdo_values["target"], 0.01);
        assert!(s.guarded_motion("control.jog", &p).is_err());
        let conflict = handle_rpc_request(&mut s, &json!({
            "method":"control.write","params":{"writes":{"rxpdo.target":0.5}}
        }));
        assert!(conflict["error"].is_object());
        assert_eq!(s.rxpdo_values["target"], 0.01);
        s.check_jog(s.jog_deadline.unwrap());
        assert!(s.jog_deadline.is_none());
        assert_eq!(s.rxpdo_values["target"], 0.);
        assert_eq!(s.rxpdo_values["controlword"], 6);
        s.step_gravity(Instant::now(), Some(3));
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.guarded_motion("control.jog", &p).unwrap();
        // Even with 2 s left, a fault revokes the jog on the next tick.
        s.txpdo_values.insert("fault_bits".into(), 1.);
        s.check_jog(Instant::now());
        assert!(s.jog_deadline.is_none());
        assert_eq!(s.rxpdo_values["controlword"], 6);
        assert_eq!(s.rxpdo_values["target"], 0.);
    }
}
