use crate::views::form::fields;
use eframe::egui;
use rtcore::configuration::Configuration;
use serde_json::json;

pub(super) fn group(ui: &mut egui::Ui, config: &mut Configuration, group: &str, title: &str) {
    let mut values = config
        .0
        .get("firmwarePolicy")
        .cloned()
        .unwrap_or_else(rtcore::firmware_policy::defaults);
    let before = values.clone();
    let definitions = rtcore::firmware_policy::fields();
    let selected: Vec<_> = definitions
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["group"] == group)
        .cloned()
        .collect();
    crate::widgets::Disclosure::new(title)
        .id_salt(("firmware_policy", group))
        .show(ui, |ui| {
            fields(ui, group, &json!(selected), &mut values);
        });
    if values != before {
        config.0["firmwarePolicy"] = values;
    }
}
