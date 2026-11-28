use crate::views::form::module_fields;
use eframe::egui;
use rtcore::configuration::Configuration;

pub(super) fn view(ui: &mut egui::Ui, config: &mut Configuration) {
    module_fields(ui, config, "alg-modulation", &["method", "dutyMax"]);
}
