use super::{algorithms, application, form, hardware};
use crate::{
    app::Workbench,
    navigation::{ConfigModule, ConfigPage},
};
use eframe::egui;

impl Workbench {
    pub fn configuration_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let editable = !self.connected() && !self.busy();
        match self.page {
            ConfigPage::Overview => self.project_overview(ui, ctx),
            ConfigPage::Actuator => {
                ui.add_enabled_ui(editable, |ui| self.actuator_view(ui));
            }
            ConfigPage::Driver => {
                ui.add_enabled_ui(editable, |ui| self.driver_view(ui));
            }
            ConfigPage::Build => self.build_view(ui, ctx),
            ConfigPage::Parameters => self.parameters_view(ui),
            ConfigPage::Module(module) => {
                ui.add_enabled_ui(editable, |ui| self.module_view(ui, module));
            }
        }
    }

    fn module_view(&mut self, ui: &mut egui::Ui, module: ConfigModule) {
        form::begin_form(ui);
        self.project.ensure_configuration();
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
