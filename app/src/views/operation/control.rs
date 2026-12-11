use super::control_card;
use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::*;

fn nice_span(raw: f64) -> f64 {
    let v = raw.abs().max(0.1);
    let exp = 10.0_f64.powf(v.log10().floor());
    let norm = v / exp;
    let mult = if norm <= 1.0 {
        1.0
    } else if norm <= 1.5 {
        1.5
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 3.0 {
        3.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * exp
}

fn target_slider(ui: &mut gui::Ui, value: &mut f64, span: f64) -> bool {
    let span = nice_span(span.abs().max(value.abs() * 1.25));
    let decimals = (4.0 - span.log10().floor()).clamp(1.0, 4.0) as usize;
    ui.native
        .value_slider(value, -f64::MAX..=f64::MAX, -span..=span)
        .w_fill()
        .h(36)
        .decimals(decimals)
        .trim_zeros()
        .tooltip("左右拖动调节数值(按住 Shift 微调), 单击直接输入")
        .changed()
}

fn mode_selector(ui: &mut gui::Ui, mode: &mut ControlMode, modes: ControlModes) -> bool {
    let before = *mode;
    w::combo("runtime-control-mode")
        .selected_text(mode.label())
        .selected_description(mode.chinese_name())
        .show_ui(ui, |ui| {
            for choice in modes.modes() {
                let search_text = format!("{} {}", choice.label(), choice.chinese_name());
                if !ui.combo_accepts(&search_text) {
                    continue;
                }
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
    pub(crate) fn torque_closed_loop_supported(&self) -> bool {
        self.runtime.snapshot.parameters.available
            && self
                .runtime
                .snapshot
                .parameters
                .entries
                .iter()
                .any(|p| matches!(p.key.id, 0x6000 | 0x6001))
    }

    pub(crate) fn torque_closed_loop_enabled(&self) -> bool {
        let entries = &self.runtime.snapshot.parameters.entries;
        if let Some(entry) = entries.iter().find(|p| p.key.id == 0x6000) {
            return entry.value.number() != 0.0;
        }
        self.runtime.torque_loop_stash.is_none()
            && entries.iter().any(|p| {
                matches!(p.key.id, 0x6001..=0x6003) && p.value.number() != 0.0
            })
    }

    pub(crate) fn set_torque_closed_loop(&mut self, enabled: bool) {
        let snapshot = self.runtime.snapshot.parameters.clone();
        if !snapshot.available {
            return;
        }
        let output_enabled = self.runtime.snapshot.state == DeviceState::Enabled;
        self.runtime.parameter_editor.sync(&snapshot);
        let revision = self.runtime.parameter_editor.revision;
        if let Some(entry) = snapshot.entries.iter().find(|p| p.key.id == 0x6000) {
            let action = ParameterAction::Write {
                key: entry.key,
                value: ParameterValue::Bool(enabled),
                revision,
            };
            self.runtime.parameter_editor.submitted(&snapshot, &action);
            self.command(AppCommand::Parameters(action));
            return;
        }
        const IDS: [u32; 5] = [0x6001, 0x6002, 0x6003, 0x6701, 0x6a01];
        let writable = |p: &Parameter| !output_enabled || !p.disabled_only;
        let changes: Vec<_> = if !enabled {
            let saved: Vec<_> = snapshot
                .entries
                .iter()
                .filter(|p| IDS.contains(&p.key.id))
                .map(|p| (p.key, p.value))
                .collect();
            self.runtime.torque_loop_stash = Some(saved);
            snapshot
                .entries
                .iter()
                .filter(|p| IDS.contains(&p.key.id) && writable(p) && p.value.number() != 0.0)
                .map(|p| (p.key, ParameterValue::Float(0.0)))
                .collect()
        } else if let Some(saved) = self.runtime.torque_loop_stash.take() {
            saved
                .into_iter()
                .filter(|(key, _)| {
                    snapshot
                        .entries
                        .iter()
                        .find(|p| p.key == *key)
                        .is_some_and(writable)
                })
                .collect()
        } else {
            snapshot
                .entries
                .iter()
                .filter(|p| IDS.contains(&p.key.id) && writable(p))
                .map(|p| (p.key, p.default))
                .collect()
        };
        if !changes.is_empty() {
            let action = ParameterAction::Apply { changes, revision };
            self.runtime.parameter_editor.submitted(&snapshot, &action);
            self.command(AppCommand::Parameters(action));
        }
    }

    fn effort_slider_span(&self, unit: &str) -> f64 {
        if let Some(project) = self.configuration.project.configuration.as_ref().map(|c| &c.0) {
            let actuator = abd_core::actuator::selected(project);
            let motor = &actuator["motor"];
            let reducer = &actuator["reducer"];
            if unit == "A" {
                if let Some(rated) = motor["ratedCurrentA"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| {
                        motor["maxCurrentA"]
                            .as_f64()
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .map(|v| v * 0.5)
                    })
                {
                    return rated;
                }
            } else {
                if let Ok(points) = abd_core::actuator::torque_curve(actuator)
                    && let Some(max_nm) = points
                        .iter()
                        .map(|p| f64::from(p.torque_nm.abs()))
                        .reduce(f64::max)
                        .filter(|v| *v > 0.0)
                {
                    return max_nm;
                }
                if let Some(rated_nm) = reducer["ratedOutputTorqueNm"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| {
                        reducer["maxOutputTorqueNm"]
                            .as_f64()
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .map(|v| v * 0.5)
                    })
                {
                    return rated_nm;
                }
                if let Some(kt) = abd_core::actuator::output_torque_per_amp(actuator)
                    && let Some(rated_a) = motor["ratedCurrentA"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                {
                    return rated_a * kt;
                }
            }
        }
        if unit == "A" { 10.0 } else { 15.0 }
    }

    fn speed_slider_span(&self, speed_unit: abd_core::units::SpeedUnit) -> f64 {
        let base_rpm = self
            .configuration
            .project
            .configuration
            .as_ref()
            .map(|c| {
                let actuator = abd_core::actuator::selected(&c.0);
                let ratio = actuator["reducer"]["ratio"]
                    .as_f64()
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .unwrap_or(1.0);
                let motor_rpm = actuator["motor"]["ratedSpeedRpm"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| {
                        actuator["motor"]["maxSpeedRpm"]
                            .as_f64()
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .map(|v| v * 0.5)
                    });
                motor_rpm
                        .map(|r| r / ratio)
                        .unwrap_or(if ratio > 5.0 { 60.0 } else { 300.0 })
                        .clamp(5.0, 5000.0)
            })
            .unwrap_or(120.0);
        speed_unit.from_rpm(base_rpm).abs().max(0.5)
    }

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
        let speed_span = self.speed_slider_span(units.speed);
        let effort_unit = self.runtime.snapshot.control_modes.effort_unit();
        let effort_span = self.effort_slider_span(effort_unit);
        let mut velocity = |ui: &mut gui::Ui, value: &mut f64, label: &str| {
            ui.native.text(label).muted();
            ui.horizontal(|ui| {
                let mut displayed = units.speed.from_rpm(*value);
                if target_slider(ui, &mut displayed, speed_span) {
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
                    target_slider(ui, &mut self.runtime.feedforward.effort, effort_span);
                    ui.native
                        .text(effort_unit)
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
                .on_hover_text("固件需要上报支持的控制模式, 更新固件后重新连接");
            return;
        }
        if self.runtime.snapshot.sensorless_supported {
            let mut sensorless = self.runtime.snapshot.sensorless;
            ui.add_enabled_ui(
                state != DeviceState::Calibrating
                    && !self.busy()
                    && !self.runtime.snapshot.mode_switching
                    && !self.runtime.snapshot.parameters.writing,
                |ui| {
                    if w::segmented_fill(ui, &mut sensorless, &[(false, "有感"), (true, "无感")])
                    {
                        self.command(AppCommand::SetSensorless(sensorless));
                    }
                },
            );
        }
        let torque_loop_supported = self.torque_closed_loop_supported();
        let mut torque_closed_loop = self.torque_closed_loop_enabled();
        if torque_loop_supported {
            let can_toggle = !self.busy()
                && !self.runtime.snapshot.mode_switching
                && !self.runtime.snapshot.parameters.busy
                && self.runtime.parameter_editor.pending.is_none()
                && state != DeviceState::Calibrating;
            ui.add_enabled_ui(can_toggle, |ui| {
                if w::segmented_fill(
                    ui,
                    &mut torque_closed_loop,
                    &[(true, "力矩闭环"), (false, "力矩开环")],
                ) {
                    self.set_torque_closed_loop(torque_closed_loop);
                }
            })
            .response
            .on_disabled_hover_text("请等待当前校准或参数操作完成");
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
            .on_disabled_hover_text("请等待当前操作完成并清除故障");
            ui.add_space(SPACE_SM);
            if !self.runtime.settings.mode.has_target() {
                self.runtime.waveform.selected = false;
                if self.runtime.settings.mode == ControlMode::Hm {
                    ui.label("启用后将当前位置设为配置的回零偏置; 电机不通电. 再次回零请先失能");
                }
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
                (abd_core::tr!("operation.target_speed"), units.speed.label())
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
            let speed_span = self.speed_slider_span(units.speed);
            let pos_span = units.position.from_radians(std::f64::consts::TAU).abs().max(0.5);
            let effort_span = self.effort_slider_span(unit);
            let mut send = false;
            ui.horizontal(|ui| {
                if speed {
                    let mut value = units.speed.from_rpm(self.runtime.target);
                    if target_slider(ui, &mut value, speed_span) {
                        self.runtime.target = units.speed.to_rpm(value);
                    }
                    super::telemetry::speed_unit(ui, "target", &mut units.speed);
                } else if self.runtime.settings.mode.position_target() {
                    let mut value = units.position.from_radians(self.runtime.target);
                    if target_slider(ui, &mut value, pos_span) {
                        self.runtime.target = units.position.to_radians(value);
                    }
                    super::telemetry::position_unit(ui, "target", &mut units.position);
                } else {
                    target_slider(ui, &mut self.runtime.target, effort_span);
                    ui.native.text(unit).w(40).muted();
                }
                send = ui
                    .native
                    .button(abd_core::tr!("operation.send_command"))
                    .h(36)
                    .primary()
                    .disabled(!can_send)
                    .clicked();
            });
            if torque_loop_supported
                && !torque_closed_loop
                && self.runtime.settings.mode.effort_target()
                && let Some(project_json) =
                    self.configuration.project.configuration.as_ref().map(|c| &c.0)
                && let Some(iq) =
                    abd_core::actuator::project_current_at_torque(project_json, self.runtime.target)
            {
                ui.native
                    .text(format!("换算电流: {iq:.3} A"))
                    .text_size(12)
                    .muted();
            }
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
                .button(abd_core::tr!("operation.enable"))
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
                .tooltip("请先连接设备, 完成校准或恢复备份")
                .response();
            if enable.clicked() {
                self.command(AppCommand::Enable);
            }
            if ui
                .native
                .button(abd_core::tr!("operation.disable"))
                .w_fill()
                .h(36)
                .variant(crate::toolkit::ButtonVariant::Danger)
                .disabled(!self.connected())
                .clicked()
            {
                self.command(AppCommand::Disable);
            }
        });
    }
}
