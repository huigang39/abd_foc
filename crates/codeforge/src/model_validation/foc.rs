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
        id.as_str() != "speed"
            || !rtcore::configuration::function_available(project, "app-control", id)
    }) {
        add(
            &mut issues,
            &format!("loop-{id}"),
            "控制环尚未接入最小固件",
            format!("当前新代码库仅支持电流控制与可选速度环；{id} 控制环配置可保留，但不能生成。"),
            &format!("app-control.controlLoops.{id}"),
            "app-control",
            "controlLoops",
            None,
        );
    }
    let mode = if enabled(project, "app-control") {
        text(&motion["activeMode"])
    } else {
        ""
    };
    if !matches!(mode, "" | "unselected" | "current" | "speed") {
        add(
            &mut issues,
            "active-mode",
            "设计模式尚未接入最小固件",
            format!("当前新代码库不支持 {mode} 设计模式；仅支持 current 与 speed。"),
            "app-control.activeMode",
            "app-control",
            "activeMode",
            None,
        );
    }
    for mode in modes
        .iter()
        .map(text)
        .filter(|mode| !matches!(*mode, "csc" | "csv"))
    {
        add(
            &mut issues,
            &format!("cia402-{mode}"),
            "CiA 402 模式尚未接入最小固件",
            format!("当前新代码库仅支持 CSC 与 CSV；{mode} 模式配置可保留，但不能生成。"),
            &format!("app-state.cia402Modes.{mode}"),
            "app-state",
            "cia402Modes",
            None,
        );
    }
    let required = loops.iter().any(|id| id == "speed")
        || mode == "speed"
        || modes.iter().any(|mode| mode == "csv");
    let mut speed = json!({"required":required,"axis":null,"functionId":null,"childId":null,"bandwidthHz":null,"sampleHz":null,"ready":false});
    if !required {
        return json!({"ready":issues.is_empty(),"speed":speed,"issues":issues});
    }
    if !running(project, "app-control") {
        add(
            &mut issues,
            "speed-motion-runtime",
            "速度环未启用运行",
            "速度控制需要控制环模块同时编译并启用运行。",
            "app-control.runtimeEnabled",
            "app-control",
            "controlLoops",
            None,
        );
    }
    if !loops.iter().any(|id| id == "speed") {
        add(
            &mut issues,
            "speed-loop-missing",
            "速度模式缺少速度环",
            "请显式添加速度环后再生成速度模式。",
            "app-control.controlLoops.speed",
            "app-control",
            "controlLoops",
            None,
        );
    }
    let (axis, function, source, title) = match text(&motion["positionFeedback"]) {
        "" | "unselected" | "motor_reduction" => {
            ("motor", "motor_pll", "sensor.motor_angle", "电机速度锁相环")
        }
        "output_encoder" => (
            "output",
            "output_pll",
            "sensor.output_angle",
            "出轴速度锁相环",
        ),
        _ => {
            add(
                &mut issues,
                "speed-axis",
                "速度反馈轴待选择",
                "请明确选择电机轴减速换算或出轴编码器，再配置对应的速度锁相环。",
                "app-control.positionFeedback",
                "app-control",
                "positionFeedback",
                None,
            );
            return json!({"ready":false,"speed":speed,"issues":issues});
        }
    };
    speed["axis"] = json!(axis);
    speed["functionId"] = json!(function);
    let base = format!("alg-observer.children.{function}");
    let before = issues.len();
    if parameters(project, "alg-feedback")["angleSource"] != "encoder" {
        add(
            &mut issues,
            "speed-angle-source",
            "速度环需要编码器换相角度",
            "速度闭环需要编码器换相角度；强拖仅用于电流控制与受限校准，滑模和磁链换相尚未接入。",
            "alg-feedback.angleSource",
            "alg-feedback",
            "angleSource",
            None,
        );
    }
    if !running(project, "alg-observer") {
        add(
            &mut issues,
            "speed-observer-runtime",
            "速度观测器未启用运行",
            "速度控制需要观测器模块同时编译并启用运行。",
            "alg-observer.runtimeEnabled",
            "alg-observer",
            "children",
            None,
        );
    }
    let children: Vec<_> = array(&parameters(project, "alg-observer")["children"])
        .iter()
        .filter(|child| child["type"] == function)
        .collect();
    let child = children.first().copied();
    if children.len() != 1
        || child.is_none_or(|child| {
            child["id"] != function || child["compiled"] != true || child["enabled"] != true
        })
    {
        add(
            &mut issues,
            "speed-pll-required",
            "速度环缺少有效锁相环",
            format!(
                "请在观测器中显式配置并运行 {title}；仅添加模块或保留差分速度设置不能满足速度反馈依赖。"
            ),
            &base,
            "alg-observer",
            "children",
            Some(function),
        );
    }
    if let Some(child) = child {
        speed["childId"] = child["id"].clone();
        speed["bandwidthHz"] = child["parameters"]["bandwidthHz"].clone();
        let board = parameters(project, "bsp-peripherals");
        let pwm = board["pwmHz"].as_f64().unwrap_or(0.0);
        let divider = board["currentLoopDivider"].as_f64().unwrap_or(0.0);
        let background = crate::generator::foc::is_target(project);
        let rate = if background {
            parameters(project, "app-control")["outerHz"]
                .as_f64()
                .unwrap_or(0.0)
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
                "speed-pll-rate",
                "锁相环采样频率未配置",
                "请配置有效的观测任务频率。",
                if background {
                    "app-control.outerHz"
                } else {
                    "bsp-peripherals.pwmHz"
                },
                if background {
                    "app-scheduler"
                } else {
                    "bsp-peripherals"
                },
                if background { "" } else { "pwmHz" },
                None,
            );
        }
        let bandwidth = speed["bandwidthHz"].as_f64().unwrap_or(0.0);
        if !bandwidth.is_finite()
            || bandwidth <= 0.0
            || !(bandwidth as f32).is_finite()
            || (bandwidth as f32) <= 0.0
            || rate > 0.0 && bandwidth >= rate / 2.0
        {
            add(
                &mut issues,
                "speed-pll-bandwidth",
                "锁相环带宽无效",
                "锁相环带宽必须为有限正数，并低于观测任务频率的一半。",
                &format!("{base}.parameters.bandwidthHz"),
                "alg-observer",
                "children",
                Some(function),
            );
        }
        if !super::algorithms::available(project, source, &mut HashSet::new()) {
            add(
                &mut issues,
                "speed-pll-input",
                "锁相环角度输入不可用",
                format!("{title}需要已配置并运行的对应机械轴编码器输入。"),
                &format!("{base}.source"),
                "alg-observer",
                "children",
                Some(function),
            );
        }
    }
    speed["ready"] = json!(
        issues.len() == before
            && running(project, "app-control")
            && loops.iter().any(|id| id == "speed")
    );
    if speed["ready"] != true {
        add(
            &mut issues,
            "speed-feedback",
            "速度环反馈依赖未满足",
            format!("速度环需要已配置并运行的{title}；请先处理对应观测器或编码器输入问题。"),
            "app-control.controlLoops.speed",
            "app-control",
            "controlLoops",
            None,
        );
    }
    json!({"ready":issues.is_empty(),"speed":speed,"issues":issues})
}
