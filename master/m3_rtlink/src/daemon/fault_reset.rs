use super::*;
use std::sync::mpsc::{self, Sender};

const DEADLINE: Duration = Duration::from_secs(2);
const SETTLE: Duration = Duration::from_millis(40);

pub(super) struct Pending {
    started: Instant,
    pub(super) started_generation: u64,
    released_at: Option<Instant>,
    pub(super) released_generation: Option<u64>,
    pub(super) awaiting_echo: Option<(u32, u16)>,
    can_echo: Option<u16>,
    healthy_since: Option<Instant>,
    reply: Option<Sender<Result<(), String>>>,
}

impl RtlinkDaemonState {
    pub(super) fn begin_fault_reset(
        &mut self,
        reply: Option<Sender<Result<(), String>>>,
    ) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接设备".into());
        }
        if self.fault_reset.is_some() || self.reboot_requested {
            return Err("正在复位, 请等待设备反馈".into());
        }
        if self.transport == "ethernet"
            && self.ethernet_protocol == "ethercat"
            && !self.ethercat_pdo_active
        {
            return Err("当前 EtherCAT 会话仅支持 SDO, 复位需要周期 PDO 主站确认".into());
        }
        if self.sdo.mutating() {
            return Err("正在写入设备参数, 暂不能复位".into());
        }
        self.reset_link_commands();
        self.workflow_states.clear();
        self.workflow_active_variant.clear();
        self.workflow_scatter.clear();
        self.archive.cancel();
        if self.huayan_active.is_some() {
            self.pending_ctrl_pulses.extend([6, 0x86, 6]);
        } else {
            if self.has_canfd_pdo() || self.ethercat_pdo_active {
                self.pending_ctrl_pulses.push_back(0);
            }
            self.pending_ctrl_pulses.extend([6, 128, 6]);
        }
        self.fault_reset = Some(Pending {
            started: Instant::now(),
            started_generation: self.diagnostics.mask_generation(),
            released_at: None,
            released_generation: None,
            awaiting_echo: None,
            can_echo: None,
            healthy_since: None,
            reply,
        });
        self.push_log("info", LogSource::Control, "已请求清除故障, 等待设备确认");
        self.revision += 1;
        Ok(())
    }

    pub(super) fn can_waiting_for_echo(&self) -> bool {
        self.fault_reset
            .as_ref()
            .is_some_and(|reset| reset.can_echo.is_some())
    }

    pub(super) fn can_awaited_echo_word(&self) -> Option<u16> {
        self.fault_reset.as_ref().and_then(|reset| reset.can_echo)
    }

    pub(super) fn can_pulse_sent(&mut self, now: Instant) {
        let control = self.pending_ctrl_pulses.pop_front();
        if control.is_none() {
            self.pending_flag_pulses.pop_front();
        }
        self.last_pulse_step_at = Some(now);
        let has_echo = (self.ethercat_pdo_active && self.ethercat_has_tx_echo)
            || (self.has_canfd_pdo()
                && self.profile.connection.canfd.as_ref().is_some_and(|spec| {
                    spec.tx_pdo.entries.iter().any(|e| e.id == "rx_controlword")
                }));
        if has_echo && let Some(reset) = self.fault_reset.as_mut() {
            reset.can_echo = control;
        } else {
            self.fault_reset_sent();
        }
    }

    pub(super) fn can_echo_received(&mut self) {
        if let Some(reset) = self.fault_reset.as_mut()
            && let Some(word) = reset.can_echo
            && self.txpdo_values.get("rx_controlword") == Some(&f64::from(word))
        {
            reset.can_echo = None;
            self.fault_reset_sent();
        }
    }

    pub(super) fn fault_reset_sent(&mut self) {
        let diag_gen = self.diagnostics.mask_generation();
        if self.pending_ctrl_pulses.is_empty()
            && let Some(reset) = self.fault_reset.as_mut()
            && reset.released_at.is_none()
        {
            reset.released_at = Some(Instant::now());
            reset.released_generation = Some(diag_gen);
            self.diagnostics.request_refresh();
            self.last_diag_poll_at = None;
        }
    }

    pub(super) fn service_direct_reset(&mut self, now: Instant) -> Result<(), String> {
        let Some(word) = self.pending_ctrl_pulses.front().copied() else {
            return Ok(());
        };
        if self
            .last_pulse_step_at
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(10))
        {
            return Ok(());
        }
        let entries = &self.profile.pdo.rxpdo;
        let control = entries
            .iter()
            .find(|e| e.matches_query("controlword"))
            .ok_or("当前设备没有可写的控制字")?;
        let mut io = self.try_open_hardware_io(&[control])?;
        io.write_entry(control, f64::from(word), "rtlink-daemon")?;
        if self.last_pulse_step_at.is_none() {
            for entry in entries
                .iter()
                .filter(|e| matches!(e.key(), "target" | "velocity_ff" | "torque_ff") && e.writable)
            {
                io.write_entry(entry, 0.0, "rtlink-daemon")?;
            }
        }
        self.pending_ctrl_pulses.pop_front();
        self.last_pulse_step_at = Some(now);
        self.fault_reset_sent();
        Ok(())
    }

    pub(super) fn observe_fault_reset(&mut self, now: Instant) {
        let Some(released_gen) = self
            .fault_reset
            .as_ref()
            .and_then(|r| r.released_generation)
        else {
            return;
        };
        let status = self.txpdo_values.get("statusword").copied();
        let has_fault_signal = self
            .profile
            .pdo
            .txpdo
            .iter()
            .any(|entry| entry.key() == "fault_bits");
        let faults_present = !has_fault_signal || self.txpdo_values.contains_key("fault_bits");
        let pdo_faults = self.txpdo_fault_words();
        let diag_faults = self.diagnostics.active_faults_after(released_gen);
        let healthy = status.is_some_and(|sw| sw.is_finite() && (sw as u16 & 0x006f) == 0x21)
            && faults_present
            && !rt_shared::drive_error::words_any(&pdo_faults)
            && self
                .txpdo_values
                .get("rx_controlword")
                .is_none_or(|word| *word == 6.)
            && !rt_shared::drive_error::words_any(&diag_faults);
        let Some(reset) = self.fault_reset.as_mut() else {
            return;
        };
        if !healthy {
            reset.healthy_since = None;
        } else if now.duration_since(*reset.healthy_since.get_or_insert(now)) >= SETTLE {
            self.finish_fault_reset(Ok(()));
        }
    }

    pub(super) fn expire_fault_reset(&mut self, now: Instant) {
        let Some(released_gen) = self
            .fault_reset
            .as_ref()
            .filter(|pending| now.duration_since(pending.started) >= DEADLINE)
            .map(|pending| pending.released_generation)
        else {
            return;
        };
        let reason = if let Some(since_gen) = released_gen {
            let pdo_faults = self.txpdo_fault_words();
            let active_faults = rt_shared::drive_error::words_or(
                pdo_faults,
                self.diagnostics.active_faults_after(since_gen),
            );
            let status = self
                .txpdo_values
                .get("statusword")
                .copied()
                .filter(|v| v.is_finite())
                .map(|v| v as u16);
            if self.tchl_active.is_none()
                && self.huayan_active.is_none()
                && self.yita_active.is_none()
                && self.fsa_active.is_none()
                && self.canopen_active.is_none()
                && rt_shared::drive_error::words_only_slot(
                    &active_faults,
                    self.electrical_offset_slot(),
                )
            {
                "\"电角度零位未校准\"无法通过复位清除, 请先完成\"电角度零位校准\", 设备保持失能请求"
                    .into()
            } else if rt_shared::drive_error::words_any(&active_faults) {
                format!(
                    "仍有活动故障 ({}), 请检查当前故障, 设备保持失能请求",
                    rt_shared::drive_error::format_words(&active_faults)
                )
            } else if let Some(sw) = status
                && (sw & 0x006f) != 0x21
            {
                format!("设备状态字为 0x{sw:04X} (未回到就绪失能状态), 设备保持失能请求")
            } else {
                "未确认故障解除, 请检查当前故障和设备反馈, 设备保持失能请求".into()
            }
        } else {
            "复位指令未收到设备回显, 设备保持失能请求".into()
        };
        self.finish_fault_reset(Err(reason));
    }

    pub(super) fn finish_fault_reset(&mut self, result: Result<(), String>) {
        let Some(reset) = self.fault_reset.take() else {
            return;
        };
        if result.is_ok() {
            self.diagnostics.invalidate_masks_through(
                reset
                    .released_generation
                    .unwrap_or(reset.started_generation),
            );
        }
        self.pending_ctrl_pulses.clear();
        self.last_pulse_step_at = None;
        self.last_cmd_write_at = None;
        match &result {
            Ok(()) => self.push_log("info", LogSource::Control, "设备已确认故障清除, 设备已失能"),
            Err(err) => self.push_log("warn", LogSource::Control, err),
        }
        self.revision += 1;
        if let Some(reply) = reset.reply {
            let _ = reply.send(result);
        }
    }
}

