mod chain;
mod current;
mod observer;

use crate::gui;
use crate::navigation::ConfigModule;
use crate::views::form::{self, module_fields};
use abd_core::configuration::Configuration;

pub(in crate::views) use chain::fixed_fields_with;

pub(in crate::views) fn module_view(
    ui: &mut gui::Ui,
    config: &mut Configuration,
    module: ConfigModule,
) {
    match module {
        ConfigModule::Current => current::view(ui, config),
        ConfigModule::Modulation => {
            form::card(ui, |ui| {
                module_fields(ui, config, "algo-modulation", &["method", "dutyMax"]);
            });
        }
        ConfigModule::Observer => observer::view(ui, config),
        ConfigModule::Filter => chain::editor(ui, config, "algo-filter"),
        ConfigModule::Compensator => chain::editor(ui, config, "algo-compensator"),
        _ => unreachable!("module_view only handles algorithm modules"),
    }
}
