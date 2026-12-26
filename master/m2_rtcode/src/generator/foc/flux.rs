use crate::generator::{array, text};
use serde_json::{Value, json};

pub fn selected(project: &Value) -> Result<Option<&Value>, String> {
    selected_kind(project, "flux")
}

pub fn selected_kind<'a>(project: &'a Value, kind: &str) -> Result<Option<&'a Value>, String> {
    let module = &project["instances"]["algo-observer"];
    if module["enabled"] != true {
        return Ok(None);
    }
    let children: Vec<_> = array(&module["parameters"]["children"])
        .iter()
        .filter(|child| child["compiled"] == true && child["type"] == kind)
        .collect();
    if children.len() > 1 {
        return Err(format!("电流采样链路只支持一个 {kind} 观测器实例"));
    }
    Ok(children.first().copied())
}

pub fn calibration_selected(project: &Value) -> Result<u32, String> {
    let source = text(&project["instances"]["algo-calibration"]["parameters"]["nonlinearSource"]);
    if source == "forced" {
        return Ok(0);
    }
    let active_kind = crate::sensorless::selection(project);
    if source == "observer" {
        for (kind, code) in [("flux", 1), ("smo", 2)] {
            if active_kind == kind
                && let Some(child) = selected_kind(project, kind)?
                && child["enabled"] == true
                && project["instances"]["algo-observer"]["runtimeEnabled"] != false
            {
                return Ok(code);
            }
        }
        return Err("请选择已配置并启用的磁链或滑模观测器".into());
    }
    for (kind, code) in [("flux", 1), ("smo", 2)] {
        if let Some(child) = selected_kind(project, kind)?
            && source == format!("observer:{}:{kind}.angle", text(&child["id"]))
            && child["enabled"] == true
            && project["instances"]["algo-observer"]["runtimeEnabled"] != false
        {
            return Ok(code);
        }
    }
    Err("请选择已配置并启用的磁链或滑模观测器".into())
}

pub fn configure(project: &Value, config: &mut Value) -> Result<bool, String> {
    config["flux_observer_enabled"] = json!(false);
    let Some(child) = selected(project)? else {
        return Ok(false);
    };
    let params = &child["parameters"];
    let number = |key: &str, minimum: f64, maximum: f64| -> Result<f64, String> {
        params[key]
            .as_f64()
            .filter(|value| value.is_finite() && *value >= minimum && *value <= maximum)
            .ok_or_else(|| format!("磁链观测器 {key} 必须在 {minimum} 至 {maximum} 之间"))
    };
    let period_s = config["sample_period_us"]
        .as_f64()
        .ok_or("缺少电流采样周期")?
        * 1e-6;
    let pll = number(
        "pllBandwidthHz",
        0.001,
        0.25 / (std::f64::consts::TAU * period_s),
    )?;
    let flux_required = project["instances"]["algo-observer"]["parameters"]["sensorlessObserver"]
        .as_str()
        != Some("smo")
        || text(&project["instances"]["algo-calibration"]["parameters"]["nonlinearSource"])
            .ends_with(":flux.angle");
    let Some(flux) = config["current"]["flux_wb"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    else {
        if flux_required {
            return Err("磁链观测器需要电机磁链参数".into());
        }
        return Ok(false);
    };
    config["flux_observer"] = json!({
        "resistance_ohm":config["current"]["resistance_ohm"],
        "inductance_d_h":config["current"]["inductance_d_h"],
        "inductance_q_h":config["current"]["inductance_q_h"],
        "magnet_flux_wb":flux, "drift_cutoff_hz":1.0,
        "pll_bandwidth_hz":pll, "velocity_filter_hz":0.0,
        "signal_floor_wb":0.001f64.min(flux * 0.25), "valid_time_us":100000,
        "extraction":0
    });
    config["flux_observer_enabled"] = json!(
        child["enabled"] == true
            && project["instances"]["algo-observer"]["runtimeEnabled"] != false
    );
    Ok(true)
}
