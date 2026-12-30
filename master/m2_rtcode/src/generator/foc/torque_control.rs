use crate::generator::{array, issue, text};
use serde_json::{Value, json};

fn compiled_child<'a>(project: &'a Value, module: &str, kind: &str) -> Option<&'a Value> {
    let instance = &project["instances"][module];
    if instance["enabled"] != true || instance["runtimeEnabled"] != true {
        return None;
    }
    array(&instance["parameters"]["children"])
        .iter()
        .find(|c| c["type"] == kind && c["compiled"] == true)
        .map(|c| &c["parameters"])
}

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

pub fn configure_harmonic_reducer_torque_ripple(
    project: &Value,
    config: &mut Value,
) -> Result<(), String> {
    let calibration = &project["instances"]["algo-calibration"];
    let params = &calibration["parameters"];
    let enabled = crate::deployment::calibration_faults::procedure_enabled(
        project,
        "harmonic_reducer_torque_ripple",
    );
    let compensators = &project["instances"]["algo-compensator"];
    let configured = compensators["enabled"] == true
        && array(&compensators["parameters"]["children"])
            .iter()
            .any(|child| {
                child["compiled"] == true && child["type"] == "harmonic_reducer_torque_harmonic"
            });
    config["harmonic_reducer_torque_harmonic_configured"] = json!(configured);
    config["harmonic_reducer_torque_ripple_identification_enabled"] = json!(enabled);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_velocity = crate::model::max_output_velocity_rad_s(project)?;
    let current = params["harmonicReducerTorqueRippleCurrentA"]
        .as_f64()
        .unwrap_or(2.0f64.min(limit));
    let velocity = params["harmonicReducerTorqueRippleVelocityRadS"]
        .as_f64()
        .unwrap_or(0.1);
    if enabled
        && (!configured
            || config["torque"]["sensor_enabled"] != true
            || !crate::actuator::torque_calibrated(project)
            || config["angle_source"] != 1)
    {
        return Err(
            "谐波减速机力矩倍频辨识需要谐波减速机力矩倍频补偿器, 力矩传感器, 力矩标定表和电机编码器"
                .into(),
        );
    }
    if enabled
        && (!current.is_finite()
            || current <= 0.
            || current > limit
            || !velocity.is_finite()
            || velocity < 0.01
            || velocity > max_velocity
            || config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 1000
            || config["torque"]["sensor_period_us"]
                .as_u64()
                .unwrap_or(u64::MAX)
                > 1000)
    {
        return Err(
            "谐波减速机力矩倍频辨识需至少 1 kHz 校准与传感器采样, 电流和速度须在执行器范围内"
                .into(),
        );
    }
    config["harmonic_reducer_torque_ripple_identification"] = json!({
        "current_a":current, "velocity_rad_s":velocity, "acceleration_rad_s2":0.2,
        "ratio":config["ratio"], "residual_nm":0.3,
        "velocity_kp":config["torque"]["zero"]["velocity_kp"],
        "velocity_ki":config["torque"]["zero"]["velocity_ki"],
        "settle_us":1500000, "timeout_us":1800000000
    });
    Ok(())
}

