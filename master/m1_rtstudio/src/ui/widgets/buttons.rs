use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnTone {
    Primary,
    Outline,
    Ghost,
    Danger,
    Subtle,
}

pub fn estimate_label_width(label: &str) -> f32 {
    label
        .chars()
        .map(|c| {
            if matches!(c, '.' | ':' | ',' | ';' | '!' | '|' | ' ') {
                4.5
            } else if c.is_ascii() {
                7.5
            } else {
                13.0
            }
        })
        .sum::<f32>()
        .ceil()
}

pub fn estimate_action_btn_width(labels: &[&str], has_icon: bool, compact_pad: bool) -> f32 {
    let text_w = labels
        .iter()
        .map(|lbl| estimate_label_width(lbl))
        .fold(0.0_f32, f32::max);
    let chrome = if compact_pad {
        if has_icon { 35.0 } else { 18.0 }
    } else if has_icon {
        46.0
    } else {
        26.0
    };
    (text_w + chrome + 6.0).ceil()
}

pub fn estimate_compact_btn_width(labels: &[&str], has_icon: bool) -> f32 {
    let text_w = labels
        .iter()
        .map(|lbl| estimate_label_width(lbl))
        .fold(0.0_f32, f32::max);
    let chrome = if has_icon { 35.0 } else { 18.0 };
    (text_w + chrome + 6.0).ceil()
}

pub fn action_btn(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_flex(label, icon, tone, disabled, false, false, on_click)
}

pub fn action_btn_fixed(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        false,
        false,
        Some(width_px),
        None,
        on_click,
    )
}

#[allow(dead_code)]
pub fn action_btn_with_tooltip(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label, icon, tone, disabled, false, false, None, tooltip, on_click,
    )
}

pub fn action_btn_flex_with_tooltip(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label, icon, tone, disabled, true, true, None, tooltip, on_click,
    )
}

pub fn action_btn_flex(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    flex_fill: bool,
    compact_pad: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        flex_fill,
        compact_pad,
        None,
        None,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn action_btn_fixed_opts(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    compact_pad: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        false,
        compact_pad,
        Some(width_px),
        tooltip,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn action_btn_build(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    flex_fill: bool,
    compact_pad: bool,
    fixed_width: Option<f32>,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
    let (bg, fg, border_c, hover_bg) = match tone {
        BtnTone::Primary => (
            pal::primary(),
            pal::primary_fg(),
            pal::primary_border(),
            pal::primary_hover(),
        ),
        BtnTone::Danger => (
            pal::DANGER_SOFT,
            pal::DANGER,
            pal::DANGER_BORDER,
            AdaptiveColor::rgb(0xFFD8D8, 0x471414),
        ),
        BtnTone::Subtle => (
            pal::MUTED_BG,
            pal::TEXT_PRIMARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
        ),
        BtnTone::Ghost => (
            pal::HOVER_CLEAR,
            pal::TEXT_SECONDARY,
            pal::HOVER_CLEAR,
            pal::HOVER_WHISPER,
        ),
        BtnTone::Outline => (
            pal::RAISED_BG,
            pal::TEXT_PRIMARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
        ),
    };

    let mut row = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .when(flex_fill, |s| {
            s.min_w(px(0.0)).max_w(relative(1.0)).overflow_hidden()
        })
        .when(compact_pad, |s| s.gap_1())
        .when(!compact_pad, |s| s.gap_1p5());
    if let Some(ic) = icon {
        row = row.child(
            icon_svg(ic, if compact_pad { 13.0 } else { 13.5 })
                .when(
                    ic == "loader-circle" && !nsh_core::element::reduce_motion(),
                    |svg| svg.animate_spin(),
                )
                .flex_shrink_0()
                .text_color(fg),
        );
    }
    if !lbl.is_empty() {
        let mut label_el = text(lbl.clone())
            .text_xs()
            .whitespace_nowrap()
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg);
        if flex_fill {
            label_el = label_el.min_w(px(0.0)).truncate();
        }
        row = row.child(label_el);
    }

    let mut b = button()
        .disabled(disabled)
        .app_class(if tone != BtnTone::Ghost {
            "shadow-2xs hover:shadow-xs transition-all duration-150 ease-out active:scale-[0.97]"
        } else {
            "transition-all duration-150 ease-out active:scale-[0.97]"
        })
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when_some(fixed_width, |s, w| s.w(px(w)).flex_shrink_0())
        .when(fixed_width.is_none() && flex_fill, |s| {
            s.flex_1().min_w(px(0.0))
        })
        .when(fixed_width.is_none() && !flex_fill, |s| s.flex_shrink_0())
        .h(px(28.0))
        .when(compact_pad, |s| s.px_2())
        .when(!compact_pad, |s| s.px_3())
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .when(!disabled, |s| {
            s.cursor(Cursor::Pointer)
                .hover(|h| h.bg(hover_bg))
                .active(|a| a.opacity(0.92))
        })
        .when(disabled, |s| s.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(row);

    if tone == BtnTone::Ghost {
        b = b.px_2();
    }
    let resolved_tip = tooltip
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| (flex_fill && lbl.chars().count() > 6).then(|| lbl.clone()));
    if let Some(tip) = resolved_tip {
        b = b.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(text(tip).text_xs().text_color(pal::TEXT_PRIMARY)),
        );
    }
    b.into_element()
}