pub(super) fn dispatch(shared: &StateMutex, params: &Value) -> Result<Value, String> {
    let (tx, rx) = mpsc::channel();
    let session = {
        let mut state = shared.lock().map_err(|_| "通信服务不可用")?;
        super::actions::check_assistant_context(&state, "device.clear_fault", params)?;
        state.begin_fault_reset(Some(tx))?;
        state.device_session.as_ref().map(|s| s.id)
    };
    let result = rx.recv_timeout(DEADLINE + Duration::from_millis(250));
    let mut state = shared.lock().map_err(|_| "通信服务不可用")?;
    state.expire_fault_reset(Instant::now());
    result.map_err(|_| "未收到设备复位确认".to_owned())??;
    if !state.connected || session != state.device_session.as_ref().map(|s| s.id) {
        return Err("设备会话已切换".into());
    }
    Ok(json!({"ok":true,"state":state.build_full_state()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_action_waits_for_device_confirmation_and_returns_disabled_state() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.txpdo_values.insert("statusword".into(), 8.);
        s.txpdo_values.insert("fault_bits".into(), 1.);
        let shared = StateMutex::new(s);
        std::thread::scope(|scope| {
            let reply = scope.spawn(|| dispatch(&shared, &Value::Null));
            loop {
                let mut s = shared.lock().unwrap();
                if s.fault_reset.is_some() {
                    assert_eq!(s.txpdo_values["fault_bits"], 1.);
                    for word in [6, 128, 6] {
                        assert_eq!(s.pending_ctrl_pulses.pop_front(), Some(word));
                        s.fault_reset_sent();
                    }
                    s.txpdo_values.insert("statusword".into(), 33.);
                    s.txpdo_values.insert("fault_bits".into(), 0.);
                    let now = Instant::now();
                    s.observe_fault_reset(now);
                    assert!(s.fault_reset.is_some());
                    s.observe_fault_reset(now + SETTLE);
                    break;
                }
                drop(s);
                assert!(!reply.is_finished());
                std::thread::sleep(Duration::from_millis(1));
            }
            let result = reply.join().unwrap().unwrap();
            assert_eq!(result["ok"], true);
            let state = &result["state"];
            assert_eq!(state["enabled"], false);
            assert_eq!(state["faultResetPending"], false);
            assert_eq!(state["rxpdoValues"]["controlword"], 6);
        });
    }

    #[test]
    fn reset_failure_cannot_reenable_hide_faults_or_leak_into_the_next_session() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "can".into();
        s.can_protocol = "canfd".into();
        s.txpdo_values.insert("statusword".into(), 8.);
        s.txpdo_values.insert("fault_bits".into(), 8.);
        let (tx, rx) = mpsc::channel();
        s.begin_fault_reset(Some(tx)).unwrap();
        assert_eq!(s.pending_ctrl_pulses, [6, 128, 6]);
        assert!(execute_state_action(&mut s, "device.enable", &Value::Null).is_err());
        let now = Instant::now();
        s.pending_ctrl_pulses.clear();
        s.fault_reset_sent();
        s.observe_fault_reset(now);
        s.expire_fault_reset(now + DEADLINE);
        assert!(rx.try_recv().unwrap().is_err());
        assert_eq!(s.txpdo_values["fault_bits"], 8.);
        let (tx, rx) = mpsc::channel();
        s.begin_fault_reset(Some(tx)).unwrap();
        s.end_link();
        assert!(rx.try_recv().unwrap().is_err());
        assert_eq!(s.rxpdo_values["controlword"], 6);
        assert!(s.pending_ctrl_pulses.is_empty() && s.fault_reset.is_none());
    }

    #[test]
    fn only_matching_can_echo_advances_reset_and_sdo_only_links_do_not_claim_success() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.connected = true;
        state.transport = "ethernet".into();
        state.ethernet_protocol = "ethercat".into();
        assert!(state.begin_fault_reset(None).is_err());
        assert!(state.pending_ctrl_pulses.is_empty());
        state.transport = "can".into();
        state.can_protocol = "canfd".into();
        state.profile.connection.canfd = Some(
            serde_json::from_value(json!({
                "txPdo":{"size":64,"entries":[{"id":"rx_controlword","offset":60,"type":"u16"}]}
            }))
            .unwrap(),
        );
        state.begin_fault_reset(None).unwrap();
        for (idx, control) in [0, 6, 128, 6].into_iter().enumerate() {
            assert_eq!(state.pending_ctrl_pulses.front(), Some(&control));
            state.can_pulse_sent(Instant::now());
            assert!(state.can_waiting_for_echo());
            state.txpdo_values.insert("rx_controlword".into(), 15.);
            state.can_echo_received();
            assert!(state.can_waiting_for_echo());
            state
                .txpdo_values
                .insert("rx_controlword".into(), f64::from(control));
            state.can_echo_received();
            assert!(!state.can_waiting_for_echo());
            assert_eq!(
                state.fault_reset.as_ref().unwrap().released_at.is_some(),
                idx == 3
            );
        }
    }

    #[test]
    fn stale_frame_or_transient_clear_is_not_an_acknowledgement() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.begin_fault_reset(None).unwrap();
        let now = Instant::now();
        s.txpdo_values.insert("statusword".into(), 33.);
        s.txpdo_values.insert("fault_bits".into(), 0.);
        s.observe_fault_reset(now);
        s.observe_fault_reset(now + SETTLE);
        assert!(s.fault_reset.is_some());
        s.pending_ctrl_pulses.clear();
        s.fault_reset_sent();
        s.observe_fault_reset(now + SETTLE);
        s.txpdo_values.insert("statusword".into(), 8.);
        s.observe_fault_reset(now + SETTLE * 2);
        s.txpdo_values.insert("statusword".into(), 33.);
        s.observe_fault_reset(now + SETTLE * 3);
        assert!(s.fault_reset.is_some());
        s.observe_fault_reset(now + SETTLE * 4);
        assert!(s.fault_reset.is_none());
    }

    #[test]
    fn stale_pre_reset_diagnostics_do_not_block_healthy_pdo_confirmation() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.diagnostics
            .accept(rt_shared::model::status::DiagnosticFrame {
                faults: [0x0004, 0, 0, 0, 0, 0],
                ..Default::default()
            });
        assert_eq!(s.diagnostics.active_masks().0, [0x0004, 0, 0, 0, 0, 0]);
        let (tx, rx) = mpsc::channel();
        s.begin_fault_reset(Some(tx)).unwrap();
        std::thread::sleep(Duration::from_millis(2));
        s.pending_ctrl_pulses.clear();
        s.fault_reset_sent();
        s.txpdo_values.insert("statusword".into(), 33.);
        s.txpdo_values.insert("fault_bits".into(), 0.);
        let now = Instant::now();
        s.observe_fault_reset(now);
        s.observe_fault_reset(now + SETTLE);
        assert!(s.fault_reset.is_none());
        assert_eq!(rx.try_recv().unwrap(), Ok(()));
    }

    #[test]
    fn electrical_offset_fault_reports_specific_calibration_hint() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.txpdo_values.insert("statusword".into(), 8.);
        s.txpdo_values.insert(
            rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[ELECTRICAL_OFFSET_SLOT / 32].into(),
            (1u32 << (ELECTRICAL_OFFSET_SLOT % 32)) as f64,
        );
        let (tx, rx) = mpsc::channel();
        s.begin_fault_reset(Some(tx)).unwrap();
        s.pending_ctrl_pulses.clear();
        s.fault_reset_sent();
        s.expire_fault_reset(Instant::now() + DEADLINE);
        let err = rx.try_recv().unwrap().unwrap_err();
        assert!(
            err.contains("\"电角度零位未校准\"") && err.contains("\"电角度零位校准\""),
            "unexpected err: {err}"
        );
    }
}
