use serde_json::{Value, json};

pub const MODULE: &str = "app-fault";
pub const BUDGET_PERCENT: &str = "controlIrqBudgetPercent";
pub const INTERVAL_PERCENT: &str = "controlIrqIntervalLimitPercent";

#[derive(Debug)]
pub struct TimingError {
    pub key: &'static str,
    pub message: String,
}

#[derive(Debug, PartialEq)]
pub struct Limits {
    pub budget_us: u32,
    pub interval_us: u32,
}

pub fn period_us(project: &Value) -> Option<f64> {
    project
        .pointer("/instances/bsp-peripherals/parameters/pwmHz")
        .or_else(|| project.pointer("/instances/hw-board/parameters/pwmHz"))
        .and_then(Value::as_f64)
        .filter(|hz| hz.is_finite() && *hz > 0.0)
        .map(|hz| 1_000_000.0 / hz)
}

pub fn initialize(project: &mut Value) {
    let period = period_us(project);
    let mut migrated = serde_json::Map::new();
    // The fault page owns timing protection. Scheduler keys are import-only.
    for module in ["app-runtime", "app-scheduler", "app-safety", MODULE] {
        let Some(parameters) = project
            .pointer_mut(&format!("/instances/{module}/parameters"))
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        for (key, legacy) in [
            (BUDGET_PERCENT, "controlIrqBudgetUs"),
            (INTERVAL_PERCENT, "controlIrqIntervalLimitUs"),
        ] {
            if let Some(period) = period
                && let Some(old) = parameters.remove(legacy)
            {
                parameters.entry(key).or_insert_with(|| {
                    old.as_f64()
                        .filter(|us| us.is_finite() && us.fract() == 0.0)
                        .map_or(Value::Null, |us| json!(us / period * 100.0))
                });
            }
            if let Some(value) = parameters.remove(key) {
                migrated.insert(key.into(), value);
            }
        }
    }
    if !migrated.is_empty() {
        if project["instances"][MODULE]["parameters"].is_null() {
            project["instances"][MODULE]["parameters"] = json!({});
        }
        if let Some(parameters) = project["instances"][MODULE]["parameters"].as_object_mut() {
            parameters.extend(migrated);
        }
    }
    if let Some(provenance) = project["provenance"].as_object_mut() {
        for module in ["app-runtime", "app-scheduler", "app-safety"] {
            for (key, legacy) in [
                (BUDGET_PERCENT, "controlIrqBudgetUs"),
                (INTERVAL_PERCENT, "controlIrqIntervalLimitUs"),
            ] {
                for source in [key, legacy] {
                    if source == legacy && period.is_none() {
                        continue;
                    }
                    if let Some(value) = provenance.remove(&format!("{module}.{source}")) {
                        provenance.entry(format!("{MODULE}.{key}")).or_insert(value);
                    }
                }
            }
        }
    }
}

