use serde_json::{Value, json};

pub const TEMPERATURE_TASK: &str = "temperature";
pub const TEMPERATURE_MIN_HZ: f64 = 1.0;
pub const TEMPERATURE_MAX_HZ: f64 = 1000.0;
pub const BACKGROUND_TASKS: &[&str] = &["communication", "diagnostics", "calibration", "control"];
pub const BACKGROUND_MAX_HZ: f64 = 1_000_000.0;

pub fn background_frequency_hz(project: &Value, id: &str) -> Result<f64, String> {
    let title = match id {
        "communication" => "通信",
        "diagnostics" => "故障",
        "calibration" => "校准",
        "control" => "控制环",
        _ => return Err("不支持此任务。".into()),
    };
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or("请配置调度器任务。")?;
    let mut selected = tasks.iter().filter(|task| task["id"] == id);
    let task = selected
        .next()
        .ok_or_else(|| format!("请配置{title}任务。"))?;
    if selected.next().is_some() {
        return Err(format!("{title}任务不能重复。"));
    }
    let value = if id == "control" {
        project
            .pointer("/instances/app-control/parameters/outerHz")
            .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
            .unwrap_or(&Value::Null)
    } else {
        &task["frequencyHz"]
    };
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

pub fn initialize(project: &mut Value) {
    if let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        tasks.retain(|task| {
            task["id"] != "maintenance" || task["entries"] != json!(["records.step"])
        });
        for task in tasks {
            let name = match (task["id"].as_str(), task["name"].as_str()) {
                (Some("communication"), Some("通信任务")) => "通信",
                (Some("calibration"), Some("校准任务")) => "校准",
                (Some("diagnostics"), Some("故障诊断任务")) => "故障",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_inherit_old_rate_once_and_then_keep_their_own_rate() {
        let mut p = json!({"build":{"firmwareTarget":"foc-v1"},"firmwarePolicy":{},
            "instances":{"app-control":{"parameters":{"outerHz":800}}},
            "design":{"schedule":{"tasks":[{"id":"diagnostics","frequencyHz":null}]}}});
        initialize(&mut p);
        assert_eq!(background_frequency_hz(&p, "diagnostics").unwrap(), 800.0);
        p["instances"]["app-control"]["parameters"]["outerHz"] = json!(500);
        initialize(&mut p);
        assert_eq!(background_frequency_hz(&p, "diagnostics").unwrap(), 800.0);
    }

    #[test]
    fn legacy_temperature_rate_moves_into_tasks_and_preserves_existing_tasks() {
        for (key, value, hz) in [
            ("temperatureFrequencyHz", json!(125), 125.0),
            ("temperaturePeriodUs", json!(10000), 100.0),
        ] {
            let mut project = json!({"build":{"firmwareTarget":"foc-v1"},
                "firmwarePolicy":{key:value},"design":{"schedule":{"tasks":[{"id":"control"}]}}});
            initialize(&mut project);
            assert_eq!(temperature_frequency_hz(&project).unwrap(), hz);
            assert_eq!(
                project["design"]["schedule"]["tasks"][0],
                json!({"id":"control"})
            );
            assert!(project["firmwarePolicy"].get(key).is_none());
            let migrated = project.clone();
            initialize(&mut project);
            assert_eq!(project, migrated);
        }
    }

    #[test]
    fn saved_temperature_task_takes_precedence_over_legacy_policy() {
        let mut project = json!({"build":{"firmwareTarget":"foc-v1"},"firmwarePolicy":{},
            "design":{"schedule":{"tasks":[]}}});
        initialize(&mut project);
        project["design"]["schedule"]["tasks"][0]["frequencyHz"] = json!(80);
        project["firmwarePolicy"]["temperatureFrequencyHz"] = json!(100);
        project["firmwarePolicy"]["temperaturePeriodUs"] = json!(20000);
        initialize(&mut project);
        assert_eq!(temperature_period_us(&project).unwrap(), 12500);
        assert_eq!(
            project["design"]["schedule"]["tasks"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(project["firmwarePolicy"], json!({}));
    }

    #[test]
    fn temperature_task_rejects_invalid_rates_and_duplicates() {
        let mut project = json!({"build":{"firmwareTarget":"foc-v1"},"firmwarePolicy":{},
            "design":{"schedule":{"tasks":[]}}});
        assert!(temperature_period_us(&project).is_err());
        initialize(&mut project);
        for invalid in [json!(0), json!(-1), json!(1001), json!("50"), Value::Null] {
            project["design"]["schedule"]["tasks"][0]["frequencyHz"] = invalid;
            assert!(temperature_period_us(&project).is_err());
        }
        project["design"]["schedule"]["tasks"][0]["frequencyHz"] = json!(60);
        assert_eq!(temperature_period_us(&project).unwrap(), 16667);
        let duplicate = project["design"]["schedule"]["tasks"][0].clone();
        project["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        assert!(temperature_period_us(&project).is_err());
    }
}
