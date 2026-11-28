use super::{array, at, catalog, schedule, text};
use serde_json::{Value, json};

pub fn actuator(project: &Value) -> &Value {
    let catalog = &project["catalog"];
    let mut id = &catalog["activeActuatorId"];
    if text(id).is_empty()
        && let Some(assembly) = array(&catalog["assemblies"])
            .iter()
            .find(|assembly| assembly["id"] == catalog["activeAssemblyId"])
    {
        id = &assembly["actuatorId"];
    }
    array(&catalog["actuators"])
        .iter()
        .find(|item| &item["id"] == id)
        .unwrap_or(&Value::Null)
}
pub fn finite(value: &Value, label: &str) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|value| value.is_finite() && (*value as f32).is_finite())
        .ok_or_else(|| format!("{label}必须为有限 float 数值。"))
}
fn positive(value: &Value, label: &str) -> Result<f64, String> {
    let number = finite(value, label)?;
    if number <= 0.0 {
        Err(format!("{label}必须为已配置的正数。"))
    } else {
        Ok(number)
    }
}
pub(crate) fn bounded(value: &Value, label: &str, low: f64, high: f64) -> Result<f64, String> {
    let number = finite(value, label)?;
    if !(low..=high).contains(&number) {
        Err(format!("{label}必须在 {low}–{high} 范围内。"))
    } else {
        Ok(number)
    }
}
pub fn c_value(value: &Value, integer: bool) -> Result<String, String> {
    if let Some(values) = value.as_array() {
        return Ok(format!(
            "{{{}}}",
            values
                .iter()
                .map(|value| c_value(value, integer))
                .collect::<Result<Vec<_>, _>>()?
                .join(",")
        ));
    }
    if let Some(value) = value.as_bool() {
        return Ok(value.to_string());
    }
    let number = finite(value, "生成参数")?;
    if integer {
        if number.fract() != 0.0 || !(0.0..2_147_483_648.0).contains(&number) {
            return Err("生成的周期或计数超出有效范围。".into());
        }
        return Ok(format!("{number:.0}u"));
    }
    let mut result = number.to_string();
    if !result.contains(['.', 'e', 'E']) {
        result.push_str(".0");
    }
    result.push('f');
    Ok(result)
}
pub fn config(project: &Value, id: &str) -> Result<String, String> {
    values(project, id)?
        .as_object()
        .ok_or("模块参数不是对象")?
        .iter()
        .map(|(key, value)| {
            Ok(format!(
                ".{key}={}",
                c_value(
                    value,
                    [
                        "task_count",
                        "period_us",
                        "reference_timeout_us",
                        "timeout_us",
                        "sample_count"
                    ]
                    .contains(&key.as_str())
                )?
            ))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|entries| entries.join(","))
}
pub fn motion_loops(parameters: &Value) -> Vec<String> {
    array(&catalog()["motionLoops"])
        .iter()
        .filter(|spec| {
            if let Some(explicit) = parameters["controlLoops"].as_array() {
                return explicit.contains(&spec["id"]);
            }
            array(&parameters["supportedModes"]).contains(&spec["mode"])
                || parameters["activeMode"] == spec["mode"]
                || array(&spec["keys"])
                    .iter()
                    .any(|key| !parameters[text(key)].is_null())
        })
        .map(|spec| text(&spec["id"]).to_string())
        .collect()
}
pub fn motion_current_limit(project: &Value) -> Result<f64, String> {
    Ok(
        positive(&actuator(project)["motor"]["maxCurrentA"], "电机峰值电流")?.min(positive(
            &crate::model::active_equipment(project, "drivers")["maxCurrentA"],
            "驱动器峰值相电流",
        )?),
    )
}
pub fn motion_supported_modes(project: &Value) -> Vec<Value> {
    let loops = motion_loops(&project["instances"]["app-control"]["parameters"]);
    let mut modes = vec![json!("current")];
    for spec in array(&catalog()["motionLoops"]) {
        if loops.iter().any(|id| id == text(&spec["id"])) {
            modes.push(spec["mode"].clone());
        }
    }
    if super::enabled(project, "app-calibration") {
        modes.push(json!("calibration"));
    }
    modes
}
fn motion(project: &Value) -> Result<Value, String> {
    let p = &project["instances"]["app-control"]["parameters"];
    let loops = motion_loops(p);
    let has = |key: &str| loops.iter().any(|item| item == key);
    let modes = motion_supported_modes(project);
    let number = |key: &str, pos: bool| {
        if pos {
            positive(&p[key], key)
        } else {
            bounded(&p[key], key, 0.0, f32::MAX as f64)
        }
    };
    let optional = |key: &str| {
        if p[key].is_null() {
            Ok(0.0)
        } else {
            number(key, false)
        }
    };
    if [
        "positionFeedbackSignal",
        "speedFeedbackSignal",
        "torqueFeedbackSignal",
    ]
    .iter()
    .any(|key| !p[key].is_null() && !matches!(text(&p[key]), "" | "default"))
    {
        return Err("旧反馈连接待替换；请显式移除旧信号连接。".into());
    }
    let (position, torque, pd, speed) = (has("position"), has("torque"), has("pd"), has("speed"));
    for (required, loop_id) in [
        (modes.contains(&json!("speed")) || position, "speed"),
        (modes.contains(&json!("position")), "position"),
        (modes.contains(&json!("torque_feedback")) || pd, "torque"),
        (modes.contains(&json!("impedance")), "pd"),
    ] {
        if required && !has(loop_id) {
            return Err(format!("运行模式需要添加 {loop_id} 控制环。"));
        }
    }
    if (torque || pd) && at(project, "bsp-drivers", "torqueCapability") != "present" {
        return Err("力矩与 PD 模式需要独立负载力矩反馈。".into());
    }
    if (speed || pd) && at(project, "alg-feedback", "velocityEstimation") != "difference" {
        return Err("速度、位置和 PD 控制环需要在电角度源中启用编码器角度差分速度估算。".into());
    }
    let ratio = if speed || pd {
        positive(&actuator(project)["reducer"]["ratio"], "减速比")?
    } else {
        1.0
    };
    let torque_kd = if torque || pd {
        optional("torqueKd")?
    } else {
        0.0
    };
    Ok(
        json!({"current_limit":motion_current_limit(project)?,"speed_supported":speed,"speed_kp":if speed{number("speedKp",false)?}else{0.0},"speed_ki":if speed{number("speedKi",false)?}else{0.0},"speed_kd":if speed{optional("speedKd")?}else{0.0},
        "speed_limit":if speed{crate::model::max_output_speed_rad_s(project)?}else{0.0},"ratio":ratio,
        "position_kp":if position{number("positionKp",false)?}else{0.0},"position_ki":if position{optional("positionKi")?}else{0.0},"position_kd":if position{optional("positionKd")?}else{0.0},"torque_kp":if torque||pd{number("torqueKp",false)?}else{0.0},"torque_ki":if torque||pd{number("torqueKi",false)?}else{0.0},"torque_kd":torque_kd,
        "pd_kp":if pd{number("pdKp",false)?}else{0.0},"pd_kd":if pd{number("pdKd",false)?}else{0.0},"position_supported":position,"torque_supported":torque||pd,"pd_supported":pd}),
    )
}
pub fn values(project: &Value, id: &str) -> Result<Value, String> {
    let p = &project["instances"][id]["parameters"];
    let a = actuator(project);
    Ok(match id {
        "bsp-platform" | "bsp-peripherals" | "bsp-drivers" | "bsp-safety" | "app-params" => {
            json!({})
        }
        "alg-lifecycle" => {
            if array(&p["protectionPaths"])
                .iter()
                .any(|path| path["compiled"] == true)
            {
                return Err("自定义算法保护路径尚未接入生成器。".into());
            }
            json!({})
        }
        "alg-feedback" => {
            if p["angleSource"] != "encoder" {
                return Err("当前反馈实现需要编码器角度；观测器与强拖角度交接尚未接入。".into());
            }
            if !p["velocityEstimation"].is_null()
                && !matches!(text(&p["velocityEstimation"]), "none" | "difference")
            {
                return Err("请选择有效的速度估算方式。".into());
            }
            json!({"pole_pairs":positive(&a["motor"]["polePairs"],"电机极对数")?,"ratio":positive(&a["reducer"]["ratio"],"减速比")?,"use_output_encoder":at(project,"app-control","positionFeedback")=="output_encoder","velocity_difference":p["velocityEstimation"]=="difference"})
        }
        "alg-current" => {
            let omega = 2.0 * std::f64::consts::PI * positive(&p["bandwidthHz"], "电流环带宽")?;
            if p["decoupling"] == true {
                return Err("电压前馈尚未接入新实现。".into());
            }
            json!({"kp":[omega*positive(&a["motor"]["inductanceDH"],"d 轴电感")?,omega*positive(&a["motor"]["inductanceQH"],"q 轴电感")?],"ki":omega*positive(&a["motor"]["resistanceOhm"],"相电阻")?,"max_current":positive(&crate::model::active_equipment(project,"drivers")["maxCurrentA"],"驱动器峰值相电流")?,"reference_timeout_us":super::timing::reference_deadline_us(project)?})
        }
        "alg-modulation" => {
            if !matches!(text(&p["method"]), "svpwm" | "spwm") {
                return Err("请选择调制方式。".into());
            }
            let low = bounded(&p["dutyMin"], "最小占空比", 0.0, 1.0)?;
            let high = bounded(&p["dutyMax"], "最大占空比", 0.0, 1.0)?;
            if low >= high {
                return Err("占空比边界无效。".into());
            }
            json!({"duty_min":low,"duty_max":high,"svpwm":p["method"]=="svpwm"})
        }
        "alg-observer" => {
            return Err("观测链路与结果选择尚未接入固件生成，不能用单一 PLL 模板代替。".into());
        }
        "alg-filter" => return Err("滤波器独立实例与数据连接尚未接入固件生成。".into()),
        "alg-compensator" => {
            if array(&p["children"])
                .iter()
                .any(|child| child["compiled"] == true)
            {
                return Err("独立补偿功能尚未接入固件生成，不能以旧摩擦模板替代。".into());
            }
            if p["frictionModel"] != "coulomb_viscous" {
                return Err("请选择库仑与粘性摩擦模型。".into());
            }
            json!({"viscous":bounded(&p["viscousNmPerRadS"],"粘性系数",0.0,1e6)?,"coulomb":bounded(&p["coulombNm"],"库仑摩擦",0.0,1e6)?,"transition":positive(&p["transitionRadS"],"平滑速度")?,"limit":positive(&p["maxCompensationNm"],"补偿上限")?})
        }
        "app-state" => {
            if !matches!(text(&p["stateMachine"]), "local" | "cia402") {
                return Err("请选择驱动状态机。".into());
            }
            if p["stateMachine"] == "cia402" {
                let missing: Vec<_> = array(&p["cia402Modes"])
                    .iter()
                    .filter(|mode| !matches!(text(mode), "csp" | "csv" | "cst" | "csc" | "pd"))
                    .map(text)
                    .collect();
                if !missing.is_empty() {
                    return Err(format!(
                        "CiA 402 模式 {} 尚未实现，不能生成该固件。",
                        missing.join("、")
                    ));
                }
            }
            json!({"cia402":p["stateMachine"]=="cia402"})
        }
        "app-scheduler" => {
            if p["scheduler"] != "cooperative" {
                return Err("新调度器目前实现协作式周期释放；抢占式调度尚未接入。".into());
            }
            let errors = schedule::validate(project)
                .into_iter()
                .filter(|issue| issue["level"] == "error")
                .collect::<Vec<_>>();
            if !errors.is_empty() {
                return Err(errors
                    .iter()
                    .map(|error| text(&error["message"]))
                    .collect::<Vec<_>>()
                    .join(" "));
            }
            let periods = schedule::scheduler_tasks(project)?
                .iter()
                .map(|task| {
                    positive(&task["frequencyHz"], "任务频率").map(schedule::period_microseconds)
                })
                .collect::<Result<Vec<_>, _>>()?;
            if periods.is_empty()
                || periods
                    .iter()
                    .any(|period| period.fract() != 0.0 || !(1.0..2_147_483_648.0).contains(period))
            {
                return Err("当前调度时基要求控制周期为有效的整微秒。".into());
            }
            json!({"task_count":periods.len(),"period_us":periods})
        }
        "app-control" => motion(project)?,
        "app-communication" => {
            let buses = array(&p["buses"]);
            if buses.len() != 1 {
                return Err("生成器要求恰好一条已绑定的通信总线。".into());
            }
            let bound = &buses[0];
            if bound["id"] != p["protocolBusId"] {
                return Err("通信总线尚未绑定消息协议。".into());
            }
            if bound["transport"] == "unselected" {
                return Err("通信总线类型尚未选择。".into());
            }
            if bound["protocol"] != "raw" {
                return Err("当前通信协议尚未接入固件生成。".into());
            }
            let protocol = p.get("protocol").unwrap_or(&bound["protocol"]);
            if p["bus"] != bound["transport"]
                || protocol != &bound["protocol"]
                || p["timeoutMs"] != bound["timeoutMs"]
            {
                return Err("主通道兼容配置与通信总线不一致，不能忽略保存的通道参数。".into());
            }
            json!({"timeout_us":positive(&p["timeoutMs"],"命令超时")?*1000.0})
        }
        "app-calibration" => {
            let procedures = array(&p["procedures"]);
            if !procedures.contains(&json!("electrical_zero"))
                || procedures.iter().any(|procedure| {
                    !matches!(
                        text(procedure),
                        "electrical_zero" | "motor_encoder_nonlinear"
                    )
                })
            {
                return Err("当前实现电角度偏置、方向和电机编码器非线性校准；出轴编码器、霍尔和摩擦辨识尚未接入。".into());
            }
            for (procedure, key) in [
                ("electrical_zero", "electricalZeroSource"),
                ("motor_encoder_nonlinear", "nonlinearSource"),
            ] {
                if procedures.contains(&json!(procedure)) && p[key] != "forced" {
                    return Err("所选观测器校准尚未接入固件生成；不会改用强拖。".into());
                }
            }
            let current = positive(&p["electricalZeroCurrentA"], "电角度零位强拖电流")?;
            let nonlinear = if procedures.contains(&json!("motor_encoder_nonlinear")) {
                positive(&p["nonlinearCurrentA"], "非线性校准强拖电流")?
            } else {
                0.0
            };
            let maximum = motion_current_limit(project)?;
            if current > maximum || nonlinear > maximum {
                return Err("每项强拖电流不能超过控制电流上限或快速保护阈值。".into());
            }
            json!({"current":current,"nonlinear_current":nonlinear,"pole_pairs":positive(&a["motor"]["polePairs"],"电机极对数")?})
        }
        "app-fault" => {
            if p["faultAction"] != "disable" {
                return Err("新诊断模块目前仅实现故障锁存停机。".into());
            }
            for fault in array(&project["design"]["faults"]) {
                if matches!(
                    text(&fault["action"]),
                    "brake" | "none" | "report" | "derate"
                ) || !fault["detection"].is_null()
                {
                    return Err(
                        "逐项故障检测与动作尚未接入固件生成，不能忽略配置或替换为关闭 PWM。".into(),
                    );
                }
            }
            json!({})
        }
        _ => return Err(format!("{id} 尚无模块实现。")),
    })
}

#[cfg(test)]
mod feature_switch_tests {
    use super::*;
    #[test]
    fn selected_processing_controls_generated_values_without_defaulting_on() {
        let mut project = super::super::neo::expected().clone();
        project["instances"]["alg-feedback"]["parameters"]["velocityEstimation"] =
            json!("difference");
        let off = values(&project, "app-control").unwrap();
        assert!(off.get("speed_filter_hz").is_none());
        assert!(off.get("position_filter_hz").is_none());
        assert!(off.get("torque_filter_hz").is_none());
        assert!(off.get("acceleration").is_none());
        project["instances"]["alg-feedback"]["parameters"]["velocityEstimation"] = json!("none");
        assert_eq!(
            values(&project, "alg-feedback").unwrap()["velocity_difference"],
            false
        );
        assert!(
            values(&project, "app-control")
                .unwrap_err()
                .contains("差分速度估算")
        );
    }
}
