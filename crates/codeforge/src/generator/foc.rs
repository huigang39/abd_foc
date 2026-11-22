use super::{array, text, write, write_json};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

pub const TARGET: &str = "foc-v1";
pub fn is_target(project: &Value) -> bool {
    project["build"]["firmwareTarget"] == TARGET
}
pub fn locate(workspace: &Path, assets: &Path) -> PathBuf {
    let bundled = assets.join("codebase");
    if bundled.join("library.json").is_file() {
        return bundled;
    }
    let local = workspace.join("codebase");
    if local.join("library.json").is_file() {
        return local;
    }
    assets
        .parent()
        .and_then(Path::parent)
        .map(|root| root.join("codebase"))
        .filter(|root| root.join("library.json").is_file())
        .unwrap_or(local)
}
struct Library {
    root: PathBuf,
    manifest: Value,
    identity: Value,
}
impl Library {
    fn path(&self, relative: &str) -> Result<PathBuf, String> {
        if relative.is_empty()
            || Path::new(relative)
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("新代码库文件必须使用库内相对路径。".into());
        }
        let path = self
            .root
            .join(relative)
            .canonicalize()
            .map_err(|error| format!("新代码库文件 {relative} 无法读取：{error}"))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err("新代码库文件越出库目录。".into());
        }
        Ok(path)
    }
    fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("最小 FOC 新代码库不存在：{error}"))?;
        let bytes = std::fs::read(root.join("library.json"))
            .map_err(|error| format!("最小 FOC 清单无法读取：{error}"))?;
        if bytes.len() > 1024 * 1024 {
            return Err("最小 FOC 代码库清单过大。".into());
        }
        let manifest: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("最小 FOC 清单无效：{error}"))?;
        if text(&manifest["id"]).is_empty()
            || text(&manifest["version"]).is_empty()
            || manifest["files"]
                .as_array()
                .is_none_or(|files| files.is_empty() || files.len() > 128)
        {
            return Err("最小 FOC 清单缺少版本或文件。".into());
        }
        let mut library = Self {
            root,
            manifest,
            identity: Value::Null,
        };
        let mut paths = BTreeSet::new();
        for file in array(&library.manifest["files"]) {
            let path = text(&file["path"]);
            if !paths.insert(path.to_owned())
                || !matches!(
                    Path::new(path).extension().and_then(|s| s.to_str()),
                    Some("c" | "h" | "ld" | "sct" | "s")
                )
                || text(&file["moduleId"]).is_empty()
                || matches!(
                    text(&file["moduleId"]),
                    "foc-feedback" | "foc-lifecycle" | "hw-safety"
                )
                || !matches!(
                    text(&file["layer"]),
                    "hardware" | "algorithm" | "application" | "foc" | "app"
                )
                || !matches!(
                    text(&file["feature"]),
                    "" | "speed" | "stm32h745-neo" | "ethercat"
                )
            {
                return Err(format!("最小 FOC 文件归属或条件无效：{path}"));
            }
        }
        let mut digest = Sha256::new();
        digest.update(&bytes);
        for path in paths {
            digest.update(path.as_bytes());
            digest.update([0]);
            digest.update(std::fs::read(library.path(&path)?).map_err(|error| error.to_string())?);
            digest.update([0]);
        }
        library.identity = json!({"id":library.manifest["id"],"version":library.manifest["version"],"sha256":format!("{:x}",digest.finalize()),"pipeline":TARGET});
        Ok(library)
    }
}
pub fn library_identity(root: &Path) -> Result<Value, String> {
    Ok(Library::open(root)?.identity)
}
pub fn module_source(root: &Path, id: &str) -> Result<Value, String> {
    let library = Library::open(root)?;
    let files: Vec<_> = array(&library.manifest["files"])
        .iter()
        .filter(|file| file["moduleId"] == id)
        .cloned()
        .collect();
    if files.is_empty() {
        return Err(format!("当前最小 FOC 新代码库没有 {id} 源码单元。"));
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
    json!({"id":format!("foc-{path}"),"code":"foc-configuration","level":"error","title":"最小 FOC 配置待完成","message":message.into(),"path":path,"moduleId":module,"paramKey":path.split('.').nth(1).unwrap_or("")})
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
            format!(
                "{path} 必须填写可表示的有限{}，范围 {}{} 至 {max}。",
                if exclusive { "正数" } else { "数值" },
                if exclusive { "大于 " } else { "" },
                min
            ),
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
            format!("{path} 必须能表示为 1–{max} 的整数。"),
        ));
        0
    } else {
        value as u32
    }
}
fn boolean(value: &Value, path: &str, errors: &mut Vec<Value>) -> bool {
    match value.as_bool() {
        Some(value) => value,
        None => {
            errors.push(problem(path, format!("{path} 必须明确设置开关。")));
            false
        }
    }
}
pub fn direct_fault_supported(project: &Value, fault: &Value) -> bool {
    is_target(project)
        && matches!(
            text(&fault["detection"]["kind"]),
            "phase_current"
                | "bus_voltage"
                | "phase_current_offset"
                | "phase_loss"
                | "encoder_electrical_offset"
        )
        && text(&fault["action"]) == "stop"
        && fault["latched"].is_boolean()
        && (fault["detection"]["kind"] != "phase_loss" || fault["latched"] == true)
}
fn configuration(project: &Value) -> Result<Value, Vec<Value>> {
    let mut errors = Vec::new();
    let params = |id: &str| &project["instances"][id]["parameters"];

    for (index, fault) in array(&project["design"]["faults"]).iter().enumerate() {
        if !direct_fault_supported(project, fault)
            && (!fault["detection"].is_null()
                || matches!(
                    text(&fault["action"]),
                    "brake" | "none" | "report" | "derate"
                )
                || fault["latched"] == false
                || fault["recovery"] == "automatic")
        {
            errors.push(problem(
                &format!("design.faults.{index}"),
                "逐项故障检测、动作与自动恢复尚未接入最小固件，不能忽略工程配置后生成成功固件。",
            ));
        }
    }
    let capabilities = crate::model_validation::foc_capabilities(project);
    errors.extend(array(&capabilities["issues"]).to_vec());
    let speed = capabilities["speed"]["required"] == true;
    let control_modules: Vec<_> = ["app-runtime", "foc-current", "foc-modulation"]
        .into_iter()
        .chain(if speed {
            vec!["foc-observer", "app-motion"]
        } else {
            vec![]
        })
        .collect();
    let assigned: BTreeSet<_> = control_modules
        .iter()
        .map(|id| text(&project["execution"]["assignments"][*id]))
        .filter(|core| !core.is_empty())
        .collect();
    if assigned.len() > 1 {
        errors.push(problem("execution.assignments","新最小 FOC 运行、调制、电流环及已启用的 PLL/速度环必须位于同一个控制核；尚未实现跨核控制链。"));
    }
    if !assigned.is_empty()
        && control_modules
            .iter()
            .any(|id| text(&project["execution"]["assignments"][*id]).is_empty())
    {
        errors.push(problem(
            "execution.assignments",
            "请明确新最小 FOC 整个控制链的同一内核归属，不能混用未分配与已分配模块。",
        ));
    }
    for module in [
        "hw-board",
        "foc-current",
        "foc-modulation",
        "app-runtime",
        "app-safety",
    ] {
        if project["instances"][module]["enabled"] != true
            || project["instances"][module]["runtimeEnabled"] != true
        {
            errors.push(problem(
                &format!("{module}.enabled"),
                "最小 FOC 需要该模块编译并运行。",
            ));
        }
    }
    let board = params("hw-board");
    let current = params("foc-current");
    let modulation = params("foc-modulation");
    let safety = params("app-safety");
    let actuator = crate::model::active_equipment(project, "actuators");
    let driver = crate::model::active_equipment(project, "drivers");
    let motor = &actuator["motor"];
    let pwm = number(
        &board["pwmHz"],
        "hw-board.pwmHz",
        0.0,
        1e6,
        true,
        &mut errors,
    );
    let sample_period = integer(
        super::schedule::period_microseconds(pwm),
        "hw-board.pwmHz",
        1e6,
        &mut errors,
    );
    let divider = integer(
        board["currentLoopDivider"].as_f64().unwrap_or(0.0),
        "hw-board.currentLoopDivider",
        65536.0,
        &mut errors,
    );
    let current_hz = if divider > 0 {
        pwm / f64::from(divider)
    } else {
        0.0
    };
    let bandwidth = number(
        &current["bandwidthHz"],
        "foc-current.bandwidthHz",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if bandwidth >= current_hz / 2.0 {
        errors.push(problem(
            "foc-current.bandwidthHz",
            "电流环带宽必须低于实际电流环采样频率的一半。",
        ));
    }
    let feedforward = current["decoupling"] == true;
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
    let kp_d = number(
        &json!(omega * ld),
        "foc-current.bandwidthHz",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let kp_q = number(
        &json!(omega * lq),
        "foc-current.bandwidthHz",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let ki = number(
        &json!(omega * resistance),
        "foc-current.bandwidthHz",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let tolerance = number(
        &safety["adcOffsetTolerancePercent"],
        "app-safety.adcOffsetTolerancePercent",
        0.0,
        49.0,
        false,
        &mut errors,
    ) / 100.0;
    let adc_reference = number(
        &board["adcReferenceV"],
        "hw-board.adcReferenceV",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let mut currents: Vec<_> = array(&board["resources"])
        .iter()
        .filter(|resource| resource["kind"] == "adc" && resource["preset"] == "phase-current")
        .collect();
    if project["target"]["mcu"] == "STM32H745IIK6" && project["target"]["board"] == "NEO" {
        currents.sort_by_key(|resource| text(&resource["instance"]));
    }
    if currents.len() != 3 {
        errors.push(problem(
            "hw-board.resources",
            "最小 FOC 当前需要明确配置三个同时采集的相电流通道；其他重构拓扑尚未接入。",
        ));
    }
    let mut scales = Vec::new();
    for resource in currents {
        let path = format!(
            "hw-board.resources.{}.settings.currentGain",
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
    let measured_limit = scales
        .iter()
        .map(|scale| scale * (0.5 - tolerance - 0.002))
        .fold(f64::INFINITY, f64::min);
    let limit = number(
        &json!(motor_limit.min(driver_limit).min(measured_limit)),
        "driver.maxCurrentA",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    let bus_min = number(
        &driver["busVoltageMinV"],
        "driver.busVoltageMinV",
        0.0,
        f32::MAX as f64,
        false,
        &mut errors,
    );
    let bus_max = number(
        &driver["busVoltageMaxV"],
        "driver.busVoltageMaxV",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if bus_max as f32 <= bus_min as f32 {
        errors.push(problem(
            "driver.busVoltageMaxV",
            "驱动器最高母线电压必须在固件数值精度下大于最低母线电压。",
        ));
    }
    let pole_pairs = number(
        &motor["polePairs"],
        "actuator.motor.polePairs",
        0.0,
        16777216.0,
        true,
        &mut errors,
    );
    if pole_pairs.fract() != 0.0 {
        errors.push(problem(
            "actuator.motor.polePairs",
            "电机极对数必须为整数。",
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
    let calibration_current = number(
        &params("app-calibration")["electricalZeroCurrentA"],
        "app-calibration.electricalZeroCurrentA",
        0.0,
        f32::MAX as f64,
        true,
        &mut errors,
    );
    if calibration_current > limit {
        errors.push(problem(
            "app-calibration.electricalZeroCurrentA",
            "校准电流不能超过当前电机、驱动器与 ADC 测量范围的共同边界。",
        ));
    }
    let source = text(&params("foc-feedback")["angleSource"]);
    if !matches!(source, "forced" | "encoder") {
        errors.push(problem(
            "foc-current.angleSource",
            "请选择明确的强拖或编码器换相角度；滑模、磁链与其他角度观测器尚未接入最小 FOC。",
        ));
    }
    if source == "encoder"
        && !crate::model_validation::algorithm_signal_available(project, "sensor.motor_angle")
    {
        errors.push(problem(
            "foc-feedback.angleSource",
            "编码器换相需要已配置并运行的电机机械角编码器输入。",
        ));
    }
    let duty_min = number(
        &modulation["dutyMin"],
        "foc-modulation.dutyMin",
        0.0,
        1.0,
        false,
        &mut errors,
    );
    let max_duty = number(
        &modulation["dutyMax"],
        "foc-modulation.dutyMax",
        0.0,
        1.0,
        false,
        &mut errors,
    );
    if duty_min as f32 >= max_duty as f32 {
        errors.push(problem(
            "foc-modulation.dutyMax",
            "最大占空比必须在固件数值精度下大于最小占空比。",
        ));
    }
    if !matches!(text(&modulation["method"]), "svpwm" | "spwm") {
        errors.push(problem(
            "foc-modulation.method",
            "请选择已实现的 SVPWM 或 SPWM 调制。",
        ));
    }
    let offset_samples = match super::timing::adc_offset_samples(project) {
        Ok(count) => count,
        Err(error) => {
            errors.push(problem("hw-board.adcOffsetDurationMs", error));
            0
        }
    };
    let mut config = json!({"current":{"kp_d":kp_d,"kp_q":kp_q,"ki":ki,"current_limit_a":limit,"feedforward":feedforward,"resistance_ohm":resistance,"inductance_d_h":ld,"inductance_q_h":lq,"flux_wb":flux},"modulation":{"duty_min":duty_min,"duty_max":max_duty},"adc_current_scale_a":scales,"adc_offset_tolerance":tolerance,"offset_samples":offset_samples,"sample_period_us":sample_period,"current_divider":divider,"bus_min_v":bus_min,"bus_max_v":bus_max,"pole_pairs":pole_pairs,"ratio":ratio,"calibration_current_a":calibration_current,"bus_protection_enabled":boolean(&safety["busVoltageProtectionEnabled"],"app-safety.busVoltageProtectionEnabled",&mut errors),"phase_current_protection_enabled":boolean(&safety["phaseCurrentProtectionEnabled"],"app-safety.phaseCurrentProtectionEnabled",&mut errors),"angle_source":if source=="encoder"{1}else{0}});
    let faults = array(&project["design"]["faults"]);
    let selected = faults.iter().all(|f| !f["detection"].is_null());
    config["selected_fault_policies"] = json!(selected);
    config["offset_fault_enabled"] = json!(false);
    config["phase_loss_enabled"] = json!(false);
    config["electrical_fault_enabled"] = json!(false);
    config["phase_loss_duration_us"] = json!(0);
    for (kind, enabled, latch) in [
        (
            "phase_current",
            "phase_current_protection_enabled",
            "current_fault_latched",
        ),
        ("bus_voltage", "bus_protection_enabled", "bus_fault_latched"),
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
    ] {
        let entries: Vec<_> = faults
            .iter()
            .filter(|f| f["detection"]["kind"] == kind)
            .collect();
        if entries.len() > 1 {
            errors.push(problem("design.faults", format!("{kind} 不允许重复配置。")));
        }
        config[latch] = json!(entries.first().is_some_and(|f| f["latched"] == true));
        if selected {
            config[enabled] = json!(!entries.is_empty());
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
    }
    if !selected && faults.iter().any(|f| !f["detection"].is_null()) {
        errors.push(problem(
            "design.faults",
            "请移除旧错误码条目，不能将旧全局保护与逐项故障策略混用。",
        ));
    }
    let current_period = f64::from(sample_period) * f64::from(divider);
    let mut longest_period = current_period;
    if speed {
        let motion = params("app-motion");
        let outer = number(
            &motion["outerHz"],
            "app-motion.outerHz",
            0.0,
            f32::MAX as f64,
            true,
            &mut errors,
        );
        let speed_divider = integer(
            if outer > 0.0 { current_hz / outer } else { 0.0 },
            "app-motion.outerHz",
            65536.0,
            &mut errors,
        );
        longest_period = current_period * f64::from(speed_divider);
        let output_axis = capabilities["speed"]["axis"] == "output";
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
                "编码器有效期必须覆盖至少一次电流环采样间隔。",
            ));
        }
        let speed_limit = match crate::model::max_output_speed_rad_s(project) {
            Ok(limit) => number(
                &json!(limit),
                "actuator.motor.maxSpeedRpm",
                0.0,
                f32::MAX as f64,
                true,
                &mut errors,
            ),
            Err(error) => {
                errors.push(problem("actuator.motor.maxSpeedRpm", error));
                0.0
            }
        };
        config["speed_observer"] = json!({"bandwidth_hz":capabilities["speed"]["bandwidthHz"],"max_sample_interval_s":sensor_timeout*1e-6,"direction":1});
        config["speed"] = json!({"kp":number(&motion["speedKp"],"app-motion.speedKp",0.0,f32::MAX as f64,false,&mut errors),"ki":number(&motion["speedKi"],"app-motion.speedKi",0.0,f32::MAX as f64,false,&mut errors),"kd":number(&motion["speedKd"],"app-motion.speedKd",0.0,f32::MAX as f64,false,&mut errors),"current_limit_a":limit,"speed_limit_rad_s":speed_limit});
        config["speed_output_axis"] = json!(output_axis);
        config["speed_divider"] = json!(speed_divider);
    }
    let timeout = if params("app-motion")["commandSource"] == "communication" {
        if project["instances"]["app-comms"]["enabled"] != true
            || project["instances"]["app-comms"]["runtimeEnabled"] != true
        {
            errors.push(problem(
                "app-comms.enabled",
                "通信命令来源需要明确启用通信模块。",
            ));
        }
        number(
            &params("app-comms")["timeoutMs"],
            "app-comms.timeoutMs",
            0.0,
            2147483.647,
            true,
            &mut errors,
        ) * 1000.0
    } else {
        2.0 * longest_period + f64::from(sample_period)
    };
    config["command_timeout_us"] = json!(integer(
        timeout,
        if params("app-motion")["commandSource"] == "communication" {
            "app-comms.timeoutMs"
        } else {
            "hw-board.pwmHz"
        },
        2147483647.0,
        &mut errors
    ));
    config["current"]["angle_delay_cycles"] = json!(0.0);
    for (module, key) in [("foc-filter", "children"), ("foc-compensation", "children")] {
        if project["instances"][module]["enabled"] != true {
            continue;
        }
        let mut delay_count = 0;
        for child in array(&params(module)[key])
            .iter()
            .filter(|child| child["compiled"] == true)
        {
            if module == "foc-compensation" && child["type"] == "angle_delay" {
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
                        "角度延迟补偿只允许一个实例，且必须连接电角度反馈。",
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
                    "当前新代码库尚未实现已选择的滤波或补偿功能，不能静默忽略。",
                ));
            }
        }
    }
    if project["instances"]["foc-observer"]["enabled"] == true {
        for child in array(&params("foc-observer")["children"])
            .iter()
            .filter(|child| child["compiled"] == true)
        {
            if !speed || child["type"] != capabilities["speed"]["functionId"] {
                errors.push(problem(
                    &format!("foc-observer.children.{}", text(&child["id"])),
                    "当前新代码库只执行速度环明确依赖的单个机械角锁相环；其他已选观测器尚未接入。",
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(json!({"speedEnabled":speed,"config":config,"capabilities":capabilities}))
    } else {
        Err(errors)
    }
}
pub fn inspect(root: &Path, project: &Value) -> Value {
    eprintln!("STAGE inspect-start root={}", root.display());
    let mut source: Vec<Value> = crate::model_validation::validate_project(project)
        .into_iter()
        .filter(|issue| issue["level"] == "error")
        .collect();
    eprintln!("STAGE inspect-library root={}", root.display());
    let identity = match library_identity(root) {
        Ok(identity) => identity,
        Err(error) => {
            source.push(problem("library", error));
            Value::Null
        }
    };
    eprintln!("STAGE inspect-config");
    let values = match configuration(project) {
        Ok(values) => values,
        Err(errors) => {
            source.extend(errors);
            Value::Null
        }
    };
    let mut seen = BTreeSet::new();
    source.retain(|issue| seen.insert(format!("{}:{}", text(&issue["id"]), text(&issue["path"]))));
    eprintln!("STAGE inspect-board");
    let adapter = super::foc_board::inspect(project);
    let mut integration = array(&adapter["issues"]).to_vec();
    if !project["build"]["lto"].is_boolean() {
        integration.push(problem("build.lto", "请明确设置 LTO 开关。"));
    }
    let issues: Vec<Value> = source.iter().chain(integration.iter()).cloned().collect();
    let supported = source.is_empty() && integration.is_empty();
    json!({"template":TARGET,"sourceReady":source.is_empty(),"supported":supported,"firmwareReady":supported,"sourceIssues":source,"integrationIssues":integration,"issues":issues,"unsupported":issues.iter().map(|issue|issue["message"].clone()).collect::<Vec<_>>(),"parameters":values,"adapter":adapter,"codeLibrary":identity,"applied":[],"notes":["源码仅由当前工程配置与最小 FOC 新实现生成。只有当前接线通过新板级适配校验时才允许构建可烧录镜像。"]})
}
fn c_value(value: &Value, key: &str) -> Result<String, String> {
    match value {
        Value::Bool(value) => Ok(if *value { "true" } else { "false" }.into()),
        Value::Number(value) => {
            let value = value
                .as_f64()
                .filter(|value| value.is_finite())
                .ok_or("最小 FOC 配置包含无效数值。")?;
            if key == "angle_source" {
                return Ok(if value == 1.0 {
                    "ANGLE_ENCODER"
                } else {
                    "ANGLE_FORCED"
                }
                .into());
            }
            if matches!(
                key,
                "offset_samples"
                    | "model"
                    | "baud"
                    | "tx_port"
                    | "tx_pin"
                    | "rx_port"
                    | "rx_pin"
                    | "de_port"
                    | "de_pin"
                    | "retry_us"
                    | "fresh_us"
                    | "temperature_models"
                    | "sample_period_us"
                    | "current_divider"
                    | "command_timeout_us"
                    | "speed_divider"
                    | "direction"
                    | "pwm_hz"
                    | "deadtime_ns"
                    | "adc_clock_hz"
                    | "adc_bits"
                    | "request_byte"
                    | "header_byte"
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
                    | "fresh_timeout_us"
                    | "startup_delay_us"
            ) {
                Ok(format!("{}", value as u32))
            } else {
                Ok(format!("{value:.9e}f"))
            }
        }
        Value::Array(values) => Ok(format!(
            "{{{}}}",
            values
                .iter()
                .map(|value| c_value(value, key))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ")
        )),
        Value::Object(values) => Ok(format!(
                "{{\n{}\n}}",
                values
                    .iter()
                    .map(|(key, value)| c_value(value, key)
                        .map(|value| format!("    .{key} = {value}")))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(",\n")
            )),
        _ => Err("最小 FOC 配置含未确定的数值。".into()),
    }
}
pub fn write_project(
    library_root: &Path,
    root: &Path,
    project: &Value,
) -> Result<Vec<Value>, String> {
    let library = Library::open(library_root)?;
    let values = configuration(project).map_err(|errors| {
        errors
            .iter()
            .map(|error| text(&error["message"]))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let speed = values["speedEnabled"] == true;
    eprintln!("STAGE inspect-board");
    let adapter = super::foc_board::inspect(project);
    let board_ready = adapter["ready"] == true;
    let ethercat = true;
    let drivers = &project["instances"]["hw-drivers"]["parameters"];
    let encoder_vendor = match text(&drivers["motorEncoderVendor"]) {
        "gongwang" => "gw",
        "jingang" => "jg",
        other => other,
    };
    let torque_model = text(&drivers["torqueSensorModel"]).to_ascii_lowercase();
    let torque_vendor = if torque_model.contains("kw") {
        "kw"
    } else if torque_model.contains("xh") {
        "xh"
    } else if torque_model.contains("ld") {
        "ld"
    } else if torque_model.contains("smh") {
        "smh"
    } else {
        ""
    };
    let modulation_vendor = text(&project["instances"]["foc-modulation"]["parameters"]["method"]);
    let mut files = Vec::new();
    let mut units = Vec::new();
    let mut include_dirs = BTreeSet::from(["firmware/include".to_owned()]);
    for file in array(&library.manifest["files"])
        .iter()
        .filter(|file| match text(&file["feature"]) {
            "speed" => speed,
            "stm32h745-neo" => {
                board_ready && !(ethercat && text(&file["path"]).ends_with("/park.c"))
            }
            "ethercat" => board_ready && ethercat,
            _ => true,
        })
        .filter(|file| match text(&file["vendor"]) {
            "" => true,
            vendor => {
                vendor == encoder_vendor || vendor == torque_vendor || vendor == modulation_vendor
            }
        })
    {
        let relative = text(&file["path"]);
        let output = root.join("firmware").join(relative);
        let kind = Path::new(relative)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap();
        let content = std::fs::read(library.path(relative)?).map_err(|error| error.to_string())?;
        if board_ready && matches!(kind, "ld" | "sct") {
            let core = Path::new(relative)
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            let linker = super::flash::linker(
                std::str::from_utf8(&content).map_err(|error| error.to_string())?,
                kind,
                core,
                &adapter["flash"],
            )?;
            write(
                &output,
                if project["build"]["lto"] == true && kind == "sct" {
                    super::flash::arm_lto_linker(&linker)
                } else {
                    linker
                },
            )?;
        } else {
            write(&output, content)?;
        }
        let id = text(&file["moduleId"]);
        if let Some(parent) = Path::new(relative).parent() {
            include_dirs.insert(format!(
                "firmware/{}",
                parent.to_string_lossy().replace('\\', "/")
            ));
        }
        let core = file
            .get("core")
            .unwrap_or(&project["execution"]["assignments"][id]);
        files.push(json!({"moduleId":id,"title":file["title"],"layer":file["layer"],"core":core,"kind":kind,"path":output,"primary":true,"libraryVersion":library.identity["version"]}));
        if kind == "c" {
            units.push(json!({"moduleId":id,"source":format!("firmware/{relative}"),"core":core,"optimization":project["build"]["moduleOptimizations"].get(id).unwrap_or(&project["build"]["optimization"])}));
        }
    }
    if board_ready {
        let path = root.join("firmware/include/flash_layout.h");
        write(&path, super::flash::header(&adapter["flash"]))?;
        write_json(
            &root.join("build/reports/flash-layout.json"),
            &adapter["flash"],
        )?;
        files.push(json!({"moduleId":"hw-platform","title":"FLASH 扇区分配","layer":"hardware","kind":"h","path":path,"primary":false}));
    }
    let feature_path = root.join("firmware/include/features.h");
    write(
        &feature_path,
        format!(
            "#ifndef FEATURES_H\n#define FEATURES_H\n#define ABD_ENABLE_SPEED {}\n#define ABD_ENABLE_ETHERCAT {}\n#endif\n",
            u8::from(speed),
            u8::from(ethercat)
        ),
    )?;
    let config_relative = "firmware/application/runtime/project_config.c";
    let config_path = root.join(config_relative);
    write(
        &config_path,
        format!(
            "#include \"drive.h\"\n\nconst DriveConfig project_config = {};\n",
            c_value(&values["config"], "")?
        ),
    )?;
    for (kind, path) in [("h", feature_path), ("c", config_path)] {
        files.push(json!({"moduleId":"app-runtime","title":"运行","layer":"application","core":project["execution"]["assignments"]["app-runtime"],"kind":kind,"path":path,"primary":true,"libraryVersion":library.identity["version"]}));
    }
    units.push(json!({"moduleId":"app-runtime","source":config_relative,"core":project["execution"]["assignments"]["app-runtime"],"optimization":project["build"]["moduleOptimizations"].get("app-runtime").unwrap_or(&project["build"]["optimization"])}));
    if board_ready {
        let relative = "firmware/hardware/platform/stm32h745/board_project_config.c";
        let path = root.join(relative);
        let drivers = &project["instances"]["hw-drivers"]["parameters"];
        let resource_id = text(&drivers["motorEncoderResource"]);
        let bitrate = drivers["motorEncoderBitrate"].as_u64().unwrap_or(0);
        let resource = project["instances"]["hw-board"]["parameters"]["resources"]
            .as_array()
            .and_then(|list| list.iter().find(|row| text(&row["id"]) == resource_id));
        let encoder_uart = match (resource, bitrate > 0) {
            (Some(row), true) => {
                let pin = |key: &str| -> (u8, u8) {
                    let name = text(&row["pins"][key]);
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
                let instance: u8 = text(&row["instance"])
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
                format!(
                    ".instance = {}u, .baud = {}u, .tx_port = {}u, .tx_pin = {}u, .rx_port = {}u, .rx_pin = {}u, .rs485 = true, .de_port = {}u, .de_pin = {}u",
                    instance,
                    bitrate,
                    pin("TX").0,
                    pin("TX").1,
                    pin("RX").0,
                    pin("RX").1,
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
        let predrv = format!(
            ".port = {}u, .pin = {}u, .enable_high = {}",
            gate_port,
            gate_number,
            text(&drivers["gateDriverEnableLevel"]) == "high"
        );
        write(
            &path,
            format!(
                "#include \"peripherals.h\"\n#include \"encoder.h\"\nconst BoardConfig board_config = {};\nconst EncoderConfig encoder_config = {};\nconst UartConfig encoder_uart = {{{}}};\n#include \"torque.h\"\nconst TorqueUartConfig torque_uart_config = {};\n#include \"predrv.h\"\nconst PredrvConfig predrv_config = {{{}}};\n",
                c_value(&adapter["parameters"], "")?,
                c_value(&adapter["encoder"], "")?,
                encoder_uart,
                c_value(&adapter["torque"], "")?,
                predrv
            ),
        )?;
        files.push(json!({"moduleId":"hw-board","title":"外设","layer":"hardware","core":"cm7","kind":"c","path":path,"primary":true,"libraryVersion":library.identity["version"]}));
        units.push(json!({"moduleId":"hw-board","source":relative,"core":"cm7","optimization":project["build"]["moduleOptimizations"].get("hw-board").unwrap_or(&project["build"]["optimization"])}));
        write_json(&root.join("build/reports/board-config.json"), &adapter)?;
    }
    write_json(&root.join("build/reports/runtime-config.json"), &values)?;
    write_json(
        &root.join("build/reports/execution-plan.json"),
        &json!({"entrypoint":"drive_step","trigger":"phase-current-adc-frame","samplePeriodUs":values["config"]["sample_period_us"],"currentDivider":values["config"]["current_divider"],"speedDivider":values["config"]["speed_divider"],"requiresBoardAdapter":!board_ready,"adapter":if board_ready{json!(super::foc_board::ADAPTER)}else{Value::Null}}),
    )?;
    write_json(
        &root.join("build/reports/code-library.json"),
        &library.identity,
    )?;
    write(
        &root.join("README.md"),
        "# Current-project FOC source

This source was generated only from the supplied project and the firmware source library. A board adapter is still required; this is not a flashable firmware image.

Call drive_step once per simultaneous ADC phase-current frame, with measured monotonic microseconds. Motor encoder direction is established by the explicit calibration procedure. The board adapter must normalize output_angle_rad to the same positive mechanical output-axis direction as speed commands before setting output_valid. No previous board wiring, offsets, motor parameters, or calibration are assumed.

All selected control units must execute on one core. The generated build-manifest.json lists every source and required include directory.
",
    )?;
    write_json(
        &root.join("build/reports/build-manifest.json"),
        &json!({"schemaVersion":1,"artifactKind":if board_ready{"firmware"}else{"module-library"},"firmwareReady":false,"template":TARGET,"adapter":adapter,"projectFingerprint":crate::model::configuration_fingerprint(project),"codeLibrary":library.identity,"mcu":project["target"]["mcu"],"modules":units,"includeDirs":include_dirs,"coreConfigs":if board_ready{super::foc_board::effective_core_configs(project)}else{project["instances"]["hw-platform"]["parameters"]["coreConfigs"].clone()},"memoryPolicy":if board_ready{super::foc_board::memory_policy()}else{Value::Null},"compiler":project["build"]["compiler"],"version":project["build"]["version"],"lto":project["build"]["lto"],"optimization":project["build"]["optimization"]}),
    )?;
    Ok(files)
}
pub fn generate(library_root: &Path, output: &Path, project: &Value) -> Result<Value, String> {
    let report = inspect(library_root, project);
    if report["sourceReady"] != true {
        return Err(array(&report["sourceIssues"])
            .iter()
            .map(|issue| text(&issue["message"]))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let root = output;
    let files = write_project(library_root, root, project)?;
    let manifest = json!({"id":id,"root":root,"status":"generated","template":TARGET,"profile":project["name"],"mcu":project["target"]["mcu"],"projectFingerprint":crate::model::configuration_fingerprint(project),"codeLibrary":report["codeLibrary"],"artifactKind":"module-library","firmwareReady":false,"generatedFiles":files,"memoryPolicy":report["adapter"]["memoryPolicy"],"artifacts":[],"applied":report["applied"],"unsupported":report["unsupported"],"notes":report["notes"],"createdAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)});
    write_json(&root.join("build/reports/project.json"), project)?;
    write_json(&root.join("build/reports/manifest.json"), &manifest)?;
    Ok(json!({"id":id,"root":root,"manifest":manifest}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixtures() -> Vec<Value> {
        serde_json::from_str(include_str!("fixtures.json")).unwrap()
    }
    #[test]
    fn angle_delay_is_generated_and_other_compensations_remain_rejected() {
        let mut project = crate::example_document();
        project["instances"]["foc-compensation"] = json!({"enabled":true,"runtimeEnabled":true,"parameters":{"children":[{"id":"delay","type":"angle_delay","compiled":true,"enabled":true,"routing":{"source":"feedback.angle"},"parameters":{"delayCycles":1.5}}]}});
        assert_eq!(
            configuration(&project).unwrap()["config"]["current"]["angle_delay_cycles"],
            1.5
        );
        project["instances"]["foc-compensation"]["parameters"]["children"][0]["enabled"] =
            json!(false);
        assert_eq!(
            configuration(&project).unwrap()["config"]["current"]["angle_delay_cycles"],
            0.0
        );
        project["instances"]["foc-compensation"]["parameters"]["children"][0]["parameters"]["delayCycles"] =
            Value::Null;
        assert!(configuration(&project).is_err());
        project["instances"]["foc-compensation"]["parameters"]["children"][0]["type"] =
            json!("friction");
        assert!(configuration(&project).is_err());
    }
    #[test]
    fn missing_explicit_values_and_wrong_dependencies_never_fall_back() {
        let fixtures = fixtures();
        for path in [
            vec!["instances", "hw-board", "parameters", "adcReferenceV"],
            vec![
                "instances",
                "app-calibration",
                "parameters",
                "electricalZeroCurrentA",
            ],
        ] {
            let mut project = fixtures[0].clone();
            let mut value = &mut project;
            for key in &path[..path.len() - 1] {
                value = &mut value[*key];
            }
            value[path[path.len() - 1]] = Value::Null;
            assert!(configuration(&project).is_err());
        }
        let mut project = fixtures[1].clone();
        project["instances"]["foc-observer"]["parameters"]["children"] = json!([]);
        assert!(
            configuration(&project)
                .unwrap_err()
                .iter()
                .any(|issue| issue["id"] == "foc-speed-pll-required")
        );
        let mut project = fixtures[1].clone();
        project["instances"]["foc-feedback"]["parameters"]["angleSource"] = json!("forced");
        assert!(
            configuration(&project)
                .unwrap_err()
                .iter()
                .any(|issue| issue["id"] == "foc-speed-angle-source")
        );
        let mut project = fixtures[0].clone();
        project["catalog"]["actuators"][0]["motor"]["resistanceOhm"] = Value::Null;
        assert!(configuration(&project).is_err());
    }
}
