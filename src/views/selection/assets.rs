use crate::views::form::{choice, unique_id};
use crate::{theme::*, widgets as w};
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items};
use serde_json::json;

pub(in crate::views) fn asset_picker(ui: &mut egui::Ui, config: &mut Configuration, kind: &str) {
    let (collection, active, template) = if kind == "actuator" {
        ("actuators", "activeActuatorId", "actuatorTemplate")
    } else {
        ("drivers", "activeDriverId", "driverTemplate")
    };
    let before = config.0["catalog"][active].clone();
    let mut selected = before.clone();
    let opts = json!(
        items(&config.0["catalog"][collection])
            .iter()
            .map(|a| json!({"value":a["id"],"label":a["name"]}))
            .collect::<Vec<_>>()
    );
    let mut add_blank = false;
    let mut preset_id = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 76.0).clamp(100.0, 360.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                choice(ui, kind, &mut selected, &opts);
            },
        );
        if kind == "driver" {
            w::menu(
                ui,
                rtcore::tr!("configuration.add"),
                w::Tone::Secondary,
                |ui| {
                    add_blank = w::menu_item(ui, "空白驱动板", true);
                    let presets = items(&catalog()["boardPresets"]);
                    if !presets.is_empty() {
                        ui.separator();
                    }
                    for preset in presets {
                        if w::menu_item(ui, c::label(&preset["name"]), true) {
                            preset_id = Some(c::string(&preset["id"]).to_owned());
                        }
                    }
                },
            );
        } else {
            add_blank = w::secondary(ui, rtcore::tr!("configuration.add")).clicked();
        }
    });
    if add_blank {
        let mut asset = c::localized(catalog()["equipment"][template].clone());
        let id = unique_id(items(&config.0["catalog"][collection]), kind);
        asset["id"] = json!(id);
        asset["name"] = json!(if kind == "actuator" {
            rtcore::tr!("selection.actuator")
        } else {
            rtcore::tr!("selection.driver")
        });
        selected = asset["id"].clone();
        config.0["catalog"][collection]
            .as_array_mut()
            .unwrap()
            .push(asset);
    }
    if selected != before {
        if kind == "driver" {
            let _ = config.select_driver(c::string(&selected));
        } else {
            config.0["catalog"][active] = selected;
        }
    }
    if let Some(id) = preset_id {
        let _ = config.add_board_preset(&id);
    }
    ui.add_space(SPACE_MD);
}
