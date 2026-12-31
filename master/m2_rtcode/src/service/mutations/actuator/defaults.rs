use serde_json::{Value, json};

pub(super) fn apply(
    config: &mut Value,
    has_tq: bool,
    act_rated_i: Option<f64>,
    pole_pairs: Option<f64>,
    reducer_ratio: Option<f64>,
    max_output_velocity: Option<f64>,
) {
    control(config, has_tq);
    observers(config);
    compensation(config, has_tq, act_rated_i);
    filters(config, has_tq);
    calibration(
        config,
        has_tq,
        act_rated_i,
        pole_pairs,
        reducer_ratio,
        max_output_velocity,
    );
}

fn control(config: &mut Value, has_tq: bool) {
    let auto_duty_min = crate::generator::stm32_board::minimum_duty(config, 0.0);
    let cur_mod = &mut config["instances"]["algo-modulation"]["parameters"];
    if matches!(cur_mod["method"].as_str(), None | Some("" | "unselected")) {
        cur_mod["method"] = json!("svpwm");
    }
    if cur_mod["dutyMin"].is_null() {
        cur_mod["dutyMin"] = json!(auto_duty_min);
    }
    if cur_mod["dutyMax"].is_null() {
        cur_mod["dutyMax"] = json!(0.99);
    }

    let cur_loop = &mut config["instances"]["algo-current"]["parameters"];
    if cur_loop["bandwidthHz"].is_null() {
        cur_loop["bandwidthHz"] = json!(1000.0);
    }
    if matches!(
        cur_loop["angleSource"].as_str(),
        None | Some("" | "unselected" | "forced")
    ) {
        cur_loop["angleSource"] = json!("encoder");
    }

    let st_p = &mut config["instances"]["app-state"]["parameters"];
    if matches!(
        st_p["stateMachine"].as_str(),
        None | Some("" | "unselected")
    ) {
        st_p["stateMachine"] = json!("cia402");
        st_p["cia402Modes"] = json!(["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc", "hm"]);
        st_p["profileVelocityRadS"] = json!(0.3);
        st_p["profileAccelerationRadS2"] = json!(0.5);
        st_p["profileDecelerationRadS2"] = json!(1.0);
        st_p["profileTorqueSlopeNmS"] = json!(0.5);
        st_p["profilePositionWindowRad"] = json!(0.02);
        st_p["profileVelocityWindowRadS"] = json!(0.03);
        st_p["profileTorqueWindowNm"] = json!(0.03);
        st_p["profileTargetTimeMs"] = json!(100);
        st_p["homeOffsetRad"] = json!(0.0);
        st_p["homingMethod"] = json!("37");
    } else if matches!(
        st_p["homingMethod"].as_str(),
        None | Some("" | "unselected")
    ) {
        st_p["homeOffsetRad"] = json!(0.0);
        st_p["homingMethod"] = json!("37");
    }

    if let Some(tasks) = config
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        for task in tasks.iter_mut() {
            let tid = task["id"].as_str().unwrap_or("");
            if tid == "current" {
                continue;
            }
            if task["frequencyHz"].as_f64().filter(|v| *v >= 1.0).is_none() {
                task["frequencyHz"] = json!(1000);
            }
        }
    }

    let has_output_encoder = config["instances"]["hw-drivers"]["enabled"] == true
        && config["instances"]["hw-drivers"]["runtimeEnabled"] != false
        && config["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"] == "present";
    let ctrl = &mut config["instances"]["algo-control"]["parameters"];
    if !has_output_encoder || ctrl["positionFullClosedLoop"].is_null() {
        ctrl["positionFullClosedLoop"] = json!(false);
    }
    if !has_tq && let Some(obj) = ctrl.as_object_mut() {
        obj.remove("torqueClosedLoop");
        obj.remove("torqueLimitNm");
        obj.remove("torqueDobGain");
        obj.remove("torqueDobCutoffHz");
        obj.remove("torqueDobSlewNmS");
        obj.remove("torqueDobLimitNm");
    }
    if ctrl["velocityKp"].is_null() {
        ctrl["velocityKp"] = json!(5.0);
    }
    if ctrl["velocityKi"].is_null() {
        ctrl["velocityKi"] = json!(10.0);
    }
    if ctrl["positionKp"].is_null() {
        ctrl["positionKp"] = json!(5.0);
    }
    if ctrl["pdKp"].is_null() {
        ctrl["pdKp"] = json!(2.0);
    }
    if ctrl["pdKd"].is_null() {
        ctrl["pdKd"] = json!(0.2);
    }
    if !matches!(
        ctrl["velocityFeedbackMethod"].as_str(),
        Some("pll" | "difference")
    ) {
        ctrl["velocityFeedbackMethod"] = json!("pll");
    }
    if ctrl["velocityFeedbackMethod"] == "pll"
        && ctrl["velocityFeedbackBandwidthHz"]
            .as_f64()
            .filter(|v| *v > 0.0)
            .is_none()
    {
        ctrl["velocityFeedbackBandwidthHz"] = json!(50);
    }
    if ctrl["velocityFeedbackMethod"] == "difference"
        && ctrl["velocityFeedbackFilterHz"]
            .as_f64()
            .filter(|v| *v > 0.0)
            .is_none()
    {
        ctrl["velocityFeedbackFilterHz"] = json!(500);
    }
    if has_tq {
        ctrl["controlLoops"] = json!(["torque", "velocity", "position", "pd"]);
        if ctrl["torqueClosedLoop"].is_null() {
            ctrl["torqueClosedLoop"] = json!(false);
        }
        if ctrl["torqueKt"].is_null() {
            ctrl["torqueKt"] = json!(1.0);
        }
        if ctrl["torqueKs"].is_null() {
            ctrl["torqueKs"] = json!(0.0);
        }
        if ctrl["torqueKv"].is_null() {
            ctrl["torqueKv"] = json!(30.0);
        }
        if ctrl["torqueDobGain"].is_null() {
            ctrl["torqueDobGain"] = json!(1.0);
        }
        if ctrl["torqueDobCutoffHz"].is_null() {
            ctrl["torqueDobCutoffHz"] = json!(10.0);
        }
        if ctrl["torqueDobLimitNm"].is_null() {
            ctrl["torqueDobLimitNm"] = json!(30.0);
        }
    } else {
        ctrl["controlLoops"] = json!(["velocity", "position", "pd"]);
    }
}

