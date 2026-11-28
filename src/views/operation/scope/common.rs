use crate::{
    app::scope::{ScopeDomain, ScopeMode, ScopeView},
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui;
use rtscope::{Signal, Signals};

pub(crate) fn toolbar(
    ui: &mut egui::Ui,
    status: &str,
    color: egui::Color32,
    controls: impl FnOnce(&mut egui::Ui),
) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), CONTROL_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            w::pill(ui, status, color);
            ui.with_layout(
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                controls,
            );
        },
    );
}

pub(crate) fn channels(
    ui: &mut egui::Ui,
    signals: &Signals,
    available: &[Signal],
    units: rtcore::units::DisplayUnits,
) -> Vec<(Signal, bool)> {
    let mut changes = Vec::new();
    w::menu(ui, "通道", Tone::Secondary, |ui| {
        if available.is_empty() {
            ui.label("暂无通道");
        }
        egui::ScrollArea::vertical()
            .max_height(500.0)
            .show(ui, |ui| {
                for signal in available {
                    let mut selected = signals.items().contains(signal);
                    let unit = signal.display_unit(units);
                    let label = if unit.is_empty() {
                        signal.label().to_owned()
                    } else {
                        format!("{} ({unit})", signal.label())
                    };
                    if ui.checkbox(&mut selected, label).changed() {
                        changes.push((signal.clone(), selected));
                    }
                }
            });
    });
    changes
}

/// Shared time/frequency, navigation, pause and full-screen controls.
pub(crate) fn navigation(ui: &mut egui::Ui, view: &mut ScopeView, paused: bool) -> bool {
    let frequency = view.domain != ScopeDomain::Time;
    if w::toggle(ui, "频域", frequency)
        .on_hover_text("同时显示时域波形和频谱")
        .clicked()
    {
        view.domain = if frequency {
            ScopeDomain::Time
        } else {
            ScopeDomain::Split
        };
    }
    let mut mode = view.mode;
    w::adaptive_segmented(
        ui,
        "scope-window-mode",
        &mut mode,
        &[
            (ScopeMode::All, "全览"),
            (ScopeMode::Follow, "跟随"),
            (ScopeMode::Manual, "手动"),
        ],
    );
    view.set_mode(mode);
    if mode == ScopeMode::Follow {
        let speed = (view.window_seconds * 0.02).max(1e-9);
        ui.add(
            egui::DragValue::new(&mut view.window_seconds)
                .range(1e-9..=1e15)
                .speed(speed)
                .max_decimals(9)
                .suffix(" s"),
        )
        .on_hover_text("显示时长");
    }
    let toggle_pause = w::toggle(ui, if paused { "继续" } else { "暂停" }, paused)
        .on_hover_text("空格暂停 / 继续显示；后台计算与采集继续。")
        .clicked();
    if w::toggle(
        ui,
        if view.fullscreen {
            "退出全屏"
        } else {
            "全屏"
        },
        view.fullscreen,
    )
    .on_hover_text("F11 全屏 · Esc 返回")
    .clicked()
    {
        view.fullscreen = !view.fullscreen;
    }
    toggle_pause
}

/// Returns whether the FFT size changed, allowing hardware views to persist their preference.
pub(crate) fn display(ui: &mut egui::Ui, view: &mut ScopeView) -> bool {
    let mut automatic = view.auto_y && view.axes.values().all(|a| !a.manual_y);
    if ui
        .checkbox(&mut automatic, "自动 Y")
        .on_hover_text("双击 Y 轴也可恢复自动适配")
        .changed()
    {
        view.auto_y = automatic;
        if automatic {
            view.fit_y();
        }
    }
    if w::menu_item(ui, "适配全部数据", true) {
        view.set_mode(ScopeMode::All);
        view.reset_axes();
    }
    ui.checkbox(&mut view.statistics, "统计表");
    let previous = view.fft_points;
    if view.domain != ScopeDomain::Time {
        ui.horizontal(|ui| {
            ui.label("FFT 点数");
            egui::ComboBox::from_id_salt("scope-fft-points")
                .width(82.0)
                .selected_text(previous.to_string())
                .show_ui(ui, |ui| {
                    for points in rtscope::FFT_POINTS {
                        ui.selectable_value(&mut view.fft_points, points, points.to_string());
                    }
                })
                .response
                .on_hover_text("使用当前视野内最新的原始采样点");
        });
    }
    if previous != view.fft_points {
        view.fit_y();
    }
    previous != view.fft_points
}
