use super::*;

pub(in crate::daemon) const SENSORLESS_CONTROLWORD: u16 = 0x0800;
const HOST_CAPABILITIES_V5: u32 = 0x4700_0000;
const HOST_CAPABILITY_SENSORLESS: u32 = 1 << 23;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn record_host_capabilities(&mut self, buf: &[u8; 256]) {
        let features = buf[251];
        if self.host_features != Some(features) {
            self.host_features = Some(features);
            if (features & super::tuning::HOST_FEATURE_TORQUE_LOOP_PDO) != 0 {
                let echoed = (features & super::tuning::HOST_FEATURE_TORQUE_CLOSED_LOOP) != 0;
                if self.torque_loop_override == Some(echoed) {
                    self.torque_loop_override = None;
                }
                self.rxpdo_values
                    .insert("torque_closed_loop".into(), json!(u8::from(echoed)));
            }
            self.revision += 1;
        }
        let caps = u32::from_le_bytes(buf[252..256].try_into().unwrap());
        let known = (caps & 0xffff_0000) == 0x4341_0000
            || matches!(
                caps & 0xff00_0000,
                0x4400_0000 | 0x4500_0000 | 0x4600_0000 | HOST_CAPABILITIES_V5
            );
        if known && self.host_capabilities != Some(caps) {
            self.host_capabilities = Some(caps);
            self.reconcile_sensorless(true);
            self.revision += 1;
        }
    }

    pub(in crate::daemon) fn sensorless_supported(&self) -> bool {
        if !self.connected {
            return false;
        }
        if let Some(caps) = self.host_capabilities {
            return (caps & 0xff00_0000) == HOST_CAPABILITIES_V5
                && (caps & HOST_CAPABILITY_SENSORLESS) != 0;
        }
        if self.has_canfd_pdo() {
            return self.profile.sdo.iter().any(|entry| {
                entry.key() == "param.6110"
                    && entry
                        .default_value
                        .as_ref()
                        .and_then(as_f64)
                        .is_some_and(|v| v > 0.)
            });
        }
        false
    }

    pub(in crate::daemon) fn sensorless_hfi(&self) -> bool {
        if let Some(entries) = self.parameters.entries.as_deref() {
            return entries
                .iter()
                .find(|entry| entry["id"] == "param.6120")
                .and_then(|entry| {
                    let value = if entry["activeValue"].is_null() {
                        &entry["value"]
                    } else {
                        &entry["activeValue"]
                    };
                    as_f64(value)
                })
                .is_some_and(|v| v.round() as i64 == 1);
        }
        if self.has_seqlock_mailbox() && parameters::address(&self.profile).is_some() {
            return false;
        }
        self.profile
            .sdo
            .iter()
            .find(|entry| entry.key() == "param.6120")
            .and_then(|entry| entry.default_value.as_ref().and_then(as_f64))
            .is_some_and(|v| v.round() as i64 == 1)
    }

    pub(in crate::daemon) fn sensorless_mode_supported(&self, mode: i64) -> bool {
        if matches!(mode, -126 | -125 | -124 | 6) {
            return false;
        }
        matches!(mode, 9 | 3) || self.sensorless_hfi()
    }

    pub(in crate::daemon) fn sensorless_available(&self) -> bool {
        self.sensorless_supported() && self.sensorless_mode_supported(self.motion_mode())
    }

    pub(in crate::daemon) fn sensorless_busy(&self) -> bool {
        self.fault_reset.is_some()
            || self.jog_deadline.is_some()
            || self.gravity_running()
            || self.feedback_calibrating()
            || self.running_calibration().is_some()
            || !self.pending_ctrl_pulses.is_empty()
            || !self.pending_flag_pulses.is_empty()
    }

    pub(in crate::daemon) fn sensorless_active(&self) -> bool {
        self.sensorless_enabled && self.sensorless_available() && !self.sensorless_busy()
    }

    pub(in crate::daemon) fn sensorless_echo_active(&self) -> bool {
        self.connected
            && self
                .rxpdo_actual_values
                .get("rx_controlword")
                .copied()
                .filter(|v| v.is_finite())
                .is_some_and(|word| (word as u16 & SENSORLESS_CONTROLWORD) != 0)
    }

    pub(in crate::daemon) fn with_sensorless_bit(&self, word: u16) -> u16 {
        if self.sensorless_active() {
            word | SENSORLESS_CONTROLWORD
        } else {
            word
        }
    }

    pub(in crate::daemon) fn command_controlword(&self, stepped_cw: u16, statusword: u16) -> u16 {
        self.with_sensorless_bit(self.pp_controlword(stepped_cw, statusword))
    }

    pub(in crate::daemon) fn reconcile_sensorless(&mut self, log_disable: bool) {
        if self.sensorless_enabled && !self.sensorless_available() {
            self.sensorless_enabled = false;
            self.last_cmd_write_at = None;
            if log_disable {
                self.push_log(
                    "warn",
                    "control",
                    "当前控制模式或启动配置不支持无感运行，已自动关闭无感开关",
                );
            }
        }
    }

    pub(in crate::daemon) fn set_sensorless(&mut self, params: &Value) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接关节设备".into());
        }
        if let Some(id) = params.get("expectedSessionId")
            && !id.is_null()
            && self.device_session.as_ref().map(|s| s.id)
                != Some(id.as_i64().ok_or("设备会话无效")?)
        {
            return Err("设备已切换，未修改无感状态".into());
        }
        if self.sensorless_busy() {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        let enabled = params["enabled"].as_bool().ok_or("缺少无感开关状态")?;
        if enabled {
            if !self.sensorless_supported() {
                return Err("当前固件未启用无感控制".into());
            }
            let mode = self.motion_mode();
            if !self.sensorless_mode_supported(mode) {
                return Err(if matches!(mode, -126 | -125 | -124 | 6) {
                    "当前控制模式不支持无感运行".into()
                } else {
                    "强拖启动仅支持 CSV 或 PV 模式，其他闭环模式需将低速启动设为高频注入".into()
                });
            }
        }
        if self.sensorless_enabled != enabled {
            self.sensorless_enabled = enabled;
            self.last_cmd_write_at = None;
            self.revision += 1;
            self.push_log(
                "info",
                "control",
                if enabled {
                    "已开启无感运行 (控制字 0x0800)"
                } else {
                    "已关闭无感运行"
                },
            );
        }
        Ok(())
    }

    pub(in crate::daemon) fn sensorless_snapshot(&self) -> Value {
        let supported = self.sensorless_supported();
        let available = supported && self.sensorless_mode_supported(self.motion_mode());
        let enabled = self.sensorless_enabled && available;
        json!({
            "supported": supported,
            "available": available,
            "enabled": enabled,
            "active": self.sensorless_echo_active(),
            "busy": self.sensorless_busy(),
            "hfi": self.sensorless_hfi()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sensorless_fixture(caps: u32, startup: Option<i64>, mode: i64) -> RtlinkDaemonState {
        let mut s = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
            {"value":9,"quantity":"velocity","unit":"rad/s"},
            {"value":3,"quantity":"velocity","unit":"rad/s"},
            {"value":10,"quantity":"effort","unit":"N·m"},
            {"value":8,"quantity":"position","unit":"rad"},
            {"value":-126,"quantity":"velocity","unit":"rad/s"}
        ]}]}));
        s.apply_profile(profile, None);
        s.connected = true;
        s.rxpdo_values.insert("mode".into(), json!(mode));
        s.rxpdo_values.insert("controlword".into(), json!(6));
        let mut buf = [0u8; 256];
        buf[252..256].copy_from_slice(&caps.to_le_bytes());
        s.record_host_capabilities(&buf);
        if let Some(val) = startup {
            s.parameters.entries = Some(vec![json!({
                "id": "param.6120",
                "parameterId": 0x6120,
                "value": val,
                "activeValue": null
            })]);
        }
        s
    }

    #[test]
    fn sensorless_bit_follows_capability_startup_and_mode_rules() {
        let v5_sl = HOST_CAPABILITIES_V5 | HOST_CAPABILITY_SENSORLESS;
        let mut s = sensorless_fixture(v5_sl, Some(0), 9);
        assert!(s.sensorless_supported());
        assert!(s.sensorless_available());
        assert_eq!(s.command_controlword(6, 0x21), 6);

        s.set_sensorless(&json!({"enabled": true})).unwrap();
        assert_eq!(s.command_controlword(6, 0x21), 6 | SENSORLESS_CONTROLWORD);
        assert_eq!(s.command_controlword(15, 0x27), 15 | SENSORLESS_CONTROLWORD);

        // Forced startup rejects CST (10) and auto-disables when switching mode.
        assert!(!s.sensorless_mode_supported(10));
        s.apply_neutral_target(10, 0., true);
        assert!(!s.sensorless_enabled);
        assert_eq!(s.command_controlword(15, 0x27), 15);
        assert!(s.set_sensorless(&json!({"enabled": true})).is_err());

        // HFI startup (1) enables closed-loop modes like CST/CSP, still rejects open-loop I/F (-126).
        s.parameters.entries = Some(vec![json!({"id": "param.6120", "value": 1, "activeValue": null})]);
        assert!(s.sensorless_available());
        s.set_sensorless(&json!({"enabled": true})).unwrap();
        assert_eq!(s.command_controlword(15, 0x27), 15 | SENSORLESS_CONTROLWORD);

        s.apply_neutral_target(-126, 0., true);
        assert!(!s.sensorless_enabled);
        assert!(s.set_sensorless(&json!({"enabled": true})).is_err());

        // Firmware without V5 sensorless capability rejects toggling.
        let mut unsupported = sensorless_fixture(0x4600_0000 | (1 << 12), Some(1), 9);
        assert!(!unsupported.sensorless_supported());
        assert!(unsupported.set_sensorless(&json!({"enabled": true})).is_err());
    }

    #[test]
    fn pp_setpoint_edge_ignores_sensorless_bit() {
        let v5_sl = HOST_CAPABILITIES_V5 | HOST_CAPABILITY_SENSORLESS;
        let mut s = sensorless_fixture(v5_sl, Some(1), 1);
        s.set_sensorless(&json!({"enabled": true})).unwrap();
        s.pp_hold = PositionEdge::Lower;
        let sent = s.command_controlword(15, 0x27);
        assert_eq!(sent, 15 | SENSORLESS_CONTROLWORD);
        s.pp_sent(sent);
        assert_eq!(s.pp_hold, PositionEdge::Raise);
        let raised = s.command_controlword(15, 0x27);
        assert_eq!(raised, 0x3f | SENSORLESS_CONTROLWORD);
        s.pp_sent(raised);
        assert_eq!(s.pp_hold, PositionEdge::Idle);
    }
}
