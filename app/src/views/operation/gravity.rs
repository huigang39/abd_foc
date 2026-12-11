use crate::gui::{self, RichText};
use crate::{
    app::Workbench,
    theme::*,
    views::operation::scope::calibration_plot::{CalibrationReviewBadge, CalibrationScopeKind},
    widgets::{self as w, Tone},
};
use abd_core::{
    AppCommand, ControlMode, DeviceState,
    gravity::{GravityCompConfig, GravityIdConfig, GravityModel},
};

#[derive(Clone, Debug)]
pub(crate) struct GravityEditor {
    pub swing_deg: f64,
    pub ramp_speed_rad_s: f64,
    pub hold_s: f64,
    pub damping: f64,
    pub max_effort: f64,
    pub manual_sin: f64,
    pub manual_cos: f64,
    pub synced_model: Option<GravityModel>,
}

impl Default for GravityEditor {
    fn default() -> Self {
        Self {
            swing_deg: 45.0,
            ramp_speed_rad_s: 0.25,
            hold_s: 1.2,
            damping: 0.15,
            max_effort: 25.0,
            manual_sin: 0.0,
            manual_cos: 0.0,
            synced_model: None,
        }
    }
}

impl Workbench {
    pub(super) fn gravity_panel(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        let state = self.runtime.snapshot.state;
        let status = self.runtime.snapshot.gravity;
        let modes = self.runtime.snapshot.control_modes;
        let effort_unit = modes.effort_unit();
        let damping_unit = if effort_unit == "A" {
            "A·s/rad"
        } else {
            "N·m·s/rad"
        };
        if status.model != self.runtime.gravity.synced_model {
            self.runtime.gravity.synced_model = status.model;
            if let Some(model) = status.model {
                self.runtime.gravity.manual_sin = model.sin_coeff;
                self.runtime.gravity.manual_cos = model.cos_coeff;
                let suggested_limit = (model.amplitude() * 1.8).ceil().max(5.0);
                if self.runtime.gravity.max_effort < suggested_limit {
                    self.runtime.gravity.max_effort = suggested_limit;
                }
            }
        }
        let active_model = {
            let candidate = GravityModel {
                sin_coeff: self.runtime.gravity.manual_sin,
                cos_coeff: self.runtime.gravity.manual_cos,
                bias: status.model.map_or(0.0, |m| m.bias),
                fit_rms: status.model.map_or(0.0, |m| m.fit_rms),
                sample_count: status.model.map_or(0, |m| m.sample_count),
            };
            candidate
                .is_valid()
                .then_some(candidate)
                .or(status.model)
        };
        let idle = !self.busy()
            && !self.runtime.snapshot.mode_switching
            && !self.runtime.snapshot.parameters.writing
            && !status.identifying
            && !status.compensating;
        let can_capture = idle && matches!(state, DeviceState::Connected | DeviceState::Ready);
        let csp_supported = modes.supports(ControlMode::Csp);
        let comp_supported = modes.supports(ControlMode::Pd) || modes.supports(ControlMode::Current);
        let theme = ui.native.theme();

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
                ui.horizontal(|ui| {
                    ui.native
                        .text("步骤 1 · 基准位置")
                        .text_size(13)
                        .font_semibold();
                    ui.native.spacer();
                    if let Some(center) = status.reference_rad {
                        ui.native
                            .text(format!("{:.1}° ({:.3} rad)", center.to_degrees(), center))
                            .text_size(12)
                            .text_color(theme.success);
                    } else {
                        ui.native.text("未采集").text_size(12).muted();
                    }
                });
                ui.add_enabled_ui(can_capture, |ui| {
                    let label = if status.reference_rad.is_some() {
                        "重新采集基准位置"
                    } else {
                        "采集当前基准位置"
                    };
                    let tone = if status.reference_rad.is_some() {
                        Tone::Secondary
                    } else {
                        Tone::Primary
                    };
                    if w::block(ui, label, tone)
                        .on_hover_text("失能状态下将单摆置于可向两侧安全摆动的中心位置后点击")
                        .clicked()
                    {
                        self.command(AppCommand::CaptureGravityReference);
                    }
                });
            },
        );

        ui.add_space(SPACE_SM);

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
                ui.horizontal(|ui| {
                    ui.native
                        .text("步骤 2 · 重力辨识")
                        .text_size(13)
                        .font_semibold();
                    ui.native.spacer();
                    if status.identifying {
                        ui.native
                            .text(format!(
                                "{}/{} · {:.0}%",
                                (status.id_waypoint + 1).min(status.id_total_waypoints.max(1)),
                                status.id_total_waypoints.max(1),
                                status.id_progress * 100.0
                            ))
                            .text_size(12)
                            .text_color(theme.success);
                    } else if status.pending_model.is_some() {
                        ui.native
                            .text("待确认写入")
                            .text_size(12)
                            .text_color(theme.warning);
                    } else if active_model.is_some() {
                        ui.native
                            .text("已就绪")
                            .text_size(12)
                            .text_color(theme.success);
                    }
                });
                ui.add_enabled_ui(idle, |ui| {
                    ui.horizontal(|ui| {
                        ui.native.text("辨识摆角").w(72).muted();
                        ui.native
                            .value_slider(&mut self.runtime.gravity.swing_deg, 10.0..=150.0, 10.0..=150.0)
                            .w_fill()
                            .h(34)
                            .step(0.5)
                            .decimals(1)
                            .trim_zeros()
                            .steppers_hidden();
                        ui.native.text("± deg").w(44).muted();
                    });
                });
                if status.identifying {
                    if w::block(ui, "取消辨识", Tone::Danger).clicked() {
                        self.command(AppCommand::StopGravity);
                    }
                } else if status.pending_model.is_some() {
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
                                .tooltip("确认应用本次单摆重力辨识结果")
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
                                .tooltip("放弃本次单摆重力辨识结果, 保留原有模型")
                                .clicked()
                            {
                                decision = Some(false);
                            }
                        },
                    );
                    if let Some(commit) = decision {
                        if commit {
                            self.mark_calibration_scope_badge(
                                CalibrationScopeKind::Gravity,
                                CalibrationReviewBadge::Committed,
                            );
                            self.command(AppCommand::ConfirmGravity);
                        } else {
                            self.mark_calibration_scope_badge(
                                CalibrationScopeKind::Gravity,
                                CalibrationReviewBadge::Discarded,
                            );
                            self.command(AppCommand::DiscardGravity);
                        }
                    }
                } else {
                    let other_pending = self.runtime.snapshot.pending_calibration.is_some();
                    let can_identify = idle
                        && !other_pending
                        && state == DeviceState::Ready
                        && status.reference_rad.is_some()
                        && csp_supported;
                    let hint = if other_pending {
                        "请先写入或废弃当前校准结果"
                    } else if !csp_supported {
                        "固件未启用 CSP 位置模式"
                    } else if state != DeviceState::Ready {
                        "请先校准并处于失能就绪状态"
                    } else if status.reference_rad.is_none() {
                        "请先完成步骤 1 采集基准位置"
                    } else {
                        "围绕基准位置往返多点采样并自动辨识单摆重力矩与重心相位"
                    };
                    ui.add_enabled_ui(can_identify, |ui| {
                        let id_tone = if active_model.is_some() {
                            Tone::Secondary
                        } else {
                            Tone::Primary
                        };
                        if w::block(ui, "重力辨识", id_tone)
                            .on_hover_text(hint)
                            .on_disabled_hover_text(hint)
                            .clicked()
                            && let Some(center_rad) = status.reference_rad
                        {
                            let (torque_curve, torque_per_amp) = self
                                .configuration
                                .project
                                .configuration
                                .as_ref()
                                .map(|c| {
                                    let actuator = abd_core::actuator::selected(&c.0);
                                    (
                                        abd_core::actuator::torque_curve(actuator)
                                            .unwrap_or_default(),
                                        abd_core::actuator::output_torque_per_amp(actuator),
                                    )
                                })
                                .unwrap_or_default();
                            self.open_calibration_scope_page(CalibrationScopeKind::Gravity);
                            self.command(AppCommand::StartGravityIdentification(GravityIdConfig {
                                center_rad,
                                max_swing_rad: self.runtime.gravity.swing_deg.to_radians(),
                                ramp_speed_rad_s: self.runtime.gravity.ramp_speed_rad_s,
                                hold_s: self.runtime.gravity.hold_s,
                                torque_curve,
                                torque_per_amp,
                                use_torque_units: effort_unit != "A",
                            }));
                        }
                    });
                }
                if let Some(model) = status.pending_model.or(active_model) {
                    ui.native
                        .text(format!(
                            "重力幅值 {:.3} {effort_unit} · 下垂零位 {:.1}°",
                            model.amplitude(),
                            model.zero_angle_rad().to_degrees()
                        ))
                        .text_size(12)
                        .muted();
                    if model.sample_count > 0 {
                        ui.native
                            .text(format!(
                                "sin {:.3} · cos {:.3} · 误差 {:.3} {effort_unit}",
                                model.sin_coeff, model.cos_coeff, model.fit_rms
                            ))
                            .text_size(11)
                            .muted();
                    }
                }
            },
        );

        ui.add_space(SPACE_SM);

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
                ui.horizontal(|ui| {
                    ui.native
                        .text("步骤 3 · 重力补偿")
                        .text_size(13)
                        .font_semibold();
                    ui.native.spacer();
                    if status.compensating {
                        ui.native
                            .text(format!("{:.3} {effort_unit}", status.current_effort))
                            .text_size(12)
                            .text_color(theme.success);
                    }
                });
                let mut live_changed = false;
                ui.horizontal(|ui| {
                    ui.native.text("速度阻尼").w(72).muted();
                    let damp_max = (self.runtime.gravity.damping * 2.0).clamp(2.0, 50.0);
                    live_changed |= ui
                        .native
                        .value_slider(&mut self.runtime.gravity.damping, 0.0..=50.0, 0.0..=damp_max)
                        .w_fill()
                        .h(34)
                        .decimals(3)
                        .trim_zeros()
                        .steppers_hidden()
                        .disabled(status.identifying)
                        .changed();
                    ui.native.text(damping_unit).w(64).text_size(11).muted();
                });
                w::Disclosure::new("高级参数")
                    .id_salt("gravity-advanced")
                    .default_open(false)
                    .show(ui, |ui| {
                        let coeff_span = self.runtime.gravity.max_effort.clamp(10.0, 500.0);
                        ui.horizontal(|ui| {
                            ui.native.text("sin 系数").w(72).muted();
                            live_changed |= ui
                                .native
                                .value_slider(
                                    &mut self.runtime.gravity.manual_sin,
                                    -500.0..=500.0,
                                    -coeff_span..=coeff_span,
                                )
                                .w_fill()
                                .h(32)
                                .decimals(4)
                                .trim_zeros()
                                .steppers_hidden()
                                .disabled(status.identifying)
                                .changed();
                            ui.native.text(effort_unit).w(40).muted();
                        });
                        ui.horizontal(|ui| {
                            ui.native.text("cos 系数").w(72).muted();
                            live_changed |= ui
                                .native
                                .value_slider(
                                    &mut self.runtime.gravity.manual_cos,
                                    -500.0..=500.0,
                                    -coeff_span..=coeff_span,
                                )
                                .w_fill()
                                .h(32)
                                .decimals(4)
                                .trim_zeros()
                                .steppers_hidden()
                                .disabled(status.identifying)
                                .changed();
                            ui.native.text(effort_unit).w(40).muted();
                        });
                        ui.horizontal(|ui| {
                            ui.native.text("输出限幅").w(72).muted();
                            let lim_max = (self.runtime.gravity.max_effort * 1.5).clamp(30.0, 500.0);
                            live_changed |= ui
                                .native
                                .value_slider(
                                    &mut self.runtime.gravity.max_effort,
                                    0.1..=500.0,
                                    0.1..=lim_max,
                                )
                                .w_fill()
                                .h(32)
                                .decimals(2)
                                .trim_zeros()
                                .steppers_hidden()
                                .disabled(status.identifying)
                                .changed();
                            ui.native.text(effort_unit).w(40).muted();
                        });
                    });
                if live_changed {
                    let updated = GravityModel {
                        sin_coeff: self.runtime.gravity.manual_sin,
                        cos_coeff: self.runtime.gravity.manual_cos,
                        bias: status.model.map_or(0.0, |m| m.bias),
                        fit_rms: status.model.map_or(0.0, |m| m.fit_rms),
                        sample_count: status.model.map_or(0, |m| m.sample_count),
                    };
                    if status.compensating && updated.is_valid() {
                        self.command(AppCommand::UpdateGravityCompensation(GravityCompConfig {
                            model: updated,
                            damping: self.runtime.gravity.damping,
                            max_effort: self.runtime.gravity.max_effort,
                            max_speed_rad_s: 8.0,
                        }));
                    } else if updated.is_valid() {
                        self.command(AppCommand::SetGravityModel(updated));
                    }
                }
                if !comp_supported {
                    ui.label(RichText::new("固件未启用 PD 或 CST 模式").size(SMALL_SIZE).color(warn(&ctx)));
                }
            },
        );

        ui.footer(|ui| {
            if status.compensating {
                if ui
                    .native
                    .button("停止重力补偿")
                    .w_fill()
                    .h(36)
                    .variant(crate::toolkit::ButtonVariant::Danger)
                    .clicked()
                {
                    self.command(AppCommand::StopGravity);
                }
            } else {
                let can_start = idle
                    && state == DeviceState::Ready
                    && comp_supported
                    && active_model.is_some();
                let hint = if active_model.is_none() {
                    "请先完成步骤 2 重力辨识"
                } else if state != DeviceState::Ready {
                    "请先完成校准并保持失能就绪状态"
                } else {
                    "基于 PD 模式开启任意位置悬浮单摆重力补偿"
                };
                if ui
                    .native
                    .button("开启重力补偿")
                    .w_fill()
                    .h(36)
                    .success()
                    .disabled(!can_start)
                    .tooltip(hint)
                    .clicked()
                    && let Some(model) = active_model
                {
                    self.command(AppCommand::StartGravityCompensation(GravityCompConfig {
                        model,
                        damping: self.runtime.gravity.damping,
                        max_effort: self.runtime.gravity.max_effort,
                        max_speed_rad_s: 8.0,
                    }));
                }
            }
        });
    }
}
