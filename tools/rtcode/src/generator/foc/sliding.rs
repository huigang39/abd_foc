use crate::generator::foc_flux;
use serde_json::{Value, json};

pub fn configure(project: &Value, config: &mut Value) -> Result<bool, String> {
    config["sliding_mode_observer_enabled"] = json!(false);
    let Some(child) = foc_flux::selected_kind(project, "smo")? else {
        return Ok(false);
    };
    let params = &child["parameters"];
    let number = |key: &str, minimum: f64, maximum: f64| -> Result<f64, String> {
        params[key]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= minimum && *value <= maximum)
            .ok_or_else(|| format!("滑模观测器 {key} 必须在 {minimum} 至 {maximum} 之间"))
    };
    let dt = config["sample_period_us"]
        .as_f64()
        .ok_or("缺少电流采样周期")?
        * 1e-6;
    let gain = number("gain", f64::from(f32::MIN_POSITIVE), 10000.0)?;
    let pll = number("pllBandwidthHz", 0.001, 0.25 / (std::f64::consts::TAU * dt))?;
    config["sliding_mode_observer"] = json!({
        "resistance_ohm":config["current"]["resistance_ohm"],
        "inductance_d_h":config["current"]["inductance_d_h"],
        "inductance_q_h":config["current"]["inductance_q_h"],
        "gain_v":gain, "boundary_a":0.05,
        "emf_filter_hz":500.0f64.min(0.5 / (std::f64::consts::TAU * dt)),
        "pll_bandwidth_hz":pll, "speed_filter_hz":0.0, "signal_floor_v":0.1f64.min(gain * 0.1),
        "valid_time_us":100000, "extraction":0
    });
    config["sliding_mode_observer_enabled"] = json!(
        child["enabled"] == true && project["instances"]["algo-observer"]["runtimeEnabled"] != false
    );
    Ok(true)
}
