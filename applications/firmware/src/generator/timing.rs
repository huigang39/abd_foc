use crate::generator::{array, at, schedule};
use serde_json::Value;

// On NEO the master compare triggers the ADC, while timers A/B/C run the
// carrier. Above 40 kHz keep the acquisition IRQ within the board's validated
// 10..40 kHz window. Split only on exact carrier and microsecond boundaries.
pub fn adc_trigger_divider(project: &Value) -> u32 {
    let hw = &project["instances"]["hw-peripherals"]["parameters"];
    let pwm = hw["pwmHz"].as_f64().unwrap_or_default();
    let total = hw["currentLoopDivider"].as_f64().unwrap_or_default();
    if pwm <= 40_000. || !crate::neo_pins::supported(project)
        || !(1.0..=65536.).contains(&total) || total.fract()!=0. {
        return 1;
    }
    (2..=10).rev().find(|&n| {
        let hz = pwm / f64::from(n);
        (total as u32) % n == 0 && (10_000.0..=40_000.).contains(&hz)
            && schedule::period_microseconds(hz).fract() == 0.
    }).unwrap_or(1)
}

pub fn adc_offset_samples(project: &Value) -> Result<u32, String> {
    let duration = at(project, "hw-peripherals", "adcOffsetDurationMs")
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("hw-peripherals.adcOffsetDurationMs 必须为有效的正数")?;
    let hz = at(project, "hw-peripherals", "pwmHz")
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or(crate::terminal::tr(
            "Set a positive PWM frequency to compute the offset sampling time.",
            "hw-peripherals.pwmHz 必须为有效的正数, 才能计算零偏采样时长",
        ))?;
    let exact = duration * (hz / f64::from(adc_trigger_divider(project))) / 1000.0;
    let nearest = exact.round();
    let count =
        if nearest >= 1.0 && (exact - nearest).abs() <= 4.0 * f64::EPSILON * exact.abs().max(1.0) {
            nearest
        } else {
            exact.ceil()
        };
    if !count.is_finite() || !(1.0..=65536.0).contains(&count) {
        return Err(
            "hw-peripherals.adcOffsetDurationMs 按 ADC 采样频率换算后必须为 1–65536 个样本".into(),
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
        at(project, "hw-peripherals", "pwmHz")
            .as_f64()
            .unwrap_or(0.0)
            / at(project, "hw-peripherals", "currentLoopDivider")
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
        return Err("电流给定有效期需要有效的控制与校准任务周期".into());
    }
    let deadline = 2.0 * periods.into_iter().fold(0.0, f64::max) + current_period.ceil();
    if !deadline.is_finite() || deadline >= 2147483648.0 {
        return Err("电流给定任务周期超过安全时基范围".into());
    }
    Ok(deadline as u32)
}
