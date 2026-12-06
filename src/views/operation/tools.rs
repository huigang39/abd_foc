use crate::gui;
use crate::{
    app::Workbench,
    theme::*,
    widgets::{self as w, Tone},
};
use rtcore::*;

impl Workbench {
    pub(crate) fn restart_device_button(&mut self, ui: &mut gui::Ui) {
        let label = if self.runtime.transport == rtlink::TransportKind::Jlink {
            "复位"
        } else {
            "重启"
        };
        if ui
            .native
            .button(label)
            .icon(rtui::IconName::RotateCcw)
            .small()
            .disabled(self.busy() || self.runtime.snapshot.parameters.writing)
            .clicked()
        {
            self.command(AppCommand::ResetTarget);
        }
    }
    pub fn connection_settings(&mut self, ui: &mut gui::Ui) {
        ui.add_enabled_ui(
            !self.connected() && !self.runtime.ethercat.snapshot.connected && !self.busy(),
            |ui| {
                self.probe_picker(ui);
                w::grid(ui, "connection-settings", |ui| {
                    w::field(ui, rtcore::tr!("operation.target_chip"), |ui| {
                        w::combo("runtime-target")
                            .selected_text(self.runtime.jlink.target.device())
                            .show_ui(ui, |ui| {
                                for target in rtlink::jlink::Target::all() {
                                    ui.selectable_value(
                                        &mut self.runtime.jlink.target,
                                        target,
                                        target.device(),
                                    );
                                }
                            });
                    });
                    let speed_label = format!("{} 速度", self.runtime.jlink.target.interface());
                    w::integer(ui, &speed_label, &mut self.runtime.debug_speed_khz, "kHz");
                });
            },
        );
        ui.add_space(SPACE_SM);
        ui.separator();
        w::field(ui, "采样", |ui| {
            ui.horizontal_wrapped(|ui| self.sampling_controls(ui));
        });
        let capability = rtlink::jlink::capability();
        if self.runtime.transport == rtlink::TransportKind::Jlink {
            ui.add_space(SPACE_SM);
            ui.horizontal_actions(|ui| {
                if ui
                    .native
                    .button("复位设备")
                    .icon(rtui::IconName::Refresh)
                    .disabled(
                        !capability.available || self.busy() || self.runtime.snapshot.parameters.writing,
                    )
                    .clicked()
                {
                    if !self.connected() {
                        self.select_runtime_transport();
                    }
                    self.command(AppCommand::ResetTarget);
                }
            });
        }
        if !capability.available {
            ui.add_space(10.0);
            w::note(ui, capability.reason, warn(ui.ctx()));
        }
    }

    fn probe_picker(&mut self, ui: &mut gui::Ui) {
        w::field(ui, "调试器", |ui| ui.horizontal(|ui| {
            if w::jlink_probe(
                ui,
                "runtime-probe",
                &mut self.runtime.probe,
                &self.runtime.probes,
            ) {
                self.push_connection();
            }
            if w::action(ui, rtui::IconName::Refresh, "刷新", Tone::Secondary).clicked() {
                self.refresh_probes();
            }
        }));
    }

