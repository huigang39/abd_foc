use crate::gui;
use crate::views::form::{
    self, fields, module_fields, number_field, section, select_field, text_field, unique_id,
};
use crate::widgets as w;
use rtcore::configuration::{Configuration, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn scheduler(ui: &mut gui::Ui, config: &mut Configuration) {
    execution_fields(ui, config);
    let baseline = form::saved(ui);
    let saved_config = Configuration(baseline["configuration"].clone());
    let fixed = config.0["build"]["firmwareTarget"] == "foc-v1";
    let mut tasks = items(&config.0["design"]["schedule"]["tasks"]).to_vec();
    let before = tasks.clone();
    let mut remove = None;
    for task in &mut tasks {
        let id = string(&task["id"]).to_owned();
        let saved_task = form::member(&saved_config.0["design"]["schedule"]["tasks"], &task["id"]);
        if !fixed && id == "current" {
            continue;
        }
        let temperature = id == rtcore::schedule::TEMPERATURE_TASK;
        let sound = id == rtcore::schedule::SOUND_TASK;
        let background = rtcore::schedule::BACKGROUND_TASKS.contains(&id.as_str());
        let custom =
            !temperature && !background && items(&task["entries"]).is_empty() && task["trigger"] == "periodic";
        let (actual_frequency, execution_hint) = execution(config, &id);
        let frequency = if background || temperature {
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
        let saved_frequency = if background || temperature {
            saved_task["frequencyHz"].as_f64()
        } else if saved_config.0["build"]["firmwareTarget"] == "foc-v1" {
            execution(&saved_config, &id).0
        } else {
            saved_task["frequencyHz"].as_f64().or_else(|| {
                (saved_task["trigger"] == "diagnostics")
                    .then(|| saved_config.parameters("app-control")["outerHz"].as_f64())
                    .flatten()
            })
        };
        let saved_rate = json!({"frequencyHz":saved_frequency});
        let before_values = values.clone();
        let mut remove_task = false;
        let mut body = |ui: &mut gui::Ui, remove: bool, task: &mut Value| {
            if remove { return; }
            if custom {
                fields(
                    ui,
                    "name",
                    &json!([text_field("name", rtcore::tr!("configuration.task_name"))]),
                    task,
                    saved_task,
                );
            }
            form::grid(ui, "task-settings", |ui| {
            let mut priority = number_field("priority", "优先级", "");
            priority["min"] = json!(if id == "current" { 0 } else { 1 });
            priority["max"] = json!(15);
            priority["type"] = json!("integer");
            ui.add_enabled_ui(id != "current", |ui| {
                fields(ui, "priority", &json!([priority]), task, saved_task);
            });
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
                        &saved_rate,
                    );
                })
                .response
                .on_hover_text(execution_hint);
                return;
            }
            let mut field = number_field(
                "frequencyHz",
                rtcore::tr!("configuration.schedule_frequency"),
                "Hz",
            );
            if id == rtcore::schedule::SOUND_TASK {
                field["min"] = json!(100);
                field["max"] = json!(2000);
            } else if temperature {
                field["min"] = json!(rtcore::schedule::TEMPERATURE_MIN_HZ);
                field["max"] = json!(rtcore::schedule::TEMPERATURE_MAX_HZ);
            } else if background {
                field["min"] = json!(1);
                field["max"] = json!(rtcore::schedule::BACKGROUND_MAX_HZ);
            }
            fields(ui, "rate", &json!([field]), &mut values, &saved_rate);
            });
        };
        let task_id = id.clone();
        let task_title = label(&task["name"]).to_owned();
        if custom || sound {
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
            task["frequencyHz"] = values["frequencyHz"].clone();
        }
    }
    if let Some(id) = remove {
        tasks.retain(|t| t["id"] != id);
    }
    if !fixed {
        section(
            ui,
            "performance",
            rtcore::tr!("configuration.performance_logs"),
            |ui| module_fields(ui, config, "app-scheduler", &[]),
        );
    }
    let sound_selected = tasks.iter().any(|task| task["id"] == rtcore::schedule::SOUND_TASK);
    let add = ui
        .add_enabled_ui((!fixed || !sound_selected) && tasks.len() < 16, |ui| {
            w::add_button(ui, if fixed { "添加 MIDI 任务" } else { rtcore::tr!("configuration.add_task") })
        })
        .inner
        .on_disabled_hover_text(if fixed {
            "已添加 MIDI 任务"
        } else {
            "最多 16 个任务"
        });
    if add.clicked() {
        if fixed {
            tasks.push(rtcore::schedule::sound_task());
        } else {
        let id = unique_id(&tasks, "user-task");
        let priority = (1..16)
            .find(|p| !tasks.iter().any(|t| t["priority"] == *p))
            .unwrap_or(15);
        tasks.push(json!({"id":id,"name":rtcore::tr!("configuration.custom_task"),"trigger":"periodic","frequencyHz":1000,"priority":priority,"budgetUs":null,"entries":[]}));
        }
    }
    form::mark_changed(
        ui,
        &add,
        &form::identities(&tasks),
        &form::identities(items(&saved_config.0["design"]["schedule"]["tasks"])),
    );
    if tasks != before {
        if tasks.iter().zip(&before).any(|(task, saved)| task["priority"] != saved["priority"]) {
            config.0["instances"]["app-scheduler"]["parameters"]["schedulingAlgorithm"] = json!("fixed_priority");
        }
        config.0["design"]["schedule"]["tasks"] = json!(tasks);
    }
}

fn execution_fields(ui: &mut gui::Ui, config: &mut Configuration) {
    let mcu = rtcore::configuration::mcu_definition(string(&config.0["target"]["mcu"]));
    let cores = items(&mcu["cores"]);
    if cores.len() < 2 {
        return;
    }
    let mut options: Vec<_> = cores
        .iter()
        .map(|core| json!({"value":core["id"],"label":core["label"]}))
        .collect();
    options.push(json!({"value":"mixed","label":"自定义模块分配","disabled":true}));
    let mut values = json!({});
    let mut baseline = json!({});
    let saved = form::saved(ui);
    for (id, _) in rtcore::execution::LAYERS {
        values[id] = json!(rtcore::execution::layer_core(&config.0, id));
        baseline[id] = json!(rtcore::execution::layer_core(&saved["configuration"], id));
    }
    let before = values.clone();
    section(ui, "execution-layers", "运行内核", |ui| {
        let definitions: Vec<_> = rtcore::execution::LAYERS
            .iter()
            .map(|(id, title)| select_field(id, title, json!(options)))
            .collect();
        fields(ui, "cores", &json!(definitions), &mut values, &baseline);
    });
    for (id, _) in rtcore::execution::LAYERS {
        if values[id] != before[id] {
            rtcore::execution::assign_layer(&mut config.0, id, string(&values[id]));
        }
    }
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
        "control" => (
            rtcore::schedule::background_frequency_hz(&config.0, "control").ok(),
            "控制环分频的基准频率",
        ),
        _ => (None, "未接入"),
    }
}
