use super::{array, issue, text};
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
    let compensators = &project["instances"]["alg-compensator"];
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
        !rtcore::actuator::torque_calibrated(project) || config["angle_source"] != 1) {
        return Err("负载力矩倍频需要倍频补偿器、力矩传感器、力矩标定表和电机编码器。".into());
    }
    if enabled && (!current.is_finite() || current <= 0. || current > limit ||
        !speed.is_finite() || speed < 0.01 || speed > max_speed ||
        config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 1000 ||
        config["torque"]["sensor_period_us"].as_u64().unwrap_or(u64::MAX) > 1000) {
        return Err("负载力矩倍频需至少 1 kHz 校准与传感器采样，电流和速度须在执行器范围内。".into());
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
    let compensators = &project["instances"]["alg-compensator"];
    let configured = compensators["enabled"] == true &&
        array(&compensators["parameters"]["children"]).iter()
            .any(|child| child["compiled"] == true && child["type"] == "friction");
    config["friction_configured"] = json!(configured);
    config["friction_identification_enabled"] = json!(enabled);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_speed = crate::model::max_output_speed_rad_s(project)?;
    let current = params["frictionCurrentA"].as_f64().unwrap_or(2.0f64.min(limit));
    let speed = params["frictionSpeedRadS"].as_f64().unwrap_or(0.5f64.min(max_speed));
    if enabled && (!configured || config["torque"]["sensor_enabled"] != true ||
        !rtcore::actuator::torque_calibrated(project) || config["angle_source"] != 1) {
        return Err("摩擦辨识需要摩擦补偿器、力矩传感器、力矩标定表和电机编码器。".into());
    }
    if enabled && (!current.is_finite() || current <= 0. || current > limit ||
        !speed.is_finite() || speed < 0.02 || speed > max_speed ||
        config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 20000) {
        return Err("摩擦辨识电流、速度或校准任务频率超出执行范围。".into());
    }
    config["friction_identification"] = json!({
        "current_a":current, "speed_rad_s":speed, "acceleration_rad_s2":0.5,
        "travel_limit_rad":std::f64::consts::TAU * 2.,
        "speed_kp":config["torque"]["zero"]["speed_kp"],
        "speed_ki":config["torque"]["zero"]["speed_ki"],
        "residual_nm":0.3, "settle_us":1500000, "sample_us":2000000, "timeout_us":600000000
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
                &format!("参数必须在 {min}～{max} 范围内。"),
                path,
            ));
            default
        }
    }
}

