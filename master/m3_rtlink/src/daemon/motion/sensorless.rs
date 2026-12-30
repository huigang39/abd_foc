use super::*;

const HOST_CAPABILITIES_V1: u32 = 0x4300_0000;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn record_host_capabilities(&mut self, buf: &[u8; 256]) {
        let features = buf[251];
        if self.host_features != Some(features) {
            self.host_features = Some(features);
            self.revision += 1;
        }
        let caps = u32::from_le_bytes(buf[252..256].try_into().unwrap());
        let known = (caps & 0xff00_0000) == HOST_CAPABILITIES_V1;
        if known && self.host_capabilities != Some(caps) {
            self.host_capabilities = Some(caps);
            self.revision += 1;
        }
    }

    fn sdo_live_f64(&self, id: &str) -> Option<f64> {
        self.sdo
            .entries
            .as_deref()
            .and_then(|entries| {
                entries.iter().find_map(|entry| {
                    (entry["id"] == id).then(|| {
                        let raw = if entry["activeValue"].is_null() {
                            &entry["value"]
                        } else {
                            &entry["activeValue"]
                        };
                        as_f64(raw)
                    })?
                })
            })
            .or_else(|| self.sdo_values.get(id).and_then(as_f64))
    }

    pub(in crate::daemon) fn sensorless_active(&self) -> bool {
        self.sdo_live_f64("sdo.3104")
            .is_some_and(|v| v.round() as i64 == 2)
    }

    pub(in crate::daemon) fn sensorless_enable_block_reason(
        &self,
        mode: i64,
    ) -> Option<&'static str> {
        if mode == -124 {
            return None;
        }
        if self.sensorless_active() {
            if mode == 6 {
                return Some("HM 回零模式不支持无感运行, 请切换至速度或其他闭环控制模式");
            }
            return None;
        }
        if mode == 6 {
            return None;
        }
        if self.tchl_active.is_none()
            && self.huayan_active.is_none()
            && self.yita_active.is_none()
            && self.fsa_active.is_none()
            && self.canopen_active.is_none()
            && self.external_device.is_none()
            && self.sdo_live_f64("sdo.3104").is_some()
            && let Some(valid_flags) = self
                .txpdo_values
                .get("valid_flags")
                .copied()
                .filter(|v| v.is_finite())
                .map(|v| v as u32)
        {
            if (valid_flags & 1) == 0 {
                return Some(
                    "无感控制已关闭且未检测到有效电机编码器反馈, 无法使能; 请先开启\"无感\"",
                );
            }
            if (valid_flags & 8) == 0 && self.sdo_live_f64("sdo.9201").is_none() {
                return Some(
                    "无感控制已关闭且未完成有感电角度校准, 无法使能; 请先开启\"无感\"或完成编码器校准",
                );
            }
        }
        None
    }

    pub(in crate::daemon) fn disarm_if_sensorless_switch_disabled(&mut self, key: &str) {
        if key != "sdo.3104"
            || self.desired_controlword() != 15
            || self
                .sensorless_enable_block_reason(self.motion_mode())
                .is_none()
        {
            return;
        }
        let mut writes = serde_json::Map::new();
        writes.insert("rxpdo.controlword".into(), json!(6));
        if let Ok(target) = self.neutral_target(self.motion_mode()) {
            writes.insert("rxpdo.target".into(), json!(target));
        }
        writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
        writes.insert("rxpdo.torque_ff".into(), json!(0.0));
        self.apply_declarative_writes(&writes);
    }

    pub(in crate::daemon) fn desired_controlword(&self) -> u16 {
        self.rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6)
    }
}

