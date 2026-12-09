use serde_json::{Value, json};

pub const TEMPERATURE_TASK: &str = "temperature";
pub const TEMPERATURE_MIN_HZ: f64 = 1.0;
pub const TEMPERATURE_MAX_HZ: f64 = 1000.0;
pub const SOUND_TASK: &str = "sound";
pub const BACKGROUND_TASKS: &[&str] = &["communication", "diagnostics", "calibration", "control", SOUND_TASK];
pub const BACKGROUND_MAX_HZ: f64 = 1_000_000.0;

pub fn background_frequency_hz(project: &Value, id: &str) -> Result<f64, String> {
    let title = match id {
        "communication" => "通信",
        "diagnostics" => "故障",
        "calibration" => "校准",
        "control" => "控制环",
        "sound" => "MIDI",
        _ => return Err("不支持此任务。".into()),
    };
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or("请配置调度器任务。")?;
    let mut selected = tasks.iter().filter(|task| task["id"] == id);
    if id == SOUND_TASK && !tasks.iter().any(|task| task["id"] == SOUND_TASK) { return Ok(1000.0); }
    let task = selected
        .next()
        .ok_or_else(|| format!("请配置{title}任务。"))?;
    if selected.next().is_some() {
        return Err(format!("{title}任务不能重复。"));
    }

    let value = if id == "control" && task["frequencyHz"].is_null() {
        project
            .pointer("/instances/app-control/parameters/outerHz")
            .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
            .unwrap_or(&Value::Null)
    } else {
        &task["frequencyHz"]
    };
    if id == SOUND_TASK {
        return value.as_f64().filter(|hz| hz.is_finite() && (100.0..=2000.0).contains(hz))
            .ok_or_else(|| "MIDI 任务频率应为 100～2000 Hz。".into());
    }
    value
        .as_f64()
        .filter(|hz| hz.is_finite() && (1.0..=BACKGROUND_MAX_HZ).contains(hz))
        .ok_or_else(|| format!("{title}频率应为 1～{BACKGROUND_MAX_HZ} Hz。"))
}

pub fn background_periods_us(project: &Value) -> Result<Vec<u32>, String> {
    BACKGROUND_TASKS
        .iter()
        .map(|id| background_frequency_hz(project, id).map(|hz| (1_000_000.0 / hz).ceil() as u32))
        .collect()
}

pub fn sound_task() -> Value {
    json!({"id":SOUND_TASK,"name":"MIDI","trigger":"periodic",
        "frequencyHz":1000,"priority":7,"budgetUs":null,"entries":[]})
}

pub fn task_priority_key(task: &Value) -> i64 {
    if task["id"] == "current" {
        0
    } else {
        task["priority"].as_i64().unwrap_or(i64::MAX)
    }
}

pub fn sort_tasks(tasks: &mut [Value]) {
    tasks.sort_by_key(task_priority_key);
}

pub fn initialize(project: &mut Value) {
    let legacy_control = project
        .pointer("/instances/app-control/parameters/outerHz")
        .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
        .cloned();
    if let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        tasks.retain(|task| {
            task["id"] != "maintenance" || task["entries"] != json!(["records.step"])
        });
        for task in tasks {
            if task["id"] == "control" && task["frequencyHz"].is_null() {
                task["frequencyHz"] = legacy_control.clone().unwrap_or(Value::Null);
            }
            let name = match (task["id"].as_str(), task["name"].as_str()) {
                (Some("communication"), Some("通信任务")) => "通信",
                (Some("calibration"), Some("校准任务")) => "校准",
                (Some("diagnostics"), Some("故障诊断任务")) => "故障",
                (Some("sound"), Some("发声" | "发声任务")) => "MIDI",
                _ => continue,
            };
            task["name"] = json!(name);
        }
    }
    let diagnostics_frequency = project
        .pointer("/instances/app-control/parameters/outerHz")
        .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
        .cloned();
    if matches!(
        project["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) && let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        for task in tasks
            .iter_mut()
            .filter(|task| task["id"] == "diagnostics" && task["frequencyHz"].is_null())
        {
            task["frequencyHz"] = diagnostics_frequency.clone().unwrap_or(json!(1000));
        }
    }
    let policy = &project["firmwarePolicy"];
    let frequency = policy
        .get("temperatureFrequencyHz")
        .cloned()
        .or_else(|| {
            policy.get("temperaturePeriodUs").map(|period| {
                period
                    .as_f64()
                    .filter(|n| n.is_finite() && *n > 0.0)
                    .map(|n| json!(1_000_000.0 / n))
                    .unwrap_or(Value::Null)
            })
        })
        .unwrap_or(json!(50));
    if matches!(
        project["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) && let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
        && !tasks.iter().any(|task| task["id"] == TEMPERATURE_TASK)
    {
        tasks.push(
            json!({"id":TEMPERATURE_TASK,"name":"温度采样","trigger":"periodic",
            "frequencyHz":frequency,"priority":6,"budgetUs":null,"entries":[]}),
        );
    }
    if let Some(policy) = project["firmwarePolicy"].as_object_mut() {
        policy.remove("temperatureFrequencyHz");
        policy.remove("temperaturePeriodUs");
    }
    if project["design"]["schedule"]["tasks"]
        .as_array()
        .is_some_and(|tasks| tasks.iter().any(|t| t["id"] == "control"))
    {
        for id in ["app-control", "app-motion"] {
            if let Some(parameters) = project
                .pointer_mut(&format!("/instances/{id}/parameters"))
                .and_then(Value::as_object_mut)
            {
                parameters.remove("outerHz");
            }
        }
    }
    if let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        sort_tasks(tasks);
    }
}

pub fn temperature_frequency_hz(project: &Value) -> Result<f64, String> {
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or("请配置调度器任务。")?;
    let mut temperature = tasks.iter().filter(|task| task["id"] == TEMPERATURE_TASK);
    let task = temperature.next().ok_or("请配置温度采样任务。")?;
    if temperature.next().is_some() {
        return Err("温度采样任务不能重复。".into());
    }
    task["frequencyHz"]
        .as_f64()
        .filter(|hz| hz.is_finite() && (TEMPERATURE_MIN_HZ..=TEMPERATURE_MAX_HZ).contains(hz))
        .ok_or_else(|| "温度采样频率应为 1～1000 Hz。".into())
}

pub fn temperature_period_us(project: &Value) -> Result<u32, String> {
    Ok((1_000_000.0 / temperature_frequency_hz(project)?).ceil() as u32)
}
