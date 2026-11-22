use crate::views::form::{
    fields, module_fields, number_field, section, select_field, text_field, unique_id,
};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{Configuration, catalog, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn scheduler(ui: &mut egui::Ui, config: &mut Configuration) {
    let mut tasks = items(&config.0["design"]["schedule"]["tasks"]).to_vec();
    let before = tasks.clone();
    if ui
        .add_enabled(
            tasks.len() < 16,
            egui::Button::new(rtcore::tr!("configuration.add_task")),
        )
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
        if matches!(id.as_str(), "current" | "maintenance") {
            continue;
        }
        let control = task["trigger"] == "control";
        let custom = items(&task["entries"]).is_empty() && task["trigger"] == "periodic";
        let frequency = if control {
            config.parameters("app-control")["outerHz"].as_f64()
        } else {
            task["frequencyHz"].as_f64()
        };
        let frequency = if task["trigger"] == "diagnostics" && frequency.is_none() {
            config.parameters("app-control")["outerHz"].as_f64()
        } else {
            frequency
        };
        let mut values =
            json!({"frequencyHz":frequency,"periodUs":frequency.filter(|f|*f>0.0).map(|f|1e6/f)});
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
            let field = if control {
                number_field(
                    "frequencyHz",
                    rtcore::tr!("configuration.schedule_frequency"),
                    "Hz",
                )
            } else {
                json!({"key":"periodUs","label":rtcore::tr!("configuration.schedule_period"),"unit":"μs","type":"integer","min":1,"max":2147483647})
            };
            fields(ui, "rate", &json!([field]), &mut values);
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
        let task_title = string(&task["name"]).to_owned();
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
        if values != before_values {
            if control {
                config.set_parameter("app-control", "outerHz", values["frequencyHz"].clone());
            } else {
                task["frequencyHz"] = values["periodUs"]
                    .as_f64()
                    .filter(|p| *p > 0.0)
                    .map(|p| json!(1e6 / p))
                    .unwrap_or(Value::Null);
            }
        }
    }
    if let Some(id) = remove {
        tasks.retain(|t| t["id"] != id);
    }
    if tasks != before {
        config.0["design"]["schedule"]["tasks"] = json!(tasks);
    }
    section(
        ui,
        "performance",
        rtcore::tr!("configuration.performance_logs"),
        |ui| module_fields(ui, config, "app-scheduler", &[]),
    );
}
