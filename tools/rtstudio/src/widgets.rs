use crate::{
    canvas_plot::paint_value_slider_canvas,
    format::{format_range_bounds, format_si_scaled, parse_si_input},
    theme::{dark, icon_svg, pal},
};
use nsh_base::{
    CommandEntry, CommandGroup, CommandItem, PopoverEvent, SelectEntry, SelectEvent, SelectGroup,
    SelectItem, button, command, popover, select, tab, tabs,
};
use nsh_core::{
    element::{
        ClaimRequest, ElementRef, ResponderEvent, RevealOptions, TouchClaim, canvas, element_ref,
        input, next_frame, scroll,
    },
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone)]
pub struct TocItem {
    pub id: u64,
    pub block_order: u32,
    pub seq: u64,
    pub title: String,
    pub el_ref: ElementRef,
}

#[derive(Clone)]
pub struct PageTocRegistry {
    next_id: Rc<Cell<u64>>,
    version_counter: Rc<Cell<u64>>,
    active_cache: Rc<Cell<Option<u64>>>,
    block_order: u32,
    items: Rc<RefCell<Vec<TocItem>>>,
    pub version: Signal<u64>,
    pub active_id: Signal<Option<u64>>,
}

impl PageTocRegistry {
    pub fn new() -> Self {
        Self {
            next_id: Rc::new(Cell::new(1)),
            version_counter: Rc::new(Cell::new(0)),
            active_cache: Rc::new(Cell::new(None)),
            block_order: 0,
            items: Rc::new(RefCell::new(Vec::new())),
            version: signal(0u64),
            active_id: signal(None),
        }
    }

    pub fn for_block(&self, block_order: u32) -> Self {
        let mut c = self.clone();
        c.block_order = block_order;
        c
    }

    pub fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    pub fn register_mounted(&self, id: u64, block_order: u32, title: String, el_ref: ElementRef) {
        let mut changed = false;
        {
            let mut list = self.items.borrow_mut();
            if let Some(existing) = list.iter_mut().find(|x| x.id == id) {
                if existing.title != title || existing.block_order != block_order {
                    existing.title = title;
                    existing.block_order = block_order;
                    existing.el_ref = el_ref;
                    changed = true;
                }
            } else {
                list.push(TocItem {
                    id,
                    block_order,
                    seq: id,
                    title,
                    el_ref,
                });
                changed = true;
            }
        }
        if changed {
            let next = self.version_counter.get().wrapping_add(1);
            self.version_counter.set(next);
            let _ = self.version.try_set(next);
        }
    }

    pub fn unregister(&self, id: u64) {
        let removed = {
            let mut list = self.items.borrow_mut();
            let before = list.len();
            list.retain(|x| x.id != id);
            list.len() != before
        };
        if removed {
            if self.active_cache.get() == Some(id) {
                self.active_cache.set(None);
                let _ = self.active_id.try_set(None);
            }
            let next = self.version_counter.get().wrapping_add(1);
            self.version_counter.set(next);
            let _ = self.version.try_set(next);
        }
    }

    pub fn sorted_items(&self) -> Vec<TocItem> {
        let mut list = self.items.borrow().clone();
        list.sort_by_key(|x| (x.block_order, x.seq));
        list
    }
}

pub fn render_page_toc_rail(toc: PageTocRegistry) -> AnyElement {
    dynamic(move || {
        let _ = toc.version.get();
        let cur_active = toc.active_id.get();
        let entries = toc.sorted_items();
        if entries.len() < 2 {
            return view().into_element();
        }
        let eff_active = cur_active.or_else(|| entries.first().map(|e| e.id));

        let mut list_col = view()
            .flex()
            .flex_col()
            .w_full()
            .border_l_1()
            .border_color(pal::BORDER)
            .gap_0p5();

        for item in entries {
            let is_sel = eff_active == Some(item.id);
            let id_click = item.id;
            let ref_click = item.el_ref;
            let active_sig = toc.active_id;

            list_col = list_col.child(
                button()
                    .selected(is_sel)
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .min_h(px(26.0))
                    .pl_3()
                    .pr_2()
                    .py_1()
                    .rounded_r(px(6.0))
                    .cursor(Cursor::Pointer)
                    .bg(if is_sel {
                        pal::SIDEBAR_ACTIVE
                    } else {
                        AdaptiveColor::TRANSPARENT
                    })
                    .hover(|h| {
                        if !is_sel {
                            h.bg(pal::HOVER_WHISPER)
                        } else {
                            h
                        }
                    })
                    .on_press(move || {
                        let _ = active_sig.try_set(Some(id_click));
                        ref_click.reveal(RevealOptions::default());
                    })
                    .when(is_sel, |b| {
                        b.child(
                            view()
                                .absolute()
                                .left(px(-1.0))
                                .top(px(5.0))
                                .bottom(px(5.0))
                                .w(px(2.5))
                                .rounded_full()
                                .bg(pal::BRAND_INK),
                        )
                    })
                    .child(
                        text(item.title)
                            .w_full()
                            .truncate()
                            .text_xs()
                            .font_weight(if is_sel {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_sel {
                                pal::TEXT_PRIMARY
                            } else {
                                pal::TEXT_MUTED
                            }),
                    ),
            );
        }

        scroll()
            .w(px(164.0))
            .h_full()
            .flex_shrink_0()
            .bg(pal::APP_BG)
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt_4()
                    .pb_4()
                    .pr_3()
                    .pl_1()
                    .gap_2()
                    .child(
                        text("本页目录")
                            .pl_3()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_FAINT),
                    )
                    .child(list_col),
            )
            .into_element()
    })
    .into_element()
}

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

