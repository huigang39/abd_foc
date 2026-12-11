use crate::generator::{array, issue, text};
use serde_json::{Value, json};

fn child<'a>(project: &'a Value, module: &str, kind: &str) -> Option<&'a Value> {
    let instance = &project["instances"][module];
    if instance["enabled"] != true || instance["runtimeEnabled"] != true {
        return None;
    }
    array(&instance["parameters"]["children"])
        .iter()
        .find(|c| c["type"] == kind && c["compiled"] == true && c["enabled"] == true)
        .map(|c| &c["parameters"])
}

pub fn configure_ripple(project: &Value, config: &mut Value) -> Result<(), String> {
    let calibration = &project["instances"]["app-calibration"];
    let params = &calibration["parameters"];
    let enabled = calibration["enabled"] == true && calibration["runtimeEnabled"] == true &&
        array(&params["procedures"]).contains(&json!("torque_ripple")) &&
        array(&params["enabledProcedures"]).contains(&json!("torque_ripple"));
    let compensators = &project["instances"]["algo-compensator"];
    let configured = compensators["enabled"] == true &&
        array(&compensators["parameters"]["children"]).iter()
            .any(|child| child["compiled"] == true && child["type"] == "torque_harmonic");
    config["harmonic_configured"] = json!(configured);
    config["torque_ripple_identification_enabled"] = json!(enabled);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_speed = crate::model::max_output_speed_rad_s(project)?;
    let current = params["rippleCurrentA"].as_f64().unwrap_or(2.0f64.min(limit));
    let speed = params["rippleSpeedRadS"].as_f64().unwrap_or(std::f64::consts::PI / 36.0);
    if enabled && (!configured || config["torque"]["sensor_enabled"] != true ||
        !abd_core::actuator::torque_calibrated(project) || config["angle_source"] != 1) {
        return Err("负载力矩倍频需要倍频补偿器, 力矩传感器, 力矩标定表和电机编码器".into());
    }
    if enabled && (!current.is_finite() || current <= 0. || current > limit ||
        !speed.is_finite() || speed < 0.01 || speed > max_speed ||
        config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 1000 ||
        config["torque"]["sensor_period_us"].as_u64().unwrap_or(u64::MAX) > 1000) {
        return Err("负载力矩倍频需至少 1 kHz 校准与传感器采样, 电流和速度须在执行器范围内".into());
    }
    config["torque_ripple_identification"] = json!({
        "current_a":current, "speed_rad_s":speed, "acceleration_rad_s2":0.2,
        "ratio":config["ratio"], "residual_nm":0.3,
        "speed_kp":config["torque"]["zero"]["speed_kp"],
        "speed_ki":config["torque"]["zero"]["speed_ki"],
        "settle_us":1500000, "timeout_us":1800000000
    });
    Ok(())
}

pub fn configure_friction(project: &Value, config: &mut Value) -> Result<(), String> {
    let calibration = &project["instances"]["app-calibration"];
    let params = &calibration["parameters"];
    let enabled = calibration["enabled"] == true && calibration["runtimeEnabled"] == true &&
        array(&params["procedures"]).contains(&json!("friction")) &&
        array(&params["enabledProcedures"]).contains(&json!("friction"));
    let compensators = &project["instances"]["algo-compensator"];
    let configured = compensators["enabled"] == true &&
        array(&compensators["parameters"]["children"]).iter()
            .any(|child| child["compiled"] == true && child["type"] == "friction");
    config["friction_configured"] = json!(configured);
    config["friction_identification_enabled"] = json!(enabled);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_speed = crate::model::max_output_speed_rad_s(project)?;
    let current = params["frictionCurrentA"].as_f64().unwrap_or(2.0f64.min(limit));
    let speed = params["frictionSpeedRadS"].as_f64().unwrap_or(0.5f64.min(max_speed));
    if enabled && (!configured || config["angle_source"] != 1) {
        return Err("摩擦辨识需要摩擦补偿器和电机编码器".into());
    }
    if enabled && (!current.is_finite() || current <= 0. || current > limit ||
        !speed.is_finite() || speed < 0.02 || speed > max_speed ||
        config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 20000) {
        return Err("摩擦辨识电流, 速度或校准任务频率超出执行范围".into());
    }
    let actuator = abd_core::actuator::selected(project);
    let kt_scale = if abd_core::actuator::torque_calibrated(project) {
        abd_core::actuator::output_torque_per_amp(actuator)
            .filter(|v| v.is_finite() && *v > 0.05)
            .unwrap_or(3.0)
    } else {
        1.0
    };
    let raw_kp = config["torque"]["zero"]["speed_kp"].as_f64().unwrap_or(3.0);
    let raw_ki = config["torque"]["zero"]["speed_ki"].as_f64().unwrap_or(1.2);
    config["friction_identification"] = json!({
        "current_a":current, "speed_rad_s":speed, "acceleration_rad_s2":0.5,
        "travel_limit_rad":std::f64::consts::TAU * 2.,
        "speed_kp":(raw_kp / kt_scale).clamp(0.05, 200.0),
        "speed_ki":(raw_ki / kt_scale).clamp(0.0, 200.0),
        "residual_a":0.15, "settle_us":1500000, "sample_us":2000000, "timeout_us":600000000
    });
    Ok(())
}

