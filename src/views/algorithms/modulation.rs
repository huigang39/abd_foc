use crate::gui;
use crate::views::form::module_fields;
use abd_core::configuration::Configuration;

pub(super) fn view(ui: &mut gui::Ui, config: &mut Configuration) {
    module_fields(ui, config, "alg-modulation", &["method", "dutyMax"]);
}
