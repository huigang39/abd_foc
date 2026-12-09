pub(crate) mod common;
mod navigation;
pub(crate) mod panels;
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
        let frame = ui.container(
            crate::toolkit::Style::column().fill().overflow_hidden().gap(4),
            false,
            |ui| {
                let dock_height =
                    plots::statistics_dock_height(&self.scope.view, self.scope.signals.items());
                if self.scope.view.statistics_dock == crate::app::scope::StatisticsDock::Top {
                    plots::statistics_docked(
                        ui,
                        samples,
                        display,
                        self.scope.signals.items(),
                        &mut self.scope.view,
                    );
                }
                let height = (ui.available_height() - dock_height - 24.0).max(120.0);
                if samples.is_empty() || self.scope.signals.items().is_empty() {
                    if self.scope.signals.items().is_empty() {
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
                            self.scope.history.meta().is_some().then_some(self.scope.history.overview()),
                            &mut self.scope.view,
                            height,
                        )
                    });
                }
                if self.scope.view.statistics_dock == crate::app::scope::StatisticsDock::Bottom {
                    plots::statistics_docked(
                        ui,
                        samples,
                        display,
                        self.scope.signals.items(),
                        &mut self.scope.view,
                    );
                }
            },
        );
        plots::statistics_overlay(
            ui,
            samples,
            display,
            self.scope.signals.items(),
            &mut self.scope.view,
            frame.response.rect,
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
