use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::daemon) enum MotionQuantity {
    Position,
    Velocity,
    Effort,
    #[default]
    Other,
}

impl MotionQuantity {
    fn infer(quantity: &str, unit: &str, code: i64) -> Self {
        match quantity {
            "position" => Self::Position,
            "velocity" => Self::Velocity,
            "effort" => Self::Effort,
            "" => match unit {
                "rad" | "deg" => Self::Position,
                "rad/s" | "rpm" | "deg/s" => Self::Velocity,
                "A" | "mA" | "N·m" | "Nm" | "N.m" => Self::Effort,
                "" => Self::from_code(code),
                _ => Self::Other,
            },
            _ => Self::Other,
        }
    }

    fn from_code(code: i64) -> Self {
        match code {
            1 | 8 | -128 | -6 => Self::Position,
            3 | 9 => Self::Velocity,
            4 | 10 | -1 => Self::Effort,
            _ => Self::Other,
        }
    }
}

#[derive(Default)]
struct Mode {
    unit: String,
    quantity: MotionQuantity,
    span: Option<f64>,
    bounds: Option<(f64, f64)>,
    velocity_ff: bool,
    effort_ff: bool,
}

pub(in crate::daemon) struct Catalog {
    pub(in crate::daemon) options: Vec<Value>,
    modes: BTreeMap<i64, Mode>,
    target_max: f64,
    pub(in crate::daemon) velocity_span: f64,
    pub(in crate::daemon) effort_span: f64,
    pub(in crate::daemon) velocity_bounds: Option<(f64, f64)>,
    pub(in crate::daemon) effort_bounds: Option<(f64, f64)>,
    pub(in crate::daemon) effort_unit: String,
}

