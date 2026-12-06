use crate::gui;
use crate::views::form::module_fields;
use rtcore::configuration::Configuration;

pub(in crate::views) fn state(ui: &mut gui::Ui, config: &mut Configuration) {
    let before = config.parameters("app-state")["cia402Modes"].clone();
    module_fields(ui, config, "app-state", &[]);
    if config.parameters("app-state")["cia402Modes"] != before
        && rtcore::configuration::items(&config.parameters("app-state")["cia402Modes"])
            .iter()
            .any(|m| {
                matches!(
                    m.as_str(),
                    Some("pp" | "pv" | "pt" | "hm" | "csp" | "csv" | "pd" | "if" | "vf")
                )
            })
    {
        config.0["instances"]["app-control"]["enabled"] = serde_json::json!(true);
        config.0["instances"]["app-control"]["runtimeEnabled"] = serde_json::json!(true);
    }
}