fn number(
    value: &Value,
    default: f64,
    min: f64,
    max: f64,
    path: &str,
    issues: &mut Vec<Value>,
) -> f64 {
    let n = if value.is_null() {
        Some(default)
    } else {
        value.as_f64()
    };
    match n.filter(|n| n.is_finite() && *n >= min && *n <= max && (*n as f32).is_finite()) {
        Some(n) => n,
        None => {
            issues.push(issue(
                "torque-control",
                &format!("参数必须在 {min}~{max} 范围内"),
                path,
            ));
            default
        }
    }
}

pub fn configuration(project: &Value, issues: &mut Vec<Value>) -> Value {
    let sensors = &project["instances"]["hw-drivers"]["parameters"];
    let motion = &project["instances"]["app-control"];
    let p = &motion["parameters"];
    let sensor = project["instances"]["hw-drivers"]["enabled"] == true
        && project["instances"]["hw-drivers"]["runtimeEnabled"] == true
        && sensors["torqueCapability"] == "present";
    let controller = motion["enabled"] == true
        && motion["runtimeEnabled"] == true
        && array(&p["controlLoops"]).iter().any(|l| l == "torque");
    let calibrated = abd_core::actuator::torque_calibrated(project);
    let mut read = |key: &str, default, min, max| {
        number(
            &p[key],
            default,
            min,
            max,
            &format!("app-control.{key}"),
            issues,
        )
    };
    let control = json!({"enabled":controller,
        "kt":if controller { read("torqueKt",0.5,0.,1000.) } else {0.},
        "ks":if controller { read("torqueKs",0.001,0.,100.) } else {0.},
        "kv":if controller { read("torqueKv",0.,0.,1000.) } else {0.},
        "slew_nm_s":if controller { read("torqueSlewNmS",0.,0.,1e9) } else {0.},
        "reference_cutoff_hz":if controller { read("torqueReferenceCutoffHz",0.,0.,200.) } else {0.},
        "measurement_cutoff_hz":if controller { read("torqueMeasurementCutoffHz",200.,0.,450.) } else {0.},
        "rate_cutoff_hz":if controller { read("torqueRateCutoffHz",100.,0.,450.) } else {0.},
        "limit_nm":if controller { read("torqueLimitNm",0.,0.,1e6) } else {0.}});
    if controller && (!sensor || !calibrated) {
        issues.push(issue("torque-control", "力矩环需要力矩传感器和已启用的执行器力矩标定表", "app-control.controlLoops"));
    }
    if controller
        && ["torqueKp", "torqueKi", "torqueKd"]
            .iter()
            .any(|k| p[*k].as_f64().is_some_and(|v| v != 0.))
    {
        issues.push(issue(
            "torque-control",
            "旧力矩 PID 参数不能自动换算为 Kt, Ks, Kv. 请清除旧参数并重新设置",
            "app-control.controlLoops",
        ));
    }
    if control["kv"].as_f64().unwrap_or(0.) > 0. && sensors["outputEncoderCapability"] != "present"
    {
        issues.push(issue(
            "torque-control",
            "Kv 相对速度阻尼需要电机与输出轴两路编码器",
            "app-control.torqueKv",
        ));
    }
    let sample_hz = 1e6 / f64::from(abd_core::torque_sensor::SAMPLE_PERIOD_US);
    let control_hz = abd_core::schedule::background_frequency_hz(project, "control").unwrap_or(1000.);
    let effective_hz = sample_hz.min(control_hz);
    let gain = if sensor {
        number(
            &sensors["torqueSensorGain"],
            1.,
            -1000.,
            1000.,
            "hw-drivers.torqueSensorGain",
            issues,
        )
    } else {
        1.
    };
    if sensor && gain.abs() < 0.000001 {
        issues.push(issue(
            "torque-control",
            "力矩传感器增益不能为零, 正负号决定方向",
            "hw-drivers.torqueSensorGain",
        ));
    }
    let zero_nm = 0.;
    let filter = child(project, "algo-filter", "load_torque_low_pass");
    let tracking = child(project, "algo-filter", "load_torque_motor_speed_notch");
    let cutoff = filter.map_or(0., |f| {
        number(
            &f["cutoffHz"],
            0.,
            0.001,
            0.45 * effective_hz,
            "algo-filter.load_torque_low_pass.cutoffHz",
            issues,
        )
    });
    let velocity_cutoff = if !p["torqueVelocityCutoffHz"].is_null() {
        number(&p["torqueVelocityCutoffHz"], 100., 1., 200.,
               "app-control.torqueVelocityCutoffHz", issues)
    } else {
        filter.map_or(100., |f| {
            number(&f["velocityCutoffHz"], 100., 1., 200.,
                   "algo-filter.load_torque_low_pass.velocityCutoffHz", issues)
        })
    };
    let output_velocity_cutoff = if !p["torqueOutputVelocityCutoffHz"].is_null() {
        number(&p["torqueOutputVelocityCutoffHz"], 0., 0., 200.,
               "app-control.torqueOutputVelocityCutoffHz", issues)
    } else {
        filter.map_or(0., |f| {
            number(&f["outputVelocityCutoffHz"], 0., 0., 200.,
                   "algo-filter.load_torque_low_pass.outputVelocityCutoffHz", issues)
        })
    };
    let tracking_q = tracking.map_or(1., |f| {
        number(
            &f["q"],
            1.,
            0.1,
            1000.,
            "algo-filter.load_torque_motor_speed_notch.q",
            issues,
        )
    });
    let orders: Vec<_> = (1..=8)
        .map(|i| {
            tracking.map_or(0., |f| {
                number(
                    &f[format!("multiplier{i}")],
                    0.,
                    0.,
                    1000.,
                    "algo-filter.load_torque_motor_speed_notch",
                    issues,
                )
            })
        })
        .collect();
    let harmonic = child(project, "algo-compensator", "torque_harmonic");
    if array(&project["instances"]["algo-compensator"]["parameters"]["children"]).iter().any(|c|
        c["type"] == "torque_harmonic" && c["compiled"] == true &&
        ["cos6", "sin6", "cos10", "sin10"].iter().any(|key|
            c["parameters"][*key].as_f64().is_some_and(|value| value != 0.))) {
        issues.push(issue("torque-control", "旧的 6, 10 阶倍频系数不能用于新模型, 请重新进行负载力矩倍频辨识",
            "algo-compensator.torque_harmonic"));
    }
    if !sensor && (filter.is_some() || tracking.is_some() || harmonic.is_some()) {
        issues.push(issue(
            "torque-control",
            "力矩滤波和倍频补偿需要已配置的力矩传感器",
            "hw-drivers.torqueCapability",
        ));
    }
    let mut read_child = |child: Option<&Value>, key: &str, default, min, max, path| {
        child.map_or(default, |c| {
            number(&c[key], default, min, max, path, issues)
        })
    };
    let harmonic_gain = read_child(
        harmonic,
        "gain",
        0.,
        0.,
        100.,
        "algo-compensator.torque_harmonic.gain",
    );
    let harmonic_limit = read_child(
        harmonic,
        "limitNm",
        1.,
        0.000001,
        1e6,
        "algo-compensator.torque_harmonic.limitNm",
    );
    let harmonic_delay = read_child(
        harmonic,
        "delayUs",
        0.,
        0.,
        1e6,
        "algo-compensator.torque_harmonic.delayUs",
    );
    let cosine: Vec<_> = [1, 2, 4, 8].into_iter()
        .map(|i| {
            read_child(
                harmonic,
                &format!("cos{i}"),
                0.,
                -1e6,
                1e6,
                "algo-compensator.torque_harmonic",
            )
        })
        .collect();
    let sine: Vec<_> = [1, 2, 4, 8].into_iter()
        .map(|i| {
            read_child(
                harmonic,
                &format!("sin{i}"),
                0.,
                -1e6,
                1e6,
                "algo-compensator.torque_harmonic",
            )
        })
        .collect();
    let friction = child(project, "algo-compensator", "friction");
    let friction_limit_key = friction
        .and_then(|c| if !c["limitA"].is_null() { Some("limitA") } else if !c["limitNm"].is_null() { Some("limitNm") } else { None })
        .unwrap_or("limitA");
    let friction_slew_key = friction
        .and_then(|c| if !c["slewAS"].is_null() { Some("slewAS") } else if !c["slewNmS"].is_null() { Some("slewNmS") } else { None })
        .unwrap_or("slewAS");
    let friction_config = json!({"gain":read_child(friction,"gain",0.,0.,100.,"algo-compensator.friction.gain"),
        "coulomb_a":read_child(friction,"coulombA",0.,0.,1e6,"algo-compensator.friction.coulombA"),
        "viscous_a_s":read_child(friction,"viscous",0.,0.,1e6,"algo-compensator.friction.viscous"),
        "transition_rad_s":read_child(friction,"transitionRadS",0.1,0.000001,1e6,"algo-compensator.friction.transitionRadS"),
        "limit_a":read_child(friction,friction_limit_key,1.,0.000001,1e6,"algo-compensator.friction.limitA"),
        "slew_a_s":read_child(friction,friction_slew_key,10.,0.000001,1e9,"algo-compensator.friction.slewAS"),
        "static_positive_a":read_child(friction,"staticPositiveA",0.,0.,1e6,"algo-compensator.friction.staticPositiveA"),
        "static_negative_a":read_child(friction,"staticNegativeA",0.,0.,1e6,"algo-compensator.friction.staticNegativeA"),
        "stribeck_rad_s":read_child(friction,"stribeckRadS",0.,0.,1e6,"algo-compensator.friction.stribeckRadS")});
    let dob = child(project, "algo-observer", "torque_dob");
    let dob_gain = read_child(dob, "gain", 0., 0., 1., "algo-observer.torque_dob.gain");
    let dob_hz = read_child(
        dob,
        "cutoffHz",
        5.,
        0.001,
        0.099 * effective_hz,
        "algo-observer.torque_dob.cutoffHz",
    );
    let dob_limit = read_child(
        dob,
        "limitNm",
        1.,
        0.000001,
        1e6,
        "algo-observer.torque_dob.limitNm",
    );
    let dob_slew = read_child(dob, "slewNmS", 0., 0., 1000., "algo-observer.torque_dob.slewNmS");
    let inertia = if dob.is_some() {
        number(
            &abd_core::actuator::selected(project)["motor"]["inertiaKgM2"],
            0.,
            0.0000000001,
            1e6,
            "actuator.motor.inertiaKgM2",
            issues,
        )
    } else {
        0.
    };
    let ratio = abd_core::actuator::selected(project)["reducer"]["ratio"]
        .as_f64()
        .unwrap_or(1.);
    if dob.is_some() && !controller {
        issues.push(issue(
            "torque-control",
            "负载力矩扰动观测器需要添加力矩环",
            "algo-observer.torque_dob",
        ));
    }
    let coulomb = friction_config["coulomb_a"].as_f64().unwrap_or(0.);
    let positive_static = friction_config["static_positive_a"].as_f64().unwrap_or(0.);
    let negative_static = friction_config["static_negative_a"].as_f64().unwrap_or(0.);
    let stribeck = friction_config["stribeck_rad_s"].as_f64().unwrap_or(0.);
    if (positive_static != 0. || negative_static != 0. || stribeck != 0.) &&
        (positive_static < coulomb || negative_static < coulomb || stribeck <= 0.) {
        issues.push(issue(
            "torque-control",
            "静摩擦参数不完整或小于库仑摩擦, 请重新进行摩擦辨识",
            "algo-compensator.friction",
        ));
    }
    let storage = &project["instances"]["app-params"]["parameters"];
    let zero = sensor
        && array(&storage["zeroing"])
            .iter()
            .any(|v| v == "torque_zero");
    let samples = number(
        &storage["zeroSamples"],
        100.,
        1.,
        65536.,
        "app-params.zeroSamples",
        issues,
    );
    if samples.fract() != 0. {
        issues.push(issue(
            "torque-control",
            "标零采样数必须是整数",
            "app-params.zeroSamples",
        ));
    }
    let reaction_sensor = matches!(text(&sensors["torqueSensorModel"])
        .trim_start_matches("MC_TOR_SENSOR_"), "KW" | "LD" | "SMH");
    let sample_s = (samples / effective_hz.max(1.)).max(2.);
    let movement_budget_s = if reaction_sensor { 480. } else { 240. };
    let minimum_timeout_s = if reaction_sensor { 600. } else { 300. };
    let timeout_s = (6. * (5. + sample_s) + movement_budget_s).max(minimum_timeout_s);
    if zero && (control_hz < 50. || timeout_s > 2000.) {
        issues.push(issue("torque-control", "标零采样数或调度频率超出正反转标零的执行范围",
                          "app-params.zeroSamples"));
    }
    let zero_kp = p["speedKp"].as_f64().filter(|v| v.is_finite() && *v > 0.).unwrap_or(3.);
    let zero_ki = p["speedKi"].as_f64().filter(|v| v.is_finite() && *v >= 0.).unwrap_or(1.2);
    let zero_velocity = crate::model::max_output_speed_rad_s(project).unwrap_or(0.1).min(0.1);
    let vib_gain = number(&p["vibrationDampingGain"], 0., 0., 10., "app-control.vibrationDampingGain", issues);
    let vib_rate_gain = number(&p["vibrationDampingRateGain"], 0.003, 0., 0.05, "app-control.vibrationDampingRateGain", issues);
    let vib_vel_gain = number(&p["vibrationDampingVelocityGain"], 45., 0., 200., "app-control.vibrationDampingVelocityGain", issues);
    let vib_hp_hz = number(&p["vibrationDampingHighpassHz"], 1.0, 0.1, 20., "app-control.vibrationDampingHighpassHz", issues);
    let vib_lp_hz = number(&p["vibrationDampingLowpassHz"], 55., 5., 200., "app-control.vibrationDampingLowpassHz", issues);
    let vib_limit = number(&p["vibrationDampingLimitNm"], 8., 0., 30., "app-control.vibrationDampingLimitNm", issues);
    if vib_lp_hz <= vib_hp_hz {
        issues.push(issue("torque-control", "振动抑制低通截止频率必须大于高通截止频率", "app-control.vibrationDampingLowpassHz"));
    }
    let inertia_child = child(project, "algo-compensator", "torque_inertia");
    let (inertia_gain, inertia_j, inertia_k, inertia_cint, inertia_cext, inertia_delay, inertia_limit) =
        if let Some(node) = inertia_child {
            let ip = &node["parameters"];
            let enabled = node["enabled"] != false;
            let raw_gain = number(&ip["gain"], 0., -2., 2., "algo-compensator.torque_inertia.gain", issues);
            (
                if enabled { raw_gain } else { 0. },
                number(&ip["inertiaKgM2"], 0.114, 0., 50., "algo-compensator.torque_inertia.inertiaKgM2", issues),
                number(&ip["stiffnessNmRad"], 10200., 1., 1e6, "algo-compensator.torque_inertia.stiffnessNmRad", issues),
                number(&ip["internalDamping"], 1.5, 0., 5000., "algo-compensator.torque_inertia.internalDamping", issues),
                number(&ip["externalDamping"], 0., 0., 5000., "algo-compensator.torque_inertia.externalDamping", issues),
                number(&ip["delayMs"], 4.6, 0., 30., "algo-compensator.torque_inertia.delayMs", issues),
                number(&ip["limitNm"], 10., 0., 30., "algo-compensator.torque_inertia.limitNm", issues),
            )
        } else {
            (
                number(&p["torqueInertiaGain"], 0., -2., 2., "app-control.torqueInertiaGain", issues),
                number(&p["torqueInertiaKgM2"], 0.114, 0., 50., "app-control.torqueInertiaKgM2", issues),
                number(&p["torqueInertiaStiffnessNmRad"], 10200., 1., 1e6, "app-control.torqueInertiaStiffnessNmRad", issues),
                number(&p["torqueInertiaInternalDamping"], 1.5, 0., 5000., "app-control.torqueInertiaInternalDamping", issues),
                number(&p["torqueInertiaExternalDamping"], 0., 0., 5000., "app-control.torqueInertiaExternalDamping", issues),
                number(&p["torqueInertiaDelayMs"], 4.6, 0., 30., "app-control.torqueInertiaDelayMs", issues),
                number(&p["torqueInertiaLimitNm"], 10., 0., 30., "app-control.torqueInertiaLimitNm", issues),
            )
        };
    json!({"sensor_enabled":sensor,"zero_enabled":zero,
        "zero_output_encoder":sensors["outputEncoderCapability"] == "present",
        "sensor_gain":gain,"zero_nm":zero_nm,
        "velocity_cutoff_hz":velocity_cutoff,"output_velocity_cutoff_hz":output_velocity_cutoff,
        "sensor_period_us":(1e6/sample_hz).round().max(1.) as u32,
        "tracking_filter_configured":tracking.is_some(),
        "controller":control,"filter":{"cutoff_hz":cutoff,"tracking_q":tracking_q,"motor_orders":orders},
        "harmonic":{"gain":harmonic_gain,"limit_nm":harmonic_limit,"delay_us":harmonic_delay,"cosine_nm":cosine,"sine_nm":sine},
        "friction":friction_config,"dob":{"gain":dob_gain,"cutoff_hz":dob_hz,"limit_nm":dob_limit,"inertia_output_kg_m2":inertia*ratio*ratio,"slew_nm_s":dob_slew},
        "vibration_damping":{"gain":vib_gain,"rate_gain":vib_rate_gain,"velocity_gain":vib_vel_gain,"highpass_hz":vib_hp_hz,"lowpass_hz":vib_lp_hz,"limit_nm":vib_limit},
        "inertia":{"gain":inertia_gain,"inertia_kg_m2":inertia_j,"stiffness_nm_rad":inertia_k,"internal_damping_nm_s":inertia_cint,"external_damping_nm_s":inertia_cext,"delay_ms":inertia_delay,"limit_nm":inertia_limit},
        "zero":{"samples":samples as u32,"timeout_us":(timeout_s*1e6).min(2e9) as u32,
        "settle_us":5000000,"sample_us":(sample_s*1e6).min(1e9) as u32,
        "pairs":3,"warmup_cycles":if reaction_sensor {3} else {0},
        "max_speed_rad_s":0.1/ratio.max(1.),"max_std_nm":0.02,"max_drift_nm":0.02,
        "travel_rad":0.1,"travel_limit_rad":0.25,"velocity_rad_s":zero_velocity,"acceleration_rad_s2":0.5,
        "position_tolerance_rad":0.005,"sample_current_a":0.05,"speed_kp":zero_kp,"speed_ki":zero_ki,
        "pair_gap_nm":if reaction_sensor {1.2} else {0.1},"repeat_nm":if reaction_sensor {0.04} else {0.02},
        "direction_repeat_nm":if reaction_sensor {0.08} else {0.04}}})
}