pub fn compact_icon_btn(
    icon: &'static str,
    tip: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_icon_btn_stateful(icon, tip, active, false, on_click)
}

pub fn compact_icon_btn_stateful(
    icon: &'static str,
    tip: impl Into<String>,
    active: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let tip_str = tip.into();
    let is_danger = icon == "trash" || icon == "stop";
    let (bg, fg, border_c, hover_bg) = if is_danger {
        (
            pal::DANGER_SOFT,
            pal::DANGER,
            pal::DANGER_BORDER,
            pal::DANGER_SOFT,
        )
    } else if active {
        (
            pal::primary(),
            pal::primary_fg(),
            pal::primary_border(),
            pal::primary_hover(),
        )
    } else {
        (
            pal::RAISED_BG,
            pal::TEXT_SECONDARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
        )
    };
    let mut btn = button()
        .accessibility_label(tip_str.clone())
        .selected(active)
        .disabled(disabled)
        .app_class(
            "shadow-2xs hover:shadow-xs transition-all duration-150 ease-out active:scale-[0.95]",
        )
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(26.0))
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer).hover(move |h| {
                if is_danger {
                    h.opacity(0.85)
                } else {
                    h.bg(hover_bg)
                }
            })
        })
        .when(disabled, |b| b.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(icon_svg(icon, 13.5).text_color(fg));
    if !tip_str.is_empty() {
        btn = btn.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(
                    text(tip_str)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        );
    }
    btn.into_element()
}

pub fn sidebar_toggle_btn(
    ctx: &crate::ui::state::StudioCtx,
    area: impl Into<String>,
    target_name: impl Into<String>,
) -> AnyElement {
    let area = area.into();
    let target_name = target_name.into();
    let c = ctx.clone();
    dynamic(move || {
        let collapsed = c.is_sidebar_collapsed(&area);
        let c_press = c.clone();
        let area_press = area.clone();
        compact_icon_btn(
            if collapsed {
                "panel-left-open"
            } else {
                "panel-left-close"
            },
            if collapsed {
                format!("展开{target_name}")
            } else {
                format!("收起{target_name}")
            },
            false,
            move || c_press.toggle_sidebar_collapsed(&area_press),
        )
    })
    .into_element()
}

pub fn sidebar_rail_divider() -> AnyElement {
    view()
        .w_full()
        .py_1()
        .flex()
        .items_center()
        .justify_center()
        .child(view().w(px(22.0)).h(px(1.0)).bg(pal::BORDER))
        .into_element()
}

pub fn sidebar_rail_tooltip(title: impl Into<String>, subtitle: Option<String>) -> View {
    let mut col = view()
        .flex()
        .flex_col()
        .gap_0p5()
        .max_w(px(240.0))
        .px_2()
        .py_1()
        .rounded(px(5.5))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .app_class(crate::ui::theme::TOOLTIP_CLASS)
        .child(
            text(title.into())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        );
    if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
        col = col.child(text(sub).text_size(px(11.0)).text_color(pal::TEXT_MUTED));
    }
    col
}

pub fn compact_btn(
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(None, label, None, active, false, on_click)
}

pub fn compact_btn_fixed(
    width_px: f32,
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(Some(width_px), label, None, active, false, on_click)
}

pub fn compact_btn_with_icon(
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(None, label, icon, active, false, on_click)
}

