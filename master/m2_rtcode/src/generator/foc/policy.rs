use crate::generator::{array, text};
use serde_json::{Value, json};

pub fn ethercat_enabled(project: &Value) -> bool {
    crate::communication::enabled(project, "ethercat")
}

pub fn shared_memory_enabled(project: &Value) -> bool {
    crate::communication::enabled(project, "shared_memory")
}

pub fn canfd_enabled(project: &Value) -> bool {
    crate::communication::enabled(project, "canfd")
}

pub fn ethercat_core(project: &Value) -> &str {
    text(&project["execution"]["assignments"]["app-communication"])
}

pub fn configure(project: &Value, config: &mut Value) -> Result<Value, String> {
    crate::communication::validate(project)?;
    let policy = crate::firmware_policy::resolve(project)?;
    let observer = &project["instances"]["algo-observer"]["parameters"];
    let flux = config["flux_observer_enabled"] == true;
    let sliding = config["sliding_mode_observer_enabled"] == true;
    let source = if !(flux || sliding) {
        0
    } else {
        match observer["sensorlessObserver"].as_str() {
            Some("smo") if sliding => 2,
            Some("flux") if flux => 1,
            Some("smo" | "flux") => return Err("无感运行选择的观测器未启用".into()),
            _ => {
                if flux {
                    1
                } else {
                    2
                }
            }
        }
    };
    let startup = match observer["sensorlessStartup"].as_str().unwrap_or("forced") {
        "forced" => 0,
        "hfi" => 1,
        _ => return Err("请选择强拖或高频注入启动".into()),
    };
    let sensorless_number = |key: &str, default: f64, low: f64, high: f64| -> Result<f64, String> {
        let value = observer[key].as_f64().unwrap_or(default);
        if value.is_finite() && value >= low && value <= high {
            Ok(value)
        } else {
            Err(format!("无感参数 {key} 必须为 {low}~{high}"))
        }
    };
    let limit = config["current"]["current_limit_a"].as_f64().unwrap_or(0.0);
    let period = config["sample_period_us"].as_f64().unwrap_or(50.0)
        * config["current_divider"].as_f64().unwrap_or(1.0)
        * 1e-6;
    config["sensorless"] = if source == 0 {
        json!({"source":0})
    } else {
        json!({"source":source,"startup":startup,
            "current_a":sensorless_number("startupCurrentA",1.2f64.min(limit),0.001,limit)?,
            "switch_rad_s":sensorless_number("handoffElectricalHz",20.0,2.0,1000.0)? * std::f64::consts::TAU,
            "acceleration_rad_s2":sensorless_number("startupAccelerationHzS",50.0,0.01,1000.0)? * std::f64::consts::TAU,
            "blend_s":sensorless_number("handoffTimeMs",500.0,100.0,5000.0)? * 0.001,
            "lock_us":100000,"timeout_us":10000000,
            "hfi":{"frequency_hz":sensorless_number("hfiFrequencyHz",10000.0f64.min(0.5/period),500.0,0.5/period)?,
                "voltage_v":sensorless_number("hfiVoltageV",1.0,0.01,15.0)?,"bandwidth_hz":25.0,
                "signal_floor_a":0.003,"polarity_current_a":sensorless_number("hfiPolarityCurrentA",0.5f64.min(limit),0.01,limit)?,
                "polarity_contrast":0.02,"lock_us":100000,"timeout_us":3000000,
                "inverse_saliency":config["current"]["inductance_d_h"].as_f64().unwrap_or(0.0) > config["current"]["inductance_q_h"].as_f64().unwrap_or(0.0)}
        })
    };
    let temperature_period = crate::schedule::temperature_period_us(project)?;
    let [motor_us, board_us] =
        crate::temperature_filters::time_constants_us(project, temperature_period)?;
    config["motor_temperature_filter_us"] = json!(motor_us);
    config["inverter_temperature_filter_us"] = json!(board_us);
    let mut periods = crate::schedule::background_periods_us(project)?;
    periods.push(temperature_period);
    config["task_period_us"] = json!(periods);
    crate::generator::foc_torque_control::configure_friction(project, config)?;
    crate::generator::foc_torque_control::configure_harmonic_reducer_torque_ripple(
        project, config,
    )?;
    crate::generator::foc_torque_control::configure_cogging(project, config)?;
    let tasks = crate::generator::schedule::scheduled_tasks(project)?;
    let priorities = crate::schedule::BACKGROUND_TASKS
        .iter()
        .copied()
        .chain(std::iter::once(crate::schedule::TEMPERATURE_TASK))
        .map(|id| {
            tasks
                .iter()
                .find(|task| task["id"] == id)
                .and_then(|task| task["priority"].as_u64())
                .or_else(|| (id == crate::schedule::SOUND_TASK).then_some(7))
                .filter(|priority| (1..=15).contains(priority))
                .ok_or_else(|| format!("{id} 任务优先级必须为 1~15 的整数"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    config["task_priority"] = json!(priorities);
    config["offset_on_enable"] = json!(
        array(&project["instances"]["algo-compensator"]["parameters"]["children"])
            .iter()
            .any(|child| child["type"] == "current_calibration"
                && child["compiled"] == true
                && child["enabled"] == true
                && child["parameters"]["captureOnEnable"] == true)
    );
    crate::control_loops::rates(project)?;
    let motion = &project["instances"]["algo-control"]["parameters"];
    let mut dividers = json!({});
    for key in ["torque", "velocity", "position", "pd"] {
        dividers[key] = motion[format!("{key}Divider")].clone();
        if dividers[key].is_null() || !crate::control_loops::selected(project, key) {
            dividers[key] = json!(1);
        }
    }
    config["loop_dividers"] = dividers;
    let p = |key: &str| policy[key].as_f64().unwrap_or(0.0);
    let period = config["sample_period_us"].as_u64().unwrap_or(0);
    let limits = crate::control_timing::resolve(project, period as f64).map_err(|e| e.message)?;
    config["control_interval_limit_us"] = json!(limits.interval_us);
    config["control_budget_us"] = json!(limits.budget_us);
    config["foc_budget_us"] = json!(
        crate::control_timing::foc_budget_us(project, period as f64)
            .map_err(|error| error.message)?
            .unwrap_or(0)
    );
    config["foc_margin_percent"] = json!(
        array(&project["design"]["faults"])
            .iter()
            .find(|f| f["detection"]["kind"] == "timing")
            .and_then(|f| f["detection"]["marginPercent"].as_f64())
            .filter(|v| v.is_finite() && (0.0..=90.0).contains(v))
            .unwrap_or(20.0)
    );
    config["foc_max_overruns"] = json!(3u32);
    config["adc_rail"] = json!(p("adcRailPercent") * 0.01);
    config["motor_temperature"] = crate::temperature::limits(project, "motor_overtemperature")?;
    config["inverter_temperature"] =
        crate::temperature::limits(project, "inverter_overtemperature")?;
    let comms = &project["instances"]["app-communication"]["parameters"];
    for bus in array(&comms["buses"]) {
        if !matches!(
            bus["transport"].as_str(),
            Some("ethercat" | "shared_memory" | "canfd")
        ) {
            return Err("当前固件支持 CAN-FD, EtherCAT, 共享内存和 J-Link".into());
        }
    }
    let timeout = crate::firmware_policy::command_timeout_us(project)?;
    config["command_timeout_us"] = json!(timeout);
    if timeout != 0 && config["task_period_us"][0].as_u64().unwrap_or(0) >= u64::from(timeout) {
        return Err("通信频率过低: 任务间隔必须短于指令超时".into());
    }
    let calibration = &project["instances"]["algo-calibration"];
    let pole_pairs = config["pole_pairs"].as_f64().unwrap_or(0.0);
    let ratio = config["ratio"].as_f64().unwrap_or(0.0);
    let max_output_velocity = crate::model::max_output_velocity_rad_s(project)?;
    let sweep_s =
        if crate::deployment::calibration_faults::procedure_enabled(project, "electrical_zero")
            && let Some(vel) = calibration["parameters"]["electricalZeroVelocityRadS"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
        {
            let scale = 3.0 * std::f64::consts::PI / (pole_pairs * ratio);
            if pole_pairs <= 0.0 || ratio <= 0.0 || vel > max_output_velocity {
                return Err("电角度零位校准速度须大于零, 且不能超过执行器最高输出转速".into());
            }
            let s = scale / vel;
            if !(0.01..=30.0).contains(&s) {
                return Err("电角度零位校准速度超出允许范围".into());
            }
            s
        } else {
            p("calibrationSweepS")
        };
    config["calibration"] = json!({
        "start_s":p("calibrationStartS"), "ramp_s":p("calibrationRampS"),
        "sweep_s":sweep_s, "hold_s":p("calibrationHoldS"),
        "repeat_tolerance_rad":p("calibrationRepeatDeg").to_radians(),
        "reverse_tolerance_rad":p("calibrationReverseDeg").to_radians(),
        "output_min_ratio":p("calibrationOutputMinRatio"),
        "output_max_ratio":p("calibrationOutputMaxRatio"),
        "coherence_min":p("calibrationCoherence")
    });
    use crate::deployment::calibration_faults::procedure_enabled;
    config["calibration_enabled"] = json!(procedure_enabled(project, "electrical_zero"));
    let nonlinear = procedure_enabled(project, "motor_encoder_nonlinear");
    config["encoder_calibration_enabled"] = json!(nonlinear);
    config["encoder_calibration_observer"] = json!(0);
    config["encoder_calibration_current_a"] = json!(0);
    config["encoder_calibration_velocity_rad_s"] = json!(0);
    if nonlinear {
        let observer = crate::generator::foc_flux::calibration_selected(project)?;
        if observer != 0
            && (!config["velocity"].is_object()
                || config["velocity"]["kp"].as_f64().unwrap_or(0.0) <= 0.0
                || config["velocity"]["ki"].as_f64().unwrap_or(0.0) <= 0.0)
        {
            return Err("观测器标定需要已配置的速度环及有效的 Kp, Ki".into());
        }
        config["encoder_calibration_observer"] = json!(observer);
        let current = calibration["parameters"]["nonlinearCurrentA"]
            .as_f64()
            .filter(|v| {
                v.is_finite()
                    && *v > 0.0
                    && *v <= config["current"]["current_limit_a"].as_f64().unwrap_or(0.0)
            })
            .ok_or("弓望标定电流必须大于零, 且不能超过相电流上限")?;
        let velocity = calibration["parameters"]["nonlinearVelocityRadS"]
            .as_f64()
            .unwrap_or(0.5);
        if !velocity.is_finite()
            || velocity <= 0.0
            || velocity > crate::model::max_output_velocity_rad_s(project)?
        {
            return Err("弓望校准转速必须大于零, 且不能超过执行器最高输出转速".into());
        }
        config["encoder_calibration_current_a"] = json!(current);
        config["encoder_calibration_velocity_rad_s"] = json!(velocity);
        if observer == 1 {
            let electrical_velocity = velocity
                * config["ratio"].as_f64().unwrap_or(0.0)
                * config["pole_pairs"].as_f64().unwrap_or(0.0);
            let drift = config["flux_observer"]["drift_cutoff_hz"]
                .as_f64()
                .unwrap_or(f64::INFINITY);
            if electrical_velocity <= std::f64::consts::TAU * drift * 0.5 {
                return Err(
                    "校准转速过低, 磁链观测器无法可靠锁定; 请提高转速或降低漂移校正截止频率".into(),
                );
            }
        } else if observer == 2 {
            let emf = velocity
                * config["ratio"].as_f64().unwrap_or(0.0)
                * config["pole_pairs"].as_f64().unwrap_or(0.0)
                * config["current"]["flux_wb"].as_f64().unwrap_or(0.0);
            let floor = config["sliding_mode_observer"]["signal_floor_v"]
                .as_f64()
                .unwrap_or(f64::INFINITY);
            let gain = config["sliding_mode_observer"]["gain_v"]
                .as_f64()
                .unwrap_or(0.0);
            if emf <= 2.0 * floor || emf >= gain * 0.8 {
                return Err(
                    "校准转速产生的反电动势须高于滑模信号下限的两倍, 且低于切换增益的 80%".into(),
                );
            }
        }
    }
    let default_mode = text(&project["instances"]["app-state"]["parameters"]["cia402DefaultMode"]);
    let modes = array(&project["instances"]["app-state"]["parameters"]["cia402Modes"]);
    let definitions = [
        ("cst", 10),
        ("csv", 9),
        ("pd", -128),
        ("pp", 1),
        ("pv", 3),
        ("pt", 4),
        ("hm", 6),
        ("csp", 8),
        ("asc", -124),
    ];
    config["supported_modes"] = json!(definitions.iter().enumerate().fold(
        0u32,
        |bits, (i, (key, _))| bits
            | if modes.iter().any(|m| m == key) {
                1 << i
            } else {
                0
            }
    ));
    config["state_machine"] = json!(0u32);
    config["default_velocity_mode"] = json!(default_mode == "csv");
    config["default_pd_mode"] = json!(default_mode == "pd");
    config["default_mode"] = json!(
        definitions
            .iter()
            .find(|(key, _)| *key == default_mode)
            .map_or(0, |(_, code)| *code)
    );
    if !matches!(default_mode, "none" | "unselected" | "")
        && !definitions.iter().any(|(key, _)| *key == default_mode)
    {
        return Err("默认模式无效".into());
    }
    let has = |keys: &[&str]| modes.iter().any(|m| keys.iter().any(|key| m == key));
    let state = &project["instances"]["app-state"]["parameters"];
    let control = &project["instances"]["algo-control"]["parameters"];
    let number = |module: &str,
                  params: &Value,
                  key: &str,
                  required: bool,
                  positive: bool|
     -> Result<f64, String> {
        if !required {
            return Ok(0.0);
        }
        params[key]
            .as_f64()
            .filter(|v| {
                v.is_finite()
                    && (*v as f32).is_finite()
                    && (if positive {
                        *v > 0.0 && (*v as f32) > 0.0
                    } else {
                        *v >= 0.0
                    })
            })
            .ok_or_else(|| {
                format!(
                    "{module}.{key} 必须填写有效的{}",
                    if positive { "正数" } else { "非负数" }
                )
            })
    };
    let get = |key, required, positive| number("app-state", state, key, required, positive);
    let time = get("profileTargetTimeMs", has(&["pp", "pv", "pt"]), true)? * 1000.0;
    if time >= 2147483648.0 {
        return Err("到达稳定时间超出固件范围".into());
    }
    let method = if has(&["hm"]) {
        match text(&state["homingMethod"]) {
            "37" => 37,
            _ => return Err("回零请选择方法 37".into()),
        }
    } else {
        37
    };
    let offset = if has(&["hm"]) {
        state["homeOffsetRad"]
            .as_f64()
            .filter(|v| v.is_finite() && (*v as f32).is_finite())
            .ok_or("请填写有限的回零偏置")?
    } else {
        0.0
    };
    let velocity = get("profileVelocityRadS", has(&["pp"]), true)?;
    if has(&["pp"]) && velocity > crate::model::max_output_velocity_rad_s(project)? {
        return Err("规划速度上限超过执行器最高输出轴速度".into());
    }
    let is_s_curve = state["profileShape"].as_str() == Some("s_curve");
    let smoothing_us = if has(&["pp", "pv", "pt"]) {
        crate::control::modes::profile_smoothing_us(state)?
    } else {
        0
    };
    config["profile"] = json!({"velocity_limit":velocity,"smoothing_us":smoothing_us,
        "acceleration":get("profileAccelerationRadS2",has(&["pp","pv"]),true)?,
        "deceleration":get("profileDecelerationRadS2",has(&["pp","pv"]),true)?,
        "effort_slope":get("profileTorqueSlopeNmS",has(&["pt"]),true)?,
        "position_window":get("profilePositionWindowRad",has(&["pp"]),true)?,
        "velocity_window":get("profileVelocityWindowRadS",has(&["pp","pv"]),true)?,
        "effort_window":get("profileTorqueWindowNm",has(&["pt"]),true)?,
        "target_time_us":time.ceil() as u32,"homing_method":method,"home_offset":offset,
        "trapezoid_forced":!is_s_curve
    });
    let position = has(&["pp", "csp"])
        || array(&control["controlLoops"])
            .iter()
            .any(|l| l == "position");
    let full_closed_loop = position && control["positionFullClosedLoop"] == true;
    let has_output_encoder = project["instances"]["hw-drivers"]["enabled"] == true
        && project["instances"]["hw-drivers"]["runtimeEnabled"] != false
        && project["instances"]["hw-drivers"]["parameters"]["outputEncoderCapability"] == "present";
    if full_closed_loop && !has_output_encoder {
        return Err("位置环全闭环需要已启用的输出轴编码器驱动".into());
    }
    config["position"] = json!({
        "kp":number("algo-control",control,"positionKp",position,false)?,
        "ki":0.0,
        "kd":0.0,
        "full_closed_loop":full_closed_loop
    });
    config["open_loop"] = json!({
        "velocity_limit_rad_s":crate::model::max_output_velocity_rad_s(project)?
    });
    crate::deployment::fault_limits::Overrides::read(project)?.apply(config)?;
    config["detection_limits"] = crate::deployment::fault_limits::detection_limits_config(project)?;
    Ok(policy)
}

pub fn report(project: &Value, config: &Value, policy: &Value) -> Value {
    let slots = crate::deployment::fault_codes::fault_word_slots(project);
    let wire_wb = |kind: &str| {
        crate::deployment::fault_codes::canonical_index(kind).map(|idx| {
            let slot = slots[idx];
            ((slot / 32) as u8, (slot % 32) as u8)
        })
    };
    let mut faults: Vec<_> = crate::firmware_policy::FAULTS
        .iter()
        .filter(|(_, kind, _)| crate::firmware_policy::fault_unavailable_reason(kind).is_none())
        .map(|(mask, kind, title)| {
            let entry = array(&project["design"]["faults"])
                .iter()
                .find(|f| f["detection"]["kind"] == *kind);
            let enabled =
                config["fault_enabled_mask"].as_u64().unwrap_or(0) & u64::from(*mask) != 0;
            let latched = entry.is_some_and(|f| f["latched"] == true);
            let (wire_word, wire_bit) =
                wire_wb(kind).map_or((None, None), |(w, b)| (Some(w), Some(b)));
            let wire_mask = wire_bit.map(|b| 1u32 << b);
            json!({
                "kind": kind,
                "name": title,
                "category": crate::firmware_policy::fault_category(kind),
                "firmwareMask": mask,
                "wireWord": wire_word,
                "wireBit": wire_bit,
                "wireMask": wire_mask,
                "projectCode": crate::deployment::fault_codes::default_code(kind),
                "condition": crate::firmware_policy::fault_description(kind),
                "source": "project",
                "configured": entry.is_some(),
                "enabled": enabled,
                "latched": latched,
                "recovery": entry.map_or("automatic", |f| text(&f["recovery"])),
                "detection": entry.map(|f| &f["detection"]),
                "action": entry.map_or("stop", |f| text(&f["action"]))
            })
        })
        .collect();
    for reason in crate::deployment::calibration_faults::REASONS
        .iter()
        .filter(|r| crate::deployment::calibration_faults::applicable(project, &r.kind))
    {
        let entry = array(&project["design"]["faults"])
            .iter()
            .find(|f| f["detection"]["kind"] == reason.kind);
        let (wire_word, wire_bit) =
            wire_wb(&reason.kind).map_or((None, None), |(w, b)| (Some(w), Some(b)));
        let wire_mask = wire_bit.map(|b| 1u32 << b);
        faults.push(json!({
            "kind": reason.kind,
            "name": reason.label,
            "category": crate::firmware_policy::fault_category(&reason.kind),
            "firmwareMask": None::<u32>,
            "wireWord": wire_word,
            "wireBit": wire_bit,
            "wireMask": wire_mask,
            "projectCode": reason.code,
            "condition": reason.message,
            "source": "project",
            "configured": entry.is_some(),
            "enabled": config["calibration_fault_policy"][usize::from(reason.reason)].as_u64().unwrap_or(0) & 1 != 0,
            "latched": entry.is_some_and(|f| f["latched"] == true),
            "recovery": entry.map(|f| &f["recovery"]),
            "detection": entry.map(|f| &f["detection"]),
            "action": entry.map(|f| &f["action"])
        }));
    }
    let temperature_channels: Vec<_> =
        array(&project["instances"]["hw-peripherals"]["parameters"]["resources"])
            .iter()
            .filter(|r| r["preset"] == "temperature" && !text(&r["instance"]).is_empty())
            .map(
                |r| json!({"id":r["id"],"name":r["name"],"dividerOhm":r["settings"]["dividerOhm"]}),
            )
            .collect();
    let mut fixed_rules = crate::firmware_policy::fixed_rules();
    let limits = array(&project["design"]["faults"])
        .iter()
        .filter(|r| {
            crate::deployment::calibration_faults::applicable(
                project,
                text(&r["detection"]["kind"]),
            )
        })
        .filter_map(|r| {
            let fields = crate::deployment::fault_limits::cards(project, r);
            let values = fields
                .iter()
                .map(|f| (text(&f["key"]).to_owned(), f["value"].clone()))
                .collect::<serde_json::Map<String, Value>>();
            (!values.is_empty()).then(|| {
                (
                    text(&r["detection"]["kind"]).to_owned(),
                    Value::Object(values),
                )
            })
        })
        .collect::<serde_json::Map<String, Value>>();
    if crate::generator::hpm_board::is_target(project) {
        fixed_rules["watchdog"] =
            json!({"instance":"EWDG0","timeoutUs":250000,"feed":"completed-control-frame"});
        fixed_rules.as_object_mut().unwrap().remove("ethercat");
    }
    json!({"version":1,"settings":policy,"detectionLimits":limits,"settingsSource":if project.get("firmwarePolicy").is_some(){"project"}else{"documented-defaults"},
        "temperatureChannels":temperature_channels,
        "temperatureTask":array(&project["design"]["schedule"]["tasks"]).iter().find(|task| task["id"] == crate::schedule::TEMPERATURE_TASK),
        "temperaturePeriodUs":crate::schedule::temperature_period_us(project).unwrap_or(0),
        "controlIntervalLimitUs":config["control_interval_limit_us"],"controlBudgetUs":config["control_budget_us"],
        "commandTimeoutUs":config["command_timeout_us"],"feedbackPeriodUs":config["task_period_us"][0],
        "commandTimeoutSource":"fault-command","feedbackSource":"task-communication",
        "drive":config,"memoryPolicy":crate::generator::foc_board::effective_memory_policy(project),
        "encoderTimeoutUs":{"motor":project["instances"]["hw-drivers"]["parameters"]["motorEncoderTimeoutUs"],
            "output":project["instances"]["hw-drivers"]["parameters"]["outputEncoderTimeoutUs"]},
        "faults":faults,"transports":{"jlink":true,"ethercat":ethercat_enabled(project),"canfd":canfd_enabled(project)},
        "calibrationStorage":if crate::generator::hpm_board::is_target(project){"unavailable"}else{"host-backup-only"},"reservedFlashIsNotPersistence":true,
        "backgroundTasks":crate::schedule::BACKGROUND_TASKS.iter().chain(std::iter::once(&crate::schedule::TEMPERATURE_TASK)).enumerate().map(|(index,id)|json!({"id":id,"periodUs":config["task_period_us"][index],"priority":config["task_priority"][index]})).collect::<Vec<_>>(),
        "execution":"adc-current-loop-with-periodic-background-tasks","hardwareVerified":false,
        "fixedRules":fixed_rules})
}

pub fn unsupported(project: &Value) -> Vec<(String, String)> {
    let p = |id: &str| &project["instances"][id]["parameters"];
    let mut result = Vec::new();
    let mut reject = |condition: bool, path: &str, reason: &str| {
        if condition {
            result.push((path.into(), reason.into()));
        }
    };
    if let Some(reason) = crate::bootloader::build_blocker(project) {
        reject(true, "build.bootloader", reason);
    }
    let definition = crate::configuration::mcu_definition(text(&project["target"]["mcu"]));
    for core in array(&definition["cores"])
        .iter()
        .map(|core| text(&core["id"]))
    {
        reject(
            p("hw-platform")[format!("{core}FaultAction")] != "halt",
            "hw-platform",
            "当前固件核异常仅支持停机, 其他动作尚未实现",
        );
        reject(
            p("hw-platform")[format!("{core}FaultSnapshot")] == true,
            "hw-platform",
            "异常快照尚未实现, 请关闭后编译",
        );
    }
    reject(
        (p("hw-peripherals")["hardwareTripCapability"] == "present"
            && !crate::platforms::for_project(project).is_some_and(|p| p.supports("hardwareTrip")))
            || !array(&p("hw-peripherals")["tripPaths"]).is_empty(),
        "hw-peripherals.tripPaths",
        "外部硬件保护输入尚未接入, 请勿将配置视为已生效",
    );
    reject(
        p("hw-drivers")["gateDriverModel"] != "discrete"
            && !crate::generator::gate_driver::is_drv8353(project),
        "hw-drivers.gateDriverModel",
        "所选栅极驱动尚未实现寄存器配置",
    );
    reject(
        !matches!(text(&p("app-sdo")["commitStrategy"]), "" | "unselected"),
        "app-sdo.commitStrategy",
        "固件掉电存储尚未实现; 当前仅支持电脑端校准备份",
    );
    for key in ["motionCalibrationKiB", "parametersKiB", "runtimeRecordsKiB"] {
        reject(
            p("app-sdo")[key].as_f64().is_some_and(|n| n > 0.0),
            &format!("app-sdo.{key}"),
            "存储流程尚未实现; 预留 Flash 不会自动保存数据",
        );
    }
    reject(
        p("app-scheduler")["scheduler"] != "cooperative"
            || p("app-scheduler")["schedulingAlgorithm"] != "fixed_priority",
        "app-scheduler.scheduler",
        "当前固件使用固定 ADC 中断与后台轮询, 不支持更换调度器",
    );
    for task in array(&project["design"]["schedule"]["tasks"]) {
        let expected = match text(&task["id"]) {
            "current" => json!([
                "current",
                0,
                null,
                [
                    "peripherals.sample",
                    "feedback.step",
                    "modulation.transform",
                    "observer.step",
                    "friction.step",
                    "control.step",
                    "current.step",
                    "modulation.update",
                    "peripherals.apply"
                ]
            ]),
            "control" => json!([
                "control",
                task["priority"],
                task["frequencyHz"],
                ["state_machine.step", "motion.step"]
            ]),
            "communication" => json!([
                "periodic",
                task["priority"],
                task["frequencyHz"],
                ["commands.step"]
            ]),
            "calibration" => json!([
                "periodic",
                task["priority"],
                task["frequencyHz"],
                ["zeroing.step"]
            ]),
            "diagnostics" => json!([
                "diagnostics",
                task["priority"],
                task["frequencyHz"],
                ["diagnostics.step"]
            ]),
            crate::schedule::TEMPERATURE_TASK | crate::schedule::SOUND_TASK => {
                json!(["periodic", task["priority"], task["frequencyHz"], []])
            }
            _ => Value::Null,
        };
        reject(
            expected.is_null()
                || (task["id"] != "current"
                    && task["priority"]
                        .as_u64()
                        .is_none_or(|value| !(1..=15).contains(&value)))
                || !task["budgetUs"].is_null()
                || json!([
                    task["trigger"],
                    task["priority"],
                    task["frequencyHz"],
                    task["entries"]
                ]) != expected,
            "design.schedule",
            "任务入口和触发方式需使用内置配置; 后台任务优先级应为 1~15, 预算暂不支持自定义",
        );
    }
    let ipc = &project["execution"]["ipc"];
    reject(
        !crate::generator::core_deployment::CoreDeployment::requested(project)
            && (["transport", "notification", "cachePolicy"]
                .iter()
                .any(|k| !matches!(text(&ipc[*k]), "" | "unselected"))
                || !ipc["sharedAddress"].is_null()
                || !ipc["sharedSizeKiB"].is_null()),
        "execution.ipc",
        "当前板卡使用固定共享邮箱, 不支持自定义 IPC 布局",
    );
    let calibration = &project["instances"]["algo-calibration"];
    reject(
        calibration["enabled"] == true
            && calibration["runtimeEnabled"] == true
            && array(&calibration["parameters"]["enabledProcedures"])
                .iter()
                .any(|v| {
                    v != "electrical_zero"
                        && v != "motor_encoder_nonlinear"
                        && v != "friction"
                        && v != "harmonic_reducer_torque_ripple"
                }),
        "algo-calibration.enabledProcedures",
        "当前固件支持电角度零位, 弓望标定, 摩擦与齿槽辨识和谐波减速机力矩倍频辨识",
    );
    reject(
        calibration["enabled"] == true
            && calibration["runtimeEnabled"] == true
            && array(&calibration["parameters"]["enabledProcedures"])
                .iter()
                .any(|v| v == "motor_encoder_nonlinear")
            && project["instances"]["hw-drivers"]["parameters"]["motorEncoderVendor"] != "gongwang",
        "algo-calibration.enabledProcedures",
        "弓望标定需要配置弓望编码器驱动",
    );
    reject(
        project["instances"]["app-state"]["enabled"] != true
            || p("app-state")["stateMachine"] != "cia402",
        "app-state.stateMachine",
        if ethercat_enabled(project) {
            "EtherCAT 固件需要 CiA 402 状态机"
        } else {
            "请选择驱动状态机 (CiA 402)"
        },
    );
    result
}
