use crate::{
    app::scope::{ScopeDomain, ScopeMode, ScopeView},
    theme::*,
};
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Line, Plot, PlotPoints};
use rtcore::Sample;
use rtscope::{Signal, SignalPanel, Signals};
use std::collections::VecDeque;

pub(crate) fn draw(
    ui: &mut egui::Ui,
    samples: &VecDeque<Sample>,
    analysis_samples: Option<&VecDeque<Sample>>,
    signals: &Signals,
    view: &mut ScopeView,
    height: f32,
) {
    let Some(range) = view.time_range(samples) else {
        return;
    };
    let groups = signals.panels();
    view.drop_targets.clear();
    if view.domain != ScopeDomain::Time {
        view.analyze(analysis_samples.unwrap_or(samples), range, signals.items());
    }
    let minimum = if view.domain == ScopeDomain::Split {
        240.0
    } else {
        120.0
    };
    let gap = ui.spacing().item_spacing.y;
    let group_height =
        ((height - (4.0 + gap) * groups.len() as f32) / groups.len().max(1) as f32).max(minimum);
    let mut observed = None;
    egui::ScrollArea::vertical()
        .id_salt("scope-panels")
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, panel) in groups.iter().enumerate() {
                let response = ui.push_id(panel.id, |ui| {
                    let legend = ui.horizontal_wrapped(|ui| {
                        for signal in &panel.signals {
                            let color = scope_color(ui.ctx(), signal.color_index());
                            crate::widgets::dot(ui, color);
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    signal.label(),
                                    signal.display_unit(view.units)
                                ))
                                .size(12.0),
                            );
                        }
                    });
                    let plot_height = (group_height
                        - legend.response.rect.height()
                        - gap
                        - if view.domain == ScopeDomain::Split {
                            gap
                        } else {
                            0.0
                        })
                    .max(80.0);
                    if view.domain != ScopeDomain::Frequency {
                        let h = if view.domain == ScopeDomain::Split {
                            plot_height * 0.55
                        } else {
                            plot_height
                        };
                        let current = view.time_range(samples).unwrap_or(range);
                        observed = Some(time_plot(
                            ui,
                            samples,
                            panel,
                            view,
                            current,
                            h,
                            index + 1 == groups.len(),
                        ));
                    }
                    if view.domain != ScopeDomain::Time {
                        let h = if view.domain == ScopeDomain::Split {
                            plot_height * 0.45
                        } else {
                            plot_height
                        };
                        if view.fft_available < view.fft_points {
                            super::panels::placeholder(
                                ui,
                                h,
                                &format!("样本不足：{} / {}", view.fft_available, view.fft_points),
                            );
                        } else {
                            frequency_plot(ui, &panel.signals, view, h, panel.id);
                        }
                    }
                });
                view.drop_targets
                    .push((panel.id, response.response.rect.intersect(ui.clip_rect())));
                ui.add_space(4.0);
            }
            if view.statistics {
                if view.decimated {
                    ui.label("缩小时间范围后查看统计");
                } else {
                    statistics(
                        ui,
                        samples,
                        observed.unwrap_or(range),
                        signals.items(),
                        view.units,
                    );
                }
            }
        });
    view.range = observed.or(Some(range));
}

