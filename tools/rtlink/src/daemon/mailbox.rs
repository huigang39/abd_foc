use super::*;

impl RtlinkDaemonState {
    pub(super) fn seqlock_crc(slices: &[&[u8]]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for slice in slices {
            for &b in *slice {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    if crc & 1 != 0 {
                        crc = (crc >> 1) ^ 0xEDB8_8320;
                    } else {
                        crc >>= 1;
                    }
                }
            }
        }
        !crc
    }

    pub(super) fn write_seqlock_mailbox_command(
        &mut self,
        jl: &Jlink,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        mbox_snapshot: &[u8],
        release: bool,
        now_s: f64,
    ) -> Result<(), String> {
        let expected_magic = spec
            .magic
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "magic").ok())
            .unwrap_or(0x4A4C_4E4B);
        let session_id = spec
            .session
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "session").ok())
            .unwrap_or(0x5254_4C4B);
        let lease_us = spec.lease_us.unwrap_or(500_000).clamp(20_000, 1_000_000);

        if mbox_snapshot.len() < 256 {
            return Err("邮箱快照长度不足 256 字节".into());
        }
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes(mbox_snapshot[off..off + 4].try_into().unwrap_or([0; 4]))
        };
        let u16_at = |off: usize| -> u16 {
            u16::from_le_bytes(mbox_snapshot[off..off + 2].try_into().unwrap_or([0; 2]))
        };
        if u32_at(0) != expected_magic {
            return Err(format!("目标邮箱魔数不匹配 (0x{:08X})", u32_at(0)));
        }
        let hw_commit = u32_at(12);
        if self.mbox_commit == 0
            || hw_commit.wrapping_sub(self.mbox_commit) < 0x8000_0000
                && hw_commit >= self.mbox_commit
        {
            self.mbox_commit = (hw_commit & !1).wrapping_add(2);
        } else {
            self.mbox_commit = (self.mbox_commit & !1).wrapping_add(2);
        }
        if self.mbox_commit == 0 {
            self.mbox_commit = 2;
        }

        let echo_magic = u32_at(224);
        let echo_session = u32_at(232);
        let echo_flags = u32_at(236);
        let hw_live_owned =
            echo_magic == 0x3144_4D43 && echo_session == session_id && (echo_flags & 2) != 0;

        let cur_statusword = u16_at(124);
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let (request_code, eff_ctrl, eff_flags) = if release {
            (0u32, 0u16, 0u8)
        } else if !hw_live_owned {
            self.mbox_claimed = true;
            (1u32, 0u16, 0u8)
        } else if let Some(pulse_cw) = self.pending_ctrl_pulses.pop_front() {
            self.last_pulse_step_at =
                if self.pending_ctrl_pulses.is_empty() && self.pending_flag_pulses.is_empty() {
                    None
                } else {
                    Some(Instant::now())
                };
            (1u32, pulse_cw, 0u8)
        } else if let Some(pulse_fl) = self.pending_flag_pulses.pop_front() {
            self.last_pulse_step_at =
                if self.pending_ctrl_pulses.is_empty() && self.pending_flag_pulses.is_empty() {
                    None
                } else {
                    Some(Instant::now())
                };
            (1u32, 6u16, pulse_fl)
        } else {
            let want_cw = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .map(|v| v.round().clamp(0.0, 65535.0) as u16)
                .unwrap_or(6);
            let stepped_cw = if want_cw == 15 && !spec.enable_sequence.is_empty() {
                if (cur_statusword & 0x0008) != 0 {
                    6
                } else if !matches!(cur_statusword & 0x006F, 0x21 | 0x23 | 0x27) {
                    spec.enable_sequence.first().copied().unwrap_or(6)
                } else if (cur_statusword & 0x006F) == 0x21 {
                    spec.enable_sequence.get(1).copied().unwrap_or(7)
                } else {
                    15
                }
            } else {
                want_cw
            };
            (1u32, stepped_cw, 0u8)
        };

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1);
        let mut req_buf = [0u8; 100];
        req_buf[12..16].copy_from_slice(&self.mbox_commit.to_le_bytes());
        req_buf[16..20].copy_from_slice(&session_id.to_le_bytes());
        req_buf[20..24].copy_from_slice(&lease_us.to_le_bytes());
        req_buf[24..28].copy_from_slice(&request_code.to_le_bytes());
        req_buf[32..34].copy_from_slice(&eff_ctrl.to_le_bytes());
        req_buf[34] = desired_mode as u8;
        req_buf[35] = eff_flags;
        req_buf[36..40].copy_from_slice(&self.mbox_sequence.to_le_bytes());

        if !release {
            let (eff_t, eff_v, eff_q) =
                self.compute_effective_motion_commands(cur_statusword, now_s);
            let eff_target = eff_t as f32;
            let vel_ff = eff_v as f32;
            let trq_ff = eff_q as f32;

            let routed_off = spec
                .target_routing
                .iter()
                .find(|r| r.modes.contains(&i64::from(desired_mode)))
                .map(|r| r.offset)
                .unwrap_or(44);
            if routed_off >= 40 && routed_off + 4 <= 100 && eff_target.is_finite() {
                req_buf[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
            }
            if routed_off != 44 && vel_ff.is_finite() {
                req_buf[44..48].copy_from_slice(&vel_ff.to_le_bytes());
            }
            if routed_off != 48 && trq_ff.is_finite() {
                req_buf[48..52].copy_from_slice(&trq_ff.to_le_bytes());
            }
            if let Some(snd) = self.pending_sound_frame.take() {
                for (i, &val) in snd.iter().enumerate() {
                    let off = 80 + i * 4;
                    req_buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
                }
            }
        }

        let crc = Self::seqlock_crc(&[&req_buf[12..28], &req_buf[32..100]]);
        req_buf[28..32].copy_from_slice(&crc.to_le_bytes());

        jl.write(mbox_base + 16, &req_buf[16..100])?;
        jl.write(mbox_base + 12, &req_buf[12..16])?;
        Ok(())
    }

    pub fn is_drive_enabled(&self) -> bool {
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u32;
        self.connected && (sw & 0x0004) != 0 && (sw & 0x0008) == 0
    }

    pub fn scan_ethercat_slaves(&mut self) -> Result<usize, String> {
        let nic = self.ethercat_nic.trim().to_owned();
        if nic.is_empty() {
            self.scanned_slaves.clear();
            self.ethercat_slave = 0;
            return Ok(0);
        }
        match ethercat::Master::open(&nic) {
            Ok(master) => {
                let mut list = Vec::with_capacity(master.slaves.len());
                for s in &master.slaves {
                    let title = if s.name.trim().is_empty() {
                        format!("从站 #{}", s.position)
                    } else {
                        format!("#{} · {}", s.position, s.name.trim())
                    };
                    let note = if s.alias != 0 {
                        format!("别名 {} · 0x{:04X}:0x{:04X}", s.alias, s.vendor, s.product)
                    } else {
                        format!("0x{:04X}:0x{:04X}", s.vendor, s.product)
                    };
                    list.push(json!({
                        "value": s.position,
                        "label": title,
                        "note": note
                    }));
                }
                let count = list.len();
                if !master
                    .slaves
                    .iter()
                    .any(|s| s.position == self.ethercat_slave)
                {
                    self.ethercat_slave = master.slaves.first().map_or(0, |s| s.position);
                }
                self.scanned_slaves = list;
                self.push_log(
                    "info",
                    "ethercat",
                    format!("已在网卡 {nic} 扫描到 {count} 台 EtherCAT 从站"),
                );
                Ok(count)
            }
            Err(e) => {
                self.scanned_slaves.clear();
                self.ethercat_slave = 0;
                self.push_log("warn", "ethercat", format!("扫描 EtherCAT 从站失败: {e}"));
                Err(e)
            }
        }
    }

    pub(super) fn record_hardware_sample(&mut self) {
        self.sample_window_count = self.sample_window_count.saturating_add(1);
        let dt = self.sample_window_started.elapsed().as_secs_f64();
        if dt >= 0.22 {
            let inst_hz = f64::from(self.sample_window_count) / dt;
            if self.actual_sample_hz <= 0.1 {
                self.actual_sample_hz = inst_hz;
            } else {
                self.actual_sample_hz = self.actual_sample_hz * 0.45 + inst_hz * 0.55;
            }
            self.sample_window_count = 0;
            self.sample_window_started = Instant::now();
        }
    }

    pub(super) fn desired_command_signature(
        &self,
        cur_statusword: u16,
        spec: &MailboxProtocolSpec,
    ) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        let stepped_cw = if want_cw == 15 && !spec.enable_sequence.is_empty() {
            if (cur_statusword & 0x0008) != 0 {
                6
            } else if !matches!(cur_statusword & 0x006F, 0x21 | 0x23 | 0x27) {
                spec.enable_sequence.first().copied().unwrap_or(6)
            } else if (cur_statusword & 0x006F) == 0x21 {
                spec.enable_sequence.get(1).copied().unwrap_or(7)
            } else {
                15
            }
        } else {
            want_cw
        };
        stepped_cw.hash(&mut h);
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .unwrap_or(9.0)
            .to_bits()
            .hash(&mut h);
        let now_s = self.started.elapsed().as_secs_f64();
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        eff_t.to_bits().hash(&mut h);
        eff_v.to_bits().hash(&mut h);
        eff_q.to_bits().hash(&mut h);
        if (cur_statusword & 0x0004) != 0
            && (self.waveform_running || self.excitation_shape != "none")
        {
            self.started.elapsed().as_micros().hash(&mut h);
        }
        if let Some(snd) = self.pending_sound_frame {
            snd[0].to_bits().hash(&mut h);
        }
        h.finish()
    }

    pub(super) fn tick_seqlock_mailbox(
        &mut self,
        jl: &Jlink,
        now_s: f64,
        dt_s: f64,
    ) -> Result<(), String> {
        let Some(mbox_base) = self.profile.mailbox_base_address() else {
            return Ok(());
        };
        let Some(spec) = self.profile.connection.mailbox.clone() else {
            return Ok(());
        };
        let session_id = spec
            .session
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "session").ok())
            .unwrap_or(0x5254_4C4B);
        let expected_magic = spec
            .magic
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "magic").ok())
            .unwrap_or(0x4A4C_4E4B);

        let has_pulses =
            !self.pending_ctrl_pulses.is_empty() || !self.pending_flag_pulses.is_empty();
        let pulse_due = has_pulses
            && self
                .last_pulse_step_at
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(28));
        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(95));

        let u32_at = |b: &[u8], off: usize| -> u32 {
            u32::from_le_bytes(b[off..off + 4].try_into().unwrap_or([0; 4]))
        };
        let u16_at = |b: &[u8], off: usize| -> u16 {
            u16::from_le_bytes(b[off..off + 2].try_into().unwrap_or([0; 2]))
        };

        let mut buf = [0u8; 256];
        let full_read = true;
        jl.read(mbox_base, &mut buf)?;

        if u32_at(&buf, 0) == expected_magic {
            let version = u32_at(&buf, 4);
            let pub_seq = u32_at(&buf, 100);
            let valid_snap = (pub_seq & 1) == 0
                && (version < 4 || {
                    let expected_crc = u32_at(&buf, 120);
                    let calc_crc = Self::seqlock_crc(&[&buf[104..120], &buf[124..256]]);
                    expected_crc == calc_crc
                });
            if valid_snap {
                self.txpdo_values
                    .insert("valid_flags".into(), f64::from(buf[127]));
                self.txpdo_values
                    .insert("calibration_error".into(), f64::from(buf[183]));
                let mut got_any = false;
                for entry in &self.profile.pdo.txpdo {
                    if let Some(off) = entry.effective_mailbox_offset() {
                        let off_usize = off as usize;
                        if off_usize < buf.len()
                            && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                        {
                            self.txpdo_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                }
                for entry in &self.profile.pdo.rxpdo {
                    if let Some(off) = entry.effective_mailbox_offset() {
                        let off_usize = off as usize;
                        if off_usize < buf.len()
                            && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                        {
                            self.rxpdo_actual_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                }
                if u32_at(&buf, 184) == 0 {
                    let angle = f32::from_bits(u32_at(&buf, 212));
                    if angle.is_finite() {
                        self.txpdo_values
                            .insert("electrical_angle_rad".into(), f64::from(angle));
                    }
                }
                if got_any {
                    self.record_hardware_sample();
                    self.step_gravity_and_midi(dt_s);
                    self.queue_scope_sample(now_s);
                }
            } else {
                self.step_gravity_and_midi(dt_s);
            }

            if valid_snap || !self.mbox_claimed {
                let cur_sw = u16_at(&buf, 124);
                let echo_magic = u32_at(&buf, 224);
                let echo_session = u32_at(&buf, 232);
                let echo_flags = u32_at(&buf, 236);
                let hw_live_owned = !valid_snap && self.mbox_claimed
                    || (echo_magic == 0x3144_4D43
                        && echo_session == session_id
                        && (echo_flags & 2) != 0);
                let cmd_sig = self.desired_command_signature(cur_sw, &spec);
                let need_write = !hw_live_owned
                    || pulse_due
                    || (!has_pulses && (keepalive_due || cmd_sig != self.last_cmd_signature));

                if need_write {
                    if !full_read {
                        jl.read(mbox_base, &mut buf[0..100])?;
                    }
                    if self
                        .write_seqlock_mailbox_command(jl, mbox_base, &spec, &buf, false, now_s)
                        .is_ok()
                    {
                        self.last_cmd_write_at = Some(Instant::now());
                        self.last_cmd_signature = cmd_sig;
                    }
                }
            }
        }

        if self.parameters.running()
            && let Some(base) = parameters::address(&self.profile)
        {
            self.parameters.tick(
                base,
                session_id,
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
        } else if self
            .last_diag_poll_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
        {
            self.diag_poller.poll_via_raw(
                &self.profile,
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
            self.last_diag_poll_at = Some(Instant::now());
        }
        Ok(())
    }
}