pub fn configure_friction(project: &Value, config: &mut Value) -> Result<(), String> {
    let calibration = &project["instances"]["algo-calibration"];
    let params = &calibration["parameters"];
    let enabled = crate::deployment::calibration_faults::procedure_enabled(project, "friction");
    let compensators = &project["instances"]["algo-compensator"];
    let configured = compensators["enabled"] == true
        && array(&compensators["parameters"]["children"])
            .iter()
            .any(|child| child["compiled"] == true && child["type"] == "friction");
    let cogging_configured = compensators["enabled"] == true
        && array(&compensators["parameters"]["children"])
            .iter()
            .any(|child| child["compiled"] == true && child["type"] == "cogging");
    config["friction_configured"] = json!(configured);
    config["friction_identification_enabled"] = json!(enabled);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_velocity = crate::model::max_output_velocity_rad_s(project)?;
    let mut current = limit;
    if let Some(board_rated) = config["board_rated_current_a"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        current = current.min(board_rated);
    }
    if let Some(actuator_rated) = config["actuator_rated_current_a"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        current = current.min(actuator_rated);
    }
    let velocity = params["frictionVelocityRadS"]
        .as_f64()
        .unwrap_or(5.0f64.min(max_velocity));
    let heat_limit = params["frictionHeatLimitA"].as_f64().unwrap_or(0.0);
    let heat_rate = params["frictionHeatRate"].as_f64().unwrap_or(0.2);
    let model = match params["frictionModel"].as_str().unwrap_or("lugre") {
        "coulomb_viscous" => 0u32,
        "stribeck" => 1u32,
        "lugre" => 2u32,
        _ => return Err("请选择有效的摩擦辨识模型".into()),
    };
    let sensorless_hfi = config["angle_source"] == 2
        && config["sensorless"]["source"].as_u64().unwrap_or(0) != 0
        && config["sensorless"]["startup"].as_u64().unwrap_or(0) == 1;
    if enabled
        && ((!configured && !cogging_configured)
            || (config["angle_source"] != 1 && !sensorless_hfi))
    {
        return Err(
            "摩擦与齿槽辨识需要摩擦补偿器或齿槽转矩补偿器, 以及电机编码器或高频注入无感控制".into(),
        );
    }
    if enabled
        && configured
        && (!current.is_finite()
            || current <= 0.
            || current > limit
            || !velocity.is_finite()
            || velocity < 0.02
            || velocity > max_velocity
            || !heat_limit.is_finite()
            || heat_limit < 0.
            || heat_limit > limit.min(22.0)
            || !heat_rate.is_finite()
            || !(0.04..=0.45).contains(&heat_rate)
            || config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 20000)
    {
        return Err("摩擦与齿槽辨识电流, 速度, 预热参数或校准任务频率超出执行范围".into());
    }
    let actuator = crate::actuator::selected(project);
    let kt_scale = if crate::actuator::torque_calibrated(project) {
        crate::actuator::output_torque_per_amp(actuator)
            .filter(|v| v.is_finite() && *v > 0.05)
            .unwrap_or(3.0)
    } else {
        1.0
    };
    let raw_kp = config["torque"]["zero"]["velocity_kp"]
        .as_f64()
        .unwrap_or(3.0);
    let raw_ki = config["torque"]["zero"]["velocity_ki"]
        .as_f64()
        .unwrap_or(1.2);
    config["friction_heat_limit_a"] = json!(heat_limit);
    config["friction_heat_rate"] = json!(heat_rate);
    config["friction_identification"] = json!({
        "current_a":current, "velocity_rad_s":velocity, "acceleration_rad_s2":0.5,
        "velocity_kp":(raw_kp / kt_scale).clamp(0.05, 200.0),
        "velocity_ki":(raw_ki / kt_scale).clamp(0.0, 200.0),
        "residual_a":0.15, "settle_us":1500000, "sample_us":2000000, "timeout_us":600000000,
        "model":model
    });
    Ok(())
}

