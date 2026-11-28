use super::assets::asset_picker;
use crate::app::Workbench;
use crate::views::form::{self, fields, section, text_field};
use eframe::egui;
use rtcore::configuration::catalog;
use serde_json::json;

impl Workbench {
    pub fn actuator_view(&mut self, ui: &mut egui::Ui) {
        form::begin_form(ui);
        self.project.ensure_configuration();
        let config = self.project.configuration.as_mut().unwrap();
        asset_picker(ui, config, "actuator");
        let id = config.0["catalog"]["activeActuatorId"].clone();
        let Some(actuator) = config.0["catalog"]["actuators"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|a| a["id"] == id))
        else {
            ui.label(rtcore::tr!("configuration.select_actuator"));
            return;
        };
        fields(
            ui,
            "actuator-name",
            &json!([text_field("name", rtcore::tr!("configuration.name"))]),
            actuator,
        );
        section(
            ui,
            "motor",
            rtcore::tr!("configuration.motor_parameters"),
            |ui| {
                fields(
                    ui,
                    "motor-fields",
                    &catalog()["equipment"]["motor"],
                    &mut actuator["motor"],
                )
            },
        );
        section(
            ui,
            "reducer",
            rtcore::tr!("configuration.reducer_parameters"),
            |ui| {
                fields(
                    ui,
                    "reducer-fields",
                    &catalog()["equipment"]["reducer"],
                    &mut actuator["reducer"],
                )
            },
        );
    }
}
