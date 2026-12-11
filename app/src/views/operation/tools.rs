use crate::gui;
use crate::{
    app::Workbench,
    theme::*,
    views::operation::scope::calibration_plot::{CalibrationReviewBadge, CalibrationScopeKind},
    widgets::{self as w, Tone},
};
use abd_core::*;

impl Workbench {
    pub(crate) fn restart_device_button(&mut self, ui: &mut gui::Ui) {
        let label = if self.runtime.transport == abd_core::TransportKind::Jlink {
            "复位"
        } else {
            "重启"
        };
        if ui
            .native
            .button(label)
            .icon(crate::toolkit::IconName::RotateCcw)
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
                    w::field(ui, abd_core::tr!("operation.target_chip"), |ui| {
                        w::combo("runtime-target")
                            .selected_text(self.runtime.jlink.target.device())
                            .show_ui(ui, |ui| {
                                for target in abd_core::jlink::Target::all() {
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
        ui.separator();
        w::field(ui, "采样", |ui| {
            ui.horizontal_wrapped(|ui| self.sampling_controls(ui));
        });
        let capability = abd_core::jlink::capability();
        if self.runtime.transport == abd_core::TransportKind::Jlink {
            ui.horizontal_actions(|ui| {
                if ui
                    .native
                    .button("复位设备")
                    .icon(crate::toolkit::IconName::Refresh)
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
            if w::action(ui, crate::toolkit::IconName::Refresh, "刷新", Tone::Secondary).clicked() {
                self.refresh_probes();
            }
        }));
    }

    fn commission_button(
        &mut self,
        ui: &mut gui::Ui,
        action: CommissioningAction,
        label: &str,
        allowed: bool,
        hint: &str,
    ) {
        let calibrating = self.runtime.snapshot.state == DeviceState::Calibrating;
        if calibrating && self.runtime.snapshot.active_calibration == Some(action) {
            if w::block(ui, "取消", Tone::Danger)
                .on_hover_text(action.label())
                .clicked()
            {
                self.command(AppCommand::Disable);
            }
            return;
        }
        if self.runtime.snapshot.pending_calibration == Some(action) {
            let busy = self.busy() || self.runtime.snapshot.parameters.writing;
            let mut decision = None;
            ui.container(
                crate::toolkit::Style::row().w_fill().gap(6),
                false,
                |ui| {
                    if ui
                        .native
                        .button("写入")
                        .w_fill()
                        .h(36)
                        .success()
                        .disabled(busy)
                        .tooltip("确认并将本次校准结果写入 Flash")
                        .clicked()
                    {
                        decision = Some(true);
                    }
                    if ui
                        .native
                        .button("废弃")
                        .w_fill()
                        .h(36)
                        .variant(crate::toolkit::ButtonVariant::Danger)
                        .disabled(busy)
                        .tooltip("放弃本次校准结果, 不写入 Flash 并恢复校准前状态")
                        .clicked()
                    {
                        decision = Some(false);
                    }
                },
            );
            if let Some(commit) = decision {
                let kind = CalibrationScopeKind::Commission(action);
                if commit {
                    self.mark_calibration_scope_badge(kind, CalibrationReviewBadge::Committed);
                    self.command(AppCommand::ConfirmCalibration);
                } else {
                    self.mark_calibration_scope_badge(kind, CalibrationReviewBadge::Discarded);
                    self.command(AppCommand::DiscardCalibration);
                }
            }
            return;
        }
        let other_pending = self.runtime.snapshot.pending_calibration.is_some()
            || self.runtime.snapshot.gravity.pending_model.is_some();
        let effective_hint = if other_pending {
            "请先写入或废弃当前校准结果"
        } else {
            hint
        };
        let tone = if self.connected() && self.runtime.snapshot.is_calibrated(action) {
            Tone::Secondary
        } else {
            Tone::Primary
        };
        ui.add_enabled_ui(allowed && !calibrating && !other_pending, |ui| {
            if w::block(ui, label, tone)
                .on_hover_text(effective_hint)
                .on_disabled_hover_text(effective_hint)
                .clicked()
            {
                self.open_calibration_scope_page(CalibrationScopeKind::Commission(action));
                self.command(AppCommand::Commission(action));
            }
        });
    }

    fn unknown_commission_cancel(&mut self, ui: &mut gui::Ui) {
        if self.runtime.snapshot.state == DeviceState::Calibrating
            && self.runtime.snapshot.active_calibration.is_none()
        {
            if w::block(ui, "取消", Tone::Danger).clicked() {
                self.command(AppCommand::Disable);
            }
            ui.add_space(SPACE_SM);
        }
    }

    pub(super) fn calibration_tab(&mut self, ui: &mut gui::Ui) {
        let state = self.runtime.snapshot.state;
        self.unknown_commission_cancel(ui);
        let allowed =
            matches!(state, DeviceState::Connected | DeviceState::Ready) && self.connected();
        let capabilities = self.runtime.snapshot.commissioning;
        let theme = ui.native.theme();

        let has_gongwang = capabilities.supports(CommissioningAction::Gongwang);
        let has_electrical = capabilities.supports(CommissioningAction::ElectricalZero);
        let has_output_zero = capabilities.supports(CommissioningAction::OutputZero);
        let has_legacy_encoder = capabilities.supports(CommissioningAction::OriginalEncoder)
            || capabilities.supports(CommissioningAction::Jingang);
        if has_gongwang || has_electrical || has_output_zero || has_legacy_encoder {
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(10)
                    .gap(8)
                    .bg(theme.surface)
                    .border(1.0, theme.border)
                    .rounded(8),
                false,
                |ui| {
                    ui.native
                        .text("编码器")
                        .text_size(13)
                        .font_semibold()
                        .muted();
                    if has_gongwang {
                        ui.container(
                            crate::toolkit::Style::row().w_fill().gap(8),
                            false,
                            |ui| {
                                for (action, label) in [
                                    (CommissioningAction::Gongwang, "全部标定"),
                                    (CommissioningAction::EncoderMotor, "电机轴"),
                                    (CommissioningAction::EncoderOutput, "输出轴"),
                                ] {
                                    ui.container(
                                        crate::toolkit::Style::column().w_fill().min_w(0),
                                        false,
                                        |ui| {
                                            self.commission_button(ui, action, label, allowed, "");
                                        },
                                    );
                                }
                            },
                        );
                    }
                    for action in [
                        CommissioningAction::OriginalEncoder,
                        CommissioningAction::Jingang,
                    ] {
                        if capabilities.supports(action) {
                            self.commission_button(ui, action, action.label(), allowed, "");
                        }
                    }
                    if has_electrical {
                        self.commission_button(
                            ui,
                            CommissioningAction::ElectricalZero,
                            "电角度零位",
                            allowed,
                            "自动打开子示波器观测电角度, 校准完成后可选择写入或废弃",
                        );
                    }
                    if has_output_zero {
                        self.commission_button(
                            ui,
                            CommissioningAction::OutputZero,
                            "输出轴标零",
                            allowed,
                            "将当前输出轴角度标为零点, 完成后可选择写入或废弃",
                        );
                    }
                },
            );
            ui.add_space(SPACE_SM);
        }

        let has_torque_zero = capabilities.supports(CommissioningAction::LoadTorqueZero);
        let has_torque_ripple = capabilities.supports(CommissioningAction::TorqueRipple);
        if has_torque_zero || has_torque_ripple {
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(10)
                    .gap(8)
                    .bg(theme.surface)
                    .border(1.0, theme.border)
                    .rounded(8),
                false,
                |ui| {
                    ui.native
                        .text("力矩传感器")
                        .text_size(13)
                        .font_semibold()
                        .muted();
                    if has_torque_zero {
                        self.commission_button(
                            ui,
                            CommissioningAction::LoadTorqueZero,
                            "负载力矩零位",
                            allowed,
                            "卸载后执行正反转标零, 完成后可选择写入或废弃",
                        );
                    }
                    if has_torque_ripple {
                        self.commission_button(
                            ui,
                            CommissioningAction::TorqueRipple,
                            "倍频辨识",
                            allowed,
                            "",
                        );
                    }
                },
            );
            ui.add_space(SPACE_SM);
        }

        if capabilities.supports(CommissioningAction::Friction) {
            self.commission_button(
                ui,
                CommissioningAction::Friction,
                CommissioningAction::Friction.label(),
                allowed,
                "",
            );
            ui.add_space(SPACE_SM);
        }

        if self.runtime.snapshot.calibration_restore_available
            || self.runtime.snapshot.calibration_backup.is_some()
        {
            self.calibration_backup_controls(ui, allowed && state != DeviceState::Calibrating);
        }
    }

    fn calibration_backup_controls(&mut self, ui: &mut gui::Ui, allowed: bool) {
        let can_export = self.runtime.snapshot.calibration_backup.is_some();
        let can_restore = allowed && self.runtime.snapshot.calibration_restore_available;
        let ctx = ui.ctx().clone();
        ui.footer(|ui| {
            if ui
                .native
                .button("导出备份")
                .outline()
                .w_fill()
                .h(36)
                .disabled(!can_export)
                .clicked()
                && let Some(backup) = self.runtime.snapshot.calibration_backup.clone()
            {
                self.jobs.spawn(
                    crate::navigation::Mode::Operate,
                    &ctx,
                    "导出校准备份",
                    None,
                    None,
                    move || {
                        let Some(path) = rfd::FileDialog::new()
                            .set_file_name("calibration.json")
                            .add_filter("校准备份", &["json"])
                            .save_file()
                        else {
                            return crate::app::Outcome::Cancelled;
                        };
                        match crate::store::calibration::save(&path, &backup) {
                            Ok(()) => crate::app::Outcome::Exported(path),
                            Err(error) => crate::app::Outcome::Failed(error),
                        }
                    },
                );
            }
            if ui
                .native
                .button("恢复备份")
                .outline()
                .w_fill()
                .h(36)
                .disabled(!can_restore)
                .clicked()
            {
                self.jobs.spawn(
                    crate::navigation::Mode::Operate,
                    &ctx,
                    "恢复校准备份",
                    None,
                    None,
                    move || {
                        let Some(path) = rfd::FileDialog::new()
                            .add_filter("校准备份", &["json"])
                            .pick_file()
                        else {
                            return crate::app::Outcome::Cancelled;
                        };
                        match crate::store::calibration::load(&path) {
                            Ok(backup) => crate::app::Outcome::CalibrationLoaded(backup),
                            Err(error) => crate::app::Outcome::Failed(error),
                        }
                    },
                );
            }
        });
    }
}


