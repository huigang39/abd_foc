mod control;
mod custom_controls;
mod ethercat;
mod fault_details;
pub(crate) mod gravity;
mod logs;
pub(crate) mod scope;
mod telemetry;
mod tools;
mod variables;
mod waveform;
mod sound;

use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::*;
use abd_core::TransportKind;

fn empty_state(ui: &mut gui::Ui, text: &str) {
    ui.container(
        crate::toolkit::Style::column().fill().items_center().justify_center(),
        false,
        |ui| {
            ui.label(
                RichText::new(text)
                    .strong()
                    .size(30.0)
                    .color(muted(ui.ctx())),
            );
        },
    );
}



fn control_card<R>(
    ui: &mut gui::Ui,
    title: &str,
    help: &str,
    body: impl FnOnce(&mut gui::Ui) -> R,
) -> R {
    gui::Frame::new()
        .fill(surface(ui.ctx()))
        .inner_margin(gui::Margin::ZERO)
        .show(ui, |ui| {
            if !title.is_empty() {
                let heading = ui.label(RichText::new(title).font(heading_font(SECTION_SIZE)));
                if !help.is_empty() {
                    heading.on_hover_text(help);
                }
                ui.add_space(SPACE_SM);
            }
            body(ui)
        })
        .inner
}

impl Workbench {
    pub(crate) fn runtime_control_pane_actions(&mut self, ui: &mut gui::Ui) {
        if !self.native_sampling() && self.gui_bridge_has_session() {
            self.gui_bridge_pane_actions(ui);
        }
    }

    pub(crate) fn runtime_control_header(&mut self, ui: &mut gui::Ui) {
        if !self.native_sampling() && self.gui_bridge_has_session() {
            return;
        }
        let ctx = ui.ctx().clone();
        if self.connected() {
            ui.horizontal(|ui| {
                ui.container(crate::toolkit::Style::row().w_fill().min_w(0).overflow_hidden(), false, |ui| {
                    self.runtime_connection_status(ui, &ctx);
                });
                self.fault_details_button(ui);
                self.restart_device_button(ui);
            });
        }
        if self.native_sampling() {
            self.operation_tabs(ui);
        }
    }

