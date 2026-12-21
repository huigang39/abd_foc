use super::*;

#[derive(Default)]
struct Mode {
    unit: String,
    position: bool,
    span: Option<f64>,
    velocity_ff: bool,
    effort_ff: bool,
}

pub(in crate::daemon) struct Catalog {
    pub(in crate::daemon) options: Vec<Value>,
    modes: BTreeMap<i64, Mode>,
    target_max: f64,
    pub(in crate::daemon) velocity_span: f64,
    pub(in crate::daemon) effort_span: f64,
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
            if quantity == "velocity" {
                velocity_span = velocity_span.or(span);
            } else if quantity == "effort" {
                effort_span = effort_span.or(span);
                if !unit.is_empty() {
                    effort_unit.get_or_insert_with(|| unit.to_owned());
                }
            }
            modes.entry(code as i64).or_insert_with(|| Mode {
                unit: unit.to_owned(),
                position: quantity == "position"
                    || matches!(unit, "rad" | "deg")
                    || (quantity.is_empty()
                        && unit.is_empty()
                        && matches!(code as i64, 1 | 8 | -128)),
                span,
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
            effort_unit: effort_unit.unwrap_or_else(|| "A".into()),
        }
    }

    pub(in crate::daemon) fn target(&self, code: i64) -> (&str, f64) {
        self.modes.get(&code).map_or(("", self.target_max), |m| {
            (&m.unit, m.span.unwrap_or(self.target_max))
        })
    }

    pub(in crate::daemon) fn position_target(&self, code: i64) -> bool {
        self.modes
            .get(&code)
            .map_or(matches!(code, 1 | 8 | -128), |mode| mode.position)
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
}
