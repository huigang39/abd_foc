use crate::{
    canvas_plot::paint_value_slider_canvas,
    format::{format_range_bounds, format_si_scaled, parse_si_input},
    theme::{dark, icon_svg, pal},
};
use nsh_base::{PopoverEvent, button, popover, tab, tabs};
use nsh_core::{
    element::{ClaimRequest, ResponderEvent, TouchClaim, canvas, input, next_frame, scroll},
    prelude::*,
};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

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
    let lbl = label.into();
    let (bg, fg, border_c, hover_bg) = match tone {
        BtnTone::Primary => (
            pal::PRIMARY,
            pal::PRIMARY_FG,
            pal::PRIMARY_BORDER,
            pal::PRIMARY_HOVER,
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
            pal::CONTROL_BORDER,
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
            pal::CONTROL_BORDER,
            pal::HOVER_SURFACE,
        ),
    };

    let mut row = view().flex().flex_row().items_center().gap_1p5();
    if let Some(ic) = icon {
        row = row.child(icon_svg(ic, 13.5).text_color(fg));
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
        .h(px(28.0))
        .px_3()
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
    b.into_element()
}

pub fn compact_btn(
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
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
        .bg(if active { pal::PRIMARY } else { pal::RAISED_BG })
        .border_1()
        .border_color(if active {
            pal::PRIMARY_BORDER
        } else {
            pal::CONTROL_BORDER
        })
        .hover(|h| {
            h.bg(if active {
                pal::PRIMARY_HOVER
            } else {
                pal::HOVER_SURFACE
            })
        })
        .on_press(on_click)
        .child(
            text(lbl)
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active {
                    pal::PRIMARY_FG
                } else {
                    pal::TEXT_SECONDARY
                }),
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

/// NSH Gallery `Tabs` (`tabsLook` in `nsh-gallery-ui/look/tabs.tsx`):
/// Sunk capsule track (`--track`: `#E9EAED` / `#33363C`) with a persistent mounted `nsh_base::tabs`
/// whose `--field` (`#FFFFFF` / `#16191F`) pill thumb springs natively (`280ms / 0.85 damping`)
/// across tabs without unmounting!
pub fn tabs_bar_reactive(
    current: impl Fn() -> String + Clone + 'static,
    options: &[(&str, &str)],
    compact: bool,
    fill: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let track_h = if compact { 26.0 } else { 30.0 };
    let inset_px = if compact { 2.5 } else { 3.0 };
    let pad_x = if compact { 9.0 } else { 11.5 };
    let ind_cls = if compact {
        "inset-y-[2.5px] rounded-full shadow-2xs"
    } else {
        "inset-y-[3px] rounded-full shadow-2xs"
    };

    let mut wrap = tabs()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .h(px(track_h))
        .p(px(inset_px))
        .gap(px(2.0))
        .rounded_full()
        .bg(pal::TRACK_BG)
        .when(fill, |s| s.w_full())
        .indicator_class(ind_cls)
        .indicator_style(|s| s.bg(pal::THUMB_BG).border_1().border_color(pal::BORDER));

    for (val, lbl) in options {
        let v_sel = (*val).to_owned();
        let v_hov = v_sel.clone();
        let v_txt = v_sel.clone();
        let v_press = v_sel.clone();
        let cur_sel = current.clone();
        let cur_hov = current.clone();
        let cur_txt = current.clone();
        let cb = on_select.clone();

        wrap = wrap.child(
            tab()
                .selected(move || cur_sel() == v_sel)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .when(fill, |s| s.flex_1())
                .h_full()
                .px(px(pad_x))
                .rounded_full()
                .cursor(Cursor::Pointer)
                // Critical: `rank::HOVER (34) > rank::SELECTED (32)` in nsh-core!
                // Binding hover reactively to `HOVER_CLEAR` when selected ensures zero gray veil over the arriving white thumb!
                .hover(|h| {
                    h.bg(move || {
                        if cur_hov() == v_hov {
                            pal::HOVER_CLEAR
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .active(|a| a.opacity(0.78))
                .on_press(move || cb(v_press.clone()))
                .child(
                    // Constant `FontWeight::MEDIUM` (`500`) + `transition-colors` directly on `Text`
                    // enables `nsh-core`'s smooth `Live::recolor` track without re-typesetting or width jitter!
                    text((*lbl).to_owned())
                        .app_class("transition-colors duration-200 ease-out")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if cur_txt() == v_txt {
                                pal::TEXT_PRIMARY
                            } else {
                                pal::TEXT_MUTED
                            }
                        }),
                ),
        );
    }
    wrap.into_element()
}

/// NSH Gallery `Underlined` (`underlineTabsLook` in `nsh-gallery-ui/look/tabs.tsx`):
/// Tabs over a full-width `1px` bottom hairline (`--line`), with a `2px` accent bottom underline
/// that springs and stretches natively to the selected tab (`active:opacity-70`, hover whisper on unselected).
pub fn underline_tabs_bar_reactive(
    current: impl Fn() -> String + Clone + 'static,
    options: &[(&str, &str)],
    fill: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let mut strip = tabs()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .pt(px(2.0))
        .when(fill, |s| s.w_full())
        .indicator_class("bottom-0 h-[2px] rounded-[1px]")
        .indicator_style(|s| s.bg(pal::BRAND_INK));

    for (val, lbl) in options {
        let v_sel = (*val).to_owned();
        let v_hov = v_sel.clone();
        let v_txt = v_sel.clone();
        let v_press = v_sel.clone();
        let cur_sel = current.clone();
        let cur_hov = current.clone();
        let cur_txt = current.clone();
        let cb = on_select.clone();

        strip = strip.child(
            tab()
                .selected(move || cur_sel() == v_sel)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .when(fill, |s| s.flex_1())
                .h(px(28.0))
                .px(px(10.0))
                .mb(px(4.0))
                .rounded(px(7.0))
                .cursor(Cursor::Pointer)
                .hover(|h| {
                    h.bg(move || {
                        if cur_hov() == v_hov {
                            pal::HOVER_CLEAR
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .active(|a| a.opacity(0.70))
                .on_press(move || cb(v_press.clone()))
                .child(
                    text((*lbl).to_owned())
                        .app_class("transition-colors duration-200 ease-out")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if cur_txt() == v_txt {
                                pal::TEXT_PRIMARY
                            } else {
                                pal::TEXT_MUTED
                            }
                        }),
                ),
        );
    }

    view()
        .relative()
        .w_full()
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(1.0))
                .bg(pal::BORDER),
        )
        .child(strip)
        .into_element()
}

pub fn segmented_bar(
    current: &str,
    options: &[(&str, &str)],
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let cur_owned = current.to_owned();
    tabs_bar_reactive(move || cur_owned.clone(), options, true, false, on_select)
}

pub fn kpi_tile(
    label: impl Into<String>,
    value: impl Into<String>,
    unit: impl Into<String>,
    _sub: Option<String>,
) -> AnyElement {
    let lbl = label.into();
    let val = value.into();
    let u = unit.into();
    view()
        .flex()
        .flex_col()
        .justify_between()
        .flex_1()
        .min_w(px(128.0))
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(pal::CARD_SUBTLE)
        .border_1()
        .border_color(pal::BORDER)
        .gap_1()
        .child(
            text(lbl)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_1()
                .child(
                    text(val)
                        .app_class("tabular-nums")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!u.is_empty(), |s| {
                    s.child(text(u).text_xs().text_color(pal::TEXT_FAINT))
                }),
        )
        .into_element()
}

pub fn section_card(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
) -> AnyElement {
    section_card_stateful(title, subtitle, header_right, body, true)
}

pub fn section_card_stateful(
    title: impl Into<String>,
    _subtitle: impl Into<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
    card_enabled: bool,
) -> AnyElement {
    let t = title.into();

    let mut card = view()
        .app_class("shadow-2xs transition duration-150 ease-out")
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(12.0))
        .bg(if card_enabled {
            pal::CARD_BG
        } else {
            pal::MUTED_BG
        })
        .border_1()
        .border_color(if card_enabled {
            pal::CONTROL_BORDER
        } else {
            pal::BORDER
        })
        .overflow_hidden();

    if !t.is_empty() || header_right.is_some() {
        let mut hdr = view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3p5()
            .py_2()
            .bg(if card_enabled {
                pal::CARD_BG
            } else {
                pal::MUTED_BG
            })
            .border_b_1()
            .border_color(pal::BORDER);
        if !t.is_empty() {
            hdr = hdr.child(
                text(t)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if card_enabled {
                        pal::TEXT_PRIMARY
                    } else {
                        pal::TEXT_MUTED
                    }),
            );
        } else {
            hdr = hdr.child(view());
        }
        if let Some(r) = header_right {
            hdr = hdr.child(r);
        }
        card = card.child(hdr);
    }

    let mut body_wrap = view()
        .app_class("transition-opacity duration-150 ease-out")
        .flex()
        .flex_col()
        .w_full()
        .p_3p5()
        .gap_3()
        .child(body);
    if !card_enabled {
        body_wrap = body_wrap
            .opacity(0.46_f32)
            .pointer_events(PointerEvents::None);
    }

    card.child(body_wrap).into_element()
}

pub fn field_cell(
    label: impl Into<String>,
    _hint: impl Into<String>,
    error: Option<String>,
    control: AnyElement,
) -> AnyElement {
    let lbl = label.into();

    let mut col = view().flex().flex_col().gap_1().min_w(px(170.0)).flex_1();
    if !lbl.is_empty() {
        col = col.child(
            text(lbl)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        );
    }
    col = col.child(control);
    if let Some(err) = error.filter(|s| !s.is_empty()) {
        col = col.child(text(err).text_xs().text_color(pal::DANGER));
    }
    col.into_element()
}

pub fn num_input_box(
    val: Option<f64>,
    unit: &str,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
    readonly: bool,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let canonical_unit = unit.to_owned();
    let (init_txt, init_unit, init_scale) = format_si_scaled(val, &canonical_unit);
    let draft = signal(init_txt.clone());
    let committed_draft = Rc::new(RefCell::new(init_txt.clone()));
    let disp_unit_sig = signal(init_unit);
    let scale_sig = signal(init_scale);
    let range_tip = format_range_bounds(min, exclusive_min, max);
    let cb_blur = on_commit.clone();
    let cb_sub = on_commit;

    let mut box_row = view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(if readonly { pal::MUTED_BG } else { pal::FIELD_BG })
        .border_1()
        .border_color(if readonly {
            pal::BORDER
        } else {
            pal::FIELD_BORDER
        })
        .when(!readonly, |s| s.hover(|h| h.border_color(pal::BORDER_STRONG)));

    if readonly {
        box_row = box_row.child(
            view().flex_1().child(
                text(init_txt)
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            ),
        );
    } else {
        let cu_sub = canonical_unit.clone();
        let cu_blur = canonical_unit;
        let cd_sub = Rc::clone(&committed_draft);
        let cd_blur = committed_draft;

        box_row = box_row.child(
            input()
                .app_class("tabular-nums")
                .flex_1()
                .min_w(px(50.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .value(move || draft.get())
                .placeholder(if range_tip != "-" {
                    range_tip.clone()
                } else {
                    "0".into()
                })
                .on_change(move |s: &str| {
                    draft.set(s.to_owned());
                })
                .on_submit(move |s: &str| {
                    if let Some(parsed) = parse_si_input(s, scale_sig.get_untracked(), &cu_sub) {
                        let (next_txt, next_u, next_sc) = format_si_scaled(Some(parsed), &cu_sub);
                        *cd_sub.borrow_mut() = next_txt.clone();
                        draft.set(next_txt);
                        disp_unit_sig.set(next_u);
                        scale_sig.set(next_sc);
                        cb_sub(parsed);
                    }
                })
                .on_blur(move || {
                    let cur = draft.get_untracked();
                    if cur.trim() == cd_blur.borrow().as_str() {
                        return;
                    }
                    if let Some(parsed) = parse_si_input(&cur, scale_sig.get_untracked(), &cu_blur)
                    {
                        let (next_txt, next_u, next_sc) = format_si_scaled(Some(parsed), &cu_blur);
                        *cd_blur.borrow_mut() = next_txt.clone();
                        draft.set(next_txt);
                        disp_unit_sig.set(next_u);
                        scale_sig.set(next_sc);
                        cb_blur(parsed);
                    } else {
                        draft.set(cd_blur.borrow().clone());
                    }
                }),
        );
    }

    box_row
        .child(
            text(move || SharedString::from(disp_unit_sig.get()))
                .app_class("tabular-nums")
                .text_xs()
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

fn nice_slider_span(raw: f64) -> f64 {
    let v = raw.abs().max(0.1);
    let exp = 10.0_f64.powf(v.log10().floor());
    let norm = v / exp;
    let mult = if norm <= 1.0 {
        1.0
    } else if norm <= 1.5 {
        1.5
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 3.0 {
        3.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * exp
}

#[derive(Clone, Copy, Default)]
struct ValueSliderDragState {
    active: bool,
    moved: bool,
    start_x: f32,
    last_x: f32,
    raw_val: f64,
    visual_span: f64,
}

/// GPUI `abd_foc`'s combined bipolar drag-slider + single-click inline text input (`Kind::ValueSlider`, `render.rs:756`).
/// - Drag left/right to adjust smoothly across `-span..=span` (hold `Shift` for `0.1x` fine micro-tuning).
/// - Single-click without dragging to switch in-place into a focused inline numeric input (`Enter` or blur commits).
pub fn value_slider_box(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    unit_sig: Memo<String>,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let editing = signal(false);
    let dragging = signal(false);
    let locked_span = signal(None::<f64>);
    let hovered = signal(false);
    let box_w = signal(220.0_f32);
    let edit_scale = signal(1.0_f64);
    let edit_unit_disp = signal(String::new());
    let draft = signal(String::new());
    let drag_state = Rc::new(RefCell::new(ValueSliderDragState::default()));
    let input_ref = element_ref();

    let cb_drag = on_change.clone();
    let cb_rel = on_change.clone();
    let cb_sub = on_change.clone();
    let cb_blur = on_change;

    let active_span = computed(move || {
        if let Some(sp) = locked_span.get() {
            let v = val_sig.get().abs();
            if v > sp {
                nice_slider_span(v * 1.15)
            } else {
                sp
            }
        } else {
            let v = val_sig.get();
            nice_slider_span(base_span_sig.get().max(v.abs() * 1.25))
        }
    });

    view()
        .w_full()
        .h(px(36.0))
        .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            let w = b.size.width.0.max(60.0);
            if (w - box_w.get_untracked()).abs() >= 1.0 {
                box_w.set(w);
            }
        })
        .child(dynamic(move || {
            if editing.get() {
                let u_base_s = unit_sig.get();
                let u_base_b = u_base_s.clone();
                let u_txt = edit_unit_disp.get();
                let cb_s = cb_sub.clone();
                let cb_b = cb_blur.clone();
                return view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .size_full()
                    .px_2p5()
                    .gap_1p5()
                    .rounded(px(7.0))
                    .bg(pal::FIELD_BG)
                    .border_1()
                    .border_color(pal::PRIMARY_BORDER)
                    .overflow_hidden()
                    .child(
                        input()
                            .element_ref(&input_ref)
                            .app_class("tabular-nums")
                            .flex_1()
                            .min_w(px(40.0))
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .bg(AdaptiveColor::TRANSPARENT)
                            .value(move || draft.get())
                            .placeholder("输入目标值 (支持 K / m)…")
                            .on_change(move |s: &str| draft.set(s.to_owned()))
                            .on_submit(move |s: &str| {
                                if let Some(mut parsed) =
                                    parse_si_input(s, edit_scale.get_untracked(), &u_base_s)
                                    && parsed.is_finite()
                                {
                                    if parsed.abs() < 1e-12 {
                                        parsed = 0.0;
                                    }
                                    val_sig.set(parsed);
                                    cb_s(parsed);
                                }
                                editing.set(false);
                                interacting_sig.set(false);
                            })
                            .on_blur(move || {
                                if !editing.get_untracked() {
                                    return;
                                }
                                let cur = draft.get_untracked();
                                if let Some(mut parsed) =
                                    parse_si_input(&cur, edit_scale.get_untracked(), &u_base_b)
                                    && parsed.is_finite()
                                {
                                    if parsed.abs() < 1e-12 {
                                        parsed = 0.0;
                                    }
                                    val_sig.set(parsed);
                                    cb_b(parsed);
                                }
                                editing.set(false);
                                interacting_sig.set(false);
                            }),
                    )
                    .when(!u_txt.is_empty(), |r| {
                        r.child(
                            text(u_txt)
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                        )
                    })
                    .into_element();
            }

            let ds_grant = Rc::clone(&drag_state);
            let ds_move = Rc::clone(&drag_state);
            let ds_rel = Rc::clone(&drag_state);
            let ds_term = Rc::clone(&drag_state);
            let cb_m = cb_drag.clone();
            let cb_r = cb_rel.clone();
            let in_ref_focus = input_ref.clone();

            view()
                .size_full()
                .cursor(Cursor::EwResize)
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                    req.claim();
                }))
                .keep_touches(true)
                .on_responder_grant(move |e: &ResponderEvent| {
                    let cur_v = val_sig.get_untracked();
                    let sp = nice_slider_span(base_span_sig.get_untracked().max(cur_v.abs() * 1.25));
                    interacting_sig.set(true);
                    locked_span.set(Some(sp));
                    *ds_grant.borrow_mut() = ValueSliderDragState {
                        active: true,
                        moved: false,
                        start_x: e.gesture.delta.x.0,
                        last_x: e.gesture.delta.x.0,
                        raw_val: cur_v,
                        visual_span: sp,
                    };
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let mut st = ds_move.borrow_mut();
                    if !st.active {
                        return;
                    }
                    let gx = e.gesture.delta.x.0;
                    if !st.moved {
                        if (gx - st.start_x).abs() < 1.5 {
                            return;
                        }
                        st.moved = true;
                        st.last_x = gx;
                        dragging.set(true);
                    }
                    let dx = f64::from(gx - st.last_x);
                    if dx.abs() < 1e-6 {
                        return;
                    }
                    st.last_x = gx;
                    let w = f64::from((box_w.get_untracked() - 4.0).max(48.0));
                    let full_range = (st.visual_span * 2.0).max(1e-6);
                    let scale = if e.modifiers.shift { 0.1 } else { 1.0 };
                    st.raw_val += (dx / w) * full_range * scale;
                    let decimals = (4.0 - st.visual_span.log10().floor()).clamp(1.0, 4.0);
                    let factor = 10.0_f64.powf(decimals);
                    let mut next = (st.raw_val * factor).round() / factor;
                    if next.abs() < 1e-12 {
                        next = 0.0;
                    }
                    let visual_span = st.visual_span;
                    drop(st);
                    if next.abs() > visual_span {
                        locked_span.set(Some(nice_slider_span(next.abs() * 1.15)));
                    }
                    if (val_sig.get_untracked() - next).abs() > 1e-12 {
                        val_sig.set(next);
                        cb_m(next);
                    }
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    let st = *ds_rel.borrow();
                    ds_rel.borrow_mut().active = false;
                    dragging.set(false);
                    locked_span.set(None);
                    if st.active && !st.moved {
                        let cur_v = val_sig.get_untracked();
                        let cur_u = unit_sig.get_untracked();
                        let use_si = cur_v.abs() >= 1000.0
                            || (cur_v != 0.0 && cur_v.abs() <= 0.001);
                        if use_si {
                            let (txt, disp_u, sc) = format_si_scaled(Some(cur_v), &cur_u);
                            draft.set(txt);
                            edit_unit_disp.set(disp_u);
                            edit_scale.set(sc);
                        } else {
                            let (txt, _, _) = format_si_scaled(Some(cur_v), "%");
                            draft.set(txt);
                            edit_unit_disp.set(cur_u);
                            edit_scale.set(1.0);
                        }
                        editing.set(true);
                        let r = in_ref_focus.clone();
                        spawn(async move {
                            next_frame().await;
                            r.focus();
                        });
                    } else {
                        interacting_sig.set(false);
                        if st.moved {
                            cb_r(val_sig.get_untracked());
                        }
                    }
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    ds_term.borrow_mut().active = false;
                    dragging.set(false);
                    locked_span.set(None);
                    interacting_sig.set(false);
                })
                .child(
                    canvas(move || {
                        paint_value_slider_canvas(
                            box_w.get(),
                            36.0,
                            val_sig.get(),
                            active_span.get(),
                            &unit_sig.get(),
                            dragging.get(),
                            hovered.get(),
                            dark(),
                        )
                    })
                    .size_full(),
                )
                .into_element()
        }))
        .into_element()
}

pub fn text_input_box(
    val: &str,
    placeholder: &str,
    readonly: bool,
    on_commit: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let initial = val.to_owned();
    let ph = placeholder.to_owned();
    let draft = signal(initial.clone());
    let cb_sub = on_commit.clone();
    let cb_blur = on_commit;

    let mut box_row = view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .rounded(px(7.0))
        .bg(if readonly { pal::MUTED_BG } else { pal::FIELD_BG })
        .border_1()
        .border_color(if readonly {
            pal::BORDER
        } else {
            pal::FIELD_BORDER
        })
        .when(!readonly, |s| s.hover(|h| h.border_color(pal::BORDER_STRONG)));

    if readonly {
        box_row = box_row.child(
            text(if initial.is_empty() {
                "-".into()
            } else {
                initial
            })
            .text_xs()
            .text_color(pal::TEXT_SECONDARY),
        );
    } else {
        box_row = box_row.child(
            input()
                .w_full()
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .value(move || draft.get())
                .placeholder(ph)
                .on_change(move |s: &str| {
                    draft.set(s.to_owned());
                })
                .on_submit(move |s: &str| {
                    cb_sub(s.to_owned());
                })
                .on_blur(move || {
                    cb_blur(draft.get_untracked());
                }),
        );
    }
    box_row.into_element()
}

pub fn live_search_box(
    search_sig: Signal<String>,
    placeholder: impl Into<String>,
    width_px: f32,
) -> AnyElement {
    let ph = placeholder.into();
    view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w(px(width_px))
        .h(px(28.0))
        .px_2p5()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(pal::FIELD_BG)
        .border_1()
        .border_color(pal::FIELD_BORDER)
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT))
        .child(
            input()
                .flex_1()
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .value(move || search_sig.get())
                .placeholder(ph)
                .on_change(move |s: &str| search_sig.set(s.to_owned())),
        )
        .into_element()
}

/// Searchable popover dropdown selector styled in NSH Gallery `listboxLook` + `popIn` spring entrance!
pub fn dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let open = signal(false);
    let filter_q = signal(String::new());
    let opts_vec: Vec<Value> = options
        .iter()
        .filter(|o| {
            !matches!(o["value"].as_str(), Some("unselected" | "unconfirmed"))
                && !matches!(
                    o["label"].as_str(),
                    Some("尚未确定" | "待确定" | "尚未确认" | "未确认" | "未选择")
                )
        })
        .cloned()
        .collect();
    let cur_clone = current.clone();
    let on_sel = Rc::new(on_select);

    let selected_label = opts_vec
        .iter()
        .find(|o| values_loose_eq(&o["value"], &cur_clone))
        .and_then(|o| o["label"].as_str())
        .map(str::to_owned)
        .or_else(|| {
            cur_clone
                .as_str()
                .filter(|s| !s.is_empty() && !matches!(*s, "unselected" | "unconfirmed"))
                .map(str::to_owned)
        });

    let disp = selected_label
        .clone()
        .unwrap_or_else(|| placeholder.to_owned());
    let is_placeholder = selected_label.is_none();
    let searchable = opts_vec.len() > 7;

    let trigger = view()
        .focusable(true)
        .role(AccessibilityRole::Button)
        .app_class("shadow-2xs transition duration-150 ease-out active:scale-[0.985]")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .max_w(px(max_width))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(7.0))
        .cursor(Cursor::Pointer)
        .bg(move || {
            if open.get() {
                pal::HOVER_SURFACE
            } else {
                pal::RAISED_BG
            }
        })
        .border_1()
        .border_color(pal::CONTROL_BORDER)
        .hover(|h| h.bg(pal::HOVER_SURFACE))
        .child(
            text(disp)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if is_placeholder {
                    pal::TEXT_FAINT
                } else {
                    pal::TEXT_PRIMARY
                }),
        )
        .child(
            view()
                .app_class("transition-transform duration-150 ease-out")
                .rotate(move || if open.get() { deg(180.0) } else { deg(0.0) })
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_MUTED)),
        );

    popover()
        .open(move || open.get())
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(4.0))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                if *next {
                    filter_q.set(String::new());
                }
                open.set(*next);
            }
        })
        .trigger(trigger)
        .child(
            view()
                .app_class("shadow-lg transition duration-150 ease-out starting:opacity-0 starting:scale-95")
                .flex()
                .flex_col()
                .min_w(px(210.0))
                .max_w(px(max_width.max(280.0)))
                .max_h(px(300.0))
                .p(px(6.0))
                .gap_1()
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::CONTROL_BORDER)
                .when(searchable, |s| {
                    s.child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(28.0))
                            .px_2()
                            .gap_1p5()
                            .rounded(px(6.0))
                            .bg(pal::FIELD_BG)
                            .border_1()
                            .border_color(pal::FIELD_BORDER)
                            .child(icon_svg("search", 12.5).text_color(pal::TEXT_FAINT))
                            .child(
                                input()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(pal::TEXT_PRIMARY)
                                    .bg(AdaptiveColor::TRANSPARENT)
                                    .value(move || filter_q.get())
                                    .placeholder("筛选选项…")
                                    .on_change(move |q: &str| filter_q.set(q.to_owned())),
                            ),
                    )
                })
                .child(
                    scroll()
                        .max_h(px(250.0))
                        .child(dynamic(move || {
                            let q = filter_q.get().trim().to_ascii_lowercase();
                            let mut list = view().flex().flex_col().gap_0p5();
                            for opt in &opts_vec {
                                let lbl = opt["label"].as_str().unwrap_or("-");
                                let note = opt["note"].as_str().unwrap_or("");
                                if !q.is_empty()
                                    && !lbl.to_ascii_lowercase().contains(&q)
                                    && !note.to_ascii_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let is_sel = values_loose_eq(&opt["value"], &cur_clone);
                                let val_to_emit = opt["value"].clone();
                                let cb = Rc::clone(&on_sel);
                                list = list.child(
                                    button()
                                        .selected(is_sel)
                                        .app_class("transition-colors duration-100 ease-out")
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .w_full()
                                        .px_2()
                                        .py_1p5()
                                        .gap_2p5()
                                        .rounded(px(6.0))
                                        .cursor(Cursor::Pointer)
                                        .bg(if is_sel {
                                            pal::BRAND_SOFT
                                        } else {
                                            AdaptiveColor::TRANSPARENT
                                        })
                                        .hover(|h| {
                                            if !is_sel {
                                                h.bg(pal::HOVER_SURFACE)
                                            } else {
                                                h
                                            }
                                        })
                                        .on_press(move || {
                                            open.set(false);
                                            cb(val_to_emit.clone());
                                        })
                                        .child(
                                            view()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    view()
                                                        .w(px(13.0))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .when(is_sel, |c| {
                                                            c.child(
                                                                icon_svg("check", 12.0)
                                                                    .text_color(pal::BRAND_INK),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    text(lbl.to_owned())
                                                        .text_xs()
                                                        .font_weight(if is_sel {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::NORMAL
                                                        })
                                                        .text_color(pal::TEXT_PRIMARY),
                                                ),
                                        )
                                        .when(!note.is_empty(), |r| {
                                            r.child(
                                                text(note.to_owned())
                                                    .text_xs()
                                                    .text_color(pal::TEXT_FAINT),
                                            )
                                        }),
                                );
                            }
                            list.into_element()
                        })),
                ),
        )
        .into_element()
}

