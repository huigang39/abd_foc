use super::*;

const PP_ACK_FALLBACK_TIMEOUT: Duration = Duration::from_millis(120);

fn canonical_f32_bits(value: f32) -> u32 {
    if value == 0.0 {
        0.0_f32.to_bits()
    } else {
        value.to_bits()
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(in crate::daemon) enum PpPhase {
    #[default]
    Idle,
    Lowering,
    Raising {
        target_bits: u32,
    },
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::daemon) struct PpFeedback {
    pub statusword: u16,
    pub mode: Option<i8>,
    pub echo_controlword: Option<u16>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(in crate::daemon) struct PpSetpoint {
    pub phase: PpPhase,
    pub delivered_bits: Option<u32>,
    pub force_trigger: bool,
    pub phase_started_at: Option<Instant>,
    pub last_feedback: Option<PpFeedback>,
}

impl PpSetpoint {
    pub(in crate::daemon) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(in crate::daemon) fn clear_pending(&mut self) {
        self.phase = PpPhase::Idle;
        self.delivered_bits = None;
        self.force_trigger = false;
        self.phase_started_at = None;
    }

    pub(in crate::daemon) fn request_trigger(&mut self) {
        self.force_trigger = true;
    }

    pub(in crate::daemon) fn require_lower_before_raise(&mut self, now: Instant) {
        if self.phase == PpPhase::Idle {
            self.phase = PpPhase::Lowering;
            self.phase_started_at = Some(now);
        }
    }

    pub(in crate::daemon) fn handshake_active(&self) -> bool {
        self.phase != PpPhase::Idle || self.force_trigger
    }

    pub(in crate::daemon) fn take_tchl_raise(&mut self) -> bool {
        if self.phase == PpPhase::Lowering {
            self.phase = PpPhase::Idle;
            self.phase_started_at = None;
            return false;
        }
        std::mem::take(&mut self.force_trigger)
    }

    pub(in crate::daemon) fn observe_feedback(
        &mut self,
        fb: PpFeedback,
        desired_mode: i8,
        desired_cw: u16,
        now: Instant,
    ) {
        self.last_feedback = Some(fb);
        let faulted = (fb.statusword & 0x0008) != 0;
        if desired_mode != 1 || faulted || desired_cw != 15 {
            self.clear_pending();
            return;
        }
        let enabled = (fb.statusword & 0x006f) == 0x0027;
        let fb_is_pp = fb.mode.is_none_or(|m| m == 1);
        if !enabled || !fb_is_pp {
            self.phase = PpPhase::Idle;
            self.delivered_bits = None;
            self.phase_started_at = None;
            return;
        }
        let sw_ack = (fb.statusword & 0x1000) != 0;
        let echo_high = fb.echo_controlword.map(|w| (w & 0x0010) != 0);
        let timed_out = self
            .phase_started_at
            .is_some_and(|t| now.saturating_duration_since(t) >= PP_ACK_FALLBACK_TIMEOUT);
        match self.phase {
            PpPhase::Raising { target_bits } => {
                let acked = sw_ack && echo_high.unwrap_or(true);
                if acked || timed_out {
                    self.delivered_bits = Some(target_bits);
                    self.phase = PpPhase::Lowering;
                    self.phase_started_at = Some(now);
                }
            }
            PpPhase::Lowering => {
                let cleared = !sw_ack && !echo_high.unwrap_or(false);
                if cleared || timed_out {
                    self.phase = PpPhase::Idle;
                    self.phase_started_at = None;
                }
            }
            PpPhase::Idle => {}
        }
    }

    pub(in crate::daemon) fn plan(
        &self,
        stepped_cw: u16,
        statusword: u16,
        desired_mode: i8,
        desired_cw: u16,
        eff_target: f32,
        now: Instant,
    ) -> (u16, f32, Self) {
        let mut next = *self;
        let faulted = (statusword & 0x0008) != 0;
        if desired_mode != 1 || faulted || desired_cw != 15 {
            next.clear_pending();
            return (stepped_cw, eff_target, next);
        }
        let enabled = (statusword & 0x006f) == 0x0027;
        let fb_is_pp = self
            .last_feedback
            .and_then(|fb| fb.mode)
            .is_none_or(|m| m == 1);
        if !enabled || stepped_cw != 15 || !fb_is_pp || !eff_target.is_finite() {
            next.phase = PpPhase::Idle;
            next.delivered_bits = None;
            next.phase_started_at = None;
            return (stepped_cw, eff_target, next);
        }
        let timed_out = self
            .phase_started_at
            .is_some_and(|t| now.saturating_duration_since(t) >= PP_ACK_FALLBACK_TIMEOUT);
        match self.phase {
            PpPhase::Raising { target_bits } => {
                if timed_out {
                    next.delivered_bits = Some(target_bits);
                    next.phase = PpPhase::Lowering;
                    next.phase_started_at = Some(now);
                    return (stepped_cw, eff_target, next);
                }
                return (stepped_cw | 0x0030, f32::from_bits(target_bits), next);
            }
            PpPhase::Lowering => {
                if timed_out {
                    next.phase = PpPhase::Idle;
                    next.phase_started_at = None;
                } else {
                    return (stepped_cw, eff_target, next);
                }
            }
            PpPhase::Idle => {}
        }

        let target_bits = canonical_f32_bits(eff_target);
        if next.delivered_bits.is_none() && !next.force_trigger {
            next.delivered_bits = Some(target_bits);
            return (stepped_cw, eff_target, next);
        }
        let needs_trigger = next.force_trigger || next.delivered_bits != Some(target_bits);
        if !needs_trigger {
            return (stepped_cw, eff_target, next);
        }

        let sw_ack = (statusword & 0x1000) != 0;
        let echo_high = self
            .last_feedback
            .and_then(|fb| fb.echo_controlword)
            .is_some_and(|w| (w & 0x0010) != 0);
        if sw_ack || echo_high {
            next.phase = PpPhase::Lowering;
            next.phase_started_at = Some(now);
            return (stepped_cw, eff_target, next);
        }

        next.phase = PpPhase::Raising { target_bits };
        next.force_trigger = false;
        next.phase_started_at = Some(now);
        (stepped_cw | 0x0030, eff_target, next)
    }
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn refresh_external_position_if_stale(&mut self) {
        if !self.connected || self.fresh_feedback(Instant::now()) {
            return;
        }
        if let Some(fsa) = self.fsa_active.as_mut()
            && let Ok(pos) = fsa.poll_fresh_position()
        {
            self.txpdo_values.insert("output_position_rad".into(), pos);
            self.observe_motion_feedback(Instant::now(), None);
        } else if let Some(co) = self.canopen_active.as_ref() {
            self.txpdo_values
                .insert("output_position_rad".into(), co.pos_rad);
            self.observe_motion_feedback(Instant::now(), None);
        }
    }

    pub(in crate::daemon) fn neutral_target(&self, mode: i64) -> Result<f64, String> {
        if mode == -124 {
            return Ok(100.0);
        }
        if !self.active_motion_catalog().position_target(mode) {
            return Ok(0.);
        }
        if !self.connected || !self.fresh_feedback(Instant::now()) {
            return Err("当前位置反馈缺失或已超时, 未修改目标".into());
        }
        let tx = &self.txpdo_values;
        if self.feedback_calibrating() {
            return Err("输出轴位置反馈无效, 未修改目标".into());
        }
        if tx
            .get("valid_flags")
            .is_some_and(|v| !v.is_finite() || *v as u32 & 2 == 0)
        {
            if self.sensorless_active() {
                return Ok(0.);
            }
            return Err("输出轴位置反馈无效, 未修改目标".into());
        }
        let position = tx
            .get("output_position_rad")
            .copied()
            .ok_or("未读取到输出轴位置, 未修改目标")?;
        let target = match self.active_motion_catalog().target(mode).0 {
            "rad" | "" => position,
            "deg" => position.to_degrees(),
            _ => return Err("位置目标与输出轴反馈单位不匹配, 未修改目标".into()),
        } * self.target_shaft_scale(mode);
        if !(target as f32).is_finite() {
            return Err("输出轴位置数值无效, 未修改目标".into());
        }
        Ok(target)
    }

    pub(in crate::daemon) fn reset_target(&mut self, params: &Value) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接设备".into());
        }
        if params["deviceSessionId"] != json!(self.device_session.as_ref().map(|s| s.id)) {
            return Err("设备或模式已切换, 未修改目标".into());
        }
        if !params["mode"].is_null()
            && as_f64(&params["mode"]).filter(|m| m.fract() == 0. && (-128.0..=127.0).contains(m))
                == Some(self.motion_mode() as f64)
        {
            return Ok(());
        }
        if as_f64(&params["expectedMode"]) != Some(self.motion_mode() as f64) {
            return Err("设备或模式已切换, 未修改目标".into());
        }
        if self.gravity_running()
            || self.sysid_running()
            || self.acoustic.running
            || self.feedback_calibrating()
            || self
                .workflow_states
                .values()
                .any(|w| matches!(w, WorkflowPhase::Running { .. }))
        {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        if self.midi.velocity_link == rt_shared::sound::VelocityLinkMode::MusicToVelocity {
            self.midi
                .set_velocity_link(rt_shared::sound::VelocityLinkMode::Off);
        }
        let mode = if params["mode"].is_null() {
            self.motion_mode()
        } else {
            let requested = as_f64(&params["mode"])
                .filter(|m| m.fract() == 0. && (-128.0..=127.0).contains(m))
                .ok_or("控制模式无效")?;
            if !self
                .active_motion_catalog()
                .options
                .iter()
                .any(|m| as_f64(&m["value"]) == Some(requested))
            {
                return Err("设备不支持该控制模式".into());
            }
            let next_mode = requested as i64;
            if let Some(tchl) = &self.tchl_active {
                let cur_mit = tchl.mit_mapped || self.motion_mode() == -6;
                let next_mit = next_mode == -6;
                if cur_mit != next_mit && self.disable_available() {
                    return Err("切换 MIT 模式需要重映射 EtherCAT PDO, 请先失能后再切换".into());
                }
            }
            next_mode
        };
        if self.active_motion_catalog().position_target(mode) {
            self.refresh_external_position_if_stale();
        }
        let target = self.neutral_target(mode)?;
        let position = self.active_motion_catalog().position_target(mode);
        let mode_changed = !params["mode"].is_null();
        self.apply_neutral_target(mode, target, mode_changed);
        if mode_changed {
            self.sync_trajectory_for_mode();
        }
        self.flush_external_control_now();
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        if mode == -124 {
            self.push_log("info", LogSource::Control, "下桥占空比已设为 100%");
        } else if position {
            let unit = self.active_motion_catalog().target(mode).0;
            self.push_log(
                "info",
                LogSource::Control,
                format!("目标设为当前位置 {target:.6} {unit}, 速度和力矩前馈已清零"),
            );
        } else {
            self.push_log("info", LogSource::Control, "目标与前馈已归零");
        }
        Ok(())
    }

    pub(in crate::daemon) fn apply_neutral_target(
        &mut self,
        mode: i64,
        target: f64,
        set_mode: bool,
    ) {
        let mut writes = serde_json::Map::new();
        if set_mode {
            writes.insert("rxpdo.mode".into(), json!(mode));
        }
        writes.insert("rxpdo.target".into(), json!(target));
        writes.insert("rxpdo.velocity_ff".into(), json!(0.));
        writes.insert("rxpdo.torque_ff".into(), json!(0.));
        writes.insert("rxpdo.id_target".into(), json!(0.));
        let mut arm_pp = false;
        let mut need_lower = false;
        if mode == 1 && self.active_motion_catalog().position_target(mode) {
            let word = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .unwrap_or(6.) as u16;
            let absolute = word & !0x70;
            if word != absolute {
                writes.insert("rxpdo.controlword".into(), json!(absolute));
            }
            if absolute == 15 && self.is_drive_enabled() {
                let last = self
                    .rxpdo_actual_values
                    .get("rx_controlword")
                    .copied()
                    .unwrap_or(0.) as u16;
                arm_pp = true;
                need_lower = (last | word) & 0x10 != 0;
            }
        }
        self.waveform_running = false;
        self.manual_ramp.stop();
        self.trajectory.running = false;
        self.excitation_shape = "none".into();
        self.apply_declarative_writes(&writes);
        if arm_pp {
            self.pp_setpoint.request_trigger();
            if need_lower {
                self.pp_setpoint.require_lower_before_raise(Instant::now());
            }
        } else {
            self.pp_setpoint.clear_pending();
        }
    }

    pub(in crate::daemon) fn observe_pp_feedback(
        &mut self,
        statusword: u16,
        mode: Option<i8>,
        echo_controlword: Option<u16>,
        now: Instant,
    ) {
        let desired_mode = self.motion_mode().clamp(-128, 127) as i8;
        let desired_cw = self.desired_controlword();
        self.pp_setpoint.observe_feedback(
            PpFeedback {
                statusword,
                mode,
                echo_controlword,
            },
            desired_mode,
            desired_cw,
            now,
        );
    }

    pub(in crate::daemon) fn plan_pp_command(
        &self,
        stepped_cw: u16,
        statusword: u16,
        desired_mode: i8,
        eff_target: f32,
        now: Instant,
    ) -> (u16, f32, PpSetpoint) {
        self.pp_setpoint.plan(
            stepped_cw,
            statusword,
            desired_mode,
            self.desired_controlword(),
            eff_target,
            now,
        )
    }

    pub(in crate::daemon) fn preview_pp_command(
        &self,
        stepped_cw: u16,
        statusword: u16,
        desired_mode: i8,
        eff_target: f32,
    ) -> (u16, f32) {
        let (cw, target, _) = self.plan_pp_command(
            stepped_cw,
            statusword,
            desired_mode,
            eff_target,
            Instant::now(),
        );
        (cw, target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(mode: i64) -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":1,"quantity":"position","unit":"rad"},
                {"value":8,"quantity":"position","unit":"rad"},
                {"value":-128,"quantity":"position","unit":"rad"},
                {"value":9,"quantity":"velocity","unit":"rad/s"},
                {"value":72,"quantity":"position","unit":"deg"},
                {"value":73,"quantity":"position","unit":"mm"}
            ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state.rxpdo_values = [
            ("mode", json!(mode)),
            ("target", json!(2.5)),
            ("velocity_ff", json!(1.2)),
            ("torque_ff", json!(-1.)),
            ("controlword", json!(15)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        state
            .txpdo_values
            .insert("output_position_rad".into(), -260.098);
        state.txpdo_values.insert("motor_position_rad".into(), 2.98);
        state.txpdo_values.insert("statusword".into(), 39.);
        state.txpdo_values.insert("valid_flags".into(), 239.);
        state
    }

    #[test]
    fn position_reset_latches_latest_multiturn_feedback_and_cancels_excitation() {
        for mode in [1, 8, -128, 72] {
            let mut s = fixture(mode);
            s.waveform_running = true;
            s.excitation_shape = "sine".into();
            s.observe_motion_feedback(Instant::now(), Some(1));
            let result =
                execute_state_action(&mut s, "pdo.zero", &json!({"expectedMode": mode})).unwrap();
            let expected = if mode == 72 {
                (-260.098_f64).to_degrees()
            } else {
                -260.098
            };
            assert_eq!(result["rxpdoValues"]["target"], expected);
            assert_eq!(result["motionResetRevision"], s.revision);
            assert!(!s.waveform_running);
            s.txpdo_values.insert("output_position_rad".into(), 1.25);
            assert_eq!(
                s.compute_effective_motion_commands(39, 0.2),
                (expected, 0., 0.)
            );
            assert_eq!(s.rxpdo_values["controlword"], 15);
        }
    }

    #[test]
    fn position_mode_change_is_atomic_and_never_falls_back_to_zero() {
        let mut s = fixture(9);
        let change = json!({"expectedMode":9,"mode":8});
        let original = s.rxpdo_values.clone();
        s.observe_motion_feedback(Instant::now() - Duration::from_secs(1), None);
        assert!(s.reset_target(&change).is_err());
        s.observe_motion_feedback(Instant::now(), None);
        assert!(s.reset_target(&json!({"expectedMode":8})).is_err());
        assert!(
            s.reset_target(&json!({"expectedMode":9,"deviceSessionId":1}))
                .is_err()
        );
        assert!(
            s.reset_target(&json!({"expectedMode":9,"mode":73}))
                .is_err()
        );
        s.txpdo_values.insert("valid_flags".into(), 237.);
        assert!(s.reset_target(&change).is_err());
        s.txpdo_values.insert("valid_flags".into(), 239.);
        s.txpdo_values
            .insert("output_position_rad".into(), f64::NAN);
        assert!(s.reset_target(&change).is_err());
        s.txpdo_values.remove("output_position_rad");
        assert!(s.reset_target(&change).is_err());
        assert_eq!(s.rxpdo_values, original);
        s.txpdo_values.insert("output_position_rad".into(), 136.75);
        s.reset_target(&change).unwrap();
        assert_eq!(s.motion_mode(), 8);
        assert_eq!(s.rxpdo_values["target"], 136.75);
        s.reset_target(&json!({"expectedMode":8,"mode":9})).unwrap();
        assert_eq!(s.compute_effective_motion_commands(39, 1.), (0., 0., 0.));
    }

    #[test]
    fn non_position_targets_are_zero_without_pose_and_explicit_zero_is_still_valid() {
        for mode in [3, 4, 9, 10] {
            let mut s = fixture(mode);
            s.txpdo_values.remove("output_position_rad");
            s.reset_target(&json!({"expectedMode":mode})).unwrap();
            for key in ["target", "velocity_ff", "torque_ff", "id_target"] {
                assert_eq!(s.rxpdo_values[key], 0.);
            }
        }
        let mut s = fixture(8);
        execute_state_action(&mut s, "pdo.write", &json!({"writes":{"rxpdo.target":0.0}})).unwrap();
        assert_eq!(s.rxpdo_values["target"], 0.);
    }

    #[test]
    fn pp_hold_sets_immediate_absolute_edge_and_never_queues_enable() {
        let mut s = fixture(1);
        let now = Instant::now();
        s.rxpdo_values.insert("controlword".into(), json!(0x5f));
        s.observe_motion_feedback(now, None);
        s.reset_target(&json!({"expectedMode":1})).unwrap();
        assert_eq!(s.rxpdo_values["controlword"], 15);
        let target = s.rxpdo_values["target"].as_f64().unwrap() as f32;
        let (cw, _, next) = s.plan_pp_command(15, 39, 1, target, now);
        assert_eq!(cw, 15);
        s.pp_setpoint = next;
        s.observe_pp_feedback(0x0027, Some(1), Some(15), now);
        let (cw, _, next) = s.plan_pp_command(15, 39, 1, target, now);
        assert_eq!(cw, 0x3f);
        assert_eq!(s.preview_pp_command(6, 39, 1, target).0, 6);
        assert_eq!(s.preview_pp_command(15, 33, 1, target).0, 15);
        s.pp_setpoint = next;
        s.observe_pp_feedback(0x1027, Some(1), Some(0x3f), now);
        let (cw, _, next) = s.plan_pp_command(15, 0x1027, 1, target, now);
        assert_eq!(cw, 15);
        s.pp_setpoint = next;
        s.observe_pp_feedback(0x0027, Some(1), Some(15), now);
        assert_eq!(s.preview_pp_command(15, 39, 1, target).0, 15);
        assert!(s.pending_ctrl_pulses.is_empty());
        s.reset_target(&json!({"expectedMode":1})).unwrap();
        s.apply_declarative_writes(json!({"rxpdo.controlword":6}).as_object().unwrap());
        assert_eq!(s.pp_setpoint.phase, PpPhase::Idle);
        assert!(!s.pp_setpoint.force_trigger);
    }

    #[test]
    fn stop_and_reenable_capture_separate_positions_and_disable_survives_lost_pose() {
        let mut s = fixture(8);
        s.waveform_running = true;
        s.observe_motion_feedback(Instant::now(), None);
        execute_state_action(&mut s, "waveform.toggle", &json!({"running": false})).unwrap();
        assert_eq!(s.rxpdo_values["target"], -260.098);
        s.txpdo_values.remove("output_position_rad");
        execute_state_action(&mut s, "device.enable", &Value::Null).unwrap();
        assert_eq!(s.rxpdo_values["controlword"], 6);
        s.txpdo_values.insert("statusword".into(), 33.);
        assert!(execute_state_action(&mut s, "device.enable", &Value::Null).is_err());
        assert_eq!(s.rxpdo_values["controlword"], 6);
        s.txpdo_values.insert("output_position_rad".into(), 8.9);
        s.observe_motion_feedback(Instant::now(), None);
        execute_state_action(&mut s, "device.enable", &Value::Null).unwrap();
        assert_eq!(s.rxpdo_values["target"], 8.9);
        assert_eq!(s.rxpdo_values["controlword"], 15);
    }

    #[test]
    fn zero_works_during_midi_and_disengages_music_to_velocity() {
        let mut s = fixture(9);
        s.midi.playing = true;
        s.midi
            .set_velocity_link(rt_shared::sound::VelocityLinkMode::MusicToVelocity);
        s.midi.linked_velocity_rad_s = 1.8;
        let (eff_t, _, _) = s.compute_effective_motion_commands(39, 0.0);
        assert!(eff_t > 1.0);
        execute_state_action(&mut s, "pdo.zero", &json!({"expectedMode": 9})).unwrap();
        assert!(s.midi.playing, "zeroing target must not stop MIDI playback");
        assert_eq!(
            s.midi.velocity_link,
            rt_shared::sound::VelocityLinkMode::Off
        );
        assert_eq!(s.rxpdo_values["target"], 0.);
        assert_eq!(s.compute_effective_motion_commands(39, 0.0), (0., 0., 0.));
    }

    #[test]
    fn midi_current_limit_uses_firmware_and_sdo_not_torque_span() {
        let mut s = fixture(9);
        let mut profile = DeviceProfile::default();
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":9,"quantity":"velocity","unit":"rad/s","defaultSpan":5.0},
                {"value":10,"quantity":"effort","unit":"N·m","defaultSpan":1.05}
            ]}]}));
        s.apply_profile(profile, None);
        assert_eq!(s.midi_current_limit_a(), 15.0);
        s.sdo_values
            .insert("actuator.ratedCurrentA".into(), json!(10.889));
        assert!((s.midi_current_limit_a() - 10.889).abs() < 1e-6);
        s.sdo_values
            .insert("actuator.maxCurrentA".into(), json!(33.234));
        s.sdo_values.insert("board.maxCurrentA".into(), json!(25.0));
        assert!((s.midi_current_limit_a() - 25.0).abs() < 1e-6);
        s.diagnostics
            .accept(rt_shared::model::status::DiagnosticFrame {
                sound: Some(rt_shared::model::status::SoundDiagnostics {
                    amplitude_a: 2.0,
                    available_a: 20.0,
                    current_limit_a: 22.5,
                }),
                ..Default::default()
            });
        assert!((s.midi_current_limit_a() - 22.5).abs() < 1e-6);
    }

    #[test]
    fn pp_pdo_write_triggers_echo_confirmed_handshake_and_retargets_cleanly() {
        let mut s = fixture(1);
        let t0 = Instant::now();
        s.observe_pp_feedback(0x0027, Some(1), Some(0x000f), t0);
        let (cw, target, next) = s.plan_pp_command(15, 0x0027, 1, 2.5, t0);
        assert_eq!(cw, 0x000f);
        assert_eq!(target, 2.5);
        s.pp_setpoint = next;

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":1.25}}),
        )
        .unwrap();

        let (cw, target, next) = s.plan_pp_command(15, 0x0027, 1, 1.25, t0);
        assert_eq!(cw, 0x003f);
        assert_eq!(target, 1.25);
        s.pp_setpoint = next;

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":-0.75}}),
        )
        .unwrap();
        let (cw, target, next) =
            s.plan_pp_command(15, 0x0027, 1, -0.75, t0 + Duration::from_millis(2));
        assert_eq!(cw, 0x003f);
        assert_eq!(target, 1.25);
        s.pp_setpoint = next;

        s.observe_pp_feedback(0x1027, Some(1), Some(0x003f), t0 + Duration::from_millis(4));
        let (cw, target, next) =
            s.plan_pp_command(15, 0x1027, 1, -0.75, t0 + Duration::from_millis(4));
        assert_eq!(cw, 0x000f);
        assert_eq!(target, -0.75);
        s.pp_setpoint = next;

        s.observe_pp_feedback(0x0027, Some(1), Some(0x000f), t0 + Duration::from_millis(6));
        let (cw, target, next) =
            s.plan_pp_command(15, 0x0027, 1, -0.75, t0 + Duration::from_millis(6));
        assert_eq!(cw, 0x003f);
        assert_eq!(target, -0.75);
        s.pp_setpoint = next;

        s.observe_pp_feedback(0x1027, Some(1), Some(0x003f), t0 + Duration::from_millis(8));
        let (cw, _, next) = s.plan_pp_command(15, 0x1027, 1, -0.75, t0 + Duration::from_millis(8));
        assert_eq!(cw, 0x000f);
        s.pp_setpoint = next;
        s.observe_pp_feedback(
            0x0027,
            Some(1),
            Some(0x000f),
            t0 + Duration::from_millis(10),
        );
        let (cw, _, next) = s.plan_pp_command(15, 0x0027, 1, -0.75, t0 + Duration::from_millis(10));
        assert_eq!(cw, 0x000f);
        s.pp_setpoint = next;

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":-0.75}}),
        )
        .unwrap();
        let (cw, target, _) =
            s.plan_pp_command(15, 0x0027, 1, -0.75, t0 + Duration::from_millis(12));
        assert_eq!(cw, 0x003f);
        assert_eq!(target, -0.75);
    }

    #[test]
    fn pp_waits_for_mode_switch_and_recovers_on_ack_timeout() {
        let mut s = fixture(8);
        let t0 = Instant::now();
        s.observe_pp_feedback(0x1027, Some(8), Some(0x000f), t0);
        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.mode":1,"rxpdo.target":0.6}}),
        )
        .unwrap();

        let (cw, _, next) = s.plan_pp_command(15, 0x1027, 1, 0.6, t0);
        assert_eq!(cw, 0x000f);
        s.pp_setpoint = next;

        s.observe_pp_feedback(0x0027, Some(1), Some(0x000f), t0 + Duration::from_millis(5));
        let (cw, target, next) =
            s.plan_pp_command(15, 0x0027, 1, 0.6, t0 + Duration::from_millis(5));
        assert_eq!(cw, 0x003f);
        assert_eq!(target, 0.6);
        s.pp_setpoint = next;

        let (cw, _, next) = s.plan_pp_command(
            15,
            0x0027,
            1,
            0.6,
            t0 + Duration::from_millis(5) + PP_ACK_FALLBACK_TIMEOUT,
        );
        assert_eq!(cw, 0x000f);
        s.pp_setpoint = next;

        let (cw, _, next) = s.plan_pp_command(
            15,
            0x0027,
            1,
            0.9,
            t0 + Duration::from_millis(5) + PP_ACK_FALLBACK_TIMEOUT * 2,
        );
        assert_eq!(cw, 0x003f);
        s.pp_setpoint = next;
        assert!(matches!(s.pp_setpoint.phase, PpPhase::Raising { .. }));
    }

    #[test]
    fn pp_neutral_enable_does_not_pulse_until_explicit_target_or_waveform() {
        let mut s = fixture(1);
        let t0 = Instant::now();
        s.rxpdo_values.insert("controlword".into(), json!(6));
        s.txpdo_values.insert("statusword".into(), 0x0021 as f64);
        s.observe_motion_feedback(t0, Some(1));
        execute_state_action(&mut s, "device.enable", &Value::Null).unwrap();
        s.txpdo_values.insert("statusword".into(), 0x0027 as f64);
        s.observe_pp_feedback(0x0027, Some(1), Some(0x000f), t0);
        let neutral = s.rxpdo_values["target"].as_f64().unwrap() as f32;
        let (cw, _, next) = s.plan_pp_command(15, 0x0027, 1, neutral, t0);
        assert_eq!(cw, 0x000f);
        s.pp_setpoint = next;

        let (cw, target, _) = s.plan_pp_command(15, 0x0027, 1, neutral + 0.2, t0);
        assert_eq!(cw, 0x003f);
        assert_eq!(target, neutral + 0.2);
    }

    #[test]
    fn asc_defaults_on_load_with_full_lower_bridge_duty_and_preserves_manual_switch() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":9,"quantity":"velocity","unit":"rad/s"},
                {"value":10,"quantity":"effort","unit":"A"},
                {"value":-124,"quantity":"duty","unit":"%","defaultSpan":100.0}
            ]}]}));
        s.apply_profile(profile, None);
        assert_eq!(s.motion_mode(), -124);
        assert_eq!(s.rxpdo_values["target"], 100.0);

        s.connected = true;
        execute_state_action(&mut s, "device.enable", &Value::Null).unwrap();
        assert_eq!(s.rxpdo_values["controlword"], 15);
        assert_eq!(s.rxpdo_values["mode"], -124);
        assert_eq!(s.rxpdo_values["target"], 100.0);

        execute_state_action(&mut s, "device.disable", &Value::Null).unwrap();
        assert_eq!(s.rxpdo_values["controlword"], 6);
        assert_eq!(s.rxpdo_values["mode"], -124);
        assert_eq!(s.rxpdo_values["target"], 100.0);

        s.reset_target(&json!({"expectedMode": -124, "mode": 9}))
            .unwrap();
        assert_eq!(s.motion_mode(), 9);
        assert_eq!(s.rxpdo_values["target"], 0.0);
        execute_state_action(&mut s, "device.enable", &Value::Null).unwrap();
        assert_eq!(s.motion_mode(), 9);

        s.reset_target(&json!({"expectedMode": 9, "mode": -124}))
            .unwrap();
        assert_eq!(s.motion_mode(), -124);
        assert_eq!(s.rxpdo_values["target"], 100.0);
    }
}
