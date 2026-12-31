pub(crate) mod flux;
pub(crate) mod library;
pub mod policy;
pub(crate) mod runtime_sdo;
pub(crate) mod sliding;
pub mod torque;
pub mod torque_control;

use crate::generator::foc_library::Library;
use crate::generator::{array, text, write, write_json};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const TARGET: &str = "foc-v1";
pub fn is_target(project: &Value) -> bool {
    project["build"]["firmwareTarget"] == TARGET
}
pub fn locate(workspace: &Path, assets: &Path) -> PathBuf {
    let configured = crate::paths::resolve_codebase(workspace);
    if configured.join("library.json").is_file() {
        return configured;
    }
    let bundled = assets.join("slave");
    if bundled.join("library.json").is_file() {
        return bundled;
    }
    if assets.join("library.json").is_file() {
        return assets.to_path_buf();
    }
    configured
}
pub fn library_identity(root: &Path) -> Result<Value, String> {
    Ok(Library::open(root)?.identity.clone())
}
pub fn module_source(root: &Path, id: &str) -> Result<Value, String> {
    let library = Library::open(root)?;
    let page = crate::module_layout::page_for_module(id).filter(|p| p.id == id);
    let files: Vec<_> = array(&library.manifest["files"])
        .iter()
        .filter(|file| {
            let owner = text(&file["moduleId"]);
            owner == id || page.is_some_and(|p| p.owns(owner))
        })
        .cloned()
        .collect();
    if files.is_empty() {
        return Err(crate::terminal::tr_format!(
            "No firmware sources found for module {id}",
            "代码库中没有 {id} 的源码文件"
        ));
    }
    let has_c = files.iter().any(|file| text(&file["path"]).ends_with(".c"));
    let selected: Vec<_> = files
        .iter()
        .filter(|file| text(&file["path"]).ends_with(if has_c { ".c" } else { ".h" }))
        .collect();
    let mut content = Vec::new();
    let mut sources = Vec::new();
    for file in &selected {
        let path = library.path(text(&file["path"]))?;
        content.push(std::fs::read_to_string(&path).map_err(|error| error.to_string())?);
        sources.push(file["path"].clone());
    }
    let first = selected[0];
    Ok(
        json!({"filename":Path::new(text(&first["path"])).file_name().and_then(|name|name.to_str()),"kind":"implementation-template","content":content.join("\n"),"moduleId":id,"layer":first["layer"],"path":first["path"],"sources":sources,"files":files,"libraryVersion":library.identity["version"],"codeLibrary":library.identity,"implemented":true}),
    )
}
fn problem(path: &str, message: impl Into<String>) -> Value {
    let module = path.split('.').next().unwrap_or("project");
    let title = if path == "library" {
        crate::terminal::tr("Firmware library error", "源码库检查失败")
    } else {
        crate::terminal::tr("Invalid FOC configuration", "FOC 配置检查失败")
    };
    json!({"id":format!("foc-{path}"),"code":"foc-configuration","level":"error","title":title,"message":message.into(),"path":path,"moduleId":module,"paramKey":path.split('.').nth(1).unwrap_or("")})
}
fn number(
    value: &Value,
    path: &str,
    min: f64,
    max: f64,
    exclusive: bool,
    errors: &mut Vec<Value>,
) -> f64 {
    let number = value.as_f64().unwrap_or(f64::NAN);
    if !number.is_finite()
        || !(number as f32).is_finite()
        || number < min
        || number > max
        || exclusive && number <= min
        || number > 0.0 && (number as f32) == 0.0
    {
        errors.push(problem(
            path,
            crate::core_diagnostics::number_requirement(path, min, max, exclusive, false),
        ));
        0.0
    } else {
        number
    }
}
fn integer(value: f64, path: &str, max: f64, errors: &mut Vec<Value>) -> u32 {
    if !value.is_finite() || value < 1.0 || value > max || value.fract() != 0.0 {
        errors.push(problem(
            path,
            crate::terminal::tr_format!(
                "{path} must be an integer from 1 to {max}",
                "{path} 必须能表示为 1–{max} 的整数"
            ),
        ));
        0
    } else {
        value as u32
    }
}
pub fn direct_fault_supported(project: &Value, fault: &Value) -> bool {
    is_target(project)
        && (crate::firmware_policy::fault_mask(text(&fault["detection"]["kind"])).is_some()
            || crate::deployment::calibration_faults::reason(text(&fault["detection"]["kind"]))
                .is_some())
        && crate::firmware_policy::fault_availability(project, text(&fault["detection"]["kind"]))
            .is_none()
        && matches!(
            text(&fault["action"]),
            "stop" | "brake" | "warning" | "none"
        )
        && fault["latched"].is_boolean()
        && (!crate::firmware_policy::manual_recovery_required(text(&fault["detection"]["kind"]))
            || fault["latched"] == true)
        && ((fault["latched"] == true
            && matches!(text(&fault["recovery"]), "command" | "power_cycle"))
            || (fault["latched"] == false && fault["recovery"] == "automatic"))
}
pub(crate) fn configuration(project: &Value) -> Result<Value, Vec<Value>> {
    let mut errors = Vec::new();
    let params = |id: &str| &project["instances"][id]["parameters"];

    for (index, fault) in array(&project["design"]["faults"]).iter().enumerate() {
        if !direct_fault_supported(project, fault) {
            let kind = text(&fault["detection"]["kind"]);
            let message =
                if let Some(reason) = crate::firmware_policy::fault_availability(project, kind) {
                    reason
                } else if crate::firmware_policy::manual_recovery_required(kind)
                    && (fault["recovery"] == "automatic" || fault["latched"] != true)
                {
                    crate::terminal::tr(
                        "This fault requires manual recovery or a restart.",
                        "此故障仅支持手动恢复或重启恢复",
                    )
                } else {
                    crate::terminal::tr(
                        "Check the fault type, disable action and recovery mode.",
                        "故障设置无效, 请检查类型, 失能动作和恢复方式",
                    )
                };
            errors.push(problem(&format!("design.faults.{index}"), message));
        }
    }
    let capabilities = crate::model_validation::foc_capabilities(project);
    errors.extend(array(&capabilities["issues"]).to_vec());
    let velocity = capabilities["velocity"]["required"] == true;
    let control = velocity
        || array(&params("algo-control")["controlLoops"])
            .iter()
            .any(|mode| mode == "torque")
        || array(&params("app-state")["cia402Modes"])
            .iter()
            .any(|mode| matches!(text(mode), "pt" | "if" | "vf"));
    let control_modules: Vec<_> = [
        "app-scheduler",
        "algo-current",
        "algo-modulation",
        "algo-calibration",
        "app-fault",
        "app-state",
    ]
    .into_iter()
    .chain(if control {
        vec!["algo-control"]
    } else {
        vec![]
    })
    .collect();
    let assigned: BTreeSet<_> = control_modules
        .iter()
        .map(|id| text(&project["execution"]["assignments"][*id]))
        .filter(|core| !core.is_empty())
        .collect();
    let distributed = crate::generator::core_deployment::CoreDeployment::requested(project);
    if distributed
        && let Err(error) = crate::generator::core_deployment::CoreDeployment::parse(project)
    {
        errors.push(problem("execution", &error));
    }
    if !distributed && let Some(core) = assigned.first() {
        for module in ["app-state", "algo-compensator", "app-sdo"] {
            let owner = text(&project["execution"]["assignments"][module]);
            if !owner.is_empty() && owner != *core {
                errors.push(problem(
                    &format!("execution.assignments.{module}"),
                    crate::terminal::tr(
                        "Assign this module to the same core as the control loop.",
                        "此模块被控制链直接调用, 必须与控制链位于同一内核",
                    ),
                ));
            }
        }
    }
    if !distributed && assigned.len() > 1 {
        errors.push(problem("execution.assignments",crate::terminal::tr("Assign FOC, modulation, current control and active PLL or velocity loops to the same core.", "FOC 运行, 调制, 电流环及已启用的 PLL/速度环必须位于同一个控制核; 尚未实现跨核控制链")));
    }
    if !assigned.is_empty()
        && control_modules
            .iter()
            .any(|id| text(&project["execution"]["assignments"][*id]).is_empty())
    {
        errors.push(problem(
            "execution.assignments",
            crate::terminal::tr(
                "Assign every control module to the same core.",
                "请明确 FOC 整个控制链的同一内核归属, 不能混用未分配与已分配模块",
            ),
        ));
    }
    for module in [
        "hw-peripherals",
        "algo-current",
        "algo-modulation",
        "app-scheduler",
        "app-fault",
    ] {
        if project["instances"][module]["enabled"] != true
            || project["instances"][module]["runtimeEnabled"] != true
        {
            errors.push(problem(
                &format!("{module}.enabled"),
                crate::terminal::tr(
                    "Enable this module for both compilation and execution.",
                    "最小 FOC 需要该模块编译并运行",
                ),
            ));
        }
    }
    let board = params("hw-peripherals");
    let current = params("algo-current");
    let modulation = params("algo-modulation");
    let fault_parameters = params("app-fault");
    let actuator = crate::model::active_equipment(project, "actuators");
    let torque_curve = match crate::actuator::enabled_torque_curve(actuator) {
        Ok(points) => points,
        Err(error) => {
            errors.push(problem("actuator.torqueCalibration", error));
            Vec::new()
        }
    };
    let stall_curve = match crate::actuator::stall_curve(actuator) {
        Ok(points) => points,
        Err(error) => {
            errors.push(problem("actuator.stallCurve", error));
            Vec::new()
        }
    };
    let driver = crate::model::active_equipment(project, "drivers");
    let motor = &actuator["motor"];
    let pwm = number(
        &board["pwmHz"],
        "hw-peripherals.pwmHz",
        0.0,
        1e6,
        true,
        &mut errors,
    );
    let trigger_divider = crate::generator::timing::adc_trigger_divider(project);
    let sample_period = integer(
        crate::generator::schedule::period_microseconds(pwm / f64::from(trigger_divider)),
        "hw-peripherals.pwmHz",
        1e6,
        &mut errors,
    );
    let total_divider = integer(
        board["currentLoopDivider"].as_f64().unwrap_or(0.0),
        "hw-peripherals.currentLoopDivider",
        65536.0,
        &mut errors,
    );
    let divider = total_divider / trigger_divider;
    let current_hz = if total_divider > 0 {
        pwm / f64::from(total_divider)
    } else {
        0.0
    };
    let bandwidth = number(
        &current["bandwidthHz"],
        "algo-current.bandwidthHz",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if bandwidth >= current_hz / 2.0 {
        errors.push(problem(
            "algo-current.bandwidthHz",
            crate::terminal::tr(
                "Current loop bandwidth must be below half the actual current loop sample rate.",
                "电流环带宽必须低于实际电流环采样频率的一半",
            ),
        ));
    }
    let feedforward = current["decoupling"] == true;
    let deadtime_compensation = if current["deadtimeCompensation"].is_null() {
        0.55
    } else {
        number(
            &current["deadtimeCompensation"],
            "algo-current.deadtimeCompensation",
            0.0,
            2.0,
            false,
            &mut errors,
        )
    };
    let flux = if feedforward {
        number(
            &motor["fluxWb"],
            "actuator.motor.fluxWb",
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        )
    } else {
        motor["fluxWb"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0 && *v <= f32::MAX as f64)
            .unwrap_or(0.0)
    };
    let resistance = number(
        &motor["resistanceOhm"],
        "actuator.motor.resistanceOhm",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let ld = number(
        &motor["inductanceDH"],
        "actuator.motor.inductanceDH",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let lq = number(
        &motor["inductanceQH"],
        "actuator.motor.inductanceQH",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let omega = 2.0 * std::f64::consts::PI * bandwidth;
    let kp_d = if ld > 0.0 && bandwidth > 0.0 {
        number(
            &json!(omega * ld),
            "algo-current.bandwidthHz",
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        )
    } else {
        0.0
    };
    let kp_q = if lq > 0.0 && bandwidth > 0.0 {
        number(
            &json!(omega * lq),
            "algo-current.bandwidthHz",
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        )
    } else {
        0.0
    };
    let ki = if resistance > 0.0 && bandwidth > 0.0 {
        number(
            &json!(omega * resistance),
            "algo-current.bandwidthHz",
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        )
    } else {
        0.0
    };
    let tolerance = number(
        &fault_parameters["adcOffsetTolerancePercent"],
        "app-fault.adcOffsetTolerancePercent",
        0.0,
        49.0,
        false,
        &mut errors,
    ) / 100.0;
    let adc_reference = number(
        &board["adcReferenceV"],
        "hw-peripherals.adcReferenceV",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let mut indexed: Vec<_> = array(&board["resources"])
        .iter()
        .filter(|resource| resource["kind"] == "adc" && resource["preset"] == "phase-current")
        .enumerate()
        .map(|(index, resource)| {
            (
                crate::configuration::phase_current_role(resource, index),
                resource,
            )
        })
        .collect();
    indexed.sort_by_key(|(role, _)| *role);
    let currents: Vec<_> = indexed.into_iter().map(|(_, resource)| resource).collect();
    if currents.len() != 3 {
        errors.push(problem(
            "hw-peripherals.resources",
            crate::terminal::tr(
                "Configure three synchronous phase current channels.",
                "最小 FOC 当前需要明确配置三个同时采集的相电流通道; 其他重构拓扑尚未接入",
            ),
        ));
    }
    let mut scales = Vec::new();
    for resource in currents {
        let path = format!(
            "hw-peripherals.resources.{}.settings.currentGain",
            text(&resource["id"])
        );
        let gain = number(
            &resource["settings"]["currentGain"],
            &path,
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        );
        let scale = if gain > 0.0 {
            adc_reference / gain
        } else {
            0.0
        };
        scales.push(number(
            &json!(scale),
            &path,
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        ));
    }
    let motor_limit = number(
        &motor["maxCurrentA"],
        "actuator.motor.maxCurrentA",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let driver_limit = number(
        &driver["maxCurrentA"],
        "driver.maxCurrentA",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let rail = crate::firmware_policy::resolve(project)
        .ok()
        .and_then(|p| p["adcRailPercent"].as_f64())
        .unwrap_or(0.2)
        * 0.01;
    if tolerance >= 0.5 - rail {
        errors.push(problem(
            "firmwarePolicy.adcRailPercent",
            crate::terminal::tr(
                "ADC limits and offset tolerance leave no usable measurement range.",
                "ADC 量程边界与零偏容差没有留下有效测量范围",
            ),
        ));
    }
    let measured_limit = scales
        .iter()
        .map(|scale| scale * (0.5 - tolerance - rail))
        .fold(f64::INFINITY, f64::min);
    let limit = number(
        &json!(motor_limit.min(driver_limit).min(measured_limit)),
        "driver.maxCurrentA",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if !torque_curve.is_empty() && limit > 0.0 {
        for current in [-limit, limit] {
            let torque = crate::actuator::torque_at_current(&torque_curve, current) as f32;
            if !torque.is_finite() || torque == 0.0 {
                errors.push(problem(
                    "actuator.torqueCalibration",
                    crate::terminal::tr(
                        "Calibration scale exceeds the firmware numeric range.",
                        "标定比例超出固件数值范围",
                    ),
                ));
                break;
            }
        }
    }
    let voltage_threshold = |kind: &str, fallback: &Value| {
        array(&project["design"]["faults"])
            .iter()
            .find(|f| f["detection"]["kind"] == kind)
            .and_then(|f| f["detection"].get("thresholdV"))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| fallback.clone())
    };
    let bus_min = number(
        &voltage_threshold("bus_undervoltage", &driver["busVoltageMinV"]),
        "driver.busVoltageMinV",
        0.0,
        f32::MAX as f64,
        false,
        &mut errors,
    );
    let bus_max = number(
        &voltage_threshold("bus_overvoltage", &driver["busVoltageMaxV"]),
        "driver.busVoltageMaxV",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if bus_max as f32 <= bus_min as f32 {
        errors.push(problem(
            "driver.busVoltageMaxV",
            crate::terminal::tr(
                "Maximum DC bus voltage must exceed the minimum at firmware precision.",
                "驱动器最高母线电压必须在固件数值精度下大于最低母线电压",
            ),
        ));
    }
    let pole_pairs = number(
        &motor["polePairs"],
        "actuator.motor.polePairs",
        0.0,
        65535.0,
        true,
        &mut errors,
    );
    if pole_pairs.fract() != 0.0 {
        errors.push(problem(
            "actuator.motor.polePairs",
            crate::terminal::tr(
                "Motor pole pairs must be an integer.",
                "电机极对数必须为整数",
            ),
        ));
    }
    let ratio = number(
        &actuator["reducer"]["ratio"],
        "actuator.reducer.ratio",
        1.0,
        f32::MAX as f64,
        false,
        &mut errors,
    );
    let calibration_current =
        if crate::deployment::calibration_faults::procedure_enabled(project, "electrical_zero") {
            let current = number(
                &params("algo-calibration")["electricalZeroCurrentA"],
                "algo-calibration.electricalZeroCurrentA",
                0.0,
                f32::MAX as f64,
                true,
                &mut errors,
            );
            if current > limit {
                errors.push(problem(
                    "algo-calibration.electricalZeroCurrentA",
                    crate::terminal::tr(
                        "Calibration current exceeds the motor, driver or ADC limit.",
                        "校准电流不能超过当前电机, 驱动器与 ADC 测量范围的共同边界",
                    ),
                ));
            }
            current
        } else {
            params("algo-calibration")["electricalZeroCurrentA"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0 && *v <= limit)
                .unwrap_or_else(|| 1.0f64.min(limit))
        };
    let source = text(&params("algo-current")["angleSource"]);
    let sensorless_source = matches!(source, "flux" | "smo");
    if !matches!(source, "encoder" | "flux" | "smo") {
        errors.push(problem(
            "algo-current.angleSource",
            crate::terminal::tr(
                "Select encoder or sensorless commutation.",
                "请选择有感或无感电角度源",
            ),
        ));
    }
    if source == "encoder"
        && !crate::model_validation::algorithm_signal_available(project, "sensor.motor_angle")
    {
        errors.push(problem(
            "algo-current.angleSource",
            crate::terminal::tr(
                "Configure and enable the motor encoder for encoder commutation.",
                "编码器换相需要已配置并运行的电机机械角编码器输入",
            ),
        ));
    }
    if sensorless_source && crate::sensorless::selection(project) != source {
        errors.push(problem(
            "algo-current.angleSource",
            crate::terminal::tr(
                "Enable the selected sensorless observer.",
                "无感换相需要启用对应的磁链或滑模观测器",
            ),
        ));
    }
    let duty_min = number(
        &modulation["dutyMin"],
        "algo-modulation.dutyMin",
        0.0,
        1.0,
        false,
        &mut errors,
    );
    let duty_min = crate::generator::stm32_board::minimum_duty(project, duty_min);
    let max_duty = number(
        &modulation["dutyMax"],
        "algo-modulation.dutyMax",
        0.0,
        1.0,
        false,
        &mut errors,
    );
    if duty_min as f32 >= max_duty as f32 {
        errors.push(problem(
            "algo-modulation.dutyMax",
            crate::terminal::tr(
                "Maximum duty cycle must exceed minimum duty cycle at firmware precision.",
                "最大占空比必须在固件数值精度下大于最小占空比",
            ),
        ));
    }
    if !matches!(text(&modulation["method"]), "svpwm" | "spwm") {
        errors.push(problem(
            "algo-modulation.method",
            crate::terminal::tr(
                "Select SVPWM or SPWM modulation.",
                "请选择已实现的 SVPWM 或 SPWM 调制",
            ),
        ));
    }
    let offset_samples = match crate::generator::timing::adc_offset_samples(project) {
        Ok(count) => count,
        Err(error) => {
            errors.push(problem("hw-peripherals.adcOffsetDurationMs", error));
            0
        }
    };
    let modulation_method = if text(&modulation["method"]) == "spwm" {
        1u32
    } else {
        0u32
    };
    let mut config = json!({"current":{"kp_d":kp_d,"kp_q":kp_q,"ki":ki,"current_limit_a":limit,"feedforward":feedforward,"deadtime_compensation":deadtime_compensation,"resistance_ohm":resistance,"inductance_d_h":ld,"inductance_q_h":lq,"flux_wb":flux},"modulation":{"duty_min":duty_min,"duty_max":max_duty,"method":modulation_method},"adc_current_scale_a":scales,"adc_offset_tolerance":tolerance,"offset_samples":offset_samples,"sample_period_us":sample_period,"current_divider":divider,"bus_min_v":bus_min,"bus_max_v":bus_max,"pole_pairs":pole_pairs,"ratio":ratio,"calibration_current_a":calibration_current,"bus_protection_enabled":false,"phase_current_protection_enabled":false,"angle_source":if source=="encoder"{1}else{2}});
    let deadtime_ns = params("hw-peripherals")["deadtimeNs"]
        .as_f64()
        .unwrap_or(0.0);
    let pwm_hz_val = params("hw-peripherals")["pwmHz"].as_f64().unwrap_or(0.0);
    let deadtime_fraction = if deadtime_ns.is_finite()
        && deadtime_ns > 0.0
        && pwm_hz_val.is_finite()
        && pwm_hz_val > 0.0
    {
        (deadtime_ns * 1e-9 * pwm_hz_val).min(0.1)
    } else {
        0.0
    };
    config["deadtime_fraction"] = json!(deadtime_fraction);
    config["terminal_rc_s"] = json!(0.0);
    config["actuator_peak_current_a"] = json!(motor_limit);
    if pwm_hz_val.is_finite() && pwm_hz_val > 0.0 {
        config["board_pwm_hz"] = json!(pwm_hz_val.round() as u32);
    }
    if deadtime_ns.is_finite() && deadtime_ns >= 0.0 {
        config["board_deadtime_ns"] = json!(deadtime_ns.round() as u32);
    }
    config["board_adc_trigger_divider"] = json!(trigger_divider);
    if let Some(bits) = driver["adcBits"]
        .as_u64()
        .or_else(|| board["adcBits"].as_u64())
        .filter(|&b| b > 0)
    {
        config["board_adc_bits"] = json!(bits as u32);
    }
    if let Some(bus_v) = driver["busVoltageV"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        config["board_bus_nominal_v"] = json!(bus_v);
    }
    if let Some(term_s) = driver["terminalVoltageScale"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        config["board_terminal_scale"] = json!(term_s);
    }
    let current_cal_child =
        array(&project["instances"]["algo-compensator"]["parameters"]["children"])
            .iter()
            .find(|child| child["type"] == "current_calibration");
    let offset_pwm_enabled = current_cal_child
        .and_then(|c| c["parameters"]["pwmEnabled"].as_bool())
        .unwrap_or(false);
    let offset_pwm_duty_pct = current_cal_child
        .and_then(|c| c["parameters"]["pwmDutyPercent"].as_f64())
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
        .unwrap_or(50.0);
    config["offset_pwm_enabled"] = json!(offset_pwm_enabled);
    config["offset_pwm_duty"] = json!(offset_pwm_duty_pct * 0.01);
    config["profiling_enabled"] =
        json!(project["instances"]["app-scheduler"]["parameters"]["profilingEnabled"] == true);
    config["event_log_enabled"] =
        json!(project["instances"]["app-scheduler"]["parameters"]["eventLogEnabled"] == true);
    let canfd_on = crate::generator::foc_policy::canfd_enabled(project);
    config["canfd_enabled"] = json!(canfd_on);
    if canfd_on {
        config["canfd_node_id"] = json!(
            project["design"]["protocol"]["nodeId"]
                .as_u64()
                .filter(|id| (1..=31).contains(id))
                .unwrap_or(1) as u32
        );
        config["canfd_nominal_bps"] = json!(
            project["design"]["protocol"]["bitrate"]
                .as_u64()
                .filter(|b| matches!(*b, 500_000 | 1_000_000))
                .unwrap_or(1_000_000) as u32
        );
        config["canfd_data_bps"] = json!(
            project["design"]["protocol"]["dataBitrate"]
                .as_u64()
                .filter(|b| matches!(*b, 1_000_000 | 2_000_000 | 4_000_000 | 5_000_000))
                .unwrap_or(4_000_000) as u32
        );
    }
    if !distributed {
        let drv_p = params("hw-drivers");
        if drv_p["encoderCapability"] == "present" {
            let enc_model = match text(&drv_p["motorEncoderVendor"]) {
                "gongwang" | "gw" => Some(1u32),
                "jingang" | "jg" => Some(2u32),
                _ => None,
            };
            if let Some(model) = enc_model {
                config["encoder_model"] = json!(model);
            }
        }
    }
    if !distributed
        && crate::platforms::for_project(project).is_some_and(|p| {
            matches!(
                p.backend,
                crate::platforms::Backend::Stm32h7 | crate::platforms::Backend::Hpm5e
            )
        })
    {
        let backend = crate::platforms::for_project(project).unwrap().backend;
        let adapter = crate::generator::foc_board::inspect(project);
        if backend == crate::platforms::Backend::Stm32h7
            && adapter["parameters"]["terminal_voltage_scale"]
                .as_f64()
                .unwrap_or(0.0)
                > 0.0
        {
            config["terminal_rc_s"] = json!(0.0009524);
        }
        if adapter["parameters"]["temperature_models"][0]
            .as_u64()
            .unwrap_or(0)
            > 0
        {
            config["board_ntc_model"] = adapter["parameters"]["temperature_models"][0].clone();
        }
        config["board_bus_scale"] = adapter["parameters"]["bus_voltage_scale"].clone();
        for (field, key) in [
            ("board_shunt_ohm", "shuntResistanceOhm"),
            ("board_amp_gain", "currentAmplifierGain"),
            ("phase_scale_a", "phaseCurrentScale"),
        ] {
            if driver[key].as_f64().is_some_and(|n| n > 0.) {
                config[field] = driver[key].clone();
            }
        }
        config["motor_ntc_model"] = json!(
            adapter["parameters"]["temperature_models"][1]
                .as_u64()
                .unwrap_or(0) as u32
        );
        if let Some(divider) = adapter["parameters"]["temperature_divider_ohm"][1]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 1.0)
        {
            config["motor_ntc_divider_ohm"] = json!(divider);
        }
        if params("hw-drivers")["encoderCapability"] == "present"
            && adapter["encoderBaud"].as_u64().unwrap_or(0) > 0
        {
            config["encoder_baud"] = adapter["encoderBaud"].clone();
            let bits_from_counts = |counts: u64| -> Option<u32> {
                (counts >= 2 && counts.is_power_of_two())
                    .then(|| counts.trailing_zeros())
                    .filter(|b| (1..=24).contains(b))
            };
            if let Some(bits) = params("hw-drivers")["encoderBits"]
                .as_u64()
                .filter(|b| (1..=24).contains(b))
                .map(|b| b as u32)
                .or_else(|| {
                    adapter["encoder"]["motor_counts_per_rev"]
                        .as_u64()
                        .and_then(bits_from_counts)
                })
            {
                config["encoder_motor_bits"] = json!(bits);
            }
            if adapter["encoder"]["output_offset"].as_u64().unwrap_or(0) > 0
                && let Some(bits) = params("hw-drivers")["outputEncoderBits"]
                    .as_u64()
                    .filter(|b| (1..=24).contains(b))
                    .map(|b| b as u32)
                    .or_else(|| {
                        adapter["encoder"]["output_counts_per_rev"]
                            .as_u64()
                            .and_then(bits_from_counts)
                    })
            {
                config["encoder_output_bits"] = json!(bits);
            }
            for key in [
                "motor_fresh_timeout_us",
                "output_fresh_timeout_us",
                "checksum_failure_us",
            ] {
                config[key] = adapter["encoder"][key].clone();
            }
        }
        let sensor = &adapter["torque"];
        if sensor["enabled"] == true {
            config["torque_sensor_baud"] = sensor["uart"]["baud"].clone();
            config["torque_fresh_us"] = sensor["sensor"]["fresh_us"].clone();
            config["torque_checksum_us"] = sensor["sensor"]["checksum_failure_us"].clone();
            if matches!(sensor["sensor"]["model"].as_u64(), Some(1..=3)) {
                config["torque_sensor_model"] = sensor["sensor"]["model"].clone();
            }
        }
        if backend == crate::platforms::Backend::Hpm5e && crate::neo_pins::is_yita(project) {
            config["board_hardware_profile"] = json!(1u32);
            let ap = &adapter["parameters"];
            let mut pwm_pins = [0u32; 6];
            for i in 0..6usize {
                if let (Some(port), Some(pin)) =
                    (ap["pwm_ports"][i].as_u64(), ap["pwm_pins"][i].as_u64())
                    && port > 0
                {
                    pwm_pins[i] = ((port as u32) << 5) | (pin as u32);
                }
            }
            if pwm_pins[0] > 0 {
                config["board_pwm_timer"] = json!(0u32);
                config["board_pwm_pins"] = json!(pwm_pins);
            }
            let mut adc_pins = [0u32; 6];
            for i in 0..6usize {
                if let (Some(ch), Some(port), Some(pin)) = (
                    ap["adc_channels"][i].as_u64(),
                    ap["adc_ports"][i].as_u64(),
                    ap["adc_pins"][i].as_u64(),
                ) && port > 0
                {
                    adc_pins[i] = crate::neo_pins::encode_hpm_adc(ch as u8, port as u8, pin as u8);
                }
            }
            config["board_adc_pins"] = json!(adc_pins);
            let drv_p = params("hw-drivers");
            if let Some(gate_pin) = drv_p["gateDriverEnablePin"]
                .as_str()
                .and_then(crate::neo_pins::encode_hpm_pin)
            {
                config["gate_driver_configurable"] = json!(true);
                config["gate_driver_model"] = json!(0u32);
                config["gate_driver_enable_pin"] = json!(gate_pin);
                config["gate_driver_enable_level"] =
                    json!(if drv_p["gateDriverEnableLevel"] == "high" {
                        1u32
                    } else {
                        0u32
                    });
            }
            let resources_list = array(&params("hw-peripherals")["resources"]);
            let enc_res_id = drv_p["motorEncoderResource"].as_str().unwrap_or("");
            if drv_p["encoderCapability"] == "present"
                && let Some(uart) = resources_list
                    .iter()
                    .find(|r| {
                        r["kind"] == "uart"
                            && !enc_res_id.is_empty()
                            && r["id"].as_str() == Some(enc_res_id)
                            && matches!(r["instance"].as_str(), Some("UART0" | "UART4"))
                    })
                    .or_else(|| {
                        resources_list.iter().find(|r| {
                            r["kind"] == "uart"
                                && matches!(r["instance"].as_str(), Some("UART0" | "UART4"))
                        })
                    })
                && let (Some(tx), Some(rx), Some(de)) = (
                    uart["pins"]["TX"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_hpm_pin),
                    uart["pins"]["RX"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_hpm_pin),
                    uart["pins"]["DE"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_hpm_pin),
                )
            {
                let inst = if uart["instance"] == "UART4" {
                    4u32
                } else {
                    0u32
                };
                config["encoder_uart_instance"] = json!(inst);
                config["encoder_uart_tx"] = json!(tx);
                config["encoder_uart_rx"] = json!(rx);
                config["encoder_uart_de"] = json!(de);
            }
        } else if crate::neo_pins::supported(project) {
            let ap = &adapter["parameters"];
            let mut pwm_pins = [0u32; 6];
            for i in 0..6usize {
                if let (Some(port), Some(pin)) =
                    (ap["pwm_ports"][i].as_u64(), ap["pwm_pins"][i].as_u64())
                    && port > 0
                {
                    pwm_pins[i] = ((port as u32) << 4) | (pin as u32);
                }
            }
            if pwm_pins[0] > 0 {
                config["board_pwm_timer"] = ap["pwm_timer"].clone();
                config["board_pwm_pins"] = json!(pwm_pins);
            }
            let mut adc_pins = [0u32; 6];
            for i in 0..6usize {
                if i >= 4 && ap["temperature_models"][i - 4].as_u64().unwrap_or(0) == 0 {
                    continue;
                }
                if let (Some(ch), Some(port), Some(pin)) = (
                    ap["adc_channels"][i].as_u64(),
                    ap["adc_ports"][i].as_u64(),
                    ap["adc_pins"][i].as_u64(),
                ) && port > 0
                {
                    adc_pins[i] = crate::neo_pins::encode_adc(ch as u8, port as u8, pin as u8);
                }
            }
            config["board_adc_pins"] = json!(adc_pins);
            let mut term_pins = [0u32; 3];
            if ap["terminal_voltage_scale"].as_f64().unwrap_or(0.0) > 0.0 {
                for i in 0..3usize {
                    if let (Some(ch), Some(port), Some(pin)) = (
                        ap["terminal_adc_channels"][i].as_u64(),
                        ap["terminal_adc_ports"][i].as_u64(),
                        ap["terminal_adc_pins"][i].as_u64(),
                    ) && port > 0
                    {
                        term_pins[i] = crate::neo_pins::encode_adc(ch as u8, port as u8, pin as u8);
                    }
                }
            }
            config["board_terminal_adc_pins"] = json!(term_pins);
            let drv_p = params("hw-drivers");
            if let Some(gate_pin) = drv_p["gateDriverEnablePin"]
                .as_str()
                .and_then(crate::neo_pins::encode_pin)
            {
                let (sck, nss, mosi, miso) =
                    crate::generator::gate_driver::default_neo_spi_pins(project);
                config["gate_driver_configurable"] = json!(true);
                config["gate_driver_model"] =
                    json!(if crate::generator::gate_driver::is_drv8353(project) {
                        1u32
                    } else {
                        0u32
                    });
                config["gate_driver_enable_pin"] = json!(gate_pin);
                config["gate_driver_enable_level"] =
                    json!(if drv_p["gateDriverEnableLevel"] == "high" {
                        1u32
                    } else {
                        0u32
                    });
                config["gate_driver_spi_instance"] = json!(2u32);
                config["gate_driver_spi_sck"] = json!(sck);
                config["gate_driver_spi_nss"] = json!(nss);
                config["gate_driver_spi_mosi"] = json!(mosi);
                config["gate_driver_spi_miso"] = json!(miso);
                config["gate_driver_source_high_ma"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverSourceHighMa",
                        crate::generator::gate_driver::DEFAULT_SOURCE_HIGH_MA
                    ));
                config["gate_driver_sink_high_ma"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverSinkHighMa",
                        crate::generator::gate_driver::DEFAULT_SINK_HIGH_MA
                    ));
                config["gate_driver_source_low_ma"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverSourceLowMa",
                        crate::generator::gate_driver::DEFAULT_SOURCE_LOW_MA
                    ));
                config["gate_driver_sink_low_ma"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverSinkLowMa",
                        crate::generator::gate_driver::DEFAULT_SINK_LOW_MA
                    ));
                config["gate_driver_deadtime_ns"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverDeadtimeNs",
                        crate::generator::gate_driver::DEFAULT_DEADTIME_NS
                    ));
                config["gate_driver_vds_mv"] = json!(crate::generator::gate_driver::parameter_u32(
                    drv_p,
                    "gateDriverVdsMv",
                    crate::generator::gate_driver::DEFAULT_VDS_MV
                ));
                config["gate_driver_deglitch_us"] =
                    json!(crate::generator::gate_driver::parameter_u32(
                        drv_p,
                        "gateDriverDeglitchUs",
                        crate::generator::gate_driver::DEFAULT_DEGLITCH_US
                    ));
            }
            let resources_list = array(&params("hw-peripherals")["resources"]);
            let enc_res_id = text(&drv_p["motorEncoderResource"]);
            if drv_p["encoderCapability"] == "present"
                && let Some(uart) = resources_list.iter().find(|r| {
                    (!enc_res_id.is_empty() && r["id"] == enc_res_id)
                        || (enc_res_id.is_empty() && r["instance"] == "USART2")
                })
                && let Some(inst) = match uart["instance"].as_str() {
                    Some("USART2") => Some(2u32),
                    Some("USART3") => Some(3u32),
                    _ => None,
                }
                && let (Some(tx), Some(rx), Some(de)) = (
                    uart["pins"]["TX"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_pin),
                    uart["pins"]["RX"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_pin),
                    uart["pins"]["DE"]
                        .as_str()
                        .and_then(crate::neo_pins::encode_pin),
                )
            {
                config["encoder_uart_instance"] = json!(inst);
                config["encoder_uart_tx"] = json!(tx);
                config["encoder_uart_rx"] = json!(rx);
                config["encoder_uart_de"] = json!(de);
            }
            if sensor["enabled"] == true
                && let (Some(inst), Some(tp), Some(tn), Some(rp), Some(rn), Some(dp), Some(dn)) = (
                    sensor["uart"]["instance"].as_u64(),
                    sensor["uart"]["tx_port"].as_u64(),
                    sensor["uart"]["tx_pin"].as_u64(),
                    sensor["uart"]["rx_port"].as_u64(),
                    sensor["uart"]["rx_pin"].as_u64(),
                    sensor["uart"]["de_port"].as_u64(),
                    sensor["uart"]["de_pin"].as_u64(),
                )
                && inst > 0
                && tp > 0
            {
                config["torque_uart_instance"] = json!(inst as u32);
                config["torque_uart_tx"] = json!(((tp as u32) << 4) | (tn as u32));
                config["torque_uart_rx"] = json!(((rp as u32) << 4) | (rn as u32));
                config["torque_uart_de"] = json!(((dp as u32) << 4) | (dn as u32));
            }
        }
    }
    config["motor_inertia_kg_m2"] = json!(
        motor["inertiaKgM2"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .unwrap_or(0.0)
    );
    config["rated_output_torque_nm"] = json!(
        actuator["reducer"]["ratedOutputTorqueNm"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .unwrap_or(0.0)
    );
    config["max_output_torque_nm"] = json!(
        actuator["reducer"]["maxOutputTorqueNm"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .unwrap_or(0.0)
    );
    for (field, value) in [
        ("actuator_rated_current_a", &motor["ratedCurrentA"]),
        ("motor_rated_velocity_rpm", &motor["ratedVelocityRpm"]),
        ("motor_max_velocity_rpm", &motor["maxVelocityRpm"]),
    ] {
        if value.is_number() {
            config[field] = value.clone();
        }
    }
    if driver["ratedCurrentA"]
        .as_f64()
        .is_some_and(|n| n > 0. && n <= driver_limit)
    {
        config["board_rated_current_a"] = driver["ratedCurrentA"].clone();
    }
    config["board_peak_current_a"] = json!(driver_limit);
    config["torque"] = crate::generator::foc_torque_control::configuration(
        project,
        config["current"]["current_limit_a"].as_f64().unwrap_or(0.0),
        &mut errors,
    );
    let has_output_encoder = project["instances"]["hw-drivers"]["enabled"] == true
        && project["instances"]["hw-drivers"]["runtimeEnabled"] != false
        && params("hw-drivers")["outputEncoderCapability"] == "present";
    config["output_zero_enabled"] = json!(
        has_output_encoder
            && project["instances"]["app-sdo"]["enabled"] == true
            && project["instances"]["app-sdo"]["runtimeEnabled"] != false
            && array(&params("app-sdo")["zeroing"])
                .iter()
                .any(|value| value == "output_zero")
    );
    config["position_offset_rad"] = json!(0.0);
    config["position_output_axis"] = json!(has_output_encoder);
    config["torque_calibration"] = json!({
        "count":torque_curve.len(),
        "current_a":if torque_curve.is_empty(){vec![0.0]}else{torque_curve.iter().map(|p|p.current_a).collect()},
        "torque_nm":if torque_curve.is_empty(){vec![0.0]}else{torque_curve.iter().map(|p|p.torque_nm).collect()}
    });
    config["stall_curve"] = json!({
        "count":stall_curve.len(),
        "current_a":if stall_curve.is_empty(){vec![0.0]}else{stall_curve.iter().map(|p|p.current_a).collect()},
        "duration_s":if stall_curve.is_empty(){vec![0.0]}else{stall_curve.iter().map(|p|p.duration_s).collect()}
    });
    let pd = array(&params("algo-control")["controlLoops"])
        .iter()
        .any(|p| p == "pd");
    config["pd_enabled"] = json!(pd);
    for key in ["pdKp", "pdKd"] {
        config[if key == "pdKp" { "pd_kp" } else { "pd_kd" }] = json!(if pd {
            number(
                &params("algo-control")[key],
                &format!("algo-control.{key}"),
                0.0,
                f32::MAX as f64,
                false,
                &mut errors,
            )
        } else {
            0.0
        });
    }
    let faults = array(&project["design"]["faults"]);
    let mut fault_mask = 0u32;
    let mut seen_core_mask = 0u32;
    let mut calibration_policies = [0u8; rt_shared::drive_error::CAL_REASON_COUNT + 1];
    if let Err(message) = crate::deployment::fault_codes::validate(project) {
        errors.push(problem("design.faults", message));
    }
    let fault_word_bits = crate::deployment::fault_codes::firmware_bit_map(project);
    if fault_word_bits.iter().any(|&v| v != 0) {
        config["fault_word_bits"] = json!(&fault_word_bits[..]);
    }
    for fault in faults {
        let kind = text(&fault["detection"]["kind"]);
        if let Some(reason) = crate::deployment::calibration_faults::reason(kind) {
            if !crate::deployment::calibration_faults::applicable(project, kind) {
                continue;
            }
            let slot = &mut calibration_policies[usize::from(reason.reason)];
            if *slot != 0 {
                errors.push(problem(
                    "design.faults",
                    crate::terminal::tr("Duplicate fault.", "同一故障不能重复添加"),
                ));
            }
            *slot = crate::deployment::calibration_faults::policy(fault);
            continue;
        }
        if let Some(mask) = crate::firmware_policy::fault_mask(kind) {
            if seen_core_mask & mask != 0 {
                errors.push(problem(
                    "design.faults",
                    crate::terminal::tr(
                        "Each fault type can occur only once.",
                        "同一种故障不能重复添加",
                    ),
                ));
            }
            seen_core_mask |= mask;
            if fault["action"].as_str() != Some("none") {
                fault_mask |= mask;
            }
        }
    }
    let sensorless_bit = crate::firmware_policy::SENSORLESS_INTERNAL_MASK;
    fault_mask &= !sensorless_bit;
    if crate::deployment::calibration_faults::sensorless_ready(project, &calibration_policies) {
        fault_mask |= sensorless_bit;
    } else if sensorless_source {
        errors.push(problem(
            "design.faults",
            crate::terminal::tr(
                "Enable required sensorless control faults for sensorless commutation.",
                "无感换相需要启用对应的无感控制故障项",
            ),
        ));
    }
    if calibration_policies.iter().any(|&flags| flags != 0) {
        config["calibration_fault_policy"] = json!(&calibration_policies[..]);
    }
    config["fault_enabled_mask"] = json!(fault_mask);
    config["fault_restart_mask"] = json!(
        faults
            .iter()
            .filter(|f| f["action"].as_str() != Some("none") && f["recovery"] == "power_cycle")
            .fold(0u32, |mask, f| mask
                | crate::firmware_policy::fault_mask(text(
                    &f["detection"]["kind"]
                ))
                .unwrap_or(0))
    );
    config["fault_latched_mask"] = json!(
        faults
            .iter()
            .filter(|f| f["action"].as_str() != Some("none") && f["latched"] == true)
            .fold(0u32, |mask, f| mask
                | crate::firmware_policy::fault_mask(text(
                    &f["detection"]["kind"]
                ))
                .unwrap_or(0))
    );
    for (action, key) in [
        ("warning", "fault_warning_mask"),
        ("brake", "fault_brake_mask"),
    ] {
        config[key] = json!(faults.iter().filter(|f| f["action"] == action).fold(
            0u32,
            |mask, f| mask
                | crate::firmware_policy::fault_mask(text(&f["detection"]["kind"])).unwrap_or(0)
        ));
    }
    let selected = faults.iter().all(|f| !f["detection"].is_null());
    config["selected_fault_policies"] = json!(selected);
    config["bus_protection_enabled"] = json!(faults.iter().any(|f| {
        f["action"].as_str() != Some("none")
            && matches!(
                text(&f["detection"]["kind"]),
                "bus_undervoltage" | "bus_overvoltage"
            )
    }));
    config["offset_fault_enabled"] = json!(false);
    config["phase_loss_enabled"] = json!(false);
    config["electrical_fault_enabled"] = json!(false);
    config["phase_loss_duration_us"] = json!(0);
    config["overvelocity_enabled"] = json!(false);
    config["overvelocity_limit_rad_s"] = json!(0.0);
    config["overvelocity_duration_us"] = json!(0);
    config["oscillation_enabled"] = json!(false);
    config["oscillation_amplitude_a"] = json!(0.0);
    config["oscillation_cycles"] = json!(0);
    config["oscillation_window_us"] = json!(0);
    config["stall_enabled"] = json!(false);
    config["stall_latched"] = json!(false);
    for (kind, enabled, latch) in [
        (
            "phase_current",
            "phase_current_protection_enabled",
            "current_fault_latched",
        ),
        (
            "phase_current_offset",
            "offset_fault_enabled",
            "offset_fault_latched",
        ),
        ("phase_loss", "phase_loss_enabled", "phase_loss_latched"),
        (
            "encoder_electrical_offset",
            "electrical_fault_enabled",
            "electrical_fault_latched",
        ),
        (
            "overvelocity",
            "overvelocity_enabled",
            "overvelocity_latched",
        ),
        (
            "control_oscillation",
            "oscillation_enabled",
            "oscillation_latched",
        ),
        ("stall", "stall_enabled", "stall_latched"),
    ] {
        let entries: Vec<_> = faults
            .iter()
            .filter(|f| f["detection"]["kind"] == kind)
            .collect();
        if entries.len() > 1 {
            errors.push(problem(
                "design.faults",
                crate::terminal::tr_format!("Duplicate fault type {kind}", "{kind} 不允许重复配置"),
            ));
        }
        let active_entry = entries
            .first()
            .copied()
            .filter(|f| f["action"].as_str() != Some("none"));
        config[latch] = json!(active_entry.is_some_and(|f| f["latched"] == true));
        if selected {
            config[enabled] = json!(active_entry.is_some());
        }
        if kind == "stall" && active_entry.is_some() && stall_curve.is_empty() {
            errors.push(problem(
                "actuator.stallCurve",
                crate::terminal::tr(
                    "Add at least one stall current-duration point on the actuator page before enabling stall protection.",
                    "启用堵转保护前, 请在执行器页面填写至少一组堵转电流与时间数据",
                ),
            ));
        }
        if kind == "phase_loss"
            && let Some(fault) = entries.first()
        {
            let duration = number(
                &fault["detection"]["durationMs"],
                "design.faults.phase_loss.durationMs",
                0.0,
                10000.0,
                true,
                &mut errors,
            );
            config["phase_loss_duration_us"] = json!(integer(
                duration * 1000.0,
                "design.faults.phase_loss.durationMs",
                10000000.0,
                &mut errors
            ));
        }
        if kind == "overvelocity"
            && let Some(fault) = entries.first()
        {
            let max_velocity = number(
                &fault["detection"]["maxVelocityRadS"],
                "design.faults.overvelocity.maxVelocityRadS",
                0.1,
                10000.0,
                false,
                &mut errors,
            );
            let duration = number(
                &fault["detection"]["durationMs"],
                "design.faults.overvelocity.durationMs",
                1.0,
                10000.0,
                false,
                &mut errors,
            );
            config["overvelocity_limit_rad_s"] = json!(max_velocity);
            config["overvelocity_duration_us"] = json!(integer(
                duration * 1000.0,
                "design.faults.overvelocity.durationMs",
                10000000.0,
                &mut errors
            ));
        }
        if kind == "control_oscillation"
            && let Some(fault) = entries.first()
        {
            let amplitude = number(
                &fault["detection"]["amplitudeA"],
                "design.faults.control_oscillation.amplitudeA",
                0.1,
                500.0,
                false,
                &mut errors,
            );
            let cycles = number(
                &fault["detection"]["minCycles"],
                "design.faults.control_oscillation.minCycles",
                2.0,
                32.0,
                false,
                &mut errors,
            );
            let window_ms = number(
                &fault["detection"]["windowMs"],
                "design.faults.control_oscillation.windowMs",
                20.0,
                10000.0,
                false,
                &mut errors,
            );
            config["oscillation_amplitude_a"] = json!(amplitude);
            config["oscillation_cycles"] = json!(integer(
                cycles,
                "design.faults.control_oscillation.minCycles",
                32.0,
                &mut errors
            ));
            config["oscillation_window_us"] = json!(integer(
                window_ms * 1000.0,
                "design.faults.control_oscillation.windowMs",
                10000000.0,
                &mut errors
            ));
        }
    }
    if !selected && faults.iter().any(|f| !f["detection"].is_null()) {
        errors.push(problem(
            "design.faults",
            crate::terminal::tr(
                "Remove legacy error codes before configuring per-fault policies.",
                "请移除旧故障码条目, 不能将旧全局保护与逐项故障策略混用",
            ),
        ));
    }
    let current_period = f64::from(sample_period) * f64::from(divider);

    if velocity {
        let motion = params("algo-control");
        let outer = match crate::schedule::background_frequency_hz(project, "control") {
            Ok(hz) => hz,
            Err(error) => {
                errors.push(problem("app-scheduler", error));
                0.0
            }
        };
        if capabilities["velocity"]["bandwidthHz"]
            .as_f64()
            .is_some_and(|hz| hz >= outer * 0.5)
        {
            errors.push(problem(
                "app-scheduler",
                crate::terminal::tr(
                    "The control rate must exceed twice the velocity observer bandwidth.",
                    "控制环频率应大于速度观测带宽的两倍",
                ),
            ));
        }
        let sensorless_velocity = capabilities["velocity"]["axis"] == "sensorless";
        let output_axis = !sensorless_velocity && capabilities["velocity"]["axis"] == "output";
        let velocity_limit = match crate::model::max_output_velocity_rad_s(project) {
            Ok(limit) => number(
                &json!(limit),
                "actuator.motor.maxVelocityRpm",
                0.0,
                f32::MAX as f64,
                true,
                &mut errors,
            ),
            Err(error) => {
                errors.push(problem("actuator.motor.maxVelocityRpm", error));
                0.0
            }
        };
        let control_window_us = if outer > 0.0 {
            2.0 * (1_000_000.0 / outer).ceil()
        } else {
            0.0
        };
        let axis_limit = velocity_limit * if output_axis { 1.0 } else { ratio };
        let phase_window_s = if axis_limit > 0.0 {
            std::f64::consts::PI * 0.99 / axis_limit
        } else {
            f64::INFINITY
        };
        let (sensor_timeout, counts) = if sensorless_velocity {
            (1000.0_f64.max(current_period), 131072.0)
        } else {
            let timeout_key = if output_axis {
                "outputEncoderTimeoutUs"
            } else {
                "motorEncoderTimeoutUs"
            };
            let sensor_timeout = number(
                &params("hw-drivers")[timeout_key],
                &format!("hw-drivers.{timeout_key}"),
                0.0,
                2147483647.0,
                true,
                &mut errors,
            );
            if sensor_timeout < current_period {
                errors.push(problem(
                    &format!("hw-drivers.{timeout_key}"),
                    crate::terminal::tr(
                        "Encoder validity must cover at least one current loop sample period.",
                        "编码器有效期必须覆盖至少一次电流环采样间隔",
                    ),
                ));
            }
            let counts_key = if output_axis {
                "outputEncoderCountsPerRev"
            } else {
                "motorEncoderCountsPerRev"
            };
            let counts = params("hw-drivers")[counts_key].as_f64().unwrap_or(0.0);
            if !counts.is_finite() || counts < 1.0 {
                errors.push(problem(
                    &format!("hw-drivers.{counts_key}"),
                    crate::terminal::tr(
                        "Specify valid encoder counts per revolution for velocity feedback.",
                        "速度反馈需要有效的编码器每圈计数",
                    ),
                ));
            }
            (sensor_timeout, counts)
        };
        let max_sample_interval = ((sensor_timeout + control_window_us) * 1e-6).min(phase_window_s);
        let max_sample_age = (sensor_timeout * 1e-6).min(phase_window_s);
        let resolution = if counts >= 1.0 {
            std::f64::consts::TAU / counts
        } else {
            0.0
        };
        config["velocity_observer"] = json!({
            "bandwidth_hz": capabilities["velocity"]["bandwidthHz"],
            "max_sample_age_s": max_sample_age,
            "max_sample_interval_s": max_sample_interval,
            "direction": 1,
            "method": if capabilities["velocity"]["method"] == "difference" { 1u32 } else { 0u32 },
            "resolution_rad": resolution
        });
        config["position_output_axis"] = json!(output_axis);
        let velocity_loop = array(&motion["controlLoops"])
            .iter()
            .any(|id| id == "velocity");
        let mut gains = Vec::new();
        for key in ["velocityKp", "velocityKi"] {
            gains.push(if velocity_loop {
                number(
                    &motion[key],
                    &format!("algo-control.{key}"),
                    0.0,
                    f32::MAX as f64,
                    false,
                    &mut errors,
                )
            } else {
                0.0
            });
        }
        let torque = |current| crate::actuator::torque_at_current(&torque_curve, current);
        let output_limit = torque(limit).min(-torque(-limit));
        config["velocity"] = json!({"kp":gains[0],"ki":gains[1],"kd":0.0,"output_limit":output_limit,"velocity_limit_rad_s":velocity_limit});
        config["velocity_output_axis"] = json!(output_axis);
    }
    let flux_observer = match crate::generator::foc_flux::configure(project, &mut config) {
        Ok(selected) => selected,
        Err(error) => {
            errors.push(problem("algo-observer.children", error));
            false
        }
    };
    let sliding_mode_observer = match crate::generator::foc_sliding::configure(project, &mut config)
    {
        Ok(selected) => selected,
        Err(error) => {
            errors.push(problem("algo-observer.children", error));
            false
        }
    };
    let policy = match crate::generator::foc_policy::configure(project, &mut config) {
        Ok(policy) => policy,
        Err(error) => {
            errors.push(problem("firmwarePolicy", error));
            Value::Null
        }
    };
    if sensorless_source && config["sensorless"]["source"].as_u64().unwrap_or(0) == 0 {
        errors.push(problem(
            "algo-current.angleSource",
            crate::terminal::tr(
                "Enable the selected sensorless observer.",
                "无感换相需要启用对应的磁链或滑模观测器",
            ),
        ));
    }
    config["current"]["angle_delay_cycles"] = json!(0.0);
    for (module, key) in [
        ("algo-filter", "children"),
        ("algo-compensator", "children"),
    ] {
        if project["instances"][module]["enabled"] != true {
            continue;
        }
        let mut delay_count = 0;
        for child in array(&params(module)[key])
            .iter()
            .filter(|child| child["compiled"] == true)
        {
            if matches!(
                (module, text(&child["type"])),
                (
                    "algo-filter",
                    "load_torque_low_pass"
                        | "harmonic_reducer_load_torque_motor_velocity_notch"
                        | "temperature_low_pass"
                ) | (
                    "algo-compensator",
                    "current_calibration"
                        | "friction"
                        | "harmonic_reducer_torque_harmonic"
                        | "torque_thermal_gradient"
                )
            ) {
                continue;
            }
            if crate::configuration::function_available(project, module, text(&child["type"]))
                && module == "algo-compensator"
                && child["type"] == "angle_delay"
            {
                delay_count += 1;
                let path = format!("{module}.children.{}.delayCycles", text(&child["id"]));
                let cycles = number(
                    &child["parameters"]["delayCycles"],
                    &path,
                    0.0,
                    f32::MAX as f64,
                    false,
                    &mut errors,
                );
                if delay_count > 1 || child["routing"]["source"] != "feedback.angle" {
                    errors.push(problem(
                        &path,
                        crate::terminal::tr(
                            "Connect one angle delay compensator to electrical angle feedback.",
                            "角度延迟补偿只允许一个实例, 且必须连接电角度反馈",
                        ),
                    ));
                }
                if child["enabled"] == true
                    && project["instances"][module]["runtimeEnabled"] != false
                {
                    config["current"]["angle_delay_cycles"] = json!(cycles);
                }
            } else {
                errors.push(problem(
                    &format!("{module}.{key}"),
                    crate::terminal::tr("The firmware library does not implement the selected filter or compensator.", "当前新代码库尚未实现已选择的滤波或补偿功能, 不能静默忽略"),
                ));
            }
        }
    }
    if project["instances"]["algo-observer"]["enabled"] == true {
        for child in array(&params("algo-observer")["children"])
            .iter()
            .filter(|child| child["compiled"] == true)
        {
            if child["type"] != "flux"
                && child["type"] != "smo"
                && (!velocity || child["type"] != capabilities["velocity"]["functionId"])
            {
                errors.push(problem(
                    &format!("algo-observer.children.{}", text(&child["id"])),
                    crate::terminal::tr(
                        "This observer is unavailable in the selected control path.",
                        "该观测器尚未接入当前控制链路",
                    ),
                ));
            }
        }
    }
    let sound_enabled = array(&project["design"]["schedule"]["tasks"])
        .iter()
        .any(|task| task["id"] == crate::schedule::SOUND_TASK);
    if errors.is_empty() {
        Ok(
            json!({"velocityEnabled":velocity,"soundEnabled":sound_enabled,"fluxObserver":flux_observer,"slidingModeObserver":sliding_mode_observer,"config":config,"capabilities":capabilities,"policy":crate::generator::foc_policy::report(project,&config,&policy)}),
        )
    } else {
        Err(errors)
    }
}
pub fn inspect(root: &Path, project: &Value) -> Value {
    let mut source: Vec<Value> = crate::model_validation::validate_project(project)
        .into_iter()
        .filter(|issue| issue["level"] == "error")
        .collect();

    let identity = match library_identity(root) {
        Ok(identity) => identity,
        Err(error) => {
            source.push(problem("library", error));
            Value::Null
        }
    };

    let values = match configuration(project) {
        Ok(values) => values,
        Err(errors) => {
            source.extend(errors);
            Value::Null
        }
    };
    let mut seen = BTreeSet::new();
    source.retain(|issue| seen.insert(format!("{}:{}", text(&issue["id"]), text(&issue["path"]))));

    let adapter = crate::generator::foc_board::inspect(project);
    let mut integration = array(&adapter["issues"]).to_vec();
    if !project["build"]["lto"].is_boolean() {
        integration.push(problem(
            "build.lto",
            crate::terminal::tr(
                "Specify whether to enable link-time optimization.",
                "请明确设置 LTO 开关",
            ),
        ));
    }
    let issues: Vec<Value> = source.iter().chain(integration.iter()).cloned().collect();
    let supported = source.is_empty() && integration.is_empty();
    json!({"template":TARGET,"sourceReady":source.is_empty(),"supported":supported,"firmwareReady":supported,"sourceIssues":source,"integrationIssues":integration,"issues":issues,"unsupported":issues.iter().map(|issue|issue["message"].clone()).collect::<Vec<_>>(),"parameters":values,"adapter":adapter,"codeLibrary":identity,"applied":[],"notes":[crate::terminal::tr("The board wiring must pass validation before a flashable image can be built.","接线通过驱动板校验后才能生成可烧录镜像.")]})
}
pub(crate) fn c_value(value: &Value, key: &str) -> Result<String, String> {
    c_value_at(value, key, 0)
}

pub(crate) fn c_value_at(value: &Value, key: &str, depth: usize) -> Result<String, String> {
    match value {
        Value::Bool(value) => Ok(if *value { "true" } else { "false" }.into()),
        Value::Number(value) => {
            let value = value
                .as_f64()
                .filter(|value| value.is_finite())
                .ok_or("最小 FOC 配置包含无效数值")?;
            if matches!(key, "default_mode" | "homing_method") {
                return Ok(format!("{}", value as i32));
            }
            if key == "angle_source" {
                return Ok(match value as i32 {
                    2 => "ANGLE_SENSORLESS",
                    _ => "ANGLE_ENCODER",
                }
                .into());
            }
            if matches!(
                key,
                "offset_samples"
                    | "valid_time_us"
                    | "extraction"
                    | "samples"
                    | "timeout_us"
                    | "sensor_period_us"
                    | "count"
                    | "state_machine"
                    | "supported_modes"
                    | "target_time_us"
                    | "smoothing_us"
                    | "model"
                    | "domain"
                    | "baud"
                    | "board_ntc_model"
                    | "torque_fresh_us"
                    | "torque_checksum_us"
                    | "motor_ntc_model"
                    | "encoder_model"
                    | "encoder_baud"
                    | "encoder_motor_bits"
                    | "encoder_output_bits"
                    | "torque_sensor_model"
                    | "torque_sensor_baud"
                    | "tx_port"
                    | "tx_pin"
                    | "rx_port"
                    | "rx_pin"
                    | "de_port"
                    | "de_pin"
                    | "retry_us"
                    | "fresh_us"
                    | "adc_channels"
                    | "adc_ports"
                    | "adc_pins"
                    | "terminal_adc_channels"
                    | "terminal_adc_ports"
                    | "terminal_adc_pins"
                    | "temperature_models"
                    | "control_interval_limit_us"
                    | "control_budget_us"
                    | "foc_budget_us"
                    | "foc_max_overruns"
                    | "sample_period_us"
                    | "fault_word_bits"
                    | "calibration_fault_policy"
                    | "fault_enabled_mask"
                    | "fault_warning_mask"
                    | "fault_brake_mask"
                    | "fault_restart_mask"
                    | "fault_latched_mask"
                    | "current_divider"
                    | "command_timeout_us"
                    | "checksum_failure_us"
                    | "task_period_us"
                    | "task_priority"
                    | "direction"
                    | "pwm_hz"
                    | "adc_trigger_divider"
                    | "deadtime_ns"
                    | "adc_clock_hz"
                    | "adc_bits"
                    | "request_byte"
                    | "header_byte"
                    | "header_offset"
                    | "frame_bytes"
                    | "motor_offset"
                    | "output_offset"
                    | "status_offset"
                    | "status_mask"
                    | "status_expected"
                    | "checksum_start"
                    | "motor_counts_per_rev"
                    | "output_counts_per_rev"
                    | "request_period_us"
                    | "response_timeout_us"
                    | "motor_fresh_timeout_us"
                    | "output_fresh_timeout_us"
                    | "startup_delay_us"
                    | "overvelocity_duration_us"
                    | "oscillation_cycles"
                    | "oscillation_window_us"
                    | "method"
                    | "board_hardware_profile"
                    | "board_pwm_hz"
                    | "board_deadtime_ns"
                    | "board_adc_bits"
                    | "board_adc_trigger_divider"
                    | "pwm_timer"
                    | "pwm_ports"
                    | "pwm_pins"
                    | "board_pwm_timer"
                    | "board_pwm_pins"
                    | "board_adc_pins"
                    | "board_terminal_adc_pins"
                    | "gate_driver_model"
                    | "gate_driver_enable_pin"
                    | "gate_driver_enable_level"
                    | "gate_driver_spi_instance"
                    | "gate_driver_spi_sck"
                    | "gate_driver_spi_nss"
                    | "gate_driver_spi_mosi"
                    | "gate_driver_spi_miso"
                    | "gate_driver_source_high_ma"
                    | "gate_driver_sink_high_ma"
                    | "gate_driver_source_low_ma"
                    | "gate_driver_sink_low_ma"
                    | "gate_driver_deadtime_ns"
                    | "gate_driver_vds_mv"
                    | "gate_driver_deglitch_us"
                    | "encoder_uart_instance"
                    | "encoder_uart_tx"
                    | "encoder_uart_rx"
                    | "encoder_uart_de"
                    | "torque_uart_instance"
                    | "torque_uart_tx"
                    | "torque_uart_rx"
                    | "torque_uart_de"
                    | "canfd_node_id"
                    | "canfd_nominal_bps"
                    | "canfd_data_bps"
                    | "phase_min_window_us"
                    | "phase_max_window_us"
                    | "phase_min_samples"
                    | "phase_turns"
                    | "sensor_lost_us"
                    | "encoder_query_us"
                    | "encoder_tx_us"
                    | "encoder_single_us"
                    | "encoder_both_us"
                    | "angle_wait_us"
                    | "friction_ready_us"
                    | "friction_step_us"
                    | "friction_release_us"
                    | "friction_idle_us"
                    | "friction_stall_us"
                    | "friction_feedback_us"
                    | "friction_min_samples"
                    | "friction_adjust_us"
                    | "friction_ramp_us"
                    | "friction_heat_us"
                    | "friction_soak_us"
                    | "friction_soak_min_us"
                    | "friction_stable_us"
                    | "harmonic_reducer_torque_ripple_ready_us"
                    | "harmonic_reducer_torque_ripple_data_us"
                    | "harmonic_reducer_torque_ripple_step_us"
                    | "harmonic_reducer_torque_ripple_bin_samples"
                    | "zero_step_us"
                    | "zero_frame_us"
            ) {
                Ok(format!("{}", value as u32))
            } else if matches!(
                key,
                "phase_current_rms_squared"
                    | "phase_energy_ratio"
                    | "phase_energy_floor"
                    | "phase_coverage"
                    | "friction_start_rad"
                    | "harmonic_reducer_torque_ripple_step_turns"
                    | "harmonic_reducer_torque_ripple_amplitude"
            ) {
                Ok(format!("{value:?}"))
            } else {
                Ok(format!("{:?}f", value as f32))
            }
        }
        Value::Array(values) => Ok(format!(
            "{{{}}}",
            values
                .iter()
                .map(|value| c_value_at(value, key, depth))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ")
        )),
        Value::Object(values) => {
            let indentation = "    ".repeat(depth + 1);
            let members = values
                .iter()
                .map(|(key, value)| {
                    c_value_at(value, key, depth + 1)
                        .map(|value| format!("{indentation}.{key} = {value},\n"))
                })
                .collect::<Result<String, _>>()?;
            Ok(format!("{{\n{members}{}}}", "    ".repeat(depth)))
        }
        _ => Err("最小 FOC 配置含未确定的数值".into()),
    }
}

fn module_optimization<'a>(project: &'a Value, module: &str) -> &'a str {
    let build = &project["build"];
    if let Some(level) = build["moduleOptimizations"].get(module) {
        return text(level);
    }
    let level = text(&build["optimization"]);
    if module == "app-sdo"
        && level == "O2"
        && build["compiler"] == "armclang"
        && build["lto"] == false
        && project["memory"]["placementMode"] == "layers"
        && crate::neo_pins::supported(project)
    {
        return "Oz";
    }
    level
}

#[test]
fn layered_neo_only_sizes_the_default_armclang_sdo_module() {
    let mut project = json!({
        "target": {"board":"FFTAI","mcu":"STM32H745"},
        "memory": {"placementMode":"layers"},
        "build": {"compiler":"armclang","optimization":"O2","lto":false}
    });
    assert_eq!(module_optimization(&project, "app-sdo"), "Oz");
    for module in ["algo-current", "algo-control", "algo-calibration"] {
        assert_eq!(module_optimization(&project, module), "O2");
    }
    for (path, value) in [
        ("/build/compiler", json!("gcc")),
        ("/build/lto", json!(true)),
        ("/memory/placementMode", json!("unified")),
        ("/target/board", json!("custom")),
        ("/build/optimization", json!("O0")),
    ] {
        let mut alternate = project.clone();
        *alternate.pointer_mut(path).unwrap() = value;
        assert_eq!(
            module_optimization(&alternate, "app-sdo"),
            alternate["build"]["optimization"]
        );
    }
    project["build"]["moduleOptimizations"] = json!({"app-sdo":"O3"});
    assert_eq!(module_optimization(&project, "app-sdo"), "O3");
}

fn check_library_version(library: &Library) -> Result<(), String> {
    let version = text(&library.manifest["version"]);
    if semver::Version::parse(version.trim_start_matches('v'))
        .is_ok_and(|v| v < semver::Version::new(0, 0, 1))
    {
        return Err(format!(
            "当前源码库为 {version}, 请在\"组件管理\"中安装 0.0.1 或更新版本后再编译"
        ));
    }
    Ok(())
}

pub fn write_project(
    library_root: &Path,
    root: &Path,
    project: &Value,
) -> Result<Vec<Value>, String> {
    write_project_with_inspection(library_root, root, project, None)
}

pub(crate) fn write_project_with_inspection(
    library_root: &Path,
    root: &Path,
    project: &Value,
    inspection: Option<&Value>,
) -> Result<Vec<Value>, String> {
    let library = Library::open(library_root)?;
    check_library_version(&library)?;
    let values = if let Some(params) = inspection
        .and_then(|r| r.get("parameters"))
        .filter(|v| v.is_object())
    {
        params.clone()
    } else {
        configuration(project).map_err(|errors| {
            errors
                .iter()
                .map(|error| text(&error["message"]))
                .collect::<Vec<_>>()
                .join("\n")
        })?
    };
    let clang_format = std::fs::read_to_string(library_root.join(".clang-format"))
        .unwrap_or_else(|_| include_str!("../../../../../slave/.clang-format").to_owned());
    write(&root.join("firmware/.clang-format"), &clang_format)?;
    let velocity = values["velocityEnabled"] == true;

    let adapter = if let Some(adp) = inspection
        .and_then(|r| r.get("adapter"))
        .filter(|v| v.is_object())
    {
        adp.clone()
    } else {
        crate::generator::foc_board::inspect(project)
    };
    let board_ready = adapter["ready"] == true;
    let platform_arc = crate::platforms::for_project(project);
    let platform = platform_arc.as_deref();
    let deployment = crate::generator::core_deployment::CoreDeployment::for_project(project)?;
    let board_core = deployment.as_ref().map_or_else(
        || platform.map_or("", |p| p.control_core.as_str()),
        |plan| crate::generator::core_deployment::CoreDeployment::name(plan.hardware),
    );
    let application_core = text(&project["execution"]["assignments"]["app-scheduler"]);
    let single_core = platform.is_some_and(|p| p.single_core);
    let ethercat = crate::generator::foc_policy::ethercat_enabled(project);
    let shared_memory = crate::generator::foc_policy::shared_memory_enabled(project);
    let canfd = crate::generator::foc_policy::canfd_enabled(project);
    let cm4_external = crate::deployment::inspect(project).is_core_external("cm4");
    let communication_core = crate::generator::foc_policy::ethercat_core(project);
    let timebase_tim5 = if crate::neo_pins::supported(project) {
        let selection = &project["instances"]["hw-platform"]["parameters"]["microsecondTimer"];
        crate::generator::stm32_board::microsecond_timer(project, selection)? == "TIM5"
    } else {
        false
    };
    let components = crate::generator::source::composition::Components {
        sound: array(&project["design"]["schedule"]["tasks"])
            .iter()
            .any(|task| task["id"] == crate::schedule::SOUND_TASK),
        velocity,
        velocity_difference: values["capabilities"]["velocity"]["method"] == "difference",
        ethercat,
        shared_memory,
        timebase_tim5,
        canfd,
        ethercat_remote: ethercat && communication_core != application_core,
        algorithm_remote: !single_core
            && project["execution"]["assignments"]["app-scheduler"]
                != project["execution"]["assignments"]["algo-current"],
        distributed_control: deployment.is_some(),
        calibration_backup: platform.is_some_and(|p| p.supports("calibrationBackup")),
        flux_observer: values["fluxObserver"] == true,
        sliding_mode_observer: values["slidingModeObserver"] == true,
        sensorless_calibration: values["config"]["encoder_calibration_observer"]
            .as_u64()
            .unwrap_or(0)
            != 0
            || (values["config"]["encoder_calibration_enabled"] == true
                && (values["fluxObserver"] == true || values["slidingModeObserver"] == true)
                && values["config"]["velocity"].is_object()
                && values["config"]["velocity"]["kp"].as_f64().unwrap_or(0.0) > 0.0
                && values["config"]["velocity"]["ki"].as_f64().unwrap_or(0.0) > 0.0),
        profiling: true,
        event_log: true,
    };
    use crate::deployment::fault_limits::{HEADER, Overrides};
    let thresholds = Overrides::read(project)?;
    if thresholds.requires_header()
        && !array(&library.manifest["files"])
            .iter()
            .any(|f| f["path"] == HEADER && f["fragment"] != true)
    {
        return Err(
            "当前源码库不支持所设的故障检测阈值, 请在\"组件管理\"中安装源码库 0.0.1 或更高版本"
                .into(),
        );
    }
    let composition = crate::generator::source::composition::Composition::open(
        library.path("library.json")?.parent().unwrap(),
        &library.manifest["composition"],
        components,
    )?;
    let drivers = &project["instances"]["hw-drivers"]["parameters"];
    let custom_enc =
        crate::config::catalog::external_device("encoder", text(&drivers["motorEncoderModel"]));
    let encoder_vendor = match text(&drivers["motorEncoderVendor"]) {
        _ if drivers["encoderCapability"] != "present" => "encoder-none",
        _ if custom_enc.is_some() => text(&custom_enc.as_deref().unwrap()["id"]),
        "gongwang" | "gw" => "gw",
        "jingang" | "jg" => "jg",
        _ => "encoder-none",
    };
    let encoder_vendors: Vec<&str> = if drivers["encoderCapability"] != "present" {
        vec!["encoder-none"]
    } else if custom_enc.is_some() {
        vec![encoder_vendor]
    } else if matches!(encoder_vendor, "gw" | "jg") {
        vec!["gw", "jg"]
    } else {
        vec![encoder_vendor]
    };
    let encoder_model_slot: u32 = if drivers["encoderCapability"] != "present" {
        0
    } else if let Some(ref dev) = custom_enc {
        dev["wireId"].as_u64().unwrap_or(1) as u32
    } else {
        match encoder_vendor {
            "gw" => 1,
            "jg" => 2,
            _ => 0,
        }
    };
    let custom_torque =
        crate::config::catalog::external_device("torque", text(&drivers["torqueSensorModel"]))
            .filter(|_| drivers["torqueCapability"] == "present");
    let torque_model = text(&drivers["torqueSensorModel"]).to_ascii_lowercase();
    let torque_vendor = if drivers["torqueCapability"] != "present" {
        "torque-none"
    } else if let Some(ref device) = custom_torque {
        text(&device["id"])
    } else if torque_model.contains("kw") {
        "kw"
    } else if torque_model.contains("ld") {
        "ld"
    } else if torque_model.contains("smh") {
        "smh"
    } else {
        "torque-none"
    };
    let torque_vendors = if values["config"]["torque_sensor_model"].is_number() {
        vec!["ld", "smh", "kw"]
    } else {
        vec![torque_vendor]
    };
    let modulation_vendor = text(&project["instances"]["algo-modulation"]["parameters"]["method"]);
    let gate_vendors: Vec<&str> = if crate::neo_pins::supported(project) {
        vec!["gpio-gate", "drv8353"]
    } else if crate::generator::gate_driver::is_drv8353(project) {
        vec!["drv8353"]
    } else {
        vec!["gpio-gate"]
    };
    let mut files = Vec::new();
    let mut units = Vec::new();
    let mut include_dirs = BTreeSet::from(["firmware/s2_hardware/board/config".to_owned()]);
    if let Some(error) = crate::configuration::catalog()["extensionError"].as_str() {
        return Err(error.to_owned());
    }
    let extensions = crate::config::catalog::extensions();
    if !extensions.is_empty() {
        let path = root.join("firmware/s2_hardware/board/config/rt_extensions.h");
        write(
            &path,
            rt_shared::model::extensions::header(&extensions, project)?,
        )?;
        files.push(json!({"moduleId":"app-sdo","title":"扩展配置","layer":"application","kind":"h","path":path,"primary":false}));
    }
    for file in array(&library.manifest["files"])
        .iter()
        .filter(|file| file["fragment"] != true)
        .filter(|file| !(deployment.is_some() && text(&file["path"]).ends_with("/park.c")))
        .filter(|file| match text(&file["feature"]) {
            "bootloader" => false,
            "sound" => components.sound,
            "profiling" => components.profiling,
            "event-log" => components.event_log,
            "rotor-observer" => components.flux_observer || components.sliding_mode_observer,
            "flux-observer" => components.flux_observer,
            "sliding-mode-observer" => components.sliding_mode_observer,
            "sensorless-calibration" => components.sensorless_calibration,
            "nonlinear-calibration" => values["config"]["encoder_calibration_enabled"] == true,
            "friction-calibration" => values["config"]["friction_identification_enabled"] == true,
            "harmonic-reducer-torque-ripple-calibration" => {
                values["config"]["harmonic_reducer_torque_ripple_identification_enabled"] == true
            }
            "velocity" => velocity,
            "ethercat" => {
                board_ready && ethercat && platform.is_some_and(|p| p.supports("ethercat"))
            }
            "shared-memory" => board_ready && shared_memory,
            "algorithm-remote" => components.algorithm_remote,
            "canfd" => board_ready && canfd && platform.is_some_and(|p| p.supports("canfd")),
            "board-common" => board_ready,
            "host-test" => false,
            "" => true,
            feature => {
                board_ready
                    && platform.is_some_and(|p| p.source_feature == feature)
                    && !((cm4_external || shared_memory || ethercat && communication_core == "cm4")
                        && text(&file["path"]).ends_with("/park.c"))
            }
        })
        .filter(|file| {
            let path = text(&file["path"]);
            if path.starts_with("s2_hardware/board/platform/stm32h7/") {
                platform.is_some_and(|p| p.backend == crate::platforms::Backend::Stm32h7)
            } else if path.starts_with("s2_hardware/board/platform/hpm5e/") {
                platform.is_some_and(|p| p.backend == crate::platforms::Backend::Hpm5e)
            } else {
                true
            }
        })
        .filter(|file| match text(&file["vendor"]) {
            "" => true,
            vendor => {
                encoder_vendors.contains(&vendor)
                    || torque_vendors.contains(&vendor)
                    || vendor == modulation_vendor
                    || gate_vendors.contains(&vendor)
            }
        })
    {
        let source = text(&file["path"]);
        let relative = source;
        let output = root.join("firmware").join(relative);
        let kind = Path::new(relative)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap();
        let rendered = composition.render(source)?;
        let content = if source == HEADER {
            thresholds.render(&rendered)?
        } else {
            rendered
        }
        .into_bytes();
        let stripped_notices = if board_ready
            && matches!(kind, "ld" | "sct")
            && !platform.is_some_and(|p| p.backend == crate::platforms::Backend::Generic)
        {
            let core = Path::new(relative)
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            let mut linker = crate::generator::flash::linker(
                std::str::from_utf8(&content).map_err(|error| error.to_string())?,
                kind,
                core,
                &adapter["flash"],
            )?;
            if let Some(plan) = &deployment {
                linker = plan.linker(&linker, kind, usize::from(core == "cm4"))?;
            }
            if core == "cm7"
                && let Some(p) =
                    platform.filter(|p| p.backend == crate::platforms::Backend::Stm32h7)
            {
                let (host, params) = p.mailbox_addresses(project);
                linker = linker
                    .replace("0x38000100", &format!("0x{host:08X}"))
                    .replace("0x38000800", &format!("0x{params:08X}"));
            }
            crate::generator::write_with_notices(
                &output,
                if project["build"]["lto"] == true && kind == "sct" {
                    crate::generator::flash::arm_lto_linker(&linker)
                } else {
                    linker
                },
            )?
        } else {
            crate::generator::write_with_notices(&output, content)?
        };
        let id = text(&file["moduleId"]);
        if let Some(parent) = Path::new(relative).parent() {
            include_dirs.insert(format!(
                "firmware/{}",
                parent.to_string_lossy().replace('\\', "/")
            ));
        }
        let settings_id = if matches!(id, "common" | "actuator") {
            "app-scheduler"
        } else {
            id
        };
        let execution_id = file["executionModule"].as_str().unwrap_or(settings_id);
        let assignment = project["execution"]["assignments"][execution_id]
            .as_str()
            .unwrap_or(text(&project["execution"]["assignments"]["app-scheduler"]));
        let core = if let Some(plan) = &deployment {
            if matches!(execution_id, "algo-control" | "algo-calibration") {
                crate::generator::core_deployment::CoreDeployment::name(plan.application)
            } else {
                assignment
            }
        } else if single_core {
            board_core
        } else if file["feature"] == "ethercat" && file["core"] == "cm4" {
            communication_core
        } else {
            file.get("core")
                .and_then(Value::as_str)
                .unwrap_or(assignment)
        };
        let page = crate::module_layout::page_for_module(id);
        let mut execution_cores = crate::generator::foc_library::execution_cores(
            file,
            &project["execution"]["assignments"],
            core,
            single_core,
        );
        if let Some(plan) = &deployment
            && !text(&file["distributedExecution"]).is_empty()
        {
            execution_cores = plan.file_cores(file, assignment).into_iter().collect();
        }
        let mut generated = json!({"moduleId":id,"pageId":page.map(|p|p.id),"title":page.map_or("公共接口", |p|p.title()),"layer":file["layer"],"core":core,"executionCores":execution_cores,"kind":kind,"path":output,"primary":true,"libraryVersion":library.identity["version"]});
        let mut combined_notices = array(&file["notices"]).to_vec();
        combined_notices.extend(stripped_notices.into_iter().map(Value::String));
        if !combined_notices.is_empty() {
            generated["notices"] = Value::Array(combined_notices);
        }
        files.push(generated);
        if kind == "c" {
            let optimization = module_optimization(project, settings_id);
            for execution_core in execution_cores {
                units.push(json!({
                    "moduleId": id, "executionModule": file["executionModule"],
                    "source": format!("firmware/{relative}"), "core": execution_core,
                    "optimization": optimization
                }));
            }
        }
    }
    if let Some(plan) = &deployment {
        for index in 0..2 {
            let core = crate::generator::core_deployment::CoreDeployment::name(index);
            let relative = format!("firmware/s4_application/scheduler/core_entry_{core}.c");
            let path = root.join(&relative);
            write(&path, plan.source(index, &values["config"])?)?;
            files.push(json!({"moduleId":"app-scheduler","title":"内核入口","layer":"application","core":core,"kind":"c","path":path,"primary":true,"libraryVersion":library.identity["version"]}));
            units.push(json!({"moduleId":"app-scheduler","source":relative,"core":core,"optimization":project["build"]["optimization"]}));
        }
        write_json(
            &root.join("build/reports/core-deployment.json"),
            &plan.report(),
        )?;
    }
    if board_ready
        && let Some(platform) = platform.filter(|p| p.backend == crate::platforms::Backend::Generic)
    {
        crate::generator::generic_board::append_sources(
            root,
            project,
            platform,
            &mut files,
            &mut units,
            &mut include_dirs,
        )?;
    }
    if board_ready {
        let path = root.join("firmware/s2_hardware/board/config/flash_layout.h");
        write(&path, crate::generator::flash::header(&adapter["flash"]))?;
        write_json(
            &root.join("build/reports/flash-layout.json"),
            &adapter["flash"],
        )?;
        files.push(json!({"moduleId":"hw-platform","title":"Flash 扇区分配","layer":"hardware","kind":"h","path":path,"primary":false}));
    }
    write_json(
        &root.join("build/reports/firmware-policy.json"),
        &values["policy"],
    )?;
    let cores = crate::generator::foc_board::effective_core_configs(project);
    let temperature_period = values["policy"]["temperaturePeriodUs"].as_u64().unwrap();
    let canfd_node_id = project["design"]["protocol"]["nodeId"]
        .as_u64()
        .filter(|id| (1..=31).contains(id))
        .unwrap_or(1);
    let canfd_nominal_bps = project["design"]["protocol"]["bitrate"]
        .as_u64()
        .filter(|b| matches!(*b, 500_000 | 1_000_000))
        .unwrap_or(1_000_000);
    let canfd_data_bps = project["design"]["protocol"]["dataBitrate"]
        .as_u64()
        .filter(|b| matches!(*b, 1_000_000 | 2_000_000 | 4_000_000 | 5_000_000))
        .unwrap_or(4_000_000);
    write(
        &root.join("firmware/s2_hardware/board/config/board_policy.h"),
        format!(
            "#ifndef BOARD_POLICY_H\n#define BOARD_POLICY_H\n#define BOARD_ICACHE {}\n#define BOARD_DCACHE {}\n#define BOARD_FRAME_TIMEOUT_US {}u\n#define BOARD_FAULT_MASK {}u\n#define TEMPERATURE_PERIOD_US {}u\n#define TEMPERATURE_FRESH_US (2u * TEMPERATURE_PERIOD_US)\n#define BOARD_CANFD_ENABLED {}\n#define BOARD_CANFD_NODE_ID {}u\n#define BOARD_CANFD_NOMINAL_BPS {}u\n#define BOARD_CANFD_DATA_BPS {}u\n#endif\n",
            u8::from(
                cores[if deployment.is_some() {
                    "cm7"
                } else {
                    board_core
                }]["instructionCache"]
                    == "enabled"
            ),
            u8::from(
                cores[if deployment.is_some() {
                    "cm7"
                } else {
                    board_core
                }]["dataCache"]
                    == "enabled"
            ),
            values["config"]["control_interval_limit_us"]
                .as_u64()
                .unwrap(),
            values["config"]["fault_enabled_mask"].as_u64().unwrap(),
            temperature_period,
            u8::from(canfd),
            canfd_node_id,
            canfd_nominal_bps,
            canfd_data_bps
        ),
    )?;
    files.push(json!({"moduleId":"hw-platform","title":"固件策略","layer":"hardware","kind":"h","path":root.join("firmware/s2_hardware/board/config/board_policy.h"),"primary":false}));
    let parameters_path = root.join("firmware/s4_application/sdo/runtime_sdo.h");
    write(&parameters_path, runtime_sdo::header(&values)?)?;
    files.push(json!({"moduleId":"app-sdo","title":"运行参数","layer":"application","kind":"h","path":parameters_path,"primary":false}));
    let config_relative = "firmware/s4_application/scheduler/project_config.c";
    let config_path = root.join(config_relative);
    let (source, configuration_files) =
        crate::generator::configuration_map::write_configuration(root, &values["config"])?;
    write(&config_path, source)?;
    files.extend(configuration_files);
    files.push(json!({"moduleId":"app-scheduler","title":"调度器","layer":"application","core":project["execution"]["assignments"]["app-scheduler"],"kind":"c","path":config_path,"primary":true,"libraryVersion":library.identity["version"]}));
    units.push(json!({"moduleId":"app-scheduler","source":config_relative,"core":project["execution"]["assignments"]["app-scheduler"],"optimization":project["build"]["moduleOptimizations"].get("app-scheduler").unwrap_or(&project["build"]["optimization"])}));
    let current_relative = "firmware/s3_algorithms/current_loop/project_current_config.c";
    let current_path = root.join(current_relative);
    write(
        &current_path,
        crate::generator::configuration_map::current_configuration(&values["config"])?,
    )?;
    files.push(json!({"moduleId":"algo-current","title":"电流环","layer":"algorithm","core":project["execution"]["assignments"]["algo-current"],"kind":"c","path":current_path,"primary":true,"libraryVersion":library.identity["version"]}));
    units.push(json!({"moduleId":"algo-current","source":current_relative,"core":project["execution"]["assignments"]["algo-current"],"optimization":project["build"]["moduleOptimizations"].get("algo-current").unwrap_or(&project["build"]["optimization"])}));
    if board_ready {
        let relative = "firmware/s2_hardware/board/peripherals/board_project_config.c";
        let path = root.join(relative);
        let drivers = &project["instances"]["hw-drivers"]["parameters"];
        let resource_id = text(&drivers["motorEncoderResource"]);
        let bitrate = drivers["motorEncoderBitrate"].as_u64().unwrap_or(0);
        let resource = project["instances"]["hw-peripherals"]["parameters"]["resources"]
            .as_array()
            .and_then(|list| list.iter().find(|row| text(&row["id"]) == resource_id));
        let encoder_uart = match (resource, bitrate > 0) {
            (Some(row), true) => {
                let pin = |key: &str| -> (u8, u8) {
                    let name = text(&row["pins"][key]);
                    if platform.is_some_and(|p| p.backend == crate::platforms::Backend::Generic) {
                        return crate::generator::generic_board::pin(project, name)
                            .unwrap_or((0, 0));
                    }
                    let bytes = name.as_bytes();
                    let port = bytes
                        .get(1)
                        .map(|b| b.to_ascii_uppercase().wrapping_sub(b'A') + 1)
                        .unwrap_or(0);
                    let number: u8 = bytes
                        .get(2..)
                        .map(|rest| String::from_utf8_lossy(rest).parse().unwrap_or(0))
                        .unwrap_or(0);
                    (port, number)
                };
                let instance: u8 =
                    if platform.is_some_and(|p| p.backend == crate::platforms::Backend::Generic) {
                        crate::generator::generic_board::instance(project, text(&row["instance"]))
                            .unwrap_or(0)
                    } else {
                        text(&row["instance"])
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .parse()
                            .unwrap_or(0)
                    };
                let rs485 = text(&row["settings"]["physical"]) == "rs485";
                format!(
                    "\n    .instance = {}u,\n    .baud = {}u,\n    .tx_port = {}u,\n    .tx_pin = {}u,\n    .rx_port = {}u,\n    .rx_pin = {}u,\n    .rs485 = {},\n    .de_port = {}u,\n    .de_pin = {}u,\n",
                    instance,
                    bitrate,
                    pin("TX").0,
                    pin("TX").1,
                    pin("RX").0,
                    pin("RX").1,
                    rs485,
                    pin("DE").0,
                    pin("DE").1
                )
            }
            _ => "0".to_owned(),
        };
        let gate_pin = text(&drivers["gateDriverEnablePin"]);
        let gate_bytes = gate_pin.as_bytes();
        let gate_port = gate_bytes
            .get(1)
            .map(|b| b.to_ascii_uppercase().wrapping_sub(b'A') + 1)
            .unwrap_or(0);
        let gate_number: u8 = gate_bytes
            .get(2..)
            .map(|rest| String::from_utf8_lossy(rest).parse().unwrap_or(0))
            .unwrap_or(0);
        let (gate_port, gate_number) =
            if platform.is_some_and(|p| p.backend == crate::platforms::Backend::Generic) {
                crate::generator::generic_board::pin(project, gate_pin).unwrap_or((0, 0))
            } else {
                (gate_port, gate_number)
            };
        let gate_driver = format!(
            "\n    .port = {}u,\n    .pin = {}u,\n    .enable_high = {},\n    .model = {}u,\n",
            gate_port,
            gate_number,
            text(&drivers["gateDriverEnableLevel"]) == "high",
            if crate::generator::gate_driver::is_drv8353(project) {
                1u32
            } else {
                0u32
            }
        );
        write(
            &path,
            format!(
                "#include \"board_peripherals.h\"\n\nconst BoardConfig board_config = {};\n",
                c_value(&adapter["parameters"], "")?,
            ),
        )?;
        let driver_relative = "firmware/s2_hardware/board/drivers/driver_project_config.c";
        let driver_path = root.join(driver_relative);
        let mut driver_table = String::new();
        if custom_enc.is_some() {
            driver_table.push_str(&format!(
                "extern const EncoderDriver encoder_driver_{encoder_vendor};\n"
            ));
        }
        driver_table.push_str("const EncoderDriver *const encoder_drivers[] = {\n");
        if encoder_vendors.contains(&"encoder-none") {
            driver_table.push_str("    [ENCODER_MODEL_NONE] = &encoder_driver_none,\n");
        } else {
            driver_table.push_str("    [ENCODER_MODEL_NONE] = 0,\n");
        }
        for vendor in encoder_vendors.iter().filter(|v| **v != "encoder-none") {
            let slot = custom_enc
                .as_ref()
                .map(|d| d["wireId"].to_string())
                .unwrap_or_else(|| format!("ENCODER_MODEL_{}", vendor.to_ascii_uppercase()));
            driver_table.push_str(&format!("    [{slot}] = &encoder_driver_{vendor},\n"));
        }
        driver_table.push_str("};\nconst size_t encoder_driver_count = sizeof(encoder_drivers) / sizeof(encoder_drivers[0]);\n\n");
        if custom_torque.is_some() {
            driver_table.push_str(&format!(
                "extern const TorqueSensorDriver torque_sensor_driver_{torque_vendor};\n"
            ));
        }
        driver_table.push_str("const TorqueSensorDriver *const torque_sensor_drivers[] = {\n    [TORQUE_SENSOR_NONE] = 0,\n");
        for vendor in torque_vendors.iter().filter(|v| **v != "torque-none") {
            let slot = custom_torque
                .as_ref()
                .map(|d| d["wireId"].to_string())
                .unwrap_or_else(|| format!("TORQUE_SENSOR_{}", vendor.to_ascii_uppercase()));
            driver_table.push_str(&format!("    [{slot}] = &torque_sensor_driver_{vendor},\n"));
        }
        driver_table.push_str("};\nconst size_t torque_sensor_driver_count = sizeof(torque_sensor_drivers) / sizeof(torque_sensor_drivers[0]);\n\n");
        driver_table.push_str("const GateDriverOps *const gate_driver_drivers[] = {\n");
        if gate_vendors.contains(&"gpio-gate") {
            driver_table.push_str("    [GATE_DRIVER_DISCRETE] = &gpio_gate_driver_ops,\n");
        }
        if gate_vendors.contains(&"drv8353") {
            driver_table.push_str("    [GATE_DRIVER_DRV8353] = &drv8353_gate_driver_ops,\n");
        }
        driver_table.push_str("};\nconst size_t gate_driver_driver_count = sizeof(gate_driver_drivers) / sizeof(gate_driver_drivers[0]);\n\n");
        let mut encoder_cfg = adapter["encoder"].clone();
        if let Some(obj) = encoder_cfg.as_object_mut() {
            obj.insert("model".into(), json!(encoder_model_slot));
        }
        write(
            &driver_path,
            format!(
                "#include \"encoder.h\"\n#include \"torque_sensor.h\"\n#include \"gate_driver.h\"\n\n{}const EncoderConfig encoder_config = {};\n\nconst UartConfig encoder_uart = {{{}}};\n\nconst TorqueSensorUartConfig torque_sensor_uart_config = {};\n\nconst GateDriverConfig gate_driver_config = {{{}}};\n",
                driver_table + &crate::generator::gate_driver::source(project)?,
                c_value(&encoder_cfg, "")?,
                encoder_uart,
                c_value(&adapter["torque"], "")?,
                gate_driver
            ),
        )?;
        files.push(json!({"moduleId":"hw-drivers","title":"驱动","layer":"hardware","core":board_core,"kind":"c","path":driver_path,"primary":true,"libraryVersion":library.identity["version"]}));
        units.push(json!({"moduleId":"hw-drivers","source":driver_relative,"core":board_core,"optimization":project["build"]["moduleOptimizations"].get("hw-drivers").unwrap_or(&project["build"]["optimization"])}));
        files.push(json!({"moduleId":"hw-peripherals","title":"外设","layer":"hardware","core":board_core,"kind":"c","path":path,"primary":true,"libraryVersion":library.identity["version"]}));
        units.push(json!({"moduleId":"hw-peripherals","source":relative,"core":board_core,"optimization":project["build"]["moduleOptimizations"].get("hw-peripherals").unwrap_or(&project["build"]["optimization"])}));
        write_json(&root.join("build/reports/board-config.json"), &adapter)?;
    }
    write_json(&root.join("build/reports/runtime-config.json"), &values)?;
    write_json(
        &root.join("build/reports/execution-plan.json"),
        &json!({"entrypoint":"current_loop_step","trigger":"phase-current-adc-frame","samplePeriodUs":values["config"]["sample_period_us"],"currentDivider":project["instances"]["hw-peripherals"]["parameters"]["currentLoopDivider"],"adcTriggerDivider":crate::generator::timing::adc_trigger_divider(project),"softwareDivider":values["config"]["current_divider"],"backgroundTasks":values["policy"]["backgroundTasks"],"temperatureTask":values["policy"]["temperatureTask"],"requiresBoardAdapter":!board_ready,"adapter":if board_ready{adapter["id"].clone()}else{Value::Null}}),
    )?;
    write_json(
        &root.join("build/reports/code-library.json"),
        &library.identity,
    )?;
    write_json(
        &root.join("build/reports/build-manifest.json"),
        &json!({"schemaVersion":1,"artifactKind":if board_ready{"firmware"}else{"module-library"},"firmwareReady":false,"template":TARGET,"adapter":adapter,"projectFingerprint":crate::model::configuration_fingerprint(project),"codeLibrary":library.identity,"mcu":project["target"]["mcu"],"modules":units,"includeDirs":include_dirs,"coreConfigs":if board_ready{crate::generator::foc_board::effective_core_configs(project)}else{project["instances"]["hw-platform"]["parameters"]["coreConfigs"].clone()},"memoryPolicy":if board_ready{crate::generator::foc_board::effective_memory_policy(project)}else{Value::Null},"compiler":project["build"]["compiler"],"version":project["build"]["version"],"lto":project["build"]["lto"],"optimization":project["build"]["optimization"]}),
    )?;
    write_json(
        &root.join("build/reports/source-composition.json"),
        &components.report(),
    )?;
    crate::generator::configuration_map::write_report(
        root,
        project,
        &values["config"],
        &mut files,
    )?;
    crate::generator::source::inventory::reconcile(root, &files)?;
    Ok(files)
}
pub fn generate(library_root: &Path, output: &Path, project: &Value) -> Result<Value, String> {
    generate_with_inspection(library_root, output, project, None, true)
}

pub(crate) fn generate_with_inspection(
    library_root: &Path,
    output: &Path,
    project: &Value,
    precomputed: Option<&Value>,
    write_manifest: bool,
) -> Result<Value, String> {
    let owned_report;
    let report = match precomputed {
        Some(r) => r,
        None => {
            owned_report = inspect(library_root, project);
            &owned_report
        }
    };
    if report["sourceReady"] != true {
        return Err(array(&report["sourceIssues"])
            .iter()
            .map(|issue| text(&issue["message"]))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let root = output;
    let files = write_project_with_inspection(library_root, root, project, Some(report))?;
    let fingerprint = crate::model::configuration_fingerprint(project);
    let manifest_path = root.join("build/reports/manifest.json");
    let existing_manifest = std::fs::read(&manifest_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let (id, created_at) = existing_manifest
        .as_ref()
        .filter(|prev| {
            prev["projectFingerprint"].as_str() == Some(fingerprint.as_str())
                && prev["codeLibrary"] == report["codeLibrary"]
                && prev["profile"] == project["name"]
                && prev["mcu"] == project["target"]["mcu"]
                && prev["memoryPolicy"] == report["adapter"]["memoryPolicy"]
                && prev["generatedFiles"].as_array().map(Vec::len) == Some(files.len())
                && prev["generatedFiles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .zip(files.iter())
                    .all(|(old_f, new_f)| {
                        old_f["path"] == new_f["path"]
                            && old_f["moduleId"] == new_f["moduleId"]
                            && old_f["core"] == new_f["core"]
                            && old_f["executionCores"] == new_f["executionCores"]
                    })
        })
        .and_then(|prev| {
            Some((
                prev["id"].as_str()?.to_owned(),
                prev["createdAt"].as_str()?.to_owned(),
            ))
        })
        .unwrap_or_else(|| {
            (
                uuid::Uuid::new_v4().to_string(),
                chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            )
        });
    let manifest = json!({"id":id,"root":root,"status":"generated","template":TARGET,"profile":project["name"],"mcu":project["target"]["mcu"],"projectFingerprint":fingerprint,"codeLibrary":report["codeLibrary"],"artifactKind":"module-library","firmwareReady":false,"generatedFiles":files,"memoryPolicy":report["adapter"]["memoryPolicy"],"artifacts":[],"applied":report["applied"],"unsupported":report["unsupported"],"notes":report["notes"],"createdAt":created_at});
    write_json(&root.join("build/reports/project.json"), project)?;
    if write_manifest || !manifest_path.is_file() {
        write_json(&manifest_path, &manifest)?;
    }
    Ok(json!({"id":manifest["id"],"root":root,"manifest":manifest}))
}
