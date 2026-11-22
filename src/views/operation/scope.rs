use crate::{app::Workbench, navigation::OperationPanel, theme::*};
use eframe::egui::{self, RichText, vec2};
use egui_plot::{Line, Plot, PlotPoints};
use rtcore::*;
use rtscope::Signal;

impl Workbench {
    pub(super) fn operation_scope(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let samples = self.visible_samples();
        ui.push_id("scope-content", |ui| {
            let drop_area = ui.available_rect_before_wrap();
            let signals = self.scope_signals.items().to_vec();
            if signals.is_empty() {
                self.scope_empty(ui, ui.available_height(), true);
            } else if samples.is_empty() {
                self.scope_empty(ui, ui.available_height(), false);
            } else {
                let groups = self.scope_signals.groups();
                let stats_height = 24.0 + 20.0 * signals.len() as f32;
                let plot_height =
                    ((ui.available_height() - stats_height) / groups.len() as f32).max(84.0);
                for group in &groups {
                    self.scope_plot(ui, &samples, group, plot_height);
                }
            }
            if self.spectrum_open {
                self.spectrum_plots(ui, &samples);
            }
            self.scope_drop_zone(ui, ctx, drop_area);
            if !signals.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(rtcore::tr!("scope.samples", samples = samples.len()))
                            .monospace()
                            .color(muted(ui.ctx())),
                    );
                    for signal in &signals {
                        let stats = rtscope::statistics(samples.iter().map(|s| signal.value(s)));
                        let rms = if stats.count == 0 {
                            "—".into()
                        } else {
                            format!("{:.3}", stats.rms)
                        };
                        let peak = if stats.count == 0 {
                            "—".into()
                        } else {
                            format!("{:.3}", stats.peak_to_peak)
                        };
                        ui.label(
                            RichText::new(rtcore::tr!(
                                "scope.signal_statistics",
                                label = signal.label(),
                                rms = rms,
                                peak = peak,
                                unit = signal.unit()
                            ))
                            .monospace()
                            .color(muted(ui.ctx())),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(self.spectrum_open, rtcore::tr!("operation.spectrum"))
                            .clicked()
                        {
                            self.spectrum_open = !self.spectrum_open;
                        }
                        if ui
                            .add_enabled(
                                !samples.is_empty() && !self.busy,
                                egui::Button::new(rtcore::tr!("operation.export_csv")),
                            )
                            .clicked()
                        {
                            self.export_csv(ctx);
                        }
                    });
                });
            }
        });
    }

    fn scope_drop_zone(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, area: egui::Rect) {
        let pointer = ctx.pointer_latest_pos().unwrap_or(egui::Pos2::ZERO);
        let over = area.contains(pointer);
        let dragging = egui::DragAndDrop::has_payload_of_type::<Signal>(ctx);
        if dragging
            && over
            && ctx.input(|i| i.pointer.any_released())
            && let Some(signal) = egui::DragAndDrop::take_payload::<Signal>(ctx)
        {
            self.scope_signals.add(*signal);
        }
        if dragging && over {
            ui.painter().rect_stroke(
                area,
                6.0,
                egui::Stroke::new(2.0_f32, accent(ui.ctx())),
                egui::StrokeKind::Middle,
            );
        }
    }

    fn scope_empty(&mut self, ui: &mut egui::Ui, height: f32, drag_hint: bool) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4, SCOPE_BG);
        let grid = rect.shrink(16.0);
        for i in 1..10 {
            let x = egui::lerp(grid.x_range(), i as f32 / 10.0);
            ui.painter().line_segment(
                [egui::pos2(x, grid.top()), egui::pos2(x, grid.bottom())],
                egui::Stroke::new(1.0_f32, SCOPE_GRID),
            );
        }
        for i in 1..6 {
            let y = egui::lerp(grid.y_range(), i as f32 / 6.0);
            ui.painter().line_segment(
                [egui::pos2(grid.left(), y), egui::pos2(grid.right(), y)],
                egui::Stroke::new(1.0_f32, SCOPE_GRID),
            );
        }
        if !drag_hint {
            let button = egui::Rect::from_center_size(rect.center(), vec2(180.0, CONTROL_HEIGHT));
            if ui
                .put(
                    button,
                    egui::Button::new(
                        RichText::new(rtcore::tr!("operation.connect_to_view_waveform"))
                            .color(SCOPE_TEXT),
                    )
                    .fill(SCOPE_BG)
                    .stroke(egui::Stroke::new(1.0_f32, SCOPE_GRID)),
                )
                .clicked()
            {
                self.operation_panel = Some(OperationPanel::Connection);
            }
        }
        ui.advance_cursor_after_rect(rect);
    }

    fn scope_plot(&self, ui: &mut egui::Ui, samples: &[Sample], group: &[Signal], height: f32) {
        let unit = group[0].unit();
        egui::Frame::new()
            .fill(SCOPE_BG)
            .corner_radius(4)
            .inner_margin(8)
            .show(ui, |ui| {
                let mut visuals = ui.ctx().style_of(egui::Theme::Dark).visuals.clone();
                visuals.override_text_color = Some(SCOPE_TEXT);
                visuals.extreme_bg_color = SCOPE_BG;
                visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, SCOPE_GRID);
                visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, SCOPE_TEXT);
                ui.style_mut().visuals = visuals;
                let y_axis = match unit {
                    "rpm" => rtcore::tr!("operation.speed_axis"),
                    "A" => rtcore::tr!("operation.current_axis"),
                    _ => rtcore::tr!("operation.voltage_axis"),
                };
                Plot::new(format!("operation-scope-{unit}"))
                    .height((height - 16.0).max(84.0))
                    .include_y(0.0)
                    .grid_spacing(egui::emath::Rangef::new(32.0, 300.0))
                    .show_background(false)
                    .x_axis_label(rtcore::tr!("operation.time_axis"))
                    .y_axis_label(y_axis)
                    .legend(egui_plot::Legend::default())
                    .show(ui, |plot| {
                        for signal in group {
                            let index = self
                                .scope_signals
                                .items()
                                .iter()
                                .position(|item| item == signal)
                                .unwrap_or(0);
                            plot.line(
                                Line::new(
                                    signal.label(),
                                    PlotPoints::from(
                                        samples
                                            .iter()
                                            .map(|s| [s.time, signal.value(s)])
                                            .collect::<Vec<_>>(),
                                    ),
                                )
                                .color(SCOPE_COLORS[index % SCOPE_COLORS.len()])
                                .width(2.0_f32),
                            );
                        }
                    });
            });
    }
}

