use super::{array, at, catalog, enabled, text};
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
            let pwm = at(project, "bsp-peripherals", "pwmHz")
                .as_f64()
                .unwrap_or(0.0);
            let divider = at(project, "bsp-peripherals", "currentLoopDivider")
                .as_f64()
                .unwrap_or(0.0);
            if pwm > 0.0 && divider > 0.0 {
                json!(pwm / divider)
            } else {
                Value::Null
            }
        }
        "control" => at(project, "app-control", "outerHz").clone(),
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
    let cores = project["instances"]["bsp-platform"]["parameters"]["coreConfigs"].as_object();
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
        return Err("任务表格式不合法。".into());
    }
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .filter(|tasks| tasks.len() <= 16)
        .ok_or("任务表必须包含不超过 16 个任务。")?;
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
            return Err("任务配置格式不合法。".into());
        }
    }
    let mut tasks = tasks.clone();
    if at(project, "app-scheduler", "schedulingAlgorithm") == "rate_monotonic" {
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
        "bsp-peripherals" => format!(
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
        "alg-modulation" => format!(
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
        _ => array(&catalog()["entries"])
            .iter()
            .find(|entry| entry["moduleId"] == module)
            .map(|entry| text(&entry["id"]).to_string())
            .unwrap_or_default(),
    }
}
#[path = "schedule_validation.rs"]
mod validation;
pub fn validate(project: &Value) -> Vec<Value> {
    validation::validate(project)
}
