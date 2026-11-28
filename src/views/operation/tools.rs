use crate::{
    app::Workbench,
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui::{self, RichText};
use rtcore::*;

impl Workbench {
    pub fn connection_settings(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(
            !self.connected() && !self.ethercat.snapshot.connected && !self.busy(),
            |ui| {
                self.probe_picker(ui);
                ui.add_space(12.0);
                w::grid(ui, "connection-settings", |ui| {
                    w::field(ui, rtcore::tr!("operation.target_chip"), |ui| {
                        w::combo("runtime-target")
                            .width(ui.available_width())
                            .selected_text(self.jlink.target.device())
                            .show_ui(ui, |ui| {
                                for target in rtlink::jlink::Target::ALL {
                                    ui.selectable_value(
                                        &mut self.jlink.target,
                                        target,
                                        target.device(),
                                    );
                                }
                            });
                    });
                    let speed_label = format!("{} 速度", self.jlink.target.interface());
                    w::integer(ui, &speed_label, &mut self.debug_speed_khz, "kHz");
                });
            },
        );
        let capability = rtlink::jlink::capability();
        if !capability.available {
            ui.add_space(10.0);
            w::note(ui, capability.reason, warn(ui.ctx()));
        }
    }

    fn probe_picker(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("调试器");
            if w::jlink_probe(ui, "runtime-probe", &mut self.probe, &self.probes) {
                self.push_connection();
            }
            if w::secondary(ui, "刷新").clicked() {
                self.refresh_probes();
            }
        });
    }

    pub(super) fn calibration_tab(&mut self, ui: &mut egui::Ui) {
        let state = self.snapshot.state;
        if state == DeviceState::Calibrating {
            let label = self
                .snapshot
                .active_calibration
                .map_or("校准", CommissioningAction::label);
            ui.label(RichText::new(format!("{label} · 进行中")).strong());
            ui.add_space(6.0);
            ui.add(
                egui::ProgressBar::new(self.snapshot.calibration_progress.clamp(0.0, 1.0))
                    .show_percentage(),
            );
            if w::secondary(ui, "取消校准").clicked() {
                self.command(AppCommand::Disable);
            }
            return;
        }
        let allowed =
            matches!(state, DeviceState::Connected | DeviceState::Ready) && self.connected();
        for action in self
            .snapshot
            .commissioning
            .actions()
            .filter(|action| action.is_calibration())
        {
            ui.add_enabled_ui(allowed, |ui| {
                if w::block(ui, action.label(), Tone::Primary).clicked() {
                    self.command(AppCommand::Commission(action));
                }
            });
            ui.add_space(SPACE_SM);
        }
        if self.snapshot.calibration_restore_available || self.snapshot.calibration_backup.is_some()
        {
            self.calibration_backup_controls(ui, allowed);
        }
        if !allowed {
            w::note(
                ui,
                rtcore::tr!("runtime.calibration_requires_disabled"),
                muted(ui.ctx()),
            );
        }
    }

    fn calibration_backup_controls(&mut self, ui: &mut egui::Ui, allowed: bool) {
        if !self.snapshot.backup_status.is_empty() {
            ui.label(&self.snapshot.backup_status).on_hover_text(
                "备份保存在本机，连接相同芯片和固件时自动恢复。更换电机或编码器后请重新校准。",
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(self.snapshot.calibration_backup.is_some(), |ui| {
                if w::secondary(ui, "导出备份").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("calibration.json")
                        .add_filter("校准备份", &["json"])
                        .save_file()
                    && let Some(backup) = &self.snapshot.calibration_backup
                {
                    match rtstore::calibration::save(&path, backup) {
                        Ok(()) => self.runtime_message("校准备份已导出。", false),
                        Err(error) => self.runtime_message(error, true),
                    }
                }
            });
            ui.add_enabled_ui(
                allowed && self.snapshot.calibration_restore_available,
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

    pub(super) fn zero_tab(&mut self, ui: &mut egui::Ui) {
        let allowed = matches!(
            self.snapshot.state,
            DeviceState::Connected | DeviceState::Ready
        ) && self.connected();
        for action in self
            .snapshot
            .commissioning
            .actions()
            .filter(|action| !action.is_calibration())
        {
            ui.add_enabled_ui(allowed, |ui| {
                if w::block(ui, action.label(), Tone::Secondary).clicked() {
                    self.command(AppCommand::Commission(action));
                }
            });
            ui.add_space(SPACE_SM);
        }
    }
}