pub fn resolve(project: &Value, period: f64) -> Result<Limits, TimingError> {
    let parameter = |key: &str| {
        [MODULE, "app-safety", "app-scheduler", "app-runtime"]
            .iter()
            .find_map(|module| {
                project
                    .pointer(&format!("/instances/{module}/parameters"))
                    .and_then(|p| p.get(key))
            })
    };
    let limit = |key: &'static str, legacy: &'static str, default: f64, budget: bool| {
        let label = if budget {
            "控制中断执行预算"
        } else {
            "控制中断最大间隔"
        };
        let fail = |key, message| TimingError { key, message };
        if !period.is_finite() || !(1.0..=1_000_000.0).contains(&period) {
            return Err(fail(
                key,
                "请先设置有效的 PWM 频率，以计算控制中断周期。".into(),
            ));
        }
        let (value, reported_key, percent) = if let Some(value) = parameter(key) {
            (value.as_f64(), key, true)
        } else if let Some(value) = parameter(legacy) {
            (value.as_f64(), legacy, false)
        } else {
            (Some(default), key, true)
        };
        let value = value
            .filter(|v| v.is_finite())
            .ok_or_else(|| fail(reported_key, format!("请填写{label}。")))?;
        let us = if percent {
            if (budget && !(value > 0.0 && value <= 100.0)) || (!budget && value < 100.0) {
                return Err(fail(
                    key,
                    format!(
                        "{label}{}。",
                        if budget {
                            "应大于 0% 且不超过 100%"
                        } else {
                            "不能小于 100%"
                        }
                    ),
                ));
            }
            let scaled = period * value / 100.0;
            // Round toward the conservative side of each protection threshold.
            if budget {
                (scaled + 1e-9).floor()
            } else {
                (scaled - 1e-9).ceil()
            }
        } else {
            if value.fract() != 0.0 {
                return Err(fail(legacy, format!("{label}应为整数 μs。")));
            }
            value
        };
        if !us.is_finite()
            || !(1.0..=1_000_000.0).contains(&us)
            || (budget && us > period)
            || (!budget && us < period)
        {
            return Err(fail(
                reported_key,
                format!(
                    "{label}换算后超出范围：执行预算为 1～控制周期 μs，最大间隔为控制周期～1000000 μs。"
                ),
            ));
        }
        Ok(us as u32)
    };
    Ok(Limits {
        budget_us: limit(BUDGET_PERCENT, "controlIrqBudgetUs", 80.0, true)?,
        interval_us: limit(INTERVAL_PERCENT, "controlIrqIntervalLimitUs", 150.0, false)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_thresholds_migrate_once_and_percentages_follow_pwm_period() {
        let mut p = json!({"instances": {
            "bsp-peripherals":{"parameters":{"pwmHz":20000}},
            "app-scheduler":{"parameters":{"controlIrqBudgetUs":35,"controlIrqIntervalLimitUs":75}}
        }});
        initialize(&mut p);
        assert_eq!(
            p["instances"]["app-fault"]["parameters"][BUDGET_PERCENT],
            70.0
        );
        assert_eq!(
            resolve(&p, 50.0).unwrap(),
            Limits {
                budget_us: 35,
                interval_us: 75
            }
        );
        let once = p.clone();
        initialize(&mut p);
        assert_eq!(p, once);
        p["instances"]["bsp-peripherals"]["parameters"]["pwmHz"] = json!(10000);
        assert_eq!(
            resolve(&p, period_us(&p).unwrap()).unwrap(),
            Limits {
                budget_us: 70,
                interval_us: 150
            }
        );
    }

    #[test]
    fn invalid_percentages_and_sub_microsecond_budgets_are_rejected() {
        for (key, value) in [
            (BUDGET_PERCENT, json!(0)),
            (BUDGET_PERCENT, json!(101)),
            (BUDGET_PERCENT, Value::Null),
            (BUDGET_PERCENT, json!(0.1)),
            (INTERVAL_PERCENT, json!(99)),
            (INTERVAL_PERCENT, json!(3_000_000)),
        ] {
            let p = json!({"instances":{"app-runtime":{"parameters":{key:value}}}});
            assert_eq!(resolve(&p, 50.0).unwrap_err().key, key);
        }
        let p = json!({"instances":{"app-runtime":{"parameters":{
            BUDGET_PERCENT:79.5, INTERVAL_PERCENT:150.5}}}});
        assert_eq!(
            resolve(&p, 50.0).unwrap(),
            Limits {
                budget_us: 39,
                interval_us: 76
            }
        );
        let mut invalid_legacy = json!({"instances":{
            "bsp-peripherals":{"parameters":{"pwmHz":20000}},
            "app-scheduler":{"parameters":{"controlIrqBudgetUs":39.5,"controlIrqIntervalLimitUs":75}}
        }});
        initialize(&mut invalid_legacy);
        assert_eq!(
            resolve(&invalid_legacy, 50.0).unwrap_err().key,
            BUDGET_PERCENT
        );
    }
}
