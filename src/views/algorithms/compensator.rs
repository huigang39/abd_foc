use super::chain::editor;
use eframe::egui;
use rtcore::configuration::Configuration;

pub(super) fn view(ui: &mut egui::Ui, config: &mut Configuration) {
    editor(ui, config, "alg-compensator");
}
