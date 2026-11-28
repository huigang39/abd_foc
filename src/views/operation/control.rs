use super::control_card;
use crate::{
    app::Workbench,
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui::{self, RichText};
use rtcore::*;

impl Workbench {
    pub(super) fn control_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let state = self.snapshot.state;
        let options: Vec<_> = self
            .snapshot
            .control_modes
            .modes()
            .map(|mode| {
                (
                    mode,
                    match mode {
                        ControlMode::Speed => rtcore::tr!("operation.speed_mode_short"),
                        ControlMode::Current => rtcore::tr!("operation.current_mode_short"),
                    },
                )
            })
            .collect();
        if options.is_empty() {
            ui.label(RichText::new("设备未提供控制模式").color(muted(ctx)))
                .on_hover_text("固件需要上报支持的控制模式，更新固件后重新连接。");
            return;
        }
        let speed = self.runtime_settings.mode == ControlMode::Speed;
        control_card(ui, "", "", |ui| {
            ui.add_enabled_ui(
                !matches!(
                    state,
                    DeviceState::Enabled | DeviceState::Calibrating | DeviceState::Fault
                ) && !self.busy(),
                |ui| {
                    ui.label(RichText::new("控制模式").size(SMALL_SIZE).color(muted(ctx)));
                    let mut mode = self.runtime_settings.mode;
                    let changed =
                        w::adaptive_segmented(ui, "runtime-control-mode", &mut mode, &options);
                    if changed {
                        self.command(AppCommand::SetMode(mode));
                        self.target = 0.0;
                    }
                },
            )
            .response
            .on_disabled_hover_text("先失能并结束校准，再切换 CSV / CST。");
            ui.add_space(SPACE_SM);
            let mut units = self.scope_view.units;
            let (label, unit, step) = if speed {
                (
                    rtcore::tr!("operation.target_speed"),
                    units.speed.label(),
                    0.01,
                )
            } else {
                (rtcore::tr!("operation.target_current_q"), "A", 0.01)
            };
            ui.label(RichText::new(label).size(SMALL_SIZE).color(muted(ctx)));
            if speed {
                let mut value = units.speed.from_rpm(self.target);
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 80.0).max(50.0);
                    ui.allocate_ui(egui::vec2(width, CONTROL_HEIGHT), |ui| {
                        if w::value(ui, &mut value, step, "").changed() {
                            self.target = units.speed.to_rpm(value);
                        }
                    });
                    super::telemetry::speed_unit(ui, "target", &mut units.speed);
                });
            } else {
                w::value(ui, &mut self.target, step, unit);
            }
            self.set_display_units(units);
            ui.add_space(SPACE_XS);
            let can_send = matches!(
                state,
                DeviceState::Connected | DeviceState::Ready | DeviceState::Enabled
            );
            ui.add_enabled_ui(can_send, |ui| {
                if w::block(ui, rtcore::tr!("operation.send_command"), Tone::Secondary).clicked() {
                    self.command(AppCommand::SetTarget(self.target));
                }
            });
        });
        ui.add_space(SPACE_LG);
        ui.columns(2, |columns| {
            columns[0]
                .add_enabled_ui(
                    state == DeviceState::Ready
                        && self
                            .snapshot
                            .control_modes
                            .supports(self.runtime_settings.mode),
                    |ui| {
                        if w::block(ui, rtcore::tr!("operation.enable"), Tone::Primary).clicked() {
                            self.command(AppCommand::Enable);
                        }
                    },
                )
                .response
                .on_disabled_hover_text("请先连接设备，完成校准或恢复备份。");
            columns[1].add_enabled_ui(self.connected(), |ui| {
                if w::block(ui, rtcore::tr!("operation.disable"), Tone::Danger).clicked() {
                    self.command(AppCommand::Disable);
                }
            });
        });
        if state == DeviceState::Fault {
            ui.add_space(6.0);
            if w::block(ui, rtcore::tr!("operation.reset_fault"), Tone::Secondary).clicked() {
                self.command(AppCommand::ResetFault);
            }
        }
    }
}
