use crate::views::form::module_fields;
use eframe::egui;
use rtcore::configuration::Configuration;

pub(in crate::views) fn state(ui: &mut egui::Ui, config: &mut Configuration) {
    module_fields(ui, config, "app-state", &[]);
}
