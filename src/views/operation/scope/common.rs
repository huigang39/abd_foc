use crate::{
    app::scope::{ScopeDomain, ScopeMode, ScopeView},
    gui::{self, Ui},
    widgets as w,
};
use abd_core::scope::{Signal, Signals};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarPart {
    Controls,
    View,
    Actions,
}
pub(crate) fn toolbar(
    ui: &mut Ui,
    status: &str,
    color: gui::Color32,
    mut body: impl FnMut(&mut Ui, ToolbarPart),
) {
    let show_status = ui.available_width() >= 760.0;
    ui.container(
        crate::toolkit::Style::row().w_fill().h(32).gap(6).items_center(),
        false,
        |ui| {
            body(ui, ToolbarPart::Controls);
            body(ui, ToolbarPart::View);
            ui.native.spacer();
            body(ui, ToolbarPart::Actions);
            if show_status {
                ui.container(crate::toolkit::Style::row().w(64).h(32).items_center(), false, |ui| {
                    ui.native.spacer();
                    w::pill(ui, status, color);
                });
            }
        },
    );
}

pub(crate) fn channels(
    ui: &mut Ui,
    signals: &Signals,
    available: impl FnOnce() -> Vec<Signal>,
    view: &mut ScopeView,
) -> Vec<(Signal, bool)> {
    let mut changes = Vec::new();
    let response = if ui.available_width() < 760.0 {
        w::icon_action(ui, crate::toolkit::IconName::List, "通道", w::Tone::Secondary)
    } else {
        w::action(ui, crate::toolkit::IconName::List, "通道", w::Tone::Secondary)
    };
    let ctx = ui.ctx().clone();
    let id = ui.id().with("channels");
    ui.native
        .popover(&response.native)
        .w(340)
        .children(|native| {
            let available = available();
            let mut popup = Ui { native, ctx, id };
            let ui = &mut popup;
            ui.horizontal(|ui| {
                if w::small(ui, "全选", w::Tone::Secondary).clicked() {
                    for signal in &available {
                        view.hidden.remove(&signal.style_key());
                    }
                    changes.extend(available.iter().cloned().map(|signal| (signal, true)));
                }
                if w::small(ui, "取消全选", w::Tone::Secondary).clicked() {
                    changes.extend(signals.items().iter().cloned().map(|signal| (signal, false)));
                }
            });
            if let Some(error) = &view.style_error {
                ui.colored_label(crate::theme::error(ui.ctx()), error);
            }
            let ctx = ui.ctx().clone();
            let id = ui.id().with("channel-list");
            ui.native.key(id, |native| {
                native
                    .list(available.len())
                    .row_height(40)
                    .h((available.len() as f32 * 40.0).min(480.0))
                    .show(|native, index| {
                        let signal = &available[index];
                        let mut ui = Ui {
                            native,
                            ctx: ctx.clone(),
                            id,
                        };
                        let mut selected = signals.items().contains(signal);
                        ui.push_id(signal.style_key(), |ui| {
                            ui.horizontal(|ui| {
                                if ui.checkbox(&mut selected, signal.label()).changed() {
                                    if selected {
                                        view.hidden.remove(&signal.style_key());
                                    }
                                    changes.push((signal.clone(), selected));
                                }
                                ui.native.spacer();
                                let style = w::small(ui, "样式", w::Tone::Ghost);
                                w::popover(ui, &style, 280.0, |ui| curve_style(ui, view, signal));
                            });
                        });
                    });
            });
        });
    changes
}
fn curve_style(ui: &mut Ui, view: &mut ScopeView, signal: &Signal) {
    let original = view.styles.get(signal);
    let mut style = original;
    ui.label(signal.label());
    let mut color = gui::color(view.color(ui.ctx(), signal));
    if ui.native.color_picker(&mut color).response().changed() {
        style.color = Some([
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
        ]);
    }
    ui.native.grid_cols(8).gap(4).children(|native| {
        for hex in [
            0x50b4d2, 0x3998db, 0x7b61c1, 0xc571b0, 0x4aa877, 0xd5a33e, 0xde7651, 0x7e8a9a,
        ] {
            let swatch = crate::toolkit::Color::hex(hex);
            if native
                .button("●")
                .text_color(swatch)
                .ghost()
                .size(25)
                .clicked()
            {
                color = swatch;
                style.color = Some([
                    (color.r * 255.) as u8,
                    (color.g * 255.) as u8,
                    (color.b * 255.) as u8,
                ]);
            }
        }
    });
    let mut automatic = style.color.is_none();
    if ui.checkbox(&mut automatic, "随主题").changed() {
        style.color = if automatic {
            None
        } else {
            Some([
                (color.r * 255.0).round() as u8,
                (color.g * 255.0).round() as u8,
                (color.b * 255.0).round() as u8,
            ])
        };
    }
    ui.label("线宽");
    ui.native.slider(&mut style.width, 0.5..=4.0).step(0.5);
    for pattern in [
        abd_core::scope::LinePattern::Solid,
        abd_core::scope::LinePattern::Dashed,
        abd_core::scope::LinePattern::Dotted,
    ] {
        ui.native
            .radio(&mut style.pattern, pattern, pattern.label());
    }
    ui.checkbox(&mut style.show_points, "显示数据点");
    if style.show_points {
        ui.label("点大小");
        ui.native.slider(&mut style.point_size, 3.0..=10.0).step(1.0);
    }
    if w::secondary(ui, "恢复默认").clicked() {
        style = Default::default();
    }
    if style != original {
        view.styles.set(signal, style);
        view.style_error = crate::store::save_scope_style(signal, style).err();
    }
}

