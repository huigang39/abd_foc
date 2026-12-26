use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
pub(super) struct MotionMeta {
    pub is_conn: bool,
    pub is_asc: bool,
    pub eff_mode: Value,
    pub mode_opts: Vec<Value>,
    pub target_name: String,
    pub target_unit: String,
    pub target_max: f64,
    pub target_bounds: Option<(f64, f64)>,
    pub has_vel_ff: bool,
    pub has_trq_ff: bool,
    pub effort_unit: String,
    pub effort_ff_lbl: String,
    pub vel_span: f64,
    pub vel_bounds: Option<(f64, f64)>,
    pub effort_span: f64,
    pub effort_bounds: Option<(f64, f64)>,
    pub waveforms: Value,
}

fn parse_bounds(v: &Value) -> Option<(f64, f64)> {
    let arr = v.as_array()?;
    let lo = arr.first()?.as_f64()?;
    let hi = arr.get(1)?.as_f64()?;
    (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
}

impl MotionMeta {
    pub fn effective_mode(link: &Value) -> &Value {
        link.get("effectiveMode")
            .filter(|v| !v.is_null())
            .or_else(|| link["modeOptions"].as_array()?.first()?.get("value"))
            .unwrap_or(&Value::Null)
    }

    pub fn read(lf: &Value, is_conn: bool) -> Self {
        let mode_opts = lf["modeOptions"].as_array().cloned().unwrap_or_default();
        let eff_mode = Self::effective_mode(lf).clone();
        let is_asc = eff_mode.as_i64() == Some(-124);
        let target_unit = if is_asc {
            "%".to_owned()
        } else {
            lf["targetUnit"].as_str().unwrap_or("").to_owned()
        };
        let target_max = if is_asc {
            100.0
        } else {
            lf["targetMax"].as_f64().unwrap_or(10.0).max(0.1)
        };
        let target_bounds = if is_asc {
            Some((0.0, 100.0))
        } else {
            parse_bounds(&lf["targetBounds"])
        };
        let has_vel_ff = !is_asc && lf["modeHasVelFf"].as_bool().unwrap_or(false);
        let has_trq_ff = !is_asc && lf["modeHasTrqFf"].as_bool().unwrap_or(false);
        let effort_unit = lf["effortUnit"].as_str().unwrap_or("A").to_owned();
        let effort_ff_lbl = lf["effortFfLabel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or({
                if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
                    "力矩前馈"
                } else {
                    "电流前馈"
                }
            })
            .to_owned();
        let vel_span = lf["velSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let vel_bounds = parse_bounds(&lf["velBounds"]);
        let effort_span = lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let effort_bounds = parse_bounds(&lf["effortBounds"]);
        let waveforms = lf
            .get("waveforms")
            .cloned()
            .unwrap_or_else(|| json!({"running": false}));

        let target_name = if is_asc {
            "下桥占空比".to_owned()
        } else {
            target_label(&mode_opts, &eff_mode, &target_unit)
        };
        Self {
            is_conn,
            is_asc,
            eff_mode,
            mode_opts,
            target_name,
            target_unit,
            target_max,
            target_bounds,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            vel_span,
            vel_bounds,
            effort_span,
            effort_bounds,
            waveforms,
        }
    }

    pub fn capture_offset_hint(&self, channel: &str) -> Option<&'static str> {
        match channel {
            "velocityFf" => self.has_vel_ff.then_some("当前速度"),
            "torqueFf" => {
                if !self.has_trq_ff {
                    return None;
                }
                effort_capture_hint(&self.effort_unit)
            }
            _ => {
                let active = self
                    .mode_opts
                    .iter()
                    .find(|o| crate::ui::widgets::values_loose_eq(&o["value"], &self.eff_mode));
                let quantity = active.and_then(|o| o["quantity"].as_str()).unwrap_or("");
                let unit = self.target_unit.as_str();
                match quantity {
                    "position" => {
                        matches!(unit, "rad" | "deg" | "round" | "").then_some("当前位置")
                    }
                    "velocity" => {
                        matches!(unit, "rad/s" | "rpm" | "deg/s" | "").then_some("当前速度")
                    }
                    "effort" => effort_capture_hint(if unit.is_empty() {
                        &self.effort_unit
                    } else {
                        unit
                    }),
                    "" => match unit {
                        "rad" | "deg" | "round" => Some("当前位置"),
                        "rad/s" | "rpm" | "deg/s" => Some("当前速度"),
                        "A" | "mA" => Some("当前电流"),
                        "N·m" | "Nm" | "N.m" => Some("当前力矩"),
                        "" => match self.eff_mode.as_i64() {
                            Some(1 | 8 | -128 | -6) => Some("当前位置"),
                            Some(3 | 9) => Some("当前速度"),
                            Some(4 | 10 | -1) => effort_capture_hint(&self.effort_unit),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                }
            }
        }
    }
}

fn effort_capture_hint(unit: &str) -> Option<&'static str> {
    match unit {
        "N·m" | "Nm" | "N.m" => Some("当前力矩"),
        "A" | "mA" => Some("当前电流"),
        _ => None,
    }
}
fn target_label(options: &[Value], mode: &Value, unit: &str) -> String {
    let active = options
        .iter()
        .find(|o| crate::ui::widgets::values_loose_eq(&o["value"], mode));
    if let Some(label) = active
        .and_then(|o| o["targetLabel"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return label.to_owned();
    }
    match unit {
        "rad" | "deg" | "round" => "目标位置",
        "rad/s" | "rpm" | "deg/s" => "目标速度",
        "N·m" | "Nm" | "N.m" => "目标力矩",
        "A" | "mA" => "目标电流",
        "%" => "下桥占空比",
        _ => active
            .and_then(|o| o["note"].as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("目标值"),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_name_uses_the_active_motion_quantity() {
        for (mode, unit, label) in [
            (9, "rad/s", "目标速度"),
            (8, "rad", "目标位置"),
            (77, "", "自定义目标"),
            (4, "N·m", "目标力矩"),
            (10, "A", "目标电流"),
        ] {
            assert_eq!(
                target_label(
                    &[json!({"value":77,"targetLabel":"自定义目标"})],
                    &json!(mode),
                    unit
                ),
                label
            );
        }
    }

    #[test]
    fn string_modes_and_custom_effort_follow_the_profile() {
        let link = json!({"modeOptions":[{"value":"pressure","targetLabel":"压力"},{"value":"flow","targetLabel":"流量"}],
            "effectiveMode":"flow","effortFfLabel":"阀门前馈"});
        let meta = MotionMeta::read(&link, false);
        assert_eq!(meta.target_name, "流量");
        assert_eq!(meta.effort_ff_lbl, "阀门前馈");
    }

    #[test]
    fn capture_offset_hint_covers_position_velocity_current_torque_and_feedforwards() {
        let csp_curr = MotionMeta::read(
            &json!({
                "modeOptions": [
                    {"value": 8, "quantity": "position", "unit": "rad"},
                    {"value": 9, "quantity": "velocity", "unit": "rad/s"},
                    {"value": 10, "quantity": "effort", "unit": "A"},
                    {"value": 6, "quantity": "", "unit": ""}
                ],
                "effectiveMode": 8,
                "targetUnit": "rad",
                "modeHasVelFf": true,
                "modeHasTrqFf": true,
                "effortUnit": "A"
            }),
            true,
        );
        assert_eq!(csp_curr.capture_offset_hint("target"), Some("当前位置"));
        assert_eq!(csp_curr.capture_offset_hint("velocityFf"), Some("当前速度"));
        assert_eq!(csp_curr.capture_offset_hint("torqueFf"), Some("当前电流"));

        let csv_trq = MotionMeta::read(
            &json!({
                "modeOptions": [{"value": 9, "quantity": "velocity", "unit": "rad/s"}],
                "effectiveMode": 9,
                "targetUnit": "rad/s",
                "modeHasVelFf": false,
                "modeHasTrqFf": true,
                "effortUnit": "N·m"
            }),
            true,
        );
        assert_eq!(csv_trq.capture_offset_hint("target"), Some("当前速度"));
        assert_eq!(csv_trq.capture_offset_hint("velocityFf"), None);
        assert_eq!(csv_trq.capture_offset_hint("torqueFf"), Some("当前力矩"));

        let cst_trq = MotionMeta::read(
            &json!({
                "modeOptions": [{"value": 10, "quantity": "effort", "unit": "N·m"}],
                "effectiveMode": 10,
                "targetUnit": "N·m",
                "effortUnit": "N·m"
            }),
            true,
        );
        assert_eq!(cst_trq.capture_offset_hint("target"), Some("当前力矩"));

        let hm = MotionMeta::read(
            &json!({
                "modeOptions": [{"value": 6, "quantity": "", "unit": ""}],
                "effectiveMode": 6,
                "targetUnit": ""
            }),
            true,
        );
        assert_eq!(hm.capture_offset_hint("target"), None);
    }

    #[test]
    fn motion_meta_parses_device_bounds_and_asc_duty_range() {
        let csv = MotionMeta::read(
            &json!({
                "effectiveMode": 9,
                "targetUnit": "rad/s",
                "targetMax": 500.0,
                "targetBounds": [-1000.0, 1000.0],
                "velSpan": 500.0,
                "velBounds": [-1000.0, 1000.0],
                "effortSpan": 1.0,
                "effortBounds": [-40.0, 40.0]
            }),
            true,
        );
        assert_eq!(csv.target_bounds, Some((-1000.0, 1000.0)));
        assert_eq!(csv.vel_bounds, Some((-1000.0, 1000.0)));
        assert_eq!(csv.effort_bounds, Some((-40.0, 40.0)));

        let csp = MotionMeta::read(
            &json!({
                "effectiveMode": 8,
                "targetUnit": "rad",
                "targetMax": 6.283,
                "targetBounds": null
            }),
            true,
        );
        assert_eq!(csp.target_bounds, None);

        let asc = MotionMeta::read(&json!({"effectiveMode": -124}), true);
        assert_eq!(asc.target_bounds, Some((0.0, 100.0)));
    }
}