pub(in crate::daemon) fn step_cia402_enable(
    want_cw: u16,
    statusword: u16,
    enable_sequence: &[u16],
) -> u16 {
    if want_cw != 15 || enable_sequence.is_empty() {
        return want_cw;
    }
    if (statusword & 0x0008) != 0 {
        6
    } else if !matches!(statusword & 0x006F, 0x21 | 0x23 | 0x27) {
        enable_sequence.first().copied().unwrap_or(6)
    } else if (statusword & 0x006F) == 0x21 {
        enable_sequence.get(1).copied().unwrap_or(7)
    } else {
        15
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pp_setpoint_edge_cycles_through_lower_and_raise() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        let now = Instant::now();
        s.connected = true;
        s.rxpdo_values.insert("mode".into(), json!(1));
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(1.25));
        s.pp_setpoint.request_trigger();
        s.pp_setpoint.require_lower_before_raise(now);
        let (sent, _, next) = s.plan_pp_command(15, 0x27, 1, 1.25, now);
        assert_eq!(sent, 15);
        s.pp_setpoint = next;
        assert_eq!(s.pp_setpoint.phase, motion::PpPhase::Lowering);
        s.observe_pp_feedback(0x0027, Some(1), Some(15), now);
        assert_eq!(s.pp_setpoint.phase, motion::PpPhase::Idle);
        let (raised, target, next) = s.plan_pp_command(15, 0x27, 1, 1.25, now);
        assert_eq!(raised, 0x3f);
        assert_eq!(target, 1.25);
        s.pp_setpoint = next;
        assert!(matches!(
            s.pp_setpoint.phase,
            motion::PpPhase::Raising { .. }
        ));
        s.observe_pp_feedback(0x1027, Some(1), Some(0x3f), now);
        assert_eq!(s.pp_setpoint.phase, motion::PpPhase::Lowering);
        let (lowered, _, next) = s.plan_pp_command(15, 0x1027, 1, 1.25, now);
        assert_eq!(lowered, 15);
        s.pp_setpoint = next;
        s.observe_pp_feedback(0x0027, Some(1), Some(15), now);
        assert_eq!(s.pp_setpoint.phase, motion::PpPhase::Idle);
    }

    #[test]
    fn sensorless_blocks_enable_only_in_homing_mode() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.sdo.entries = Some(vec![
            json!({"id": "sdo.3104", "value": 2.0, "activeValue": 2.0}),
            json!({"id": "sdo.6102", "value": 0.0, "activeValue": 0.0}),
        ]);
        assert!(s.sensorless_enable_block_reason(10).is_none());
        assert!(s.sensorless_enable_block_reason(8).is_none());
        assert!(s.sensorless_enable_block_reason(1).is_none());
        assert!(s.sensorless_enable_block_reason(9).is_none());
        assert!(s.sensorless_enable_block_reason(3).is_none());
        assert!(s.sensorless_enable_block_reason(-124).is_none());
        assert!(s.sensorless_enable_block_reason(6).is_some());
    }

    #[test]
    fn closed_loop_enable_reports_reason_when_sensorless_off_and_no_encoder() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.sdo.entries = Some(vec![
            json!({"id": "sdo.3104", "value": 1.0, "activeValue": 1.0}),
        ]);
        s.txpdo_values.insert("valid_flags".into(), 0.0);
        assert!(s.sensorless_enable_block_reason(9).is_some());
        assert!(s.sensorless_enable_block_reason(10).is_some());
        assert!(s.sensorless_enable_block_reason(3).is_some());
        assert!(s.sensorless_enable_block_reason(-124).is_none());

        s.txpdo_values.insert("valid_flags".into(), 9.0);
        assert!(s.sensorless_enable_block_reason(9).is_none());
        assert!(s.sensorless_enable_block_reason(10).is_none());
    }

    #[test]
    fn turning_sensorless_off_disarms_controlword_when_no_encoder() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("modes_of_operation".into(), json!(9));
        s.txpdo_values.insert("valid_flags".into(), 0.0);
        s.sdo.entries = Some(vec![
            json!({"id": "sdo.3104", "value": 1.0, "activeValue": 1.0}),
        ]);
        s.disarm_if_sensorless_switch_disabled("sdo.3104");
        assert_eq!(s.desired_controlword(), 6);
    }
}
