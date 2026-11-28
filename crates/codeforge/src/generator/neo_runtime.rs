use super::{at, modules, write, write_json};
use serde_json::{Value, json};
use std::path::Path;

fn flag(project: &Value, module: &str, key: &str) -> Result<bool, String> {
    at(project, module, key)
        .as_bool()
        .ok_or_else(|| format!("{module}.{key} 必须显式配置；请重新导入旧工程以迁移实际运行功能。"))
}
fn bounded(project: &Value, module: &str, key: &str, min: f64, max: f64) -> Result<f64, String> {
    let n = modules::finite(at(project, module, key), &format!("{module}.{key}"))?;
    if n < min || n > max {
        return Err(format!("{module}.{key} 必须在 {min}–{max} 范围内。"));
    }
    Ok(n)
}
pub fn configuration(project: &Value) -> Result<Value, String> {
    let driver = crate::model::active_equipment(project, "drivers");
    let min = modules::bounded(&driver["busVoltageMinV"], "驱动器最低母线电压", 0.0, 1000.0)?;
    let max = modules::bounded(&driver["busVoltageMaxV"], "驱动器最高母线电压", 0.0, 1000.0)?;
    if max <= min {
        return Err("驱动器最高母线电压必须大于最低母线电压。".into());
    }
    let samples = super::timing::adc_offset_samples(project)?;
    let limits = rtcore::control_timing::resolve(project, 50.0)
        .map_err(|e| format!("app-scheduler.{} {}", e.key, e.message))?;
    let irq_budget = limits.budget_us;
    let irq_interval = limits.interval_us;
    if irq_interval > 100 {
        let key = if at(
            project,
            "app-scheduler",
            rtcore::control_timing::INTERVAL_PERCENT,
        )
        .is_null()
        {
            "controlIrqIntervalLimitUs"
        } else {
            rtcore::control_timing::INTERVAL_PERCENT
        };
        return Err(format!(
            "app-scheduler.{key} NEO 固定目标的最大间隔不能超过 200%（100 μs）。"
        ));
    }
    let zeroing = at(project, "app-params", "zeroing")
        .as_array()
        .ok_or("app-params.zeroing 必须显式选择标零功能，可留空。")?;
    if zeroing
        .iter()
        .any(|item| !matches!(item.as_str(), Some("output_zero" | "torque_zero")))
    {
        return Err("app-params.zeroing 包含未实现的标零功能。".into());
    }
    if !zeroing.is_empty() && at(project, "app-params", "zeroSamples").as_f64() != Some(1.0) {
        return Err("app-params.zeroSamples 当前板级标零使用一个有效样本，必须设置为 1；多样本平均尚未接入。".into());
    }
    let motor = &modules::actuator(project)["motor"];
    let driver = crate::model::active_equipment(project, "drivers");
    let positive_limit = |value: &Value, label: &str| {
        value
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or_else(|| format!("无法确定{label}，请填写有效的正数边界。"))
    };
    let motor_limit = positive_limit(&motor["maxCurrentA"], "电机峰值电流")?;
    let driver_limit = positive_limit(&driver["maxCurrentA"], "驱动器配置电流上限")?;
    let protection_limit = driver_limit;

    let offset_tolerance =
        bounded(project, "app-fault", "adcOffsetTolerancePercent", 0.0, 49.0)? / 100.0;
    let rail_margin = 0.002;
    let measurement_limit = (0.5 - offset_tolerance - rail_margin) * 3.3 / 0.025;
    if measurement_limit <= 0.0 {
        return Err("零偏容差超出有效电流测量量程。".into());
    }
    let current_ceiling = motor_limit
        .min(driver_limit)
        .min(protection_limit)
        .min(measurement_limit);
    let current_limit = current_ceiling;
    let kt = 1.5
        * modules::finite(&motor["polePairs"], "极对数")?
        * modules::finite(&motor["fluxWb"], "磁链")?;
    if at(project, "app-state", "stateMachine") == "cia402"
        && super::array(at(project, "app-state", "cia402Modes"))
            .iter()
            .any(|mode| !matches!(mode.as_str(), Some("csc" | "csv" | "csp" | "cst" | "pd")))
    {
        return Err("app-state.cia402Modes 包含尚未实现的 CiA 402 模式，不能生成该固件。".into());
    }
    let mut modes = 0u32;
    for mode in modules::motion_supported_modes(project) {
        let cia_key = match mode.as_str().unwrap_or("") {
            "current" => "csc",
            "speed" => "csv",
            "position" => "csp",
            "torque_feedback" => "cst",
            "impedance" => "pd",
            _ => "",
        };
        if mode != "calibration"
            && at(project, "app-state", "stateMachine") == "cia402"
            && !super::array(at(project, "app-state", "cia402Modes")).contains(&json!(cia_key))
        {
            continue;
        }
        modes |= match mode.as_str().unwrap_or("") {
            "current" => 1,
            "speed" => 2,
            "position" => 4,
            "torque_feedback" => 8,
            "impedance" => 16,
            "calibration" => 32,
            _ => return Err("配置的控制环包含未实现模式。".into()),
        };
    }
    if modes & 31 == 0 {
        return Err("app-state.cia402Modes 未选择已实现且具有控制环的运行模式。".into());
    }
    Ok(json!({
        "profilingEnabled":flag(project,"app-scheduler","profilingEnabled")?,
        "eventLogEnabled":flag(project,"app-scheduler","eventLogEnabled")?,
        "controlIrqBudgetUs":irq_budget as u32,"controlIrqIntervalLimitUs":irq_interval as u32,
        "busVoltageProtectionEnabled":flag(project,"app-fault","busVoltageProtectionEnabled")?,
        "phaseCurrentProtectionEnabled":flag(project,"app-fault","phaseCurrentProtectionEnabled")?,
        "outputZeroEnabled":zeroing.contains(&json!("output_zero")),"torqueZeroEnabled":zeroing.contains(&json!("torque_zero")),
        "busVoltageMinV":min,"busVoltageMaxV":max,"adcOffsetSamples":samples,
        "adcOffsetTolerance":offset_tolerance,
        "adcRailMargin":rail_margin,
        "controlDeadlineUs":(bounded(project,"app-communication","timeoutMs",1.0,1000.0)?*1000.0).round() as u32,
        "currentLimitA":current_limit,"currentLimitCeilingA":current_ceiling,
        "currentLimitBounds":{"motorA":motor_limit,"driverA":driver_limit,"protectionA":protection_limit,"measurementA":measurement_limit},
        "torqueConstantNmA":kt,"allowedModes":modes
    }))
}
pub fn render(project: &Value) -> Result<String, String> {
    let cfg = configuration(project)?;
    let mut lines = vec![
        "#ifndef ABD_RUNTIME_CONFIG_H".to_string(),
        "#define ABD_RUNTIME_CONFIG_H".to_string(),
    ];
    for (name, key, integer) in [
        ("RUNTIME_PROFILING_ENABLED", "profilingEnabled", true),
        ("RUNTIME_EVENT_LOG_ENABLED", "eventLogEnabled", true),
        ("CONTROL_IRQ_BUDGET_US", "controlIrqBudgetUs", true),
        (
            "CONTROL_IRQ_INTERVAL_LIMIT_US",
            "controlIrqIntervalLimitUs",
            true,
        ),
        (
            "BUS_VOLTAGE_PROTECTION_ENABLED",
            "busVoltageProtectionEnabled",
            true,
        ),
        (
            "PHASE_CURRENT_PROTECTION_ENABLED",
            "phaseCurrentProtectionEnabled",
            true,
        ),
        ("OUTPUT_ZERO_ENABLED", "outputZeroEnabled", true),
        ("TORQUE_ZERO_ENABLED", "torqueZeroEnabled", true),
        ("BUS_VOLTAGE_MIN_V", "busVoltageMinV", false),
        ("BUS_VOLTAGE_MAX_V", "busVoltageMaxV", false),
        ("ADC_OFFSET_SAMPLES", "adcOffsetSamples", true),
        ("ADC_OFFSET_TOLERANCE", "adcOffsetTolerance", false),
        ("ADC_RAIL_MARGIN", "adcRailMargin", false),
        ("CONTROL_DEADLINE_US", "controlDeadlineUs", true),
        ("APPLICATION_CURRENT_LIMIT_A", "currentLimitA", false),
        ("MOTOR_TORQUE_CONSTANT_NM_A", "torqueConstantNmA", false),
        ("ALLOWED_MODES", "allowedModes", true),
    ] {
        let v = if let Some(b) = cfg[key].as_bool() {
            if b { "1".into() } else { "0".into() }
        } else {
            modules::c_value(&cfg[key], integer)?
        };
        lines.push(format!("#define ABD_{name} {v}"));
    }
    lines.extend([
        "#define ABD_RUNTIME_EVENT_CAPACITY 64u".into(),
        "#endif".into(),
        String::new(),
    ]);
    Ok(lines.join("\n"))
}
pub fn emit(root: &Path, project: &Value) -> Result<Value, String> {
    let policy = configuration(project)?;
    write(&root.join("include/abd_runtime_config.h"), render(project)?)?;
    let modules:Vec<_>=project["instances"].as_object().ok_or("缺少模块配置")?.iter().filter(|(_,v)|v["enabled"]==true).map(|(id,v)|json!({"id":id,"runtimeEnabled":v["runtimeEnabled"],"parameters":v["parameters"]})).collect();
    let features = json!({"version":1,"target":"neo75h-kw-v1","modules":modules,"runtimePolicy":policy,
        "requiredBehavior":["ADC 零偏校准与饱和检查","传感器数据有效期检查","电流给定与通信指令有效期检查","有限数值检查","启动需完成电角度校准","故障关断、锁存、显式复位；不自动使能","控制器电流限幅、积分限幅与饱和停止积分"],
        "boardBinding":{"adcReferenceV":3.3,"busVoltageDivider":19,"currentVoltageFraction":0.45,"currentLoopHz":20000,"applicationHz":1000,"maximumMotionStepMs":10,"jlinkFeedbackIntervalMs":10,"torqueUploadRetryMs":10,"jlinkLeaseRangeMs":[20,200]}});
    write_json(&root.join("firmware-features.json"), &features)?;
    Ok(features)
}