impl Catalog {
    pub(in crate::daemon) fn from_profile(profile: &DeviceProfile) -> Self {
        let mut options = Vec::new();
        let mut target_max = 20.;
        for widget in profile
            .panels
            .iter()
            .flat_map(|p| p["widgets"].as_array().into_iter().flatten())
        {
            let binding = widget["bind"].as_str().or_else(|| widget["id"].as_str());
            match binding {
                Some("rxpdo.mode" | "ctrl.mode") => {
                    if let Some(items) = widget["options"].as_array().filter(|a| !a.is_empty()) {
                        options = items.clone();
                    }
                }
                Some("rxpdo.target" | "ctrl.target") => {
                    if let Some(v) = widget["max"].as_f64() {
                        target_max = v.abs().max(1.);
                    }
                }
                _ => {}
            }
        }
        let mut modes = BTreeMap::new();
        let mut velocity_span = None;
        let mut effort_span = None;
        let mut velocity_bounds = None;
        let mut effort_bounds = None;
        let mut effort_unit = profile
            .pdo
            .rxpdo
            .iter()
            .find(|e| e.key() == "torque_ff")
            .and_then(|e| e.unit.as_deref())
            .filter(|u| !u.is_empty())
            .map(str::to_owned);
        for item in &options {
            let Some(code) = as_f64(&item["value"]).filter(|n| n.fract() == 0.) else {
                continue;
            };
            let unit = item["unit"].as_str().unwrap_or("");
            let quantity = item["quantity"].as_str().unwrap_or("");
            let span = item["defaultSpan"]
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.);
            let bounds = item["min"]
                .as_f64()
                .zip(item["max"].as_f64())
                .filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && hi > lo);
            if quantity == "velocity" {
                velocity_span = velocity_span.or(span);
                velocity_bounds = velocity_bounds.or(bounds);
            } else if quantity == "effort" {
                effort_span = effort_span.or(span);
                effort_bounds = effort_bounds.or(bounds);
                if !unit.is_empty() {
                    effort_unit.get_or_insert_with(|| unit.to_owned());
                }
            }
            let resolved_qty = MotionQuantity::infer(quantity, unit, code as i64);
            modes.entry(code as i64).or_insert_with(|| Mode {
                unit: unit.to_owned(),
                quantity: resolved_qty,
                span,
                bounds,
                velocity_ff: item["velocityFeedforward"]
                    .as_bool()
                    .unwrap_or(quantity == "position"),
                effort_ff: item["effortFeedforward"]
                    .as_bool()
                    .unwrap_or(matches!(quantity, "position" | "velocity")),
            });
        }
        Self {
            options,
            modes,
            target_max,
            velocity_span: velocity_span.unwrap_or(10.),
            effort_span: effort_span.unwrap_or(target_max),
            velocity_bounds,
            effort_bounds,
            effort_unit: effort_unit.unwrap_or_else(|| "A".into()),
        }
    }

    pub(in crate::daemon) fn supports_mode(&self, code: i64) -> bool {
        self.modes.contains_key(&code)
    }

    pub(in crate::daemon) fn target(&self, code: i64) -> (&str, f64) {
        if code == -124 {
            return ("%", 100.0);
        }
        self.modes.get(&code).map_or(("", self.target_max), |m| {
            (&m.unit, m.span.unwrap_or(self.target_max))
        })
    }

    pub(in crate::daemon) fn mode_bounds(&self, code: i64) -> Option<(f64, f64)> {
        if code == -124 {
            return Some((0.0, 100.0));
        }
        self.modes.get(&code).and_then(|m| m.bounds)
    }

    pub(in crate::daemon) fn target_quantity(&self, code: i64) -> MotionQuantity {
        self.modes
            .get(&code)
            .map_or_else(|| MotionQuantity::from_code(code), |mode| mode.quantity)
    }

    pub(in crate::daemon) fn position_target(&self, code: i64) -> bool {
        self.target_quantity(code) == MotionQuantity::Position
    }

    pub(in crate::daemon) fn feedforward(&self, code: i64) -> (bool, bool) {
        self.modes
            .get(&code)
            .map_or((false, false), |m| (m.velocity_ff, m.effort_ff))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_controls_preview_and_transmission_with_nonstandard_mode_codes() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[
            {"bind":"rxpdo.mode","options":[
                {"value":72,"quantity":"position","unit":"mm","defaultSpan":19,"effortFeedforward":false},
                {"value":73,"quantity":"velocity","unit":"mm/s","defaultSpan":2},
                {"value":74,"quantity":"effort","unit":"N","defaultSpan":7}
            ]}
        ]}));
        state.apply_profile(profile, None);
        state.rxpdo_values.insert("mode".into(), json!(72));
        state.rxpdo_values.insert("velocity_ff".into(), json!(4));
        state.rxpdo_values.insert("torque_ff".into(), json!(5));
        assert_eq!(state.motion_catalog.target(72), ("mm", 19.));
        assert_eq!(state.motion_catalog.velocity_span, 2.);
        assert_eq!(state.motion_catalog.effort_span, 7.);
        assert_eq!(state.motion_catalog.effort_unit, "N");
        assert_eq!(state.motion_catalog.feedforward(72), (true, false));
        let (_, v, q) = state.compute_effective_motion_commands(0x27, 0.);
        assert_eq!((v, q), (4., 0.));
        state.apply_profile(DeviceProfile::default(), None);
        assert_eq!(state.motion_catalog.feedforward(72), (false, false));
    }

    #[test]
    fn pdo_write_and_waveform_clamp_to_live_device_limits_while_position_stays_unbounded() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[
            {"bind":"rxpdo.mode","options":[
                {"value":8,"quantity":"position","unit":"rad","defaultSpan":6.283},
                {"value":9,"quantity":"velocity","unit":"rad/s","defaultSpan":500.0},
                {"value":10,"quantity":"effort","unit":"A","defaultSpan":1.0}
            ]}
        ]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state
            .sdo_values
            .insert("actuator.maxVelocityRpm".into(), json!(9549.3));
        state
            .sdo_values
            .insert("actuator.reducerRatio".into(), json!(1.0));
        state
            .sdo_values
            .insert("actuator.maxCurrentA".into(), json!(40.0));
        state
            .sdo_values
            .insert("board.maxCurrentA".into(), json!(45.0));

        let (_, vel_hi) = state.motion_velocity_bounds().unwrap();
        assert!((vel_hi - 1000.00037).abs() < 1e-3);
        assert_eq!(state.motion_effort_bounds(), Some((-40.0, 40.0)));
        assert_eq!(state.motion_target_bounds(8), None);

        let resp = crate::daemon::execute_state_action(
            &mut state,
            "pdo.write",
            &json!({"writes":{"rxpdo.mode":9,"rxpdo.target":1200.0,"rxpdo.torque_ff":-55.0}}),
        )
        .unwrap();
        let clamped_target = resp["rxpdoValues"]["target"].as_f64().unwrap();
        let clamped_trq = resp["rxpdoValues"]["torque_ff"].as_f64().unwrap();
        assert!((clamped_target - vel_hi).abs() < 1e-6);
        assert_eq!(clamped_trq, -40.0);
        assert!(state.logs_json.iter().any(|l| {
            l["message"]
                .as_str()
                .is_some_and(|m| m.contains("自动钳位"))
        }));

        crate::daemon::execute_state_action(
            &mut state,
            "waveform.set",
            &json!({"channel":"target","patch":{"shape":"sine","offset":1500.0,"amplitude":3000.0}}),
        )
        .unwrap();
        assert!((state.wave_target.offset - vel_hi).abs() < 1e-6);
        assert!((state.wave_target.amplitude - vel_hi).abs() < 1e-6);
        state.waveform_running = true;
        let (eff_t, _, _) = state.compute_effective_motion_commands(0x27, 0.25);
        assert!(eff_t.abs() <= vel_hi + 1e-6);

        let pos_resp = crate::daemon::execute_state_action(
            &mut state,
            "pdo.write",
            &json!({"writes":{"rxpdo.mode":8,"rxpdo.target":250.0}}),
        )
        .unwrap();
        assert_eq!(pos_resp["rxpdoValues"]["target"].as_f64(), Some(250.0));
    }
}
