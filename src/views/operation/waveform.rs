use crate::gui::{self, RichText};
use crate::{
    app::Workbench,
    theme::*,
    widgets::{self as w, Tone},
};
use abd_core::{
    AppCommand, ControlMode, DeviceState,
    waveform::{Config, Finish, Length, Shape},
};

fn number(ui: &mut gui::Ui, label: &str, value: &mut f64, unit: &str, step: f64) {
    w::field(ui, label, |ui| {
        ui.horizontal(|ui| {
            ui.native.number_input(value, -1e12..=1e12).w_fill().step(step).steppers_hidden().trim_zeros();
            ui.native.text(unit).muted().w(72);
        });
    });
}

fn scaled(ui: &mut gui::Ui, label: &str, value: &mut f64, scale: f64, unit: &str) {
    let mut display = *value * scale;
    number(ui, label, &mut display, unit, 0.01);
    if (display - *value * scale).abs() > f64::EPSILON {
        *value = display / scale;
    }
}

#[derive(Default)]
struct PanelAction {
    settings: bool,
    start: bool,
    stop: bool,
}

impl Workbench {
    pub(super) fn waveform_panel(&mut self, ui: &mut gui::Ui, _ctx: &gui::Context) {
        let mode = self.runtime.settings.mode;
        let active = self.runtime.snapshot.waveform.as_ref();
        let config = active
            .map(|status| status.config.clone())
            .unwrap_or_else(|| self.runtime.waveform.config_mut(mode).clone());
        let (scale, unit) = display_units(
            mode,
            self.scope.view.units,
            self.runtime.snapshot.control_modes,
        );
        let action = compact_panel(
            ui,
            &config,
            active,
            scale,
            unit,
            self.runtime.snapshot.state == DeviceState::Enabled
                && !self.runtime.snapshot.parameters.writing,
        );
        self.runtime.waveform.settings_open |= action.settings;
        if action.stop {
            self.command(AppCommand::StopWaveform);
            self.runtime.target = 0.0;
        } else if action.start {
            self.command(AppCommand::StartWaveform(config));
        }
    }

    pub(crate) fn waveform_settings_window(&mut self, ui: &mut gui::Ui) {
        let context = ui.ctx().clone();
        let ctx = &context;
        if !self.runtime.waveform.settings_open {
            return;
        }
        let mode = self.runtime.settings.mode;
        let active = self.runtime.snapshot.waveform.clone();
        let mut config = active
            .as_ref()
            .map(|status| status.config.clone())
            .unwrap_or_else(|| self.runtime.waveform.config_mut(mode).clone());
        let mut units = self.scope.view.units;
        let dismissed = w::dialog(
            ui,
            "command-generator-settings",
            "波形设置",
            720.0,
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if mode.speed_target() {
                            "速度指令"
                        } else if mode.position_target() {
                            "位置指令"
                        } else {
                            "CST / PD 指令"
                        })
                        .font(heading_font(SUBHEADING_SIZE)),
                    );
                    if mode.speed_target() {
                        super::telemetry::speed_unit(ui, "generator-settings", &mut units.speed);
                    } else if mode.position_target() {
                        super::telemetry::position_unit(
                            ui,
                            "generator-settings",
                            &mut units.position,
                        );
                    } else {
                        ui.label(display_units(mode, units, self.runtime.snapshot.control_modes).1);
                    }
                });
                ui.add_space(SPACE_SM);
                let (scale, unit) = display_units(mode, units, self.runtime.snapshot.control_modes);
                settings_form(ui, &mut config, scale, unit, active.is_none());
                if let Err(message) = config.validate() {
                    w::note(ui, &message, error(ctx));
                } else {
                    ui.add_space(SPACE_SM);
                    preview(ui, &config, scale, unit);
                    ui.label(
                        RichText::new(format!(
                            "范围 {:.3}～{:.3} {unit}",
                            (config.offset - config.amplitude) * scale,
                            (config.offset + config.amplitude) * scale
                        ))
                        .size(SMALL_SIZE)
                        .color(muted(ctx)),
                    );
                }
                if let Some(status) = &active {
                    ui.label(
                        RichText::new(format!(
                            "运行中 · 实际指令更新 {:.0} Hz",
                            status.actual_update_hz
                        ))
                        .color(accent(ctx)),
                    );

                }

            },
        );
        self.runtime.waveform.settings_open = !dismissed;
        if active.is_none() {
            *self.runtime.waveform.config_mut(mode) = config;
        }
        self.set_display_units(units);
    }
}

