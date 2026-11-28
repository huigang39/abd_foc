use crate::{
    app::{
        scope::{ScopeDomain, ScopeMode},
        simulation::{Simulation, signal},
    },
    theme::*,
    views::operation::scope::{common, panels, plots, receive_scope_drop},
    widgets::{self as w, Tone},
};
use eframe::egui;

pub(super) fn draw(ui: &mut egui::Ui, sim: &mut Simulation) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        sim.view.fullscreen = false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::F11)) {
        sim.view.fullscreen = !sim.view.fullscreen;
    }
    egui::Frame::new()
        .fill(surface(ui.ctx()))
        .corner_radius(10)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            toolbar(ui, sim);
            sim.update_history();
            ui.add_space(4.0);
            if sim.scope.is_empty() && sim.history.samples.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for signal in sim.signals.items().to_vec() {
                        if w::small(ui, &format!("{} ×", signal.label()), Tone::Secondary).clicked()
                        {
                            sim.signals.remove(signal);
                        }
                    }
                });
            }
            let samples = if sim.history.use_disk {
                &sim.history.samples
            } else {
                sim.frozen.as_ref().unwrap_or(sim.scope.samples())
            };
            let area = ui.available_rect_before_wrap();
            let height = (ui.available_height() - 20.0).max(80.0);
            sim.view.drop_targets.clear();
            if samples.is_empty() || sim.signals.items().is_empty() {
                let message = if sim.signals.items().is_empty() {
                    "选择通道或拖入信号"
                } else if sim.history.loading() {
                    "读取历史…"
                } else if sim.frozen.is_some() {
                    "已暂停显示"
                } else {
                    "暂无波形"
                };
                panels::empty_scope(ui, height, message, sim.view.domain != ScopeDomain::Time);
            } else {
                plots::draw(
                    ui,
                    samples,
                    sim.history.use_disk.then_some(&sim.history.spectrum),
                    &sim.signals,
                    &mut sim.view,
                    height,
                );
            }
            if let Some((signal, panel, shift)) =
                receive_scope_drop(ui, area, &sim.view.drop_targets)
                && matches!(signal, rtscope::Signal::Channel { .. })
            {
                sim.signals.drop_on(signal, panel, shift);
                sim.view.fit_y();
            }
            ui.horizontal_wrapped(|ui| {
                if let Some(error) = &sim.history.read_error {
                    ui.colored_label(crate::theme::error(ui.ctx()), "历史读取失败")
                        .on_hover_text(error);
                } else if let Some(path) = sim.history.path(sim.path.as_deref()) {
                    ui.label(
                        egui::RichText::new(if sim.history.loading() {
                            "读取中"
                        } else {
                            "已保存"
                        })
                        .size(SMALL_SIZE)
                        .color(muted(ui.ctx())),
                    )
                    .on_hover_text(format!(
                        "{}\n{} 个原始采样点",
                        path.display(),
                        sim.history.opened.as_ref().map_or(sim.count, |m| m.count)
                    ));
                }
                if let Some((start, end)) = sim.view.range {
                    ui.label(
                        egui::RichText::new(format!("{start:.2}～{end:.2} s"))
                            .size(SMALL_SIZE)
                            .color(muted(ui.ctx())),
                    );
                }
            });
        });
}

fn toolbar(ui: &mut egui::Ui, sim: &mut Simulation) {
    let paused = sim.frozen.is_some();
    let status = if sim.history.opened.is_some() {
        "历史"
    } else if paused {
        "已暂停"
    } else if sim.running {
        "实时"
    } else if sim.finished {
        "已完成"
    } else {
        "就绪"
    };
    let color = if paused {
        warn(ui.ctx())
    } else if sim.running {
        success(ui.ctx())
    } else {
        muted(ui.ctx())
    };
    common::toolbar(ui, status, color, |ui| {
        let available: Vec<_> = (0..rtsim::CHANNELS.len()).map(signal).collect();
        for (signal, selected) in common::channels(ui, &sim.signals, &available, sim.view.units) {
            if selected {
                sim.signals.add(signal);
            } else {
                sim.signals.remove(signal);
            }
        }
        let cfg = sim.active_config.as_ref().unwrap_or(&sim.config);
        ui.label(format!(
            "{:.0} Hz",
            sim.history
                .opened
                .as_ref()
                .map_or(cfg.sample_hz(), |m| m.sample_hz)
        ))
        .on_hover_text("仿真记录频率，在“计算与记录”中设置");
        if common::navigation(ui, &mut sim.view, paused) {
            sim.freeze();
        }
        let exportable = sim.history.path(sim.path.as_deref()).is_some()
            && !sim.exporting
            && !sim.signals.items().is_empty();
        ui.add_enabled_ui(exportable, |ui| {
            if w::secondary(ui, "导出")
                .on_hover_text("导出当前视野")
                .clicked()
            {
                sim.export_csv(false);
            }
        });
        w::menu(ui, "显示", Tone::Secondary, |ui| {
            common::display(ui, &mut sim.view);
            ui.separator();
            if w::menu_item(ui, "恢复默认通道", true) {
                sim.default_channels();
            }
            if w::menu_item(ui, "打开历史", true) {
                sim.open_history();
            }
            if w::menu_item(ui, "回到实时", true) {
                sim.history.live();
                sim.frozen = None;
                sim.view.set_mode(ScopeMode::Follow);
            }
            if w::menu_item(ui, "导出整段记录", exportable) {
                sim.export_csv(true);
            }
        });
    });
}
