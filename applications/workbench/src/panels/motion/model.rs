use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
pub(super) struct MotionMeta {
    pub is_conn: bool,
    pub eff_mode: Value,
    pub mode_opts: Vec<Value>,
    pub target_name: String,
    pub target_unit: String,
    pub target_max: f64,
    pub has_vel_ff: bool,
    pub has_trq_ff: bool,
    pub effort_unit: String,
    pub effort_ff_lbl: String,
    pub vel_span: f64,
    pub effort_span: f64,
    pub waveforms: Value,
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
        let target_unit = lf["targetUnit"].as_str().unwrap_or("").to_owned();
        let target_max = lf["targetMax"].as_f64().unwrap_or(10.0).max(0.1);
        let has_vel_ff = lf["modeHasVelFf"].as_bool().unwrap_or(false);
        let has_trq_ff = lf["modeHasTrqFf"].as_bool().unwrap_or(false);
        let effort_unit = lf["effortUnit"].as_str().unwrap_or("A").to_owned();
        let effort_ff_lbl = lf["effortFfLabel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
                    "前馈力矩"
                } else {
                    "前馈电流"
                }
            })
            .to_owned();
        let vel_span = lf["velSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let effort_span = lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let waveforms = lf
            .get("waveforms")
            .cloned()
            .unwrap_or_else(|| json!({"running": false}));

        let target_name = target_label(&mode_opts, &eff_mode, &target_unit);
        Self {
            is_conn,
            eff_mode,
            mode_opts,
            target_name,
            target_unit,
            target_max,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            vel_span,
            effort_span,
            waveforms,
        }
    }
}
fn target_label(options: &[Value], mode: &Value, unit: &str) -> String {
    let active = options
        .iter()
        .find(|o| rtstudio_ui::widgets::values_loose_eq(&o["value"], mode));
    if let Some(label) = active
        .and_then(|o| o["targetLabel"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return label.to_owned();
    }
    match unit {
        "rad" | "deg" => "目标位置",
        "rad/s" | "rpm" | "deg/s" => "目标速度",
        "N·m" | "Nm" | "N.m" => "目标力矩",
        "A" | "mA" => "目标电流",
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
}
