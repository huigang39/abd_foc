use crate::views::form::{fields, module_fields};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::json;

pub(in crate::views) fn calibration(ui: &mut egui::Ui, config: &mut Configuration) {
    let mut selected = items(&config.parameters("app-calibration")["procedures"]).to_vec();
    let before = selected.clone();
    let mut enabled = items(&config.parameters("app-calibration")["enabledProcedures"]).to_vec();
    ui.menu_button(rtcore::tr!("configuration.add_calibration"), |ui| {
        for item in items(&catalog()["calibration"]) {
            if !items(&item["procedures"])
                .iter()
                .any(|p| selected.contains(p))
                && ui
                    .add_enabled(
                        c::function_available(&config.0, "app-calibration", string(&item["id"])),
                        egui::Button::new(label(&item["title"])),
                    )
                    .on_disabled_hover_text("当前固件尚未接入此校准流程")
                    .clicked()
            {
                let procedure = item["procedures"][0].clone();
                selected.push(procedure.clone());
                enabled.push(procedure);
                ui.close();
            }
        }
    });
    let mut choices = vec![json!({"value":"forced","label":rtcore::tr!("configuration.forced")})];
    for child in items(&config.parameters("alg-observer")["children"])
        .iter()
        .filter(|child| {
            child["compiled"] == true
                && child["enabled"] == true
                && matches!(string(&child["type"]), "smo" | "flux")
        })
    {
        let kind = string(&child["type"]);
        choices.push(json!({"value":format!("observer:{}:{kind}.angle",string(&child["id"])),"label":label(&c::child_definition("alg-observer",kind)["title"])}));
    }
    for item in items(&catalog()["calibration"]).iter().filter(|item| {
        items(&item["procedures"])
            .iter()
            .any(|p| before.contains(p))
    }) {
        let mut remove = false;
        w::removable_section(
            ui,
            string(&item["id"]),
            label(&item["title"]),
            14.0,
            &mut remove,
            |ui, remove| {
                if remove {
                    return;
                }
                if let Some(drive) = items(&catalog()["calibrationDrives"])
                    .iter()
                    .find(|d| items(&item["procedures"]).contains(&d["id"]))
                {
                    let source = string(&drive["sourceKey"]);
                    let current = string(&drive["currentKey"]);
                    let mut field = c::field("app-calibration", source).clone();
                    field["hidden"] = json!(false);
                    field["type"] = json!("select");
                    field["options"] = json!(choices);
                    fields(
                        ui,
                        "source",
                        &json!([field]),
                        config.parameters_mut("app-calibration"),
                    );
                    if config.parameters("app-calibration")[source] == "forced" {
                        module_fields(ui, config, "app-calibration", &[current]);
                    }
                }
            },
        );
        if remove {
            selected.retain(|p| !items(&item["procedures"]).contains(p));
            enabled.retain(|p| !items(&item["procedures"]).contains(p));
        }
    }
    if selected != before {
        config.0["instances"]["app-calibration"]["enabled"] = json!(!selected.is_empty());
        config.0["instances"]["app-calibration"]["runtimeEnabled"] = json!(!selected.is_empty());
        config.set_parameter("app-calibration", "procedures", json!(selected));
        config.set_parameter("app-calibration", "enabledProcedures", json!(enabled));
    }
}
