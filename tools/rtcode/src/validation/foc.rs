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
    for (key, error) in abd_core::control_loops::validate(project) {
        let module = if key.starts_with("cia402") { "app-state" } else { "app-control" };
        add(&mut issues, &format!("topology-{key}"), "控制配置不一致", error,
            &format!("{module}.{key}"), module, key, None);
    }
    let motion = parameters(project, "app-control");

    let loops: Vec<String> = if enabled(project, "app-control") {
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
        !matches!(id.as_str(), "speed" | "position" | "pd" | "torque")
            || !abd_core::configuration::function_available(project, "app-control", id)
    }) {
        add(
            &mut issues,
            &format!("loop-{id}"),
            "控制环尚未接入最小固件",
            format!("固件支持速度, 位置与 PD 控制环; {id} 控制环尚未实现"),
            &format!("app-control.controlLoops.{id}"),
            "app-control",
            "controlLoops",
            None,
        );
    }
    let mode = if enabled(project, "app-control") && modes.is_empty() {
        text(&motion["activeMode"])
    } else {
        ""
    };
    if !matches!(
        mode,
        "" | "unselected" | "current" | "speed" | "position" | "impedance" | "torque_feedback"
    ) {
        add(
            &mut issues,
            "active-mode",
            "设计模式尚未接入最小固件",
            format!("固件不支持 {mode} 设计模式; 可配置电流, 速度, 位置与 PD"),
            "app-control.activeMode",
            "app-control",
            "activeMode",
            None,
        );
    }
    for mode in modes.iter().map(text).filter(|mode| {
        !matches!(
            *mode,
            "pp" | "pv" | "pt" | "hm" | "csp" | "cst" | "csv" | "pd" | "if" | "vf" | "asc"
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
            "app-control.controlLoops.pd",
            "app-control",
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
            "app-control.controlLoops.position",
            "app-control",
            "controlLoops",
            None,
        );
    }
    let required = loops
        .iter()
        .any(|id| matches!(id.as_str(), "speed" | "position" | "pd"))
        || mode == "speed"
        || mode == "impedance"
        || mode == "position"
        || modes
            .iter()
            .any(|mode| matches!(text(mode), "pp" | "pv" | "hm" | "csp" | "csv" | "pd"));
    let mut speed = json!({"required":required,"axis":null,"functionId":null,"childId":null,"bandwidthHz":null,"sampleHz":null,"ready":false});
    if !required
        && modes.iter().any(|m| matches!(text(m), "pt" | "if" | "vf"))
        && !running(project, "app-control")
    {
        add(
            &mut issues,
            "motion-runtime",
            "控制任务未启用",
            "轮廓电流/力矩和开环模式需要启用控制环模块运行",
            "app-control.runtimeEnabled",
            "app-control",
            "controlLoops",
            None,
        );
    }
    if !required {
        return json!({"ready":issues.is_empty(),"speed":speed,"issues":issues});
    }
    if !running(project, "app-control") {
        add(
            &mut issues,
            "speed-motion-runtime",
            "速度环未启用运行",
            "速度控制需要控制环模块同时编译并启用运行",
            "app-control.runtimeEnabled",
            "app-control",
            "controlLoops",
            None,
        );
    }
    if !loops.iter().any(|id| id == "speed")
        && (loops.iter().any(|id| id == "position")
            || mode == "speed"
            || mode == "position"
            || modes
                .iter()
                .any(|mode| matches!(text(mode), "pp" | "pv" | "csp" | "csv")))
    {
        add(
            &mut issues,
            "speed-loop-missing",
            "速度模式缺少速度环",
            "请显式添加速度环后再生成速度模式",
            "app-control.controlLoops.speed",
            "app-control",
            "controlLoops",
            None,
        );
    }
    let (axis, source_key, source) = match text(&motion["positionFeedback"]) {
        "motor_reduction" => ("motor", "motor_reduction", "sensor.motor_angle"),
        "output_encoder" => ("output", "output_encoder", "sensor.output_angle"),
        _ => {
            add(
                &mut issues,
                "speed-axis",
                "速度反馈来源待选择",
                "请在速度环中选择电机轴编码器或输出轴编码器",
                "app-control.positionFeedback",
                "app-control",
                "positionFeedback",
                None,
            );
            return json!({"ready":false,"speed":speed,"issues":issues});
        }
    };
    let settings = abd_core::speed_feedback::settings(project, source_key);
    let method = text(&settings["method"]);
    let base = format!("app-control.speedFeedback.{source_key}");
    speed["axis"] = json!(axis);
    speed["method"] = json!(method);
    speed["functionId"] = json!(format!("{axis}_{method}"));
    let before = issues.len();
    let homing_only = loops.is_empty()
        && modes.iter().any(|m| m == "hm")
        && !modes
            .iter()
            .any(|m| matches!(text(m), "pp" | "pv" | "csp" | "csv" | "pd"));
    if !homing_only && parameters(project, "algo-current")["angleSource"] != "encoder" {
        add(
            &mut issues,
            "speed-angle-source",
            "速度环需要编码器换相角度",
            "速度闭环需要编码器换相角度; 强拖仅用于电流控制与受限校准, 滑模和磁链换相尚未接入",
            "algo-current.angleSource",
            "algo-current",
            "angleSource",
            None,
        );
    }
    if !matches!(method, "pll" | "difference") {
        add(
            &mut issues,
            "speed-estimation-method",
            "速度计算方式未配置",
            "请在速度环中选择锁相环或角度差分+滤波, 并填写对应参数",
            &format!("{base}.method"),
            "app-control",
            "speedFeedback",
            None,
        );
    }
    let board = parameters(project, "hw-peripherals");
    let pwm = board["pwmHz"].as_f64().unwrap_or(0.0);
    let divider = board["currentLoopDivider"].as_f64().unwrap_or(0.0);
    let background = crate::generator::foc::is_target(project);
    let rate = if background {
        abd_core::schedule::background_frequency_hz(project, "control").unwrap_or(0.0)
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
    if rate.is_finite() && rate > 0.0 {
        speed["sampleHz"] = json!(rate);
    } else {
        add(
            &mut issues,
            "speed-estimation-rate",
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
        speed["bandwidthHz"] = settings[key].clone();
        let bandwidth = settings[key].as_f64().unwrap_or(0.0);
        if !bandwidth.is_finite()
            || bandwidth <= 0.0
            || !(bandwidth as f32).is_finite()
            || (bandwidth as f32) <= 0.0
            || rate > 0.0 && bandwidth >= rate / 2.0
        {
            add(
                &mut issues,
                "speed-estimation-bandwidth",
                &format!("{title}无效"),
                format!("{title}必须为有限正数, 并低于速度环任务频率的一半"),
                &format!("{base}.{key}"),
                "app-control",
                "speedFeedback",
                None,
            );
        }
    }
    if matches!(method, "pll" | "difference")
        && !super::algorithms::available(project, source, &mut HashSet::new())
    {
        add(
            &mut issues,
            "speed-estimation-input",
            "速度反馈编码器不可用",
            "速度计算需要已配置并运行的对应机械轴编码器",
            "app-control.positionFeedback",
            "app-control",
            "positionFeedback",
            None,
        );
    }
    if method == "difference"
        && rate > 0.0
        && let Ok(limit) = crate::model::speed_loop_limit_rad_s(project, axis == "output")
        && (1_000_000.0 / rate).ceil() * 1e-6 * limit >= std::f64::consts::PI * 0.99
    {
        add(
            &mut issues,
            "speed-difference-rate",
            "角度差分采样频率过低",
            "按所选编码器的最高转速, 每次采样的转角必须小于半圈; 请提高速度环任务频率",
            "design.schedule.control.frequencyHz",
            "app-scheduler",
            "",
            None,
        );
    }
    speed["ready"] = json!(
        issues.len() == before
            && running(project, "app-control")
            && (loops
                .iter()
                .any(|id| matches!(id.as_str(), "speed" | "position" | "pd"))
                || modes.iter().any(|mode| mode == "hm"))
    );
    if speed["ready"] != true {
        add(
            &mut issues,
            "speed-feedback",
            "速度环反馈依赖未满足",
            "请检查速度环中的计算方式, 参数及所选编码器",
            "app-control.controlLoops.speed",
            "app-control",
            "controlLoops",
            None,
        );
    }
    json!({"ready":issues.is_empty(),"speed":speed,"issues":issues})
}


