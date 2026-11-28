use serde_json::{Value, json};

pub const MOTOR_FAULT: u32 = 1 << 19;
pub const INVERTER_FAULT: u32 = 1 << 20;
pub const KINDS: [&str; 2] = ["motor_overtemperature", "inverter_overtemperature"];

pub fn protection_mask(capabilities: u32) -> u32 {
    if capabilities & 0xffff_0000 != 0x4341_0000 {
        return 0;
    }
    (if capabilities & (1 << 9) != 0 {
        MOTOR_FAULT
    } else {
        0
    }) | (if capabilities & (1 << 10) != 0 {
        INVERTER_FAULT
    } else {
        0
    })
}

pub fn warning_mask(statusword: u16, protection: u32) -> u32 {
    ((if statusword & 0x4000 != 0 {
        MOTOR_FAULT
    } else {
        0
    }) | (if statusword & 0x8000 != 0 {
        INVERTER_FAULT
    } else {
        0
    })) & protection
}

pub fn limits(project: &Value, kind: &str) -> Result<Value, String> {
    let mut entries = project["design"]["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|fault| fault["detection"]["kind"] == kind);
    let Some(fault) = entries.next() else {
        return Ok(json!({"warning_c":0,"trip_c":0,"recovery_c":0,"latched":false}));
    };
    let title = if kind == KINDS[0] {
        "电机过温"
    } else {
        "逆变器过温"
    };
    if entries.next().is_some() {
        return Err(format!("{title}不能重复添加。"));
    }
    let value = |key: &str, label: &str| {
        fault["detection"][key]
            .as_f64()
            .filter(|v| v.is_finite() && (-50.0..=300.0).contains(v))
            .ok_or_else(|| {
                format!("请设置{title}的{label}（-50～300 °C，且须在所用传感器量程内）。")
            })
    };
    let warning = value("warningC", "警告阈值")?;
    let trip = value("tripC", "过温阈值")?;
    let recovery = value("recoveryC", "恢复温度")?;
    if !((recovery as f32) < warning as f32 && (warning as f32) < trip as f32) {
        return Err(format!("{title}须满足：恢复温度 < 警告阈值 < 过温阈值。"));
    }
    Ok(
        json!({"warning_c":warning,"trip_c":trip,"recovery_c":recovery,"latched":fault["latched"] == true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds_require_explicit_ordered_values() {
        let mut p = json!({"design":{"faults":[{"latched":true,"detection":{
            "kind":KINDS[0],"warningC":80,"tripC":100,"recoveryC":70}}]}});
        assert_eq!(limits(&p, KINDS[0]).unwrap()["warning_c"], 80.0);
        for invalid in [json!(null), json!(100), json!(100.0000001), json!(301)] {
            p["design"]["faults"][0]["detection"]["warningC"] = invalid;
            assert!(limits(&p, KINDS[0]).is_err());
        }
        assert_eq!(
            warning_mask(0xc0a7, protection_mask(0x4341_0600)),
            MOTOR_FAULT | INVERTER_FAULT
        );
        assert_eq!(protection_mask(0x0600), 0);
    }
}
