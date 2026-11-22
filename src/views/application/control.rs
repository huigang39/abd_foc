use crate::views::form::fields;
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{Configuration, catalog, items, label, string};
use serde_json::json;

pub(in crate::views) fn control(ui: &mut egui::Ui, config: &mut Configuration) {
    let mut selected = items(&config.parameters("app-control")["controlLoops"]).to_vec();
    let before = selected.clone();
    ui.menu_button(rtcore::tr!("configuration.add_loop"), |ui| {
        for definition in items(&catalog()["motionLoops"]) {
            if !selected.contains(&definition["id"])
                && ui.button(label(&definition["title"])).clicked()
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
