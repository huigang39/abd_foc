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

    pub(in crate::daemon) fn sensorless_active(&self) -> bool {
        let angle_source = self
            .sdo
            .entries
            .as_deref()
            .and_then(|entries| {
                entries.iter().find_map(|entry| {
                    (entry["id"] == "sdo.3104").then(|| {
                        let raw = if entry["activeValue"].is_null() {
                            &entry["value"]
                        } else {
                            &entry["activeValue"]
                        };
                        as_f64(raw)
                    })?
                })
            })
            .or_else(|| self.sdo_values.get("sdo.3104").and_then(as_f64));
        angle_source.is_some_and(|v| v.round() as i64 == 2)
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
}
