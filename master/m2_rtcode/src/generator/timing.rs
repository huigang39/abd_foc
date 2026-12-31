use crate::generator::{at, schedule};
use serde_json::Value;

pub fn adc_trigger_divider(project: &Value) -> u32 {
    let hw = &project["instances"]["hw-peripherals"]["parameters"];
    let pwm = hw["pwmHz"].as_f64().unwrap_or_default();
    let total = hw["currentLoopDivider"].as_f64().unwrap_or_default();
    if pwm <= 40_000.
        || !crate::neo_pins::supported(project)
        || !(1.0..=65536.).contains(&total)
        || total.fract() != 0.
    {
        return 1;
    }
    (2..=10)
        .rev()
        .find(|&n| {
            let hz = pwm / f64::from(n);
            (total as u32).is_multiple_of(n)
                && (10_000.0..=40_000.).contains(&hz)
                && schedule::period_microseconds(hz).fract() == 0.
        })
        .unwrap_or(1)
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
