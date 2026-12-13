use serde_json::Value;

pub(crate) fn can_confirm(wf: &Value) -> bool {
    wf["id"] != "encoder_joint" && wf["requiresConfirm"] == true
}

pub(crate) fn encoder_stage(wf: &Value, snapshot: &Value) -> u32 {
    if wf["phase"] != "running" || wf["feedbackSeen"] == false {
        return 0;
    }
    let raw = wf["stage"].as_f64().filter(|n| *n > 0.).or_else(|| {
        let tx = &snapshot["txpdoValues"];
        (tx["valid_flags"].as_f64()? as u32 & 16 != 0)
            .then(|| tx["pending_calibration_confirm"].as_f64())
            .flatten()
    });
    if let Some(stage) = raw.filter(|n| *n > 0.) {
        return stage as u32;
    }
    let tenths = (wf["progressPct"].as_f64().unwrap_or_default() * 10.).round() as u32;
    let (offset, unit, count) = match wf["activeVariant"].as_str() {
        Some("motor") => (0, 100, 8),
        Some("output") => (8, 100, 8),
        _ => (0, 55, 16),
    };
    if (1..=count * unit).contains(&tenths) && tenths % unit == 0 {
        offset + tenths / unit
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encoder_feedback_matches_gw_stage_codes() {
        let mut wf = json!({"id":"encoder_joint","phase":"running","progressPct":66,"activeVariant":"all"});
        assert_eq!(encoder_stage(&wf, &Value::Null), 12);
        let tx = json!({"txpdoValues":{"valid_flags":16.0,"pending_calibration_confirm":11.0}});
        assert_eq!(encoder_stage(&wf, &tx), 11);
        wf["activeVariant"] = json!("output");
        wf["progressPct"] = json!(40);
        assert_eq!(encoder_stage(&wf, &Value::Null), 12);
        wf["activeVariant"] = json!("motor");
        assert_eq!(encoder_stage(&wf, &Value::Null), 4);
        wf["feedbackSeen"] = json!(false);
        assert_eq!(encoder_stage(&wf, &tx), 0);
        wf["requiresConfirm"] = json!(true);
        assert!(!can_confirm(&wf));
        wf["id"] = json!("electrical_zero");
        assert!(can_confirm(&wf));
    }
}
