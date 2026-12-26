use serde_json::{Map, Value, json};

#[derive(Default)]
pub(super) struct Catalog {
    pub options: Vec<Value>,
    pub labels: Map<String, Value>,
    routes: [Vec<i64>; 3],
}

impl Catalog {
    pub fn read(
        configured: &[Value],
        effort_unit: &str,
        span: impl Fn(&str) -> f64,
        bounds: impl Fn(&str) -> Option<(f64, f64)>,
    ) -> Self {
        let field = crate::configuration::field("app-state", "cia402Modes");
        let mut catalog = Self::default();
        for mode in field["options"].as_array().into_iter().flatten() {
            let Some(code) = mode["code"].as_i64() else {
                continue;
            };
            let label = mode["label"].as_str().unwrap_or_default();
            let (short, note) = label.split_once('·').unwrap_or((label, ""));
            catalog.labels.insert(code.to_string(), json!(short.trim()));
            let (quantity, unit, slot, target_label) = match mode["controlMode"].as_str() {
                Some("position" | "impedance") => ("position", "rad", Some(0), None),
                Some("velocity") => ("velocity", "rad/s", Some(1), None),
                Some("current" | "torque") => ("effort", effort_unit, Some(2), None),
                _ if code == -124 => ("duty", "%", Some(2), Some("下桥占空比")),
                _ => ("", "", None, None),
            };
            if let Some(slot) = slot {
                catalog.routes[slot].push(code);
            }
            if !configured.is_empty() && !configured.contains(&mode["value"]) {
                continue;
            }
            let mut opt = json!({
                "value":code, "label":short.trim(), "note":note.trim(),
                "unit":unit, "defaultSpan":span(unit), "quantity":quantity,
                "velocityFeedforward":quantity=="position",
                "effortFeedforward":matches!(quantity,"position"|"velocity")
            });
            if let Some((lo, hi)) =
                bounds(unit).filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && hi > lo)
            {
                opt["min"] = json!(lo);
                opt["max"] = json!(hi);
            }
            if let Some(tl) = target_label {
                opt["targetLabel"] = json!(tl);
            }
            catalog.options.push(opt);
        }
        catalog
    }

    pub fn routing(&self, base: usize) -> Vec<Value> {
        self.routes
            .iter()
            .enumerate()
            .filter(|(_, routes)| !routes.is_empty())
            .map(|(idx, routes)| json!({"modes":routes, "offset":base+idx*4}))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_controls_both_transports_and_feedforward() {
        let modes = Catalog::read(&[json!("csv")], "A", |_| 3., |_| Some((-12., 12.)));
        assert_eq!(modes.options.len(), 1);
        assert_eq!(modes.options[0]["label"], "CSV");
        assert_eq!(modes.options[0]["velocityFeedforward"], false);
        assert_eq!(modes.options[0]["effortFeedforward"], true);
        assert_eq!(modes.options[0]["min"], -12.0);
        assert_eq!(modes.options[0]["max"], 12.0);
        for base in [8, 40] {
            let routes = modes.routing(base);
            assert!(routes[1]["modes"].as_array().unwrap().contains(&json!(9)));
            assert_eq!(routes[1]["offset"], base + 4);
        }
    }
}
