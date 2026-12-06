use crate::gui;
use crate::views::form;
use crate::views::form::fields;
use crate::widgets as w;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

fn speed_feedback_field(config: &Configuration) -> Value {
    let mut field = c::field("app-control", "positionFeedback").clone();
    field["hidden"] = json!(false);
    field["label"] = json!("位置 / 速度反馈来源");
    for option in field["options"].as_array_mut().into_iter().flatten() {
        let signal = match string(&option["value"]) {
            "motor_reduction" => "sensor.motor_angle",
            "output_encoder" => "sensor.output_angle",
            _ => continue,
        };
        let available = codeforge::model_validation::algorithm_signal_available(&config.0, signal);
        option["hidden"] = json!(!available);
    }
    field
}

pub(in crate::views) fn control(ui: &mut gui::Ui, config: &mut Configuration) {
    let mut selected = items(&config.parameters("app-control")["controlLoops"]).to_vec();
    let before = selected.clone();
    for definition in items(&catalog()["motionLoops"])
        .iter()
        .filter(|d| before.contains(&d["id"]))
    {
        let mut remove = false;
        w::removable_section(
            ui,
            string(&definition["id"]),
            label(&definition["title"]),
            14.0,
            &mut remove,
            |ui, remove| {
                if remove {
                    return;
                }
                let loop_id = string(&definition["id"]);
                let divider = format!("{loop_id}Divider");
                let mut divider_field = c::field("app-control", &divider).clone();
                divider_field["description"] = json!(match loop_id {
                    "torque" => "相对于调度器中的控制任务频率",
                    "position" => "相对于速度环频率",
                    _ if rtcore::control_loops::selected(&config.0, "torque") => "相对于力矩环频率",
                    _ => "相对于调度器中的控制任务频率",
                });
                form::grid(ui, "loop-timing", |ui| {
                fields(
                    ui,
                    "divider",
                    &json!([divider_field]),
                    config.parameters_mut("app-control"),
                    &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"],
                );
                if let Ok(rates) = rtcore::control_loops::rates(&config.0) {
                    w::readonly_unit(ui, "运行频率", format!("{:.2}", rates.get(loop_id)), "Hz");
                }
                });
                if definition["id"] == "torque"
                    && ["torqueKp", "torqueKi", "torqueKd"].iter().any(|key| {
                        config.parameters("app-control")[*key]
                            .as_f64()
                            .is_some_and(|value| value != 0.0)
                    })
                {
                    ui.label("旧 PID 参数不能换算为 Kt、Ks、Kv，请重新设置。");
                    if w::remove_button(ui, "清除旧 PID 参数").clicked() {
                        for key in ["torqueKp", "torqueKi", "torqueKd"] {
                            config.set_parameter("app-control", key, Value::Null);
                        }
                    }
                }
                if matches!(string(&definition["id"]), "speed" | "position" | "pd") {
                    let field = speed_feedback_field(config);
                    fields(
                        ui,
                        "feedback",
                        &json!([field]),
                        config.parameters_mut("app-control"),
                        &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"],
                    );
                    let source =
                        string(&config.parameters("app-control")["positionFeedback"]).to_owned();
                    if matches!(source.as_str(), "motor_reduction" | "output_encoder") {
                        let mut settings = rtcore::speed_feedback::settings(&config.0, &source);
                        let before = settings.clone();
                        ui.push_id(&source, |ui| {
                            fields(
                                ui,
                                "speed-estimation",
                                &catalog()["speedFeedbackFields"],
                                &mut settings,
                                &rtcore::speed_feedback::settings(
                                    &form::saved(ui)["configuration"],
                                    &source,
                                ),
                            );
                        });
                        if settings != before {
                            config.parameters_mut("app-control")["speedFeedback"][&source] =
                                settings;
                        }
                    }
                }
                let definitions =
                    rtcore::actuator::control_fields(&config.0, &definition["fields"]);
                fields(
                    ui,
                    "loop",
                    &definitions,
                    config.parameters_mut("app-control"),
                    &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"],
                );
            },
        );
        if remove {
            rtcore::control_loops::set_loop(&mut config.0, string(&definition["id"]), false);
            selected = items(&config.parameters("app-control")["controlLoops"]).to_vec();
        }
    }
    let modes = items(&config.parameters("app-state")["cia402Modes"]).to_vec();
    let definitions: Vec<_> = items(&c::module("app-control")["params"])
        .iter()
        .filter(|field| {
            items(&field["operationModes"])
                .iter()
                .any(|m| modes.contains(m))
        })
        .cloned()
        .collect();
    if !definitions.is_empty() {
        form::section(ui, "open-loop", "IF / VF", |ui| {
            fields(
                ui,
                "open-loop",
                &json!(definitions),
                config.parameters_mut("app-control"),
                &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"],
            );
        });
    }
    if modes.contains(&json!("hm"))
        && !selected
            .iter()
            .any(|id| matches!(string(id), "speed" | "position" | "pd"))
    {
        ui.separator();
        ui.label("回零反馈");
        let field = speed_feedback_field(config);
        fields(
            ui,
            "homing-feedback",
            &json!([field]),
            config.parameters_mut("app-control"),
            &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"],
        );
        let source = string(&config.parameters("app-control")["positionFeedback"]).to_owned();
        if matches!(source.as_str(), "motor_reduction" | "output_encoder") {
            let mut settings = rtcore::speed_feedback::settings(&config.0, &source);
            let previous = settings.clone();
            fields(
                ui,
                "homing-estimation",
                &catalog()["speedFeedbackFields"],
                &mut settings,
                &rtcore::speed_feedback::settings(&form::saved(ui)["configuration"], &source),
            );
            if settings != previous {
                config.parameters_mut("app-control")["speedFeedback"][source] = settings;
            }
        }
    }
    let add = w::add_menu(ui, rtcore::tr!("configuration.add_loop"), |ui| {
        for definition in items(&catalog()["motionLoops"]) {
            if !selected.contains(&definition["id"])
                && w::menu_choice(
                    ui,
                    label(&definition["title"]),
                    c::function_available(&config.0, "app-control", string(&definition["id"])),
                )
                .on_disabled_hover_text("当前固件尚未接入此控制环")
                .clicked()
            {
                rtcore::control_loops::set_loop(&mut config.0, string(&definition["id"]), true);
                selected = items(&config.parameters("app-control")["controlLoops"]).to_vec();
                ui.close();
            }
        }
    });
    form::mark_changed(
        ui,
        &add,
        &form::identities(&selected),
        &form::identities(items(
            &form::saved(ui)["configuration"]["instances"]["app-control"]["parameters"]["controlLoops"],
        )),
    );
    if selected != before {
        config.0["instances"]["app-control"]["enabled"] = json!(
            !selected.is_empty()
                || modes
                    .iter()
                    .any(|m| matches!(string(m), "pt" | "hm" | "if" | "vf"))
        );
        config.0["instances"]["app-control"]["runtimeEnabled"] = json!(
            !selected.is_empty()
                || modes
                    .iter()
                    .any(|m| matches!(string(m), "pt" | "hm" | "if" | "vf"))
        );
        config.set_parameter("app-control", "controlLoops", json!(selected));
        rtcore::control_loops::reconcile_modes(&mut config.0);
    }
}
