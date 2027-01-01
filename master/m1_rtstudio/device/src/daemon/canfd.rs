use super::*;

fn decode_diagnostics(data: &[u8], values: &mut BTreeMap<String, f64>) {
    if data.len() < 64
        || !values.contains_key("pending_calibration_confirm")
        || !values.contains_key("calibration_progress")
    {
        return;
    }
    let slot = u16::from_le_bytes([data[52], data[53]]);
    let failed = data[54] & 0x80 != 0;
    values.insert(
        "pending_calibration_confirm".into(),
        f64::from(data[54] & 0x7f),
    );
    values.insert(
        "calibration_progress".into(),
        if failed {
            0.
        } else {
            f64::from(slot & 1023) / 10.
        },
    );
    values.insert(
        "error_code".into(),
        if failed { f64::from(slot) } else { 0. },
    );
}

#[test]
fn canfd_error_slot_is_never_decoded_as_percent() {
    let mut values = BTreeMap::from([
        ("pending_calibration_confirm".into(), 0.),
        ("calibration_progress".into(), 0.),
    ]);
    let mut data = [0; 64];
    data[52..55].copy_from_slice(&[0x0e, 0x06, 0xdf]);
    decode_diagnostics(&data, &mut values);
    assert_eq!(values["error_code"], 0x060e as f64);
    assert_eq!(values["calibration_progress"], 0.);
    assert_eq!(values["pending_calibration_confirm"], 95.);
    data[52..55].copy_from_slice(&[0xe8, 0x43, 94]);
    decode_diagnostics(&data, &mut values);
    assert_eq!(values["error_code"], 0.);
    assert_eq!(values["calibration_progress"], 100.);
}

