use crate::{app::Workbench, gui, widgets as w};

impl Workbench {
    pub(crate) fn runtime_jlink_content(&mut self, ui: &mut gui::Ui) {
        w::card(ui, "J-Link", "", |ui| self.connection_settings(ui));
        if w::action(ui, rtui::IconName::Code, "变量监视", w::Tone::Secondary).clicked() {
            self.open_variables();
        }
    }
}
