use crate::gui;
use crate::views::form;
use crate::views::form::fields;
use abd_core::configuration::Configuration;
use serde_json::json;

pub(super) fn group(ui: &mut gui::Ui, config: &mut Configuration, group: &str, title: &str) {
    let saved_policy = form::saved(ui)["configuration"]
        .get("firmwarePolicy")
        .cloned()
        .unwrap_or_else(abd_core::firmware_policy::defaults);
    let mut values = config
        .0
        .get("firmwarePolicy")
        .cloned()
        .unwrap_or_else(abd_core::firmware_policy::defaults);
    let before = values.clone();
    let definitions = abd_core::firmware_policy::fields();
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
            fields(ui, group, &json!(selected), &mut values, &saved_policy);
        });
    if values != before {
        config.0["firmwarePolicy"] = values;
    }
}
