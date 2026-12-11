mod calibration;
mod communication;
mod control;
mod fault;
mod scheduler;

pub(super) use calibration::calibration;
pub(super) use communication::communication;
pub(super) use control::control;
pub(super) use fault::fault;
pub(super) use scheduler::scheduler;
pub(super) use state::state;

mod policy {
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
        form::section(ui, ("firmware_policy", group), title, |ui| {
            fields(ui, group, &json!(selected), &mut values, &saved_policy);
        });
        if values != before {
            config.0["firmwarePolicy"] = values;
        }
    }
}

mod state {
    use crate::gui;
    use crate::views::form::{self, module_fields};
    use abd_core::configuration::Configuration;

    pub(in crate::views) fn state(ui: &mut gui::Ui, config: &mut Configuration) {
        let before = config.parameters("app-state")["cia402Modes"].clone();
        form::card(ui, |ui| {
            module_fields(ui, config, "app-state", &[]);
        });
        if config.parameters("app-state")["cia402Modes"] != before
            && abd_core::configuration::items(&config.parameters("app-state")["cia402Modes"])
                .iter()
                .any(|m| {
                    matches!(
                        m.as_str(),
                        Some("pp" | "pv" | "pt" | "hm" | "csp" | "csv" | "pd")
                    )
                })
        {
            config.0["instances"]["app-control"]["enabled"] = serde_json::json!(true);
            config.0["instances"]["app-control"]["runtimeEnabled"] = serde_json::json!(true);
        }
    }
}
