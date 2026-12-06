use super::chain::editor;
use crate::gui;
use rtcore::configuration::Configuration;

pub(super) fn view(ui: &mut gui::Ui, config: &mut Configuration) {
    editor(ui, config, "alg-compensator");
}