    pub(crate) fn runtime_control_content(&mut self, ui: &mut gui::Ui) {
        if !self.native_sampling() && self.gui_bridge_has_session() {
            self.gui_bridge_control_panel(ui);
            return;
        }
        let capability = self.runtime.transport.capability();
        if !capability.available {
            w::note(ui, capability.reason, warn(ui.ctx()));
        }
        if self.runtime.snapshot.state != DeviceState::Calibrating
            && let Some(fault) = self.runtime.snapshot.fault.clone()
        {
            let theme = ui.native.theme();
            let (summary, detail) = abd_core::diagnostics::split(&fault);
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(12)
                    .gap(6)
                    .bg(theme.danger.alpha(0.03))
                    .border(1., theme.danger.alpha(0.2))
                    .rounded(8),
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.native
                            .icon(crate::toolkit::IconName::Shield)
                            .text_color(theme.danger);
                        ui.native
                            .text("当前故障")
                            .text_color(theme.danger)
                            .font_semibold();
                        ui.native.spacer();
                        self.clear_fault_button(ui);
                    });
                    for line in summary
                        .split([';', '\u{ff1b}'])
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                    {
                        ui.native.text(line).w_fill().text_size(13).selectable();
                    }
                    if let Some(detail) = detail {
                        w::Disclosure::new("查看原因").show(ui, |ui| {
                            ui.native.text(detail).w_fill().selectable();
                        });
                    }
                },
            );
        }
        if !self.sampling() {
            empty_state(ui, "未连接");
            return;
        }
        self.operation_panel(ui);
        if self.operation_tab == crate::navigation::OperationTab::Telemetry { self.live_control_parameters(ui); }
    }

    fn clear_fault_button(&mut self, ui: &mut gui::Ui) {
        if self.runtime.snapshot.state == DeviceState::Fault
            && ui
                .native
                .button(abd_core::tr!("operation.reset_fault"))
                .small()
                .disabled(!self.connected() || self.busy())
                .clicked()
        {
            self.command(AppCommand::ResetFault);
        }
    }

    pub(crate) fn runtime_readouts_content(&mut self, ui: &mut gui::Ui) {
        let ecat_connected = self.runtime.transport == TransportKind::Ethercat
            && self.runtime.ethercat.snapshot.connected;
        if !ecat_connected && !self.sampling() && self.visible_samples().is_empty() {
            empty_state(ui, "无数据");
            return;
        }
        if ecat_connected {
            self.ethercat_pdo_cycle_bar(ui);
        }
        if ecat_connected || self.native_sampling() || !self.gui_bridge_has_session() {
            self.readout_tabs(ui);
        }
        let show_commands = self.scope.view.readout_commands;
        ui.scroll("readouts", None, |ui| {
            let has_decoded = self.sampling() || !self.visible_samples().is_empty();
            if has_decoded {
                self.readouts(ui);
            }
            if ecat_connected {
                if has_decoded {
                    ui.add_space(SPACE_SM);
                }
                self.ethercat_raw_pdo_section(ui, show_commands, !has_decoded);
            }
        });
    }

    pub(crate) fn runtime_sdo_content(&mut self, ui: &mut gui::Ui) {
        if self.runtime.snapshot.parameters.available {
            self.parameters_view(ui);
            return;
        }
        if self.runtime.transport == TransportKind::Ethercat {
            if !self.runtime.ethercat.snapshot.connected {
                empty_state(ui, "未连接");
                return;
            }
            ui.scroll("ethercat-sdo-pane", None, |ui| {
                self.ethercat_sdo(ui);
            });
            return;
        }
        if !self.connected() {
            self.runtime.parameter_editor = Default::default();
            empty_state(ui, "未连接");
            return;
        }
        self.parameters_view(ui);
    }

    pub(crate) fn runtime_scope_content(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        self.scope_panel(ui, &ctx);
    }

    pub(crate) fn runtime_statistics_header(&self, ui: &mut gui::Ui) {
        scope::plots::statistics_channel_summary(ui, self.scope.signals.items(), &self.scope.view);
    }

    pub(crate) fn runtime_statistics_content(&mut self, ui: &mut gui::Ui) {
        self.scope_statistics_panel(ui);
    }

    pub(crate) fn runtime_ethercat_content(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        self.ethercat_controls(ui, &ctx);
    }

    pub(crate) fn runtime_log_content(&mut self, ui: &mut gui::Ui) {
        self.log_panel(ui);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuntimeBarTone {
    Disabled,
    Enabled,
    Warning,
    Fault,
}

pub(crate) struct RuntimeBarStatus {
    pub label: &'static str,
    pub tone: Option<RuntimeBarTone>,
    pub detail: String,
    pub summary: String,
}

impl Workbench {
    pub(crate) fn runtime_bar_status(&self) -> RuntimeBarStatus {
        let summary = self.connection_summary();
        if self.runtime.transport == TransportKind::Ethercat
            && self.runtime.ethercat.snapshot.connected
        {
            let snapshot = &self.runtime.ethercat.snapshot;
            let word = snapshot
                .tx
                .entries
                .iter()
                .find(|e| e.index == 0x6041 && e.subindex == 0)
                .and_then(|e| e.read(&snapshot.inputs).ok())
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
            let cia_state = word & 0x6f;
            let valid = snapshot
                .tx
                .entries
                .iter()
                .find(|e| e.index == 0x2200 && e.subindex == 0)
                .and_then(|e| e.read(&snapshot.inputs).ok())
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0);
            let calibrating =
                snapshot.profile == abd_core::ethercat::profile::Kind::AbdFoc && (valid & 16 != 0);
            let fault = snapshot.running && matches!(cia_state, 8 | 15);
            let warning = snapshot.running && (word & 0x0080 != 0);
            let enabled = snapshot.running && cia_state == 0x27;
            let (label, tone) = if calibrating {
                ("校准", Some(RuntimeBarTone::Enabled))
            } else if fault {
                ("故障", Some(RuntimeBarTone::Fault))
            } else if warning {
                ("警告", Some(RuntimeBarTone::Warning))
            } else if enabled {
                ("使能", Some(RuntimeBarTone::Enabled))
            } else {
                ("失能", Some(RuntimeBarTone::Disabled))
            };
            return RuntimeBarStatus {
                label,
                tone,
                detail: String::new(),
                summary,
            };
        }

        let state = self.runtime.snapshot.state;
        let snapshot = &self.runtime.snapshot;
        if state == DeviceState::Disconnected {
            if !self.native_sampling() && self.gui_bridge_has_session() {
                let b_summary = if self.runtime.gui_bridge.source.is_empty() {
                    "rtlink".into()
                } else {
                    self.runtime.gui_bridge.source.clone()
                };
                if let Some(fault) = &self.runtime.gui_bridge.fault {
                    return RuntimeBarStatus {
                        label: "故障",
                        tone: Some(RuntimeBarTone::Fault),
                        detail: fault.clone(),
                        summary: b_summary,
                    };
                }
                if let Some(warning) = &self.runtime.gui_bridge.warning {
                    return RuntimeBarStatus {
                        label: "警告",
                        tone: Some(RuntimeBarTone::Warning),
                        detail: warning.clone(),
                        summary: b_summary,
                    };
                }
                if self.runtime.gui_bridge.online {
                    return RuntimeBarStatus {
                        label: "在线",
                        tone: Some(RuntimeBarTone::Enabled),
                        detail: String::new(),
                        summary: b_summary,
                    };
                }
                return RuntimeBarStatus {
                    label: "离线",
                    tone: None,
                    detail: String::new(),
                    summary: b_summary,
                };
            }
            return RuntimeBarStatus {
                label: "未连接",
                tone: None,
                detail: String::new(),
                summary,
            };
        }

        if state == DeviceState::Calibrating {
            return RuntimeBarStatus {
                label: "校准",
                tone: Some(RuntimeBarTone::Enabled),
                detail: String::new(),
                summary,
            };
        }

        let diag_fresh = !snapshot.driver_diagnostics.stale();
        let fault_mask = if diag_fresh {
            snapshot.driver_diagnostics.faults
        } else {
            0
        };
        let warning_mask = if diag_fresh {
            snapshot.driver_diagnostics.warnings
        } else {
            0
        };
        if state == DeviceState::Fault || snapshot.fault.is_some() || fault_mask != 0 {
            let detail = snapshot
                .fault
                .as_deref()
                .map(|msg| abd_core::diagnostics::split(msg).0.to_owned())
                .unwrap_or_else(|| {
                    abd_core::firmware_policy::FAULTS
                        .iter()
                        .filter(|(bit, _, _)| fault_mask & bit != 0)
                        .map(|(_, _, title)| *title)
                        .collect::<Vec<_>>()
                        .join(", ")
                });
            return RuntimeBarStatus {
                label: "故障",
                tone: Some(RuntimeBarTone::Fault),
                detail,
                summary,
            };
        }

        if snapshot.telemetry.temperature_warnings != 0 || warning_mask != 0 {
            let mut items: Vec<&str> = abd_core::firmware_policy::FAULTS
                .iter()
                .filter(|(bit, _, _)| warning_mask & bit != 0)
                .map(|(_, _, title)| *title)
                .collect();
            if items.is_empty() && snapshot.telemetry.temperature_warnings != 0 {
                items.push("温度预警");
            }
            return RuntimeBarStatus {
                label: "警告",
                tone: Some(RuntimeBarTone::Warning),
                detail: items.join(", "),
                summary,
            };
        }

        if state == DeviceState::Enabled {
            return RuntimeBarStatus {
                label: "使能",
                tone: Some(RuntimeBarTone::Enabled),
                detail: String::new(),
                summary,
            };
        }

        RuntimeBarStatus {
            label: "失能",
            tone: Some(RuntimeBarTone::Disabled),
            detail: String::new(),
            summary,
        }
    }

    pub(crate) fn runtime_connection_status(&self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let status = self.runtime_bar_status();
        let color = match status.tone {
            None => muted(ctx),
            Some(RuntimeBarTone::Disabled) => accent(ctx),
            Some(RuntimeBarTone::Enabled) => success(ctx),
            Some(RuntimeBarTone::Warning) => warn(ctx),
            Some(RuntimeBarTone::Fault) => error(ctx),
        };
        ui.horizontal(|ui| {
            w::dot(ui, color);
            ui.label(RichText::new(status.label).size(SMALL_SIZE).color(color))
                .on_hover_text(status.summary);
        });
    }

    pub(crate) fn runtime_connection_toolbar(&mut self, ui: &mut gui::Ui) {
        self.connection_actions(ui, false);
    }

    pub(crate) fn runtime_connection_menu(&mut self, ui: &mut gui::Ui) {
        self.connection_actions(ui, true);
    }

    fn connection_actions(&mut self, ui: &mut gui::Ui, menu: bool) {
        let action =
            |ui: &mut gui::Ui, icon: crate::toolkit::IconName, label: &str, tone: w::Tone, enabled: bool| {
                if menu {
                    let response = ui
                        .native
                        .menu_item(label)
                        .icon(icon)
                        .disabled(!enabled)
                        .response();
                    gui::Response::new(response, ui.ctx())
                } else {
                    ui.add_enabled_ui(enabled, |ui| w::action(ui, icon, label, tone))
                        .inner
                }
            };
        let capability = self.runtime.transport.capability();
        if self.scope.view.fullscreen && self.connected() && w::secondary(ui, "失能").clicked() {
            self.command(AppCommand::Disable);
        }
        if self.connected() {
            if action(
                ui,
                crate::toolkit::IconName::Unlink,
                abd_core::tr!("operation.disconnect_joint"),
                w::Tone::Danger,
                true,
            )
            .clicked()
            {
                self.command(AppCommand::Disconnect);
            }
        } else {
            let response = action(
                ui,
                crate::toolkit::IconName::Link,
                abd_core::tr!("operation.connect_joint"),
                w::Tone::Primary,
                capability.available && !self.busy(),
            );
            if !capability.available {
                response.on_disabled_hover_text(capability.reason);
            } else if response.clicked() {
                self.connect_device();
            }
        }
        if action(
            ui,
            crate::toolkit::IconName::Settings,
            abd_core::tr!("operation.connection_settings"),
            w::Tone::Secondary,
            true,
        )
        .clicked()
        {
            if self.runtime.transport == TransportKind::Ethercat {
                self.open_ethercat_settings();
            } else {
                self.open_jlink_settings();
                if self.runtime.transport == TransportKind::Jlink {
                    self.refresh_probes();
                }
            }
        }
    }

    fn connection_summary(&self) -> String {
        let adapter = self.runtime.transport.capability().name;
        if self.runtime.transport == TransportKind::Jlink {
            let probe = match self.runtime.probe {
                Some(serial) => format!("S/N {serial}"),
                None => abd_core::tr!("operation.probe_missing").to_owned(),
            };
            format!(
                "{adapter} · {probe} · {} {} KHz · {}",
                self.runtime.jlink.target.interface(),
                self.runtime.debug_speed_khz,
                self.runtime.jlink.target.device()
            )
        } else if self.runtime.transport == TransportKind::Ethercat {
            self.runtime
                .ethercat
                .snapshot
                .slaves
                .iter()
                .find(|s| s.position == self.runtime.ethercat.selected)
                .map(|s| format!("EtherCAT · {}", s.name))
                .unwrap_or_else(|| "EtherCAT".into())
        } else {
            adapter.to_owned()
        }
    }

    pub(super) fn connect_device(&mut self) {
        if self.runtime.transport == TransportKind::Ethercat {
            if self.runtime.ethercat.snapshot.running {
                self.command(AppCommand::Connect(self.runtime.settings));
            } else if self.runtime.ethercat.snapshot.connected {
                self.start_ethercat_communication();
            } else if !self.runtime.ethercat.interface.is_empty() {
                self.runtime.ethercat.connect_requested = true;
                self.ethercat_command(abd_core::ethercat::session::Command::Scan(
                    self.runtime.ethercat.interface.clone(),
                ));
            } else {
                self.open_ethercat_settings();
            }
            return;
        }
        if self.runtime.transport != TransportKind::Jlink {
            return;
        }
        if self.runtime.ethercat.snapshot.connected {
            self.runtime_message("请先断开 EtherCAT 连接", true);
            return;
        }
        if self.connected() || self.busy() || !self.runtime.transport.capability().available {
            return;
        }
        self.select_runtime_transport();
        self.push_connection();
        self.command(AppCommand::Connect(self.runtime.settings));
    }
}

impl Workbench {
    pub(crate) fn runtime_jlink_content(&mut self, ui: &mut gui::Ui) {
        let mut open_sdo = false;
        let mut open_variables = false;
        w::card_with_actions(ui, "J-Link 连接设置", "", |ui| {
            open_sdo = w::action(ui, crate::toolkit::IconName::Database, "SDO", w::Tone::Secondary).clicked();
            open_variables = w::action(ui, crate::toolkit::IconName::Code, "变量监视", w::Tone::Secondary).clicked();
        }, |ui| self.connection_settings(ui));
        if open_sdo {
            self.open_sdo();
        }
        if open_variables {
            self.open_variables();
        }
    }
}