pub(crate) fn frequency_action(ui: &mut gui::Ui, view: &mut ScopeView) {
    let frequency = view.domain != ScopeDomain::Time;
    if gui::Response::new(
        ui.native
            .button("频域")
            .icon(crate::toolkit::IconName::Spectrum)
            .icon_only()
            .size(32)
            .ghost()
            .selected(frequency)
            .response(),
        ui.ctx(),
    )
    .on_hover_text("同时显示时域波形和频谱")
    .clicked()
    {
        view.domain = if frequency {
            ScopeDomain::Time
        } else {
            ScopeDomain::Split
        };
    }
}

pub(crate) fn statistics_action(ui: &mut gui::Ui, view: &mut ScopeView) {
    if gui::Response::new(
        ui.native
            .button("统计表")
            .icon(crate::toolkit::IconName::Table)
            .icon_only()
            .size(32)
            .ghost()
            .selected(view.statistics)
            .response(),
        ui.ctx(),
    )
    .on_hover_text("显示或隐藏统计表悬浮窗")
    .clicked()
    {
        view.statistics = !view.statistics;
        if !view.statistics {
            view.statistics_drag = None;
        }
    }
}

pub(crate) fn view_controls(ui: &mut gui::Ui, view: &mut ScopeView) {
    let mut mode = view.mode;
    let options = [
        (ScopeMode::All, "全览"),
        (ScopeMode::Follow, "跟随"),
        (ScopeMode::Manual, "手动"),
    ];
    if ui.available_width() < 900. {
        w::combo("scope-window-mode")
            .width(72.)
            .selected_text(
                options
                    .iter()
                    .find(|(m, _)| *m == mode)
                    .map_or("", |(_, s)| *s),
            )
            .show_ui(ui, |ui| {
                for (choice, label) in options {
                    ui.selectable_value(&mut mode, choice, label);
                }
            });
    } else {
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
    }
    view.set_mode(mode);
    let speed = (view.window_seconds * 0.02).max(1e-9);
    let width = if ui.available_width() < 760. {
        64.
    } else {
        88.
    };
    ui.add_enabled_ui(mode == ScopeMode::Follow, |ui| {
        ui.add_sized(
            [width, crate::theme::CONTROL_HEIGHT],
            w::input(
                gui::DragValue::new(&mut view.window_seconds)
                    .range(1e-9..=1e15)
                    .speed(speed)
                    .max_decimals(0)
                    .suffix(" s"),
            ),
        )
        .on_hover_text("显示时长");
    });
}
pub(crate) fn navigation_actions(ui: &mut gui::Ui, view: &mut ScopeView, paused: bool) -> bool {
    let toggle_pause = w::icon_action(
        ui,
        if paused {
            crate::toolkit::IconName::Play
        } else {
            crate::toolkit::IconName::Pause
        },
        if paused { "继续" } else { "暂停" },
        if paused {
            w::Tone::Primary
        } else {
            w::Tone::Ghost
        },
    )
    .on_hover_text("空格暂停 / 继续显示；后台计算与采集继续。")
    .clicked();
    if w::icon_action(
        ui,
        if view.fullscreen {
            crate::toolkit::IconName::Shrink
        } else {
            crate::toolkit::IconName::Expand
        },
        if view.fullscreen {
            "退出全屏"
        } else {
            "全屏"
        },
        if view.fullscreen {
            w::Tone::Primary
        } else {
            w::Tone::Ghost
        },
    )
    .on_hover_text("F11 全屏 · Esc 返回")
    .clicked()
    {
        view.fullscreen = !view.fullscreen;
    }
    toggle_pause
}

pub(crate) fn display(ui: &mut gui::Ui, view: &mut ScopeView) -> bool {
    ui.horizontal(|ui| {
        ui.label("时间轴");
        gui::ComboBox::from_id_salt("scope-time-axis")
            .width(112.0)
            .selected_text(if view.time_axis == crate::app::scope::TimeAxis::Absolute { "绝对时间" } else { "相对时间" })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut view.time_axis, crate::app::scope::TimeAxis::Relative, "相对时间");
                ui.add_enabled_ui(view.time_origin_unix_s.is_some(), |ui| {
                    ui.selectable_value(&mut view.time_axis, crate::app::scope::TimeAxis::Absolute, "绝对时间");
                });
            });
    });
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
    let previous = view.fft_points;
    if view.domain != ScopeDomain::Time {
        ui.horizontal(|ui| {
            ui.label("FFT 点数");
            gui::ComboBox::from_id_salt("scope-fft-points")
                .width(82.0)
                .selected_text(previous.to_string())
                .show_ui(ui, |ui| {
                    for points in abd_core::scope::FFT_POINTS {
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