pub fn configuration(project: &Value, issues: &mut Vec<Value>) -> Value {
    let sensors = &project["instances"]["bsp-drivers"]["parameters"];
    let motion = &project["instances"]["app-control"];
    let p = &motion["parameters"];
    let sensor = project["instances"]["bsp-drivers"]["enabled"] == true
        && project["instances"]["bsp-drivers"]["runtimeEnabled"] == true
        && sensors["torqueCapability"] == "present";
    let controller = motion["enabled"] == true
        && motion["runtimeEnabled"] == true
        && array(&p["controlLoops"]).iter().any(|l| l == "torque");
    let calibrated = rtcore::actuator::torque_calibrated(project);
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
        "limit_nm":if controller { read("torqueLimitNm",0.,0.,1e6) } else {0.}});
    if controller && (!sensor || !calibrated) {
        issues.push(issue("torque-control", "力矩环需要力矩传感器和已启用的执行器力矩标定表。", "app-control.controlLoops"));
    }
    if controller
        && ["torqueKp", "torqueKi", "torqueKd"]
            .iter()
            .any(|k| p[*k].as_f64().is_some_and(|v| v != 0.))
    {
        issues.push(issue(
            "torque-control",
            "旧力矩 PID 参数不能自动换算为 Kt、Ks、Kv。请清除旧参数并重新设置。",
            "app-control.controlLoops",
        ));
    }
    if control["kv"].as_f64().unwrap_or(0.) > 0. && sensors["outputEncoderCapability"] != "present"
    {
        issues.push(issue(
            "torque-control",
            "Kv 相对速度阻尼需要电机与输出轴两路编码器。",
            "app-control.torqueKv",
        ));
    }
    let sample_hz = 1e6 / f64::from(rtcore::torque_sensor::SAMPLE_PERIOD_US);
    let control_hz = rtcore::schedule::background_frequency_hz(project, "control").unwrap_or(1000.);
    let effective_hz = sample_hz.min(control_hz);
    let gain = if sensor {
        number(
            &sensors["torqueSensorGain"],
            1.,
            -1000.,
            1000.,
            "bsp-drivers.torqueSensorGain",
            issues,
        )
    } else {
        1.
    };
    if sensor && gain.abs() < 0.000001 {
        issues.push(issue(
            "torque-control",
            "力矩传感器增益不能为零，正负号决定方向。",
            "bsp-drivers.torqueSensorGain",
        ));
    }
    let zero_nm = 0.;
    let filter = child(project, "alg-filter", "load_torque_low_pass");
    let tracking = child(project, "alg-filter", "load_torque_motor_speed_notch");
    let cutoff = filter.map_or(0., |f| {
        number(
            &f["cutoffHz"],
            0.,
            0.001,
            0.45 * effective_hz,
            "alg-filter.load_torque_low_pass.cutoffHz",
            issues,
        )
    });
    let tracking_q = tracking.map_or(1., |f| {
        number(
            &f["q"],
            1.,
            0.1,
            1000.,
            "alg-filter.load_torque_motor_speed_notch.q",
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
                    "alg-filter.load_torque_motor_speed_notch",
                    issues,
                )
            })
        })
        .collect();
    let harmonic = child(project, "alg-compensator", "torque_harmonic");
    if array(&project["instances"]["alg-compensator"]["parameters"]["children"]).iter().any(|c|
        c["type"] == "torque_harmonic" && c["compiled"] == true &&
        ["cos6", "sin6", "cos10", "sin10"].iter().any(|key|
            c["parameters"][*key].as_f64().is_some_and(|value| value != 0.))) {
        issues.push(issue("torque-control", "旧的 6、10 阶倍频系数不能用于新模型，请重新进行负载力矩倍频辨识。",
            "alg-compensator.torque_harmonic"));
    }
    if !sensor && (filter.is_some() || tracking.is_some() || harmonic.is_some()) {
        issues.push(issue(
            "torque-control",
            "力矩滤波和倍频补偿需要已配置的力矩传感器。",
            "bsp-drivers.torqueCapability",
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
        "alg-compensator.torque_harmonic.gain",
    );
    let harmonic_limit = read_child(
        harmonic,
        "limitNm",
        1.,
        0.000001,
        1e6,
        "alg-compensator.torque_harmonic.limitNm",
    );
    let harmonic_delay = read_child(
        harmonic,
        "delayUs",
        0.,
        0.,
        1e6,
        "alg-compensator.torque_harmonic.delayUs",
    );
    let cosine: Vec<_> = [1, 2, 4, 8].into_iter()
        .map(|i| {
            read_child(
                harmonic,
                &format!("cos{i}"),
                0.,
                -1e6,
                1e6,
                "alg-compensator.torque_harmonic",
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
                "alg-compensator.torque_harmonic",
            )
        })
        .collect();
    let friction = child(project, "alg-compensator", "friction");
    let friction_config = json!({"gain":read_child(friction,"gain",0.,0.,100.,"alg-compensator.friction.gain"),
        "coulomb_nm":read_child(friction,"coulombNm",0.,0.,1e6,"alg-compensator.friction.coulombNm"),
        "viscous_nm_s":read_child(friction,"viscous",0.,0.,1e6,"alg-compensator.friction.viscous"),
        "transition_rad_s":read_child(friction,"transitionRadS",0.1,0.000001,1e6,"alg-compensator.friction.transitionRadS"),
        "limit_nm":read_child(friction,"limitNm",1.,0.000001,1e6,"alg-compensator.friction.limitNm"),
        "slew_nm_s":read_child(friction,"slewNmS",10.,0.000001,1e9,"alg-compensator.friction.slewNmS"),
        "static_positive_nm":read_child(friction,"staticPositiveNm",0.,0.,1e6,"alg-compensator.friction.staticPositiveNm"),
        "static_negative_nm":read_child(friction,"staticNegativeNm",0.,0.,1e6,"alg-compensator.friction.staticNegativeNm"),
        "stribeck_rad_s":read_child(friction,"stribeckRadS",0.,0.,1e6,"alg-compensator.friction.stribeckRadS")});
    let dob = child(project, "alg-observer", "torque_dob");
    let dob_gain = read_child(dob, "gain", 0., 0., 1., "alg-observer.torque_dob.gain");
    let dob_hz = read_child(
        dob,
        "cutoffHz",
        5.,
        0.001,
        0.099 * effective_hz,
        "alg-observer.torque_dob.cutoffHz",
    );
    let dob_limit = read_child(
        dob,
        "limitNm",
        1.,
        0.000001,
        1e6,
        "alg-observer.torque_dob.limitNm",
    );
    let inertia = if dob.is_some() {
        number(
            &rtcore::actuator::selected(project)["motor"]["inertiaKgM2"],
            0.,
            0.0000000001,
            1e6,
            "actuator.motor.inertiaKgM2",
            issues,
        )
    } else {
        0.
    };
    let ratio = rtcore::actuator::selected(project)["reducer"]["ratio"]
        .as_f64()
        .unwrap_or(1.);
    if dob.is_some() && !controller {
        issues.push(issue(
            "torque-control",
            "负载力矩扰动观测器需要添加力矩环。",
            "alg-observer.torque_dob",
        ));
    }
    if friction.is_some() && !calibrated {
        issues.push(issue(
            "torque-control",
            "摩擦补偿使用输出轴 N·m，需要先填写执行器力矩标定表。",
            "alg-compensator.friction",
        ));
    }
    let coulomb = friction_config["coulomb_nm"].as_f64().unwrap_or(0.);
    let positive_static = friction_config["static_positive_nm"].as_f64().unwrap_or(0.);
    let negative_static = friction_config["static_negative_nm"].as_f64().unwrap_or(0.);
    let stribeck = friction_config["stribeck_rad_s"].as_f64().unwrap_or(0.);
    if (positive_static != 0. || negative_static != 0. || stribeck != 0.) &&
        (positive_static < coulomb || negative_static < coulomb || stribeck <= 0.) {
        issues.push(issue(
            "torque-control",
            "静摩擦参数不完整或小于库仑摩擦，请重新进行摩擦辨识。",
            "alg-compensator.friction",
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
            "标零采样数必须是整数。",
            "app-params.zeroSamples",
        ));
    }
    let reaction_sensor = matches!(text(&sensors["torqueSensorModel"])
        .trim_start_matches("MC_TOR_SENSOR_"), "KW" | "LD" | "SMH");
    let sample_s = (samples / effective_hz.max(1.)).max(2.);
    let timeout_s = (6. * (5. + sample_s) + 240.).max(300.);
    if zero && (control_hz < 50. || timeout_s > 2000.) {
        issues.push(issue("torque-control", "标零采样数或调度频率超出正反转标零的执行范围。",
                          "app-params.zeroSamples"));
    }
    let zero_kp = p["speedKp"].as_f64().filter(|v| v.is_finite() && *v > 0.).unwrap_or(3.);
    let zero_ki = p["speedKi"].as_f64().filter(|v| v.is_finite() && *v >= 0.).unwrap_or(1.2);
    let zero_velocity = crate::model::max_output_speed_rad_s(project).unwrap_or(0.1).min(0.1);
    json!({"sensor_enabled":sensor,"zero_enabled":zero,
        "zero_output_encoder":sensors["outputEncoderCapability"] == "present",
        "sensor_gain":gain,"zero_nm":zero_nm,
        "velocity_cutoff_hz":100.,"sensor_period_us":(1e6/sample_hz).round().max(1.) as u32,
        "tracking_filter_configured":tracking.is_some(),
        "controller":control,"filter":{"cutoff_hz":cutoff,"tracking_q":tracking_q,"motor_orders":orders},
        "harmonic":{"gain":harmonic_gain,"limit_nm":harmonic_limit,"delay_us":harmonic_delay,"cosine_nm":cosine,"sine_nm":sine},
        "friction":friction_config,"dob":{"gain":dob_gain,"cutoff_hz":dob_hz,"limit_nm":dob_limit,"inertia_output_kg_m2":inertia*ratio*ratio},
        "zero":{"samples":samples as u32,"timeout_us":(timeout_s*1e6).min(2e9) as u32,
        "settle_us":5000000,"sample_us":(sample_s*1e6).min(1e9) as u32,
        "pairs":3,"warmup_cycles":if reaction_sensor {3} else {0},
        "max_speed_rad_s":0.1/ratio.max(1.),"max_std_nm":0.02,"max_drift_nm":0.02,
        "travel_rad":0.1,"travel_limit_rad":0.25,"velocity_rad_s":zero_velocity,"acceleration_rad_s2":0.5,
        "position_tolerance_rad":0.005,"sample_current_a":0.05,"speed_kp":zero_kp,"speed_ki":zero_ki,
        "pair_gap_nm":if reaction_sensor {1.2} else {0.1},"repeat_nm":if reaction_sensor {0.04} else {0.02},
        "direction_repeat_nm":if reaction_sensor {0.08} else {0.04}}})
}


