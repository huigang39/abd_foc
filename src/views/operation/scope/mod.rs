pub(crate) mod common;
mod navigation;
pub(crate) mod panels;
pub(crate) mod plots;
mod toolbar;

use crate::{
    app::{Workbench, scope::ScopeDomain},
    theme::*,
};
use eframe::egui::{self, RichText, Stroke};
use rtscope::Signal;

impl Workbench {
    pub(super) fn scope_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(surface(ctx))
            .corner_radius(10)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                self.scope_toolbar(ui, ctx);
                ui.add_space(4.0);
                let signals = self.scope_signals.items().to_vec();
                if !signals.is_empty() && self.scope.is_empty() && self.history.samples.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for signal in &signals {
                            if crate::widgets::small(
                                ui,
                                &format!("{} ×", signal.label()),
                                crate::widgets::Tone::Secondary,
                            )
                            .clicked()
                            {
                                self.scope_signals.remove(signal.clone());
                            }
                        }
                    });
                }
                let area = ui.available_rect_before_wrap();
                let height = (ui.available_height() - 20.0).max(80.0);
                let live = self.frozen.as_ref().unwrap_or(self.scope.samples());
                self.history.update(live, &mut self.scope_view);
                let samples = if self.history.use_disk {
                    &self.history.samples
                } else {
                    live
                };
                self.scope_view.drop_targets.clear();
                if signals.is_empty() {
                    panels::empty_scope(
                        ui,
                        height,
                        "选择通道或拖入信号",
                        self.scope_view.domain != ScopeDomain::Time,
                    );
                    self.scope_view.range = None;
                } else if samples.is_empty() {
                    let message = if self.history.loading() {
                        "读取历史…"
                    } else if self.frozen.is_some() {
                        "已暂停显示"
                    } else if self.sampling() {
                        "等待设备数据…"
                    } else {
                        "暂无波形"
                    };
                    panels::empty_scope(
                        ui,
                        height,
                        message,
                        self.scope_view.domain != ScopeDomain::Time,
                    );
                } else {
                    plots::draw(
                        ui,
                        samples,
                        self.history
                            .use_disk
                            .then_some(&self.history.spectrum_samples),
                        &self.scope_signals,
                        &mut self.scope_view,
                        height,
                    );
                }
                if let Some((signal, panel, shift)) =
                    receive_scope_drop(ui, area, &self.scope_view.drop_targets)
                {
                    self.add_scope_signal(signal, panel, shift);
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(error) = self
                        .history
                        .recording_error()
                        .or_else(|| self.history.read_error.clone())
                    {
                        ui.colored_label(crate::theme::error(ctx), "历史记录异常")
                            .on_hover_text(error);
                    } else if let Some(meta) = self.history.meta() {
                        ui.label(
                            RichText::new(if self.history.loading() {
                                "读取中"
                            } else {
                                "已保存"
                            })
                            .size(SMALL_SIZE)
                            .color(muted(ctx)),
                        )
                        .on_hover_text(meta.path.display().to_string());
                    }
                    if let Some((start, end)) = self.scope_view.range {
                        ui.label(
                            RichText::new(format!("{start:.2}～{end:.2} s"))
                                .size(SMALL_SIZE)
                                .color(muted(ctx)),
                        );
                    }
                });
            });
    }
}

pub(crate) fn receive_scope_drop(
    ui: &mut egui::Ui,
    area: egui::Rect,
    targets: &[(u64, egui::Rect)],
) -> Option<(Signal, Option<u64>, bool)> {
    let ctx = ui.ctx();
    if !egui::DragAndDrop::has_payload_of_type::<Signal>(ctx)
        || !ctx.pointer_latest_pos().is_some_and(|p| area.contains(p))
    {
        return None;
    }
    let target = targets
        .iter()
        .find(|(_, rect)| ctx.pointer_latest_pos().is_some_and(|p| rect.contains(p)));
    ui.painter().rect_stroke(
        target.map_or(area, |(_, rect)| *rect),
        CARD_RADIUS,
        Stroke::new(2.0_f32, accent(ctx)),
        egui::StrokeKind::Inside,
    );
    if ctx.input(|i| i.pointer.any_released())
        && let Some(signal) = egui::DragAndDrop::take_payload::<Signal>(ctx)
    {
        return Some((
            (*signal).clone(),
            target.map(|(id, _)| *id),
            ctx.input(|i| i.modifiers.shift),
        ));
    }
    None
}
