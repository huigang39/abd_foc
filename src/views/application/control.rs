use crate::views::form::fields;
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::json;

pub(in crate::views) fn control(ui: &mut egui::Ui, config: &mut Configuration) {
    let mut selected = items(&config.parameters("app-control")["controlLoops"]).to_vec();
    let before = selected.clone();
    ui.menu_button(rtcore::tr!("configuration.add_loop"), |ui| {
        for definition in items(&catalog()["motionLoops"]) {
            if !selected.contains(&definition["id"])
                && ui
                    .add_enabled(
                        c::function_available(&config.0, "app-control", string(&definition["id"])),
                        egui::Button::new(label(&definition["title"])),
                    )
                    .on_disabled_hover_text("当前固件尚未接入此控制环")
                    .clicked()
            {
                selected.push(definition["id"].clone());
                ui.close();
            }
        }
    });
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
                if definition["id"] == "speed" {
                    let mut field = c::field("app-control", "positionFeedback").clone();
                    field["hidden"] = json!(false);
                    field["label"] = json!("速度反馈来源");
                    fields(
                        ui,
                        "feedback",
                        &json!([field]),
                        config.parameters_mut("app-control"),
                    );
                }
                fields(
                    ui,
                    "loop",
                    &definition["fields"],
                    config.parameters_mut("app-control"),
                );
            },
        );
        if remove {
            selected.retain(|v| v != &definition["id"]);
        }
    }
    if selected != before {
        config.0["instances"]["app-control"]["enabled"] = json!(!selected.is_empty());
        config.0["instances"]["app-control"]["runtimeEnabled"] = json!(!selected.is_empty());
        config.set_parameter("app-control", "controlLoops", json!(selected));
    }
}
