use crate::views::form::{bool_field, fields, options, select_field, unique_id};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::json;

pub(in crate::views) fn fault(ui: &mut egui::Ui, config: &mut Configuration) {
    let faults = config.0["design"]["faults"].as_array_mut().unwrap();
    ui.menu_button(rtcore::tr!("configuration.add_fault"), |ui| {
        for preset in items(&catalog()["faults"])
            .iter()
            .filter(|p| !p["template"].is_null())
        {
            if faults
                .iter()
                .any(|f| f["detection"]["kind"] == preset["id"])
            {
                continue;
            }
            if ui.button(label(&preset["title"])).clicked() {
                let mut fault = c::localized(preset["template"].clone());
                fault["id"] = json!(unique_id(faults, string(&preset["id"])));
                let code = (0x4001u32..)
                    .find(|code| !faults.iter().any(|f| f["code"] == *code))
                    .unwrap();
                fault["code"] = json!(code);
                faults.push(fault);
                ui.close();
            }
        }
    });
    let mut remove = None;
    for fault in faults.iter_mut() {
        let preset = items(&catalog()["faults"])
            .iter()
            .find(|p| p["id"] == fault["detection"]["kind"]);
        let title = preset
            .map(|p| label(&p["title"]))
            .unwrap_or(string(&fault["name"]))
            .to_owned();
        let fault_id = string(&fault["id"]).to_owned();
        let mut remove_entry = false;
        w::removable_section(
            ui,
            fault_id.as_str(),
            &title,
            14.0,
            &mut remove_entry,
            |ui, remove_entry| {
                if remove_entry {
                    return;
                }
                if let Some(preset) = preset {
                    fields(ui, "detection", &preset["fields"], &mut fault["detection"]);
                }
                let mut actions = options(&[
                    ("brake", rtcore::tr!("configuration.brake")),
                    ("stop", rtcore::tr!("configuration.disable_pwm")),
                    ("none", rtcore::tr!("configuration.no_action")),
                ]);
                if !items(&actions)
                    .iter()
                    .any(|a| a["value"] == fault["action"])
                {
                    actions
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"value":fault["action"],"label":fault["action"]}));
                }
                let before = fault["latched"].clone();
                fields(
                    ui,
                    "action",
                    &json!([
                        select_field("action", rtcore::tr!("configuration.fault_action"), actions),
                        bool_field("latched", rtcore::tr!("configuration.latched"))
                    ]),
                    fault,
                );
                if before != fault["latched"] {
                    fault["recovery"] = json!(if fault["latched"] == true {
                        "command"
                    } else {
                        "automatic"
                    });
                }
            },
        );
        if remove_entry {
            remove = Some(fault["id"].clone());
        }
    }
    if let Some(id) = remove {
        faults.retain(|f| f["id"] != id);
    }
}
