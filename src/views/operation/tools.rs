use crate::{app::Workbench, navigation::OperationPanel, theme::*, widgets as w};
use eframe::egui::{self, RichText, vec2};
use rtcore::*;
use rtscope::Signal;

impl Workbench {
    pub fn operation_tool_window(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.operation_panel else {
            return;
        };
        let mut open = true;
        egui::Window::new(panel.title())
            .id(egui::Id::new(("operation-tool", panel)))
            .open(&mut open)
            .default_pos(ctx.content_rect().min + vec2(24.0, 100.0))
            .default_width(360.0)
            .max_width((ctx.content_rect().width() - 32.0).max(200.0))
            .constrain_to(ctx.content_rect())
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| match panel {
                OperationPanel::Connection => self.connection_tool(ctx, ui),
                OperationPanel::Calibration => {
                    w::note(
                        ui,
                        rtcore::tr!("operation.calibration_unavailable"),
                        muted(ui.ctx()),
                    );
                    ui.add_space(8.0);
                    ui.add_enabled(
                        false,
                        egui::Button::new(rtcore::tr!("operation.run_calibration")),
                    );
                }
                OperationPanel::Zero => {
                    w::note(
                        ui,
                        rtcore::tr!("operation.zeroing_unavailable"),
                        muted(ui.ctx()),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_enabled(
                            false,
                            egui::Button::new(rtcore::tr!("operation.zero_output_angle")),
                        );
                        ui.add_enabled(
                            false,
                            egui::Button::new(rtcore::tr!("operation.zero_load_torque")),
                        );
                    });
                }
                OperationPanel::Variables => self.variables_tool(ui),
                OperationPanel::Recording => self.recording_tool(ui),
            });
        if !open {
            self.operation_panel = None;
        }
    }

    fn variables_tool(&mut self, ui: &mut egui::Ui) {
        w::readonly(
            ui,
            rtcore::tr!("operation.data_source"),
            if self.connected() {
                rtlink::capabilities()[self.adapter_index].name
            } else {
                rtcore::tr!("connection.disconnected")
            },
        );
        ui.add_space(4.0);
        let s = self.snapshot.telemetry;
        let rows = [
            (Signal::MotorSpeed, s.speed_rpm, "rpm"),
            (Signal::QCurrent, s.iq_a, "A"),
            (Signal::BusVoltage, s.bus_v, "V"),
            (
                Signal::SpeedTarget,
                self.snapshot.target,
                if self.snapshot.mode == ControlMode::Speed {
                    "rpm"
                } else {
                    "A"
                },
            ),
        ];
        for (signal, value, unit) in rows {
            let text = if self.connected() {
                format!("{value:.3} {unit}")
            } else {
                "—".into()
            };
            ui.dnd_drag_source(egui::Id::new(("scope-signal", signal)), signal, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(signal.label()).color(muted(ui.ctx())));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(text).monospace());
                    });
                });
            });
            ui.add_space(2.0);
        }
        w::readonly(
            ui,
            rtcore::tr!("operation.device_state"),
            self.snapshot.state.label(),
        );
        ui.add_space(6.0);
        w::note(ui, rtcore::tr!("scope.drag_hint"), muted(ui.ctx()));
    }

    fn connection_tool(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let capabilities = rtlink::capabilities();
        ui.add_enabled_ui(!self.connected(), |ui| {
            ui.horizontal(|ui| {
                for (index, capability) in capabilities.iter().enumerate() {
                    ui.selectable_value(&mut self.adapter_index, index, capability.name);
                }
            });
            ui.add_space(8.0);
            w::grid(ui, "connection-settings", |ui| {
                if self.adapter_index == 0 {
                    w::text(
                        ui,
                        rtcore::tr!("operation.probe_serial"),
                        &mut self.probe_serial,
                    );
                    w::integer(
                        ui,
                        rtcore::tr!("operation.swd_speed"),
                        &mut self.swd_speed_khz,
                        "kHz",
                    );
                    w::readonly(
                        ui,
                        rtcore::tr!("operation.target_chip"),
                        &self.project.target.mcu,
                    );
                    w::readonly(
                        ui,
                        rtcore::tr!("operation.firmware_build"),
                        rtcore::tr!("operation.no_firmware_image"),
                    );
                } else {
                    w::text(
                        ui,
                        rtcore::tr!("operation.network_interface"),
                        &mut self.network_interface,
                    );
                    w::readonly(
                        ui,
                        rtcore::tr!("operation.slave_address"),
                        self.project.communication.slave_id.to_string(),
                    );
                    w::readonly(
                        ui,
                        rtcore::tr!("operation.pdo_period"),
                        format!("{} μs", self.project.communication.ethercat_cycle_us),
                    );
                }
            });
        });
        ui.add_space(8.0);
        w::note(ui, capabilities[self.adapter_index].reason, muted(ui.ctx()));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled(
                false,
                egui::Button::new(rtcore::tr!("operation.connect_joint")),
            )
            .on_disabled_hover_text(capabilities[self.adapter_index].reason);
            if ui
                .add_enabled(
                    self.connected(),
                    egui::Button::new(rtcore::tr!("operation.disconnect_joint")),
                )
                .clicked()
            {
                self.command(AppCommand::Disconnect);
            }
            let hex = self
                .firmware_hex
                .clone()
                .or_else(|| rtflash::build_output_root().and_then(|dir| rtflash::latest_hex(&dir)));
            if let Some(hex_path) = hex {
                if ui.button(rtcore::tr!("operation.flash_firmware")).clicked() {
                    self.flash_firmware(ctx, hex_path);
                }
            } else {
                ui.add_enabled(
                    false,
                    egui::Button::new(rtcore::tr!("operation.flash_firmware")),
                )
                .on_disabled_hover_text(rtflash::capability().reason);
            }
            if self.error_count() > 0
                && ui
                    .button(rtcore::tr!("operation.view_configuration_issues"))
                    .clicked()
            {
                self.operation_panel = None;
                self.checks_open = true;
            }
        });
    }
}

