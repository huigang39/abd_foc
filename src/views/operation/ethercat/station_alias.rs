use crate::gui;
use crate::{app::Workbench, theme::CONTROL_HEIGHT, widgets as w};
use rtlink::ethercat::{Slave, session::Command};

impl Workbench {
    pub(super) fn ethercat_station_alias(&mut self, ui: &mut gui::Ui, slave: &Slave) {
        let idle = !self.busy();
        let state = &mut self.runtime.ethercat;
        let changed = state
            .alias_target
            .as_ref()
            .is_none_or(|s| !s.same_device(slave));
        if changed {
            state.alias_target = Some(slave.clone());
            state.alias_draft = slave.alias;
        }
        if changed || state.last_alias_revision != state.snapshot.alias_revision {
            state.last_alias_revision = state.snapshot.alias_revision;
            if let Some(alias) = state
                .snapshot
                .station_alias
                .filter(|a| a.position == slave.position)
            {
                state.alias_draft = alias.stored;
            }
        }
        let editable =
            idle && state.snapshot.connected && !state.snapshot.running && !state.snapshot.busy;
        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("从站别名");
            ui.add_enabled_ui(editable, |ui| {
                ui.add_sized(
                    [88.0, CONTROL_HEIGHT],
                    w::input(
                        gui::DragValue::new(&mut state.alias_draft)
                            .range(0..=u16::MAX)
                            .speed(1),
                    ),
                )
                .on_hover_text("0～65535；0 清除别名。");
                if w::secondary(ui, "读取").clicked() {
                    command = Some(Command::StationAlias {
                        expected: slave.clone(),
                        value: None,
                    });
                }
                if w::secondary(ui, "写入")
                    .on_hover_text("保存到从站，重启后生效。")
                    .clicked()
                {
                    command = Some(Command::StationAlias {
                        expected: slave.clone(),
                        value: Some(state.alias_draft),
                    });
                }
            })
            .response
            .on_disabled_hover_text("停止周期通信后配置别名。");
            ui.label(format!("当前 {}", slave.alias));
            if let Some(alias) = state
                .snapshot
                .station_alias
                .filter(|a| a.position == slave.position && a.active != a.stored)
            {
                ui.label("待重启").on_hover_text(format!(
                    "已保存 {}，当前生效 {}。",
                    alias.stored, alias.active
                ));
            }
        });
        if let Some(command) = command {
            self.ethercat_command(command);
        }
    }
}
