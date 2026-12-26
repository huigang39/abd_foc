use serde_json::{Value, json};

pub const MOTOR_FAULT: u32 = 1 << 1;
pub const INVERTER_FAULT: u32 = 1 << 13;
pub const KINDS: [&str; 2] = ["motor_overtemperature", "inverter_overtemperature"];

pub fn protection_mask(capabilities: u32) -> u32 {
    if !crate::control_modes::known_capabilities(capabilities) {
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
        "驱动板过温"
    };
    if entries.next().is_some() {
        return Err(format!("\"{title}\"不能重复添加"));
    }
    let value = |key: &str, label: &str| {
        fault["detection"][key]
            .as_f64()
            .filter(|v| v.is_finite() && (-50.0..=300.0).contains(v))
            .ok_or_else(|| {
                format!("请设置\"{title}\"的{label} (-50~300 °C, 且须在所用传感器量程内)")
            })
    };
    let warning = value("warningC", "预警温度")?;
    let trip = value("tripC", "过温阈值")?;
    let recovery = value("recoveryC", "恢复温度")?;
    if !((recovery as f32) < warning as f32 && (warning as f32) < trip as f32) {
        return Err(format!("\"{title}\"须满足: 恢复温度 < 预警温度 < 过温阈值"));
    }
    Ok(
        json!({"warning_c":warning,"trip_c":trip,"recovery_c":recovery,"latched":fault["latched"] == true}),
    )
}
