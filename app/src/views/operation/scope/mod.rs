pub(crate) mod calibration_plot;
pub(crate) mod common;
mod navigation {
    pub(super) fn fit(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for value in values.filter(|v| v.is_finite()) {
            low = low.min(value);
            high = high.max(value);
        }
        if !low.is_finite() {
            return None;
        }
        let margin = if high - low > (low.abs() + high.abs()).max(1.0) * 1e-12 {
            (high - low) * 0.1
        } else if low != 0.0 {
            low.abs() * 0.1
        } else {
            0.5
        };
        Some((low - margin, high + margin))
    }

    pub(super) fn stable_fit(current: (f64, f64), target: (f64, f64), force: bool) -> (f64, f64) {
        if force || target.1 - target.0 < (current.1 - current.0) * 0.5 {
            target
        } else {
            (current.0.min(target.0), current.1.max(target.1))
        }
    }

    pub(super) fn amplitude_fit(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
        let maximum = values
            .filter(|v| v.is_finite() && *v >= 0.0)
            .reduce(f64::max)?;
        Some((0.0, if maximum > 0.0 { maximum * 1.1 } else { 1.0 }))
    }

    pub(super) fn nonnegative_range(range: (f64, f64)) -> (f64, f64) {
        if !range.0.is_finite() || !range.1.is_finite() {
            return (0.0, 1.0);
        }
        let span = (range.1 - range.0).max(1e-12);
        let low = range.0.max(0.0);
        (low, low + span)
    }
}

pub(crate) mod panels {
    use crate::gui::Ui;
    pub(crate) fn empty_scope(ui: &mut Ui, height: f32, message: &str, frequency: bool) {
        if frequency {
            placeholder(ui, height * 0.55, message);
            placeholder(ui, height * 0.45, message);
        } else {
            placeholder(ui, height, message);
        }
    }
    pub(super) fn placeholder(ui: &mut Ui, height: f32, message: &str) {
        let height = height.max(60.0);
        let style = crate::toolkit::Style {
            direction: crate::toolkit::Direction::Stack,
            ..crate::toolkit::Style::column().w_fill().h(height)
        };
        ui.container(style, false, |ui| {
            ui.native
                .canvas(crate::toolkit::Sizing::FILL, height)
                .paint(|p| {
                    let (w, h) = p.size();
                    let t = *p.theme();
                    p.rounded(crate::toolkit::Rect::new(0.0, 0.0, w, h), 4.0, t.background);
                    p.opaque();
                    for i in 1..10 {
                        let x = w * i as f32 / 10.0;
                        p.line((x, 0.0), (x, h), 0.5, t.border.mix(t.background, 0.35));
                    }
                    for i in 1..6 {
                        let y = h * i as f32 / 6.0;
                        p.line((0.0, y), (w, y), 0.5, t.border.mix(t.background, 0.35));
                    }
                });
            if message == "无波形" {
                super::super::empty_state(ui, message);
            } else {
                ui.container(
                    crate::toolkit::Style::column()
                        .fill()
                        .items_center()
                        .justify_center(),
                    false,
                    |ui| {
                        ui.native.text(message).text_size(13).muted();
                    },
                );
            }
        });
    }
}

