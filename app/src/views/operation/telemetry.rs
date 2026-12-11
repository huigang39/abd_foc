use crate::gui;
use crate::{
    app::Workbench,
    navigation::OperationTab,
    theme::*,
    widgets::{self as w},
};
use abd_core::units::{DisplayUnits, PositionUnit, SpeedUnit};
use abd_core::scope::Signal;

impl Workbench {
    pub(super) fn operation_tabs(&mut self, ui: &mut gui::Ui) {
        let capabilities = self.runtime.snapshot.commissioning;
        let mut options = vec![(OperationTab::Telemetry, "运动")];
        if capabilities.actions().next().is_some()
            || self.runtime.snapshot.calibration_restore_available
            || self.runtime.snapshot.calibration_backup.is_some()
        {
            options.push((OperationTab::Calibration, OperationTab::Calibration.title()));
        }
        if self
            .runtime
            .snapshot
            .control_modes
            .supports(abd_core::ControlMode::Current)
        {
            options.push((OperationTab::Gravity, OperationTab::Gravity.title()));
        }
        if self.runtime.snapshot.sound_supported {
            options.push((OperationTab::Sound, "MIDI"));
        }
        if !options.iter().any(|(tab, _)| *tab == self.operation_tab) {
            self.operation_tab = OperationTab::Telemetry;
        }
        let theme = ui.native.theme();
        ui.container(crate::toolkit::Style::column().w_fill().p(6).bg(theme.surface)
            .border(1, theme.border).rounded(8), false, |ui| {
            let mut tab = self.operation_tab;
            if w::segmented_fill(ui, &mut tab, &options) {
                self.operation_tab = tab;
            }
        });
    }

    pub(super) fn operation_panel(&mut self, ui: &mut gui::Ui) {
        match self.operation_tab {
            OperationTab::Telemetry => self.control_panel(ui, &ui.ctx().clone()),
            OperationTab::Calibration => self.calibration_tab(ui),
            OperationTab::Gravity => self.gravity_panel(ui),
            OperationTab::Sound => self.sound_panel(ui),
        }
    }

    pub(super) fn readout_tabs(&mut self, ui: &mut gui::Ui) {
        let theme = ui.native.theme();
        ui.container(
            crate::toolkit::Style::column()
                .w_fill()
                .p(6)
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
            false,
            |ui| {
                w::segmented_fill(
                    ui,
                    &mut self.scope.view.readout_commands,
                    &[(false, "TxPDO 反馈"), (true, "RxPDO 指令")],
                );
            },
        );
    }