fn observers(config: &mut Value) {
    config["instances"]["algo-observer"]["enabled"] = json!(true);
    config["instances"]["algo-observer"]["runtimeEnabled"] = json!(true);
    let mut obs_children = config["instances"]["algo-observer"]["parameters"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    obs_children.retain(|c| c["type"].as_str() != Some("torque_dob"));
    if !obs_children
        .iter()
        .any(|c| c["type"].as_str() == Some("flux"))
    {
        obs_children.push(json!({
            "id": "flux",
            "type": "flux",
            "name": "磁链观测器",
            "compiled": true,
            "enabled": true,
            "routing": {},
            "parameters": { "pllBandwidthHz": 50 }
        }));
    }
    if !obs_children
        .iter()
        .any(|c| c["type"].as_str() == Some("smo"))
    {
        obs_children.push(json!({
            "id": "smo",
            "type": "smo",
            "name": "滑模观测器",
            "compiled": true,
            "enabled": true,
            "routing": {},
            "parameters": { "gain": 5, "pllBandwidthHz": 50 }
        }));
    }
    config["instances"]["algo-observer"]["parameters"]["children"] = Value::Array(obs_children);
}

fn compensation(config: &mut Value, has_tq: bool, act_rated_i: Option<f64>) {
    config["instances"]["algo-compensator"]["enabled"] = json!(true);
    config["instances"]["algo-compensator"]["runtimeEnabled"] = json!(true);
    let mut comp_children = config["instances"]["algo-compensator"]["parameters"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !has_tq {
        comp_children.retain(|c| {
            !matches!(
                c["type"].as_str(),
                Some("harmonic_reducer_torque_harmonic" | "torque_thermal_gradient")
            )
        });
    } else if !comp_children
        .iter()
        .any(|c| c["type"].as_str() == Some("harmonic_reducer_torque_harmonic"))
    {
        comp_children.push(json!({
            "id": "harmonic_reducer_torque_harmonic",
            "type": "harmonic_reducer_torque_harmonic",
            "name": "谐波减速机力矩倍频补偿",
            "compiled": true,
            "enabled": true,
            "routing": {},
            "parameters": { "gain": 1, "limitNm": 2.0 }
        }));
    }
    let safe_lim_a = (act_rated_i.unwrap_or(2.4) * 0.8).clamp(0.5, 5.0);
    let safe_lim_a = (safe_lim_a * 100.0).round() / 100.0;
    if !comp_children
        .iter()
        .any(|c| c["type"].as_str() == Some("friction"))
    {
        comp_children.push(json!({
            "id": "friction",
            "type": "friction",
            "name": "摩擦与齿槽补偿",
            "compiled": true,
            "enabled": true,
            "routing": { "source": "feedback.velocity" },
            "parameters": {
                "gain": 0.85,
                "limitA": safe_lim_a,
                "coggingGain": 1,
                "coggingLimitA": safe_lim_a
            }
        }));
    }
    if !comp_children
        .iter()
        .any(|c| c["type"].as_str() == Some("angle_delay"))
    {
        comp_children.push(json!({
            "id": "angle-delay",
            "type": "angle_delay",
            "name": "电角度延迟补偿",
            "compiled": true,
            "enabled": true,
            "routing": { "source": "feedback.angle" },
            "parameters": { "delayCycles": 1.5 }
        }));
    }
    config["instances"]["algo-compensator"]["parameters"]["children"] = Value::Array(comp_children);
}

fn filters(config: &mut Value, has_tq: bool) {
    let mut filt_children = config["instances"]["algo-filter"]["parameters"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !has_tq {
        filt_children.retain(|c| {
            let ty = c["type"].as_str().unwrap_or("");
            !ty.starts_with("load_torque_")
                && ty != "harmonic_reducer_load_torque_motor_velocity_notch"
        });
    } else {
        if !filt_children
            .iter()
            .any(|c| c["type"].as_str() == Some("load_torque_low_pass"))
        {
            filt_children.push(json!({
                "id": "load_torque_low_pass",
                "type": "load_torque_low_pass",
                "name": "负载力矩低通",
                "compiled": true,
                "enabled": true,
                "routing": {},
                "parameters": { "cutoffHz": 20 }
            }));
        }
        if !filt_children.iter().any(|c| {
            c["type"].as_str() == Some("harmonic_reducer_load_torque_motor_velocity_notch")
        }) {
            filt_children.push(json!({
                "id": "harmonic_reducer_load_torque_motor_velocity_notch",
                "type": "harmonic_reducer_load_torque_motor_velocity_notch",
                "name": "谐波减速机力矩倍频动态陷波器",
                "compiled": true,
                "enabled": true,
                "routing": {},
                "parameters": {
                    "multiplier1": 2,
                    "multiplier2": 4,
                    "multiplier3": null,
                    "multiplier4": null,
                    "multiplier5": null,
                    "multiplier6": null,
                    "multiplier7": null,
                    "multiplier8": null,
                    "q": 5
                }
            }));
        }
    }
    let has_filt = !filt_children.is_empty();
    config["instances"]["algo-filter"]["parameters"]["children"] = Value::Array(filt_children);
    config["instances"]["algo-filter"]["enabled"] = json!(has_filt);
    config["instances"]["algo-filter"]["runtimeEnabled"] = json!(has_filt);
}

fn calibration(
    config: &mut Value,
    has_tq: bool,
    act_rated_i: Option<f64>,
    pole_pairs: Option<f64>,
    reducer_ratio: Option<f64>,
    max_output_velocity: Option<f64>,
) {
    let mut procs = vec![
        json!("motor_encoder_nonlinear"),
        json!("electrical_zero"),
        json!("friction"),
    ];
    if has_tq {
        procs.push(json!("harmonic_reducer_torque_ripple"));
    }
    let round_current = |v: f64| {
        if v < 1.0 {
            (v * 10.0).round() / 10.0
        } else {
            (v * 2.0).round() / 2.0
        }
    };
    let rated_i = act_rated_i.unwrap_or(2.4).max(0.8);
    let cal_i = round_current((rated_i * 0.45).clamp(0.6, 2.0)).min(rated_i);
    let fric_i = round_current((rated_i * 0.65).clamp(0.8, 2.5)).min(rated_i);
    let ez_bounds = match (
        pole_pairs.filter(|v| v.is_finite() && *v > 0.0),
        reducer_ratio.filter(|v| v.is_finite() && *v > 0.0),
    ) {
        (Some(pp), Some(ratio)) => {
            let scale = 3.0 * std::f64::consts::PI / (pp * ratio);
            let max_v = max_output_velocity.unwrap_or(f64::INFINITY);
            let lo = scale / 29.99;
            let hi = (scale / 0.0101).min(max_v).max(lo);
            let clean = ((scale * 100.0).round() / 100.0).max(0.01).clamp(lo, hi);
            Some((clean, scale, max_v))
        }
        _ => None,
    };
    config["instances"]["algo-calibration"]["enabled"] = json!(true);
    config["instances"]["algo-calibration"]["runtimeEnabled"] = json!(true);
    let cal_p = &mut config["instances"]["algo-calibration"]["parameters"];
    cal_p["procedures"] = Value::Array(procs);
    cal_p["nonlinearSource"] = json!("observer:flux:flux.angle");
    if cal_p["electricalZeroCurrentA"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v <= rated_i)
        .is_none()
    {
        cal_p["electricalZeroCurrentA"] = json!(cal_i);
    }
    if let Some((v, scale, max_v)) = ez_bounds
        && cal_p["electricalZeroVelocityRadS"]
            .as_f64()
            .filter(|cur| {
                cur.is_finite()
                    && *cur > 0.0
                    && *cur <= max_v
                    && (0.01..=30.0).contains(&(scale / *cur))
            })
            .is_none()
    {
        cal_p["electricalZeroVelocityRadS"] = json!(v);
    }
    if cal_p["nonlinearCurrentA"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v <= rated_i)
        .is_none()
    {
        cal_p["nonlinearCurrentA"] = json!(cal_i);
    }
    if cal_p["nonlinearVelocityRadS"]
        .as_f64()
        .filter(|v| *v > 0.0)
        .is_none()
    {
        cal_p["nonlinearVelocityRadS"] = json!(0.3);
    }
    let fric_v = max_output_velocity
        .filter(|v| v.is_finite() && *v > 0.0)
        .map_or(5.0, |v| (v.min(5.0) * 100.0).floor() / 100.0)
        .max(0.02);
    if cal_p["frictionVelocityRadS"]
        .as_f64()
        .filter(|v| *v > 0.0 && max_output_velocity.is_none_or(|m| *v <= m))
        .is_none()
    {
        cal_p["frictionVelocityRadS"] = json!(fric_v);
    }
    if !matches!(
        cal_p["frictionModel"].as_str(),
        Some("coulomb_viscous" | "stribeck" | "lugre")
    ) {
        cal_p["frictionModel"] = json!("lugre");
    }
    if cal_p["frictionHeatRate"]
        .as_f64()
        .filter(|v| (0.04..=0.45).contains(v))
        .is_none()
    {
        cal_p["frictionHeatRate"] = json!(0.2);
    }
    if cal_p["frictionHeatLimitA"]
        .as_f64()
        .filter(|v| *v >= 0.0)
        .is_none()
    {
        cal_p["frictionHeatLimitA"] = json!(0.0);
    }
    if has_tq {
        if cal_p["harmonicReducerTorqueRippleCurrentA"]
            .as_f64()
            .filter(|v| *v > 0.0 && *v <= rated_i)
            .is_none()
        {
            cal_p["harmonicReducerTorqueRippleCurrentA"] = json!(fric_i);
        }
        if cal_p["harmonicReducerTorqueRippleVelocityRadS"]
            .as_f64()
            .filter(|v| *v > 0.0)
            .is_none()
        {
            cal_p["harmonicReducerTorqueRippleVelocityRadS"] = json!(0.1);
        }
        if cal_p["torqueZeroCurrentA"]
            .as_f64()
            .filter(|v| *v > 0.0 && *v <= rated_i)
            .is_none()
        {
            cal_p["torqueZeroCurrentA"] = json!(fric_i);
        }
        if cal_p["torqueZeroVelocityRadS"]
            .as_f64()
            .filter(|v| *v > 0.0)
            .is_none()
        {
            cal_p["torqueZeroVelocityRadS"] = json!(0.1);
        }
        if cal_p["torqueZeroTravelRad"]
            .as_f64()
            .filter(|v| *v >= 0.025)
            .is_none()
        {
            cal_p["torqueZeroTravelRad"] = json!(0.1);
        }
    }
}
