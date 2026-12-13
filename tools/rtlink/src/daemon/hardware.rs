use super::*;

impl RtlinkDaemonState {
    pub fn tick_hardware(
        &mut self,
        live_jlink: &mut Option<Jlink>,
        live_canfd: &mut Option<crate::canfd::ZlgCanFdChannel>,
        dt_s: f64,
    ) {
        self.parameters.expire();
        if (!self.connected || self.transport != "canfd") && live_canfd.is_some() {
            if let Some(ch) = live_canfd.as_ref() {
                let spec = self.profile.connection.canfd.clone().unwrap_or_default();
                let brs = self.canfd_data_bps > self.canfd_nominal_bps;
                if self.mbox_release_requested {
                    let mut rel = [0u8; 24];
                    rel[7] = 0xFF;
                    let _ = ch.send_fd(
                        u32::from(spec.rx_pdo_cob_base + u16::from(self.canfd_node_id)),
                        false,
                        brs,
                        &rel,
                    );
                }
                let _ = ch.configure_stream_rate(
                    self.canfd_node_id,
                    spec.stream_cfg_cob_base,
                    false,
                    self.configured_sample_hz,
                );
            }
            *live_canfd = None;
            self.canfd_last_stream_hz = 0.0;
            self.canfd_last_hw_us = None;
            if self.transport == "canfd" {
                self.mbox_claimed = false;
                self.mbox_release_requested = false;
            }
        }

        if self.reboot_requested && self.transport == "canfd" {
            self.reboot_requested = false;
            self.parameters.reset();
            self.mbox_claimed = false;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            let spec = self.profile.connection.canfd.clone().unwrap_or_default();
            let mut reboot_ok = false;
            if let Some(ch) = live_canfd.as_ref() {
                reboot_ok = ch
                    .send_software_reboot(self.canfd_node_id, spec.sdo_req_cob_base)
                    .is_ok();
            } else if !self.canfd_adapter.trim().is_empty()
                && let Ok(ch_tmp) = crate::canfd::ZlgCanFdChannel::open(
                    &self.canfd_adapter,
                    self.canfd_nominal_bps,
                    self.canfd_data_bps,
                    self.canfd_termination,
                )
            {
                reboot_ok = ch_tmp
                    .send_software_reboot(self.canfd_node_id, spec.sdo_req_cob_base)
                    .is_ok();
            }
            self.canfd_last_hw_us = None;
            self.started = Instant::now();
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.clear", json!({}));
            if reboot_ok {
                self.push_log("info", "canfd", "已通过 CAN-FD 重启目标设备");
            } else {
                self.push_log("warn", "canfd", "发送 CAN-FD 重启命令失败");
            }
            self.revision += 1;
            thread::sleep(Duration::from_millis(120));
            return;
        }

        if self.connected && self.transport == "canfd" {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            self.tick_canfd_session(live_canfd, dt_s);
            self.poll_workflows();
            return;
        }

        self.tick_with_jlink(live_jlink, dt_s);
    }

    pub(super) fn release_jlink(&mut self, live_jlink: &mut Option<Jlink>) {
        if live_jlink.is_some() {
            if self.mbox_release_requested
                && self.has_seqlock_mailbox()
                && let (Some(jl), Some(mbox_base), Some(spec)) = (
                    live_jlink.as_ref(),
                    self.profile.mailbox_base_address(),
                    self.profile.connection.mailbox.clone(),
                )
            {
                let mut snap = [0u8; 256];
                if jl.read(mbox_base, &mut snap).is_ok() {
                    let _ =
                        self.write_seqlock_mailbox_command(jl, mbox_base, &spec, &snap, true, 0.0);
                }
            }
            *live_jlink = None;
            self.mbox_claimed = false;
            self.mbox_release_requested = false;
        }
    }