pub fn multi_chip_selector(
    selected_values: &[Value],
    options: &[Value],
    on_change: impl Fn(Vec<Value>) + Clone + 'static,
) -> AnyElement {
    let mut wrap = view().flex().flex_row().flex_wrap().items_center().gap_1p5();
    for opt in options {
        let val = opt["value"].clone();
        let lbl = opt["label"].as_str().unwrap_or("-").to_owned();
        let note = opt["note"].as_str().unwrap_or("").to_owned();
        let active = selected_values.iter().any(|v| values_loose_eq(v, &val));
        let cur_vec = selected_values.to_vec();
        let cb = on_change.clone();
        let disp = if note.is_empty() {
            lbl
        } else {
            format!("{lbl} · {note}")
        };
        wrap = wrap.child(
            button()
                .selected(active)
                .app_class("shadow-2xs transition duration-150 ease-out active:scale-[0.97]")
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .h(px(28.0))
                .px_3()
                .rounded(px(7.0))
                .cursor(Cursor::Pointer)
                .bg(if active { pal::PRIMARY } else { pal::RAISED_BG })
                .border_1()
                .border_color(if active {
                    pal::PRIMARY_BORDER
                } else {
                    pal::CONTROL_BORDER
                })
                .hover(|h| {
                    h.bg(if active {
                        pal::PRIMARY_HOVER
                    } else {
                        pal::HOVER_SURFACE
                    })
                })
                .on_press(move || {
                    let mut next = cur_vec.clone();
                    if let Some(pos) = next.iter().position(|x| values_loose_eq(x, &val)) {
                        next.remove(pos);
                    } else {
                        next.push(val.clone());
                    }
                    cb(next);
                })
                .when(active, |b| {
                    b.child(icon_svg("check", 12.0).text_color(pal::PRIMARY_FG))
                })
                .child(
                    text(disp)
                        .text_xs()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            pal::PRIMARY_FG
                        } else {
                            pal::TEXT_SECONDARY
                        }),
                ),
        );
    }
    wrap.into_element()
}

