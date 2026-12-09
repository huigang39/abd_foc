use crate::{app::Workbench, gui, widgets as w};

impl Workbench {
    pub(crate) fn runtime_jlink_content(&mut self, ui: &mut gui::Ui) {
        let mut open_variables = false;
        w::card_with_actions(ui, "J-Link 连接设置", "", |ui| {
            open_variables = w::action(ui, crate::toolkit::IconName::Code, "变量监视", w::Tone::Secondary).clicked();
        }, |ui| self.connection_settings(ui));
        if open_variables {
            self.open_variables();
        }
    }
}
