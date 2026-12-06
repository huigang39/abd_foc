use super::{algorithms, application, board, form};
use crate::gui;
use crate::{
    app::Workbench,
    navigation::{ConfigModule, ConfigPage},
};

impl Workbench {
    pub fn configuration_view(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        form::with_saved(ui, self.configuration.saved_values.clone(), |ui| {
            self.configuration_contents(ui, ctx);
        });
    }

    fn configuration_contents(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let editable = !self.connected() && !self.busy();
        match self.page {
            ConfigPage::Overview => self.project_overview(ui, ctx),
            ConfigPage::Actuator => {
                ui.add_enabled_ui(editable, |ui| self.actuator_view(ui));
            }
            ConfigPage::Board => {
                ui.add_enabled_ui(editable, |ui| self.board_view(ui));
            }
            ConfigPage::Build => self.build_view(ui, ctx),
            ConfigPage::Parameters => self.parameters_view(ui),
            ConfigPage::Module(module) => {
                ui.add_enabled_ui(editable, |ui| self.module_view(ui, module));
            }
        }
    }

    fn module_view(&mut self, ui: &mut gui::Ui, module: ConfigModule) {
        form::begin_form(ui);
        self.configuration.project.ensure_configuration();
        let config = self.configuration.project.configuration.as_mut().unwrap();
        ui.push_id(module, |ui| match module {
            ConfigModule::Drivers => board::drivers(ui, config),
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