    pub(super) fn calibration_tab(&mut self, ui: &mut gui::Ui) {
        let state = self.runtime.snapshot.state;
        if state == DeviceState::Calibrating {
            let label = self
                .runtime
                .snapshot
                .active_calibration
                .map_or("校准", CommissioningAction::label);
            let started = self.runtime.snapshot.calibration_started;
            let original = self.runtime.snapshot.active_calibration == Some(CommissioningAction::OriginalEncoder);
            let zero = self.runtime.snapshot.active_calibration.is_some_and(|action| !action.is_calibration());
            let status = if started {
                "进行中"
            } else {
                "等待设备启动"
            };
            ui.container(rtui::Style::row().w_fill().gap(12).items_center(), false, |ui| {
                ui.native.text(format!("{label} · {status}")).w_fill().font_semibold();
                if started && !original {
                    ui.native.text(format!("{:.0}%", self.runtime.snapshot.calibration_progress.clamp(0.0, 1.0) * 100.0)).muted();
                }
            });
            ui.add_space(6.0);
            if started && !original {
                ui.add(
                    gui::ProgressBar::new(
                        self.runtime.snapshot.calibration_progress.clamp(0.0, 1.0),
                    ),
                );
            } else {
                ui.spinner();
            }
            if w::button(ui, if original { "停止校准" } else if zero { "取消标零" } else { "取消校准" }, w::Tone::Danger).clicked() {
                self.command(AppCommand::Disable);
            }
            return;
        }
        let allowed =
            matches!(state, DeviceState::Connected | DeviceState::Ready) && self.connected();
        let capabilities = self.runtime.snapshot.commissioning;
        if capabilities.supports(CommissioningAction::Gongwang) {
            ui.label("弓望标定");
            ui.add_enabled_ui(allowed, |ui| {
                ui.container(rtui::Style::row().w_fill().gap(8), false, |ui| {
                    for (action, name) in [
                        (CommissioningAction::Gongwang, "全部"),
                        (CommissioningAction::EncoderMotor, "电机轴"),
                        (CommissioningAction::EncoderOutput, "出轴"),
                    ] {
                        if w::block(ui, name, Tone::Primary).clicked() {
                            self.command(AppCommand::Commission(action));
                        }
                    }
                });
            });
            ui.add_space(SPACE_SM);
        }
        for action in capabilities.actions().filter(|action| action.is_calibration() &&
            !matches!(action, CommissioningAction::Gongwang | CommissioningAction::EncoderOutput |
                CommissioningAction::EncoderMotor)) {
            ui.add_enabled_ui(allowed, |ui| {
                if w::block(ui, action.label(), Tone::Primary).clicked() {
                    self.command(AppCommand::Commission(action));
                }
            });
            ui.add_space(SPACE_SM);
        }
        if self.runtime.snapshot.calibration_restore_available
            || self.runtime.snapshot.calibration_backup.is_some()
        {
            self.calibration_backup_controls(ui, allowed);
        }

    }

    fn calibration_backup_controls(&mut self, ui: &mut gui::Ui, allowed: bool) {
        if !self.runtime.snapshot.backup_status.is_empty() {
            ui.label(&self.runtime.snapshot.backup_status)
                .on_hover_text(
                    "备份保存在本机，连接相同芯片和固件时自动恢复。更换电机或编码器后请重新校准。",
                );
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.runtime.snapshot.calibration_backup.is_some(), |ui| {
                if w::secondary(ui, "导出备份").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("calibration.json")
                        .add_filter("校准备份", &["json"])
                        .save_file()
                    && let Some(backup) = &self.runtime.snapshot.calibration_backup
                {
                    match rtstore::calibration::save(&path, backup) {
                        Ok(()) => self.runtime_message("校准备份已导出。", false),
                        Err(error) => self.runtime_message(error, true),
                    }
                }
            });
            ui.add_enabled_ui(
                allowed && self.runtime.snapshot.calibration_restore_available,
                |ui| {
                    if w::secondary(ui, "恢复备份").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("校准备份", &["json"])
                            .pick_file()
                    {
                        match rtstore::calibration::load(&path) {
                            Ok(backup) => self.command(AppCommand::RestoreCalibration(backup)),
                            Err(error) => self.runtime_message(error, true),
                        }
                    }
                },
            );
        });
    }

    pub(super) fn zero_tab(&mut self, ui: &mut gui::Ui) {
        if self.runtime.snapshot.state == DeviceState::Calibrating {
            self.calibration_tab(ui);
            return;
        }
        let allowed = matches!(
            self.runtime.snapshot.state,
            DeviceState::Connected | DeviceState::Ready
        ) && self.connected();
        for action in self
            .runtime
            .snapshot
            .commissioning
            .actions()
            .filter(|action| !action.is_calibration())
        {
            ui.add_enabled_ui(allowed, |ui| {
                if w::block(ui, action.label(), Tone::Primary)
                    .on_hover_text(if action == rtcore::CommissioningAction::LoadTorqueZero {
                        "卸载后执行正反转标零，完成后自动保存。"
                    } else {
                        ""
                    })
                    .clicked()
                {
                    self.command(AppCommand::Commission(action));
                }
            });
            ui.add_space(SPACE_SM);
        }
    }
}


