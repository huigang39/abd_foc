use super::{array, at, schedule};
use serde_json::Value;

pub fn adc_offset_samples(project: &Value) -> Result<u32, String> {
    let duration = at(project, "bsp-peripherals", "adcOffsetDurationMs")
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("bsp-peripherals.adcOffsetDurationMs 必须为有效的正数。")?;
    let hz = at(project, "bsp-peripherals", "pwmHz")
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("bsp-peripherals.pwmHz 必须为有效的正数，才能计算零偏采样时长。")?;
    let exact = duration * hz / 1000.0;
    let nearest = exact.round();
    let count =
        if nearest >= 1.0 && (exact - nearest).abs() <= 4.0 * f64::EPSILON * exact.abs().max(1.0) {
            nearest
        } else {
            exact.ceil()
        };
    if !count.is_finite() || !(1.0..=65536.0).contains(&count) {
        return Err(
            "bsp-peripherals.adcOffsetDurationMs 按 ADC 采样频率换算后必须为 1–65536 个样本。"
                .into(),
        );
    }
    Ok(count as u32)
}

pub fn reference_deadline_us(project: &Value) -> Result<u32, String> {
    let periods: Vec<f64> = schedule::scheduled_tasks(project)?
        .iter()
        .filter(|task| {
            array(&task["entries"])
                .iter()
                .any(|entry| matches!(entry["id"].as_str(), Some("motion.step" | "zeroing.step")))
        })
        .map(|task| schedule::period_microseconds(task["frequencyHz"].as_f64().unwrap_or(0.0)))
        .collect();
    let current_period = schedule::period_microseconds(
        at(project, "bsp-peripherals", "pwmHz")
            .as_f64()
            .unwrap_or(0.0)
            / at(project, "bsp-peripherals", "currentLoopDivider")
                .as_f64()
                .unwrap_or(0.0),
    );
    if periods.is_empty()
        || periods
            .iter()
            .any(|period| !period.is_finite() || *period < 1.0 || period.fract() != 0.0)
        || !current_period.is_finite()
        || current_period <= 0.0
    {
        return Err("电流给定有效期需要有效的控制与校准任务周期。".into());
    }
    let deadline = 2.0 * periods.into_iter().fold(0.0, f64::max) + current_period.ceil();
    if !deadline.is_finite() || deadline >= 2147483648.0 {
        return Err("电流给定任务周期超过安全时基范围。".into());
    }
    Ok(deadline as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn duration_uses_adc_triggers_and_reference_uses_producer_schedule() {
        let mut project = crate::generator::neo::expected().clone();
        for (ms, samples) in [
            (51.2, 1024),
            (0.8, 16),
            (0.801, 17),
            (3276.8, 65536),
            (1e-20, 1),
        ] {
            project["instances"]["bsp-peripherals"]["parameters"]["adcOffsetDurationMs"] =
                json!(ms);
            assert_eq!(adc_offset_samples(&project).unwrap(), samples);
        }
        project["instances"]["bsp-peripherals"]["parameters"]["adcOffsetDurationMs"] =
            json!(3276.801);
        assert!(adc_offset_samples(&project).is_err());
        project["instances"]["bsp-peripherals"]["parameters"]["adcOffsetDurationMs"] = json!(51.2);
        project["instances"]["bsp-peripherals"]["parameters"]["currentLoopDivider"] = json!(2);
        assert_eq!(adc_offset_samples(&project).unwrap(), 1024);
        project["instances"]["bsp-peripherals"]["parameters"]["currentLoopDivider"] = json!(1);
        assert_eq!(reference_deadline_us(&project).unwrap(), 2050);
        project["instances"]["app-control"]["parameters"]["outerHz"] = json!(100);
        assert_eq!(reference_deadline_us(&project).unwrap(), 20050);
        let task = project["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|task| {
                array(&task["entries"])
                    .iter()
                    .any(|entry| entry == "motion.step")
            })
            .unwrap();
        task["trigger"] = json!("periodic");
        task["frequencyHz"] = json!(50);
        assert_eq!(reference_deadline_us(&project).unwrap(), 40050);
        project["instances"]["app-fault"]["parameters"]["referenceTimeoutMs"] = json!(1);
        assert_eq!(reference_deadline_us(&project).unwrap(), 40050);
    }
}
