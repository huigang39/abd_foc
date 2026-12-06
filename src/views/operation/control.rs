use super::control_card;
use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use rtcore::*;

fn target_input(ui: &mut gui::Ui, value: &mut f64) -> bool {
    ui.native
        .number_input(value, -f64::MAX..=f64::MAX)
        .w_fill()
        .h(36)
        .decimals(3)
        .trim_zeros()
        .changed()
}

fn mode_selector(ui: &mut gui::Ui, mode: &mut ControlMode, modes: ControlModes) -> bool {
    let before = *mode;
    w::combo("runtime-control-mode")
        .selected_text(mode.label())
        .selected_description(mode.chinese_name())
        .show_ui(ui, |ui| {
            for choice in modes.modes() {
                let clicked = ui.native.stack().w_fill().h(32).children(|native| {
                    let response = native
                        .menu_item("")
                        .aria_label(choice.label())
                        .selected(*mode == choice)
                        .response();
                    native
                        .row()
                        .fill()
                        .px(10)
                        .gap(12)
                        .items_center()
                        .children(|native| {
                            native.text(choice.label());
                            native.spacer();
                            native.text(choice.chinese_name()).muted();
                        });
                    response.clicked()
                });
                if clicked {
                    *mode = choice;
                }
            }
        });
    *mode != before
}

impl Workbench {
    fn motion_auxiliary_inputs(&mut self, ui: &mut gui::Ui) {
        let mode = self.runtime.settings.mode;
        if !matches!(
            mode,
            ControlMode::Pp
                | ControlMode::Csp
                | ControlMode::Pd
                | ControlMode::Speed
                | ControlMode::Pv
        ) {
            self.runtime.feedforward = Default::default();
            return;
        }
        let mut units = self.scope.view.units;
        let mut velocity = |ui: &mut gui::Ui, value: &mut f64, label: &str| {
            ui.native.text(label).muted();
            ui.horizontal(|ui| {
                let mut displayed = units.speed.from_rpm(*value);
                if target_input(ui, &mut displayed) {
                    *value = units.speed.to_rpm(displayed);
                }
                super::telemetry::speed_unit(ui, "auxiliary-speed", &mut units.speed);
            });
        };
        if mode == ControlMode::Pd {
            velocity(ui, &mut self.runtime.feedforward.velocity_rpm, "速度指令");
        }
        w::Disclosure::new("前馈")
            .id_salt(("motion-feedforward", mode.code()))
            .default_open(false)
            .show(ui, |ui| {
                if matches!(mode, ControlMode::Pp | ControlMode::Csp) {
                    velocity(ui, &mut self.runtime.feedforward.velocity_rpm, "速度前馈");
                } else if mode != ControlMode::Pd {
                    self.runtime.feedforward.velocity_rpm = 0.0;
                }
                ui.native.text("力矩前馈").muted();
                ui.horizontal(|ui| {
                    target_input(ui, &mut self.runtime.feedforward.effort);
                    ui.native
                        .text(self.runtime.snapshot.control_modes.effort_unit())
                        .w(72)
                        .muted();
                });
                if self.runtime.snapshot.waveform.is_some()
                    && w::secondary(ui, "应用前馈").clicked()
                {
                    self.command(AppCommand::SetFeedforward(self.runtime.feedforward));
                }
            });
        self.set_display_units(units);
    }

