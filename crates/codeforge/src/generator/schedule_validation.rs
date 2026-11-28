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
            | rtcore::schedule::TEMPERATURE_TASK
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
pub(super) fn validate(project: &Value) -> Vec<Value> {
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
    if super::super::foc::is_target(project) {
        if let Err(error) = rtcore::schedule::background_periods_us(project) {
            report(
                &mut issues,
                "background",
                "error",
                "任务频率无效",
                error,
                "app-scheduler",
            );
        }
        if let Err(error) = rtcore::schedule::temperature_frequency_hz(project) {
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
        .any(|task| task["id"] == rtcore::schedule::TEMPERATURE_TASK)
    {
        report(
            &mut issues,
            "temperature",
            "error",
            "温度采样任务尚未接入此固件",
            "请选择支持温度采样的固件。",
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
                "每个任务需要独立标识。",
            );
        }
        if text(&task["name"]).trim().is_empty() {
            add("name", "pending", "任务名称待填写", "请为任务命名。");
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
                "电流环为 0；应用任务使用 1–15，数字越小越先派发。",
            );
        }
        if matches!(text(&task["trigger"]), "current" | "control") && !task["frequencyHz"].is_null()
        {
            add(
                "source",
                "error",
                "任务周期有重复来源",
                "电流环与控制环使用对应配置，不单独保存频率。",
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
                "没有已启用的调用入口，不会参与固件派发。",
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
                    "设置有效频率后计算任务周期。",
                );
            } else if task["trigger"] != "current"
                && !(super::super::foc::is_target(project)
                    && rtcore::schedule::BACKGROUND_TASKS.contains(&id))
                && (period.fract() != 0.0 || !(1.0..2_147_483_648.0).contains(&period))
            {
                add(
                    "period",
                    "error",
                    "任务周期不适用当前时基",
                    "周期必须是 1 至 2,147,483,647 μs 之间的整数。",
                );
            }
            if array(&resolved["cores"]).len() > 1 {
                add(
                    "cores",
                    "error",
                    "任务跨越多个内核",
                    "顺序任务只能在同一内核执行，请拆分并用快照交接。",
                );
            }
            for core in array(&resolved["cores"]) {
                if !priorities.insert((text(core), priority)) {
                    add(
                        "conflict",
                        "error",
                        "同核任务优先级重复",
                        "同核任务需要不同优先级。",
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
                    "预算必须大于零且不能超过控制周期。",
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
                    "硬件事件和调度器入口不能重复派发。",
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
                    "调用入口只能安排在一个任务中。",
                    "app-scheduler",
                );
            }
            let module = text(&e["moduleId"]);
            if enabled(project, module)
                && (module.starts_with("foc-") || module == "bsp-peripherals")
                && task["trigger"] != "current"
            {
                report(
                    &mut issues,
                    &format!("domain-{eid}"),
                    "error",
                    "调用入口需要跟随电流环",
                    "采样、反馈、观测与电流环当前使用同一控制周期。",
                    module,
                );
            }
            if module == "app-control" && task["trigger"] != "control" {
                report(
                    &mut issues,
                    "motion-domain",
                    "error",
                    "控制环入口需要控制环任务",
                    "控制环周期由调度器统一配置。",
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
                "电流环和控制环任务各保留一个。",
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
                "为参与编译的模块指定任务，运行期开启时才能被派发。",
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
                format!("{a} 必须先于 {b}。"),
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
                            "不能按同周期直接传递。",
                            text(&link["toModule"]),
                        );
                    } else {
                        before(&mut issues, &from, &to);
                    }
                }
            }
        }
    }
    if let Some(control) = scheduled.iter().find(|t| t["trigger"] == "control") {
        for task in &scheduled {
            if task["trigger"] != "current"
                && task["id"] != control["id"]
                && !array(&task["entries"]).is_empty()
                && !(array(
                    &tasks[scheduled
                        .iter()
                        .position(|t| std::ptr::eq(t, task))
                        .unwrap()]["entries"],
                ) == [json!("diagnostics.step")])
                && array(&task["cores"])
                    .iter()
                    .any(|core| array(&control["cores"]).contains(core))
                && task["priority"].as_i64() <= control["priority"].as_i64()
            {
                report(
                    &mut issues,
                    &format!("control-priority-{}", text(&task["id"])),
                    "error",
                    "控制环应先于普通应用任务派发",
                    "同核通信、校准、存储应低于控制环优先级；故障诊断可先执行。",
                    "app-scheduler",
                );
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