pub fn action_btn_flex(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    flex_fill: bool,
    compact_pad: bool,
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
    let dense = compact && fill && options.len() >= 5;
    let track_h = if dense {
        25.0
    } else if compact {
        26.0
    } else {
        30.0
    };
    let inset_px = if dense {
        2.0
    } else if compact {
        2.5
    } else {
        3.0
    };
    let pad_x = if dense {
        3.0
    } else if compact {
        9.0
    } else {
        11.5
    };
    let ind_cls = if dense {
        "inset-y-[2px] rounded-[5px] shadow-2xs"
    } else if compact {
        "inset-y-[2.5px] rounded-[5px] shadow-2xs"
    } else {
        "inset-y-[3px] rounded-[6px] shadow-2xs"
    };

    let mut wrap = tabs()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .h(px(track_h))
        .p(px(inset_px))
        .gap(px(if dense { 1.0 } else { 2.0 }))
        .rounded(px(if compact { 7.0 } else { 8.0 }))
        .bg(pal::TRACK_BG)
        .when(fill, |s| s.w_full())
        .indicator_class(ind_cls)
        .indicator_style(|s| s.bg(pal::THUMB_BG).border_1().border_color(pal::THUMB_BORDER));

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
                .rounded(px(if compact { 5.0 } else { 6.0 }))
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
                        .text_size(px(if dense { 11.0 } else { 12.0 }))
                        .whitespace_nowrap()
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
                        .whitespace_nowrap()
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

    if !t.trim().is_empty()
        && let Some(reg) = use_context::<PageTocRegistry>()
    {
        let entry_id = reg.alloc_id();
        let blk_ord = reg.block_order;
        let card_ref = element_ref();
        let toc_title = t.clone();
        let reg_layout = reg.clone();
        let reg_clean = reg;
        cleanup(move || {
            reg_clean.unregister(entry_id);
        });
        card = card.element_ref(&card_ref).on_layout(
            move |_: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                reg_layout.register_mounted(entry_id, blk_ord, toc_title.clone(), card_ref);
            },
        );
    }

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

