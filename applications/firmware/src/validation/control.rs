use super::*;
use crate::{model::active_equipment, runtime_configuration::observer_uses_model_angle};

pub(super) fn calibration_enabled(project: &Value, procedure: &str) -> bool {
    let params = parameters(project, "app-calibration");
    let compiled = array(&params["procedures"]);
    let allowed = params
        .get("enabledProcedures")
        .map(array)
        .unwrap_or(compiled);
    running(project, "app-calibration")
        && compiled.iter().any(|value| value == procedure)
        && allowed.iter().any(|value| value == procedure)
}
fn capability(
    project: &Value,
    issues: &mut Vec<Value>,
    key: &str,
    label: &str,
    owner: &str,
    param: &str,
) {
    let value = &parameters(project, "hw-drivers")[key];
    let module = if owner == "app-control" {
        "hw-drivers"
    } else {
        owner
    };
    let param = if owner == "app-control" { key } else { param };
    if value == "absent" {
        issues.push(issue(
            &format!("capability-{key}-{owner}"),
            "error",
            &format!("{label}依赖未满足"),
            format!("当前配置声明不具备{label}, 请更改相关功能或硬件能力"),
            module,
            param,
        ));
    } else if value != "present" {
        issues.push(issue(
            &format!("capability-{key}-{owner}"),
            "pending",
            &format!("{label}能力待确认"),
            format!("相关功能需要{label}; 目前没有确认其存在"),
            module,
            param,
        ));
    }
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let value = |id: &str, key: &str| parameters(project, id)[key].clone();
    if enabled(project, "app-scheduler")
        && let Some(hz) = value("hw-peripherals", "pwmHz")
            .as_f64()
            .filter(|hz| *hz > 0.0)
    {
        let trigger_divider = crate::generator::timing::adc_trigger_divider(project);
        let period = crate::generator::schedule::period_microseconds(hz / f64::from(trigger_divider));
        if crate::neo_pins::supported(project) && hz > 40_000. {
            if hz > 100_000. || hz.fract() != 0. || (200_000_000. / hz).fract() != 0. {
                issues.push(issue("neo-pwm-frequency","error","PWM 频率无效",
                    "NEO 的 PWM 频率不能超过 100 kHz，且应整除 200 MHz","hw-peripherals","pwmHz"));
            } else if trigger_divider == 1 {
                issues.push(issue("neo-pwm-divider","error","电流环分频无效",
                    "请将 PWM 分频到 10–40 kHz 的整数微秒采样周期，例如 100 kHz 配 5 分频","hw-peripherals","currentLoopDivider"));
            }
        }
        if ["app-fault", "app-scheduler"].iter().any(|module| {
            parameters(project, module)
                .get(crate::control_timing::BUDGET_PERCENT)
                .is_some()
                || parameters(project, module)
                    .get(crate::control_timing::INTERVAL_PERCENT)
                    .is_some()
        }) {
            if let Err(error) = crate::control_timing::resolve(project, period) {
                issues.push(issue(
                    &format!("range-app-fault-{}", error.key),
                    "error",
                    "控制时序保护设置无效",
                    error.message,
                    "app-fault",
                    error.key,
                ));
            }
        } else {
            for (key, label, min, max) in [
                ("controlIrqBudgetUs", "控制执行预算", 1.0, period),
                (
                    "controlIrqIntervalLimitUs",
                    "控制周期上限",
                    period,
                    1_000_000.0,
                ),
            ] {
                if let Some(number) = value("app-scheduler", key).as_f64()
                    && (number < min || number > max || number.fract() != 0.0)
                {
                    issues.push(issue(
                        &format!("range-app-scheduler-{key}"),
                        "error",
                        &format!("{label}超出范围"),
                        format!("应为 {min}~{max} μs 的整数"),
                        "app-scheduler",
                        key,
                    ));
                }
            }
        }
    }
    let explicit_memory = !array(&project["memory"]["layout"]["banks"]).is_empty();
    for (id, key) in [
        ("app-control", "outerHz"),
        ("app-communication", "timeoutMs"),
        ("hw-peripherals", "pwmHz"),
        ("hw-platform", "flashKiB"),
        ("hw-platform", "eraseKiB"),
        ("app-params", "motionCalibrationKiB"),
        ("app-params", "parametersKiB"),
        ("app-params", "runtimeRecordsKiB"),
    ] {
        if id == "app-control"
            && key == "outerHz"
            && parameters(project, id).get("torqueDivider").is_some()
        {
            continue;
        }
        if id == "app-communication" && crate::generator::foc::is_target(project) {
            continue;
        }
        if explicit_memory && ["hw-platform", "app-params"].contains(&id) {
            continue;
        }
        if enabled(project, id) && value(id, key).as_f64().is_some_and(|v| v <= 0.0) {
            let label = array(&catalog()["modules"])
                .iter()
                .find(|m| m["id"] == id)
                .and_then(|m| array(&m["params"]).iter().find(|p| p["key"] == key))
                .map(|p| text(&p["label"]))
                .unwrap_or(key);
            let outer = id == "app-control" && key == "outerHz";
            issues.push(issue(
                &format!("positive-{id}-{key}"),
                "error",
                "参数必须大于零",
                format!("{label}不能为零或负数"),
                if outer { "app-scheduler" } else { id },
                if outer { "" } else { key },
            ));
        }
    }
    let motion = parameters(project, "app-control");
    issues.extend(array(&super::foc_capabilities(project)["issues"]).to_vec());
    let supported = crate::generator::modules::motion_supported_modes(project);
    let active = &motion["activeMode"];
    let explicit_modes = parameters(project, "app-state")["stateMachine"] == "cia402"
        && !array(&parameters(project, "app-state")["cia402Modes"]).is_empty();
    if !explicit_modes && known(active) && !supported.contains(active) {
        issues.push(issue(
            "active-mode-support",
            "error",
            "当前模式未被支持",
            "请添加该模式对应的控制环, 或选择已配置环路支持的模式",
            "app-control",
            "activeMode",
        ));
    }
    if supported.contains(&json!("calibration"))
        && active != "calibration"
        && !enabled(project, "app-calibration")
    {
        issues.push(issue(
            "calibration-module-required",
            "error",
            "校准模式依赖校准模块",
            "支持受限校准模式时, 必须编译包含校准管理",
            "app-calibration",
            "",
        ));
    }
    if motion["commandSource"] == "communication" {
        if !enabled(project, "app-communication") {
            issues.push(issue(
                "communication-module-required",
                "error",
                "通信命令依赖通信模块",
                "当前命令来源为通信, 但通信协议模块已关闭",
                "app-communication",
                "",
            ));
        } else if !running(project, "app-communication") {
            issues.push(issue(
                "communication-runtime-required",
                "error",
                "通信命令需要运行通信模块",
                "通信模块虽已编译包含, 但其运行开关关闭",
                "app-communication",
                "",
            ));
        }
    }
    let angle = &parameters(project, "algo-current")["angleSource"];
    if angle == "encoder" {
        capability(
            project,
            &mut issues,
            "encoderCapability",
            "电机轴编码器",
            "algo-current",
            "angleSource",
        );
    }
    if angle == "observer" {
        if !enabled(project, "algo-observer") {
            issues.push(issue(
                "observer-module-required",
                "error",
                "估算角度依赖观测器",
                "当前角度源为观测器, 但状态观测模块已关闭",
                "algo-observer",
                "",
            ));
        } else if !running(project, "algo-observer") {
            issues.push(issue(
                "observer-runtime-required",
                "error",
                "估算角度需要运行观测器",
                "观测器虽已编译包含, 但其运行开关关闭",
                "algo-observer",
                "",
            ));
        }
        if observer_uses_model_angle(project) && !known(&value("algo-observer", "startupStrategy")) {
            issues.push(issue(
                "observer-startup",
                "pending",
                "观测器启动策略待确定",
                "估算角度需要明确初始位置, 低速启动和失锁退出条件",
                "algo-observer",
                "startupStrategy",
            ));
        }
    }
    if running(project, "algo-observer")
        && observer_uses_model_angle(project)
        && value("algo-observer", "startupStrategy") == "encoder_assist"
    {
        capability(
            project,
            &mut issues,
            "encoderCapability",
            "电机轴编码器",
            "algo-observer",
            "startupStrategy",
        );
    }
    if crate::control_loops::selected(project, "torque") {
        capability(
            project,
            &mut issues,
            "torqueCapability",
            "力矩传感器",
            "app-control",
            "controlLoops",
        );
    }
    if calibration_enabled(project, "hall") {
        capability(
            project,
            &mut issues,
            "encoderCapability",
            "电机轴编码器",
            "app-calibration",
            "procedures",
        );
        if value("hw-drivers", "motorEncoderType") != "hall" {
            issues.push(issue(
                "hall-calibration-type",
                "error",
                "霍尔校准需要霍尔编码器",
                "在电机轴编码器中选择霍尔方案",
                "app-calibration",
                "procedures",
            ));
        }
    }
    if ["hall"]
        .iter()
        .any(|p| calibration_enabled(project, p))
        && !positive(&value("app-calibration", "maxCurrentA"))
    {
        issues.push(issue(
            "calibration-current",
            "pending",
            "旧校准电流待迁移",
            "此旧校准流程尚未接入新的独立校准配置",
            "app-calibration",
            "maxCurrentA",
        ));
    }
    if let (Some(outer), Some(fast)) = (
        crate::schedule::background_frequency_hz(project, "control").ok(),
        fast_hz(project),
    ) {
        if outer > fast {
            issues.push(issue(
                "outer-rate",
                "error",
                "控制任务频率不能高于电流环",
                format!("应用控制为 {outer} Hz, 电流环为 {fast} Hz"),
                "app-scheduler",
                "",
            ));
        } else if !crate::generator::foc::is_target(project)
            && ((fast / outer) - (fast / outer).round()).abs() > 1e-8
        {
            issues.push(issue(
                "outer-noninteger-ratio",
                "warning",
                "外环不是电流环的整数分频",
                "需要明确独立时基, 相位和抖动处理",
                "app-scheduler",
                "",
            ));
        }
    }
    let current = crate::generator::modules::motion_current_limit(project).ok();
    if ["hall"]
        .iter()
        .any(|p| calibration_enabled(project, p))
        && current.is_some_and(|current| {
            value("app-calibration", "maxCurrentA")
                .as_f64()
                .is_some_and(|v| v > current)
        })
    {
        issues.push(issue(
            "calibration-limit",
            "error",
            "校准激励超过电流限值",
            "校准路径同样受统一输出边界约束",
            "app-calibration",
            "maxCurrentA",
        ));
    }
    if let (Some(min), Some(max)) = (
        value("algo-modulation", "dutyMin").as_f64(),
        value("algo-modulation", "dutyMax").as_f64(),
    ) && min >= max
    {
        issues.push(issue(
            "duty-range",
            "error",
            "占空比上下界冲突",
            "最小占空比必须小于最大占空比",
            "algo-modulation",
            "dutyMin",
        ));
    }
    if value("hw-peripherals", "resetOutputDisabled") != true {
        issues.push(issue(
            "reset-output",
            "error",
            "必须保持复位默认关断",
            "在配置, 必要校准与状态许可完成前, 不允许自动输出",
            "hw-peripherals",
            "resetOutputDisabled",
        ));
    }
    if !explicit_memory {
        let sizes = [
            ("app-params", "motionCalibrationKiB"),
            ("app-params", "parametersKiB"),
            ("app-params", "runtimeRecordsKiB"),
            ("hw-platform", "firmwareReserveKiB"),
        ];
        if let Some(erase) = value("hw-platform", "eraseKiB")
            .as_f64()
            .filter(|v| *v > 0.0)
        {
            for (id, key) in sizes {
                if let Some(size) = value(id, key).as_f64().filter(|v| *v >= 0.0)
                    && (size / erase - (size / erase).round()).abs() > 1e-8
                {
                    issues.push(issue(
                        &format!("alignment-{key}"),
                        "error",
                        "存储区未按擦除粒度对齐",
                        format!("{key} 为 {size} KiB, 规划擦除粒度为 {erase} KiB"),
                        id,
                        key,
                    ));
                }
            }
        }
        let values = sizes
            .iter()
            .map(|(id, key)| value(id, key).as_f64().filter(|v| *v >= 0.0))
            .collect::<Option<Vec<_>>>();
        if let (Some(values), Some(flash)) = (
            values,
            value("hw-platform", "flashKiB")
                .as_f64()
                .filter(|v| *v > 0.0),
        ) {
            let total = values.iter().sum::<f64>();
            if !total.is_finite() || total > flash {
                issues.push(issue(
                    "storage-capacity",
                    "error",
                    "Flash 规划超过总容量",
                    format!("数据与代码预留合计 {total} KiB, 可规划容量为 {flash} KiB"),
                    "hw-platform",
                    "flashKiB",
                ));
            }
        } else {
            issues.push(issue(
                "storage-layout-incomplete",
                "pending",
                "存储布局待补齐",
                "只有三个数据区, 代码升级预留及 Flash 总量都已知, 才能检查容量关系",
                "hw-platform",
                "",
            ));
        }
    }
    if motion["positionFeedback"] == "output_encoder" {
        capability(
            project,
            &mut issues,
            "outputEncoderCapability",
            "输出轴编码器",
            "app-control",
            "positionFeedback",
        );
    }
    current_loop(project, &mut issues);
    calibration(project, &mut issues);
    compensation(project, &mut issues);
    comms(project, &mut issues);
    cia402(project, &mut issues);
    validate_faults(project, &mut issues);
    issues
}
fn current_loop(project: &Value, issues: &mut Vec<Value>) {
    if !running(project, "algo-current") {
        return;
    }
    let params = parameters(project, "algo-current");
    let bandwidth = params["bandwidthHz"].as_f64();
    if !params["bandwidthHz"].is_null() && !positive(&params["bandwidthHz"]) {
        issues.push(issue(
            "current-loop-bandwidth-range",
            "error",
            "电流环带宽无效",
            "带宽必须是大于零的有限频率, 单位为 Hz",
            "algo-current",
            "bandwidthHz",
        ));
    }
    if let Some(rate) = sample_hz(project) {
        if bandwidth.is_some_and(|v| v > 0.0 && v >= rate / 2.0) {
            issues.push(issue("current-loop-bandwidth-sampling","error","带宽达到或超过采样限制",format!("当前电流环采样频率为 {rate} Hz, 带宽必须小于其一半. 满足此条件仍不能证明闭环稳定"),"algo-current","bandwidthHz"));
        }
    } else {
        issues.push(issue(
            "current-loop-sampling-incomplete",
            "pending",
            "电流环采样周期待确定",
            "在采样与 PWM 中填写有效的 PWM 频率和电流环分频, 以确定采样周期",
            "hw-peripherals",
            "pwmHz",
        ));
    }
    let actuator = active_equipment(project, "actuators");
    let mut missing = Vec::new();
    if actuator.is_null() {
        missing.push("当前执行器");
    }
    for (key, label) in [
        ("resistanceOhm", "电机相电阻 R"),
        ("inductanceDH", "d 轴电感 Ld"),
        ("inductanceQH", "q 轴电感 Lq"),
    ] {
        if !positive(&actuator["motor"][key]) {
            missing.push(label);
        }
    }
    if !missing.is_empty() {
        issues.push(issue("current-loop-motor-parameters","pending","电流环电机参数待补齐",format!("请先选择执行器, 并补齐其电机参数: {}. 内部增益保持未知, 不使用预设库中的其他执行器或旧 PI 值代替",missing.join(",")),"algo-current",""));
    } else if bandwidth.is_some_and(|v| {
        v > 0.0
            && ["resistanceOhm", "inductanceDH", "inductanceQH"]
                .iter()
                .any(|key| {
                    !(2.0 * std::f64::consts::PI * v * actuator["motor"][key].as_f64().unwrap())
                        .is_finite()
                })
    }) {
        issues.push(issue(
            "current-loop-gain-range",
            "error",
            "内部增益超出数值范围",
            "带宽与电机参数的乘积无法形成有效的有限增益, 请检查单位和数量级",
            "algo-current",
            "bandwidthHz",
        ));
    }
}
fn calibration(project: &Value, issues: &mut Vec<Value>) {
    let params = parameters(project, "app-calibration");
    let compiled = array(&params["procedures"]);
    let allowed = params
        .get("enabledProcedures")
        .map(array)
        .unwrap_or(compiled);
    let options = array(&catalog()["modules"])
        .iter()
        .find(|m| m["id"] == "app-calibration")
        .and_then(|m| {
            array(&m["params"])
                .iter()
                .find(|p| p["key"] == "procedures")
        })
        .map(|p| array(&p["options"]))
        .unwrap_or(&[]);
    let unavailable = allowed
        .iter()
        .filter(|p| !compiled.contains(p))
        .map(|p| {
            options
                .iter()
                .find(|o| o["value"] == *p)
                .map(|o| text(&o["label"]))
                .unwrap_or(text(p))
        })
        .collect::<Vec<_>>();
    if !unavailable.is_empty() {
        issues.push(issue(
            "calibration-runtime-not-compiled",
            "error",
            "保存的校准选项不一致",
            format!("{}尚未添加. 请重新添加对应校准项", unavailable.join(",")),
            "app-calibration",
            "enabledProcedures",
        ));
    }
    if enabled(project, "app-calibration") {
        for drive in array(&metadata()["calibrationDrives"])
            .iter()
            .filter(|d| compiled.contains(&d["id"]))
        {
            let id = text(&drive["id"]);
            let title = text(&drive["title"]);
            let source_key = text(&drive["sourceKey"]);
            let current_key = text(&drive["currentKey"]);
            let source = text(&params[source_key]);
            if source == "forced" {
                let current = &params[current_key];
                if current.is_null() {
                    issues.push(issue(
                        &format!("calibration-{id}-current"),
                        "pending",
                        "强拖电流待填写",
                        format!("请填写{title}使用的强拖电流"),
                        "app-calibration",
                        current_key,
                    ));
                } else if !positive(current) {
                    issues.push(issue(
                        &format!("calibration-{id}-current"),
                        "error",
                        "强拖电流必须大于零",
                        format!("{title}强拖电流必须为大于零的有效数值"),
                        "app-calibration",
                        current_key,
                    ));
                } else {
                    if let Ok(limit) = crate::generator::modules::motion_current_limit(project)
                        && current.as_f64().unwrap() > limit
                    {
                        issues.push(issue(
                            &format!("calibration-{id}-currentLimitA"),
                            "error",
                            "强拖电流超过边界",
                            format!("{title}强拖电流不得超过组件电流边界 {limit} A"),
                            "app-calibration",
                            current_key,
                        ));
                    }
                }
            } else if source.is_empty() {
                issues.push(issue(
                    &format!("calibration-{id}-source"),
                    "pending",
                    "校准方式待选择",
                    format!("选择{title}的强拖或已配置观测器"),
                    "app-calibration",
                    source_key,
                ));
            } else if !super::algorithms::calibration_source_available(project, source) {
                issues.push(issue(&format!("calibration-{id}-source"),"error","校准观测器不可用","所引用观测器已删除, 未编译, 未运行, 配置不完整, 或无法提供独立电角度. 请恢复该链路或重新选择","app-calibration",source_key));
            }
        }
    }
    if parameters(project, "app-control")["activeMode"] == "calibration" {
        if !running(project, "app-calibration") {
            issues.push(issue(
                "calibration-runtime-disabled",
                "error",
                "校准管理当前不能运行",
                "当前选择了校准模式, 请添加需要的校准项; 已保存为停用的项目需移除后重新添加",
                "app-calibration",
                "",
            ));
        } else if !allowed
            .iter()
            .any(|p| calibration_enabled(project, text(p)))
        {
            issues.push(issue(
                "calibration-no-runtime-procedures",
                "error",
                "校准模式没有可运行项目",
                "请添加需要的校准项; 已保存为停用的项目需移除后重新添加",
                "app-calibration",
                "enabledProcedures",
            ));
        }
    }
}
fn compensation(project: &Value, issues: &mut Vec<Value>) {
    let params = parameters(project, "algo-compensator");
    if !running(project, "algo-compensator") {
        if enabled(project, "app-calibration")
            && array(&parameters(project, "app-calibration")["procedures"])
                .contains(&json!("friction"))
        {
            issues.push(issue(
                "compensation-identification-only",
                "info",
                "摩擦辨识可独立配置",
                "补偿关闭时仍可保留摩擦辨识方案, 辨识与补偿的运行开关分别管理",
                "app-calibration",
                "procedures",
            ));
        }
        return;
    }
    for (key, label, allowed) in [
        ("frictionModel", "摩擦模型", "coulomb_viscous"),
        ("frictionSource", "补偿参数来源", "stored"),
    ] {
        let missing = !known(&params[key]);
        if missing
            || params[key] != allowed && !(key == "frictionSource" && params[key] == "identify")
        {
            issues.push(issue(
                &format!(
                    "compensation-{}-{key}",
                    if missing { "missing" } else { "invalid" }
                ),
                if missing { "pending" } else { "error" },
                &format!("{label}{}", if missing { "待选择" } else { "无效" }),
                format!("请选择有效的{label}"),
                "algo-compensator",
                key,
            ));
        }
    }
    for (key, label, strict) in [
        ("viscousNmPerRadS", "电机轴黏滞摩擦系数", false),
        ("coulombNm", "电机轴库仑摩擦力矩", false),
        ("transitionRadS", "过零平滑速度", true),
        ("maxCompensationNm", "电机轴补偿力矩上限", true),
    ] {
        let missing = !known(&params[key]);
        if missing
            || !params[key]
                .as_f64()
                .is_some_and(|v| v.is_finite() && if strict { v > 0.0 } else { v >= 0.0 })
        {
            issues.push(issue(
                &format!(
                    "compensation-{}-{key}",
                    if missing { "missing" } else { "range" }
                ),
                if missing { "pending" } else { "error" },
                &format!("{label}{}", if missing { "待填写" } else { "超出范围" }),
                format!(
                    "{label}必须是{}的有限数",
                    if strict { "大于零" } else { "非负" }
                ),
                "algo-compensator",
                key,
            ));
        }
    }
    if params["frictionSource"] == "identify" && !calibration_enabled(project, "friction") {
        issues.push(issue(
            "compensation-identification-required",
            "error",
            "本次摩擦辨识需要校准管理",
            "编译包含并运行启用校准管理, 同时将摩擦辨识加入编译项目和运行允许项目",
            "app-calibration",
            "enabledProcedures",
        ));
    }
}
fn comms(project: &Value, issues: &mut Vec<Value>) {
    if !enabled(project, "app-communication") {
        return;
    }
    let params = parameters(project, "app-communication");
    let buses = array(&params["buses"]);
    let bound = buses
        .iter()
        .find(|bus| bus["id"] == params["protocolBusId"]);
    let mut add = |id: String, level: &str, title: String, message: &str, bus: Option<&Value>| {
        let mut value = issue(&id, level, &title, message, "app-communication", "buses");
        if let Some(bus) = bus {
            value["itemId"] = bus["id"].clone();
        }
        issues.push(value);
    };
    let foc_jlink = project["build"]["firmwareTarget"] == "foc-v1"
        && crate::configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            == "STM32H745"
        && project["target"]["board"] == "NEO"
        && project["operation"]["transport"] == "jlink";
    if buses.is_empty() && !foc_jlink {
        add(
            "comms-buses-empty".into(),
            "pending",
            "尚未添加通信总线".into(),
            "添加并配置需要的通信总线",
            None,
        );
    }
    let dual = crate::generator::foc::is_target(project)
        && buses.len() == 2 && bound.is_some()
        && buses[0]["id"] != buses[1]["id"]
        && buses.iter().any(|bus| bus["transport"]=="canfd" && bus["protocol"]=="raw")
        && buses.iter().any(|bus| bus["transport"]=="ethercat" && bus["protocol"]=="ethercat");
    if buses.len() > 1 && !dual {
        add(
            "comms-multibus-unimplemented".into(),
            "pending",
            "多通道固件适配待实现".into(),
            "各通道配置已独立保存; 当前生成器仅支持单通信入口, 不能静默丢弃其他通道",
            None,
        );
    }
    if known(&params["protocolBusId"]) && bound.is_none() {
        add(
            "comms-binding-missing".into(),
            "error",
            "消息绑定的总线不存在".into(),
            "请重新明确绑定消息协议, 不会自动转移到其他总线",
            None,
        );
    }
    for bus in buses {
        let id = text(&bus["id"]);
        let name = bus["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("通信总线");
        if bus["transport"] == "unselected" {
            add(
                format!("comms-transport-{id}"),
                "pending",
                format!("{name}类型待选择"),
                "请选择 CAN, 以太网或 RS-485",
                Some(bus),
            );
        }
        if !crate::generator::foc::is_target(project) {
            if bus["timeoutMs"].is_null() {
                add(
                    format!("comms-timeout-{id}"),
                    "pending",
                    format!("{name}超时待配置"),
                    "填写此通道的命令有效期",
                    Some(bus),
                );
            } else if !bus["timeoutMs"]
                .as_f64()
                .is_some_and(|v| v > 0.0 && v * 1000.0 <= u32::MAX as f64)
            {
                add(
                    format!("comms-timeout-{id}"),
                    "error",
                    format!("{name}超时无效"),
                    "命令超时必须大于零且能以 32 位微秒表示",
                    Some(bus),
                );
            }
        }
        if !dual && bound.is_none_or(|bound| bound["id"] != bus["id"]) {
            add(
                format!("comms-messages-{id}"),
                "pending",
                format!("{name}消息未绑定"),
                "此通道不共用其他通道的消息配置, 请明确绑定消息协议",
                Some(bus),
            );
        }
        if bus["protocol"] == "canopen" {
            let suffix = if bound.is_some_and(|b| b["id"] == bus["id"]) {
                String::new()
            } else {
                format!("-{id}")
            };
            add(
                format!("comms-canopen-unimplemented{suffix}"),
                "pending",
                "CANopen 协议适配待实现".into(),
                "CANopen 尚未接入固件生成, 不能以原始 CAN 链路替代",
                Some(bus),
            );
            if bus["transport"] != "can" {
                add(
                    format!("comms-canopen-transport{suffix}"),
                    "error",
                    "CANopen 总线不匹配".into(),
                    "当前 CANopen 选项要求 CAN 总线, 请重新选择通信总线和具体协议",
                    Some(bus),
                );
            }
        }
    }
    if let Some(bound) = bound
        && (params["bus"] != bound["transport"]
            || params.get("protocol").unwrap_or(&json!("raw")) != &bound["protocol"]
            || params["timeoutMs"] != bound["timeoutMs"])
    {
        add(
            "comms-primary-mismatch".into(),
            "error",
            "主通道兼容配置不一致".into(),
            "请编辑绑定的通信通道以重新同步; 不能用旧单通道配置覆盖所选总线",
            Some(bound),
        );
    }
}
fn cia402(project: &Value, issues: &mut Vec<Value>) {
    let params = parameters(project, "app-state");
    if !enabled(project, "app-state") {
        return;
    }
    if !matches!(text(&params["stateMachine"]), "cia402" | "local") {
        issues.push(issue(
            "state-machine-required",
            "error",
            "驱动状态机未选择",
            "请选择驱动状态机",
            "app-state",
            "stateMachine",
        ));
        return;
    }
    if params["stateMachine"] != "cia402" {
        return;
    }
    let modes = array(&params["cia402Modes"]);
    let mut add = |id: &str, level: &str, title: String, message: &str, module: &str, key: &str| {
        issues.push(issue(
            &format!("cia402-{id}"),
            level,
            &title,
            message,
            module,
            key,
        ))
    };
    if modes.is_empty() {
        add(
            "modes-empty",
            "pending",
            "CiA 402 模式待选择".into(),
            "选择固件包含的操作模式; 标记\"自定义\"的扩展模式具有独立的负数编号",
            "app-state",
            "cia402Modes",
        );
    }
    if known(&params["cia402DefaultMode"])
        && params["cia402DefaultMode"] != "none"
        && !modes.contains(&params["cia402DefaultMode"])
    {
        add(
            "default-not-compiled",
            "error",
            "默认模式未包含".into(),
            "默认模式必须包含在编译模式列表中, 或选择等待主站指定",
            "app-state",
            "cia402DefaultMode",
        );
    }
    for module in ["app-communication", "app-control"] {
        if module == "app-communication" && crate::generator::foc::is_target(project) {
            continue;
        }
        if !enabled(project, module) || running(project, "app-state") && !running(project, module) {
            add(
                &format!("dependency-{module}"),
                "error",
                "CiA 402 依赖未启用".into(),
                "状态机需要通信协议与运动控制共同处理命令, 反馈和运行许可",
                module,
                "cia402Modes",
            );
        }
    }
    for mode in array(&metadata()["cia402Modes"])
        .iter()
        .filter(|mode| modes.contains(&mode["value"]))
    {
        let controls = array(&mode["controlModes"]);
        if !controls.is_empty()
            && !controls.iter().any(|value| {
                crate::generator::modules::motion_supported_modes(project).contains(value)
            })
        {
            add(
                &format!("motion-{}", text(&mode["value"])),
                "error",
                format!("{} 缺少控制模式", text(&mode["label"])),
                "请在运动控制中包含对应的控制模式; 力矩模式可使用电流估算或力矩反馈, 具体换算取决于驱动实现",
                "app-control",
                "controlLoops",
            );
        }
    }
    let mut profiles = Vec::new();
    if modes.iter().any(|m| m == "pp") {
        profiles.extend([
            "profileAccelerationRadS2",
            "profileDecelerationRadS2",
            "profilePositionWindowRad",
            "profileVelocityRadS",
            "profileVelocityWindowRadS",
        ]);
    }
    if modes.iter().any(|m| m == "pv") {
        profiles.extend([
            "profileAccelerationRadS2",
            "profileDecelerationRadS2",
            "profileVelocityWindowRadS",
        ]);
    }
    if modes.contains(&json!("pt")) {
        profiles.extend(["profileTorqueSlopeNmS", "profileTorqueWindowNm"]);
    }
    if !profiles.is_empty() {
        if let Err(reason) = crate::control::modes::profile_smoothing_us(params) {
            add(
                "profile-shape",
                "error",
                "轨迹规划参数无效".into(),
                reason,
                "app-state",
                if params["profileShape"] == "s_curve" { "profileSmoothingTimeMs" } else { "profileShape" },
            );
        }
        profiles.push("profileTargetTimeMs");
    }
    profiles.sort();
    profiles.dedup();
    for key in profiles {
        if params[key].is_null() {
            add(
                &format!("profile-missing-{key}"),
                "pending",
                "规划参数待填写".into(),
                "请填写当前规划模式所需的速度、斜率或到达判据",
                "app-state",
                "cia402Modes",
            );
        } else if !positive(&params[key]) {
            add(
                &format!("profile-range-{key}"),
                "error",
                "规划参数必须大于零".into(),
                "大于 0 的有效数值才可作为轨迹斜率, 窗口或稳定时间",
                "app-state",
                "cia402Modes",
            );
        }
    }
}
fn validate_faults(project: &Value, issues: &mut Vec<Value>) {
    if let Err(error) = crate::deployment::fault_limits::Overrides::read(project) {
        issues.push(issue("fault-detection-limits", "error", "故障检测参数无效",
            error, "app-fault", ""));
    }
    let driver = crate::model::active_equipment(project, "drivers");
    let safety_parameters = parameters(project, "app-fault");
    let required = |key: &str, kind: &str| {
        safety_parameters[key] == true
            || array(&project["design"]["faults"])
                .iter()
                .any(|fault| fault["detection"]["kind"] == kind)
    };
    let voltage_valid = driver["busVoltageMinV"]
        .as_f64()
        .zip(driver["busVoltageMaxV"].as_f64())
        .is_some_and(|(min, max)| min >= 0.0 && max > min);
    if ["bus_voltage", "bus_undervoltage", "bus_overvoltage"].iter()
        .any(|kind| required("busVoltageProtectionEnabled", kind)) && !voltage_valid {
        issues.push(issue(
            "safety-driver-voltage",
            "pending",
            "驱动器母线范围待配置",
            "请在当前驱动器中配置有效的最低与最高母线电压",
            "app-fault",
            "",
        ));
    }
    if required("phaseCurrentProtectionEnabled", "phase_current")
        && !positive(&driver["maxCurrentA"])
    {
        issues.push(issue(
            "safety-driver-current",
            "pending",
            "驱动器相电流边界待配置",
            "请在当前驱动器中配置有效的峰值相电流",
            "app-fault",
            "",
        ));
    }
    for fault in array(&project["design"]["faults"]) {
        let id = text(&fault["id"]);
        let detection = &fault["detection"];
        let preset = array(&metadata()["faultPresets"])
            .iter()
            .find(|p| p["id"] == detection["kind"]);
        let title =
            preset
                .map(|p| text(&p["title"]))
                .unwrap_or_else(|| match text(&fault["name"]) {
                    "HARDWARE_OVERCURRENT" => "硬件过流",
                    "FEEDBACK_INVALID" => "反馈失效",
                    "COMMAND_TIMEOUT" => "命令超时",
                    name => name,
                });
        let mut add = |suffix: &str, level: &str, title: &str, message: String| {
            let mut value = issue(
                &format!("safety-{id}-{suffix}"),
                level,
                title,
                message,
                "app-fault",
                "",
            );
            value["designPage"] = "faults".into();
            value["designId"] = id.into();
            issues.push(value);
        };
        if !detection.is_null() {
            if let Some(preset) = preset {
                for field in array(&preset["fields"]) {
                    let key = text(&field["key"]);
                    let value = &detection[key];
                    if field["type"] == "select" {
                        if !array(&parameters(project, "hw-peripherals")["tripPaths"])
                            .iter()
                            .any(|path| {
                                path["id"] == *value
                                    && path["compiled"] != false
                                    && path["enabled"] != false
                            })
                        {
                            add(key,if known(value){"error"}else{"pending"},"栅极驱动故障输入待绑定","请选择已配置且有效的硬件保护路径; 添加故障项不会自动配置或启用该路径".into());
                        }
                    } else if !value.is_null()
                        && matches!(
                            key,
                            "motorTimeoutMs"
                                | "outputTimeoutMs"
                                | "timeoutMs"
                                | "failureDurationMs"
                        )
                    {
                        if let Err(message) = crate::fault_timing::milliseconds_to_us(
                            value,
                            key == "failureDurationMs",
                        ) {
                            add(key, "error", &format!("{title}时间无效"), message);
                        }
                    } else if value.is_null() {
                        add(
                            key,
                            "pending",
                            &format!("{title}参数待配置"),
                            format!("请填写{}", text(&field["label"])),
                        );
                    } else if !value
                        .as_f64()
                        .is_some_and(|v| v > 0.0 && (v as f32).is_finite())
                    {
                        add(
                            key,
                            "error",
                            &format!("{title}参数无效"),
                            format!("{}必须是有效的正数", text(&field["label"])),
                        );
                    }
                }
                if preset["id"] == "bus_voltage"
                    && let (Some(min), Some(max)) = (
                        detection["minVoltageV"].as_f64(),
                        detection["maxVoltageV"].as_f64(),
                    )
                    && min >= max
                {
                    add(
                        "range",
                        "error",
                        "母线电压范围无效",
                        "欠压阈值必须小于过压阈值".into(),
                    );
                }
            } else {
                add(
                    "shape",
                    "error",
                    "故障参数无效",
                    "故障检测类型或字段无效".into(),
                );
                continue;
            }
        }
        let message = match text(&fault["action"]) {
            _ if crate::generator::foc::direct_fault_supported(project, fault) => String::new(),
            "brake" => format!("{title}的主动短路制动尚未接入目标输出控制, 不能替换为关闭 PWM"),
            "none" => format!("{title}的无动作策略尚未接入; 当前诊断实现会锁存停机"),
            _ if !detection.is_null() => {
                format!("{title}的检测与逐项动作尚未接入固件生成, 不能仅保存参数而忽略检测")
            }
            "report" | "derate" => format!(
                "{title}的{}策略尚未接入; 当前诊断实现会锁存停机",
                if fault["action"] == "report" {
                    "记录 / 上报"
                } else {
                    "降额"
                }
            ),
            _ => String::new(),
        };
        if !message.is_empty() {
            add("implementation", "pending", "故障策略待适配", message);
        }
    }
}
