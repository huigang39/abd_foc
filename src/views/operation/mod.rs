mod control;
mod ethercat;
mod jlink;
mod logs;
pub(crate) mod scope;
mod telemetry;
mod tools;

use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, Color32, RichText};
use rtcore::*;
use rtlink::TransportKind;

fn control_card<R>(
    ui: &mut egui::Ui,
    title: &str,
    help: &str,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(surface(ui.ctx()))
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                let heading = ui.label(RichText::new(title).size(14.0).strong());
                if !help.is_empty() {
                    heading.on_hover_text(help);
                }
                ui.add_space(SPACE_SM);
            }
            body(ui)
        })
        .inner
}

fn state_color(ctx: &egui::Context, state: DeviceState) -> Color32 {
    match state {
        DeviceState::Fault => error(ctx),
        DeviceState::Enabled => success(ctx),
        DeviceState::Disconnected => muted(ctx),
        DeviceState::Connected | DeviceState::Calibrating | DeviceState::Ready => accent(ctx),
    }
}

impl Workbench {
    pub fn operate_view(&mut self, ctx: &egui::Context) {
        if self.transport != TransportKind::CanFd && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.scope_view.fullscreen = !self.scope_view.fullscreen;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.scope_view.fullscreen = false;
        }
        self.workspace_view(ctx);
    }

    pub(crate) fn runtime_control_content(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let capability = self.transport.capability();
        if !capability.available {
            w::note(ui, capability.reason, warn(&ctx));
        }
        if let Some(fault) = &self.snapshot.fault {
            w::note(ui, &format!("故障 · {fault}"), error(&ctx));
        }
        if !self.sampling() {
            ui.label(RichText::new("连接设备后显示控制和反馈").color(muted(&ctx)));
            return;
        }
        if self.connected() {
            self.control_panel(ui, &ctx);
            ui.add_space(SPACE_LG);
        }
        self.telemetry_panel(ui);
    }

    pub(crate) fn runtime_scope_content(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.scope_panel(ui, &ctx);
    }

    pub(crate) fn runtime_ethercat_content(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.ethercat_controls(ui, &ctx);
    }

    pub(crate) fn runtime_log_content(&mut self, ui: &mut egui::Ui) {
        self.log_panel(ui);
    }

    pub(crate) fn runtime_connection_status(&self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let state = self.snapshot.state;
        let color = state_color(ctx, state);
        w::dot(ui, color);
        ui.label(RichText::new(state.label()).size(SMALL_SIZE).color(color))
            .on_hover_text(self.connection_summary());
    }

    pub(crate) fn runtime_connection_toolbar(&mut self, ui: &mut egui::Ui) {
        let capability = self.transport.capability();
        if self.scope_view.fullscreen && self.connected() && w::secondary(ui, "失能").clicked() {
            self.command(AppCommand::Disable);
        }
        if self.connected() {
            if w::secondary(ui, rtcore::tr!("operation.disconnect_joint")).clicked() {
                self.command(AppCommand::Disconnect);
            }
        } else {
            let response = ui
                .add_enabled_ui(capability.available && !self.busy(), |ui| {
                    w::primary(ui, rtcore::tr!("operation.connect_joint"))
                })
                .inner;
            if !capability.available {
                response.on_disabled_hover_text(capability.reason);
            } else if response.clicked() {
                self.connect_device();
            }
        }
        if w::secondary(ui, rtcore::tr!("operation.connection_settings")).clicked() {
            if self.transport == TransportKind::Ethercat {
                self.open_ethercat_settings();
            } else {
                self.open_jlink_settings();
                self.refresh_probes();
            }
        }
    }

    fn connection_summary(&self) -> String {
        let adapter = self.transport.capability().name;
        if self.transport == TransportKind::Jlink {
            let probe = match self.probe {
                Some(serial) => format!("S/N {serial}"),
                None => rtcore::tr!("operation.probe_missing").to_owned(),
            };
            format!(
                "{adapter} · {probe} · {} {} kHz · {}",
                self.jlink.target.interface(),
                self.debug_speed_khz,
                self.jlink.target.device()
            )
        } else if self.transport == TransportKind::Ethercat {
            self.ethercat
                .snapshot
                .slaves
                .iter()
                .find(|s| s.position == self.ethercat.selected)
                .map(|s| format!("EtherCAT · {}", s.name))
                .unwrap_or_else(|| "EtherCAT".into())
        } else {
            adapter.to_owned()
        }
    }

    pub(super) fn connect_device(&mut self) {
        if self.transport == TransportKind::Ethercat {
            if self.ethercat.snapshot.running {
                self.command(AppCommand::Connect(self.runtime_settings));
            } else if self.ethercat.snapshot.connected {
                self.start_ethercat_communication();
            } else if !self.ethercat.interface.is_empty() {
                self.ethercat.connect_requested = true;
                self.ethercat_command(rtlink::ethercat::session::Command::Scan(
                    self.ethercat.interface.clone(),
                ));
            } else {
                self.open_ethercat_settings();
            }
            return;
        }
        if self.transport != TransportKind::Jlink {
            return;
        }
        if self.ethercat.snapshot.connected {
            self.runtime_message("请先断开 EtherCAT 连接。", true);
            return;
        }
        if self.connected() || self.busy() || !self.transport.capability().available {
            return;
        }
        self.select_runtime_transport();
        self.push_connection();
        self.command(AppCommand::Connect(self.runtime_settings));
    }
}