pub fn compact_btn_with_icon_fixed(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(Some(width_px), label, icon, active, false, on_click)
}

pub fn compact_btn_stateful(
    fixed_width: Option<f32>,
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
    let fg = if active {
        pal::primary_fg()
    } else {
        pal::TEXT_SECONDARY
    };
    button()
        .selected(active)
        .disabled(disabled)
        .app_class(
            "shadow-2xs hover:shadow-xs transition-all duration-150 ease-out active:scale-[0.96]",
        )
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .overflow_hidden()
        .when_some(fixed_width, |b, w| b.w(px(w)))
        .h(px(24.0))
        .px_2()
        .rounded(px(6.0))
        .bg(if active {
            pal::primary()
        } else {
            pal::RAISED_BG
        })
        .border_1()
        .border_color(if active {
            pal::primary_border()
        } else {
            pal::control_border()
        })
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer).hover(|h| {
                h.bg(if active {
                    pal::primary_hover()
                } else {
                    pal::HOVER_SURFACE
                })
            })
        })
        .when(disabled, |b| b.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .when_some(icon, |b, icon| {
            b.gap_1()
                .child(icon_svg(icon, 13.).flex_shrink_0().text_color(fg))
        })
        .child(
            text(lbl)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg),
        )
        .into_element()
}

pub fn status_badge(label: impl Into<String>, tone: &str) -> AnyElement {
    let lbl = label.into();
    let is_live = matches!(tone, "success" | "warning" | "warn" | "danger" | "error");
    let pulse_danger = matches!(tone, "danger" | "error") && !nsh_core::element::reduce_motion();
    let (bg, border_c, fg) = match tone {
        "success" => (pal::SUCCESS_SOFT, pal::SUCCESS_BORDER, pal::SUCCESS),
        "warning" | "warn" => (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING),
        "danger" | "error" => (pal::DANGER_SOFT, pal::DANGER_BORDER, pal::DANGER),
        "info" | "blue" => (
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            pal::ACCENT_BLUE,
        ),
        _ => (pal::MUTED_BG, pal::BORDER, pal::TEXT_SECONDARY),
    };
    view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .child(
            view()
                .relative()
                .size(px(5.5))
                .flex_shrink_0()
                .when(is_live, |d| {
                    d.child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .when(pulse_danger, |r| r.app_class("animate-pulse"))
                            .absolute()
                            .inset(px(-2.0))
                            .rounded_full()
                            .bg(fg.opacity(0.24)),
                    )
                })
                .child(view().size(px(5.5)).rounded_full().bg(fg)),
        )
        .child(
            text(lbl)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ButtonStabilityProps {}

    #[component]
    fn ButtonStabilityFixture(
        _props: ButtonStabilityProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let active = signal(false);
        let fixed_w =
            estimate_action_btn_width(&["连接设备", "正在连接...", "断开设备"], true, false);
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(view().test_id("toggle-btn-state").on_press(move || {
                active.set(!active.get_untracked());
            }))
            .child(dynamic(move || {
                let on = active.get();
                action_btn_fixed(
                    fixed_w,
                    if on {
                        "正在连接..."
                    } else {
                        "连接设备"
                    },
                    Some("connection"),
                    if on {
                        BtnTone::Danger
                    } else {
                        BtnTone::Primary
                    },
                    false,
                    || {},
                )
            }))
            .child(dynamic(move || compact_btn("延音", active.get(), || {})))
            .child(text("锚点").text_xs())
    }

    #[test]
    fn buttons_keep_stable_geometry_across_tone_active_and_fixed_labels() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(480.0), px(80.0)));
        core.mount_root(&Root::new::<ButtonStabilityFixture>(
            ButtonStabilityProps::default,
        ));
        let mut items = core.commit().unwrap().items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("toggle-btn-state") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();

        let anchor_pos = |core: &Core<ApproxTextEngine>, items: &[MountItem]| {
            let id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == "锚点" && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap();
            let b = core.measure(id).unwrap();
            (b.page.x.0, b.page.y.0)
        };

        let before = anchor_pos(&core, &items);
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            items.extend(batch.items);
        }
        let after = anchor_pos(&core, &items);
        assert!(
            (before.0 - after.0).abs() < 0.5 && (before.1 - after.1).abs() < 0.5,
            "sibling anchor shifted from {before:?} to {after:?}"
        );
    }
}