impl RtlinkDaemonState {
    pub(super) fn tick_canfd_session(
        &mut self,
        live_canfd: &mut Option<crate::canfd::ZlgCanFdChannel>,
    ) {
        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if backed_off {
            return;
        }
        let spec = self.cached_canfd_spec();
        if live_canfd.is_none() {
            if self.canfd_adapter.trim().is_empty() {
                self.refresh_canfd_adapters();
            }
            match crate::canfd::ZlgCanFdChannel::open(
                &self.canfd_adapter,
                self.canfd_nominal_bps,
                self.canfd_data_bps,
                self.canfd_termination,
            ) {
                Ok(opened) => {
                    let _ = opened.configure_stream_rate(
                        self.canfd_node_id,
                        spec.stream_cfg_cob_base,
                        true,
                        self.configured_sample_hz,
                    );
                    self.canfd_last_stream_hz = self.configured_sample_hz;
                    self.canfd_last_hw_us = None;
                    self.canfd_time_acc_s = self.started.elapsed().as_secs_f64();
                    if self.has_canfd_pdo() && self.pending_ctrl_pulses.front() != Some(&0) {
                        self.pending_ctrl_pulses.push_front(0);
                    }
                    *live_canfd = Some(opened);
                    self.last_hw_error_at = None;
                }
                Err(e) => {
                    if self.last_hw_error_at.is_none() {
                        self.push_log("warn", LogSource::Connect, format!("打开 CAN-FD 失败: {e}"));
                    }
                    self.last_hw_error_at = Some(Instant::now());
                    return;
                }
            }
        }

        let Some(ch) = live_canfd.as_mut() else {
            return;
        };

        if self.canfd_scan_requested {
            self.canfd_scan_requested = false;
            let nodes = ch.scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
            if !nodes.is_empty() {
                self.canfd_nodes = nodes
                    .iter()
                    .map(crate::canfd::CanFdScannedNode::to_option_json)
                    .collect();
            }
            let _ = ch.configure_stream_rate(
                self.canfd_node_id,
                spec.stream_cfg_cob_base,
                true,
                self.configured_sample_hz,
            );
            self.revision += 1;
        }

        if (self.configured_sample_hz - self.canfd_last_stream_hz).abs() >= 1.0 {
            let _ = ch.configure_stream_rate(
                self.canfd_node_id,
                spec.stream_cfg_cob_base,
                true,
                self.configured_sample_hz,
            );
            self.canfd_last_stream_hz = self.configured_sample_hz;
        }

        let node_id = u32::from(self.canfd_node_id);
        let tx_cob = u32::from(spec.tx_pdo_cob_base) + node_id;
        let aux_fault_cob = u32::from(spec.aux_fault_cob_base) + node_id;
        let sdo_resp_cob = u32::from(spec.sdo_resp_cob_base) + node_id;
        let mut newest_feedback = None;
        match ch.receive_batch(0) {
            Ok(frames) => {
                for f in frames {
                    if f.id == tx_cob && f.data.len() >= spec.tx_pdo.size {
                        let stamp = spec.tx_pdo.decode_timestamp_us(&f.data);
                        if stamp.is_some() && stamp == self.canfd_last_hw_us {
                            continue;
                        }
                        let mut decoded = spec.tx_pdo.decode_entries(&f.data);
                        decode_diagnostics(&f.data, &mut decoded);
                        if let Some(trq) = decoded.get_mut("rx_torque_nm") {
                            *trq = self.current_a_to_output_torque_nm(*trq);
                        }
                        if let Some(bits) = decoded.get_mut("completed_calibrations") {
                            let low = u32::from(*bits as u8 & 0x7f);
                            let high = if f.data[54] & 0x80 == 0 {
                                let slot = u16::from_le_bytes([f.data[52], f.data[53]]);
                                (u32::from((slot >> 10) & 0x0f) << 8)
                                    | if slot & 0x8000 != 0 { 0x1000 } else { 0 }
                            } else {
                                0
                            };
                            *bits = f64::from(low | high);
                        }
                        for entry in &spec.tx_pdo.entries {
                            if !decoded.contains_key(&entry.id) {
                                self.txpdo_values.remove(&entry.id);
                                self.rxpdo_actual_values.remove(&entry.id);
                            }
                        }
                        newest_feedback = Some(stamp);
                        for (k, v) in decoded {
                            if k.starts_with("rx_") {
                                self.rxpdo_actual_values.insert(k.clone(), v);
                            }
                            self.txpdo_values.insert(k, v);
                        }
                        if self
                            .txpdo_values
                            .get("statusword")
                            .copied()
                            .filter(|v| v.is_finite())
                            .is_some_and(|sw| (sw as u16 & 0x0008) == 0)
                            && self
                                .txpdo_values
                                .get("fault_bits")
                                .copied()
                                .filter(|v| v.is_finite())
                                .is_some_and(|bits| bits as u32 == 0)
                        {
                            for id in &rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..] {
                                if self.txpdo_values.contains_key(*id) {
                                    mailbox::update_value(&mut self.txpdo_values, id, 0.0);
                                }
                            }
                        }
                        if let (Some(&m_pos), Some(pp)) = (
                            self.txpdo_values.get("motor_position_rad"),
                            self.profile.diagnostics["polePairs"]
                                .as_f64()
                                .filter(|p| *p >= 1.0),
                        ) {
                            let elec = (m_pos * pp).rem_euclid(std::f64::consts::TAU);
                            self.txpdo_values
                                .insert("electrical_angle_rad".into(), elec);
                        }
                        let _ = self.update_derived_power_channels(None);
                        let wall_s = self.started.elapsed().as_secs_f64();
                        let raw_sample_t = if let Some(hw_us) = stamp {
                            let scale = spec.tx_pdo.timestamp_scale_sec.unwrap_or(1e-6);
                            if let Some(prev_us) = self.canfd_last_hw_us {
                                let delta_ticks = hw_us.wrapping_sub(prev_us);
                                if delta_ticks > 0 && delta_ticks < 2_000_000 {
                                    self.canfd_time_acc_s += f64::from(delta_ticks) * scale;
                                    let drift = self.canfd_time_acc_s - wall_s;
                                    if drift.abs() > 1.0 {
                                        self.canfd_time_acc_s =
                                            wall_s.max(self.last_scope_t_s + 1e-6);
                                    } else {
                                        self.canfd_time_acc_s -= drift * 0.0002;
                                    }
                                } else if delta_ticks >= 2_000_000 {
                                    self.canfd_time_acc_s = wall_s.max(self.last_scope_t_s + 1e-6);
                                }
                            } else {
                                self.canfd_time_acc_s = wall_s.max(self.last_scope_t_s + 1e-6);
                            }
                            self.canfd_last_hw_us = Some(hw_us);
                            self.canfd_time_acc_s
                        } else {
                            wall_s
                        };
                        let sample_t = self.clamp_monotonic_scope_time(raw_sample_t, wall_s, 1e-6);
                        self.can_echo_received();
                        self.record_hardware_sample();
                        self.queue_scope_sample(sample_t);
                    } else if f.id == aux_fault_cob
                        && f.data.len() >= rt_shared::drive_error::FAULT_WORD_COUNT * 8
                    {
                        let mut faults = [0u32; rt_shared::drive_error::FAULT_WORD_COUNT];
                        let mut warnings = [0u32; rt_shared::drive_error::FAULT_WORD_COUNT];
                        let warn_base = rt_shared::drive_error::FAULT_WORD_COUNT * 4;
                        for i in 0..rt_shared::drive_error::FAULT_WORD_COUNT {
                            faults[i] =
                                u32::from_le_bytes(f.data[i * 4..i * 4 + 4].try_into().unwrap());
                            warnings[i] = u32::from_le_bytes(
                                f.data[warn_base + i * 4..warn_base + i * 4 + 4]
                                    .try_into()
                                    .unwrap(),
                            );
                        }
                        self.update_fault_words_txpdo(&faults);
                        self.diagnostics.accept_aux_faults(faults, warnings);
                    } else if f.id == sdo_resp_cob && f.data.len() >= 28 && f.data[0] == 0x90 {
                        self.diagnostics.receive_canfd(&f.data);
                    }
                }
            }
            Err(e) => {
                self.push_log("warn", LogSource::Connect, format!("CAN-FD 接收中断: {e}"));
                *live_canfd = None;
                self.last_hw_error_at = Some(Instant::now());
                return;
            }
        }