pub fn configure_cogging(project: &Value, config: &mut Value) -> Result<(), String> {
    let calibration = &project["instances"]["algo-calibration"];
    let params = &calibration["parameters"];
    let compensators = &project["instances"]["algo-compensator"];
    let configured = compensators["enabled"] == true
        && array(&compensators["parameters"]["children"])
            .iter()
            .any(|child| child["compiled"] == true && child["type"] == "cogging");
    let enabled =
        configured && crate::deployment::calibration_faults::procedure_enabled(project, "friction");
    config["cogging_configured"] = json!(configured);
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let max_velocity = crate::model::max_output_velocity_rad_s(project)?;
    let ratio = config["ratio"]
        .as_f64()
        .filter(|v| *v >= 1.0)
        .unwrap_or(1.0);
    let mut default_current = 2.0f64.min(limit);
    if let Some(board_rated) = config["board_rated_current_a"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        default_current = default_current.min(board_rated);
    }
    if let Some(actuator_rated) = config["actuator_rated_current_a"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        default_current = default_current.min(actuator_rated);
    }
    let current = params["coggingCurrentA"]
        .as_f64()
        .unwrap_or(default_current);
    let base_velocity = (1.0 / ratio).clamp(0.10_f64.min(max_velocity), max_velocity.max(0.01));
    let velocity = if config["friction_configured"] == true {
        config["friction_identification"]["velocity_rad_s"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.01)
            .map_or(base_velocity, |fv| base_velocity.min(fv))
    } else {
        base_velocity
    };
    let sensorless_hfi = config["angle_source"] == 2
        && config["sensorless"]["source"].as_u64().unwrap_or(0) != 0
        && config["sensorless"]["startup"].as_u64().unwrap_or(0) == 1;
    if enabled && (config["angle_source"] != 1 && !sensorless_hfi) {
        return Err(
            "摩擦与齿槽辨识需要摩擦补偿器或齿槽转矩补偿器, 以及电机编码器或高频注入无感控制".into(),
        );
    }
    if enabled
        && (!current.is_finite()
            || current <= 0.
            || current > limit
            || !velocity.is_finite()
            || velocity < 0.01
            || velocity > max_velocity
            || config["task_period_us"][2].as_u64().unwrap_or(u64::MAX) > 20000)
    {
        return Err("齿槽扫描电流, 速度或校准任务频率超出执行范围".into());
    }
    let actuator = crate::actuator::selected(project);
    let kt_scale = if crate::actuator::torque_calibrated(project) {
        crate::actuator::output_torque_per_amp(actuator)
            .filter(|v| v.is_finite() && *v > 0.05)
            .unwrap_or(3.0)
    } else {
        1.0
    };
    let raw_kp = config["torque"]["zero"]["velocity_kp"]
        .as_f64()
        .unwrap_or(3.0);
    let raw_ki = config["torque"]["zero"]["velocity_ki"]
        .as_f64()
        .unwrap_or(1.2);
    let accel = (velocity * 2.0).clamp(0.2, 10.0);
    let residual_a = (current * 0.45).max(0.2);
    config["cogging_identification"] = json!({
        "current_a":current, "velocity_rad_s":velocity, "acceleration_rad_s2":accel,
        "ratio":ratio, "residual_a":residual_a,
        "velocity_kp":(raw_kp / kt_scale).clamp(0.05, 200.0),
        "velocity_ki":(raw_ki / kt_scale).clamp(0.0, 200.0),
        "settle_us":800000, "timeout_us":600000000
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
    let motion = &project["instances"]["algo-control"];
    let p = &motion["parameters"];
    let sensor = project["instances"]["hw-drivers"]["enabled"] == true
        && project["instances"]["hw-drivers"]["runtimeEnabled"] == true
        && sensors["torqueCapability"] == "present";
    let controller = motion["enabled"] == true
        && motion["runtimeEnabled"] == true
        && array(&p["controlLoops"]).iter().any(|l| l == "torque");
    let closed_loop = controller && p["torqueClosedLoop"].as_bool().unwrap_or(false);
    let calibrated = crate::actuator::torque_calibrated(project);
    let mut read = |key: &str, default, min, max| {
        number(
            &p[key],
            default,
            min,
            max,
            &format!("algo-control.{key}"),
            issues,
        )
    };
    let control = json!({"configured":controller,
        "enabled":closed_loop,
        "kt":if controller { read("torqueKt",0.5,0.,1000.) } else {0.},
        "ks":if controller { read("torqueKs",0.0,0.,100.) } else {0.},
        "kv":if controller { read("torqueKv",0.,0.,1000.) } else {0.},
        "slew_nm_s":if controller { read("torqueSlewNmS",0.,0.,1e9) } else {0.},
        "reference_cutoff_hz":if controller { read("torqueReferenceCutoffHz",0.,0.,200.) } else {0.},
        "measurement_cutoff_hz":if controller { read("torqueMeasurementCutoffHz",200.,0.,450.) } else {0.},
        "rate_cutoff_hz":if controller { read("torqueRateCutoffHz",100.,0.,450.) } else {0.},
        "limit_nm":if controller || calibrated { read("torqueLimitNm",0.,0.,1e6) } else {0.}});
    if controller && (!sensor || !calibrated) {
        issues.push(issue(
            "torque-control",
            "力矩环需要力矩传感器和已启用的执行器力矩标定表",
            "algo-control.controlLoops",
        ));
    }
    if control["kv"].as_f64().unwrap_or(0.) > 0. && sensors["outputEncoderCapability"] != "present"
    {
        issues.push(issue(
            "torque-control",
            "Kv 相对速度阻尼需要电机与输出轴两路编码器",
            "algo-control.torqueKv",
        ));
    }
    let sample_hz = 1e6 / f64::from(crate::torque_sensor::SAMPLE_PERIOD_US);
    let control_hz = crate::schedule::background_frequency_hz(project, "control").unwrap_or(1000.);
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
    let tracking = compiled_child(
        project,
        "algo-filter",
        "harmonic_reducer_load_torque_motor_velocity_notch",
    );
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
    let velocity_cutoff = number(
        &p["torqueVelocityCutoffHz"],
        100.,
        1.,
        200.,
        "algo-control.torqueVelocityCutoffHz",
        issues,
    );
    let output_velocity_cutoff = number(
        &p["torqueOutputVelocityCutoffHz"],
        0.,
        0.,
        200.,
        "algo-control.torqueOutputVelocityCutoffHz",
        issues,
    );
    let tracking_q = tracking.map_or(1., |f| {
        number(
            &f["q"],
            1.,
            0.1,
            1000.,
            "algo-filter.harmonic_reducer_load_torque_motor_velocity_notch.q",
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
                    "algo-filter.harmonic_reducer_load_torque_motor_velocity_notch",
                    issues,
                )
            })
        })
        .collect();
    let harmonic = child(
        project,
        "algo-compensator",
        "harmonic_reducer_torque_harmonic",
    );
    if !sensor && (filter.is_some() || tracking.is_some() || harmonic.is_some()) {
        issues.push(issue(
            "torque-control",
            "力矩滤波和谐波减速机力矩倍频补偿需要已配置的力矩传感器",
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
        "algo-compensator.harmonic_reducer_torque_harmonic.gain",
    );
    let harmonic_limit = read_child(
        harmonic,
        "limitNm",
        1.,
        0.000001,
        1e6,
        "algo-compensator.harmonic_reducer_torque_harmonic.limitNm",
    );
    let harmonic_delay = read_child(
        harmonic,
        "delayUs",
        0.,
        0.,
        1e6,
        "algo-compensator.harmonic_reducer_torque_harmonic.delayUs",
    );
    let cosine: Vec<_> = [1, 2, 4, 8]
        .into_iter()
        .map(|i| {
            read_child(
                harmonic,
                &format!("cos{i}"),
                0.,
                -1e6,
                1e6,
                "algo-compensator.harmonic_reducer_torque_harmonic",
            )
        })
        .collect();
    let sine: Vec<_> = [1, 2, 4, 8]
        .into_iter()
        .map(|i| {
            read_child(
                harmonic,
                &format!("sin{i}"),
                0.,
                -1e6,
                1e6,
                "algo-compensator.harmonic_reducer_torque_harmonic",
            )
        })
        .collect();
    let friction = child(project, "algo-compensator", "friction");
    let cogging = child(project, "algo-compensator", "cogging");
    let cogging_config = json!({
        "gain": read_child(cogging, "gain", 0., 0., 2., "algo-compensator.cogging.gain"),
        "limit_a": read_child(cogging, "limitA", 1., 0.000001, 1e6, "algo-compensator.cogging.limitA"),
        "scale_a": 0.0,
        "domain": 0,
        "valid": false
    });
    let friction_config = json!({"gain":read_child(friction,"gain",0.,0.,100.,"algo-compensator.friction.gain"),
        "coulomb_a":read_child(friction,"coulombA",0.,0.,1e6,"algo-compensator.friction.coulombA"),
        "viscous_a_s":read_child(friction,"viscous",0.,0.,1e6,"algo-compensator.friction.viscous"),
        "transition_rad_s":read_child(friction,"transitionRadS",0.1,0.000001,1e6,"algo-compensator.friction.transitionRadS"),
        "limit_a":read_child(friction,"limitA",1.,0.000001,1e6,"algo-compensator.friction.limitA"),
        "slew_a_s":read_child(friction,"slewAS",10.,0.000001,1e9,"algo-compensator.friction.slewAS"),
        "static_positive_a":read_child(friction,"staticPositiveA",0.,0.,1e6,"algo-compensator.friction.staticPositiveA"),
        "static_negative_a":read_child(friction,"staticNegativeA",0.,0.,1e6,"algo-compensator.friction.staticNegativeA"),
        "stribeck_rad_s":read_child(friction,"stribeckRadS",0.,0.,1e6,"algo-compensator.friction.stribeckRadS"),
        "sigma0_a_rad":0., "sigma1_a_s_rad":0.});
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
    let dob_slew = read_child(
        dob,
        "slewNmS",
        0.,
        0.,
        1000.,
        "algo-observer.torque_dob.slewNmS",
    );
    let inertia = if dob.is_some() {
        number(
            &crate::actuator::selected(project)["motor"]["inertiaKgM2"],
            0.,
            0.0000000001,
            1e6,
            "actuator.motor.inertiaKgM2",
            issues,
        )
    } else {
        0.
    };
    let ratio = crate::actuator::selected(project)["reducer"]["ratio"]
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
    if (positive_static != 0. || negative_static != 0. || stribeck != 0.)
        && (positive_static < coulomb || negative_static < coulomb || stribeck <= 0.)
    {
        issues.push(issue(
            "torque-control",
            "静摩擦参数不完整或小于库仑摩擦, 请重新进行\"摩擦辨识\"",
            "algo-compensator.friction",
        ));
    }
    let storage = &project["instances"]["app-sdo"]["parameters"];
    let zero = crate::deployment::calibration_faults::procedure_enabled(project, "torque_zero");
    let samples = number(
        &storage["zeroSamples"],
        100.,
        1.,
        65536.,
        "app-sdo.zeroSamples",
        issues,
    );
    if samples.fract() != 0. {
        issues.push(issue(
            "torque-control",
            "标零采样数必须是整数",
            "app-sdo.zeroSamples",
        ));
    }
    let reaction_sensor =
        matches!(
            text(&sensors["torqueSensorModel"]).trim_start_matches("MC_TOR_SENSOR_"),
            "KW" | "LD" | "SMH"
        ) || crate::config::catalog::external_device("torque", text(&sensors["torqueSensorModel"]))
            .is_some_and(|d| d["reactionTorque"] == true);
    let output_counts = sensors["outputEncoderCountsPerRev"]
        .as_u64()
        .unwrap_or_else(|| {
            let bits = sensors["outputEncoderBits"].as_u64().unwrap_or(0);
            if (1..=24).contains(&bits) {
                1u64 << bits
            } else {
                0
            }
        });
    let output_step = if zero
        && reaction_sensor
        && sensors["outputEncoderCapability"] == "present"
        && output_counts > 0
    {
        std::f64::consts::TAU / output_counts as f64
    } else {
        0.
    };
    let residual_value = |key: &str, max: f64, issues: &mut Vec<Value>| {
        if output_step > 0. {
            number(
                &sensors[key],
                0.,
                0.,
                max,
                &format!("hw-drivers.{key}"),
                issues,
            )
        } else {
            0.
        }
    };
    let residual_mode = residual_value("torqueSensorResidualMode", 2., issues);
    if residual_mode.fract() != 0. {
        issues.push(issue(
            "torque-control",
            "上报补偿模式必须为 0, 1 或 2",
            "hw-drivers.torqueSensorResidualMode",
        ));
    }
    let residual_noise = residual_value("torqueSensorResidualNoiseNm", 0.1, issues);
    let sample_s = (samples / effective_hz.max(1.)).max(2.);
    let movement_budget_s = if reaction_sensor { 480. } else { 240. };
    let minimum_timeout_s = if reaction_sensor { 600. } else { 300. };
    let timeout_s = (6. * (5. + sample_s) + movement_budget_s).max(minimum_timeout_s);
    if zero && (control_hz < 50. || timeout_s > 2000.) {
        issues.push(issue(
            "torque-control",
            "标零采样数或调度频率超出正反转标零的执行范围",
            "app-sdo.zeroSamples",
        ));
    }
    let zero_kp = p["velocityKp"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(3.);
    let zero_ki = p["velocityKi"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
        .unwrap_or(1.2);
    let zero_velocity = crate::model::max_output_velocity_rad_s(project)
        .unwrap_or(0.1)
        .min(0.1);
    let vibration = child(project, "algo-compensator", "vibration_damping").filter(|_| sensor);
    let vp = vibration.unwrap_or(&Value::Null);
    let vib_gain = number(
        &vp["gain"],
        0.,
        0.,
        10.,
        "algo-compensator.vibration_damping.gain",
        issues,
    );
    let vib_rate_gain = number(
        &vp["rateGain"],
        0.003,
        0.,
        0.05,
        "algo-compensator.vibration_damping.rateGain",
        issues,
    );
    let vib_vel_gain = number(
        &vp["velocityGain"],
        45.,
        0.,
        200.,
        "algo-compensator.vibration_damping.velocityGain",
        issues,
    );
    let vib_hp_hz = number(
        &vp["highpassHz"],
        1.,
        0.1,
        20.,
        "algo-compensator.vibration_damping.highpassHz",
        issues,
    );
    let vib_lp_hz = number(
        &vp["lowpassHz"],
        55.,
        5.,
        200.,
        "algo-compensator.vibration_damping.lowpassHz",
        issues,
    );
    let vib_limit = number(
        &vp["limitNm"],
        8.,
        0.,
        30.,
        "algo-compensator.vibration_damping.limitNm",
        issues,
    );
    if vib_lp_hz <= vib_hp_hz {
        issues.push(issue(
            "algo-compensator",
            "振动抑制低通滤波截止频率必须大于高通滤波截止频率",
            "algo-compensator.vibration_damping.lowpassHz",
        ));
    }
    let thermal = child(project, "algo-compensator", "torque_thermal_gradient").filter(|_| sensor);
    let tp = thermal.unwrap_or(&Value::Null);
    let th_gain = number(
        &tp["gain"],
        if thermal.is_some() { 1. } else { 0. },
        0.,
        5.,
        "algo-compensator.torque_thermal_gradient.gain",
        issues,
    );
    let th_temp_gain = number(
        &tp["tempGainNmPerC"],
        0.012,
        -1.,
        1.,
        "algo-compensator.torque_thermal_gradient.tempGainNmPerC",
        issues,
    );
    let th_cond_tau = number(
        &tp["conductionTauS"],
        80.,
        5.,
        1800.,
        "algo-compensator.torque_thermal_gradient.conductionTauS",
        issues,
    );
    let th_fric_gain = number(
        &tp["frictionGain"],
        0.06,
        -1.,
        1.,
        "algo-compensator.torque_thermal_gradient.frictionGain",
        issues,
    );
    let th_fric_tau = number(
        &tp["frictionTauS"],
        960.,
        10.,
        3600.,
        "algo-compensator.torque_thermal_gradient.frictionTauS",
        issues,
    );
    let th_limit = number(
        &tp["limitNm"],
        0.3,
        0.,
        10.,
        "algo-compensator.torque_thermal_gradient.limitNm",
        issues,
    );
    json!({"sensor_enabled":sensor,"zero_enabled":zero,
        "zero_output_encoder":sensors["outputEncoderCapability"] == "present",
        "sensor_gain":gain,"zero_nm":zero_nm,
        "residual":{"mode":residual_mode as u32,"noise_nm":residual_noise,
                    "model":{"positive_nm":0.0,"stiffness_nm_rad":0.0}},
        "velocity_cutoff_hz":velocity_cutoff,"output_velocity_cutoff_hz":output_velocity_cutoff,
        "sensor_period_us":(1e6/sample_hz).round().max(1.) as u32,
        "tracking_filter_configured":tracking.is_some(),
        "controller":control,"filter":{"cutoff_hz":cutoff,"tracking_q":tracking_q,"motor_orders":orders},
        "harmonic_reducer_torque_harmonic":{"gain":harmonic_gain,"limit_nm":harmonic_limit,"delay_us":harmonic_delay,"cosine_nm":cosine,"sine_nm":sine},
        "friction":friction_config,"cogging":cogging_config,"dob":{"gain":dob_gain,"cutoff_hz":dob_hz,"limit_nm":dob_limit,"inertia_output_kg_m2":inertia*ratio*ratio,"slew_nm_s":dob_slew},
        "vibration_damping":{"configured":vibration.is_some(),"gain":vib_gain,"rate_gain":vib_rate_gain,"velocity_gain":vib_vel_gain,"highpass_hz":vib_hp_hz,"lowpass_hz":vib_lp_hz,"limit_nm":vib_limit},
        "thermal_gradient":{"configured":thermal.is_some(),"gain":th_gain,"temp_gain_nm_per_c":th_temp_gain,"conduction_tau_s":th_cond_tau,"friction_gain":th_fric_gain,"friction_tau_s":th_fric_tau,"limit_nm":th_limit},
        "zero":{"samples":samples as u32,"timeout_us":(timeout_s*1e6).min(2e9) as u32,
        "output_step_rad":output_step,
        "settle_us":5000000,"sample_us":(sample_s*1e6).min(1e9) as u32,
        "pairs":3,"warmup_cycles":if reaction_sensor {3} else {0},
        "max_velocity_rad_s":0.1/ratio.max(1.),"max_std_nm":0.02,"max_drift_nm":0.02,
        "travel_rad":0.1,"velocity_rad_s":zero_velocity,"acceleration_rad_s2":0.5,
        "position_tolerance_rad":0.005,"sample_current_a":0.05,"velocity_kp":zero_kp,"velocity_ki":zero_ki,
        "pair_gap_nm":if reaction_sensor {1.2} else {0.1},"repeat_nm":if reaction_sensor {0.04} else {0.02},
        "direction_repeat_nm":if reaction_sensor {0.08} else {0.04}}})
}
