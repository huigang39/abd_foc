use super::*;
use std::collections::HashSet;

#[allow(clippy::too_many_arguments)]
fn add(
    issues: &mut Vec<Value>,
    id: &str,
    title: &str,
    message: impl Into<String>,
    path: &str,
    module: &str,
    key: &str,
    child: Option<&str>,
) {
    let mut value = issue(&format!("foc-{id}"), "error", title, message, module, key);
    value["code"] = json!("foc-capability");
    value["path"] = json!(path);
    if let Some(child) = child {
        value["childId"] = json!(child);
    }
    issues.push(value);
}
pub(crate) fn capabilities(project: &Value) -> Value {
    let mut issues = Vec::new();
    for (key, error) in crate::control_loops::validate(project) {
        let module = if key.starts_with("cia402") {
            "app-state"
        } else {
            "algo-control"
        };
        add(
            &mut issues,
            &format!("topology-{key}"),
            "控制配置不一致",
            error,
            &format!("{module}.{key}"),
            module,
            key,
            None,
        );
    }
    let motion = parameters(project, "algo-control");

    let loops: Vec<String> = if enabled(project, "algo-control") {
        array(&catalog()["motionLoops"])
            .iter()
            .filter(|definition| {
                if let Some(selected) = motion["controlLoops"].as_array() {
                    selected.contains(&definition["id"])
                } else {
                    array(&motion["supportedModes"]).contains(&definition["mode"])
                        || motion["activeMode"] == definition["mode"]
                        || array(&definition["keys"])
                            .iter()
                            .any(|key| !motion[text(key)].is_null())
                }
            })
            .map(|definition| text(&definition["id"]).to_owned())
            .collect()
    } else {
        Vec::new()
    };
    let state = parameters(project, "app-state");
    let modes = if enabled(project, "app-state") && state["stateMachine"] == "cia402" {
        array(&state["cia402Modes"])
    } else {
        &[]
    };
    for id in loops.iter().filter(|id| {
        !matches!(id.as_str(), "velocity" | "position" | "pd" | "torque")
            || !crate::configuration::function_available(project, "algo-control", id)
    }) {
        add(
            &mut issues,
            &format!("loop-{id}"),
            "控制环尚未接入最小固件",
            format!("固件支持速度, 位置与 PD 控制环; {id} 控制环尚未实现"),
            &format!("algo-control.controlLoops.{id}"),
            "algo-control",
            "controlLoops",
            None,
        );
    }
    let mode = if enabled(project, "algo-control") && modes.is_empty() {
        text(&motion["activeMode"])
    } else {
        ""
    };
    if !matches!(
        mode,
        "" | "unselected" | "current" | "velocity" | "position" | "impedance" | "torque_feedback"
    ) {
        add(
            &mut issues,
            "active-mode",
            "设计模式尚未接入最小固件",
            format!("固件不支持 {mode} 设计模式; 可配置电流, 速度, 位置与 PD"),
            "algo-control.activeMode",
            "algo-control",
            "activeMode",
            None,
        );
    }
    for mode in modes.iter().map(text).filter(|mode| {
        !matches!(
            *mode,
            "pp" | "pv" | "pt" | "hm" | "csp" | "cst" | "csv" | "pd" | "asc"
        )
    }) {
        add(
            &mut issues,
            &format!("cia402-{mode}"),
            "CiA 402 模式尚未接入最小固件",
            format!("{mode} 不属于当前支持的 CiA 402 与扩展模式目录"),
            &format!("app-state.cia402Modes.{mode}"),
            "app-state",
            "cia402Modes",
            None,
        );
    }
    let pd = loops.iter().any(|id| id == "pd");
    if (mode == "impedance" || modes.iter().any(|mode| mode == "pd")) && !pd {
        add(
            &mut issues,
            "pd-loop-missing",
            "PD 模式缺少控制环",
            "请添加 PD 控制环并配置反馈",
            "algo-control.controlLoops.pd",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    if (mode == "position" || modes.iter().any(|m| m == "pp" || m == "csp"))
        && !loops.iter().any(|id| id == "position")
    {
        add(
            &mut issues,
            "position-loop-missing",
            "位置模式缺少位置环",
            "请添加位置环和速度环并配置反馈",
            "algo-control.controlLoops.position",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    let required = loops
        .iter()
        .any(|id| matches!(id.as_str(), "velocity" | "position" | "pd"))
        || mode == "velocity"
        || mode == "impedance"
        || mode == "position"
        || modes
            .iter()
            .any(|mode| matches!(text(mode), "pp" | "pv" | "hm" | "csp" | "csv" | "pd"));
    let mut velocity = json!({"required":required,"axis":null,"functionId":null,"childId":null,"bandwidthHz":null,"sampleHz":null,"ready":false});
    if !required && modes.iter().any(|m| text(m) == "pt") && !running(project, "algo-control") {
        add(
            &mut issues,
            "motion-runtime",
            "控制任务未启用",
            "PT 轮廓力矩模式需要启用控制环模块运行",
            "algo-control.runtimeEnabled",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    if !required {
        return json!({"ready":issues.is_empty(),"velocity":velocity,"issues":issues});
    }
    if !running(project, "algo-control") {
        add(
            &mut issues,
            "velocity-motion-runtime",
            "速度环未启用运行",
            "速度控制需要控制环模块同时编译并启用运行",
            "algo-control.runtimeEnabled",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    if !loops.iter().any(|id| id == "velocity")
        && (loops.iter().any(|id| id == "position")
            || mode == "velocity"
            || mode == "position"
            || modes
                .iter()
                .any(|mode| matches!(text(mode), "pp" | "pv" | "csp" | "csv")))
    {
        add(
            &mut issues,
            "velocity-loop-missing",
            "速度模式缺少速度环",
            "请显式添加速度环后再生成速度模式",
            "algo-control.controlLoops.velocity",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    let angle_source = text(&parameters(project, "algo-current")["angleSource"]);
    let sensorless = matches!(angle_source, "flux" | "smo");
    let board = parameters(project, "hw-peripherals");
    let pwm = board["pwmHz"].as_f64().unwrap_or(0.0);
    let divider = board["currentLoopDivider"].as_f64().unwrap_or(0.0);
    let background = crate::generator::foc::is_target(project);
    let rate = if background {
        crate::schedule::background_frequency_hz(project, "control").unwrap_or(0.0)
    } else if pwm.is_finite()
        && pwm > 0.0
        && divider >= 1.0
        && divider.fract() == 0.0
        && divider <= 9007199254740991.0
    {
        pwm / divider
    } else {
        0.0
    };
    if sensorless {
        let before = issues.len();
        velocity["axis"] = json!("sensorless");
        velocity["method"] = json!("pll");
        velocity["functionId"] = json!(format!("sensorless_{angle_source}"));
        if crate::sensorless::selection(project) != angle_source {
            add(
                &mut issues,
                "velocity-angle-source",
                "无感观测器未启用",
                "无感闭环需要启用对应的磁链或滑模观测器",
                "algo-current.angleSource",
                "algo-current",
                "angleSource",
                None,
            );
        }
        if rate.is_finite() && rate > 0.0 {
            velocity["sampleHz"] = json!(rate);
            velocity["bandwidthHz"] = json!(50.0_f64.min((rate * 0.25).max(1.0)));
        } else {
            add(
                &mut issues,
                "velocity-estimation-rate",
                "速度计算频率未配置",
                "请配置有效的速度环任务频率",
                if background {
                    "design.schedule.control.frequencyHz"
                } else {
                    "hw-peripherals.pwmHz"
                },
                if background {
                    "app-scheduler"
                } else {
                    "hw-peripherals"
                },
                if background { "" } else { "pwmHz" },
                None,
            );
        }
        velocity["ready"] = json!(
            issues.len() == before
                && running(project, "algo-control")
                && (loops
                    .iter()
                    .any(|id| matches!(id.as_str(), "velocity" | "position" | "pd"))
                    || modes.iter().any(|mode| mode == "hm"))
        );
        return json!({"ready":issues.is_empty(),"velocity":velocity,"issues":issues});
    }
    let (axis, source_key, source) = match text(&motion["positionFeedback"]) {
        "motor_reduction" => ("motor", "motor_reduction", "sensor.motor_angle"),
        "output_encoder" => ("output", "output_encoder", "sensor.output_angle"),
        _ => {
            add(
                &mut issues,
                "velocity-axis",
                "速度反馈来源待选择",
                "请在\"速度环\"中选择\"电机轴编码器\"或\"输出轴编码器\"",
                "algo-control.positionFeedback",
                "algo-control",
                "positionFeedback",
                None,
            );
            return json!({"ready":false,"velocity":velocity,"issues":issues});
        }
    };
    let settings = crate::velocity_feedback::settings(project, source_key);
    let method = text(&settings["method"]);
    let base = format!("algo-control.velocityFeedback.{source_key}");
    velocity["axis"] = json!(axis);
    velocity["method"] = json!(method);
    velocity["functionId"] = json!(format!("{axis}_{method}"));
    let before = issues.len();
    let homing_only = loops.is_empty()
        && modes.iter().any(|m| m == "hm")
        && !modes
            .iter()
            .any(|m| matches!(text(m), "pp" | "pv" | "csp" | "csv" | "pd"));
    if !homing_only && angle_source != "encoder" {
        add(
            &mut issues,
            "velocity-angle-source",
            "速度环需要编码器换相角度",
            "速度闭环需要编码器或无感观测器换相角度; 强拖仅用于电流控制与受限校准",
            "algo-current.angleSource",
            "algo-current",
            "angleSource",
            None,
        );
    }
    if !matches!(method, "pll" | "difference") {
        add(
            &mut issues,
            "velocity-estimation-method",
            "速度计算方式未配置",
            "请在\"速度环\"中选择\"锁相环\"或\"角度差分 + 滤波\", 并填写对应参数",
            &format!("{base}.method"),
            "algo-control",
            "velocityFeedback",
            None,
        );
    }
    if rate.is_finite() && rate > 0.0 {
        velocity["sampleHz"] = json!(rate);
    } else {
        add(
            &mut issues,
            "velocity-estimation-rate",
            "速度计算频率未配置",
            "请配置有效的速度环任务频率",
            if background {
                "design.schedule.control.frequencyHz"
            } else {
                "hw-peripherals.pwmHz"
            },
            if background {
                "app-scheduler"
            } else {
                "hw-peripherals"
            },
            if background { "" } else { "pwmHz" },
            None,
        );
    }
    if matches!(method, "pll" | "difference") {
        let key = if method == "pll" {
            "bandwidthHz"
        } else {
            "filterHz"
        };
        let title = if method == "pll" {
            "锁相环带宽"
        } else {
            "滤波截止频率"
        };
        velocity["bandwidthHz"] = settings[key].clone();
        let bandwidth = settings[key].as_f64().unwrap_or(0.0);
        if !bandwidth.is_finite()
            || bandwidth <= 0.0
            || !(bandwidth as f32).is_finite()
            || (bandwidth as f32) <= 0.0
            || rate > 0.0 && bandwidth >= rate / 2.0
        {
            add(
                &mut issues,
                "velocity-estimation-bandwidth",
                &format!("{title}无效"),
                format!("{title}必须为大于 0 的有效数值, 并低于速度环任务频率的一半"),
                &format!("{base}.{key}"),
                "algo-control",
                "velocityFeedback",
                None,
            );
        }
    }
    if matches!(method, "pll" | "difference")
        && !super::algorithms::available(project, source, &mut HashSet::new())
    {
        add(
            &mut issues,
            "velocity-estimation-input",
            "速度反馈编码器不可用",
            "速度计算需要已配置并运行的对应机械轴编码器",
            "algo-control.positionFeedback",
            "algo-control",
            "positionFeedback",
            None,
        );
    }
    if method == "difference"
        && rate > 0.0
        && let Ok(limit) = crate::model::velocity_loop_limit_rad_s(project, axis == "output")
        && (1_000_000.0 / rate).ceil() * 1e-6 * limit >= std::f64::consts::PI * 0.99
    {
        add(
            &mut issues,
            "velocity-difference-rate",
            "角度差分采样频率过低",
            "按所选编码器的最高转速, 每次采样的转角必须小于半圈; 请提高速度环任务频率",
            "design.schedule.control.frequencyHz",
            "app-scheduler",
            "",
            None,
        );
    }
    velocity["ready"] = json!(
        issues.len() == before
            && running(project, "algo-control")
            && (loops
                .iter()
                .any(|id| matches!(id.as_str(), "velocity" | "position" | "pd"))
                || modes.iter().any(|mode| mode == "hm"))
    );
    if velocity["ready"] != true {
        add(
            &mut issues,
            "velocity-feedback",
            "速度环反馈依赖未满足",
            "请检查速度环中的计算方式, 参数及所选编码器",
            "algo-control.controlLoops.velocity",
            "algo-control",
            "controlLoops",
            None,
        );
    }
    json!({"ready":issues.is_empty(),"velocity":velocity,"issues":issues})
}