    pub(super) fn control_panel(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let state = self.runtime.snapshot.state;
        let options: Vec<_> = self
            .runtime
            .snapshot
            .control_modes
            .modes()
            .map(|mode| (mode, mode.label()))
            .collect();
        if options.is_empty() {
            ui.label(RichText::new("设备未提供控制模式").color(muted(ctx)))
                .on_hover_text("固件需要上报支持的控制模式，更新固件后重新连接。");
            return;
        }
        if self.runtime.snapshot.sensorless_supported {
            let mut sensorless = self.runtime.snapshot.sensorless;
            ui.add_enabled_ui(
                !matches!(state, DeviceState::Enabled | DeviceState::Calibrating)
                    && !self.busy()
                    && !self.runtime.snapshot.mode_switching,
                |ui| {
                    if w::segmented_fill(ui, &mut sensorless, &[(false, "有感"), (true, "无感")])
                    {
                        self.command(AppCommand::SetSensorless(sensorless));
                    }
                },
            );
        }
        let speed = self.runtime.settings.mode.speed_target();
        control_card(ui, "", "", |ui| {
            ui.add_enabled_ui(
                !matches!(state, DeviceState::Calibrating | DeviceState::Fault)
                    && !self.busy()
                    && !self.runtime.snapshot.mode_switching,
                |ui| {
                    ui.label(RichText::new("控制模式").size(SMALL_SIZE).color(muted(ctx)));
                    let mut mode = self.runtime.settings.mode;
                    let changed = mode_selector(ui, &mut mode, self.runtime.snapshot.control_modes);
                    if changed {
                        self.command(AppCommand::SetMode(mode));
                    }
                },
            )
            .response
            .on_disabled_hover_text("请等待当前操作完成并清除故障。");
            ui.add_space(SPACE_SM);
            if !self.runtime.settings.mode.has_target() {
                self.runtime.waveform.selected = false;
                ui.label(if self.runtime.settings.mode == ControlMode::Hm {
                    "启用后将当前位置设为配置的回零偏置；电机不通电。再次回零请先失能。"
                } else {
                    "启用后接通三相下桥臂进行主动短接制动，失能后释放。"
                });
                return;
            }
            ui.add_enabled_ui(self.runtime.snapshot.waveform.is_none(), |ui| {
                if w::segmented_fill(
                    ui,
                    &mut self.runtime.waveform.selected,
                    &[(false, "手动"), (true, "波形")],
                ) && !self.runtime.waveform.selected
                {
                    self.runtime.target = self.runtime.snapshot.target;
                }
            });
            ui.add_space(SPACE_SM);
            if self.runtime.waveform.selected {
                self.motion_auxiliary_inputs(ui);
                self.waveform_panel(ui, ctx);
                return;
            }
            let mut units = self.scope.view.units;
            let (label, unit) = if speed {
                (rtcore::tr!("operation.target_speed"), units.speed.label())
            } else if self.runtime.settings.mode.position_target() {
                ("输出轴位置给定", units.position.label())
            } else {
                let unit = self.runtime.snapshot.control_modes.effort_unit();
                (
                    if unit == "A" {
                        "电流给定"
                    } else {
                        "力矩给定"
                    },
                    unit,
                )
            };
            ui.label(RichText::new(label).size(SMALL_SIZE).color(muted(ctx)));
            let can_send = matches!(
                state,
                DeviceState::Connected | DeviceState::Ready | DeviceState::Enabled
            ) && !self.busy()
                && !self.runtime.snapshot.mode_switching;
            let mut send = false;
            ui.horizontal(|ui| {
                if speed {
                    let mut value = units.speed.from_rpm(self.runtime.target);
                    if target_input(ui, &mut value) {
                        self.runtime.target = units.speed.to_rpm(value);
                    }
                    super::telemetry::speed_unit(ui, "target", &mut units.speed);
                } else if self.runtime.settings.mode.position_target() {
                    let mut value = units.position.from_radians(self.runtime.target);
                    if target_input(ui, &mut value) {
                        self.runtime.target = units.position.to_radians(value);
                    }
                    super::telemetry::position_unit(ui, "target", &mut units.position);
                } else {
                    target_input(ui, &mut self.runtime.target);
                    ui.native.text(unit).w(40).muted();
                }
                send = ui
                    .native
                    .button(rtcore::tr!("operation.send_command"))
                    .w(96)
                    .h(36)
                    .primary()
                    .disabled(!can_send)
                    .clicked();
            });
            self.set_display_units(units);
            self.motion_auxiliary_inputs(ui);
            if send {
                self.command(AppCommand::SetMotionTarget {
                    target: self.runtime.target,
                    feedforward: self.runtime.feedforward,
                });
            }
        });
        ui.footer(|ui| {
            let enable = ui
                .native
                .button(rtcore::tr!("operation.enable"))
                .w_fill()
                .h(36)
                .success()
                .disabled(
                    state != DeviceState::Ready
                        || !self
                            .runtime
                            .snapshot
                            .control_modes
                            .supports(self.runtime.settings.mode),
                )
                .tooltip("请先连接设备，完成校准或恢复备份。")
                .response();
            if enable.clicked() {
                self.command(AppCommand::Enable);
            }
            if ui
                .native
                .button(rtcore::tr!("operation.disable"))
                .w_fill()
                .h(36)
                .variant(rtui::ButtonVariant::Danger)
                .disabled(!self.connected())
                .clicked()
            {
                self.command(AppCommand::Disable);
            }
        });
    }
}