fn time_plot(
    ui: &mut egui::Ui,
    samples: &VecDeque<Sample>,
    panel: &SignalPanel,
    view: &mut ScopeView,
    range: (f64, f64),
    height: f32,
    show_time_axis: bool,
) -> (f64, f64) {
    let signals = &panel.signals;
    let panel = panel.id;
    let units = view.units;
    let unit = if signals
        .iter()
        .all(|s| s.display_unit(units) == signals[0].display_unit(units))
    {
        signals[0].display_unit(units)
    } else {
        "数值"
    };
    let key = format!("time:{panel}");
    let mut axes = view.axes.remove(&key).unwrap_or_default();
    axes.x = range;
    let outer = egui::Rect::from_min_size(
        ui.cursor().min,
        egui::vec2(ui.available_width(), height.max(80.0)),
    );
    let layer = ui.layer_id();
    let ctx = ui.ctx().clone();
    let response = configured_plot(("time", panel, view.epoch), height)
        .link_cursor(egui::Id::new("scope-cursor"), [true, false])
        .show_axes([show_time_axis, true])
        .label_formatter(move |name, point| {
            format!("{name}\n{:.4} s\n{:.4} {unit}", point.x, point.y)
        })
        .show(ui, |plot| {
            super::navigation::interact(
                plot,
                outer,
                layer,
                view,
                &mut axes,
                view.history_bounds
                    .map(|r| r.1)
                    .or_else(|| samples.back().map(|s| s.time)),
            );
            if view.mode == ScopeMode::All {
                axes.x = view.time_range(samples).unwrap_or(range);
            }
            let indices = rtscope::window_indices(samples, axes.x);
            if (axes.fit_y || (view.auto_y && !axes.manual_y && view.mode != ScopeMode::Manual))
                && let Some(bounds) =
                    super::navigation::fit(samples.range(indices.clone()).flat_map(|sample| {
                        signals.iter().map(move |s| s.display_value(sample, units))
                    }))
            {
                axes.y = bounds;
                axes.fit_y = false;
            }
            plot.set_plot_bounds_x(axes.x.0..=axes.x.1);
            plot.set_plot_bounds_y(axes.y.0..=axes.y.1);
            let start = indices.start.saturating_sub(1);
            let end = (indices.end + 1).min(samples.len());
            for signal in signals {
                let mut points =
                    rtscope::analysis::envelope_in(samples, signal.clone(), start..end, 2400);
                for point in &mut points {
                    point[1] *= signal.display_scale(units);
                }
                plot.line(
                    Line::new(signal.label(), PlotPoints::from(points))
                        .color(scope_color(&ctx, signal.color_index()))
                        .width(1.5_f32),
                );
            }
        });
    let bounds = response.transform.bounds();
    axes.x = ScopeView::clamp_time_range((bounds.min()[0], bounds.max()[0]));
    axes.y = (bounds.min()[1], bounds.max()[1]);
    view.range = Some(axes.x);
    view.axes.insert(key, axes);
    axes.x
}

fn configured_plot<'a>(id: impl std::hash::Hash, height: f32) -> Plot<'a> {
    Plot::new(id)
        .height(height.max(80.0))
        .y_axis_min_width(40.0)
        .allow_scroll(false)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_axis_zoom_drag(false)
        .allow_double_click_reset(false)
        .grid_spacing(egui::Rangef::new(30.0, 180.0))
        .x_grid_spacer(|mut input| {
            input.base_step_size *= 2.0;
            grid_marks(input)
        })
        .y_grid_spacer(grid_marks)
        .x_axis_formatter(|mark, _| grid_label(mark))
        .y_axis_formatter(|mark, _| grid_label(mark))
}

fn grid_label(mark: egui_plot::GridMark) -> String {
    let value = if mark.value.abs() < mark.step_size * 1e-9 {
        0.0
    } else {
        mark.value
    };
    let decimals = (-mark.step_size.log10()).ceil().clamp(0.0, 8.0) as usize;
    format!("{value:.decimals$}")
}

fn grid_marks(input: egui_plot::GridInput) -> Vec<egui_plot::GridMark> {
    let base = input.base_step_size;
    if !base.is_finite() || base <= 0.0 {
        return Vec::new();
    }
    let magnitude = 10.0_f64.powf(base.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= base)
        .unwrap_or(base);
    let first = (input.bounds.0 / step).ceil();
    let count = ((input.bounds.1 / step).floor() - first + 1.0).clamp(0.0, 1000.0) as usize;
    (0..count)
        .map(|index| egui_plot::GridMark {
            value: (first + index as f64) * step,
            step_size: step,
        })
        .collect()
}