fn display_units(
    mode: ControlMode,
    units: abd_core::units::DisplayUnits,
    modes: abd_core::ControlModes,
) -> (f64, &'static str) {
    if mode.speed_target() {
        (units.speed.scale(), units.speed.label())
    } else if mode.position_target() {
        (units.position.scale(), units.position.label())
    } else {
        (1.0, modes.effort_unit())
    }
}

fn compact_panel(
    ui: &mut gui::Ui,
    config: &Config,
    active: Option<&abd_core::waveform::Status>,
    scale: f64,
    unit: &str,
    can_start: bool,
) -> PanelAction {
    let mut action = PanelAction::default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(config.shape.label()).font(heading_font(SUBHEADING_SIZE)));
        ui.horizontal_actions(|ui| {
            action.settings = w::small(ui, "波形设置", Tone::Secondary).clicked();
        });
    });
    let label = format!(
        "幅值 {:.3} {unit} · 偏置 {:.3} {unit}",
        config.amplitude * scale,
        config.offset * scale
    );
    ui.add(
        gui::Label::new(
            RichText::new(&label)
                .size(SMALL_SIZE)
                .color(muted(ui.ctx())),
        )
        .truncate(),
    )
    .on_hover_text(label);
    let frequency = if config.shape.is_sweep() {
        format!("{:.2} → {:.2} Hz", config.frequency_hz, config.sweep_end_hz)
    } else {
        format!("{:.2} Hz", config.frequency_hz)
    };
    let length = match config.length {
        Length::Continuous => "连续".into(),
        Length::Duration => format!("{:.2} s", config.duration_s),
        Length::Cycles => format!(
            "{} {}",
            config.cycles,
            if config.shape.is_sweep() {
                "次扫频"
            } else {
                "周期"
            }
        ),
    };
    let label = format!("{frequency} · {length}");
    ui.add(
        gui::Label::new(
            RichText::new(&label)
                .size(SMALL_SIZE)
                .color(muted(ui.ctx())),
        )
        .truncate(),
    )
    .on_hover_text(label);
    let validation = config.validate();
    if let Some(status) = active {
        let label = format!(
            "{} · {:.2} s · {:.3} {unit}",
            if status.elapsed_s < status.config.delay_s {
                "等待启动"
            } else {
                "运行中"
            },
            status.elapsed_s,
            status.value * scale
        );
        ui.add(gui::Label::new(RichText::new(&label).color(accent(ui.ctx()))).truncate())
            .on_hover_text(format!(
                "{label}\n实际指令更新 {:.0} Hz",
                status.actual_update_hz
            ));
        action.stop = w::block(ui, "停止并归零", Tone::Secondary).clicked();
    } else {
        if let Err(message) = &validation {
            ui.colored_label(error(ui.ctx()), "参数无效，请打开设置")
                .on_hover_text(message);
        }
        ui.add_enabled_ui(validation.is_ok() && can_start, |ui| {
            action.start = w::block(ui, "启动波形", Tone::Primary).clicked();
        })
        .response
        .on_disabled_hover_text("参数有效且设备使能后，可以启动波形。");
    }
    action
}