fn clamp_num_bounds(
    mut v: f64,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    if let Some(lo) = min {
        if exclusive_min && v <= lo {
            return None;
        }
        if v < lo {
            v = lo;
        }
    }
    if let Some(hi) = max
        && v > hi
    {
        v = hi;
    }
    if v.abs() < 1e-15 {
        v = 0.0;
    }
    Some(v)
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
    let clamped_init = val.and_then(|v| clamp_num_bounds(v, min, exclusive_min, max)).or(val);
    let (init_txt, init_unit, init_scale) = format_si_scaled(clamped_init, &canonical_unit);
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
                    if let Some(raw_parsed) = parse_si_input(s, scale_sig.get_untracked(), &cu_sub)
                        && let Some(parsed) = clamp_num_bounds(raw_parsed, min, exclusive_min, max)
                    {
                        let (next_txt, next_u, next_sc) = format_si_scaled(Some(parsed), &cu_sub);
                        *cd_sub.borrow_mut() = next_txt.clone();
                        draft.set(next_txt);
                        disp_unit_sig.set(next_u);
                        scale_sig.set(next_sc);
                        cb_sub(parsed);
                    } else {
                        draft.set(cd_sub.borrow().clone());
                    }
                })
                .on_blur(move || {
                    let cur = draft.get_untracked();
                    if cur.trim() == cd_blur.borrow().as_str() {
                        return;
                    }
                    if let Some(raw_parsed) =
                        parse_si_input(&cur, scale_sig.get_untracked(), &cu_blur)
                        && let Some(parsed) = clamp_num_bounds(raw_parsed, min, exclusive_min, max)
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
    value_slider_box_with_bounds(
        val_sig,
        interacting_sig,
        base_span_sig,
        None,
        None,
        36.0,
        unit_sig,
        on_change,
    )
}

/// Combined drag-slider + single-click inline text input supporting explicit `min` / `max` bounds
/// (unipolar left-to-right fill & strictly clamped value whenever `min` is set) or unbounded bipolar `-span..=span`.
pub fn value_slider_box_with_bounds(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
    height_px: f32,
    unit_sig: Memo<String>,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    value_slider_box_with_default_max(
        val_sig,
        interacting_sig,
        base_span_sig,
        min_bound,
        max_bound,
        None,
        height_px,
        unit_sig,
        on_change,
    )
}

/// Combined drag-slider + single-click inline text input supporting:
/// - Fixed bounded range `(Some(lo), Some(hi), None)`
/// - Expandable default full-scale `(Some(lo), max_opt, Some(default_max))` (e.g. `5 KHz` default max draggable up to `50 KHz`, or `20 s` default max draggable to infinity!)
/// - Open-ended unipolar `(Some(lo), None, None)`
/// - Unbounded bipolar `(None, None, None)`
#[allow(clippy::too_many_arguments)]
pub fn value_slider_box_with_default_max(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    unit_sig: Memo<String>,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    value_slider_box_opts(
        val_sig,
        interacting_sig,
        base_span_sig,
        min_bound,
        max_bound,
        default_max,
        height_px,
        false,
        unit_sig,
        on_change,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_box_opts(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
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
    let h_px = height_px.max(26.0);
    let fixed_bounds = if default_max.is_none() {
        min_bound.zip(max_bound).filter(|(lo, hi)| hi > lo)
    } else {
        None
    };
    let clamp_slider_val = move |mut v: f64| -> f64 {
        if let Some(lo) = min_bound {
            v = v.max(lo);
        }
        if let Some(hi) = max_bound {
            v = v.min(hi);
        }
        if v.abs() < 1e-12 {
            0.0
        } else {
            v
        }
    };

    let cb_rel = on_change.clone();
    let cb_sub = on_change.clone();
    let cb_blur = on_change;

    let active_span = computed(move || {
        if let Some((lo, hi)) = fixed_bounds {
            (hi - lo).max(1e-6)
        } else if let Some(dm) = default_max {
            let lo = min_bound.unwrap_or(0.0);
            let min_sp = (dm - lo).max(1e-6);
            let cur_sp = (val_sig.get() - lo).max(min_sp);
            if let Some(sp) = locked_span.get() {
                cur_sp.max(sp).max(min_sp)
            } else {
                cur_sp
            }
        } else if let Some(lo) = min_bound {
            let cur_off = (val_sig.get() - lo).max(0.0);
            if let Some(sp) = locked_span.get() {
                if cur_off > sp {
                    nice_slider_span(cur_off * 1.15)
                } else {
                    sp
                }
            } else {
                nice_slider_span(base_span_sig.get().max(cur_off * 1.15))
            }
        } else if let Some(sp) = locked_span.get() {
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

    let outer = view()
        .w_full()
        .h(px(h_px))
        .when(disabled, |s| {
            s.opacity(0.46).pointer_events(PointerEvents::None)
        })
        .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            let w = b.size.width.0.max(60.0);
            if (w - box_w.get_untracked()).abs() >= 1.0 {
                box_w.set(w);
            }
        });
    outer
        .child(dynamic(move || {
            if !disabled && editing.get() {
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
                            .min_w(px(36.0))
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .bg(AdaptiveColor::TRANSPARENT)
                            .value(move || draft.get())
                            .placeholder("输入数值…")
                            .on_change(move |s: &str| draft.set(s.to_owned()))
                            .on_submit(move |s: &str| {
                                if let Some(parsed_raw) =
                                    parse_si_input(s, edit_scale.get_untracked(), &u_base_s)
                                    && parsed_raw.is_finite()
                                {
                                    let parsed = clamp_slider_val(parsed_raw);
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
                                if let Some(parsed_raw) =
                                    parse_si_input(&cur, edit_scale.get_untracked(), &u_base_b)
                                    && parsed_raw.is_finite()
                                {
                                    let parsed = clamp_slider_val(parsed_raw);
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
                    let sp = if let Some((lo, hi)) = fixed_bounds {
                        (hi - lo).max(1e-6)
                    } else if let Some(dm) = default_max {
                        let lo = min_bound.unwrap_or(0.0);
                        (dm.max(cur_v) - lo).max(1e-6)
                    } else if let Some(lo) = min_bound {
                        nice_slider_span(
                            base_span_sig
                                .get_untracked()
                                .max((cur_v - lo).max(0.0) * 1.15),
                        )
                    } else {
                        nice_slider_span(base_span_sig.get_untracked().max(cur_v.abs() * 1.25))
                    };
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
                    let full_range = if fixed_bounds.is_some() || min_bound.is_some() {
                        st.visual_span.max(1e-6)
                    } else {
                        (st.visual_span * 2.0).max(1e-6)
                    };
                    let scale = if e.modifiers.shift { 0.1 } else { 1.0 };
                    st.raw_val = clamp_slider_val(st.raw_val + (dx / w) * full_range * scale);
                    if fixed_bounds.is_none()
                        && let Some(lo) = min_bound
                    {
                        let min_sp = default_max
                            .map(|dm| (dm - lo).max(1e-6))
                            .unwrap_or_else(|| base_span_sig.get_untracked().max(1e-6));
                        st.visual_span = (st.raw_val - lo).max(min_sp);
                    }
                    let decimals = if st.visual_span >= 500.0 {
                        0.0
                    } else {
                        (4.0 - st.visual_span.log10().floor()).clamp(1.0, 4.0)
                    };
                    let factor = 10.0_f64.powf(decimals);
                    let next = clamp_slider_val((st.raw_val * factor).round() / factor);
                    let visual_span = st.visual_span;
                    drop(st);
                    if fixed_bounds.is_none() {
                        if min_bound.is_some() {
                            locked_span.set(Some(visual_span));
                        } else if next.abs() > visual_span {
                            locked_span.set(Some(nice_slider_span(next.abs() * 1.15)));
                        }
                    }
                    if (val_sig.get_untracked() - next).abs() > 1e-12 {
                        // Pure 120 FPS GPU canvas update during scrub; commit `on_change` cleanly on release!
                        val_sig.set(next);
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
                        let use_si = (cur_v.abs() >= 1000.0 && !cur_u.starts_with('K') && cur_u != "s")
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
                        let sp = active_span.get();
                        let vis_bounds = fixed_bounds
                            .or_else(|| min_bound.map(|lo| (lo, lo + sp.max(1e-6))));
                        paint_value_slider_canvas(
                            box_w.get(),
                            h_px,
                            clamp_slider_val(val_sig.get()),
                            sp,
                            vis_bounds,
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

#[derive(Clone, Debug, PartialEq)]
pub struct CommandSearchEntry {
    pub id: String,
    pub label: String,
    pub group: String,
    pub icon: Option<&'static str>,
    pub hint: String,
    pub keywords: Vec<String>,
    pub disabled: bool,
    pub checked: bool,
}

/// NSH Gallery `Command list` search component (`nsh_base::command`):
/// A crisp search trigger/field with optional `Ctrl+K` badge that opens a grouped `Command` palette popup!
pub fn command_search_box(
    search_sig: Signal<String>,
    placeholder: impl Into<String>,
    width_px: f32,
    shortcut_badge: Option<&'static str>,
    open_sig: Option<Signal<bool>>,
    entries_fn: impl Fn() -> Vec<CommandSearchEntry> + 'static,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    let ph = placeholder.into();
    let ph_trig = ph.clone();
    let open = open_sig.unwrap_or_else(|| signal(false));
    let entries_memo = computed(entries_fn);
    let on_pick_rc = Rc::new(on_pick);

    let items_memo = computed(move || {
        entries_memo
            .get()
            .into_iter()
            .map(|e| {
                let mut item = CommandItem::new(e.id, e.label)
                    .disabled(e.disabled)
                    .checked(e.checked);
                if !e.group.is_empty() {
                    item = item.group(e.group);
                }
                if !e.keywords.is_empty() {
                    item = item.keywords(e.keywords);
                }
                item
            })
            .collect::<Vec<_>>()
    });

    let trigger = view()
        .focusable(true)
        .role(AccessibilityRole::Button)
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w(px(width_px))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(8.0))
        .cursor(Cursor::Text)
        .bg(pal::FIELD_BG)
        .border(move || px(if open.get() { 1.5 } else { 1.0 }))
        .border_color(move || {
            if open.get() {
                pal::BRAND_INK
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT))
        .child(
            text(move || {
                let q = search_sig.get();
                if q.is_empty() { ph_trig.clone() } else { q }
            })
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_xs()
            .text_color(move || {
                if search_sig.get().is_empty() {
                    pal::TEXT_FAINT
                } else {
                    pal::TEXT_PRIMARY
                }
            }),
        )
        .child(dynamic(move || {
            if !search_sig.get().is_empty() {
                return button()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .rounded(px(4.0))
                    .cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .on_press(move || search_sig.set(String::new()))
                    .child(icon_svg("x", 11.0).text_color(pal::TEXT_MUTED))
                    .into_element();
            }
            if let Some(kbd) = shortcut_badge {
                return view()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(4.5))
                    .bg(pal::MUTED_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(kbd.to_owned())
                            .text_size(px(10.5))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    )
                    .into_element();
            }
            view().into_element()
        }));

    let popup_w = width_px.max(296.0);
    let cb_sel = Rc::clone(&on_pick_rc);
    let ph_cmd = ph;

    popover()
        .open(move || open.get())
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(5.0))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                open.set(*next);
            }
        })
        .trigger(trigger)
        .child(
            view()
                .app_class(
                    "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95",
                )
                .flex()
                .flex_col()
                .w(px(popup_w))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::CONTROL_BORDER)
                .p(px(6.0))
                .overflow_hidden()
                .child(
                    command()
                        .items(move || items_memo.get())
                        .query(move || Some(SharedString::from(search_sig.get())))
                        .placeholder(ph_cmd)
                        .auto_focus(true)
                        .separator(true)
                        .search_bar_style(|s| {
                            s.flex()
                                .flex_row()
                                .items_center()
                                .h(px(32.0))
                                .px(px(9.0))
                                .mb(px(5.0))
                                .gap(px(7.0))
                                .rounded(px(7.5))
                                .bg(pal::FIELD_BG)
                                .border(px(1.5))
                                .border_color(pal::BRAND_INK)
                        })
                        .search_style(|s| {
                            s.flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY)
                                .bg(AdaptiveColor::TRANSPARENT)
                        })
                        .search_prefix(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT))
                        .when_some(shortcut_badge, |c, kbd| {
                            c.search_suffix(
                                view()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(px(4.5))
                                    .bg(pal::MUTED_BG)
                                    .border_1()
                                    .border_color(pal::BORDER)
                                    .child(
                                        text(kbd.to_owned())
                                            .text_size(px(10.5))
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_MUTED),
                                    ),
                            )
                        })
                        .list_style(|s| s.max_h(px(268.0)))
                        .group_style(|s| {
                            s.px(px(8.0))
                                .pt(px(6.0))
                                .pb(px(3.0))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_MUTED)
                        })
                        .separator_style(|s| s.h(px(1.0)).my(px(4.0)).bg(pal::BORDER))
                        .item_class(
                            "group transition-colors duration-100 ease-out focus:bg-[#E4F2C3] dark:focus:bg-[#27321E]",
                        )
                        .item_style(|s| {
                            s.flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .px(px(8.0))
                                .py(px(6.0))
                                .gap(px(8.0))
                                .rounded(px(6.5))
                                .cursor(Cursor::Pointer)
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY)
                        })
                        .empty(
                            view()
                                .py_4()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(text("无匹配项").text_xs().text_color(pal::TEXT_FAINT)),
                        )
                        .render_group(|g: &CommandGroup| {
                            text(g.heading.clone())
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_MUTED)
                        })
                        .render_item(move |entry: &CommandEntry| {
                            let meta = entries_memo
                                .get_untracked()
                                .into_iter()
                                .find(|x| x.id == entry.id.as_str());
                            let ic_opt = meta.as_ref().and_then(|m| m.icon);
                            let hint_txt = meta.map(|m| m.hint).unwrap_or_default();
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .min_w(px(0.0))
                                .gap_2()
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap_2()
                                        .when_some(ic_opt, |r, ic| {
                                            r.child(
                                                icon_svg(ic, 13.5).text_color(if entry.disabled {
                                                    pal::TEXT_FAINT
                                                } else {
                                                    pal::TEXT_SECONDARY
                                                }),
                                            )
                                        })
                                        .child(
                                            text(entry.label.clone())
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_xs()
                                                .text_color(if entry.disabled {
                                                    pal::TEXT_FAINT
                                                } else {
                                                    pal::TEXT_PRIMARY
                                                }),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .flex_shrink_0()
                                        .gap_1p5()
                                        .when(!hint_txt.is_empty(), |r| {
                                            r.child(
                                                text(hint_txt)
                                                    .text_size(px(11.0))
                                                    .font_family(pal::FONT_MONO)
                                                    .text_color(pal::TEXT_FAINT),
                                            )
                                        })
                                        .child(
                                            view()
                                                .w(px(15.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .when(entry.checked, |r| {
                                                    r.child(
                                                        icon_svg("check", 12.0)
                                                            .text_color(pal::BRAND_INK),
                                                    )
                                                }),
                                        ),
                                )
                        })
                        .on_query_change(move |q: &SharedString| {
                            search_sig.set(q.to_string());
                        })
                        .on_select({
                            let cb = Rc::clone(&cb_sel);
                            move |id: &SharedString| {
                                open.set(false);
                                cb(id.to_string());
                            }
                        })
                        .on_cancel(move || {
                            open.set(false);
                        }),
                ),
        )
        .into_element()
}

pub fn live_search_box(
    search_sig: Signal<String>,
    placeholder: impl Into<String>,
    width_px: f32,
) -> AnyElement {
    command_search_box(
        search_sig,
        placeholder,
        width_px,
        None,
        None,
        Vec::new,
        move |_| {},
    )
}

/// NSH Gallery `Select` component (`nsh_base::select`) with optional search, section groups,
/// soft brand-green highlight, right-aligned notes, and right-aligned checkmark!
pub fn dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let is_open = signal(false);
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

    let mut select_items: Vec<SelectItem> = Vec::with_capacity(opts_vec.len());
    let mut key_to_val: Vec<(String, Value, String, String)> = Vec::with_capacity(opts_vec.len());
    let mut selected_key: Option<SharedString> = None;

    for (idx, opt) in opts_vec.iter().enumerate() {
        let key = format!("opt_{idx}");
        let lbl = opt["label"].as_str().unwrap_or("-").to_owned();
        let note = opt["note"].as_str().unwrap_or("").to_owned();
        let is_disabled = opt["disabled"].as_bool() == Some(true);
        let mut item = SelectItem::new(key.clone(), lbl.clone()).disabled(is_disabled);
        if let Some(grp) = opt["group"].as_str().filter(|g| !g.trim().is_empty()) {
            item = item.group(grp.to_owned());
        }
        if selected_key.is_none() && values_loose_eq(&opt["value"], current) {
            selected_key = Some(SharedString::from(key.clone()));
        }
        select_items.push(item);
        key_to_val.push((key, opt["value"].clone(), lbl, note));
    }

    let fallback_label = current
        .as_str()
        .filter(|s| !s.is_empty() && !matches!(*s, "unselected" | "unconfirmed"))
        .map(str::to_owned);
    let ph_owned = placeholder.to_owned();

    let chosen_sig = signal(selected_key);
    let searchable = select_items.len() > 7;
    let meta_rc: Rc<Vec<(String, Value, String, String)>> = Rc::new(key_to_val);
    let meta_for_trig = Rc::clone(&meta_rc);
    let meta_for_color = Rc::clone(&meta_rc);
    let fb_for_color = fallback_label.clone();
    let meta_for_item = Rc::clone(&meta_rc);
    let meta_for_chg = Rc::clone(&meta_rc);
    let on_sel = Rc::new(on_select);

    let trig_w = signal(if max_width > 0.0 && max_width.is_finite() {
        max_width.max(148.0)
    } else {
        180.0
    });
    let has_max_w = max_width > 0.0 && max_width.is_finite();

    let trigger = view()
        .app_class("shadow-2xs transition duration-150 ease-out active:scale-[0.99]")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .when(has_max_w, |s| s.max_w(px(max_width)))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(7.5))
        .cursor(Cursor::Pointer)
        .bg(pal::FIELD_BG)
        .border_1()
        .border_color(move || {
            if is_open.get() {
                pal::BRAND_INK
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            let w = b.size.width.0.max(148.0);
            if (w - trig_w.get_untracked()).abs() >= 2.0 {
                trig_w.set(w);
            }
        })
        .child(
            text(move || {
                if let Some(ck) = chosen_sig.get()
                    && let Some((_, _, lbl, _)) =
                        meta_for_trig.iter().find(|(k, _, _, _)| k == ck.as_str())
                {
                    return lbl.clone();
                }
                fallback_label
                    .clone()
                    .unwrap_or_else(|| ph_owned.clone())
            })
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || {
                let has_val = chosen_sig
                    .get()
                    .is_some_and(|ck| meta_for_color.iter().any(|(k, _, _, _)| k == ck.as_str()))
                    || fb_for_color.is_some();
                if has_val {
                    pal::TEXT_PRIMARY
                } else {
                    pal::TEXT_FAINT
                }
            }),
        )
        .child(
            view()
                .app_class("transition-transform duration-150 ease-out")
                .rotate(move || if is_open.get() { deg(180.0) } else { deg(0.0) })
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_MUTED)),
        );

    select()
        .items(select_items)
        .value(move || chosen_sig.get())
        .cover(false)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(4.0))
        .searchable(searchable)
        .search_placeholder("搜索选项…")
        .popup_class(
            "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95",
        )
        .popup_style(move |s| {
            s.flex()
                .flex_col()
                .min_w(px(trig_w.get().max(148.0)))
                .max_h(px(320.0))
                .p(px(5.0))
                .gap(px(4.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::CONTROL_BORDER)
                .overflow_hidden()
        })
        .search_style(|s| {
            s.h(px(30.0))
                .px(px(9.0))
                .rounded(px(7.0))
                .bg(pal::FIELD_BG)
                .border_1()
                .border_color(pal::FIELD_BORDER)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .list_style(|s| s.max_h(px(264.0)))
        .group_style(|s| s.px(px(8.0)).pt(px(6.0)).pb(px(3.0)))
        .item_class(
            "group transition-colors duration-100 ease-out focus:bg-[#E4F2C3] dark:focus:bg-[#27321E] selected:bg-[#EBF5D0] dark:selected:bg-[#232D1B]",
        )
        .item_style(|s| {
            s.flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(9.0))
                .py(px(6.0))
                .gap(px(8.0))
                .rounded(px(6.5))
                .cursor(Cursor::Pointer)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .empty(
            view()
                .py_3()
                .flex()
                .items_center()
                .justify_center()
                .child(text("无匹配选项").text_xs().text_color(pal::TEXT_FAINT)),
        )
        .render_group(|g: &SelectGroup| {
            text(g.title.clone())
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .render_item(move |entry: &SelectEntry| {
            let is_sel = chosen_sig
                .get()
                .is_some_and(|ck| ck.as_str() == entry.value.as_str());
            let note = meta_for_item
                .iter()
                .find(|(k, _, _, _)| k == entry.value.as_str())
                .map(|(_, _, _, n)| n.clone())
                .unwrap_or_default();
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    text(entry.title.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(if is_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if entry.disabled {
                            pal::TEXT_FAINT
                        } else {
                            pal::TEXT_PRIMARY
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1p5()
                        .when(!note.is_empty(), |r| {
                            r.child(
                                text(note)
                                    .text_size(px(11.0))
                                    .text_color(pal::TEXT_FAINT),
                            )
                        })
                        .child(
                            view()
                                .w(px(15.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(is_sel, |r| {
                                    r.child(icon_svg("check", 12.5).text_color(pal::BRAND_INK))
                                }),
                        ),
                )
        })
        .trigger(trigger)
        .on_open_change(move |ev: &SelectEvent| {
            if let SelectEvent::OpenChange(next, _) = ev {
                is_open.set(*next);
            }
        })
        .on_change(move |val: &Option<SharedString>| {
            chosen_sig.set(val.clone());
            if let Some(chosen_k) = val
                && let Some((_, json_v, _, _)) = meta_for_chg
                    .iter()
                    .find(|(k, _, _, _)| k == chosen_k.as_str())
            {
                on_sel(json_v.clone());
            }
        })
        .into_element()
}

fn render_single_multi_chip(
    opt: &Value,
    selected_values: &[Value],
    on_change: &(impl Fn(Vec<Value>) + Clone + 'static),
) -> AnyElement {
    let val = opt["value"].clone();
    let lbl = opt["label"].as_str().unwrap_or("-").to_owned();
    let note = opt["note"].as_str().unwrap_or("").to_owned();
    let disabled = opt["disabled"].as_bool() == Some(true);
    let tip_reason = opt["disabledReason"]
        .as_str()
        .or_else(|| opt["tooltip"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let active = !disabled && selected_values.iter().any(|v| values_loose_eq(v, &val));
    let cur_vec = selected_values.to_vec();
    let cb = on_change.clone();
    let disp = if note.is_empty() {
        lbl
    } else {
        format!("{lbl} · {note}")
    };

    if disabled {
        let tip_open = signal(false);
        let disabled_chip = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(28.0))
            .px_3()
            .rounded(px(7.0))
            .cursor(Cursor::NotAllowed)
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .opacity(0.65)
            .on_mouse_enter(move |_: &MouseEvent| tip_open.set(true))
            .on_mouse_leave(move |_: &MouseEvent| tip_open.set(false))
            .child(
                text(disp)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_FAINT),
            );
        if tip_reason.is_empty() {
            return disabled_chip.into_element();
        }
        return popover()
            .open(move || tip_open.get())
            .placement(Placement::Top)
            .align(Align::Center)
            .offset(px(6.0))
            .trigger(disabled_chip)
            .child(
                view()
                    .pointer_events(PointerEvents::None)
                    .app_class("shadow-md")
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.0))
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::CONTROL_BORDER)
                    .child(
                        text(tip_reason)
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .into_element();
    }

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
        )
        .into_element()
}

pub fn multi_chip_selector(
    selected_values: &[Value],
    options: &[Value],
    on_change: impl Fn(Vec<Value>) + Clone + 'static,
) -> AnyElement {
    let has_groups = options
        .iter()
        .any(|o| o["group"].as_str().is_some_and(|g| !g.trim().is_empty()));

    if !has_groups {
        let mut wrap = view().flex().flex_row().flex_wrap().items_center().gap_1p5();
        for opt in options {
            wrap = wrap.child(render_single_multi_chip(opt, selected_values, &on_change));
        }
        return wrap.into_element();
    }

    let mut buckets: Vec<(String, Vec<&Value>)> = Vec::new();
    for opt in options {
        let grp = opt["group"]
            .as_str()
            .filter(|g| !g.trim().is_empty())
            .unwrap_or("其他")
            .to_owned();
        if let Some((_, items)) = buckets.iter_mut().find(|(g, _)| *g == grp) {
            items.push(opt);
        } else {
            buckets.push((grp, vec![opt]));
        }
    }

    let total_groups = buckets.len();
    let mut table = view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden();

    for (g_idx, (grp_name, grp_opts)) in buckets.into_iter().enumerate() {
        let active_cnt = grp_opts
            .iter()
            .filter(|o| {
                o["disabled"].as_bool() != Some(true)
                    && selected_values.iter().any(|v| values_loose_eq(v, &o["value"]))
            })
            .count();
        let total_cnt = grp_opts.len();

        let mut pill_row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .flex_1()
            .min_w(px(180.0))
            .gap_1p5();
        for opt in grp_opts {
            pill_row = pill_row.child(render_single_multi_chip(opt, selected_values, &on_change));
        }

        table = table.child(
            view()
                .flex()
                .flex_row()
                .items_start()
                .w_full()
                .px_3()
                .py_2()
                .when(g_idx % 2 == 1, |v| v.bg(pal::CARD_SUBTLE))
                .when(g_idx + 1 < total_groups, |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w(px(136.0))
                        .min_h(px(28.0))
                        .flex_shrink_0()
                        .pr_3()
                        .child(
                            text(grp_name)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!("{active_cnt}/{total_cnt}"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(if active_cnt > 0 {
                                    pal::BRAND_INK
                                } else {
                                    pal::TEXT_FAINT
                                }),
                        ),
                )
                .child(pill_row),
        );
    }

    table.into_element()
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

    let mut legend_col = view().flex().flex_col().w_full().gap_1p5();
    for row_segs in seg_arr.chunks(3) {
        let mut row = view().flex().flex_row().items_center().w_full().gap_3();
        for col_idx in 0..3 {
            if let Some(seg) = row_segs.get(col_idx) {
                let title = seg["title"].as_str().unwrap_or("");
                let detail = seg["detail"].as_str().unwrap_or("");
                let hex_c = parse_hex_rgb(seg["color"].as_str().unwrap_or("#3B82F6"));
                row = row.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1p5()
                        .child(
                            view()
                                .size(px(8.0))
                                .flex_shrink_0()
                                .rounded(px(2.0))
                                .bg(AdaptiveColor::rgb(hex_c, hex_c)),
                        )
                        .child(
                            text(if detail.is_empty() {
                                title.to_owned()
                            } else {
                                format!("{title}: {detail}")
                            })
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                        ),
                );
            } else {
                row = row.child(view().flex_1().min_w(px(0.0)));
            }
        }
        legend_col = legend_col.child(row);
    }
    if free_kib > 0.5 {
        legend_col = legend_col.child(
            view()
                .flex()
                .flex_row()
                .justify_end()
                .w_full()
                .child(
                    text(format!("空闲: {free_kib:.0} / {total_kib:.0} KB"))
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                ),
        );
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(bar)
        .child(legend_col)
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
