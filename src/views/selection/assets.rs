use crate::views::form::{choice, unique_id};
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
    let opts = json!(
        items(&config.0["catalog"][collection])
            .iter()
            .map(|a| json!({"value":a["id"],"label":a["name"]}))
            .collect::<Vec<_>>()
    );
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 64.0).max(100.0);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                choice(ui, kind, &mut config.0["catalog"][active], &opts);
            },
        );
        if ui.button(rtcore::tr!("configuration.add")).clicked() {
            let mut asset = c::localized(catalog()["equipment"][template].clone());
            let id = unique_id(items(&config.0["catalog"][collection]), kind);
            asset["id"] = json!(id);
            asset["name"] = json!(if kind == "actuator" {
                rtcore::tr!("selection.actuator")
            } else {
                rtcore::tr!("selection.driver")
            });
            config.0["catalog"][active] = asset["id"].clone();
            config.0["catalog"][collection]
                .as_array_mut()
                .unwrap()
                .push(asset);
        }
    });
    if kind == "driver" && config.0["catalog"][active] != before {
        let driver = config.selected("driver").clone();
        if !driver.is_null() {
            config.0["target"] =
                json!({"vendor":driver["vendor"],"mcu":driver["mcu"],"board":driver["board"]});
            for module in [
                "bsp-peripherals",
                "bsp-platform",
                "bsp-drivers",
                "bsp-safety",
            ] {
                if driver["hardware"][module].is_object() {
                    *config.parameters_mut(module) = driver["hardware"][module].clone();
                }
            }
            config.ensure_common_resources();
        }
    }
    ui.separator();
}