fn frequency_plot(
    ui: &mut egui::Ui,
    signals: &[Signal],
    view: &mut ScopeView,
    height: f32,
    panel: u64,
) {
    let units = view.units;
    let unit = if signals
        .iter()
        .all(|s| s.display_unit(units) == signals[0].display_unit(units))
    {
        signals[0].display_unit(units)
    } else {
        "数值"
    };
    let key = format!("frequency:{panel}");
    let mut axes = view.axes.remove(&key).unwrap_or_default();
    let spectra: Vec<_> = view
        .spectra
        .iter()
        .filter(|(signal, _)| signals.contains(signal))
        .map(|(signal, spectrum)| {
            let mut spectrum = spectrum.clone();
            for magnitude in &mut spectrum.mags {
                *magnitude *= signal.display_scale(units);
            }
            (signal.clone(), spectrum)
        })
        .collect();
    if spectra.is_empty() {
        super::panels::placeholder(ui, height, "暂无有效数据");
        return;
    }
    if !axes.manual_x {
        axes.x = (
            0.0,
            spectra
                .iter()
                .filter_map(|(_, s)| s.freqs.last().copied())
                .fold(1.0, f64::max),
        );
    }
    let outer = egui::Rect::from_min_size(
        ui.cursor().min,
        egui::vec2(ui.available_width(), height.max(80.0)),
    );
    let layer = ui.layer_id();
    let ctx = ui.ctx().clone();
    let response = configured_plot(("frequency", panel, view.epoch), height)
        .label_formatter(move |name, point| {
            format!("{name}\n{:.2} Hz\n{:.4} {unit}", point.x, point.y)
        })
        .show(ui, |plot| {
            super::navigation::interact(plot, outer, layer, view, &mut axes, None);
            axes.x = ScopeView::clamp_time_range(axes.x);
            if axes.fit_y || (view.auto_y && !axes.manual_y) {
                let max = spectra
                    .iter()
                    .flat_map(|(_, s)| s.freqs.iter().zip(&s.mags).skip(1))
                    .filter(|(f, _)| **f >= axes.x.0 && **f <= axes.x.1)
                    .map(|(_, m)| *m)
                    .filter(|v| v.is_finite())
                    .fold(0.0, f64::max);
                axes.y = (0.0, if max > 0.0 { max * 1.1 } else { 1.0 });
                axes.fit_y = false;
            }
            plot.set_plot_bounds_x(axes.x.0..=axes.x.1);
            plot.set_plot_bounds_y(axes.y.0..=axes.y.1);
            for (index, (signal, spectrum)) in spectra.iter().enumerate() {
                let spacing = spectrum.freqs.get(1).copied().unwrap_or(1.0);
                let width = spacing * 0.85 / spectra.len() as f64;
                let shift = width * (index as f64 + 0.5) - spacing * 0.425;
                let color = scope_color(&ctx, signal.color_index());
                let bars = spectrum
                    .freqs
                    .iter()
                    .zip(&spectrum.mags)
                    .skip(1)
                    .filter(|(freq, _)| {
                        **freq + spacing >= axes.x.0 && **freq - spacing <= axes.x.1
                    })
                    .map(|(&freq, &mag)| {
                        Bar::new(freq + shift, mag)
                            .width(width)
                            .fill(color)
                            .stroke(egui::Stroke::NONE)
                    })
                    .collect();
                let label = signal.label().to_owned();
                let signal_unit = signal.display_unit(units);
                plot.bar_chart(
                    BarChart::new(label.clone(), bars)
                        .color(color)
                        .element_formatter(Box::new(move |bar, _| {
                            format!(
                                "{label}\n{:.3} Hz\n{:.4} {signal_unit}",
                                bar.argument - shift,
                                bar.value
                            )
                        })),
                );
            }
        });
    let bounds = response.transform.bounds();
    axes.x = ScopeView::clamp_time_range((bounds.min()[0], bounds.max()[0]));
    axes.y = (bounds.min()[1], bounds.max()[1]);
    view.axes.insert(key, axes);
}