fn settings_form(ui: &mut gui::Ui, config: &mut Config, scale: f64, unit: &str, editable: bool) {
    ui.add_enabled_ui(editable, |ui| {
        w::combo("waveform-shape")
            .width(ui.available_width())
            .selected_text(config.shape.label())
            .show_ui(ui, |ui| {
                for shape in Shape::ALL {
                    ui.selectable_value(&mut config.shape, shape, shape.label());
                }
            });
        ui.vertical(|ui| {
            scaled(ui, "幅值（峰值）", &mut config.amplitude, scale, unit);
            scaled(ui, "偏置", &mut config.offset, scale, unit);
        });
        number(
            ui,
            if config.shape.is_sweep() {
                "起始频率"
            } else {
                "频率"
            },
            &mut config.frequency_hz,
            "Hz",
            0.01,
        );
        if config.shape.is_sweep() {
            ui.vertical(|ui| {
                number(ui, "终止频率", &mut config.sweep_end_hz, "Hz", 0.01);
                number(ui, "单次扫频", &mut config.sweep_s, "s", 0.1);
            });
        }
        ui.add_space(SPACE_XS);
        w::field(ui, "运行长度", |ui| {
            w::combo("waveform-length")
                .selected_text(match config.length {
                    Length::Continuous => "连续",
                    Length::Duration => "指定时长",
                    Length::Cycles => "指定次数",
                })
                .show_ui(ui, |ui| {
                    for (length, label) in [
                        (Length::Continuous, "连续"),
                        (Length::Duration, "指定时长"),
                        (Length::Cycles, "指定次数"),
                    ] {
                        ui.selectable_value(&mut config.length, length, label);
                    }
                });
        });
        match config.length {
            Length::Duration => number(ui, "持续时间", &mut config.duration_s, "s", 0.1),
            Length::Cycles => {
                ui.label(
                    RichText::new(if config.shape.is_sweep() {
                        "扫频次数"
                    } else {
                        "周期数"
                    })
                    .size(SMALL_SIZE)
                    .color(muted(ui.ctx())),
                );
                ui.add(w::input(
                    gui::DragValue::new(&mut config.cycles).range(1..=1_000_000),
                ));
            }
            Length::Continuous => {}
        }
        w::Disclosure::new("高级设置")
            .id_salt("waveform-advanced")
            .show(ui, |ui| advanced(ui, config));
    });
}

fn preview(ui: &mut gui::Ui, config: &Config, scale: f64, unit: &str) {
    let end = config.delay_s
        + config
            .active_duration()
            .unwrap_or(2.0 * config.period_s())
            .min(2.0 * config.period_s());
    let end = end.max(0.001);
    let highest = if config.shape.is_sweep() {
        config.frequency_hz.max(config.sweep_end_hz)
    } else {
        config.frequency_hz
    };
    let count = ((end * highest * 32.0) as usize).clamp(256, 8192);
    let points: Vec<[f64; 2]> = (0..=count)
        .map(|i| {
            let time = end * i as f64 / count as f64;
            let value = config.value_at(time).unwrap_or_else(|| {
                if config.finish == Finish::Hold {
                    config.value_at((time - 1e-9).max(0.0)).unwrap_or(0.0)
                } else {
                    0.0
                }
            });
            [time, value * scale]
        })
        .collect();
    super::scope::plots::preview(ui, points, unit, 125.0);
}

fn advanced(ui: &mut gui::Ui, config: &mut Config) {
    number(ui, "相位", &mut config.phase_deg, "°", 1.0);
    if matches!(
        config.shape,
        Shape::Square | Shape::Triangle | Shape::Trapezoid
    ) {
        scaled(
            ui,
            if config.shape == Shape::Triangle {
                "上升段占比"
            } else {
                "占空比"
            },
            &mut config.duty,
            100.0,
            "%",
        );
    }
    if config.shape == Shape::Trapezoid {
        scaled(ui, "单段斜坡占比", &mut config.edge_fraction, 100.0, "%");
    }
    ui.checkbox(&mut config.invert, "反相");
    number(ui, "启动延时", &mut config.delay_s, "s", 0.1);
    number(ui, "渐入 / 渐出", &mut config.ramp_s, "s", 0.05);
    ui.horizontal(|ui| {
        ui.label("更新频率");
        ui.add(w::input(
            gui::DragValue::new(&mut config.update_hz)
                .range(20..=1000)
                .suffix(" Hz"),
        ));
    })
    .response
    .on_hover_text("请求的指令更新频率；实际频率取决于通信速度，可在运行时查看。");
    ui.horizontal(|ui| {
        ui.label("结束动作");
        w::combo("waveform-finish")
            .selected_text(config.finish.label())
            .show_ui(ui, |ui| {
                for action in [Finish::Zero, Finish::Hold, Finish::Disable] {
                    ui.selectable_value(&mut config.finish, action, action.label());
                }
            });
    });
}