        if let Some(stamp) = newest_feedback {
            let sw = self
                .txpdo_values
                .get("statusword")
                .copied()
                .unwrap_or_default() as u16;
            let fb_mode = self
                .txpdo_values
                .get("feedback_mode")
                .copied()
                .filter(|v| v.is_finite())
                .map(|v| v.round() as i8);
            let echo_cw = self
                .txpdo_values
                .get("rx_controlword")
                .copied()
                .filter(|v| v.is_finite())
                .map(|v| v.round() as u16);
            self.observe_pp_feedback(sw, fb_mode, echo_cw, Instant::now());
            self.revoke_faulted_enable(sw);
            self.observe_motion_feedback(Instant::now(), stamp);
        } else {
            self.check_gravity_timeout(Instant::now());
            self.check_sysid_timeout(Instant::now());
        }
        self.step_midi();
        if let Some(ch_ref) = live_canfd.as_ref() {
            let amp_a = self.midi.amplitude_a * self.midi.volume * self.system_volume.gain();
            let axis_mode = self.midi.axis_mode;
            let loop_en = if self.band.playing {
                self.band.loop_enabled
            } else {
                self.midi.loop_enabled
            };
            let curr_lim = self.midi_current_limit_a();
            if let Some(pcm_words) = self.audio.pull_pcm_pdo_packet(
                Instant::now(),
                self.is_drive_enabled(),
                amp_a,
                axis_mode,
                loop_en,
                curr_lim,
            ) {
                let mut pcm_buf = [0u8; 48];
                for (i, w) in pcm_words.iter().enumerate() {
                    pcm_buf[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
                }
                let brs = self.canfd_data_bps > self.canfd_nominal_bps;
                let snd_cob = 0x220u32 + u32::from(self.canfd_node_id);
                let _ = ch_ref.send_fd(snd_cob, false, brs, &pcm_buf);
                self.sync_band_runtime_from_audio();
            }
        }
        let now_s = self.started.elapsed().as_secs_f64();
        let cur_statusword = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(8));
        if pulse_ready && self.pending_ctrl_pulses.is_empty() && self.pending_flag_pulses.is_empty()
        {
            self.last_pulse_step_at = None;
        }
        let awaited_echo = self.can_awaited_echo_word();
        let keepalive_interval = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .map(mailbox::command_refresh_interval)
            .unwrap_or(Duration::from_millis(8))
            .min(Duration::from_millis(8));
        if self.last_pulse_step_at.is_some() && !pulse_ready && awaited_echo.is_none() {
            return;
        }
        if awaited_echo.is_none()
            && self.pending_ctrl_pulses.is_empty()
            && self.pending_flag_pulses.is_empty()
            && self.can_auto_reclaim_idle()
            && (cur_statusword & 0x006f) == 0x0040
            && self
                .txpdo_values
                .get("rx_controlword")
                .copied()
                .is_some_and(|w| w != 6.0)
            && self
                .last_cmd_write_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(40))
        {
            self.pending_ctrl_pulses.push_front(0);
        }
        let (raw_target, eff_vel_ff, raw_trq_ff) = if awaited_echo.is_some() {
            (0.0, 0.0, 0.0)
        } else {
            self.compute_effective_motion_commands(cur_statusword, now_s)
        };
        let eff_id = if awaited_echo.is_some() {
            0.0
        } else {
            self.sysid_id_command(now_s)
        };
        let (eff_ctrl, eff_flags, force_tx, eff_target, next_pp) =
            if let Some(echo_cw) = awaited_echo {
                (echo_cw, 0u8, false, raw_target, None)
            } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
                (pulse_cw, 0u8, true, raw_target, None)
            } else if pulse_ready && let Some(&pulse_fl) = self.pending_flag_pulses.front() {
                (6u16, pulse_fl, true, raw_target, None)
            } else {
                let want_cw = self.desired_controlword();
                let stepped_cw = step_cia402_enable(want_cw, cur_statusword, &spec.enable_sequence);
                let (pp_cw, pp_target, next_pp) = self.plan_pp_command(
                    stepped_cw,
                    cur_statusword,
                    desired_mode,
                    raw_target as f32,
                    Instant::now(),
                );
                let eff_t = if desired_mode == 1 {
                    f64::from(pp_target)
                } else {
                    raw_target
                };
                (pp_cw, 0u8, false, eff_t, Some(next_pp))
            };
        let eff_trq_ff = raw_trq_ff;

        let mut sig_h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        eff_ctrl.hash(&mut sig_h);
        desired_mode.hash(&mut sig_h);
        eff_flags.hash(&mut sig_h);
        eff_target.to_bits().hash(&mut sig_h);
        eff_vel_ff.to_bits().hash(&mut sig_h);
        eff_trq_ff.to_bits().hash(&mut sig_h);
        eff_id.to_bits().hash(&mut sig_h);
        let cmd_sig = sig_h.finish();

        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| t.elapsed() >= keepalive_interval);
        let due_tx = if self.keepalive_paused() {
            false
        } else if awaited_echo.is_some() {
            keepalive_due
        } else {
            force_tx || cmd_sig != self.last_cmd_signature || keepalive_due
        };
        if due_tx {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
            let frame_len = crate::canfd::normalize_canfd_len(spec.rx_pdo.size.clamp(24, 64));
            let mut payload_buf = [0u8; 64];
            let payload = &mut payload_buf[..frame_len];
            let seq_off = spec.rx_pdo.sequence_offset.unwrap_or(0);
            crate::canfd::encode_scalar_into(
                payload,
                seq_off,
                "u32",
                f64::from(self.mbox_sequence),
            );
            for entry in &spec.rx_pdo.entries {
                let key = entry.id.strip_prefix("rxpdo.").unwrap_or(&entry.id);
                let v = match key {
                    "controlword" => Some(f64::from(eff_ctrl)),
                    "mode" => Some(f64::from(desired_mode)),
                    "cal_command" => Some(f64::from(eff_flags)),
                    "target" | "velocity_ff" | "torque_ff" => None,
                    other => self.rxpdo_values.get(other).and_then(as_f64),
                };
                if let Some(val) = v {
                    crate::canfd::encode_scalar_into(payload, entry.offset, &entry.data_type, val);
                }
            }
            let routed_off = spec
                .target_routing
                .iter()
                .find(|r| r.modes.contains(&i64::from(desired_mode)))
                .map(|r| r.offset)
                .unwrap_or(if desired_mode == -124 { 16 } else { 12 });
            crate::canfd::encode_scalar_into(payload, routed_off, "f32", eff_target);
            if routed_off != 12 {
                crate::canfd::encode_scalar_into(payload, 12, "f32", eff_vel_ff);
            }
            if routed_off != 16 {
                crate::canfd::encode_scalar_into(payload, 16, "f32", eff_trq_ff);
            }
            if self.mode_supports_id_target(i64::from(desired_mode))
                && eff_id.is_finite()
                && eff_id != 0.0
            {
                crate::canfd::encode_scalar_into(payload, 20, "f32", eff_id);
            }

            let brs = self.canfd_data_bps > self.canfd_nominal_bps;
            let rx_cob = u32::from(spec.rx_pdo_cob_base) + u32::from(self.canfd_node_id);
            let mut sent_rxpdo = false;
            if let Some(ch_ref) = live_canfd.as_ref()
                && ch_ref.send_fd(rx_cob, false, brs, payload).is_ok()
            {
                sent_rxpdo = true;
                if let Some(next_pp) = next_pp {
                    self.pp_setpoint = next_pp;
                }
                if force_tx {
                    self.can_pulse_sent(Instant::now());
                }
                self.last_cmd_signature = cmd_sig;
                self.last_cmd_write_at = Some(Instant::now());
            }

            if sent_rxpdo
                && eff_flags == 0
                && !self.sound_frame_dirty
                && let Some(snd) = self.pending_sound_frame
                && let Some(ch_ref) = live_canfd.as_ref()
            {
                let mut snd_buf = [0u8; 20];
                for (i, &val) in snd.iter().enumerate() {
                    snd_buf[i * 4..i * 4 + 4].copy_from_slice(&val.to_le_bytes());
                }
                let snd_cob = 0x220u32 + u32::from(self.canfd_node_id);
                let _ = ch_ref.send_fd(snd_cob, false, brs, &snd_buf);
            }
        }

        if self.pending_tuning_mask != 0
            && let Some(ch_ref) = live_canfd.as_ref()
        {
            let brs = self.canfd_data_bps > self.canfd_nominal_bps;
            let tune_buf = motion::tuning::encode_canfd_tuning_frame(
                self.pending_tuning_mask,
                &self.pending_tuning_values,
            );
            let tune_cob =
                u32::from(motion::tuning::CANFD_TUNING_COB_BASE) + u32::from(self.canfd_node_id);
            if ch_ref.send_fd(tune_cob, false, brs, &tune_buf).is_ok() {
                self.pending_tuning_mask = 0;
            }
        }

        if self.sound_frame_dirty
            && let Some(snd) = self.pending_sound_frame
            && let Some(ch_ref) = live_canfd.as_ref()
        {
            let mut snd_buf = [0u8; 20];
            for (i, &val) in snd.iter().enumerate() {
                snd_buf[i * 4..i * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let brs = self.canfd_data_bps > self.canfd_nominal_bps;
            let snd_cob = 0x220u32 + u32::from(self.canfd_node_id);
            if ch_ref.send_fd(snd_cob, false, brs, &snd_buf).is_ok() {
                self.sound_frame_dirty = false;
                if (!self.midi.playing || self.midi.paused) && !self.midi.is_live_active() {
                    self.pending_sound_frame = None;
                }
            }
        }

        if self
            .last_diag_poll_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(120))
        {
            if let Some(ch_ref) = live_canfd.as_ref() {
                let _ = ch_ref.request_diagnostics_slice(
                    self.canfd_node_id,
                    spec.sdo_req_cob_base,
                    self.canfd_diag_slice,
                );
                self.canfd_diag_slice = (self.canfd_diag_slice + 1) % 8;
            }
            self.last_diag_poll_at = Some(Instant::now());
        }
    }
}
