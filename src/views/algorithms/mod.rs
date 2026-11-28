mod chain;
mod compensator;
mod current;
mod filter;
mod modulation;
mod observer;

use crate::navigation::ConfigModule;
use eframe::egui;
use rtcore::configuration::Configuration;

#[cfg(test)]
pub(in crate::views) use chain::editor;
#[cfg(test)]
pub(in crate::views) use chain::fixed_fields;
pub(in crate::views) use chain::fixed_fields_with;

pub(in crate::views) fn module_view(
    ui: &mut egui::Ui,
    config: &mut Configuration,
    module: ConfigModule,
) {
    match module {
        ConfigModule::Current => current::view(ui, config),
        ConfigModule::Modulation => modulation::view(ui, config),
        ConfigModule::Observer => observer::view(ui, config),
        ConfigModule::Filter => filter::view(ui, config),
        ConfigModule::Compensator => compensator::view(ui, config),
        _ => unreachable!("module_view only handles algorithm modules"),
    }
}