impl Workbench {
    fn recording_tool(&mut self, ui: &mut egui::Ui) {
        if let Some(session) = &self.recording {
            ui.label(
                RichText::new(rtcore::tr!(
                    "operation.recording_points",
                    points = session.points
                ))
                .monospace(),
            );
            if ui.button(rtcore::tr!("operation.stop_recording")).clicked() {
                self.stop_recording();
            }
        } else {
            ui.add_enabled_ui(self.connected(), |ui| {
                w::text(
                    ui,
                    rtcore::tr!("operation.recording_name"),
                    &mut self.recording_name,
                );
                if ui
                    .button(rtcore::tr!("operation.start_recording"))
                    .clicked()
                {
                    self.start_recording();
                }
            });
        }
        ui.add_space(8.0);
        ui.label(rtcore::tr!("operation.recordings_list"));
        match &self.recording_db {
            Some(db) => {
                let recordings = db.recordings();
                if recordings.is_empty() {
                    ui.label(
                        RichText::new(rtcore::tr!("operation.recordings_empty"))
                            .color(muted(ui.ctx())),
                    );
                }
                for meta in recordings {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(rtcore::tr!(
                                "operation.recording_entry",
                                name = meta.name,
                                channels = db.channels(meta.id).len()
                            ))
                            .monospace(),
                        );
                        if ui
                            .small_button(rtcore::tr!("operation.delete_recording"))
                            .clicked()
                            && let Err(failure) = db.delete_recording(meta.id)
                        {
                            ui.label(
                                RichText::new(rtcore::tr!(
                                    "operation.recording_failed",
                                    error = failure
                                ))
                                .color(warn(ui.ctx())),
                            );
                        }
                    });
                }
            }
            None => {
                ui.label(
                    RichText::new(rtcore::tr!("operation.recordings_empty")).color(muted(ui.ctx())),
                );
            }
        }
    }
}