    pub fn tick_with_jlink(&mut self, live_jlink: &mut Option<Jlink>, dt_s: f64) {
        if !self.connected || !self.has_seqlock_mailbox() {
            self.release_jlink(live_jlink);
        }

        if self.reboot_requested {
            self.reboot_requested = false;
            self.parameters.reset();
            self.mbox_claimed = false;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            let mut reset_ok = false;
            if let Some(jl) = live_jlink.as_mut() {
                if jl.reset_and_run().is_ok() {
                    reset_ok = true;
                }
            }
            if !reset_ok && self.transport == "jlink" {
                let probe_opt = self
                    .jlink_probe
                    .parse::<u32>()
                    .ok()
                    .or_else(|| list_probes().into_iter().next());
                if let Some(serial) = probe_opt
                    && !self.jlink_device.trim().is_empty()
                {
                    let iface = self.current_debug_interface();
                    if let Ok((mut jl_tmp, _)) = tuning::open_device_tuned(
                        Some(serial),
                        self.jlink_speed_khz,
                        &self.jlink_device,
                        iface,
                    ) {
                        reset_ok = jl_tmp.reset_and_run().is_ok();
                    }
                }
            }
            *live_jlink = None;
            self.started = Instant::now();
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.clear", json!({}));
            if reset_ok {
                self.push_log("info", "jlink", "已重启目标设备");
            } else {
                self.push_log("warn", "jlink", "尝试重启目标设备失败，请检查调试器连接");
            }
            self.revision += 1;
            thread::sleep(Duration::from_millis(120));
            return;
        }

        if self.connected && self.transport == "jlink" && self.has_seqlock_mailbox() {
            let now_s = self.started.elapsed().as_secs_f64();
            let backed_off = self
                .last_hw_error_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
            if !backed_off {
                if live_jlink.is_none() {
                    let probe_opt = (self.jlink_probe != "auto")
                        .then(|| self.jlink_probe.parse::<u32>().ok())
                        .flatten()
                        .or_else(|| list_probes().into_iter().next());
                    if let Some(serial) = probe_opt
                        && !self.jlink_device.trim().is_empty()
                    {
                        let iface = self.current_debug_interface();
                        let attach = self.profile.connection.live_attach.clone();
                        match tuning::open_device_with_attach_tuned(
                            Some(serial),
                            self.jlink_speed_khz,
                            &self.jlink_device,
                            iface,
                            attach,
                        ) {
                            Ok((opened, actual_spd)) => {
                                if self.last_hw_error_at.is_some() {
                                    self.push_log(
                                        "info",
                                        "jlink",
                                        format!(
                                            "实时内存通道已建立 (S/N {serial} @ {actual_spd} KHz)"
                                        ),
                                    );
                                }
                                *live_jlink = Some(opened);
                                self.last_hw_error_at = None;
                            }
                            Err(e) => {
                                if self.last_hw_error_at.is_none() {
                                    self.push_log(
                                        "warn",
                                        "jlink",
                                        format!("打开 J-Link 失败: {e}"),
                                    );
                                }
                                self.last_hw_error_at = Some(Instant::now());
                            }
                        }
                    }
                }
                if let Some(jl) = live_jlink.as_ref() {
                    if let Err(e) = self.tick_seqlock_mailbox(jl, now_s, dt_s) {
                        self.push_log("warn", "jlink", format!("实时邮箱同步中断: {e}"));
                        *live_jlink = None;
                        self.last_hw_error_at = Some(Instant::now());
                    }
                }
            }
            self.poll_workflows();
            return;
        }

        self.tick(dt_s);
    }

    pub fn tick(&mut self, dt_s: f64) {
        let now_s = self.started.elapsed().as_secs_f64();

        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));

        if self.connected && !backed_off && !self.profile.pdo.txpdo.is_empty() {
            let tx_entries = self.profile.pdo.txpdo.clone();
            let refs: Vec<&ObjectEntry> = tx_entries.iter().collect();
            match self.try_open_hardware_io(&refs) {
                Ok(mut io) => {
                    self.last_hw_error_at = None;
                    let mut got_any = false;
                    for entry in &tx_entries {
                        if let Ok(val) = io.read_entry(entry)
                            && val.is_finite()
                        {
                            self.txpdo_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                    if got_any {
                        self.record_hardware_sample();
                        self.step_gravity_and_midi(dt_s);
                        self.queue_scope_sample(now_s);
                    }
                    if self.transport == "jlink" {
                        self.diag_poller.poll_via_jlink(&self.profile, &io);
                    }
                }
                Err(_) => {
                    self.last_hw_error_at = Some(Instant::now());
                }
            }
        }

        self.poll_workflows();
    }
}
