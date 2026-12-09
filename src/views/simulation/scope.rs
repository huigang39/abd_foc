use crate::{
    app::{
        scope::{ScopeDomain, ScopeMode},
        simulation::{Simulation, signal},
    },
    gui::{self, Ui},
    theme::*,
    views::operation::scope::{common, panels, plots, receive_scope_drop},
    widgets::{self as w, Tone},
};
pub(super) fn draw(ui: &mut Ui, sim: &mut Simulation) {
    toolbar(ui, sim);
    sim.update_history();
    let samples = if sim.history.use_disk {
        &sim.history.samples
    } else {
        sim.frozen.as_ref().unwrap_or(sim.scope.samples())
    };
    let display = sim.history.use_disk.then_some(plots::Display::History(
        sim.frozen.as_ref().unwrap_or(sim.scope.samples()),
    ));
    let frame = ui.container(
        crate::toolkit::Style::column().fill().overflow_hidden().gap(4),
        false,
        |ui| {
            let dock_height = plots::statistics_dock_height(&sim.view, sim.signals.items());
            if sim.view.statistics_dock == crate::app::scope::StatisticsDock::Top {
                plots::statistics_docked(ui, samples, display, sim.signals.items(), &mut sim.view);
            }
            let height = (ui.available_height() - dock_height - 24.0).max(120.0);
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
                ui.scroll("plots", None, |ui| {
                    plots::draw(
                        ui,
                        samples,
                        display,
                        sim.history
                            .use_disk
                            .then_some(plots::Analysis::Raw(&sim.history.spectrum)),
                        &mut sim.signals,
                        None,
                        &mut sim.view,
                        height,
                    )
                });
            }
            if sim.view.statistics_dock == crate::app::scope::StatisticsDock::Bottom {
                plots::statistics_docked(ui, samples, display, sim.signals.items(), &mut sim.view);
            }
        },
    );
        if let Some((signal, panel, shift)) =
            receive_scope_drop(ui, frame.response.rect, &sim.view.drop_targets)
            && matches!(signal, abd_core::scope::Signal::Channel { .. })
        {
            sim.signals.drop_on(signal, panel, shift);
            sim.view.fit_y();
        }
        plots::statistics_overlay(
            ui,
            samples,
            sim.history.use_disk.then_some(plots::Display::History(
                sim.frozen.as_ref().unwrap_or(sim.scope.samples()),
            )),
            sim.signals.items(),
            &mut sim.view,
            frame.response.rect,
        );
    if let Some(error) = &sim.history.read_error {
        ui.colored_label(crate::theme::error(ui.ctx()), "历史读取失败")
            .on_hover_text(error);
    } else if let Some(path) = sim.history.path(sim.path.as_deref()) {
        ui.label(
            gui::RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                .size(SMALL_SIZE)
                .color(muted(ui.ctx())),
        )
        .on_hover_text(path.display().to_string());
    }
}
fn toolbar(ui: &mut gui::Ui, sim: &mut Simulation) {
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
    common::toolbar(ui, status, color, |ui, part| {
        if part == common::ToolbarPart::Controls {
            let available: Vec<_> = (0..crate::simulator::CHANNELS.len()).map(signal).collect();
            for (signal, selected) in
                common::channels(ui, &sim.signals, || available.clone(), &mut sim.view)
            {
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
            return;
        }
        if part == common::ToolbarPart::View {
            common::view_controls(ui, &mut sim.view);
            return;
        }
        if common::navigation_actions(ui, &mut sim.view, paused) {
            sim.freeze();
        }
        let exportable = sim.history.path(sim.path.as_deref()).is_some()
            && !sim.exporting
            && !sim.signals.items().is_empty();
        ui.add_enabled_ui(exportable, |ui| {
            if w::icon_action(ui, crate::toolkit::IconName::Download, "导出", Tone::Ghost)
                .on_hover_text("导出当前视野")
                .clicked()
            {
                sim.export_csv(false);
            }
        });
        w::icon_menu(ui, crate::toolkit::IconName::Eye, "显示", |ui| {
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
        common::frequency_action(ui, &mut sim.view);
        common::statistics_action(ui, &mut sim.view);
    });
}
