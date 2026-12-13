use super::*;

impl RtlinkDaemonState {
    pub(super) fn compute_mode_capabilities(
        &self,
    ) -> (Value, Vec<Value>, String, f64, bool, bool, String, f64, f64) {
        let mut mode_options = Vec::new();
        let mut target_max = 20.0_f64;
        for p in &self.profile.panels {
            if let Some(ws) = p["widgets"].as_array() {
                for w in ws {
                    if w["id"].as_str() == Some("ctrl.mode")
                        && let Some(opts) = w["options"].as_array()
                        && !opts.is_empty()
                    {
                        mode_options = opts.clone();
                    }
                    if w["id"].as_str() == Some("ctrl.target")
                        && let Some(hi) = w["max"].as_f64()
                    {
                        target_max = hi.abs().max(1.0);
                    }
                }
            }
        }
        let effective_mode = self
            .rxpdo_values
            .get("mode")
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or_else(|| json!(9));
        let mode_code = as_f64(&effective_mode)
            .map(|v| v.round() as i64)
            .unwrap_or(9);
        let active_mode_opt = mode_options
            .iter()
            .find(|o| as_f64(&o["value"]).map(|v| v.round() as i64) == Some(mode_code));
        let target_unit = active_mode_opt
            .and_then(|o| o["unit"].as_str())
            .unwrap_or("")
            .to_owned();
        if let Some(mode_span) = active_mode_opt
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            target_max = mode_span;
        }
        let mode_has_vel_ff = matches!(mode_code, 1 | 8 | -128);
        let mode_has_trq_ff = matches!(mode_code, 1 | 8 | -128 | 3 | 9);
        let vel_span = mode_options
            .iter()
            .find(|o| matches!(as_f64(&o["value"]).map(|v| v.round() as i64), Some(9 | 3)))
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(10.0);
        let effort_opt = mode_options
            .iter()
            .find(|o| matches!(as_f64(&o["value"]).map(|v| v.round() as i64), Some(10 | 4)));
        let effort_unit = self
            .profile
            .pdo
            .rxpdo
            .iter()
            .find(|e| e.key() == "torque_ff")
            .and_then(|e| e.unit.as_deref())
            .or_else(|| effort_opt.and_then(|o| o["unit"].as_str()))
            .filter(|u| !u.is_empty())
            .unwrap_or("A")
            .to_owned();
        let effort_span = effort_opt
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(target_max);
        (
            effective_mode,
            mode_options,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        )
    }

    pub(super) fn compute_effective_motion_commands(
        &self,
        cur_statusword: u16,
        now_s: f64,
    ) -> (f64, f64, f64) {
        let base_target = self
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_vel_ff = self
            .rxpdo_values
            .get("velocity_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_trq_ff = self
            .rxpdo_values
            .get("torque_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        if self.gravity.id_runner.is_some() || self.gravity.comp_runner.is_some() {
            return (base_target, base_vel_ff, base_trq_ff);
        }
        let mode_code = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9);
        let has_vel_ff = matches!(mode_code, 1 | 8 | -128);
        let has_trq_ff = matches!(mode_code, 1 | 8 | -128 | 3 | 9);
        let eff_v_base = if has_vel_ff { base_vel_ff } else { 0.0 };
        let eff_q_base = if has_trq_ff { base_trq_ff } else { 0.0 };

        if (cur_statusword & 0x0004) != 0 {
            if self.waveform_running {
                let wt = self.waveform_started.elapsed().as_secs_f64();
                let eff_t = self.wave_target.eval_at(wt).unwrap_or(base_target);
                let eff_v = if has_vel_ff {
                    self.wave_vel_ff.eval_at(wt).unwrap_or(eff_v_base)
                } else {
                    0.0
                };
                let eff_q = if has_trq_ff {
                    self.wave_trq_ff.eval_at(wt).unwrap_or(eff_q_base)
                } else {
                    0.0
                };
                return (eff_t, eff_v, eff_q);
            }
            if self.excitation_shape != "none" {
                return (
                    base_target + self.compute_excitation_offset(now_s),
                    eff_v_base,
                    eff_q_base,
                );
            }
        }
        (base_target, eff_v_base, eff_q_base)
    }

    pub(super) fn step_gravity_and_midi(&mut self, dt_s: f64) {
        if !self.connected {
            return;
        }
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let fault = self.txpdo_values.get("fault_bits").copied().unwrap_or(0.0) as u32;
        let pos_rad = self
            .txpdo_values
            .get("output_position_rad")
            .or_else(|| self.txpdo_values.get("motor_position_rad"))
            .copied();
        let spd_rad_s = self
            .txpdo_values
            .get("output_speed_rad_s")
            .or_else(|| self.txpdo_values.get("output_velocity_rad_s"))
            .copied()
            .unwrap_or(0.0);
        let (_, _, _, _, _, _, effort_unit, _, effort_span) = self.compute_mode_capabilities();
        let eff_fb = if effort_unit == "N·m" {
            self.txpdo_values
                .get("load_torque_nm")
                .or_else(|| self.txpdo_values.get("em_torque_nm"))
                .or_else(|| self.txpdo_values.get("iq_a"))
                .copied()
        } else {
            self.txpdo_values.get("iq_a").copied()
        };

        if self.gravity.id_runner.is_some() {
            if (sw & 0x0008) != 0 || fault != 0 {
                self.gravity.id_runner = None;
                self.rxpdo_values.insert("controlword".into(), json!(6));
                self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                if let Some(prev_m) = self.gravity.saved_mode.take() {
                    self.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                self.push_log("warn", "gravity", "驱动器发生故障保护，已中止重力辨识");
                self.revision += 1;
            } else if (sw & 0x0004) == 0 {
                let center = self
                    .gravity
                    .id_runner
                    .as_ref()
                    .map_or(0.0, |r| r.center_rad);
                self.rxpdo_values.insert("mode".into(), json!(8));
                self.rxpdo_values.insert("controlword".into(), json!(15));
                self.rxpdo_values.insert("target".into(), json!(center));
                self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            } else {
                let prev_holds = self.gravity.id_runner.as_ref().map_or(0, |r| r.holds.len());
                let outcome = self
                    .gravity
                    .id_runner
                    .as_mut()
                    .unwrap()
                    .step(dt_s, pos_rad, spd_rad_s, eff_fb);
                let new_holds = self.gravity.id_runner.as_ref().map_or(0, |r| r.holds.len());
                if new_holds != prev_holds {
                    self.revision += 1;
                }
                match outcome {
                    crate::gravity::IdStepOutcome::Running(cmd_pos) => {
                        self.rxpdo_values.insert("mode".into(), json!(8));
                        self.rxpdo_values.insert("controlword".into(), json!(15));
                        self.rxpdo_values.insert("target".into(), json!(cmd_pos));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                    }
                    crate::gravity::IdStepOutcome::Completed(model) => {
                        self.gravity.id_runner = None;
                        self.gravity.pending_model = Some(model);
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log(
                            "info",
                            "gravity",
                            format!(
                                "重力辨识采集完成 (幅值 {:.3} {effort_unit} · 下垂零位 {:.1} deg · RMS {:.3})，请点击「写入」或「放弃」",
                                model.amplitude(),
                                model.zero_angle_rad().to_degrees(),
                                model.fit_rms
                            ),
                        );
                        self.revision += 1;
                    }
                    crate::gravity::IdStepOutcome::Failed(msg) => {
                        self.gravity.id_runner = None;
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log("warn", "gravity", msg);
                        self.revision += 1;
                    }
                }
            }
        } else if self.gravity.comp_runner.is_some() {
            if (sw & 0x0008) != 0 || fault != 0 {
                self.gravity.comp_runner = None;
                self.gravity.current_effort = 0.0;
                self.rxpdo_values.insert("controlword".into(), json!(6));
                self.rxpdo_values.insert("target".into(), json!(0.0));
                if let Some(prev_m) = self.gravity.saved_mode.take() {
                    self.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                self.push_log("warn", "gravity", "驱动器发生故障保护，已停止重力补偿");
                self.revision += 1;
            } else if let Some(model) = self.gravity.active_model() {
                let damping = self.gravity.damping;
                let max_eff = self.gravity.max_effort;
                let comp_mode = if effort_unit == "N·m" { 4 } else { 10 };
                let res = self
                    .gravity
                    .comp_runner
                    .as_mut()
                    .unwrap()
                    .step(dt_s, model, damping, max_eff, pos_rad, spd_rad_s);
                match res {
                    Ok(eff) => {
                        self.gravity.current_effort = eff;
                        self.rxpdo_values.insert("mode".into(), json!(comp_mode));
                        self.rxpdo_values.insert("controlword".into(), json!(15));
                        self.rxpdo_values.insert("target".into(), json!(eff));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                    }
                    Err(msg) => {
                        self.gravity.comp_runner = None;
                        self.gravity.current_effort = 0.0;
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("target".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log("warn", "gravity", msg);
                        self.revision += 1;
                    }
                }
            } else {
                self.gravity.comp_runner = None;
                self.gravity.current_effort = 0.0;
            }
        }

        if self.midi.playing || self.midi.stop_pulse_pending {
            let elapsed_midi = self.last_sound_step_at.elapsed().as_secs_f64();
            if elapsed_midi >= 0.004 || self.midi.stop_pulse_pending {
                self.last_sound_step_at = Instant::now();
                let curr_lim = self
                    .sdo_values
                    .get("actuator.motor.ratedCurrentA")
                    .or_else(|| self.sdo_values.get("board.maxCurrentA"))
                    .and_then(as_f64)
                    .unwrap_or_else(|| effort_span.clamp(0.5, 30.0));
                if let Some(frame) = self
                    .midi
                    .step_mailbox_sound(elapsed_midi.clamp(0.002, 0.05), curr_lim)
                {
                    self.pending_sound_frame = Some(frame);
                }
            }
        } else {
            self.last_sound_step_at = Instant::now();
        }
    }

    pub(super) fn compute_excitation_offset(&self, now_s: f64) -> f64 {
        let amp = self.excitation_amp;
        let freq = self.excitation_freq_hz.max(0.01);
        if !amp.is_finite() || amp.abs() < 1e-9 {
            return 0.0;
        }
        let phase = (now_s * freq).fract();
        match self.excitation_shape.as_str() {
            "sine" => amp * (std::f64::consts::TAU * phase).sin(),
            "square" => {
                if phase < 0.5 {
                    amp
                } else {
                    -amp
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    amp * (phase * 4.0)
                } else if phase < 0.75 {
                    amp * (2.0 - phase * 4.0)
                } else {
                    amp * (phase * 4.0 - 4.0)
                }
            }
            "step" => {
                if phase < 0.5 {
                    amp
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}