pub fn enable_select(
    enabled: bool,
    max_width: f32,
    readonly: bool,
    on_change: impl Fn(bool) + 'static,
) -> AnyElement {
    if readonly {
        return view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .max_w(px(max_width))
            .h(px(30.0))
            .px_2p5()
            .rounded(px(7.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .child(
                text(if enabled { "启用" } else { "禁用" })
                    .text_xs()
                    .text_color(pal::TEXT_MUTED),
            )
            .into_element();
    }
    let opts = [
        json!({ "value": true, "label": "启用" }),
        json!({ "value": false, "label": "禁用" }),
    ];
    dropdown_select(&json!(enabled), &opts, "禁用", max_width, move |v| {
        let b = v
            .as_bool()
            .unwrap_or_else(|| matches!(v.as_str(), Some("true" | "1" | "present")));
        on_change(b);
    })
}

pub fn parse_hex_rgb(hex: &str) -> u32 {
    let s = hex.trim().trim_start_matches('#');
    u32::from_str_radix(s, 16).unwrap_or(0x3B82F6)
}

/// Generic proportional resource bar driven by `{ totalKib, freeKib, segments: [{ title, kib, color, detail }] }`
pub fn render_proportion_bar(plan: &Value) -> AnyElement {
    let total_kib = plan["totalKib"].as_f64().unwrap_or(1024.0).max(1.0);
    let free_kib = plan["freeKib"].as_f64().unwrap_or(0.0).max(0.0);
    let seg_arr = plan["segments"].as_array().cloned().unwrap_or_default();

    let mut bar = view()
        .flex()
        .flex_row()
        .w_full()
        .h(px(14.0))
        .rounded_full()
        .overflow_hidden()
        .bg(pal::MUTED_BG)
        .border_1()
        .border_color(pal::BORDER);

    for seg in &seg_arr {
        let kib = seg["kib"].as_f64().unwrap_or(0.0);
        let hex_c = parse_hex_rgb(seg["color"].as_str().unwrap_or("#3B82F6"));
        let pct = (kib / total_kib * 100.0).clamp(2.0, 100.0) as f32;
        bar = bar.child(
            view()
                .h_full()
                .w(relative(pct / 100.0))
                .bg(AdaptiveColor::rgb(hex_c, hex_c)),
        );
    }

    let mut legend = view().flex().flex_row().flex_wrap().items_center().gap_3();
    for seg in &seg_arr {
        let title = seg["title"].as_str().unwrap_or("");
        let detail = seg["detail"].as_str().unwrap_or("");
        let hex_c = parse_hex_rgb(seg["color"].as_str().unwrap_or("#3B82F6"));
        legend = legend.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    view()
                        .size(px(8.0))
                        .rounded(px(2.0))
                        .bg(AdaptiveColor::rgb(hex_c, hex_c)),
                )
                .child(
                    text(if detail.is_empty() {
                        title.to_owned()
                    } else {
                        format!("{title}: {detail}")
                    })
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
                ),
        );
    }
    if free_kib > 0.5 {
        legend = legend.child(
            text(format!("空闲: {free_kib:.0} / {total_kib:.0} KB"))
                .text_xs()
                .text_color(pal::TEXT_FAINT),
        );
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(bar)
        .child(legend)
        .into_element()
}

pub fn values_loose_eq(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::String(sa), Value::Number(nb)) => sa == &nb.to_string(),
        (Value::Number(na), Value::String(sb)) => &na.to_string() == sb,
        (Value::Number(na), Value::Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(fa), Some(fb)) => (fa - fb).abs() < 1e-9,
            _ => false,
        },
        _ => json!(a) == json!(b),
    }
}
