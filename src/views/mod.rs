mod algorithms;
mod application;
mod build;
mod configuration;
mod form;
mod hardware;
mod operation;
pub(in crate::views) mod selection;

#[cfg(test)]
mod tests {
    use eframe::egui;
    use rtcore::configuration::{self as c, Configuration};
    use serde_json::json;

    #[test]
    fn viewing_configuration_pages_does_not_rewrite_source_data() {
        let mut imported = Configuration::example();
        imported.0["memory"] = c::localized(c::mcu_definition("STM32H745IIK6")["memory"].clone());
        imported.0["memory"]["placements"]["hardware"]["sectorIds"] =
            json!(["sector-0", "sector-1"]);
        imported.set_parameter("bsp-drivers", "motorEncoderBitrate", json!(123456));
        imported.set_parameter("bsp-drivers", "customDrivers", json!([{"id":"custom","model":"Custom device","interface":"uart","resource":"","enabled":true,"bitrate":null}]));
        for mut config in [Configuration::empty(), Configuration::example(), imported] {
            let original = config.clone();
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.push_id("drivers", |ui| super::hardware::drivers(ui, &mut config));
                        for id in ["alg-observer", "alg-filter", "alg-compensator"] {
                            ui.push_id(id, |ui| super::algorithms::editor(ui, &mut config, id));
                        }
                        super::algorithms::fixed_fields(ui, &mut config, "angle_delay");
                        ui.push_id("motion", |ui| super::application::control(ui, &mut config));
                        ui.push_id("calibration", |ui| {
                            super::application::calibration(ui, &mut config)
                        });
                        ui.push_id("safety", |ui| super::application::fault(ui, &mut config));
                        ui.push_id("comms", |ui| {
                            super::application::communication(ui, &mut config)
                        });
                        ui.push_id("schedule", |ui| {
                            super::application::scheduler(ui, &mut config)
                        });
                    });
                });
                assert!(
                    config == original,
                    "Opening configuration views changed project data"
                );
            }
        }
    }
}