    pub(super) fn readouts(&mut self, ui: &mut gui::Ui) {
        
        
        let bridged_view = !self.native_sampling() && self.gui_bridge_has_session();
        let sample = if self.sampling() {
            self.telemetry()
        } else {
            self.visible_samples().back().cloned().unwrap_or_default()
        };
        let mut signals = if bridged_view {
            self.runtime.gui_bridge.signals()
        } else if self.sampling() {
            self.available_live_signals()
        } else {
            Signal::ALL
                .into_iter()
                .filter(|signal| signal.value(&sample).is_finite())
                .collect()
        };
        if !bridged_view && sample.session != 0 {
            for signal in [
                Signal::Position,
                Signal::PositionTarget,
                Signal::SpeedTarget,
                Signal::TorqueTarget,
                Signal::CurrentTarget,
            ] {
                if !signals.contains(&signal) {
                    signals.push(signal);
                }
            }
        }
        signals.sort_by_key(|signal| match signal {
            Signal::Position | Signal::PositionTarget => 0,
            Signal::MotorSpeed | Signal::SpeedTarget => 1,
            Signal::QCurrent | Signal::TorqueTarget => 2,
            Signal::CurrentTarget => 3,
            Signal::LoadTorque => 3,
            Signal::ElectromagneticTorque => 4,
            Signal::BusVoltage => 5,
            Signal::InverterTemperature => 6,
            Signal::MotorTemperature => 7,
            Signal::CommandMode => 5,
            Signal::CommandControlword => 6,
            Signal::CommandSequence => 7,
            Signal::CommandLive => 8,
            _ => 4,
        });
        if signals.contains(&Signal::LoadTorque) {
            signals.retain(|signal| *signal != Signal::ElectromagneticTorque);
            let load = signals
                .iter()
                .position(|signal| *signal == Signal::LoadTorque)
                .unwrap();
            signals.insert(load + 1, Signal::ElectromagneticTorque);
        }
        for (bit, title, reading) in [
            (
                abd_core::temperature::MOTOR_FAULT,
                "电机",
                sample.motor_temperature_c,
            ),
            (
                abd_core::temperature::INVERTER_FAULT,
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
                        format!("{title}温度反馈无效, 输出保持关闭"),
                    );
                }
                Some(value) if sample.temperature_warnings & bit != 0 => {
                    ui.colored_label(
                        palette(ui.ctx()).warning,
                        format!("{title}温度警告: {value:.1} °C"),
                    );
                }
                _ => {}
            }
        }
        if signals.is_empty() {
            super::empty_state(ui, "无数据");
            return;
        }
        let mut units = self.scope.view.units;
        let sampling = self.sampling();
        let disk = !sampling && self.scope.history.use_disk;
        self.scope.view.readout_mean.update(self.scope.buffer.samples());
        if disk {
            self.scope.view.readout_history_mean.update(&self.scope.history.samples);
        }
        self.scope
            .view
            .readout_snapshot_mean
            .update(&std::collections::VecDeque::from([sample.clone()]));
        let indexed = sampling || !self.scope.history.use_disk;
        
        if indexed && self.scope.history.opened.is_some() {
            self.scope
                .view
                .readout_envelopes
                .update(self.scope.buffer.samples(), &signals);
        }
        let frozen = !sampling && !self.scope.history.use_disk && self.scope.frozen.is_some();
        if frozen && self.scope.history.opened.is_some() {
            self.scope
                .view
                .frozen_readout_envelopes
                .update(self.scope.frozen.as_deref().unwrap(), &signals);
        }
        
        
        let show_commands = self.scope.view.readout_commands;
        let filtered: Vec<_> = if bridged_view {
            signals.clone()
        } else {
            signals
                .iter()
                .filter(|s| s.is_command() == show_commands)
                .cloned()
                .collect()
        };
        if filtered.is_empty() {
            super::empty_state(ui, "无数据");
        } else {
            for signal in filtered {
                let latest = signal.display_value(&sample, units);
                let value = if matches!(
                    signal,
                    Signal::CommandMode | Signal::CommandControlword | Signal::CommandLive
                ) || !latest.is_finite()
                {
                    latest
                } else {
                    let mut average = if disk {
                        self.scope.view.readout_history_mean.value(&signal)
                    } else if frozen {
                        self.scope
                            .view
                            .frozen_readout
                            .map_or(f64::NAN, |values| values.value(&signal))
                    } else {
                        self.scope.view.readout_mean.value(&signal)
                    };
                    if !average.is_finite() {
                        average = self.scope.view.readout_snapshot_mean.value(&signal);
                    }
                    let average = average * signal.display_scale(units);
                    if average.is_finite() { average } else { latest }
                };
                let wrapped = signal == Signal::Position && self.scope.view.position_single_turn;
                let period = units.position.from_radians(std::f64::consts::TAU);
                let value = if wrapped { value.rem_euclid(period) } else { value };
                let text = if !value.is_finite() {
                    "---".into()
                } else {
                    match signal {
                        Signal::CommandMode => sample
                            .command_mode
                            .and_then(abd_core::ControlMode::from_code)
                            .map(|mode| mode.label().to_owned())
                            .unwrap_or_else(|| format!("{value:.0}")),

                        Signal::CommandControlword => format!("0X{:04X}", value as u16),
                        Signal::CommandSequence => format!("{value:.0}"),
                        Signal::CommandLive => {
                            if value != 0.0 {
                                "TRUE".into()
                            } else {
                                "FALSE".into()
                            }
                        }
                        _ => format!("{value:.3}"),
                    }
                };
                let samples = if self.sampling() {
                    self.scope.buffer.samples()
                } else {
                    self.visible_samples()
                };
                let range = 0..samples.len();
                let budget = (ui.available_width() as usize * 2).clamp(192, 1024);
                let points = if self.scope.history.opened.is_none() {
                    self.scope.buffer.overview(&signal, budget)
                } else if indexed {
                    let cache = if frozen {
                        &self.scope.view.frozen_readout_envelopes
                    } else {
                        &self.scope.view.readout_envelopes
                    };
                    cache.envelope(samples, &signal, range, budget)
                } else {
                    abd_core::scope::analysis::envelope_in(samples, signal.clone(), range, budget)
                }
                .into_iter()
                .map(|v| [v[0], v[1] * signal.display_scale(units)])
                .collect::<Vec<_>>();
                let color = gui::color(self.scope.view.color(ui.ctx(), &signal));
                let custom_unit = self
                    .runtime
                    .gui_bridge
                    .unit_for(&signal)
                    .map(str::to_owned);
                let previous_wrap = self.scope.view.position_single_turn;
                if readout_row(
                    ui,
                    signal.clone(),
                    &text,
                    custom_unit.as_deref(),
                    &mut units,
                    &mut self.scope.view.position_single_turn,
                    color,
                    &points,
                ) {
                    self.add_scope_signal(signal, None, false);
                }
                if previous_wrap != self.scope.view.position_single_turn
                    && let Err(error) =
                        crate::store::save_position_single_turn(self.scope.view.position_single_turn)
                    {
                        self.scope.view.style_error = Some(error);
                    }
            }
        }
        self.set_display_units(units);
        
    }
}