pub(crate) mod plots;
mod toolbar;
use crate::{
    app::{Workbench, scope::ScopeDomain},
    gui::{self, Ui},
};
use abd_core::scope::Signal;
impl Workbench {
    pub(super) fn scope_panel(&mut self, ui: &mut Ui, ctx: &gui::Context) {
        self.scope_toolbar(ui, ctx);
        self.scope_pages_bar(ui);
        if let Some(page) = self.scope.pages.get_mut(self.scope.active_page)
            && let Some(cal) = page.calibration.as_mut()
            && cal.chart.is_some()
        {
            calibration_plot::draw_characteristic_header(ui, cal);
        }
        let show_characteristic = self
            .scope
            .pages
            .get(self.scope.active_page)
            .and_then(|p| p.calibration.as_ref())
            .is_some_and(|c| c.chart.is_some() && c.show_characteristic);
        let live = self
            .scope
            .frozen
            .as_deref()
            .unwrap_or(self.scope.buffer.samples());

        self.scope.history.update(live, &mut self.scope.view);

        let history_error = self
            .scope
            .history
            .recording_error()
            .or_else(|| self.scope.history.read_error.clone())
            .or_else(|| self.scope.history.overview_error());
        let display_disk = self.scope.history.displaying_disk();
        let samples = if display_disk {
            &self.scope.history.samples
        } else {
            live
        };
        let empty = std::collections::VecDeque::new();
        let indexed_live = if self.scope.history.opened.is_some() {
            &empty
        } else {
            self.scope.buffer.samples()
        };
        let prev_count = self.scope.signals.items().len();
        let display = if display_disk {
            Some(plots::Display::History(indexed_live))
        } else if self.scope.frozen.is_some() {
            Some(plots::Display::Frozen(indexed_live))
        } else {
            None
        };
        let catalog = if display_disk {
            self.scope.history.available.clone()
        } else if self.scope.frozen.is_some() {
            self.scope.frozen_signals.clone()
        } else {
            self.scope.buffer.available_signals()
        };
        let available = crate::app::scope::available_scope_signals(
            &catalog,
            &self.scope.all_signals(),
            self.available_live_signals(),
        );
        let frame = ui.container(
            crate::toolkit::Style::column()
                .fill()
                .overflow_hidden()
                .gap(4),
            false,
            |ui| {
                let dock_height = plots::statistics_fullscreen_height(
                    &self.scope.view,
                    self.scope.signals.items(),
                );
                let height = (ui.available_height() - dock_height - 24.0).max(120.0);
                if show_characteristic {
                    if let Some(page) = self.scope.pages.get_mut(self.scope.active_page)
                        && let Some(cal) = page.calibration.as_mut()
                    {
                        calibration_plot::draw_characteristic_panel(ui, cal, height);
                    }
                } else if samples.is_empty() || self.scope.signals.panels().is_empty() {
                    if self.scope.signals.panels().is_empty() {
                        self.scope.view.range = None;
                    }
                    panels::empty_scope(
                        ui,
                        height,
                        "无波形",
                        self.scope.view.domain != ScopeDomain::Time,
                    );
                } else {
                    ui.scroll("plots", None, |ui| {
                        plots::draw(
                            ui,
                            samples,
                            display,
                            display_disk
                                .then_some(plots::Analysis::Shared(
                                    &self.scope.history.spectrum_samples,
                                ))
                                .or_else(|| {
                                    self.scope.frozen.as_ref().map(plots::Analysis::Shared)
                                }),
                            &mut self.scope.signals,
                            &available,
                            self.scope
                                .history
                                .meta()
                                .is_some()
                                .then_some(self.scope.history.overview()),
                            &mut self.scope.view,
                            height,
                        )
                    });
                }
                if !show_characteristic && self.scope.view.fullscreen && self.scope.view.statistics
                {
                    plots::statistics_pane(
                        ui,
                        samples,
                        display,
                        self.scope.signals.items(),
                        &mut self.scope.view,
                    );
                }
            },
        );
        if self.scope.signals.items().len() != prev_count {
            self.sync_watches();
        }
        if let Some((signal, panel, shift)) =
            receive_scope_drop(ui, frame.response.rect, &self.scope.view.drop_targets)
        {
            self.add_scope_signal(signal, panel, shift);
        }
        if let Some(error) = history_error {
            ui.colored_label(crate::theme::error(ctx), "历史记录异常")
                .on_hover_text(error);
        }
    }

    pub(super) fn scope_statistics_panel(&mut self, ui: &mut Ui) {
        let live = self
            .scope
            .frozen
            .as_deref()
            .unwrap_or(self.scope.buffer.samples());
        self.scope.history.update(live, &mut self.scope.view);
        let display_disk = self.scope.history.displaying_disk();
        let samples = if display_disk {
            &self.scope.history.samples
        } else {
            live
        };
        let empty = std::collections::VecDeque::new();
        let indexed_live = if self.scope.history.opened.is_some() {
            &empty
        } else {
            self.scope.buffer.samples()
        };
        let display = if display_disk {
            Some(plots::Display::History(indexed_live))
        } else if self.scope.frozen.is_some() {
            Some(plots::Display::Frozen(indexed_live))
        } else {
            None
        };
        plots::statistics_pane(
            ui,
            samples,
            display,
            self.scope.signals.items(),
            &mut self.scope.view,
        );
    }
}
pub(crate) fn receive_scope_drop(
    ui: &mut Ui,
    area: gui::Rect,
    targets: &[(u64, gui::Rect)],
) -> Option<(Signal, Option<u64>, bool)> {
    let point = ui.native.pointer().map(|(x, y)| gui::pos2(x, y))?;
    if !area.contains(point)
        || ui
            .data(|d| d.get_temp::<Signal>(gui::drag::payload_id()))
            .is_none()
    {
        return None;
    }
    let target = targets.iter().find(|(_, r)| r.contains(point));
    let rect = target.map_or(area, |(_, r)| *r);
    let color = ui.native.theme().accent;
    ui.native
        .overlay(crate::toolkit::Place::At(rect.min.x, rect.min.y))
        .size(rect.width(), rect.height())
        .border(2, color)
        .children(|_| {});
    gui::drag::take(ui, area)
        .map(|signal| (signal, target.map(|(id, _)| *id), ui.native.input().shift))
}
