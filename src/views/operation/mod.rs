mod control;
mod ethercat;
mod fault_details;
mod jlink;
mod logs;
pub(crate) mod scope;
mod telemetry;
mod tools;
mod variables;
mod waveform;
mod sound;

use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use rtcore::*;
use rtlink::TransportKind;

fn empty_state(ui: &mut gui::Ui, text: &str) {
    ui.container(
        rtui::Style::column().fill().items_center().justify_center(),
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
    pub(crate) fn runtime_control_header(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        if self.connected() {
            ui.horizontal(|ui| {
                ui.container(rtui::Style::row().w_fill().min_w(0).overflow_hidden(), false, |ui| {
                    self.runtime_connection_status(ui, &ctx);
                });
                self.fault_details_button(ui);
                self.restart_device_button(ui);
            });
        }
        if self.sampling() {
            self.operation_tabs(ui);
        }
    }

    pub(crate) fn runtime_control_content(&mut self, ui: &mut gui::Ui) {
        let capability = self.runtime.transport.capability();
        if !capability.available {
            w::note(ui, capability.reason, warn(ui.ctx()));
        }
        if let Some(fault) = self.runtime.snapshot.fault.clone() {
            let theme = ui.native.theme();
            let (summary, detail) = rtcore::diagnostics::split(&fault);
            ui.container(
                rtui::Style::column()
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
                            .icon(rtui::IconName::Shield)
                            .text_color(theme.danger);
                        ui.native
                            .text("当前故障")
                            .text_color(theme.danger)
                            .font_semibold();
                        ui.native.spacer();
                        self.clear_fault_button(ui);
                    });
                    for line in summary
                        .split('；')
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
                .button(rtcore::tr!("operation.reset_fault"))
                .small()
                .w(80)
                .disabled(!self.connected() || self.busy())
                .clicked()
        {
            self.command(AppCommand::ResetFault);
        }
    }

    pub(crate) fn runtime_readouts_content(&mut self, ui: &mut gui::Ui) {
        if !self.sampling() && self.visible_samples().is_empty() {
            empty_state(ui, "无数据");
            return;
        }
        ui.scroll("readouts", None, |ui| {
            self.readouts(ui);
        });
    }

    pub(crate) fn runtime_scope_content(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        self.scope_panel(ui, &ctx);
    }

    pub(crate) fn runtime_ethercat_content(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        self.ethercat_controls(ui, &ctx);
    }

    pub(crate) fn runtime_log_content(&mut self, ui: &mut gui::Ui) {
        self.log_panel(ui);
    }

    pub(crate) fn runtime_connection_status(&self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let state = self.runtime.snapshot.state;
        let snapshot = &self.runtime.snapshot;
        let (label, color) = if state == DeviceState::Disconnected {
            ("未连接", muted(ctx))
        } else if state == DeviceState::Fault || snapshot.fault.is_some() {
            ("故障", error(ctx))
        } else if snapshot.telemetry.temperature_warnings != 0
            || (!snapshot.driver_diagnostics.stale() && snapshot.driver_diagnostics.warnings != 0)
        {
            ("警告", warn(ctx))
        } else if state == DeviceState::Calibrating {
            let zero = snapshot.active_calibration.is_some_and(|action| !action.is_calibration());
            (if zero { "标零" } else { "校准" }, accent(ctx))
        } else if state == DeviceState::Enabled {
            ("使能", success(ctx))
        } else {
            ("失能", accent(ctx))
        };
        ui.horizontal(|ui| {
            w::dot(ui, color);
            ui.label(RichText::new(label).size(SMALL_SIZE).color(color))
                .on_hover_text(self.connection_summary());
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
            |ui: &mut gui::Ui, icon: rtui::IconName, label: &str, tone: w::Tone, enabled: bool| {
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
                rtui::IconName::Unlink,
                rtcore::tr!("operation.disconnect_joint"),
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
                rtui::IconName::Link,
                rtcore::tr!("operation.connect_joint"),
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
            rtui::IconName::Settings,
            rtcore::tr!("operation.connection_settings"),
            w::Tone::Secondary,
            true,
        )
        .clicked()
        {
            if self.runtime.transport == TransportKind::Ethercat {
                self.open_ethercat_settings();
            } else {
                self.open_jlink_settings();
                self.refresh_probes();
            }
        }
    }

    fn connection_summary(&self) -> String {
        let adapter = self.runtime.transport.capability().name;
        if self.runtime.transport == TransportKind::Jlink {
            let probe = match self.runtime.probe {
                Some(serial) => format!("S/N {serial}"),
                None => rtcore::tr!("operation.probe_missing").to_owned(),
            };
            format!(
                "{adapter} · {probe} · {} {} kHz · {}",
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
                self.ethercat_command(rtlink::ethercat::session::Command::Scan(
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
            self.runtime_message("请先断开 EtherCAT 连接。", true);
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