impl Workbench {
    fn spectrum_plots(&mut self, ui: &mut egui::Ui, samples: &[Sample]) {
        if samples.len() < 4 {
            return;
        }
        let span = samples.last().map(|s| s.time).unwrap_or(0.0)
            - samples.first().map(|s| s.time).unwrap_or(0.0);
        if span <= 0.0 {
            return;
        }
        let rate = samples.len() as f64 / span;
        let groups = self.scope_signals.groups();
        for group in &groups {
            ui.push_id(("spectrum", group[0]), |ui| {
                let mut spectra = Vec::new();
                for signal in group {
                    let values: Vec<f64> = samples.iter().map(|s| signal.value(s)).collect();
                    if let Some(spectrum) = rtscope::spectrum(&values, rate) {
                        spectra.push((*signal, spectrum));
                    }
                }
                if spectra.is_empty() {
                    return;
                }
                let label = group
                    .iter()
                    .map(|signal| signal.label())
                    .collect::<Vec<_>>()
                    .join("/");
                ui.label(RichText::new(label).strong());
                egui_plot::Plot::new(egui::Id::new(("spectrum", group[0])))
                    .height(160.0)
                    .x_axis_label("Hz")
                    .legend(egui_plot::Legend::default())
                    .show(ui, |plot| {
                        for (signal, spectrum) in &spectra {
                            let points: Vec<[f64; 2]> = spectrum
                                .freqs
                                .iter()
                                .zip(&spectrum.mags)
                                .skip(1)
                                .map(|(freq, mag)| [*freq, *mag])
                                .collect();
                            plot.line(Line::new(signal.label(), PlotPoints::from(points)));
                        }
                    });
            });
        }
    }
}
