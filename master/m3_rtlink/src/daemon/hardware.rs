use super::*;

impl RtlinkDaemonState {
    pub(super) fn reset_motion_commands(&mut self) {
        self.jog_deadline = None;
        self.pp_setpoint.reset();
        self.reset_motion_session();
        self.rxpdo_values.insert("controlword".into(), json!(6));
        for key in ["target", "velocity_ff", "torque_ff"] {
            self.rxpdo_values.insert(key.into(), json!(0.0));
        }
        self.waveform_running = false;
        self.excitation_shape = "none".into();
        self.midi.stop();
        self.midi.live_all_off();
        self.midi.stop_pulse_pending = false;
        self.audio.stop();
        self.pending_sound_frame = None;
        self.sound_frame_dirty = false;
    }

    pub(super) fn revoke_faulted_enable(&mut self, statusword: u16) {
        if statusword & 0x0008 == 0
            || self.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.0)
        {
            return;
        }
        self.reset_motion_commands();
        self.last_cmd_write_at = None;
        self.push_log(
            "warn",
            "control",
            "设备故障, 已撤销使能请求并清零目标和前馈",
        );
        self.revision += 1;
    }

    pub(super) fn reset_link_commands(&mut self) {
        self.finish_fault_reset(Err("连接已中断, 未确认故障解除".into()));
        self.reset_motion_commands();
        for key in ["cal_command", "cal_confirm"] {
            if let Some(value) = self.rxpdo_values.get_mut(key) {
                *value = json!(0);
            }
        }
        self.pending_ctrl_pulses.clear();
        self.pending_flag_pulses.clear();
        self.pending_tuning_mask = 0;
        self.pending_tuning_values = [0.0; motion::tuning::SLOT_COUNT];
        self.last_pulse_step_at = None;
        self.last_cmd_write_at = None;
        self.last_diag_poll_at = None;
        self.ethercat_fsaneo_cal_flags = None;
        self.reboot_requested = false;
    }

    pub(super) fn end_link(&mut self) {
        self.connected = false;
        self.active_mcu_uid = None;
        self.active_device_label = None;
        self.audio.on_disconnect();
        self.host_capabilities = None;
        self.host_features = None;
        self.reset_link_commands();
        self.sdo.reset();
        self.actual_sample_hz = 0.0;
        self.sample_window_count = 0;
        self.last_mbox_feedback = None;
        self.mbox_storage_busy = false;
        self.mbox_reclaim_needed = false;
        self.mbox_recovery_since = None;
        self.last_session_loss_log_at = None;
        self.mbox_header_valid = false;
        self.mbox_request_valid = false;
        self.mbox_request_refreshed_at = None;
        self.last_mbox_statusword = 0;
        self.last_mbox_accepted_commit = 0;
        self.last_mbox_status = None;
        self.last_mbox_source = None;
        self.last_mbox_echo_flags = 0;
        self.mbox_owned = false;
        self.mbox_foreign_owner = false;
        self.comm_timeout_count = 0;
        self.comm_invalid_count = 0;
        self.comm_reclaim_count = 0;
        self.last_comm_fault_status = None;
        self.last_scope_t_s = 0.0;
        self.hss_session = None;
        self.dmr_fast_session = None;
        self.hss_retry_after = None;
        self.hss_failures = 0;
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = None;
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_pdo_unsupported = false;
        self.ethercat_last_cmd = [0u8; ethercat_pdo::ETHERCAT_RX_BYTES];
        if let Some(mut tchl) = self.tchl_active.take() {
            tchl.sdo.fail_all("连接已断开");
        }
        if let Some(mut dev) = self.external_device.take() {
            dev.close();
        }
        self.external_diagnostic_profile = if self.transport == "serial" {
            Some(external_device::preview_for(&self.serial_settings).diagnostic_profile)
        } else {
            None
        };
        self.workflow_states.clear();
        self.workflow_active_variant.clear();
        self.workflow_scatter.clear();
        self.archive.cancel();
        self.diagnostics.reset();
        self.last_gw_cal_seq = None;
        self.gw_cal_armed = false;
    }

    fn lost_jlink(&mut self, error: String) {
        self.end_link();
        self.shared_jlink = None;
        self.push_log("error", "jlink", format!("连接已断开: {error}"));
        self.finish_records();
        self.revision += 1;
    }

    fn tick_external_device(&mut self) {
        let Some(mut dev) = self.external_device.take() else {
            return;
        };
        let now = Instant::now();
        let now_s = self.started.elapsed().as_secs_f64();
        let output = dev.tick(now, now_s);
        let latest_tx = dev.txpdo_values();
        let latest_rx = dev.rxpdo_actual_values();
        let disconnected = output.disconnected;
        if disconnected.is_none() {
            self.external_device = Some(dev);
        } else {
            dev.close();
        }
        for (level, source, msg) in output.logs {
            self.push_log(level, source, msg);
        }
        if let Some(err) = disconnected {
            self.end_link();
            self.push_log("error", "serial", format!("串口连接已断开: {err}"));
            self.finish_records();
            self.revision += 1;
            return;
        }
        if output.samples.is_empty() {
            self.txpdo_values = latest_tx;
            self.rxpdo_actual_values = latest_rx;
        } else {
            for sample in output.samples {
                self.txpdo_values = sample.txpdo;
                self.rxpdo_actual_values = sample.rxpdo_actual;
                self.record_hardware_sample();
                self.queue_scope_sample(sample.time_s);
            }
        }
        if output.metadata_changed {
            self.revision += 1;
        }
    }

    pub fn tick_hardware(
        &mut self,
        live_jlink: &mut Option<Jlink>,
        live_canfd: &mut Option<crate::canfd::ZlgCanFdChannel>,
        live_ethercat: &mut Option<ethercat_pdo::LiveEthercatSession>,
    ) {
        self.expire_fault_reset(Instant::now());
        self.check_jog(Instant::now());
        self.check_gravity_timeout(Instant::now());
        self.sdo.expire();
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
                self.mbox_release_requested = false;
            }
        }

        if self.reboot_requested && self.transport == "canfd" {
            self.reboot_requested = false;
            self.sdo.reset();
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
            self.send_to_rtscope("scope.configure", json!({"action": "clear"}));
            if reboot_ok {
                self.push_log("info", "canfd", "已通过 CAN-FD 重启目标设备");
            } else {
                self.push_log("warn", "canfd", "发送 CAN-FD 重启命令失败");
            }
            self.revision += 1;
            thread::sleep(Duration::from_millis(120));
            return;
        }

        if (!self.connected || !self.has_ethercat_pdo()) && live_ethercat.is_some() {
            self.close_ethercat_session(live_ethercat);
        }

        if self.reboot_requested && self.transport == "ethercat" {
            self.reboot_ethercat_slave(live_ethercat);
            return;
        }

        if self.reboot_requested && self.transport == "virtual" {
            self.reboot_requested = false;
            self.sdo.reset();
            self.last_mbox_feedback = None;
            self.mbox_storage_busy = false;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            if let Some(dev) = self.virtual_device.clone() {
                dev.reboot();
            }
            self.started = Instant::now();
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.configure", json!({"action": "clear"}));
            self.push_log(
                "info",
                "virtual",
                "已重启虚拟执行器 (已从模拟 Flash 恢复持久参数)",
            );
            self.revision += 1;
            return;
        }

        if self.connected && self.transport == "virtual" {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            if let Some(dev) = self.virtual_device.clone() {
                dev.step();
                let now_s = self.started.elapsed().as_secs_f64();
                let link = mailbox::Link::Virtual(&dev);
                if self.last_mbox_feedback.is_none()
                    && let Err(e) = self.begin_jlink_session(
                        |addr, out| link.read(addr, out),
                        |addr, data| link.write(addr, data),
                    )
                {
                    self.lost_jlink(e);
                    return;
                }
                if let Err(e) = self.tick_seqlock_mailbox(&link, now_s) {
                    self.lost_jlink(e);
                    return;
                }
            }
            self.poll_workflows();
            return;
        }

        if self.connected && self.external_device.is_some() {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            self.tick_external_device();
            return;
        }

        if self.connected && self.transport == "canfd" {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            self.tick_canfd_session(live_canfd);
            self.poll_workflows();
            return;
        }

        if self.connected && self.has_ethercat_pdo() {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            self.tick_ethercat_session(live_ethercat);
            if self.has_ethercat_pdo() {
                self.poll_workflows();
                return;
            }
        }

        self.tick_with_jlink(live_jlink);
    }

    pub(super) fn release_jlink(&mut self, live_jlink: &mut Option<Jlink>) {
        if self.transport == "virtual" {
            if let Some(dev) = self.virtual_device.clone()
                && self.mbox_release_requested
                && self.has_seqlock_mailbox()
                && let (Some(mbox_base), Some(spec)) = (
                    self.profile.mailbox_base_address(),
                    self.profile.connection.mailbox.clone(),
                )
            {
                let mut snap = [0u8; 256];
                if dev.read(mbox_base, &mut snap).is_ok() {
                    let _ = self.write_seqlock_mailbox_command(
                        |addr, data| dev.write(addr, data),
                        mbox_base,
                        &spec,
                        &snap,
                        mailbox::Request::Release,
                        0.0,
                    );
                }
            }
            self.last_mbox_feedback = None;
            self.mbox_storage_busy = false;
            self.mbox_release_requested = false;
            return;
        }
        self.stop_hss_session(live_jlink.as_mut());
        let shared = self.shared_jlink.take();
        let link = shared
            .as_ref()
            .map(mailbox::Link::Shared)
            .or_else(|| live_jlink.as_ref().map(mailbox::Link::Direct));
        if let Some(jl) = link {
            if self.mbox_release_requested
                && self.has_seqlock_mailbox()
                && let (Some(mbox_base), Some(spec)) = (
                    self.profile.mailbox_base_address(),
                    self.profile.connection.mailbox.clone(),
                )
            {
                let mut snap = [0u8; 256];
                if jl.read(mbox_base, &mut snap).is_ok() {
                    let _ = self.write_seqlock_mailbox_command(
                        |addr, data| jl.write(addr, data),
                        mbox_base,
                        &spec,
                        &snap,
                        mailbox::Request::Release,
                        0.0,
                    );
                }
            }
            *live_jlink = None;
            self.last_mbox_feedback = None;
            self.mbox_storage_busy = false;
            self.mbox_header_valid = false;
            self.mbox_request_valid = false;
            self.mbox_request_refreshed_at = None;
            self.last_mbox_statusword = 0;
            self.last_mbox_accepted_commit = 0;
            self.last_scope_t_s = 0.0;
            self.hss_session = None;
            self.dmr_fast_session = None;
            self.hss_retry_after = None;
            self.hss_failures = 0;
            self.mbox_release_requested = false;
        }
    }

    pub fn tick_with_jlink(&mut self, live_jlink: &mut Option<Jlink>) {
        if !self.connected || !self.has_seqlock_mailbox() {
            self.release_jlink(live_jlink);
        }

        if self.reboot_requested {
            self.reboot_requested = false;
            self.stop_hss_session(live_jlink.as_mut());
            self.sdo.reset();
            self.last_mbox_feedback = None;
            self.mbox_storage_busy = false;
            self.mbox_header_valid = false;
            self.mbox_request_valid = false;
            self.mbox_request_refreshed_at = None;
            self.last_mbox_statusword = 0;
            self.last_mbox_accepted_commit = 0;
            self.last_scope_t_s = 0.0;
            self.hss_session = None;
            self.dmr_fast_session = None;
            self.hss_retry_after = None;
            self.hss_failures = 0;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            let mut reset_ok = false;
            if let Some(jl) = live_jlink.as_mut()
                && jl.reset_and_run().is_ok()
            {
                reset_ok = true;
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
            self.send_to_rtscope("scope.configure", json!({"action": "clear"}));
            if reset_ok {
                self.push_log("info", "jlink", "已重启目标设备");
            } else {
                self.push_log("warn", "jlink", "尝试重启目标设备失败, 请检查调试器连接");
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
                if live_jlink.is_none() && self.shared_jlink.is_none() {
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
                                            "实时内存通道已建立 (S/N {serial} @ {actual_spd} kHz)"
                                        ),
                                    );
                                }
                                *live_jlink = Some(opened);
                                self.last_hw_error_at = None;
                            }
                            Err(e) => {
                                self.lost_jlink(format!("打开 J-Link 失败: {e}"));
                                return;
                            }
                        }
                    } else {
                        self.lost_jlink("未找到所选 J-Link 调试器或目标芯片".into());
                        return;
                    }
                }
                let shared = self.shared_jlink.take();
                if let Some(shared_info) = shared.as_ref() {
                    let jl = mailbox::Link::Shared(shared_info);
                    if self.last_mbox_feedback.is_none()
                        && let Err(e) = self.begin_jlink_session(
                            |addr, out| jl.read(addr, out),
                            |addr, data| jl.write(addr, data),
                        )
                    {
                        self.lost_jlink(e);
                        return;
                    }
                    if let Err(e) = self.tick_seqlock_mailbox(&jl, now_s) {
                        self.lost_jlink(e);
                        return;
                    }
                } else if let Some(jl) = live_jlink.as_mut() {
                    if self.last_mbox_feedback.is_none() {
                        if !self.jlink_speed_user_set
                            && let (Some(mbox_base), Some(spec)) = (
                                self.profile.mailbox_base_address(),
                                self.profile
                                    .connection
                                    .mailbox
                                    .clone()
                                    .filter(|m| m.protocol == "seqlock-v1"),
                            )
                        {
                            let best = mailbox_hss::negotiate_best_swd_speed(
                                jl,
                                mbox_base,
                                &spec,
                                self.jlink_speed_khz,
                                mailbox_hss::auto_swd_ceiling_khz(self.configured_sample_hz),
                            );
                            self.jlink_speed_khz = best;
                        }
                        if let Err(e) = self.begin_jlink_session(
                            |addr, out| jl.read(addr, out),
                            |addr, data| jl.write(addr, data),
                        ) {
                            *live_jlink = None;
                            self.lost_jlink(e);
                            return;
                        }
                    }
                    if let Err(e) = self.tick_jlink_hss_or_dmr(jl, now_s) {
                        let dead = self
                            .mbox_recovery_since
                            .is_some_and(|t| t.elapsed() >= Duration::from_secs(8));
                        self.stop_hss_session(Some(jl));
                        if dead {
                            *live_jlink = None;
                            self.lost_jlink(e);
                            return;
                        }
                        jl.recover_transfer();
                        if !self.can_auto_reclaim_idle() {
                            self.reset_motion_commands();
                            self.workflow_states.clear();
                            self.archive.cancel();
                        }
                        self.mbox_reclaim_needed = true;
                        self.mbox_recovery_since.get_or_insert_with(Instant::now);
                        if self
                            .last_session_loss_log_at
                            .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500))
                        {
                            self.last_session_loss_log_at = Some(Instant::now());
                            self.push_log(
                                "warn",
                                "jlink",
                                format!("J-Link 通信波动 ({e}), 已保持连接并尝试自动恢复"),
                            );
                        }
                        self.revision += 1;
                    }
                }
                self.shared_jlink = shared;
            }
            self.poll_workflows();
            return;
        }

        self.tick();
    }

    pub fn tick(&mut self) {
        let now_s = self.started.elapsed().as_secs_f64();

        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));

        if self.connected
            && self.fault_reset.is_some()
            && let Err(err) = self.service_direct_reset(Instant::now())
        {
            self.finish_fault_reset(Err(err));
        }
        if self.connected && !backed_off && !self.profile.pdo.txpdo.is_empty() {
            let tx_entries = &self.profile.pdo.txpdo;
            let refs: Vec<&ObjectEntry> = tx_entries.iter().collect();
            match self.try_open_hardware_io(&refs) {
                Ok(mut io) => {
                    self.last_hw_error_at = None;
                    let mut got_any = false;
                    for entry in tx_entries {
                        if let Ok(val) = io.read_entry(entry)
                            && val.is_finite()
                        {
                            self.txpdo_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        } else {
                            self.txpdo_values.remove(entry.key());
                        }
                    }
                    if got_any {
                        self.record_hardware_sample();
                        self.observe_motion_feedback(Instant::now(), None);
                        self.step_midi();
                        self.queue_scope_sample(now_s);
                    }
                    if self.transport == "jlink" {
                        self.diagnostics.poll_via_jlink(&self.profile, &io);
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