fn statistics(
    ui: &mut egui::Ui,
    samples: &VecDeque<Sample>,
    range: (f64, f64),
    signals: &[Signal],
    units: rtcore::units::DisplayUnits,
) {
    let indices = rtscope::window_indices(samples, range);
    ui.label(RichText::new("当前视野统计").strong());
    egui::Grid::new("scope-statistics")
        .striped(true)
        .min_col_width(90.0)
        .show(ui, |ui| {
            for label in ["信号", "平均值", "有效值 RMS", "峰峰值"] {
                ui.label(label);
            }
            ui.end_row();
            for signal in signals {
                let stats = rtscope::statistics(
                    samples
                        .range(indices.clone())
                        .map(|s| signal.display_value(s, units)),
                );
                ui.colored_label(scope_color(ui.ctx(), signal.color_index()), signal.label());
                for value in [stats.mean, stats.rms, stats.peak_to_peak] {
                    ui.monospace(if stats.count == 0 {
                        "—".into()
                    } else {
                        format!("{value:.3} {}", signal.display_unit(units))
                    });
                }
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, pos2};
    struct Harness {
        ctx: egui::Context,
        samples: VecDeque<Sample>,
        view: ScopeView,
        time: f64,
    }
    impl Harness {
        fn new() -> Self {
            let mut h = Self {
                ctx: egui::Context::default(),
                samples: (0..2000)
                    .map(|i| Sample {
                        session: 1,
                        time: i as f64 * 0.01,
                        speed_rpm: (i as f64 * 0.1).sin() + 48.0,
                        ..Default::default()
                    })
                    .collect(),
                view: ScopeView::default(),
                time: 0.0,
            };
            for _ in 0..3 {
                h.frame(vec![]);
            }
            h
        }
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.02;
            let _ = self.ctx.run(
                egui::RawInput {
                    time: Some(self.time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        draw(
                            ui,
                            &self.samples,
                            None,
                            &Signals::standard(),
                            &mut self.view,
                            600.0,
                        )
                    });
                },
            );
        }
        fn wheel(&mut self, position: egui::Pos2) {
            self.frame(vec![
                Event::PointerMoved(position),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 80.0),
                    modifiers: Modifiers::NONE,
                },
            ]);
            for _ in 0..60 {
                self.frame(vec![]);
            }
        }
        fn click(&mut self, position: egui::Pos2) {
            self.frame(vec![Event::PointerMoved(position), button(position, true)]);
            self.frame(vec![button(position, false)]);
        }
    }
    fn button(pos: egui::Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn display_units_rescale_time_and_spectrum_without_changing_history() {
        let mut h = Harness::new();
        h.view.domain = ScopeDomain::Split;
        h.frame(vec![]);
        let time_range = h.view.axes["time:0"].x;
        let y = h.view.axes["time:0"].y;
        let amplitude = h.view.axes["frequency:0"].y.1;
        let recorded = h.samples.back().unwrap().speed_rpm;
        let spectrum = h.view.spectra[0].1.mags.clone();
        h.view.units.speed = rtcore::units::SpeedUnit::DegreesPerSecond;
        h.view.fit_y();
        h.frame(vec![]);
        assert_eq!(h.view.axes["time:0"].x, time_range);
        let converted = h.view.axes["time:0"].y;
        assert!((converted.0 - y.0 * 6.0).abs() < 1e-8);
        assert!((converted.1 - y.1 * 6.0).abs() < 1e-8);
        assert!((h.view.axes["frequency:0"].y.1 - amplitude * 6.0).abs() < 1e-8);
        assert_eq!(h.samples.back().unwrap().speed_rpm, recorded);
        assert_eq!(h.view.spectra[0].1.mags, spectrum);
    }

    #[test]
    fn subplots_share_time_range_and_have_distinct_drop_targets() {
        let ctx = egui::Context::default();
        let mut signals = Signals::standard();
        signals.drop_on(Signal::QCurrent, None, true);
        let samples = VecDeque::from([Sample {
            time: 100.0,
            ..Default::default()
        }]);
        let mut view = ScopeView::default();
        view.mode = ScopeMode::Manual;
        view.range = Some((10.0, 20.0));
        for _ in 0..3 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 700.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        draw(ui, &samples, None, &signals, &mut view, 600.0)
                    });
                },
            );
        }
        assert_eq!(view.axes["time:0"].x, (10.0, 20.0));
        assert_eq!(view.axes["time:1"].x, (10.0, 20.0));
        assert_eq!(view.drop_targets.len(), 2);
        assert!(view.drop_targets[0].1.bottom() <= view.drop_targets[1].1.top());
    }
    #[test]
    fn narrow_voltage_range_keeps_readable_ticks() {
        let ticks = grid_marks(egui_plot::GridInput {
            bounds: (47.72, 47.95),
            base_step_size: 0.046,
        });
        assert_eq!(ticks.len(), 5);
        assert!(
            ticks
                .iter()
                .all(|tick| (tick.step_size - 0.05).abs() < 1e-9)
        );
        assert!((ticks[0].value - 47.75).abs() < 1e-9);
        assert!((ticks[4].value - 47.95).abs() < 1e-9);
        assert_eq!(grid_label(ticks[0]), "47.75");
        assert_eq!(
            grid_label(egui_plot::GridMark {
                value: 0.5,
                step_size: 0.5
            }),
            "0.5"
        );
    }
    #[test]
    fn wheel_changes_follow_span_and_new_samples_keep_advancing() {
        let mut h = Harness::new();
        h.wheel(pos2(500.0, 200.0));
        assert_eq!(h.view.mode, ScopeMode::Follow);
        let span = h.view.window_seconds;
        assert!(span < 10.0);
        h.samples.push_back(Sample {
            session: 1,
            time: 21.0,
            speed_rpm: 48.0,
            ..Default::default()
        });
        h.frame(vec![]);
        let range = h.view.range.unwrap();
        assert!((range.1 - 21.0).abs() < 1e-6);
        assert!((range.1 - range.0 - span).abs() < 1e-6);
    }
    #[test]
    fn startup_and_dragging_cannot_reveal_negative_time() {
        let mut h = Harness::new();
        h.samples.retain(|sample| sample.time <= 0.5);
        h.frame(vec![]);
        assert_eq!(h.view.axes["time:0"].x, (0.0, 10.0));
        h.frame(vec![
            Event::PointerMoved(pos2(500.0, 200.0)),
            button(pos2(500.0, 200.0), true),
        ]);
        h.frame(vec![Event::PointerMoved(pos2(900.0, 200.0))]);
        h.frame(vec![button(pos2(900.0, 200.0), false)]);
        assert_eq!(h.view.mode, ScopeMode::Manual);
        assert_eq!(h.view.axes["time:0"].x, (0.0, 10.0));
    }
    #[test]
    fn drag_freezes_time_and_double_click_restores_follow_then_full() {
        let mut h = Harness::new();
        h.frame(vec![
            Event::PointerMoved(pos2(500.0, 200.0)),
            button(pos2(500.0, 200.0), true),
        ]);
        h.frame(vec![Event::PointerMoved(pos2(570.0, 220.0))]);
        h.frame(vec![button(pos2(570.0, 220.0), false)]);
        assert_eq!(h.view.mode, ScopeMode::Manual);
        let range = h.view.range;
        h.samples.push_back(Sample {
            session: 1,
            time: 30.0,
            ..Default::default()
        });
        h.frame(vec![]);
        assert_eq!(h.view.range, range);
        for _ in 0..30 {
            h.frame(vec![]);
        }
        h.click(pos2(500.0, 200.0));
        h.click(pos2(500.0, 200.0));
        assert_eq!(h.view.mode, ScopeMode::Follow);
        for _ in 0..30 {
            h.frame(vec![]);
        }
        h.click(pos2(500.0, 200.0));
        h.click(pos2(500.0, 200.0));
        assert_eq!(h.view.mode, ScopeMode::All);
        assert_eq!(h.view.range, Some((0.0, 30.0)));
    }
    #[test]
    fn y_wheel_preserves_follow_and_double_click_restores_visible_fit() {
        let mut h = Harness::new();
        let span = h.view.window_seconds;
        h.wheel(pos2(25.0, 200.0));
        assert_eq!(h.view.mode, ScopeMode::Follow);
        assert_eq!(h.view.window_seconds, span);
        let y = h.view.axes["time:0"].y;
        assert!(h.view.axes["time:0"].manual_y);
        h.samples.push_back(Sample {
            session: 1,
            time: 21.0,
            speed_rpm: 100.0,
            ..Default::default()
        });
        h.frame(vec![]);
        assert_eq!(h.view.axes["time:0"].y, y);
        h.click(pos2(25.0, 200.0));
        h.click(pos2(25.0, 200.0));
        assert!(!h.view.axes["time:0"].manual_y);
        assert!(h.view.axes["time:0"].y.1 > 100.0);
        assert_eq!(h.view.mode, ScopeMode::Follow);
    }
}
