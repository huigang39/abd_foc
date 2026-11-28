use crate::{
    app::Workbench,
    navigation::OperationTab,
    theme::*,
    widgets::{self as w},
};
use eframe::egui::{self, Align2, FontId, Sense, vec2};
use rtcore::units::{DisplayUnits, PositionUnit, SpeedUnit};
use rtscope::Signal;

impl Workbench {
    pub(super) fn telemetry_panel(&mut self, ui: &mut egui::Ui) {
        let capabilities = self.snapshot.commissioning;
        let mut options = vec![(OperationTab::Telemetry, OperationTab::Telemetry.title())];
        if capabilities.actions().any(|action| action.is_calibration()) {
            options.push((OperationTab::Calibration, OperationTab::Calibration.title()));
        }
        if capabilities
            .actions()
            .any(|action| !action.is_calibration())
        {
            options.push((OperationTab::Zero, OperationTab::Zero.title()));
        }
        if !options.iter().any(|(tab, _)| *tab == self.operation_tab) {
            self.operation_tab = OperationTab::Telemetry;
        }
        let mut tab = self.operation_tab;
        if w::adaptive_segmented(ui, "telemetry-tab", &mut tab, &options) {
            self.operation_tab = tab;
        }
        ui.add_space(SPACE_SM);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match self.operation_tab {
                OperationTab::Telemetry => self.readouts(ui),
                OperationTab::Calibration => self.calibration_tab(ui),
                OperationTab::Zero => self.zero_tab(ui),
            });
    }

    pub(super) fn readouts(&mut self, ui: &mut egui::Ui) {
        let sample = self.telemetry();
        let signals = self.available_live_signals();
        for (bit, title, reading) in [
            (
                rtcore::temperature::MOTOR_FAULT,
                "电机",
                sample.motor_temperature_c,
            ),
            (
                rtcore::temperature::INVERTER_FAULT,
                "逆变器",
                sample.inverter_temperature_c,
            ),
        ] {
            if sample.temperature_protection & bit == 0 {
                continue;
            }
            match reading {
                None => {
                    ui.colored_label(
                        palette(ui.ctx()).warning,
                        format!("{title}温度反馈无效，输出保持关闭。"),
                    );
                }
                Some(value) if sample.temperature_warnings & bit != 0 => {
                    ui.colored_label(
                        palette(ui.ctx()).warning,
                        format!("{title}温度警告：{value:.1} °C"),
                    );
                }
                _ => {}
            }
        }
        if signals.is_empty() {
            ui.label("等待设备数据…");
            return;
        }
        let mut units = self.scope_view.units;
        for (commands, title) in [(false, "反馈"), (true, "指令")] {
            if !signals.iter().any(|signal| signal.is_command() == commands) {
                continue;
            }
            crate::widgets::Disclosure::new(title)
                .id_salt(("telemetry-group", commands))
                .default_open(!commands)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_XS;
                    for signal in signals
                        .iter()
                        .filter(|s| s.is_command() == commands)
                        .cloned()
                    {
                        let value = signal.display_value(&sample, units);
                        let text = if !value.is_finite() {
                            "未提供".into()
                        } else {
                            match signal {
                                Signal::CommandMode => match sample.command_mode {
                                    Some(9) => "CSV".into(),
                                    Some(-10) => "CST".into(),
                                    _ => format!("{value:.0}"),
                                },
                                Signal::CommandControlword => format!("0x{:04X}", value as u16),
                                Signal::CommandSequence => format!("{value:.0}"),
                                Signal::CommandLive => {
                                    if value != 0.0 {
                                        "有效".into()
                                    } else {
                                        "失效".into()
                                    }
                                }
                                _ => format!("{value:.3}"),
                            }
                        };
                        readout_row(ui, signal, &text, &mut units);
                    }
                });
            ui.add_space(8.0);
        }
        self.set_display_units(units);
    }
}

fn readout_row(ui: &mut egui::Ui, signal: Signal, value: &str, units: &mut DisplayUnits) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 80.0 - ui.spacing().item_spacing.x).max(80.0);
        let value_font = FontId::monospace(BODY_SIZE);
        let value_width = ui
            .painter()
            .layout_no_wrap(value.to_owned(), value_font.clone(), p.text)
            .size()
            .x;
        let label_width = ui
            .painter()
            .layout_no_wrap(
                signal.readout_label().into(),
                FontId::proportional(BODY_SIZE),
                p.muted,
            )
            .size()
            .x;
        let stacked = label_width + value_width + SPACE_MD > width;
        let (rect, response) = ui.allocate_exact_size(
            vec2(width, if stacked { 44.0 } else { COMPACT_HEIGHT }),
            Sense::drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Label,
                true,
                format!(
                    "{} {value} {}",
                    signal.readout_label(),
                    signal.display_unit(*units)
                ),
            )
        });
        if response.hovered() {
            ui.output_mut(|output| output.cursor_icon = egui::CursorIcon::Grab);
        }
        if response.dragged() {
            egui::DragAndDrop::set_payload(ui.ctx(), signal.clone());
        }
        if value == "未提供" {
            response.on_hover_text(match &signal {
                Signal::Position => "请检查出轴编码器并完成校准。",
                Signal::ElectromagneticTorque => {
                    "电机侧估算值，需要新版固件、有效电机参数和输出使能。"
                }
                Signal::LoadTorque => "请检查转矩传感器及其通信配置。",
                Signal::InverterTemperature | Signal::MotorTemperature => {
                    "请检查温度传感器和采样配置。"
                }
                s if s.is_command() => "设备未回传此指令；EtherCAT 可在设备设置中映射输入对象。",
                _ => "设备未提供有效数据。",
            });
        }
        let painter = ui.painter();
        painter.text(
            if stacked {
                rect.left_top()
            } else {
                rect.left_center()
            },
            if stacked {
                Align2::LEFT_TOP
            } else {
                Align2::LEFT_CENTER
            },
            signal.readout_label(),
            FontId::proportional(BODY_SIZE),
            p.muted,
        );
        let value_galley = painter.layout_no_wrap(
            value.to_owned(),
            value_font,
            if value == "—" || value == "未提供" {
                p.muted
            } else {
                p.text
            },
        );
        let value_pos = egui::pos2(
            rect.right() - value_galley.size().x,
            if stacked {
                rect.bottom() - value_galley.size().y
            } else {
                rect.center().y - value_galley.size().y * 0.5
            },
        );
        painter.galley(value_pos, value_galley, p.text);
        match signal {
            Signal::MotorSpeed | Signal::SpeedTarget => speed_unit(ui, signal, &mut units.speed),
            Signal::Position => {
                egui::ComboBox::from_id_salt(("position-unit", signal))
                    .width(72.0)
                    .selected_text(units.position.label())
                    .show_ui(ui, |ui| {
                        for unit in PositionUnit::ALL {
                            ui.selectable_value(&mut units.position, unit, unit.label());
                        }
                    });
            }
            _ => {
                ui.add_sized(
                    [80.0, COMPACT_HEIGHT],
                    egui::Label::new(egui::RichText::new(signal.unit()).size(12.0).color(p.muted)),
                );
            }
        }
    });
}

pub(super) fn speed_unit(ui: &mut egui::Ui, id: impl std::hash::Hash, selected: &mut SpeedUnit) {
    egui::ComboBox::from_id_salt(("speed-unit", id))
        .width(72.0)
        .selected_text(selected.label())
        .show_ui(ui, |ui| {
            for unit in SpeedUnit::ALL {
                ui.selectable_value(selected, unit, unit.label());
            }
        });
}
