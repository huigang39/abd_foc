use crate::views::form::{
    fields, module_fields, number_field, section, select_field, text_field, unique_id,
};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{Configuration, catalog, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn scheduler(ui: &mut egui::Ui, config: &mut Configuration) {
    let fixed = config.0["build"]["firmwareTarget"] == "foc-v1";
    let mut tasks = items(&config.0["design"]["schedule"]["tasks"]).to_vec();
    let before = tasks.clone();
    if ui
        .add_enabled(
            !fixed && tasks.len() < 16,
            egui::Button::new(rtcore::tr!("configuration.add_task")),
        )
        .on_disabled_hover_text(if fixed {
            "自定义任务暂未接入"
        } else {
            "最多 16 个任务"
        })
        .clicked()
    {
        let id = unique_id(&tasks, "user-task");
        let priority = (1..16)
            .find(|p| !tasks.iter().any(|t| t["priority"] == *p))
            .unwrap_or(15);
        tasks.push(json!({"id":id,"name":rtcore::tr!("configuration.custom_task"),"trigger":"periodic","frequencyHz":1000,"priority":priority,"budgetUs":null,"entries":[]}));
    }
    let mut remove = None;
    for task in &mut tasks {
        let id = string(&task["id"]).to_owned();
        if !fixed && id == "current" {
            continue;
        }
        let control = task["trigger"] == "control";
        let temperature = id == rtcore::schedule::TEMPERATURE_TASK;
        let background = rtcore::schedule::BACKGROUND_TASKS.contains(&id.as_str());
        let custom =
            !temperature && items(&task["entries"]).is_empty() && task["trigger"] == "periodic";
        let (actual_frequency, execution) = execution(config, &id);
        let frequency = if control {
            config.parameters("app-control")["outerHz"].as_f64()
        } else if background || temperature {
            task["frequencyHz"].as_f64()
        } else if fixed {
            actual_frequency
        } else {
            task["frequencyHz"].as_f64()
        };
        let frequency = if !fixed && task["trigger"] == "diagnostics" && frequency.is_none() {
            config.parameters("app-control")["outerHz"].as_f64()
        } else {
            frequency
        };
        let mut values = json!({"frequencyHz": frequency});
        let before_values = values.clone();
        let mut remove_task = false;
        let mut body = |ui: &mut egui::Ui, remove: bool, task: &mut Value| {
            if custom {
                if remove {
                    return;
                }
                fields(
                    ui,
                    "name",
                    &json!([text_field("name", rtcore::tr!("configuration.task_name"))]),
                    task,
                );
            }
            if fixed && !background && !temperature {
                ui.add_enabled_ui(false, |ui| {
                    fields(
                        ui,
                        "rate",
                        &json!([number_field(
                            "frequencyHz",
                            rtcore::tr!("configuration.schedule_frequency"),
                            "Hz"
                        )]),
                        &mut values,
                    );
                })
                .response
                .on_hover_text(execution);
                return;
            }
            let mut field = number_field(
                "frequencyHz",
                rtcore::tr!("configuration.schedule_frequency"),
                "Hz",
            );
            if temperature {
                field["min"] = json!(rtcore::schedule::TEMPERATURE_MIN_HZ);
                field["max"] = json!(rtcore::schedule::TEMPERATURE_MAX_HZ);
            } else if background {
                field["min"] = json!(1);
                field["max"] = json!(rtcore::schedule::BACKGROUND_MAX_HZ);
            }
            fields(ui, "rate", &json!([field]), &mut values);
            if fixed {
                return;
            }
            let priority = task["priority"].as_u64().unwrap_or(0);
            let level = if priority <= 3 {
                "high"
            } else if priority <= 9 {
                "normal"
            } else {
                "low"
            };
            if custom {
                let mut state = json!({"priority":level});
                fields(
                    ui,
                    "priority",
                    &json!([select_field(
                        "priority",
                        rtcore::tr!("configuration.priority"),
                        catalog()["priorities"].clone()
                    )]),
                    &mut state,
                );
                if state["priority"] != level {
                    task["priority"] = json!(match string(&state["priority"]) {
                        "high" => 3,
                        "normal" => 6,
                        _ => 12,
                    });
                }
            } else {
                let title = items(&catalog()["priorities"])
                    .iter()
                    .find(|p| p["value"] == level)
                    .map(|p| label(&p["label"]))
                    .unwrap_or("—");
                ui.label(rtcore::tr!("configuration.task_priority", priority = title));
            }
        };
        let task_id = id.clone();
        let task_title = label(&task["name"]).to_owned();
        if custom {
            w::removable_section(
                ui,
                task_id.as_str(),
                task_title.as_str(),
                14.0,
                &mut remove_task,
                |ui, remove| body(ui, remove, task),
            );
            if remove_task {
                remove = Some(task_id);
            }
        } else {
            section(ui, task_id.as_str(), task_title.as_str(), |ui| {
                body(ui, false, task)
            });
        }
        if values != before_values && (!fixed || background || temperature) {
            if control {
                config.set_parameter("app-control", "outerHz", values["frequencyHz"].clone());
            } else {
                task["frequencyHz"] = values["frequencyHz"].clone();
            }
        }
    }
    if let Some(id) = remove {
        tasks.retain(|t| t["id"] != id);
    }
    if tasks != before {
        config.0["design"]["schedule"]["tasks"] = json!(tasks);
    }
    if fixed {
        return;
    }
    section(
        ui,
        "performance",
        rtcore::tr!("configuration.performance_logs"),
        |ui| module_fields(ui, config, "app-scheduler", &[]),
    );
}

fn execution(config: &Configuration, id: &str) -> (Option<f64>, &'static str) {
    let positive = |value: &Value| value.as_f64().filter(|v| v.is_finite() && *v > 0.0);
    let board = config.parameters("bsp-peripherals");
    let sampling = positive(&board["pwmHz"]);
    let current = sampling
        .zip(positive(&board["currentLoopDivider"]))
        .map(|(hz, divider)| hz / divider);
    match id {
        "current" => (current, "由 PWM 和分频确定"),
        "control" => (positive(&config.parameters("app-control")["outerHz"]), ""),
        _ => (None, "未接入"),
    }
}
