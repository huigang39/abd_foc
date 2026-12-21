use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnTone {
    Primary,
    Outline,
    Ghost,
    Danger,
    Subtle,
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

pub fn action_btn_with_tooltip(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(label, icon, tone, disabled, false, false, tooltip, on_click)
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
            pal::DANGER_SOFT,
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
        .when(compact_pad, |s| s.gap_1())
        .when(!compact_pad, |s| s.gap_1p5());
    if let Some(ic) = icon {
        row = row.child(icon_svg(ic, if compact_pad { 13.0 } else { 13.5 }).text_color(fg));
    }
    if !lbl.is_empty() {
        row = row.child(
            text(lbl)
                .text_xs()
                .font_weight(if tone == BtnTone::Primary {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(fg),
        );
    }

    let mut b = button()
        .disabled(disabled)
        .app_class("transition duration-150 ease-out active:scale-[0.97]")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .when(flex_fill, |s| s.flex_1().min_w(px(0.0)))
        .h(px(28.0))
        .when(compact_pad, |s| s.px_2())
        .when(!compact_pad, |s| s.px_3())
        .rounded(px(7.0))
        .bg(bg)
        .when(tone != BtnTone::Ghost, |s| {
            s.border_1().border_color(border_c).app_class("shadow-2xs")
        })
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
    if let Some(tip) = tooltip.filter(|s| !s.is_empty()) {
        b = b.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class("shadow-md")
                .child(text(tip.to_owned()).text_xs().text_color(pal::TEXT_PRIMARY)),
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
        .app_class("transition duration-150 ease-out active:scale-[0.95]")
        .flex()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded(px(6.0))
        .cursor(Cursor::Pointer)
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .hover(move |h| {
            if is_danger {
                h.opacity(0.85)
            } else {
                h.bg(hover_bg)
            }
        })
        .on_press(on_click)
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
                .app_class("shadow-md")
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

pub fn compact_btn(
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_with_icon(label, None, active, on_click)
}

pub fn compact_btn_with_icon(
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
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
        .app_class("transition duration-150 ease-out active:scale-[0.96]")
        .flex()
        .flex_row()
        .items_center()
        .h(px(24.0))
        .px_2()
        .rounded(px(6.0))
        .cursor(Cursor::Pointer)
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
        .hover(|h| {
            h.bg(if active {
                pal::primary_hover()
            } else {
                pal::HOVER_SURFACE
            })
        })
        .on_press(on_click)
        .when_some(icon, |b, icon| {
            b.gap_1().child(icon_svg(icon, 13.).text_color(fg))
        })
        .child(
            text(lbl)
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(fg),
        )
        .into_element()
}

pub fn status_badge(label: impl Into<String>, tone: &str) -> AnyElement {
    let lbl = label.into();
    let (bg, border_c, fg) = match tone {
        "success" => (pal::SUCCESS_SOFT, pal::SUCCESS_BORDER, pal::SUCCESS),
        "warning" => (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING),
        "danger" => (pal::DANGER_SOFT, pal::DANGER_BORDER, pal::DANGER),
        "info" | "blue" => (
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            pal::ACCENT_BLUE,
        ),
        _ => (pal::MUTED_BG, pal::BORDER, pal::TEXT_SECONDARY),
    };
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .child(view().size(px(5.5)).rounded_full().bg(fg))
        .child(
            text(lbl)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg),
        )
        .into_element()
}
