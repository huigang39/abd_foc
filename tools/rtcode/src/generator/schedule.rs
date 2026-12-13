pub mod schedule {
    use crate::generator::{array, at, catalog, enabled, text};
    use serde_json::{Value, json};

    pub fn period_microseconds(hz: f64) -> f64 {
        let period = 1e6 / hz;
        let nearest = period.round();
        if (1.0..=9_007_199_254_740_991.0).contains(&nearest)
            && (period - nearest).abs() <= 4.0 * f64::EPSILON * period.abs().max(1.0)
        {
            nearest
        } else {
            period
        }
    }
    fn frequency(project: &Value, task: &Value) -> Value {
        match text(&task["trigger"]) {
            "current" => {
                let pwm = at(project, "hw-peripherals", "pwmHz")
                    .as_f64()
                    .unwrap_or(0.0);
                let divider = at(project, "hw-peripherals", "currentLoopDivider")
                    .as_f64()
                    .unwrap_or(0.0);
                if pwm > 0.0 && divider > 0.0 {
                    json!(pwm / divider)
                } else {
                    Value::Null
                }
            }
            "control" => crate::schedule::background_frequency_hz(project, "control")
                .map(|hz| json!(hz))
                .unwrap_or(Value::Null),
            "diagnostics" if task["frequencyHz"].is_null() => {
                at(project, "app-control", "outerHz").clone()
            }
            _ => task["frequencyHz"].clone(),
        }
    }
    fn entry(id: &str) -> Option<&'static Value> {
        array(&catalog()["entries"])
            .iter()
            .find(|item| item["id"] == id)
    }
    pub fn module_core(project: &Value, id: &str) -> String {
        let explicit = text(&project["execution"]["assignments"][id]);
        if !explicit.is_empty() {
            return explicit.into();
        }
        let cores = project["instances"]["hw-platform"]["parameters"]["coreConfigs"].as_object();
        cores
            .filter(|cores| cores.len() == 1)
            .and_then(|cores| cores.keys().next())
            .cloned()
            .unwrap_or_default()
    }
    fn effective(project: &Value) -> Result<Vec<Value>, String> {
        let schedule = &project["design"]["schedule"];
        if !schedule
            .as_object()
            .is_some_and(|map| map.len() == 1 && map.contains_key("tasks"))
        {
            return Err("任务表格式不合法".into());
        }
        let tasks = project["design"]["schedule"]["tasks"]
            .as_array()
            .filter(|tasks| tasks.len() <= 16)
            .ok_or("任务表必须包含不超过 16 个任务")?;
        for task in tasks {
            let keys = [
                "id",
                "name",
                "trigger",
                "frequencyHz",
                "priority",
                "budgetUs",
                "entries",
            ];
            if !task.as_object().is_some_and(|map| {
                map.len() == keys.len() && keys.iter().all(|key| map.contains_key(*key))
            }) || !task["id"].is_string()
                || !task["name"].is_string()
                || !matches!(
                    text(&task["trigger"]),
                    "current" | "control" | "periodic" | "diagnostics"
                )
                || task["priority"].as_i64().is_none()
                || !task["entries"]
                    .as_array()
                    .is_some_and(|entries| entries.iter().all(Value::is_string))
                || ["frequencyHz", "budgetUs"]
                    .iter()
                    .any(|key| !task[key].is_null() && task[key].as_f64().is_none())
            {
                return Err("任务配置格式不合法".into());
            }
        }
        let mut tasks = tasks.clone();
        if !crate::generator::foc::is_target(project) && at(project, "app-scheduler", "schedulingAlgorithm") == "rate_monotonic" {
            let mut order: Vec<usize> = (0..tasks.len())
                .filter(|index| tasks[*index]["trigger"] != "current")
                .collect();
            let rank = |task: &Value| {
                if array(&task["entries"]) == [json!("diagnostics.step")] {
                    0
                } else if task["trigger"] == "control" {
                    1
                } else {
                    2
                }
            };
            order.sort_by(|a, b| {
                frequency(project, &tasks[*b])
                    .as_f64()
                    .unwrap_or(0.0)
                    .total_cmp(&frequency(project, &tasks[*a]).as_f64().unwrap_or(0.0))
                    .then_with(|| rank(&tasks[*a]).cmp(&rank(&tasks[*b])))
                    .then_with(|| text(&tasks[*a]["id"]).cmp(text(&tasks[*b]["id"])))
            });
            for (index, task) in tasks.iter_mut().enumerate() {
                task["priority"] = json!(if task["trigger"] == "current" {
                    0
                } else {
                    order.iter().position(|item| *item == index).unwrap() + 1
                });
            }
        }
        Ok(tasks)
    }
    pub fn scheduled_tasks(project: &Value) -> Result<Vec<Value>, String> {
        effective(project)?
            .into_iter()
            .map(|mut task| {
                task["frequencyHz"] = frequency(project, &task);
                let entries: Vec<Value> = array(&task["entries"])
                    .iter()
                    .filter_map(|id| entry(text(id)))
                    .filter(|item| enabled(project, text(&item["moduleId"])))
                    .cloned()
                    .collect();
                let mut cores = Vec::<String>::new();
                for item in &entries {
                    let core = module_core(project, text(&item["moduleId"]));
                    if !core.is_empty() && !cores.contains(&core) {
                        cores.push(core);
                    }
                }
                task["entries"] = json!(entries);
                task["cores"] = json!(cores);
                Ok(task)
            })
            .collect()
    }
    pub fn scheduler_tasks(project: &Value) -> Result<Vec<Value>, String> {
        let core = module_core(project, "app-scheduler");
        let mut tasks: Vec<_> = scheduled_tasks(project)?
            .into_iter()
            .filter(|task| {
                task["trigger"] != "current"
                    && !array(&task["entries"]).is_empty()
                    && array(&task["cores"]).len() == 1
                    && task["cores"][0] == core
            })
            .collect();
        tasks.sort_by_key(|task| task["priority"].as_i64().unwrap_or(0));
        Ok(tasks)
    }
    fn field_entry(module: &str, role: &str, name: &str) -> String {
        match module {
            "hw-peripherals" => format!(
                "peripherals.{}",
                if if role == "output" {
                    ["duty", "gate_enable"].contains(&name)
                } else {
                    ["duty_request", "gate_request", "trip"].contains(&name)
                } {
                    "apply"
                } else {
                    "sample"
                }
            ),
            "algo-modulation" => format!(
                "modulation.{}",
                if if role == "output" {
                    ["current_dq", "valid"].contains(&name)
                } else {
                    !["voltage_dq", "enable"].contains(&name)
                } {
                    "transform"
                } else {
                    "update"
                }
            ),
            "algo-current" => {
                let is_feedback = if role == "output" {
                    ["electrical_angle", "motor_velocity", "joint_position", "valid"]
                        .contains(&name)
                } else {
                    [
                        "motor_angle",
                        "output_angle",
                        "sample_time_us",
                        "motor_valid",
                        "output_valid",
                        "electrical_offset",
                    ]
                    .contains(&name)
                };
                if is_feedback {
                    "feedback.step".into()
                } else {
                    "current.step".into()
                }
            }
            "app-state" => {
                let is_fast_gate = if role == "output" {
                    ["enabled", "state", "fault_flags"].contains(&name)
                } else {
                    [
                        "hardware_ready",
                        "calibration_valid",
                        "feedback_valid",
                        "fault_flags",
                    ]
                    .contains(&name)
                };
                if is_fast_gate {
                    "control.step".into()
                } else {
                    "state_machine.step".into()
                }
            }
            _ => array(&catalog()["entries"])
                .iter()
                .find(|entry| entry["moduleId"] == module)
                .map(|entry| text(&entry["id"]).to_string())
                .unwrap_or_default(),
        }
    }
    pub fn validate(project: &Value) -> Vec<Value> {
        validation::validate(project)
    }

    mod validation {
        use super::*;
        use std::collections::{HashMap, HashSet};
        fn report(
            issues: &mut Vec<Value>,
            id: &str,
            level: &str,
            title: &str,
            message: impl Into<String>,
            module: &str,
        ) {
            issues.push(json!({"id":format!("schedule-{id}"),"level":level,"title":title,"message":message.into(),"moduleId":module}));
        }
        fn builtin(task: &Value) -> bool {
            matches!(
                text(&task["id"]),
                "current"
                    | "control"
                    | "communication"
                    | "calibration"
                    | "diagnostics"
                    | "maintenance"
                    | crate::schedule::TEMPERATURE_TASK
            ) || task["trigger"] != "periodic"
                || array(&task["entries"]).iter().any(|id| {
                    matches!(
                        text(id),
                        "peripherals.sample"
                            | "feedback.step"
                            | "modulation.transform"
                            | "observer.step"
                            | "friction.step"
                            | "control.step"
                            | "current.step"
                            | "modulation.update"
                            | "peripherals.apply"
                            | "state_machine.step"
                            | "motion.step"
                            | "commands.step"
                            | "zeroing.step"
                            | "diagnostics.step"
                            | "records.step"
                    )
                })
        }
        pub(crate) fn validate(project: &Value) -> Vec<Value> {
            let mut issues = Vec::new();
            let tasks = match effective(project) {
                Ok(tasks) => tasks,
                Err(error) => {
                    report(
                        &mut issues,
                        "shape",
                        "error",
                        "任务表格式不合法",
                        error,
                        "app-scheduler",
                    );
                    return issues;
                }
            };
            let scheduled = scheduled_tasks(project).unwrap_or_default();
            if crate::generator::foc::is_target(project) {
                if let Err(error) = crate::schedule::background_periods_us(project) {
                    report(
                        &mut issues,
                        "background",
                        "error",
                        "任务频率无效",
                        error,
                        "app-scheduler",
                    );
                }
                if let Err(error) = crate::schedule::temperature_frequency_hz(project) {
                    report(
                        &mut issues,
                        "temperature",
                        "error",
                        "温度采样任务配置无效",
                        error,
                        "app-scheduler",
                    );
                }
            } else if tasks
                .iter()
                .any(|task| task["id"] == crate::schedule::TEMPERATURE_TASK)
            {
                report(
                    &mut issues,
                    "temperature",
                    "error",
                    "温度采样任务尚未接入此固件",
                    "请选择支持温度采样的固件",
                    "app-scheduler",
                );
            }
            let mut ids = HashSet::new();
            let mut locations = HashMap::<String, (usize, usize)>::new();
            let mut priorities = HashSet::new();
            for (index, task) in tasks.iter().enumerate() {
                let id = text(&task["id"]);
                let mut add = |suffix: &str, level: &str, title: &str, message: &str| {
                    report(
                        &mut issues,
                        &format!("{suffix}-{id}"),
                        level,
                        title,
                        message,
                        "app-scheduler",
                    )
                };
                if id.trim().is_empty() || !ids.insert(id) {
                    add(
                        "id",
                        "error",
                        "任务标识重复或为空",
                        "每个任务需要独立标识",
                    );
                }
                if text(&task["name"]).trim().is_empty() {
                    add("name", "pending", "任务名称待填写", "请为任务命名");
                }
                let priority = task["priority"].as_i64().unwrap_or(-1);
                if !(0..=15).contains(&priority)
                    || task["trigger"] == "current" && priority != 0
                    || task["trigger"] != "current" && priority == 0
                {
                    add(
                        "priority",
                        "error",
                        "任务优先级无效",
                        "电流环为 0; 应用任务使用 1–15, 数字越小越先派发",
                    );
                }
                if task["trigger"] == "current" && !task["frequencyHz"].is_null() {
                    add(
                        "source",
                        "error",
                        "任务周期有重复来源",
                        "电流环频率由 PWM 和电流环分频确定",
                    );
                }
                let resolved = &scheduled[index];
                let entries = array(&resolved["entries"]);
                let custom = !builtin(task);
                if entries.is_empty() && custom {
                    add(
                        "unbound",
                        "pending",
                        "自定义任务未绑定执行入口",
                        "没有已启用的调用入口, 不会参与固件派发",
                    );
                }
                let hz = resolved["frequencyHz"].as_f64().unwrap_or(0.0);
                let period = period_microseconds(hz);
                if !entries.is_empty() || custom {
                    if hz <= 0.0 || !period.is_finite() {
                        add(
                            "frequency",
                            "pending",
                            "任务周期待配置",
                            "设置有效频率后计算任务周期",
                        );
                    } else if task["trigger"] != "current"
                        && !(crate::generator::foc::is_target(project)
                            && crate::schedule::BACKGROUND_TASKS.contains(&id))
                        && (period.fract() != 0.0 || !(1.0..2_147_483_648.0).contains(&period))
                    {
                        add(
                            "period",
                            "error",
                            "任务周期不适用当前时基",
                            "周期必须是 1 至 2,147,483,647 μs 之间的整数",
                        );
                    }
                    if array(&resolved["cores"]).len() > 1
                        && !(crate::generator::foc::is_target(project)
                            && !custom
                            && crate::generator::core_deployment::CoreDeployment::requested(project))
                    {
                        add(
                            "cores",
                            "error",
                            "任务跨越多个内核",
                            "顺序任务只能在同一内核执行, 请拆分并用快照交接",
                        );
                    }
                    for core in array(&resolved["cores"]) {
                        if !priorities.insert((text(core), priority)) {
                            add(
                                "conflict",
                                "error",
                                "同核任务优先级重复",
                                "同核任务需要不同优先级",
                            );
                        }
                    }
                    if task["budgetUs"]
                        .as_f64()
                        .is_some_and(|budget| budget <= 0.0 || budget > period)
                    {
                        add(
                            "budget",
                            "error",
                            "任务执行预算无效",
                            "预算必须大于零且不能超过控制周期",
                        );
                    }
                }
                for (position, eid) in array(&task["entries"]).iter().enumerate() {
                    let eid = text(eid);
                    let Some(e) = entry(eid).filter(|e| e["trigger"] == "task") else {
                        report(
                            &mut issues,
                            &format!("entry-{eid}"),
                            "error",
                            "任务含无效调用入口",
                            "硬件事件和调度器入口不能重复派发",
                            "app-scheduler",
                        );
                        continue;
                    };
                    if locations.insert(eid.into(), (index, position)).is_some() {
                        report(
                            &mut issues,
                            &format!("duplicate-{eid}"),
                            "error",
                            "调用入口被重复安排",
                            "调用入口只能安排在一个任务中",
                            "app-scheduler",
                        );
                    }
                    let module = text(&e["moduleId"]);
                    if enabled(project, module)
                        && (module.starts_with("algo-") || module == "hw-peripherals")
                        && task["trigger"] != "current"
                    {
                        report(
                            &mut issues,
                            &format!("domain-{eid}"),
                            "error",
                            "调用入口需要跟随电流环",
                            "采样, 反馈, 观测与电流环当前使用同一控制周期",
                            module,
                        );
                    }
                    if module == "app-control" && task["trigger"] != "control" {
                        report(
                            &mut issues,
                            "motion-domain",
                            "error",
                            "控制环入口需要控制环任务",
                            "控制环周期由调度器统一配置",
                            "app-control",
                        );
                    }
                }
            }
            for trigger in ["current", "control"] {
                if tasks.iter().filter(|t| t["trigger"] == trigger).count() != 1 {
                    report(
                        &mut issues,
                        &format!("required-{trigger}"),
                        "error",
                        "缺少或重复的控制任务",
                        "电流环和控制环任务各保留一个",
                        "app-scheduler",
                    );
                }
            }
            for e in array(&catalog()["entries"])
                .iter()
                .filter(|e| e["trigger"] == "task" && enabled(project, text(&e["moduleId"])))
            {
                let id = text(&e["id"]);
                if !locations.contains_key(id) {
                    report(
                        &mut issues,
                        &format!("missing-{id}"),
                        "pending",
                        "调用入口未安排运行任务",
                        "为参与编译的模块指定任务, 运行期开启时才能被派发",
                        text(&e["moduleId"]),
                    );
                }
            }
            let before = |issues: &mut Vec<Value>, a: &str, b: &str| {
                if let (Some(from), Some(to)) = (locations.get(a), locations.get(b))
                    && from.0 == to.0
                    && from.1 >= to.1
                {
                    report(
                        issues,
                        &format!("order-{a}-{b}"),
                        "error",
                        "任务内执行顺序冲突",
                        format!("{a} 必须先于 {b}"),
                        "app-scheduler",
                    );
                }
            };
            for (a, b) in [
                ("peripherals.sample", "modulation.transform"),
                ("feedback.step", "modulation.transform"),
                ("feedback.step", "observer.step"),
                ("modulation.transform", "current.step"),
                ("control.step", "current.step"),
                ("current.step", "modulation.update"),
                ("modulation.update", "peripherals.apply"),
            ] {
                before(&mut issues, a, b);
            }
            for link in array(&project["design"]["layerInterfaces"]) {
                if link["handoff"] != "call"
                    || !enabled(project, text(&link["fromModule"]))
                    || !enabled(project, text(&link["toModule"]))
                {
                    continue;
                }
                let structure = |key: &str| {
                    array(&project["design"]["structures"])
                        .iter()
                        .find(|s| s["id"] == link[key])
                };
                for map in array(&link["fieldMap"]) {
                    let field = |structure: Option<&Value>, key: &str| {
                        structure
                            .and_then(|s| array(&s["fields"]).iter().find(|f| f["id"] == map[key]))
                            .map(|f| text(&f["name"]).to_owned())
                    };
                    if let (Some(a), Some(b)) = (
                        field(structure("sourceStructure"), "sourceField"),
                        field(structure("targetStructure"), "targetField"),
                    ) {
                        let from = field_entry(text(&link["fromModule"]), "output", &a);
                        let to = field_entry(text(&link["toModule"]), "input", &b);
                        if let (Some(a), Some(b)) = (locations.get(&from), locations.get(&to)) {
                            if a.0 != b.0 {
                                report(
                                    &mut issues,
                                    &format!("handoff-{}", text(&link["id"])),
                                    "error",
                                    "跨任务连接需要快照或队列",
                                    "不能按同周期直接传递",
                                    text(&link["toModule"]),
                                );
                            } else {
                                before(&mut issues, &from, &to);
                            }
                        }
                    }
                }
            }
            let mut result = Vec::new();
            let mut seen = HashMap::new();
            for issue in issues {
                let id = text(&issue["id"]).to_owned();
                if let Some(index) = seen.get(&id) {
                    result[*index] = issue;
                } else {
                    seen.insert(id, result.len());
                    result.push(issue);
                }
            }
            result
        }
    }
}

