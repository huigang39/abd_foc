use super::{algorithms, application, form, hardware};
use crate::{app::Workbench, navigation::ConfigModule};
use eframe::egui;

impl Workbench {
    pub fn configuration_view(&mut self, ui: &mut egui::Ui) {
        form::begin_form(ui);
        self.project.ensure_configuration();
        let module = self.module;
        let config = self.project.configuration.as_mut().unwrap();
        ui.push_id(module, |ui| match module {
            ConfigModule::Drivers => hardware::drivers(ui, config),
            ConfigModule::Current
            | ConfigModule::Modulation
            | ConfigModule::Observer
            | ConfigModule::Filter
            | ConfigModule::Compensator => algorithms::module_view(ui, config, module),
            ConfigModule::Scheduler => application::scheduler(ui, config),
            ConfigModule::State => application::state(ui, config),
            ConfigModule::Control => application::control(ui, config),
            ConfigModule::Communication => application::communication(ui, config),
            ConfigModule::Calibration => application::calibration(ui, config),
            ConfigModule::Fault => application::fault(ui, config),
        });
    }
}
