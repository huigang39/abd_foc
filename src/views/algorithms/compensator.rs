use super::chain::editor;
use crate::gui;
use abd_core::configuration::Configuration;

pub(super) fn view(ui: &mut gui::Ui, config: &mut Configuration) {
    editor(ui, config, "alg-compensator");
}