fn readout_row(
    ui: &mut gui::Ui,
    signal: Signal,
    value: &str,
    custom_unit: Option<&str>,
    units: &mut DisplayUnits,
    position_single_turn: &mut bool,
    color: crate::toolkit::Color,
    points: &[[f64; 2]],
) -> bool {
    let theme = ui.native.theme();
    ui.push_id(signal.style_key(), |ui| {
        ui.container(
            crate::toolkit::Style::column()
                .w_fill()
                .p(6)
                .gap(4)
                .bg(theme.surface)
                .border(1., theme.border)
                .rounded(7),
            false,
            |ui| {
                ui.horizontal(|ui| {
                    ui.native
                        .text(signal.readout_label())
                        .text_size(12)
                        .truncate()
                        .w_fill();
                    if signal == Signal::Position {
                        ui.native.toggle(position_single_turn, "单圈").text_size(11).h(20);
                    }
                    match signal {
                        Signal::MotorSpeed | Signal::SpeedTarget => {
                            readout_unit(
                                ui,
                                &mut units.speed,
                                &SpeedUnit::ALL.map(|v| (v, v.label())),
                            );
                        }
                        Signal::Position
                        | Signal::PositionTarget
                        | Signal::MotorPosition
                        | Signal::ElectricalAngle => readout_unit(
                            ui,
                            &mut units.position,
                            &PositionUnit::ALL.map(|v| (v, v.label())),
                        ),
                        _ => {
                            let unit_txt = custom_unit.unwrap_or_else(|| signal.unit());
                            ui.native.text(unit_txt).text_size(11).muted();
                        }
                    }
                });
                let native = ui
                    .native
                    .canvas(crate::toolkit::Sizing::FILL, 36)
                    .focusable()
                    .aria_label(format!("{} {value}", signal.readout_label()))
                    .paint(|p| {
                        let (width, height) = p.size();
                        let tile = (width * 0.44).clamp(76., 144.).min(width * 0.6);
                        let digital = value
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
                        let size = if digital {
                            let maximum = 21.0_f32;
                            maximum.min(
                                (tile - 16.) / p.measure(crate::toolkit::Font::digital(1.0), value).max(1.0),
                            )
                        } else {
                            18.0_f32
                                .min((tile - 12.) / (value.chars().count().max(1) as f32 * 0.65))
                        };
                        let font = if digital {
                            crate::toolkit::Font::digital(size)
                        } else {
                            crate::toolkit::Font::ui(size)
                        };
                        p.rounded(
                            crate::toolkit::Rect::new(0., 0., tile, height),
                            5.,
                            color.mix(theme.surface, if theme.is_dark() { 0.7 } else { 0.72 }),
                        );
                        p.text(
                            font,
                            (
                                (tile - p.measure(font, value)) * 0.5,
                                (height - font.size * 1.25) * 0.5,
                            ),
                            value,
                            theme.foreground,
                        );
                        let left = tile + 8.;
                        let graph = crate::toolkit::Rect::new(left, 2., (width - left).max(1.), height - 4.);
                        p.rounded(graph, 3., theme.background);
                        let period = units.position.from_radians(std::f64::consts::TAU);
                        let wrapped = signal == Signal::Position && *position_single_turn;
                        let wrapped_points;
                        let points = if wrapped {
                            wrapped_points = points.iter().map(|p| [p[0], p[1].rem_euclid(period)]).collect::<Vec<_>>();
                            wrapped_points.as_slice()
                        } else { points };
                        let finite = points
                            .iter()
                            .filter(|p| p[1].is_finite())
                            .collect::<Vec<_>>();
                        if let (Some(first), Some(last)) = (finite.first(), finite.last()) {
                            let low = finite.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
                            let high = finite
                                .iter()
                                .map(|v| v[1])
                                .fold(f64::NEG_INFINITY, f64::max);
                            let minimum = match signal {
                                Signal::Position => 0.02,
                                Signal::MotorSpeed | Signal::SpeedTarget => 1.0,
                                Signal::QCurrent | Signal::CurrentTarget => 0.2,
                                Signal::LoadTorque | Signal::ElectromagneticTorque => 0.5,
                                Signal::BusVoltage
                                | Signal::MotorTemperature
                                | Signal::InverterTemperature => 1.0,
                                _ => 1.0,
                            } * signal.display_scale(*units);
                            let span = if wrapped { period } else { ((high - low) * 1.12).max(minimum).max(1e-6) };
                            let low = if wrapped { 0. } else { (high + low - span) * 0.5 };
                            let time = (last[0] - first[0]).max(1e-9);
                            let project = |point: &[f64; 2]| {
                                (
                                    graph.x
                                        + 2.
                                        + ((point[0] - first[0]) / time) as f32
                                            * (graph.w - 4.).max(1.),
                                    graph.y + graph.h
                                        - 4.
                                        - ((point[1] - low) / span) as f32 * (graph.h - 8.),
                                )
                            };
                            for pair in finite.windows(2) {
                                p.line(project(pair[0]), project(pair[1]), 1.2, color);
                            }
                        } else {
                            p.line(
                                (graph.x + 4., height * 0.5),
                                (width - 4., height * 0.5),
                                1.,
                                theme.border,
                            );
                        }
                    });
                let response = gui::Response::new(native, ui.ctx());
                gui::drag::source(ui, &response, signal.clone());
                ui.tooltip(
                    &response,
                    if value == "---" {
                        "数据无效"
                    } else {
                        "拖到示波器, 或双击添加通道"
                    },
                );
                response.double_clicked()
            },
        )
        .inner
    })
    .inner
}
fn readout_unit<T: Copy + PartialEq>(ui: &mut gui::Ui, current: &mut T, options: &[(T, &str)]) {
    let label = options
        .iter()
        .find(|(v, _)| *v == *current)
        .map_or("", |(_, s)| *s);
    let btn_w = (w::unit_text_px(label) + 38.0).max(88.0);
    let r = ui
        .native
        .button(label)
        .icon(crate::toolkit::IconName::ChevronDown)
        .icon_trailing()
        .ghost()
        .h(22)
        .w(btn_w)
        .text_size(11)
        .response();
    let search_id = r.id;
    let max_list_h = (ui.native.window_size().1 - 104.0).clamp(120.0, 260.0);
    ui.native
        .dropdown_menu(&r)
        .w(156)
        .align(crate::toolkit::Align::End)
        .children(|native| {
            let mut query = native.state.searches.get(&search_id).cloned().unwrap_or_default();
            native.text_input(&mut query).placeholder("搜索...").w_fill();
            native.state.searches.insert(search_id, query.clone());
            let filter = query.trim().to_lowercase();
            native.scroll().w_fill().max_h(max_list_h).gap(2).children(|native| {
                for (value, label) in options {
                    if !filter.is_empty() && !label.to_lowercase().contains(&filter) {
                        continue;
                    }
                    if native
                        .menu_item(label)
                        .selected(*value == *current)
                        .clicked()
                    {
                        *current = *value;
                    }
                }
            });
        });
}

pub(super) fn speed_unit(ui: &mut gui::Ui, id: impl std::hash::Hash, selected: &mut SpeedUnit) {
    gui::ComboBox::from_id_salt(("speed-unit", id))
        .width(104.0)
        .popup_width(168.0)
        .selected_text(selected.label())
        .show_ui(ui, |ui| {
            for unit in SpeedUnit::ALL {
                ui.selectable_value(selected, unit, unit.label());
            }
        });
}

pub(super) fn position_unit(
    ui: &mut gui::Ui,
    id: impl std::hash::Hash,
    selected: &mut PositionUnit,
) {
    w::combo(("position-unit", id))
        .width(104.0)
        .popup_width(168.0)
        .selected_text(selected.label())
        .show_ui(ui, |ui| {
            for unit in PositionUnit::ALL {
                ui.selectable_value(selected, unit, unit.label());
            }
        });
}