pub mod timing {
    use crate::generator::{array, at, schedule};
    use serde_json::Value;

    pub fn adc_offset_samples(project: &Value) -> Result<u32, String> {
        let duration = at(project, "hw-peripherals", "adcOffsetDurationMs")
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or("hw-peripherals.adcOffsetDurationMs 必须为有效的正数")?;
        let hz = at(project, "hw-peripherals", "pwmHz")
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or(crate::terminal::tr("Set a positive PWM frequency to compute the offset sampling time.", "hw-peripherals.pwmHz 必须为有效的正数, 才能计算零偏采样时长"))?;
        let exact = duration * hz / 1000.0;
        let nearest = exact.round();
        let count =
            if nearest >= 1.0 && (exact - nearest).abs() <= 4.0 * f64::EPSILON * exact.abs().max(1.0) {
                nearest
            } else {
                exact.ceil()
            };
        if !count.is_finite() || !(1.0..=65536.0).contains(&count) {
            return Err(
                "hw-peripherals.adcOffsetDurationMs 按 ADC 采样频率换算后必须为 1–65536 个样本"
                    .into(),
            );
        }
        Ok(count as u32)
    }

    pub fn reference_deadline_us(project: &Value) -> Result<u32, String> {
        let periods: Vec<f64> = schedule::scheduled_tasks(project)?
            .iter()
            .filter(|task| {
                array(&task["entries"])
                    .iter()
                    .any(|entry| matches!(entry["id"].as_str(), Some("motion.step" | "zeroing.step")))
            })
            .map(|task| schedule::period_microseconds(task["frequencyHz"].as_f64().unwrap_or(0.0)))
            .collect();
        let current_period = schedule::period_microseconds(
            at(project, "hw-peripherals", "pwmHz")
                .as_f64()
                .unwrap_or(0.0)
                / at(project, "hw-peripherals", "currentLoopDivider")
                    .as_f64()
                    .unwrap_or(0.0),
        );
        if periods.is_empty()
            || periods
                .iter()
                .any(|period| !period.is_finite() || *period < 1.0 || period.fract() != 0.0)
            || !current_period.is_finite()
            || current_period <= 0.0
        {
            return Err("电流给定有效期需要有效的控制与校准任务周期".into());
        }
        let deadline = 2.0 * periods.into_iter().fold(0.0, f64::max) + current_period.ceil();
        if !deadline.is_finite() || deadline >= 2147483648.0 {
            return Err("电流给定任务周期超过安全时基范围".into());
        }
        Ok(deadline as u32)
    }


}
