use super::*;
use crate::ui::state::{
    DisplayColumn, DisplayUnits, PositionView, ScopeFreeView, ScopeTimeView, ScopeViewMode,
};
mod axes;
use axes::Axes;
mod control;
pub mod history;
mod spectrum;
mod time_domain;
use crate::ui::canvas_plot::{
    CurvePattern, PlotLayout, ScopeCurve, ScopePlot, paint_scope_base, paint_scope_hover,
    scope_color,
};
use spectrum::build_fft_plot;
use time_domain::{LocalScopeViewParams, OverviewCache, build_time_plot_cached};
mod channels;
mod colors;
mod picker;
mod toolbar;
use toolbar::ScopeToolbar;

pub(super) fn position_turn_switch(ctx: &StudioCtx, id: &str) -> AnyElement {
    let Some(axis) = PositionView::axis(id) else {
        return view().into_element();
    };
    let pos_sig = ctx.position_view;
    let id_owned = id.to_owned();
    let editor = ctx.clone();
    let name = PositionView::label(axis);
    view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .child(text("单圈").text_xs().text_color(pal::TEXT_SECONDARY))
        .child(toggle_reactive(
            &format!("position-turn-{id}"),
            format!("{name}位置单圈显示"),
            move || pos_sig.get().single(&id_owned),
            || false,
            move |next| editor.set_single_turn(axis, *next),
        ))
        .into_element()
}

#[derive(Clone, Copy)]
struct ChannelControls {
    visible_channels: Signal<Vec<String>>,
    hidden_channels: Signal<std::collections::BTreeSet<String>>,
    channel_styles: Signal<std::collections::BTreeMap<String, ScopeChannelStyle>>,
    style_pop_ch: Signal<Option<String>>,
    add_ch_pop_open: Signal<bool>,
    add_ch_query: Signal<String>,
    user_customized: Signal<bool>,
    scale_mode_sig: Signal<String>,
    trig_mode_sig: Signal<String>,
    trig_ch_sig: Signal<String>,
    channel_defs_memo: Memo<Vec<Value>>,
    display_units: Signal<DisplayUnits>,
    solo_restore: Signal<Option<(String, std::collections::BTreeSet<String>)>>,
}

#[derive(Clone)]
struct ScopeGroupChannels {
    root: String,
    group: Signal<Vec<u32>>,
    panes: Rc<RefCell<std::collections::BTreeMap<String, ChannelControls>>>,
    rev: Signal<u64>,
}

#[derive(Clone, Debug, PartialEq)]
struct ScopeChannelStyle {
    color_pair: Option<(u32, u32)>,
    pattern: Option<String>,
    width: f32,
    show_points: bool,
    point_size: f32,
    y_axis: String,
}

impl Default for ScopeChannelStyle {
    fn default() -> Self {
        Self {
            color_pair: None,
            pattern: None,
            width: 1.85,
            show_points: false,
            point_size: 4.0,
            y_axis: "auto".to_owned(),
        }
    }
}

pub(super) fn default_channel_dashed(id: &str, def: &Value) -> bool {
    def["dashed"].as_bool().unwrap_or_else(|| {
        rt_shared::contracts::is_default_dashed_channel(
            id,
            def["group"].as_str(),
            def["label"].as_str(),
        )
    })
}

const SCOPE_SWATCH_PAIRS: [(u32, u32); 9] = [
    (0x00B424, 0x00DC30),
    (0x3466CC, 0x7EA8FF),
    (0xE0AA00, 0xFFD400),
    (0x6E56C4, 0xB9A2FF),
    (0xE61010, 0xFF2424),
    (0x188A86, 0x52D4C6),
    (0x984A9E, 0xE28EE4),
    (0x846238, 0xD2A870),
    (0x3A3E46, 0xD6DAE2),
];

fn endpoint_text(value: f64, unit: &str) -> String {
    let text = format_smart_num(value);
    let text = if text.len() > 9 {
        format!("{value:.3e}")
    } else {
        text
    };
    if unit.is_empty() {
        text
    } else {
        format!("{text} {unit}")
    }
}

fn make_curve(
    buf: &ScopeSampleBuffer,
    index: usize,
    style: Option<&ScopeChannelStyle>,
    is_dark: bool,
    right_axis: bool,
    units: DisplayUnits,
) -> ScopeCurve {
    let id = buf.channels.get(index).map(String::as_str).unwrap_or("");
    let def = buf.channel_defs.get(index).unwrap_or(&Value::Null);
    let color_index = def["colorIndex"].as_u64().map_or(index, |idx| idx as usize);
    let rgb = if let Some((light, dark)) = style.and_then(|s| s.color_pair) {
        let color = if is_dark { dark } else { light };
        [(color >> 16) as u8, (color >> 8) as u8, color as u8]
    } else {
        scope_color(def["color"].as_str(), is_dark, color_index)
    };
    ScopeCurve {
        source_col: index + 1,
        normalization: None,
        label: def["label"]
            .as_str()
            .unwrap_or(&buf.channels[index])
            .to_owned(),
        unit: units.label_for(def["unit"].as_str().unwrap_or("")),
        rgb,
        right_axis,
        pattern: match style.and_then(|s| s.pattern.as_deref()) {
            Some("solid") => CurvePattern::Solid,
            Some("dashed") => CurvePattern::Dashed,
            Some("dotted") => CurvePattern::Dotted,
            _ if default_channel_dashed(id, def) => CurvePattern::Dashed,
            _ => CurvePattern::Solid,
        },
        line_width: style.map_or(1.85, |s| s.width.clamp(0.5, 5.0)),
        point_size: style
            .filter(|s| s.show_points)
            .map_or(0.0, |s| s.point_size.clamp(0.0, 12.0)),
        points: Vec::new(),
        overview: Vec::new(),
        latest: None,
    }
}

fn resolve_live_empty_hint(
    paused: bool,
    has_visible: bool,
    connected: bool,
    has_buffered_data: bool,
) -> &'static str {
    if !has_visible {
        "请先在上方或 PDO 面板添加要观察的通道"
    } else if has_buffered_data {
        "当前时间窗口内无采样数据"
    } else if paused {
        "已冻结"
    } else if !connected {
        "未连接设备, 连接后将实时显示波形"
    } else {
        "等待波形采样数据..."
    }
}

fn trigger_values(trigger: &Value) -> (String, String, String, f64) {
    let mode = trigger["mode"]
        .as_str()
        .filter(|m| matches!(*m, "normal" | "single"))
        .unwrap_or("auto");
    let channel = trigger["channel"].as_str().unwrap_or_default();
    let edge = if trigger["edge"] == "falling" {
        "falling"
    } else {
        "rising"
    };
    (
        mode.into(),
        channel.into(),
        edge.into(),
        trigger["level"].as_f64().unwrap_or_default(),
    )
}

const SUB_HANDLE_PX: f32 = 5.0;
const SCROLL_ROW_DEFAULT_PX: f32 = 210.0;

fn scope_pane_rows(panes: &[u32], stacked: bool) -> Vec<Vec<u32>> {
    if stacked || panes.len() <= 2 {
        return panes.iter().map(|&id| vec![id]).collect();
    }
    if panes.len() == 3 {
        return vec![vec![panes[0]], vec![panes[1], panes[2]]];
    }
    panes.chunks(2).map(|chunk| chunk.to_vec()).collect()
}

fn resize_adjacent(start: &[f32], index: usize, delta_px: f32, usable_px: f32) -> Vec<f32> {
    let mut next = start.to_vec();
    if index + 1 >= next.len() || usable_px <= 1.0 {
        return next;
    }
    let total: f32 = start.iter().copied().sum();
    if total <= 0.0 {
        return next;
    }
    let pair = start[index] + start[index + 1];
    let min_share = (total * 0.12).min(pair * 0.45);
    let dw = (delta_px / usable_px) * total;
    let first = (start[index] + dw).clamp(min_share, pair - min_share);
    next[index] = first;
    next[index + 1] = pair - first;
    next
}

fn resize_ratio(start: f32, delta_px: f32, usable_px: f32) -> f32 {
    if usable_px <= 1.0 {
        return start.clamp(0.15, 0.85);
    }
    (start + delta_px / usable_px).clamp(0.15, 0.85)
}

fn horizontal_resize_handle(
    row_idx: usize,
    row_count: usize,
    scrollable: bool,
    container_h: Signal<f32>,
    row_weights: Signal<Vec<f32>>,
    row_heights: Signal<Vec<f32>>,
) -> AnyElement {
    let dragging = signal(false);
    let anchor_y = Rc::new(std::cell::Cell::new(0.0_f32));
    let anchor_vals = Rc::new(RefCell::new(Vec::<f32>::new()));
    let ay_grant = Rc::clone(&anchor_y);
    let av_grant = Rc::clone(&anchor_vals);
    let ay_move = Rc::clone(&anchor_y);
    let av_move = Rc::clone(&anchor_vals);
    view()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(SUB_HANDLE_PX))
        .flex_shrink_0()
        .cursor(Cursor::RowResize)
        .bg(move || {
            if dragging.get() {
                pal::primary()
            } else {
                pal::BORDER
            }
        })
        .hover(|h| h.bg(pal::primary_border()))
        .on_press(move |e: &PressEvent| {
            if e.clicks >= 2 {
                if scrollable {
                    row_heights.set(vec![SCROLL_ROW_DEFAULT_PX; row_count]);
                } else {
                    row_weights.set(vec![1.0; row_count]);
                }
            }
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            ay_grant.set(e.gesture.delta.y.0);
            *av_grant.borrow_mut() = if scrollable {
                row_heights.get_untracked()
            } else {
                row_weights.get_untracked()
            };
            dragging.set(true);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let dy = e.gesture.delta.y.0 - ay_move.get();
            let start = av_move.borrow();
            if scrollable {
                let mut next = start.clone();
                if let Some(h) = next.get_mut(row_idx) {
                    *h = (*h + dy).clamp(110.0, 720.0);
                    row_heights.set(next);
                }
            } else {
                let handles = (row_count.saturating_sub(1) as f32) * SUB_HANDLE_PX;
                let usable = (container_h.get_untracked() - handles).max(80.0);
                row_weights.set(resize_adjacent(&start, row_idx, dy, usable));
            }
        })
        .on_responder_release(move |_: &ResponderEvent| dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| dragging.set(false))
        .child(view().w(px(28.0)).h(px(2.5)).rounded_full().bg(move || {
            if dragging.get() {
                pal::brand_ink()
            } else {
                pal::BORDER_STRONG
            }
        }))
        .into_element()
}

fn vertical_resize_handle(container_w: Signal<f32>, col_ratio: Signal<f32>) -> AnyElement {
    let dragging = signal(false);
    let anchor = Rc::new(std::cell::Cell::new((0.0_f32, 0.5_f32)));
    let a_grant = Rc::clone(&anchor);
    let a_move = Rc::clone(&anchor);
    view()
        .flex()
        .items_center()
        .justify_center()
        .w(px(SUB_HANDLE_PX))
        .h_full()
        .flex_shrink_0()
        .cursor(Cursor::ColResize)
        .bg(move || {
            if dragging.get() {
                pal::primary()
            } else {
                pal::BORDER
            }
        })
        .hover(|h| h.bg(pal::primary_border()))
        .on_press(move |e: &PressEvent| {
            if e.clicks >= 2 {
                col_ratio.set(0.5);
            }
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            a_grant.set((e.gesture.delta.x.0, col_ratio.get_untracked()));
            dragging.set(true);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (x0, r0) = a_move.get();
            let dx = e.gesture.delta.x.0 - x0;
            let usable = (container_w.get_untracked() - SUB_HANDLE_PX).max(80.0);
            col_ratio.set(resize_ratio(r0, dx, usable));
        })
        .on_responder_release(move |_: &ResponderEvent| dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| dragging.set(false))
        .child(view().w(px(2.5)).h(px(28.0)).rounded_full().bg(move || {
            if dragging.get() {
                pal::brand_ink()
            } else {
                pal::BORDER_STRONG
            }
        }))
        .into_element()
}

fn spectrum_resize_handle(container_h: Signal<f32>, split_ratio: Signal<f32>) -> AnyElement {
    let dragging = signal(false);
    let anchor = Rc::new(std::cell::Cell::new((0.0_f32, 0.5_f32)));
    let a_grant = Rc::clone(&anchor);
    let a_move = Rc::clone(&anchor);
    view()
        .test_id("scope-spectrum-split-handle")
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(SUB_HANDLE_PX))
        .my(px(1.5))
        .rounded_sm()
        .flex_shrink_0()
        .cursor(Cursor::RowResize)
        .bg(move || {
            if dragging.get() {
                pal::primary()
            } else {
                pal::BORDER
            }
        })
        .hover(|h| h.bg(pal::primary_border()))
        .on_press(move |e: &PressEvent| {
            if e.clicks >= 2 {
                split_ratio.set(0.5);
            }
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            a_grant.set((e.gesture.delta.y.0, split_ratio.get_untracked()));
            dragging.set(true);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (y0, r0) = a_move.get();
            let dy = e.gesture.delta.y.0 - y0;
            let usable = (container_h.get_untracked() - SUB_HANDLE_PX - 11.0).max(80.0);
            split_ratio.set(resize_ratio(r0, dy, usable));
        })
        .on_responder_release(move |_: &ResponderEvent| dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| dragging.set(false))
        .child(view().w(px(28.0)).h(px(2.5)).rounded_full().bg(move || {
            if dragging.get() {
                pal::brand_ink()
            } else {
                pal::BORDER_STRONG
            }
        }))
        .into_element()
}

fn pane_slot(min_height: Option<f32>) -> View {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(min_height.unwrap_or(0.)))
        .overflow_hidden()
}

fn layout_switch(stacked: Signal<bool>) -> AnyElement {
    choice_bar_reactive(
        move || if stacked.get() { "stack" } else { "grid" }.to_owned(),
        &[("stack", "堆叠"), ("grid", "网格")],
        true,
        false,
        move |mode| stacked.set(mode == "stack"),
    )
}

fn sub_overlay_icon_btn(
    icon: &'static str,
    label: String,
    active: bool,
    on_press: impl Fn() + 'static,
) -> AnyElement {
    button()
        .accessibility_label(label.clone())
        .app_class("transition duration-150 ease-out active:scale-[0.95]")
        .flex()
        .items_center()
        .justify_center()
        .size(px(22.0))
        .rounded(px(6.0))
        .cursor(Cursor::Pointer)
        .bg(if active {
            pal::brand_soft()
        } else {
            pal::card_bg()
        })
        .border_1()
        .border_color(if active {
            pal::brand_border()
        } else {
            pal::control_border()
        })
        .hover(|h| {
            h.bg(if active {
                pal::brand_soft()
            } else {
                pal::HOVER_SURFACE
            })
        })
        .tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class("shadow-md")
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .on_press(on_press)
        .child(icon_svg(icon, 12.0).text_color(if active {
            pal::brand_ink()
        } else {
            pal::TEXT_SECONDARY
        }))
        .into_element()
}

fn sub_scope_title_pill(default_title: String, custom_title: Signal<Option<String>>) -> AnyElement {
    let editing = signal(false);
    let draft = signal(String::new());
    let last_click = Rc::new(std::cell::Cell::new(None::<Instant>));
    view()
        .flex_shrink_0()
        .child(dynamic(move || {
            if editing.get() {
                let input_ref = nsh_core::element::element_ref();
                let default_ph = default_title.clone();
                let default_commit = default_title.clone();
                let commit = move |raw: &str| {
                    if !editing.get_untracked() {
                        return;
                    }
                    editing.set(false);
                    let trimmed = raw.trim();
                    let next = if trimmed.is_empty() || trimmed == default_commit {
                        None
                    } else {
                        Some(trimmed.to_owned())
                    };
                    if custom_title.get_untracked() != next {
                        custom_title.set(next);
                    }
                };
                let commit_blur = commit.clone();
                return view()
                    .test_id("sub-scope-title-editor")
                    .focusable(false)
                    .flex()
                    .flex_row()
                    .items_center()
                    .w(px(124.0))
                    .h(px(22.0))
                    .px_2()
                    .rounded(px(6.0))
                    .bg(pal::field_bg())
                    .border_1()
                    .border_color(pal::primary_border())
                    .overflow_hidden()
                    .child(
                        crate::ui::widgets::editable_input(draft, input_ref)
                            .test_id("sub-scope-title-input")
                            .flex_1()
                            .min_w(px(40.0))
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .bg(AdaptiveColor::TRANSPARENT)
                            .auto_focus(true)
                            .select_text_on_focus(true)
                            .placeholder(default_ph)
                            .on_key_press(move |key: &str| {
                                if key == "Escape" {
                                    editing.set(false);
                                }
                            })
                            .on_submit(move |s: &str| {
                                commit(s);
                            })
                            .on_blur(move || {
                                commit_blur(&draft.get_untracked());
                            }),
                    )
                    .into_element();
            }

            let shown = custom_title
                .get()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| default_title.clone());
            let default_dbl = default_title.clone();
            let lc = Rc::clone(&last_click);
            view()
                .test_id("sub-scope-title")
                .flex()
                .flex_row()
                .items_center()
                .h(px(22.0))
                .max_w(px(180.0))
                .px_2()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .bg(pal::card_bg())
                .border_1()
                .border_color(pal::control_border())
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded(px(5.5))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .app_class("shadow-md")
                        .child(
                            text("双击重命名")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .on_press(move |e: &PressEvent| {
                    let now = Instant::now();
                    let is_dbl = e.clicks >= 2
                        || lc.get().is_some_and(|prev| {
                            now.duration_since(prev) <= Duration::from_millis(380)
                        });
                    if is_dbl {
                        lc.set(None);
                        let cur = custom_title
                            .get_untracked()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| default_dbl.clone());
                        draft.set(cur);
                        editing.set(true);
                    } else {
                        lc.set(Some(now));
                    }
                })
                .child(
                    text(shown)
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .into_element()
        }))
        .into_element()
}

fn resolve_visible_pane_ids(children: &[u32], zoomed_sub: Option<u32>) -> (Vec<u32>, Option<u32>) {
    let active_zoom =
        zoomed_sub.filter(|z| !children.is_empty() && (*z == 0 || children.contains(z)));
    if let Some(z) = active_zoom {
        (vec![z], Some(z))
    } else {
        let mut all_ids = Vec::with_capacity(children.len() + 1);
        all_ids.push(0);
        all_ids.extend(children.iter().copied());
        (all_ids, None)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum ScopeXViewMode {
    Follow,
    #[default]
    All,
    Free(Option<(f64, f64)>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ScopeYFreeView {
    pub y_left: Option<(f64, f64)>,
    pub y_right: Option<(f64, f64)>,
}

pub(super) fn compose_view_mode(x_mode: ScopeXViewMode, y_free: ScopeYFreeView) -> ScopeViewMode {
    match x_mode {
        ScopeXViewMode::Follow => ScopeViewMode::Follow,
        ScopeXViewMode::All => ScopeViewMode::All,
        ScopeXViewMode::Free(x) => ScopeViewMode::Free(ScopeFreeView {
            x,
            y_left: y_free.y_left,
            y_right: y_free.y_right,
        }),
    }
}

pub(super) fn split_view_mode(mode: ScopeViewMode) -> (ScopeXViewMode, ScopeYFreeView) {
    match mode {
        ScopeViewMode::Follow => (ScopeXViewMode::Follow, ScopeYFreeView::default()),
        ScopeViewMode::All => (ScopeXViewMode::All, ScopeYFreeView::default()),
        ScopeViewMode::Free(free) => (
            ScopeXViewMode::Free(free.x),
            ScopeYFreeView {
                y_left: free.y_left,
                y_right: free.y_right,
            },
        ),
    }
}

#[derive(Clone, Copy)]
struct ScopeSync {
    is_history: bool,
    win_s_sig: Signal<f64>,
    x_mode_sig: Signal<ScopeXViewMode>,
    y_reset_sig: Signal<u64>,
    scale_mode_sig: Signal<String>,
    trig_mode_sig: Signal<String>,
    trig_ch_sig: Signal<String>,
    trig_edge_sig: Signal<String>,
    trig_lvl_sig: Signal<f64>,
    show_fft_sig: Signal<bool>,
    fft_points: Signal<usize>,
    paused_sig: Signal<bool>,
    frozen_t_sig: Signal<Option<f64>>,
    local_min_t_sig: Signal<Option<f64>>,
    show_cursors_sig: Signal<bool>,
    cursor_a_sig: Signal<Option<f64>>,
    cursor_b_sig: Signal<Option<f64>>,
    next_cursor_b: Signal<bool>,
    show_channels: Signal<bool>,
    resume_after_measurement: Signal<bool>,
    frozen_samples: Memo<Option<Rc<ScopeSampleBuffer>>>,
}

impl ScopeSync {
    fn new(
        ctx: &StudioCtx,
        panel_id: &str,
        tab: Option<&str>,
        source_buf: &Rc<RefCell<ScopeSampleBuffer>>,
        history: Option<&crate::ui::state::HistoryScopeData>,
    ) -> Self {
        let is_history = history.is_some();
        let scope_buf_rc = Rc::clone(source_buf);
        let selection = ctx.scope_selections.borrow().get(panel_id).cloned();
        let saved = selection
            .or_else(|| {
                (!is_history)
                    .then(|| scope_buf_rc.borrow().scope_defaults(tab))
                    .flatten()
            })
            .unwrap_or_default();
        let start = if is_history {
            None
        } else {
            saved
                .from
                .filter(|v| v.0 == scope_buf_rc.borrow().epoch)
                .map(|v| v.1)
        };
        let (default_win, restored_time) = {
            let b = scope_buf_rc.borrow();
            let span = b
                .front_time()
                .zip(b.back_time())
                .map(|(a, z)| (z - a).max(MIN_TIME_SPAN_S))
                .unwrap_or(2.0);
            let time = if saved.time_view.generation == (b.epoch, b.clear_seq) {
                saved.time_view
            } else {
                ScopeTimeView {
                    generation: (b.epoch, b.clear_seq),
                    mode: ScopeViewMode::All,
                    frozen_t: None,
                }
            };
            (if is_history { span } else { 2.0_f64 }, time)
        };
        let (mode, channel, edge, level) = trigger_values(&saved.trigger);
        let spectrum_view = ctx.scope_spectra.borrow_mut().panel(panel_id);
        let restored = spectrum_view.get();
        let paused_sig = signal(!is_history && restored_time.frozen_t.is_some());
        let pause_source = Rc::clone(&scope_buf_rc);
        let frozen_samples = computed(move || {
            if is_history {
                None
            } else {
                paused_sig
                    .get()
                    .then(|| Rc::new(pause_source.borrow().clone()))
            }
        });
        let [init_ca, init_cb] = history.map_or([None, None], |h| h.initial_cursors);
        let init_show_cursors = init_ca.is_some() || init_cb.is_some();
        let (init_x_mode, _) = split_view_mode(restored_time.mode);
        let scale_mode_sig = signal(saved.scale_mode.unwrap_or_else(|| "dual".to_owned()));
        let y_reset_sig = signal(0u64);
        let sync = Self {
            is_history,
            win_s_sig: signal(saved.window.unwrap_or(default_win)),
            x_mode_sig: signal(init_x_mode),
            y_reset_sig,
            scale_mode_sig,
            trig_mode_sig: signal(mode),
            trig_ch_sig: signal(channel),
            trig_edge_sig: signal(edge),
            trig_lvl_sig: signal(level),
            show_fft_sig: signal(restored.enabled),
            fft_points: signal(restored.points),
            paused_sig,
            frozen_t_sig: signal(if is_history {
                None
            } else {
                restored_time.frozen_t
            }),
            local_min_t_sig: signal(start),
            show_cursors_sig: signal(init_show_cursors),
            cursor_a_sig: signal(init_ca),
            cursor_b_sig: signal(init_cb),
            next_cursor_b: signal(false),
            show_channels: signal(true),
            resume_after_measurement: signal(false),
            frozen_samples,
        };

        {
            let display_units = ctx.display_units;
            let prev_units = std::cell::Cell::new(display_units.get_untracked());
            let prev_scale = RefCell::new(scale_mode_sig.get_untracked());
            effect(move || {
                let cur_units = display_units.get();
                let cur_scale = scale_mode_sig.get();
                let units_changed = prev_units.replace(cur_units) != cur_units;
                let scale_changed = prev_scale.replace(cur_scale.clone()) != cur_scale;
                if units_changed || scale_changed {
                    y_reset_sig.update(|n| *n = n.wrapping_add(1));
                }
            });
        }

        if !is_history {
            let meta_gen = ctx.scope_metadata;
            let initial = scope_buf_rc.borrow();
            let last_reset = std::cell::Cell::new((initial.epoch, initial.clear_seq));
            drop(initial);
            effect(move || {
                let _ = meta_gen.get();
                let b = scope_buf_rc.borrow();
                let generation = (b.epoch, b.clear_seq);
                if last_reset.replace(generation) != generation {
                    sync.local_min_t_sig.set(None);
                    sync.frozen_t_sig.set(None);
                    sync.paused_sig.set(false);
                    sync.x_mode_sig.set(ScopeXViewMode::All);
                    sync.y_reset_sig.update(|n| *n = n.wrapping_add(1));
                    sync.show_cursors_sig.set(false);
                    sync.cursor_a_sig.set(None);
                    sync.cursor_b_sig.set(None);
                    sync.resume_after_measurement.set(false);
                }
            });
        }

        sync
    }
}

pub(super) fn render_oscilloscope_block(
    ctx: &StudioCtx,
    panel_id: &str,
    tab: Option<&str>,
) -> AnyElement {
    let root = panel_id.to_owned();
    let history = ctx.history_scope(panel_id);
    let source_buf = history
        .as_ref()
        .map(|h| Rc::clone(&h.buffer))
        .unwrap_or_else(|| Rc::clone(&ctx.scope_buf));
    let is_history = history.is_some();
    let sync = ScopeSync::new(ctx, panel_id, tab, &source_buf, history.as_deref());
    let (initial, initial_stack) = ctx
        .scope_groups
        .borrow()
        .get(&root)
        .cloned()
        .unwrap_or_else(|| (Vec::new(), true));
    let group = signal(initial);
    let stacked = signal(initial_stack);
    let zoomed_sub = signal(None::<u32>);
    let root_epoch = signal(0u64);
    let auto_dock_zoom = Rc::new(std::cell::Cell::new(false));
    let pane_styles: Rc<
        RefCell<
            std::collections::BTreeMap<
                String,
                std::collections::BTreeMap<String, ScopeChannelStyle>,
            >,
        >,
    > = Default::default();
    let pane_y_views: Rc<RefCell<std::collections::BTreeMap<String, ScopeYFreeView>>> = {
        let mut init_map = std::collections::BTreeMap::new();
        if matches!(sync.x_mode_sig.get_untracked(), ScopeXViewMode::Free(_)) {
            let generation = {
                let b = source_buf.borrow();
                (b.epoch, b.clear_seq)
            };
            let sub_prefix = format!("{root}::sub");
            for (k, sel) in ctx.scope_selections.borrow().iter() {
                if (k == &root || k.starts_with(&sub_prefix))
                    && sel.time_view.generation == generation
                {
                    let (_, y_free) = split_view_mode(sel.time_view.mode);
                    if y_free != ScopeYFreeView::default() {
                        init_map.insert(k.clone(), y_free);
                    }
                }
            }
        }
        Rc::new(RefCell::new(init_map))
    };
    {
        let y_store = Rc::clone(&pane_y_views);
        let sels_rc = Rc::clone(&ctx.scope_selections);
        let clear_root = root.clone();
        let x_mode = sync.x_mode_sig;
        let y_reset = sync.y_reset_sig;
        let last_reset = std::cell::Cell::new(y_reset.get_untracked());
        effect(move || {
            let xm = x_mode.get();
            let rev = y_reset.get();
            let reset_fired = last_reset.replace(rev) != rev;
            if reset_fired || !matches!(xm, ScopeXViewMode::Free(_)) {
                y_store.borrow_mut().clear();
                let sub_prefix = format!("{clear_root}::sub");
                for (k, sel) in sels_rc.borrow_mut().iter_mut() {
                    if k == &clear_root || k.starts_with(&sub_prefix) {
                        sel.time_view.mode = compose_view_mode(xm, ScopeYFreeView::default());
                    }
                }
            }
        });
    }
    let group_channels = ScopeGroupChannels {
        root: root.clone(),
        group,
        panes: Default::default(),
        rev: signal(0u64),
    };
    let container_size = signal((820.0_f32, 480.0_f32));
    let container_w = signal(820.0_f32);
    let container_h = signal(480.0_f32);
    let col_ratio = signal(0.5_f32);
    let row_weights = signal(vec![1.0_f32]);
    let row_heights = signal(vec![SCROLL_ROW_DEFAULT_PX]);
    let groups = Rc::clone(&ctx.scope_groups);
    let panel = root.clone();
    let save_group_ctx = ctx.clone();
    effect(move || {
        let next = (group.get(), stacked.get());
        let changed = groups.borrow().get(&panel) != Some(&next);
        groups.borrow_mut().insert(panel.clone(), next);
        if changed && !is_history {
            save_group_ctx.save_scope_state();
        }
    });
    {
        let dock_zoomed = ctx.dock_zoomed;
        let auto_flag = Rc::clone(&auto_dock_zoom);
        let watch_root = root.clone();
        let was_dock_zoomed = std::cell::Cell::new(false);
        effect(move || {
            let cur = dock_zoomed.get();
            let is_mine = cur.as_deref() == Some(watch_root.as_str());
            if was_dock_zoomed.replace(is_mine) && !is_mine && zoomed_sub.get_untracked().is_some()
            {
                auto_flag.set(false);
                zoomed_sub.set(None);
            }
        });
    }
    let tab = tab.map(str::to_owned);
    let ctx = ctx.clone();
    let history_banner = history
        .as_ref()
        .filter(|h| !h.subtitle.is_empty())
        .map(|h| {
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .flex_shrink_0()
                .px_2p5()
                .py_1()
                .gap_2()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(4.0))
                        .bg(pal::brand_soft())
                        .child(icon_svg("clock", 11.0).text_color(pal::brand_ink()))
                        .child(
                            text("历史回放")
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::brand_ink()),
                        ),
                )
                .child(
                    text(h.subtitle.clone())
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_SECONDARY)
                        .truncate()
                        .flex_1(),
                )
                .into_element()
        });
    let pane_source = Rc::clone(&source_buf);
    let pane_history = history.clone();
    view()
        .flex()
        .flex_col()
        .size_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .overflow_hidden()
        .when_some(history_banner, |v, bar| v.child(bar))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_w(px(0.))
                .min_h(px(0.))
                .overflow_hidden()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let w = b.size.width.0.max(120.0);
                        let h = b.size.height.0.max(120.0);
                        let (ow, oh) = container_size.get_untracked();
                        if (w - ow).abs() >= 1.0 || (h - oh).abs() >= 1.0 {
                            container_size.set((w, h));
                            container_w.set(w);
                            container_h.set(h);
                        }
                    },
                )
                .child(dynamic(move || {
                    let children = group.get();
                    let is_stacked = stacked.get();
                    let (visible_ids, active_zoom_sub) =
                        resolve_visible_pane_ids(&children, zoomed_sub.get());
                    let rows = scope_pane_rows(&visible_ids, is_stacked);
                    let row_count = rows.len();
                    if active_zoom_sub.is_none() {
                        if row_weights.get_untracked().len() != row_count {
                            row_weights.set(vec![1.0_f32; row_count]);
                        }
                        if row_heights.get_untracked().len() != row_count {
                            row_heights.set(vec![SCROLL_ROW_DEFAULT_PX; row_count]);
                        }
                    }
                    let scrollable = active_zoom_sub.is_none() && row_count > 3;
                    let row_min_h = scrollable.then_some(110.0);

                    let mut container = view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .min_w(px(0.))
                        .bg(pal::BORDER);
                    container = if scrollable {
                        container.min_h(relative(1.))
                    } else {
                        container.size_full().min_h(px(0.)).overflow_hidden()
                    };

                    for (row_idx, row_ids) in rows.into_iter().enumerate() {
                        if row_idx > 0 {
                            container = container.child(horizontal_resize_handle(
                                row_idx - 1,
                                row_count,
                                scrollable,
                                container_h,
                                row_weights,
                                row_heights,
                            ));
                        }
                        let mut row = view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .min_w(px(0.))
                            .bg(pal::BORDER);
                        row = if scrollable {
                            row.h(move || {
                                px(row_heights
                                    .get()
                                    .get(row_idx)
                                    .copied()
                                    .unwrap_or(SCROLL_ROW_DEFAULT_PX))
                            })
                            .flex_shrink_0()
                        } else if active_zoom_sub.is_some() {
                            row.flex_1().min_h(px(0.)).overflow_hidden()
                        } else {
                            row.flex_1()
                                .flex_grow(move || {
                                    row_weights.get().get(row_idx).copied().unwrap_or(1.0)
                                })
                                .min_h(px(0.))
                                .overflow_hidden()
                        };
                        let multi_col = row_ids.len() == 2;
                        let has_multi_panes = !children.is_empty();
                        for (col_idx, child) in row_ids.into_iter().enumerate() {
                            if col_idx > 0 {
                                row = row.child(vertical_resize_handle(container_w, col_ratio));
                            }
                            let is_sub = child != 0;
                            let is_pane_zoomed = active_zoom_sub == Some(child);
                            let pane_ordinal = if child == 0 {
                                1usize
                            } else {
                                children
                                    .iter()
                                    .position(|&id| id == child)
                                    .map_or(child as usize + 1, |pos| pos + 2)
                            };
                            let key = if is_sub {
                                format!("{root}::sub{child}")
                            } else {
                                root.clone()
                            };
                            let preset = if is_sub { None } else { tab.as_deref() };
                            let make_sub_actions = || {
                                let fs_ctx = ctx.clone();
                                let fs_root = root.clone();
                                let auto_flag_toggle = Rc::clone(&auto_dock_zoom);
                                let toggle_sub_zoom = move || {
                                    if zoomed_sub.get_untracked() == Some(child) {
                                        zoomed_sub.set(None);
                                        if auto_flag_toggle.replace(false)
                                            && !fs_ctx.is_panel_floating(&fs_root)
                                            && let Some(api) = fs_ctx.dock_ref.api::<DockAreaApi>()
                                            && let Some(gid) =
                                                api.group_of(PanelId::new(fs_root.clone()))
                                            && api.zoomed_group() == Some(gid)
                                        {
                                            api.toggle_zoom(Some(gid));
                                        }
                                    } else {
                                        zoomed_sub.set(Some(child));
                                        if !fs_ctx.is_panel_floating(&fs_root)
                                            && let Some(api) = fs_ctx.dock_ref.api::<DockAreaApi>()
                                            && let Some(gid) =
                                                api.group_of(PanelId::new(fs_root.clone()))
                                            && api.zoomed_group() != Some(gid)
                                        {
                                            auto_flag_toggle.set(true);
                                            api.toggle_zoom(Some(gid));
                                        }
                                    }
                                };
                                let close = ctx.clone();
                                let close_root = root.clone();
                                let auto_flag_close = Rc::clone(&auto_dock_zoom);
                                let styles_for_close = Rc::clone(&pane_styles);
                                let y_views_for_close = Rc::clone(&pane_y_views);
                                let id = key.clone();
                                let on_close_sub = move || {
                                    if zoomed_sub.get_untracked() == Some(child) {
                                        zoomed_sub.set(None);
                                        if auto_flag_close.replace(false)
                                            && !close.is_panel_floating(&close_root)
                                            && let Some(api) = close.dock_ref.api::<DockAreaApi>()
                                            && let Some(gid) =
                                                api.group_of(PanelId::new(close_root.clone()))
                                            && api.zoomed_group() == Some(gid)
                                        {
                                            api.toggle_zoom(Some(gid));
                                        }
                                    }
                                    let mut panes = group.get_untracked();
                                    if child == 0 {
                                        let Some(promoted) =
                                            (!panes.is_empty()).then(|| panes.remove(0))
                                        else {
                                            return;
                                        };
                                        let sub_key = format!("{close_root}::sub{promoted}");
                                        {
                                            let mut sels = close.scope_selections.borrow_mut();
                                            let promoted_sel =
                                                sels.remove(&sub_key).unwrap_or_default();
                                            let entry = sels.entry(close_root.clone()).or_default();
                                            entry.title = promoted_sel.title;
                                            entry.channels = promoted_sel.channels;
                                            entry.hidden = promoted_sel.hidden;
                                            entry.time_view = promoted_sel.time_view;
                                        }
                                        {
                                            let mut specs = close.scope_spectra.borrow_mut();
                                            let sub_spec = specs.panel(&sub_key).get();
                                            specs.remove(&sub_key);
                                            let mut cur = specs.panel(&close_root).get();
                                            cur.band = sub_spec.band;
                                            specs.panel(&close_root).set(cur);
                                        }
                                        {
                                            let mut styles = styles_for_close.borrow_mut();
                                            match styles.remove(&sub_key) {
                                                Some(st) => {
                                                    styles.insert(close_root.clone(), st);
                                                }
                                                None => {
                                                    styles.remove(&close_root);
                                                }
                                            }
                                        }
                                        {
                                            let mut y_views = y_views_for_close.borrow_mut();
                                            match y_views.remove(&sub_key) {
                                                Some(yv) => {
                                                    y_views.insert(close_root.clone(), yv);
                                                }
                                                None => {
                                                    y_views.remove(&close_root);
                                                }
                                            }
                                        }
                                        root_epoch.update(|n| *n = n.wrapping_add(1));
                                    } else {
                                        panes.retain(|v| *v != child);
                                        close.scope_selections.borrow_mut().remove(&id);
                                        close.scope_spectra.borrow_mut().remove(&id);
                                        styles_for_close.borrow_mut().remove(&id);
                                        y_views_for_close.borrow_mut().remove(&id);
                                    }
                                    close.scope_channels_rev.update(|n| *n = n.wrapping_add(1));
                                    group.set(panes);
                                    close.refresh_active_scope_channels();
                                    if !is_history {
                                        close.save_scope_state();
                                    }
                                };
                                view()
                                    .flex()
                                    .flex_row()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .child(sub_overlay_icon_btn(
                                        if is_pane_zoomed {
                                            "minimize"
                                        } else {
                                            "maximize"
                                        },
                                        if is_pane_zoomed {
                                            format!("退出子示波器 {pane_ordinal} 全屏")
                                        } else {
                                            format!("全屏查看子示波器 {pane_ordinal}")
                                        },
                                        is_pane_zoomed,
                                        toggle_sub_zoom,
                                    ))
                                    .child(sub_overlay_icon_btn(
                                        "x",
                                        format!("关闭子示波器 {pane_ordinal}"),
                                        false,
                                        on_close_sub,
                                    ))
                                    .into_element()
                            };
                            let toolbar_controls = if !is_pane_zoomed && !is_sub {
                                let setup = ctx.clone();
                                let base = root.clone();
                                let y_views_for_add = Rc::clone(&pane_y_views);
                                let max_sub_scopes = 6usize;
                                let at_limit = children.len() >= max_sub_scopes;
                                let mut controls = view()
                                    .flex()
                                    .flex_row()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .child(compact_btn_stateful(
                                        None,
                                        "+ 子示波器",
                                        None,
                                        false,
                                        at_limit,
                                        move || {
                                            let mut panes = group.get_untracked();
                                            if panes.len() >= max_sub_scopes {
                                                return;
                                            }
                                            let id = (1..).find(|i| !panes.contains(i)).unwrap();
                                            let sub_key = format!("{base}::sub{id}");
                                            y_views_for_add.borrow_mut().remove(&sub_key);
                                            let mut selections =
                                                setup.scope_selections.borrow_mut();
                                            let next = selections.entry(sub_key).or_default();
                                            next.title = None;
                                            next.channels.clear();
                                            next.hidden.clear();
                                            next.time_view = ScopeTimeView::default();
                                            drop(selections);
                                            panes.push(id);
                                            group.set(panes);
                                        },
                                    ));
                                if children.len() >= 2 {
                                    controls = controls.child(layout_switch(stacked));
                                }
                                controls.into_element()
                            } else {
                                view().into_element()
                            };
                            let pane_overlay = has_multi_panes
                                .then(|| (format!("子示波器 {pane_ordinal}"), make_sub_actions()));
                            let chart = render_scope_pane(
                                &ctx,
                                &key,
                                preset,
                                &pane_source,
                                pane_history.clone(),
                                sync,
                                is_sub,
                                is_pane_zoomed,
                                &pane_styles,
                                &pane_y_views,
                                &group_channels,
                                toolbar_controls,
                                pane_overlay,
                            );
                            let target = ctx.pdo_drag.pane(&key);
                            let slot_key = if is_sub {
                                key.clone()
                            } else {
                                format!("{key}::r{}", root_epoch.get())
                            };
                            let mut slot = pane_slot(row_min_h)
                                .key(slot_key)
                                .element_ref(&target)
                                .child(chart);
                            if multi_col {
                                slot = slot.flex_grow(move || {
                                    let r = col_ratio.get();
                                    if col_idx == 0 { r } else { 1.0 - r }
                                });
                            }
                            row = row.child(slot);
                        }
                        container = container.child(row);
                    }
                    if scrollable && row_count > 0 {
                        container = container.child(horizontal_resize_handle(
                            row_count - 1,
                            row_count,
                            true,
                            container_h,
                            row_weights,
                            row_heights,
                        ));
                    }

                    if scrollable {
                        scroll()
                            .size_full()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .child(container)
                            .into_element()
                    } else {
                        container.into_element()
                    }
                })),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn render_scope_pane(
    ctx: &StudioCtx,
    panel_id: &str,
    tab: Option<&str>,
    source_buf: &Rc<RefCell<ScopeSampleBuffer>>,
    history: Option<Rc<crate::ui::state::HistoryScopeData>>,
    sync: ScopeSync,
    is_sub: bool,
    is_pane_zoomed: bool,
    pane_styles: &Rc<
        RefCell<
            std::collections::BTreeMap<
                String,
                std::collections::BTreeMap<String, ScopeChannelStyle>,
            >,
        >,
    >,
    pane_y_views: &Rc<RefCell<std::collections::BTreeMap<String, ScopeYFreeView>>>,
    group_channels: &ScopeGroupChannels,
    toolbar_controls: AnyElement,
    pane_overlay: Option<(String, AnyElement)>,
) -> AnyElement {
    let time_chart_size = signal((820.0_f64, 420.0_f64));
    let time_hover_x = signal(None::<f64>);
    let last_wheel = Rc::new(RefCell::new(Instant::now() - Duration::from_secs(1)));

    let is_history = sync.is_history;
    let scope_gen_sig = ctx.scope_gen;
    let meta_gen = ctx.scope_metadata;
    let scope_buf_rc = Rc::clone(source_buf);

    let selection = ctx.scope_selections.borrow().get(panel_id).cloned();
    let customized = selection.is_some() || tab.is_some() || is_history;
    let wait_for_preset = std::cell::Cell::new(
        !is_sub
            && !is_history
            && selection.is_none()
            && scope_buf_rc.borrow().preset_tabs.is_none(),
    );
    let saved = selection
        .clone()
        .or_else(|| {
            (!is_sub && !is_history)
                .then(|| scope_buf_rc.borrow().scope_defaults(tab))
                .flatten()
        })
        .unwrap_or_default();
    let custom_title = signal(saved.title.clone());
    let init_vis = if selection.is_some() {
        saved.channels
    } else if !is_sub && let Some(ref hist) = history {
        hist.initial_channels.clone()
    } else if is_sub || customized {
        saved.channels
    } else {
        Vec::new()
    };
    let visible_channels = signal(init_vis);
    let hidden_channels = signal(saved.hidden);
    let solo_restore = signal(None::<(String, std::collections::BTreeSet<String>)>);
    let init_styles = pane_styles
        .borrow()
        .get(panel_id)
        .cloned()
        .unwrap_or_default();
    let channel_styles = signal(init_styles);
    {
        let styles_store = Rc::clone(pane_styles);
        let style_key = panel_id.to_owned();
        effect(move || {
            let cur = channel_styles.get();
            if cur.is_empty() {
                styles_store.borrow_mut().remove(&style_key);
            } else {
                styles_store.borrow_mut().insert(style_key.clone(), cur);
            }
        });
    }
    let style_pop_ch = signal(None::<String>);
    let add_ch_pop_open = signal(false);
    let add_ch_query = signal(String::new());
    let user_customized = signal(customized || is_sub);
    let ScopeSync {
        is_history: _,
        win_s_sig,
        x_mode_sig,
        y_reset_sig,
        scale_mode_sig,
        trig_mode_sig,
        trig_ch_sig,
        trig_edge_sig,
        trig_lvl_sig,
        show_fft_sig,
        fft_points,
        paused_sig,
        frozen_t_sig,
        local_min_t_sig,
        show_cursors_sig,
        cursor_a_sig,
        cursor_b_sig,
        next_cursor_b,
        show_channels,
        resume_after_measurement,
        frozen_samples,
    } = sync;
    let init_y_free = if matches!(x_mode_sig.get_untracked(), ScopeXViewMode::Free(_)) {
        pane_y_views
            .borrow()
            .get(panel_id)
            .copied()
            .unwrap_or_default()
    } else {
        ScopeYFreeView::default()
    };
    let y_free_sig = signal(init_y_free);
    {
        let y_store = Rc::clone(pane_y_views);
        let y_key = panel_id.to_owned();
        effect(move || {
            let cur = y_free_sig.get();
            if cur == ScopeYFreeView::default() {
                y_store.borrow_mut().remove(&y_key);
            } else {
                y_store.borrow_mut().insert(y_key.clone(), cur);
            }
        });
    }
    {
        let last_reset = std::cell::Cell::new(y_reset_sig.get_untracked());
        effect(move || {
            let xm = x_mode_sig.get();
            let rev = y_reset_sig.get();
            if (last_reset.replace(rev) != rev || !matches!(xm, ScopeXViewMode::Free(_)))
                && y_free_sig.get_untracked() != ScopeYFreeView::default()
            {
                y_free_sig.set(ScopeYFreeView::default());
            }
        });
    }
    let view_mode_memo = computed(move || compose_view_mode(x_mode_sig.get(), y_free_sig.get()));
    let spectrum_view = ctx.scope_spectra.borrow_mut().panel(panel_id);
    let restored_spec = spectrum_view.get();
    let fft_band = signal(restored_spec.band);
    let fft_split_ratio = signal(restored_spec.split_ratio.clamp(0.15, 0.85));
    effect(move || {
        spectrum_view.set(crate::ui::state::SpectrumView {
            enabled: show_fft_sig.get(),
            points: fft_points.get(),
            split_ratio: fft_split_ratio.get(),
            band: fft_band.get(),
        });
    });

    {
        let view_ctx = ctx.clone();
        let panel = panel_id.to_owned();
        let buf_sel = Rc::clone(&scope_buf_rc);
        effect(move || {
            let title = custom_title.get();
            let added = visible_channels.get();
            let hid = hidden_channels.get();
            let mode = view_mode_memo.get();
            let frozen_t = frozen_t_sig.get();
            let mut persist_changed = false;
            let mut channels_changed = false;
            if user_customized.get()
                || title.is_some()
                || mode != ScopeViewMode::default()
                || paused_sig.get()
                || win_s_sig.get() != 2.0
                || scale_mode_sig.get() != "dual"
                || trig_mode_sig.get() != "auto"
                || !trig_ch_sig.get().is_empty()
                || trig_edge_sig.get() != "rising"
                || trig_lvl_sig.get() != 0.
                || local_min_t_sig.get().is_some()
                || view_ctx.scope_selections.borrow().contains_key(&panel)
            {
                let next_win = Some(win_s_sig.get());
                let next_scale = Some(scale_mode_sig.get());
                let next_trigger = json!({"mode":trig_mode_sig.get(), "channel":trig_ch_sig.get(), "edge":trig_edge_sig.get(), "level":trig_lvl_sig.get()});
                let mut views = view_ctx.scope_selections.borrow_mut();
                let selection = views.entry(panel.clone()).or_default();
                let b = buf_sel.borrow();
                channels_changed = selection.channels != added || selection.hidden != hid;
                let win_changed = match (selection.window, next_win) {
                    (Some(a), Some(b)) => (a - b).abs() > 1e-7,
                    (a, b) => a != b,
                };
                persist_changed = selection.title != title
                    || channels_changed
                    || win_changed
                    || selection.scale_mode != next_scale
                    || selection.trigger != next_trigger;
                selection.time_view = ScopeTimeView {
                    generation: (b.epoch, b.clear_seq),
                    mode,
                    frozen_t,
                };
                selection.title = title;
                selection.channels = added.clone();
                selection.hidden = hid.clone();
                selection.window = next_win;
                selection.scale_mode = next_scale;
                selection.trigger = next_trigger;
                selection.from = local_min_t_sig.get().map(|t| (b.epoch, t));
            }
            if channels_changed && !is_history {
                view_ctx
                    .scope_channels_rev
                    .update(|n| *n = n.wrapping_add(1));
            }
            if persist_changed && !is_history {
                view_ctx.save_scope_state();
            }
            if !is_history
                && view_ctx.active_scope().as_deref()
                    == Some(crate::ui::state::parent_scope_id(&panel))
            {
                view_ctx.refresh_active_scope_channels();
            }
        });
    }
    if !is_sub && !is_history {
        let buf_seed = Rc::clone(&scope_buf_rc);
        let tab = tab.map(str::to_owned);
        effect(move || {
            let _ = meta_gen.get();
            let b = buf_seed.borrow();
            if b.preset_tabs.is_some()
                && wait_for_preset.replace(false)
                && (!user_customized.get_untracked() || tab.is_some())
                && let Some(selection) = b.scope_defaults(tab.as_deref())
            {
                if tab.is_some() && !selection.channels.is_empty() {
                    visible_channels.set(selection.channels);
                }
                if let Some(window) = selection.window {
                    win_s_sig.set(window);
                }
                if let Some(scale) = selection.scale_mode {
                    scale_mode_sig.set(scale);
                }
                let (mode, channel, edge, level) = trigger_values(&selection.trigger);
                trig_ch_sig.set(channel);
                trig_edge_sig.set(edge);
                trig_lvl_sig.set(level);
                trig_mode_sig.set(mode);
            }
            if trig_mode_sig.get() != "auto"
                && !b.channels.is_empty()
                && !b.channels.contains(&trig_ch_sig.get_untracked())
            {
                let hidden = hidden_channels.get_untracked();
                let pick = visible_channels
                    .get_untracked()
                    .into_iter()
                    .find(|id| !hidden.contains(id) && b.channels.contains(id))
                    .or_else(|| b.channels.first().cloned())
                    .unwrap_or_default();
                trig_ch_sig.set(pick);
            }
        });
    }

    let buf_meta = Rc::clone(&scope_buf_rc);
    let sc_fallback = ctx.scope_frame;
    let channel_defs_memo = computed(move || {
        if !is_history {
            let _ = meta_gen.get();
        }
        let b = buf_meta.borrow();
        if !b.channel_defs.is_empty() || is_history {
            b.channel_defs.clone()
        } else {
            sc_fallback.get()["channelChips"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        }
    });

    let plotted_channels_memo = computed(move || {
        let hid = hidden_channels.get();
        visible_channels
            .get()
            .into_iter()
            .filter(|c| !hid.contains(c))
            .collect::<Vec<_>>()
    });

    let show_value_labels = ctx.scope_value_labels;
    let position_view = ctx.position_view;
    let display_units = ctx.display_units;
    let fast_conn = ctx.link_fast;
    let scope_connected = computed(move || {
        let f = fast_conn.get();
        f["connected"] == true || f["zhifangConnected"] == true
    });
    let buf_time = Rc::clone(&scope_buf_rc);
    let ov_cache = RefCell::new(OverviewCache::default());
    #[allow(clippy::type_complexity)]
    let free_hold_cache: RefCell<
        Option<(
            Instant,
            u64,
            f64,
            f64,
            crate::ui::canvas_plot::SharedScopePlot,
            Option<Value>,
            std::ops::Range<usize>,
        )>,
    > = RefCell::new(None);
    let time_plot_memo = computed(move || {
        if !is_history && !paused_sig.get() {
            let _ = scope_gen_sig.get();
        }
        let vis = plotted_channels_memo.get();
        let styles_map = channel_styles.get();
        let is_dark_mode = dark();
        let win_s = win_s_sig.get();
        let vm = view_mode_memo.get();
        let scale_m = scale_mode_sig.get();
        let tm = trig_mode_sig.get();
        let tc = trig_ch_sig.get();
        let te = trig_edge_sig.get();
        let tl = trig_lvl_sig.get();
        let paused = !is_history && paused_sig.get();
        let ft = if paused { frozen_t_sig.get() } else { None };
        let min_cut = local_min_t_sig.get();
        let show_cur = show_cursors_sig.get();
        let ca = if show_cur { cursor_a_sig.get() } else { None };
        let cb = if show_cur { cursor_b_sig.get() } else { None };
        let (w, h) = time_chart_size.get();
        let px_cols = ((w - 145.0).round() as usize).clamp(128, 2400);
        let show_ov = crate::ui::canvas_plot::show_overview(w, h);
        let val_labels = show_value_labels.get();
        let pos_v = position_view.get();
        let disp_u = display_units.get();
        let snapshot = frozen_samples.get();
        let b = buf_time.borrow();
        let src_buf = snapshot.as_deref().unwrap_or(&b);

        let free_hold_key = if !is_history
            && !paused
            && tm == "auto"
            && let ScopeViewMode::Free(free) = vm
            && let Some((xm0, xm1)) = free
                .x
                .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a + 1e-9)
        {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            src_buf.epoch.hash(&mut hasher);
            src_buf.clear_seq.hash(&mut hasher);
            vis.hash(&mut hasher);
            is_dark_mode.hash(&mut hasher);
            val_labels.hash(&mut hasher);
            pos_v.hash(&mut hasher);
            disp_u.hash(&mut hasher);
            scale_m.hash(&mut hasher);
            min_cut.map(f64::to_bits).hash(&mut hasher);
            ca.map(f64::to_bits).hash(&mut hasher);
            cb.map(f64::to_bits).hash(&mut hasher);
            px_cols.hash(&mut hasher);
            show_ov.hash(&mut hasher);
            xm0.to_bits().hash(&mut hasher);
            xm1.to_bits().hash(&mut hasher);
            free.y_left
                .map(|(a, b)| (a.to_bits(), b.to_bits()))
                .hash(&mut hasher);
            free.y_right
                .map(|(a, b)| (a.to_bits(), b.to_bits()))
                .hash(&mut hasher);
            for (k, st) in &styles_map {
                k.hash(&mut hasher);
                st.color_pair.hash(&mut hasher);
                st.pattern.hash(&mut hasher);
                st.width.to_bits().hash(&mut hasher);
                st.show_points.hash(&mut hasher);
                st.point_size.to_bits().hash(&mut hasher);
                st.y_axis.hash(&mut hasher);
            }
            Some((hasher.finish(), xm0, xm1))
        } else {
            None
        };

        if let Some((hk, xm0, xm1)) = free_hold_key
            && let Some((at, prev_hk, prev_first_t, prev_latest_t, ref plot, ref sum, ref win)) =
                *free_hold_cache.borrow()
            && prev_hk == hk
            && xm1 < prev_latest_t
            && src_buf.front_time().is_some_and(|ft_now| {
                ft_now <= xm0
                    || (src_buf.has_archive()
                        && src_buf.session_start_time().is_some_and(|st| {
                            let eff_st = st.max(min_cut.unwrap_or(f64::NEG_INFINITY));
                            (eff_st - prev_first_t).abs() <= 1e-9
                        }))
            })
            && at.elapsed() < Duration::from_millis(120)
        {
            return (plot.clone(), sum.clone(), win.clone());
        }

        let mut cache_guard = ov_cache.borrow_mut();
        let (mut plot, summary, window) = build_time_plot_cached(
            src_buf,
            &LocalScopeViewParams {
                visible: &vis,
                styles: &styles_map,
                is_dark: is_dark_mode,
                show_value_labels: val_labels,
                position_view: pos_v,
                display_units: disp_u,
                win_s,
                view_mode: vm,
                scale_mode: &scale_m,
                trig_mode: &tm,
                trig_ch: &tc,
                trig_edge: &te,
                trig_lvl: tl,
                frozen_t: ft,
                min_t_cut: min_cut,
                cursor_a: ca,
                cursor_b: cb,
                px_cols,
                show_overview: show_ov,
            },
            Some(&mut *cache_guard),
        );
        let has_points = plot.curves.iter().any(|c| !c.points.is_empty());
        let has_buffered_data = plot.axes["hasBufferedData"].as_bool() == Some(true);
        if !is_history {
            plot.axes["paused"] = paused.into();
            if !has_points {
                let hint = resolve_live_empty_hint(
                    paused,
                    !vis.is_empty(),
                    scope_connected.get(),
                    has_buffered_data,
                );
                plot.axes["emptyHint"] = hint.into();
            }
        } else if !has_points {
            let hint = if vis.is_empty() {
                "请在上方选择要显示的通道"
            } else {
                "当前时间窗口内无采样数据"
            };
            plot.axes["emptyHint"] = hint.into();
        }
        let shared = crate::ui::canvas_plot::SharedScopePlot(Rc::new(plot));
        if let Some((hk, _, _)) = free_hold_key
            && let (Some(f_min), Some(f_max)) = (
                shared.axes["fullXMin"].as_f64(),
                shared.axes["fullXMax"].as_f64(),
            )
        {
            *free_hold_cache.borrow_mut() = Some((
                Instant::now(),
                hk,
                f_min,
                f_max,
                shared.clone(),
                summary.clone(),
                window.clone(),
            ));
        } else {
            *free_hold_cache.borrow_mut() = None;
        }
        (shared, summary, window)
    });

    if !is_sub && !is_history {
        let single_source = Rc::clone(&scope_buf_rc);
        let armed_at = computed(move || {
            if trig_mode_sig.get() != "single" || paused_sig.get() {
                return None;
            }
            let _ = (trig_ch_sig.get(), trig_lvl_sig.get(), trig_edge_sig.get());
            Some(
                single_source
                    .borrow()
                    .back_time()
                    .unwrap_or(f64::NEG_INFINITY),
            )
        });
        effect(move || {
            let Some(armed) = armed_at.get() else {
                return;
            };
            let (plot, _, _) = time_plot_memo.get();
            if let Some(t) = plot.axes["triggerMarker"]["t"].as_f64()
                && t > armed
            {
                frozen_t_sig.set(plot.axes["fullXMax"].as_f64());
                x_mode_sig.set(ScopeXViewMode::Follow);
                paused_sig.set(true);
            }
        });
    }
    let paints_base = Rc::clone(&ctx.scope_paints);
    let paints_hover = Rc::clone(&ctx.scope_paints);
    let hover_samples = Rc::clone(&scope_buf_rc);
    let time_plot_doc_memo = computed(move || time_plot_memo.get().0);
    let time_base_memo = computed(move || {
        paints_base.set(paints_base.get().wrapping_add(1));
        let plot_doc = time_plot_doc_memo.get();
        let (w, h) = time_chart_size.get();
        let (painter, layout) = paint_scope_base(&plot_doc, w, h, dark(), None);
        (painter.finish(), Rc::new(layout))
    });
    let time_hover_drawing = computed(move || {
        let Some(hx) = time_hover_x.get() else {
            return Painter::new().finish();
        };
        paints_hover.set(paints_hover.get().wrapping_add(1));
        let (_, layout) = time_base_memo.get();
        let plot_doc = time_plot_doc_memo.get();
        let frozen = frozen_samples.get();
        let live = hover_samples.borrow();
        let buf = frozen.as_deref().unwrap_or(&live);
        let view = position_view.get();
        let units = display_units.get();
        let read = |curve: &ScopeCurve, t| time_domain::hover_value(buf, curve, t, &view, units);
        paint_scope_hover(
            Painter::new(),
            &plot_doc,
            dark(),
            Some(hx),
            Some(&read),
            &layout,
        )
        .0
        .finish()
    });
    let cursor_summary_memo = computed(move || {
        if show_cursors_sig.get() {
            time_plot_memo.get().1
        } else {
            None
        }
    });

    let buf_fft = Rc::clone(&scope_buf_rc);
    const LIVE_FFT_REFRESH_INTERVAL: Duration = Duration::from_millis(120);
    let fft_cache =
        RefCell::new(None::<(Instant, u64, u64, crate::ui::canvas_plot::SharedScopePlot)>);
    let fft_plot = computed(move || {
        if !show_fft_sig.get() {
            fft_cache.borrow_mut().take();
            return None;
        }
        let paused = paused_sig.get();
        if !is_history && !paused {
            let _ = scope_gen_sig.get();
        }
        let vis = plotted_channels_memo.get();
        let styles_map = channel_styles.get();
        let is_dark_mode = dark();
        let scale_m = scale_mode_sig.get();
        let window = time_plot_memo.get().2;
        let pts = fft_points.get();
        let pos_view = position_view.get();
        let units = display_units.get();
        let snapshot = frozen_samples.get();
        let (config_key, full_key) = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            vis.hash(&mut h);
            is_dark_mode.hash(&mut h);
            scale_m.hash(&mut h);
            pts.hash(&mut h);
            pos_view.hash(&mut h);
            units.hash(&mut h);
            paused.hash(&mut h);
            for (k, st) in &styles_map {
                k.hash(&mut h);
                st.color_pair.hash(&mut h);
                st.pattern.hash(&mut h);
                st.y_axis.hash(&mut h);
            }
            let cfg = h.finish();
            window.hash(&mut h);
            (cfg, h.finish())
        };
        if let Some((at, prev_cfg, prev_full, ref prev_doc)) = *fft_cache.borrow() {
            if (is_history || paused) && prev_full == full_key {
                return Some(prev_doc.clone());
            }
            if !is_history
                && !paused
                && prev_cfg == config_key
                && at.elapsed() < LIVE_FFT_REFRESH_INTERVAL
            {
                return Some(prev_doc.clone());
            }
        }
        let b = buf_fft.borrow();
        let fft_doc = crate::ui::canvas_plot::SharedScopePlot(Rc::new(build_fft_plot(
            snapshot.as_deref().unwrap_or(&b),
            &vis,
            &styles_map,
            is_dark_mode,
            &scale_m,
            window,
            pts,
            pos_view,
            units,
        )));
        *fft_cache.borrow_mut() = Some((Instant::now(), config_key, full_key, fft_doc.clone()));
        Some(fft_doc)
    });
    let controls = ChannelControls {
        visible_channels,
        hidden_channels,
        channel_styles,
        style_pop_ch,
        add_ch_pop_open,
        add_ch_query,
        user_customized,
        scale_mode_sig,
        trig_mode_sig,
        trig_ch_sig,
        channel_defs_memo,
        display_units,
        solo_restore,
    };
    {
        let panes_rc = Rc::clone(&group_channels.panes);
        let rev_sig = group_channels.rev;
        let pid = panel_id.to_owned();
        panes_rc.borrow_mut().insert(pid.clone(), controls);
        rev_sig.update(|n| *n = n.wrapping_add(1));
        cleanup(move || {
            let removed = {
                let mut map = panes_rc.borrow_mut();
                if map
                    .get(&pid)
                    .is_some_and(|cur| cur.visible_channels == controls.visible_channels)
                {
                    map.remove(&pid).is_some()
                } else {
                    false
                }
            };
            if removed {
                rev_sig.update(|n| *n = n.wrapping_add(1));
            }
        });
    }

    let toolbar = ScopeToolbar {
        is_history,
        controls,
        win_s_sig,
        x_mode_sig,
        y_reset_sig,
        trig_edge_sig,
        trig_lvl_sig,
        show_fft_sig,
        fft_points,
        paused_sig,
        frozen_t_sig,
        local_min_t_sig,
        show_cursors_sig,
        cursor_a_sig,
        cursor_b_sig,
        next_cursor_b,
        show_channels,
        frozen_samples,
        time_plot_memo,
        time_chart_size,
        resume_after_measurement,
    };
    toolbar.bind_controls(ctx, panel_id, &scope_buf_rc);
    let main_toolbar = (!is_sub || is_pane_zoomed).then(|| {
        toolbar.render(
            ctx,
            panel_id,
            &scope_buf_rc,
            history,
            toolbar_controls,
            (!is_sub && !is_pane_zoomed).then_some(group_channels),
        )
    });
    let sub_overlay = pane_overlay.map(|(default_title, ov_btns)| {
        view()
            .absolute()
            .top(px(6.0))
            .right(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(sub_scope_title_pill(default_title, custom_title))
            .child(picker::channel_picker_compact(ctx, panel_id, controls))
            .child(ov_btns)
            .into_element()
    });
    view()
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::app_bg())
        .when_some(main_toolbar, |v, bar| v.child(bar))
        .child(dynamic(move || {
            let Some(cs) = cursor_summary_memo.get() else {
                return view().into_element();
            };
            let head = cs["headline"].as_str().unwrap_or("").to_owned();
            let det = cs["details"].as_str().unwrap_or("").to_owned();
            scroll()
                .horizontal()
                .w_full()
                .h(px(23.0))
                .flex_shrink_0()
                .bg(pal::ACCENT_BLUE_SOFT)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .px_2()
                        .h(px(23.0))
                        .gap_3()
                        .child(
                            text(head)
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::ACCENT_BLUE),
                        )
                        .child(
                            text(det)
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .into_element()
        }))
        .child({
            let lw_wheel = Rc::clone(&last_wheel);
            let last_press_track: Rc<RefCell<Option<(Instant, f64, f64)>>> =
                Rc::new(RefCell::new(None));
            let pan_anchor: Rc<RefCell<Option<(PlotLayout, ScopeFreeView)>>> =
                Rc::new(RefCell::new(None));
            let pa_start = Rc::clone(&pan_anchor);
            let pa_move = Rc::clone(&pan_anchor);
            let plot_stack_h = signal(0.0_f32);
            view()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .p_1()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let h = b.size.height.0;
                        if (h - plot_stack_h.get_untracked()).abs() >= 0.5 {
                            plot_stack_h.set(h);
                        }
                    },
                )
                .child(
                    pannable_plot_2d(
                        time_hover_x,
                        1.5,
                        move || {
                            let (plot, _, _) = time_plot_memo.get_untracked();
                            let has_pts = plot.curves.iter().any(|c| !c.points.is_empty());
                            let layout = plot.layout(time_chart_size.get_untracked(), None);
                            let cur_mode = compose_view_mode(
                                x_mode_sig.get_untracked(),
                                y_free_sig.get_untracked(),
                            );
                            let free = snapshot_free_view(cur_mode, &layout, has_pts);
                            *pa_start.borrow_mut() = Some((layout, free));
                        },
                        move |origin, delta| {
                            if let Some((ref layout, base_free)) = *pa_move.borrow() {
                                let next = pan_free_view(layout, base_free, origin, delta);
                                batch(|| {
                                    x_mode_sig.set(ScopeXViewMode::Free(next.x));
                                    y_free_sig.set(ScopeYFreeView {
                                        y_left: next.y_left,
                                        y_right: next.y_right,
                                    });
                                });
                            }
                        },
                        {
                            let lpt = Rc::clone(&last_press_track);
                            move |e: &PressEvent| {
                                let px_x = f64::from(e.position.x.0);
                                let px_y = f64::from(e.position.y.0);
                                let now = Instant::now();
                                let mut is_dbl = e.clicks == 2;
                                if !is_dbl
                                    && let Some((prev_t, ox, oy)) = *lpt.borrow()
                                    && now.duration_since(prev_t) <= Duration::from_millis(380)
                                    && (px_x - ox).hypot(px_y - oy) <= 10.0
                                {
                                    is_dbl = true;
                                }
                                if is_dbl {
                                    *lpt.borrow_mut() = None;
                                    let (plot_doc, _, _) = time_plot_memo.get_untracked();
                                    let layout =
                                        plot_doc.layout(time_chart_size.get_untracked(), None);
                                    let (pad_l, plot_w, _, _) = layout.x_bounds;
                                    let max_y = f64::from(layout.top + layout.height);
                                    let cur_y = y_free_sig.get_untracked();
                                    if px_x < pad_l && px_y <= max_y && cur_y.y_left.is_some() {
                                        y_free_sig.set(ScopeYFreeView {
                                            y_left: None,
                                            ..cur_y
                                        });
                                        return;
                                    }
                                    if layout.right.is_some()
                                        && px_x > pad_l + plot_w
                                        && px_y <= max_y
                                        && cur_y.y_right.is_some()
                                    {
                                        y_free_sig.set(ScopeYFreeView {
                                            y_right: None,
                                            ..cur_y
                                        });
                                        return;
                                    }
                                    let next_mode = if is_history {
                                        ScopeXViewMode::All
                                    } else {
                                        match x_mode_sig.get_untracked() {
                                            ScopeXViewMode::Follow | ScopeXViewMode::Free(_) => {
                                                ScopeXViewMode::All
                                            }
                                            ScopeXViewMode::All => ScopeXViewMode::Follow,
                                        }
                                    };
                                    x_mode_sig.set(next_mode);
                                    return;
                                }
                                *lpt.borrow_mut() = Some((now, px_x, px_y));
                                if !show_cursors_sig.get_untracked() {
                                    return;
                                }
                                let (plot_doc, _, _) = time_plot_memo.get_untracked();
                                let size = time_chart_size.get_untracked();
                                let (pad_l, plot_w, x_min, x_max) = plot_doc.x_bounds(size, None);
                                if px_x >= pad_l && px_x <= pad_l + plot_w {
                                    let norm = ((px_x - pad_l) / plot_w).clamp(0.0, 1.0);
                                    let x_val = x_min + norm * (x_max - x_min);
                                    if !next_cursor_b.get_untracked() {
                                        cursor_a_sig.set(Some(x_val));
                                        next_cursor_b.set(true);
                                    } else {
                                        cursor_b_sig.set(Some(x_val));
                                        next_cursor_b.set(false);
                                    }
                                }
                            }
                        },
                    )
                    .flex_grow(move || {
                        if show_fft_sig.get() {
                            fft_split_ratio.get().clamp(0.15, 0.85)
                        } else {
                            1.0
                        }
                    })
                    .on_layout(
                        move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                            let w = f64::from(b.size.width.0.round()).max(260.0);
                            let h = f64::from(b.size.height.0.round()).max(100.0);
                            let (ow, oh) = time_chart_size.get_untracked();
                            if (w - ow).abs() >= 2.0 || (h - oh).abs() >= 2.0 {
                                time_chart_size.set((w, h));
                            }
                        },
                    )
                    .on_wheel(move |e: &WheelEvent| {
                        let (_, dy) = e.delta.xy();
                        if dy.abs() < 0.15 {
                            return;
                        }
                        let now = Instant::now();
                        if now.duration_since(*lw_wheel.borrow()) < Duration::from_millis(12) {
                            return;
                        }
                        *lw_wheel.borrow_mut() = now;
                        let zoom_in = dy < 0.0;
                        let factor = if zoom_in { 1.18 } else { 1.0 / 1.18 };

                        let (plot, _, _) = time_plot_memo.get_untracked();
                        let has_pts = plot.curves.iter().any(|c| !c.points.is_empty());
                        let layout = plot.layout(time_chart_size.get_untracked(), None);
                        let cursor = (f64::from(e.position.x.0), f64::from(e.position.y.0));
                        let x_only_mod = e.modifiers.ctrl || e.modifiers.alt || e.modifiers.cmd;
                        let cur_mode = compose_view_mode(
                            x_mode_sig.get_untracked(),
                            y_free_sig.get_untracked(),
                        );
                        let (next, span) = wheel_scope_view(
                            cur_mode,
                            paused_sig.get_untracked() || is_history,
                            &layout,
                            has_pts,
                            cursor,
                            e.modifiers.shift,
                            x_only_mod,
                            factor,
                        );
                        let (next_x, next_y) = split_view_mode(next);
                        batch(|| {
                            win_s_sig.set(span);
                            x_mode_sig.set(next_x);
                            y_free_sig.set(next_y);
                        });
                    })
                    .child(
                        canvas(move || Painter::from(time_base_memo.get().0))
                            .w_full()
                            .h_full(),
                    )
                    .child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .absolute()
                            .inset(px(0.0))
                            .child(
                                canvas(move || Painter::from(time_hover_drawing.get()))
                                    .w_full()
                                    .h_full(),
                            ),
                    )
                    .child(dynamic(move || {
                        let (plot, _, _) = time_plot_memo.get();
                        let Some(hint) = plot.axes["emptyHint"].as_str().filter(|s| !s.is_empty())
                        else {
                            return view().into_element();
                        };
                        empty_state_overlay("scope", hint)
                    })),
                )
                .child(when(
                    move || show_fft_sig.get(),
                    move || spectrum_resize_handle(plot_stack_h, fft_split_ratio),
                ))
                .child(when(
                    move || show_fft_sig.get(),
                    move || spectrum::panel(fft_plot, fft_band, fft_points, fft_split_ratio),
                ))
                .when_some(sub_overlay, |v, ov| v.child(ov))
        })
        .into_element()
}

fn pannable_plot(
    hover: Signal<Option<f64>>,
    threshold: f64,
    pan: impl Fn(f64) + 'static,
    click: impl Fn(&PressEvent) + 'static,
) -> View {
    let pan = Rc::new(pan);
    let pan_move = Rc::clone(&pan);
    let pan_up = Rc::clone(&pan);
    let pan_leave = Rc::clone(&pan);
    let dragged = signal(false);
    let last_x = signal(None::<f64>);
    let pending_dx = Rc::new(std::cell::Cell::new(0.0_f64));
    let pending_move = Rc::clone(&pending_dx);
    let pending_up = Rc::clone(&pending_dx);
    let pending_leave = Rc::clone(&pending_dx);
    let last_pan_at: Rc<std::cell::Cell<Option<Instant>>> = Rc::new(std::cell::Cell::new(None));
    let last_pan_down = Rc::clone(&last_pan_at);
    let last_pan_up = Rc::clone(&last_pan_at);
    let last_pan_leave = Rc::clone(&last_pan_at);
    let last_hover_at: Rc<std::cell::Cell<Option<Instant>>> = Rc::new(std::cell::Cell::new(None));
    view()
        .relative()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .rounded_lg()
        .overflow_hidden()
        .cursor(Cursor::Crosshair)
        .on_press_down(move |e: &PressEvent| {
            dragged.set(false);
            pending_dx.set(0.0);
            last_pan_down.set(None);
            last_x.set(Some(f64::from(e.position.x.0)));
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let x = f64::from(e.position.x.0);
            if e.pressed_button == Some(MouseButton::Left) {
                let Some(previous) = last_x.get_untracked() else {
                    return;
                };
                let dx = x - previous;
                if dx != 0. && (dragged.get_untracked() || dx.abs() >= threshold) {
                    dragged.set(true);
                    last_x.set(Some(x));
                    if hover.get_untracked().is_some() {
                        hover.set(None);
                    }
                    let total_dx = pending_move.get() + dx;
                    let now = Instant::now();
                    if last_pan_at.get().is_none_or(|t0| {
                        now.saturating_duration_since(t0) >= Duration::from_millis(12)
                    }) {
                        pending_move.set(0.0);
                        last_pan_at.set(Some(now));
                        pan_move(total_dx);
                    } else {
                        pending_move.set(total_dx);
                    }
                }
                return;
            } else if last_x.get_untracked().is_some() {
                last_x.set(None);
            }
            let qx = (x * 2.0).round() * 0.5;
            if hover.get_untracked() != Some(qx) {
                let now = Instant::now();
                if hover.get_untracked().is_none()
                    || last_hover_at.get().is_none_or(|t0| {
                        now.saturating_duration_since(t0) >= Duration::from_millis(10)
                    })
                {
                    last_hover_at.set(Some(now));
                    hover.set(Some(qx));
                }
            }
        })
        .on_press(move |e: &PressEvent| {
            if !dragged.get_untracked() {
                click(e);
            }
        })
        .on_mouse_up(move |_: &MouseEvent| {
            let rem = pending_up.replace(0.0);
            if rem != 0.0 {
                pan_up(rem);
            }
            last_pan_up.set(None);
            last_x.set(None);
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            let rem = pending_leave.replace(0.0);
            if rem != 0.0 {
                pan_leave(rem);
            }
            last_pan_leave.set(None);
            last_x.set(None);
            hover.set(None);
        })
}

fn pannable_plot_2d(
    hover: Signal<Option<f64>>,
    threshold: f64,
    begin_pan: impl Fn() + 'static,
    pan: impl Fn((f64, f64), (f64, f64)) + 'static,
    click: impl Fn(&PressEvent) + 'static,
) -> View {
    let pan = Rc::new(pan);
    let pan_move = Rc::clone(&pan);
    let pan_up = Rc::clone(&pan);
    let pan_leave = Rc::clone(&pan);
    let dragged = signal(false);
    let origin = signal(None::<(f64, f64)>);
    let pending: Rc<std::cell::Cell<Option<((f64, f64), (f64, f64))>>> =
        Rc::new(std::cell::Cell::new(None));
    let pending_move = Rc::clone(&pending);
    let pending_up = Rc::clone(&pending);
    let pending_leave = Rc::clone(&pending);
    let last_pan_at: Rc<std::cell::Cell<Option<Instant>>> = Rc::new(std::cell::Cell::new(None));
    let last_pan_down = Rc::clone(&last_pan_at);
    let last_pan_up = Rc::clone(&last_pan_at);
    let last_pan_leave = Rc::clone(&last_pan_at);
    let last_hover_at: Rc<std::cell::Cell<Option<Instant>>> = Rc::new(std::cell::Cell::new(None));
    view()
        .relative()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .rounded_lg()
        .overflow_hidden()
        .cursor(Cursor::Crosshair)
        .on_press_down(move |e: &PressEvent| {
            dragged.set(false);
            pending.set(None);
            last_pan_down.set(None);
            origin.set(Some((f64::from(e.position.x.0), f64::from(e.position.y.0))));
            begin_pan();
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let x = f64::from(e.position.x.0);
            let y = f64::from(e.position.y.0);
            if e.pressed_button == Some(MouseButton::Left) {
                let Some((ox, oy)) = origin.get_untracked() else {
                    return;
                };
                let dx = x - ox;
                let dy = y - oy;
                if dragged.get_untracked() || dx.hypot(dy) >= threshold {
                    dragged.set(true);
                    if hover.get_untracked().is_some() {
                        hover.set(None);
                    }
                    let now = Instant::now();
                    if last_pan_at.get().is_none_or(|t0| {
                        now.saturating_duration_since(t0) >= Duration::from_millis(12)
                    }) {
                        pending_move.set(None);
                        last_pan_at.set(Some(now));
                        pan_move((ox, oy), (dx, dy));
                    } else {
                        pending_move.set(Some(((ox, oy), (dx, dy))));
                    }
                }
                return;
            } else if origin.get_untracked().is_some() {
                origin.set(None);
            }
            let qx = (x * 2.0).round() * 0.5;
            if hover.get_untracked() != Some(qx) {
                let now = Instant::now();
                if hover.get_untracked().is_none()
                    || last_hover_at.get().is_none_or(|t0| {
                        now.saturating_duration_since(t0) >= Duration::from_millis(10)
                    })
                {
                    last_hover_at.set(Some(now));
                    hover.set(Some(qx));
                }
            }
        })
        .on_press(move |e: &PressEvent| {
            if !dragged.get_untracked() {
                click(e);
            }
        })
        .on_mouse_up(move |_: &MouseEvent| {
            if let Some((orig, d)) = pending_up.take() {
                pan_up(orig, d);
            }
            last_pan_up.set(None);
            origin.set(None);
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            if let Some((orig, d)) = pending_leave.take() {
                pan_leave(orig, d);
            }
            last_pan_leave.set(None);
            origin.set(None);
            hover.set(None);
        })
}

const MIN_TIME_SPAN_S: f64 = 0.005;
const MAX_TIME_SPAN_S: f64 = 1e6;
const MIN_Y_SPAN: f64 = 1e-9;
const MAX_Y_SPAN: f64 = 1e12;

pub(super) fn snapshot_free_view(
    mode: ScopeViewMode,
    layout: &PlotLayout,
    has_points: bool,
) -> ScopeFreeView {
    let (_, _, x0, x1) = layout.x_bounds;
    let y_left_cur = (layout.left.min, layout.left.min + layout.left.span);
    let y_right_cur = layout.right.as_ref().map(|a| (a.min, a.min + a.span));
    match mode {
        ScopeViewMode::Free(existing) => ScopeFreeView {
            x: existing.x.or(Some((x0, x1))),
            y_left: existing.y_left.or(has_points.then_some(y_left_cur)),
            y_right: existing
                .y_right
                .or_else(|| has_points.then_some(y_right_cur).flatten()),
        },
        ScopeViewMode::Follow | ScopeViewMode::All => ScopeFreeView {
            x: Some((x0, x1)),
            y_left: has_points.then_some(y_left_cur),
            y_right: has_points.then_some(y_right_cur).flatten(),
        },
    }
}

fn pan_free_view(
    layout: &PlotLayout,
    base: ScopeFreeView,
    (ox, oy): (f64, f64),
    (dx, dy): (f64, f64),
) -> ScopeFreeView {
    let (pad_l, plot_w, lx0, lx1) = layout.x_bounds;
    let pad_t = f64::from(layout.top);
    let plot_h = f64::from(layout.height);
    let in_left_y = ox < pad_l && oy <= pad_t + plot_h;
    let in_right_y = layout.right.is_some() && ox > pad_l + plot_w && oy <= pad_t + plot_h;
    let in_bottom_x = oy > pad_t + plot_h;
    let (pan_x, pan_yl, pan_yr) = if in_left_y {
        (false, true, false)
    } else if in_right_y {
        (false, false, true)
    } else if in_bottom_x {
        (true, false, false)
    } else {
        (true, true, true)
    };
    let mut out = base;
    if pan_x && plot_w > 10.0 {
        let (x0, x1) = base.x.unwrap_or((lx0, lx1));
        let dt = -dx * (x1 - x0) / plot_w;
        out.x = Some((x0 + dt, x1 + dt));
    }
    if pan_yl && plot_h > 10.0 {
        let (y0, y1) = base
            .y_left
            .unwrap_or((layout.left.min, layout.left.min + layout.left.span));
        let dv = dy * (y1 - y0) / plot_h;
        out.y_left = Some((y0 + dv, y1 + dv));
    }
    if pan_yr
        && plot_h > 10.0
        && let Some(ref right_ax) = layout.right
    {
        let (y0, y1) = base
            .y_right
            .unwrap_or((right_ax.min, right_ax.min + right_ax.span));
        let dv = dy * (y1 - y0) / plot_h;
        out.y_right = Some((y0 + dv, y1 + dv));
    }
    out
}

fn zoom_range(
    (lo, hi): (f64, f64),
    fraction: f64,
    factor: f64,
    min_span: f64,
    max_span: f64,
) -> (f64, f64) {
    let previous = (hi - lo).max(min_span);
    let scaled = previous / factor;
    let span = if scaled.is_finite() {
        scaled.clamp(min_span, max_span)
    } else {
        previous
    };
    let start = lo + fraction.clamp(0.0, 1.0) * (previous - span);
    (start, start + span)
}

#[allow(clippy::too_many_arguments)]
fn wheel_scope_view(
    mode: ScopeViewMode,
    paused: bool,
    layout: &PlotLayout,
    has_points: bool,
    (px_x, px_y): (f64, f64),
    shift: bool,
    x_only_mod: bool,
    factor: f64,
) -> (ScopeViewMode, f64) {
    let (pad_l, plot_w, x_min, x_max) = layout.x_bounds;
    let pad_t = f64::from(layout.top);
    let plot_h = f64::from(layout.height);
    let x_frac = ((px_x - pad_l) / plot_w.max(1.0)).clamp(0.0, 1.0);
    let y_frac = ((pad_t + plot_h - px_y) / plot_h.max(1.0)).clamp(0.0, 1.0);

    let in_left_y = px_x < pad_l && px_y <= pad_t + plot_h;
    let in_right_y = layout.right.is_some() && px_x > pad_l + plot_w && px_y <= pad_t + plot_h;
    let in_bottom_x = px_y > pad_t + plot_h;

    if !paused
        && matches!(mode, ScopeViewMode::All | ScopeViewMode::Follow)
        && !in_left_y
        && !in_right_y
        && !shift
    {
        return wheel_view(mode, false, (x_min, x_max), x_frac, factor);
    }

    let mut free = snapshot_free_view(mode, layout, has_points);
    let (zoom_x, zoom_yl, zoom_yr) = if in_left_y {
        (false, true, false)
    } else if in_right_y {
        (false, false, true)
    } else if in_bottom_x || x_only_mod {
        (true, false, false)
    } else if shift {
        (false, true, true)
    } else {
        (true, true, true)
    };

    if zoom_x {
        let cur_x = free.x.unwrap_or((x_min, x_max));
        free.x = Some(zoom_range(
            cur_x,
            x_frac,
            factor,
            MIN_TIME_SPAN_S,
            MAX_TIME_SPAN_S,
        ));
    }
    if zoom_yl {
        let cur_yl = free
            .y_left
            .unwrap_or((layout.left.min, layout.left.min + layout.left.span));
        free.y_left = Some(zoom_range(cur_yl, y_frac, factor, MIN_Y_SPAN, MAX_Y_SPAN));
    }
    if zoom_yr && let Some(ref right_ax) = layout.right {
        let cur_yr = free
            .y_right
            .unwrap_or((right_ax.min, right_ax.min + right_ax.span));
        free.y_right = Some(zoom_range(cur_yr, y_frac, factor, MIN_Y_SPAN, MAX_Y_SPAN));
    }
    let span = free
        .x
        .map_or((x_max - x_min).max(MIN_TIME_SPAN_S), |(a, b)| {
            (b - a).max(MIN_TIME_SPAN_S)
        });
    (ScopeViewMode::Free(free), span)
}

fn wheel_view(
    mode: ScopeViewMode,
    paused: bool,
    (min, max): (f64, f64),
    fraction: f64,
    factor: f64,
) -> (ScopeViewMode, f64) {
    let (start, end) = zoom_range(
        (min, max),
        fraction,
        factor,
        MIN_TIME_SPAN_S,
        MAX_TIME_SPAN_S,
    );
    let span = (end - start).max(MIN_TIME_SPAN_S);
    if !paused && matches!(mode, ScopeViewMode::All | ScopeViewMode::Follow) {
        return (ScopeViewMode::Follow, span);
    }
    let base = match mode {
        ScopeViewMode::Free(existing) => existing,
        ScopeViewMode::Follow | ScopeViewMode::All => ScopeFreeView::default(),
    };
    (
        ScopeViewMode::Free(ScopeFreeView {
            x: Some((start, start + span)),
            ..base
        }),
        span,
    )
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    fn live_overview_follows_after_either_wheel_direction() {
        for (factor, span) in [(1.2, 100.), (0.5, 240.)] {
            let (mode, w) = wheel_view(ScopeViewMode::All, false, (9., 129.), 0.3, factor);
            assert_eq!(mode, ScopeViewMode::Follow);
            assert_eq!(w, span);
        }
    }

    #[test]
    fn wheel_preserves_cursor_time_when_paused_or_panned() {
        let (mode, w) = wheel_view(ScopeViewMode::All, true, (9., 129.), 0.3, 1.2);
        assert_eq!(w, 100.);
        assert_eq!(
            mode,
            ScopeViewMode::Free(ScopeFreeView {
                x: Some((15., 115.)),
                y_left: None,
                y_right: None,
            })
        );
        let (panned, _) = wheel_view(mode, false, (15., 115.), 0.3, 2.);
        assert_eq!(
            panned,
            ScopeViewMode::Free(ScopeFreeView {
                x: Some((30., 80.)),
                y_left: None,
                y_right: None,
            })
        );
        let (mode, w) = wheel_view(ScopeViewMode::Follow, true, (10., 70.), 0.5, 0.5);
        assert_eq!(w, 120.);
        assert_eq!(
            mode,
            ScopeViewMode::Free(ScopeFreeView {
                x: Some((-20., 100.)),
                y_left: None,
                y_right: None,
            })
        );
    }

    #[test]
    fn free_mode_zooms_and_pans_both_axes_and_respects_gutters() {
        let mut plot = ScopePlot {
            axes: json!({"compact": true, "xMin": 0.0, "xMax": 10.0, "yMin": -20.0, "yMax": 20.0, "y2Min": 0.0, "y2Max": 100.0}),
            curves: vec![
                ScopeCurve {
                    source_col: 1,
                    normalization: None,
                    label: "v".into(),
                    unit: "V".into(),
                    rgb: [0, 200, 0],
                    right_axis: false,
                    pattern: CurvePattern::Solid,
                    line_width: 1.5,
                    point_size: 0.0,
                    points: vec![[0.0, -10.0], [10.0, 10.0]],
                    overview: Vec::new(),
                    latest: None,
                },
                ScopeCurve {
                    source_col: 2,
                    normalization: None,
                    label: "i".into(),
                    unit: "A".into(),
                    rgb: [0, 100, 255],
                    right_axis: true,
                    pattern: CurvePattern::Solid,
                    line_width: 1.5,
                    point_size: 0.0,
                    points: vec![[0.0, 10.0], [10.0, 90.0]],
                    overview: Vec::new(),
                    latest: None,
                },
            ],
        };
        let layout = plot.layout((800.0, 400.0), None);
        let (pad_l, plot_w, _, _) = layout.x_bounds;
        let pad_t = f64::from(layout.top);
        let plot_h = f64::from(layout.height);
        let center = (pad_l + plot_w * 0.5, pad_t + plot_h * 0.5);

        let init_free = snapshot_free_view(ScopeViewMode::Follow, &layout, true);
        let panned = pan_free_view(&layout, init_free, center, (plot_w * 0.25, plot_h * 0.25));
        assert_eq!(panned.x, Some((-2.5, 7.5)));
        assert_eq!(panned.y_left, Some((-10.0, 30.0)));
        assert_eq!(panned.y_right, Some((25.0, 125.0)));

        let left_only = pan_free_view(
            &layout,
            init_free,
            (pad_l * 0.5, center.1),
            (50.0, plot_h * 0.5),
        );
        assert_eq!(left_only.x, Some((0.0, 10.0)));
        assert_eq!(left_only.y_left, Some((0.0, 40.0)));
        assert_eq!(left_only.y_right, Some((0.0, 100.0)));

        let (zoomed_mode, span) = wheel_scope_view(
            ScopeViewMode::Free(init_free),
            false,
            &layout,
            true,
            center,
            false,
            false,
            2.0,
        );
        assert!((span - 5.0).abs() < 1e-9);
        assert_eq!(
            zoomed_mode,
            ScopeViewMode::Free(ScopeFreeView {
                x: Some((2.5, 7.5)),
                y_left: Some((-10.0, 10.0)),
                y_right: Some((25.0, 75.0)),
            })
        );

        plot.axes["yMin"] = json!(-10.0);
        plot.axes["yMax"] = json!(10.0);
        let zoomed_layout = plot.layout((800.0, 400.0), None);
        assert!((zoomed_layout.left.min - -10.0).abs() < 1e-9);
        assert!((zoomed_layout.left.span - 20.0).abs() < 1e-9);
    }

    #[test]
    fn sub_scope_zoom_isolates_selected_sub_pane_and_falls_back_when_removed() {
        assert_eq!(
            resolve_visible_pane_ids(&[1, 2, 3], None),
            (vec![0, 1, 2, 3], None)
        );
        assert_eq!(
            resolve_visible_pane_ids(&[1, 2, 3], Some(2)),
            (vec![2], Some(2))
        );
        assert_eq!(
            resolve_visible_pane_ids(&[1, 3], Some(2)),
            (vec![0, 1, 3], None)
        );
        assert_eq!(
            resolve_visible_pane_ids(&[1, 2], Some(0)),
            (vec![0], Some(0))
        );
        assert_eq!(resolve_visible_pane_ids(&[], Some(0)), (vec![0], None));
    }

    #[test]
    fn tx_channels_default_to_solid_and_rx_or_host_commands_default_to_dashed() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({
            "seq": 1,
            "channels": ["em_torque_nm", "rx_iq_a", "cmd_iq_a", "rx_mode", "pd_kp"],
            "channelDefs": [
                {"id": "em_torque_nm", "label": "Tx 电磁力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "dashed": false},
                {"id": "rx_iq_a", "label": "Rx q 轴电流", "group": "RxPDO · 实际接收", "unit": "A", "dashed": true},
                {"id": "cmd_iq_a", "label": "下发 q 轴电流", "group": "工作台 · 下发指令", "unit": "A", "dashed": true},
                {"id": "rx_mode", "label": "Rx 控制模式", "unit": ""},
                {"id": "pd_kp", "label": "PD 环 Kp", "unit": ""}
            ],
            "rows": [[0.0, 1.0, 2.0, 3.0, 9.0, 10.0]]
        }));
        let units = DisplayUnits::default();
        assert_eq!(
            make_curve(&buf, 0, None, false, false, units).pattern,
            CurvePattern::Solid
        );
        for idx in 1..5 {
            assert_eq!(
                make_curve(&buf, idx, None, false, false, units).pattern,
                CurvePattern::Dashed
            );
        }
        let color_only = ScopeChannelStyle {
            color_pair: Some((0x112233, 0x445566)),
            ..Default::default()
        };
        assert_eq!(
            make_curve(&buf, 1, Some(&color_only), false, false, units).pattern,
            CurvePattern::Dashed
        );
        let forced_solid = ScopeChannelStyle {
            pattern: Some("solid".into()),
            ..Default::default()
        };
        assert_eq!(
            make_curve(&buf, 1, Some(&forced_solid), false, false, units).pattern,
            CurvePattern::Solid
        );
    }

    #[test]
    fn live_empty_hint_distinguishes_panned_empty_window_from_waiting_for_samples() {
        assert_eq!(
            resolve_live_empty_hint(false, false, true, true),
            "请先在上方或 PDO 面板添加要观察的通道"
        );
        assert_eq!(
            resolve_live_empty_hint(false, true, true, true),
            "当前时间窗口内无采样数据"
        );
        assert_eq!(
            resolve_live_empty_hint(true, true, true, true),
            "当前时间窗口内无采样数据"
        );
        assert_eq!(resolve_live_empty_hint(true, true, true, false), "已冻结");
        assert_eq!(
            resolve_live_empty_hint(false, true, false, false),
            "未连接设备, 连接后将实时显示波形"
        );
        assert_eq!(
            resolve_live_empty_hint(false, true, true, false),
            "等待波形采样数据..."
        );
    }
}

#[cfg(test)]
mod pane_tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct PaneDemoProps {}

    #[test]
    fn resizing_or_dragging_across_plots_cannot_start_a_pan() {
        thread_local! {
            static PANS: RefCell<Vec<(usize, f64)>> = const { RefCell::new(Vec::new()) };
        }
        #[component]
        fn PlotDemo(_props: PaneDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let plot = |id| {
                pannable_plot(
                    signal(None),
                    1.5,
                    move |dx| {
                        PANS.with_borrow_mut(|pans| pans.push((id, dx)));
                    },
                    |_| panic!("a drag cannot count as a click"),
                )
            };
            view()
                .flex()
                .flex_col()
                .size_full()
                .child(plot(0))
                .child(plot(1))
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.), px(600.)));
        core.mount_root(&Root::new::<PlotDemo>(PaneDemoProps::default));
        let initial = core.commit().unwrap();
        let mut plots: Vec<_> = initial
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create { id, .. } if core.listens(*id, EventKind::MouseMove) => {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        plots.sort_by_key(|id| core.measure(*id).unwrap().page.y.0 as i32);
        assert_eq!(plots.len(), 2);
        let drag = |x| {
            let point = Point::new(px(x), px(30.));
            EventPayload::Mouse(MouseEvent::new(
                point,
                point,
                Default::default(),
                Some(MouseButton::Left),
            ))
        };
        for x in [100., 104., 111.] {
            core.set_viewport(Size::new(px(800.), px(500. + x)));
            core.commit();
            assert!(core.component_event(plots[0], EventKind::MouseMove, &drag(x)));
        }
        PANS.with_borrow(|pans| assert!(pans.is_empty()));
        let press = EventPayload::Press(PressEvent {
            position: Point::new(px(100.), px(30.)),
            ..Default::default()
        });
        for (i, end) in [EventKind::MouseUp, EventKind::MouseLeave]
            .into_iter()
            .enumerate()
        {
            let id = plots[i];
            assert!(core.component_event(id, EventKind::PressDown, &press));
            core.component_event(id, EventKind::MouseMove, &drag(101.));
            core.component_event(id, EventKind::MouseMove, &drag(108.));
            core.component_event(plots[1 - i], EventKind::MouseMove, &drag(120.));
            core.component_event(plots[1 - i], EventKind::MouseMove, &drag(140.));
            assert!(core.component_event(id, end, &EventPayload::Mouse(MouseEvent::default())));
            core.component_event(id, EventKind::MouseMove, &drag(150.));
            assert!(core.component_event(id, EventKind::Press, &press));
        }
        PANS.with_borrow(|pans| assert_eq!(pans, &[(0, 8.), (1, 8.)]));
    }

    #[test]
    fn adaptive_grid_groups_sub_scopes_cleanly_by_count() {
        assert_eq!(scope_pane_rows(&[0], false), vec![vec![0]]);
        assert_eq!(scope_pane_rows(&[0, 1], false), vec![vec![0], vec![1]]);
        assert_eq!(
            scope_pane_rows(&[0, 1, 2], false),
            vec![vec![0], vec![1, 2]]
        );
        assert_eq!(
            scope_pane_rows(&[0, 1, 2, 3], false),
            vec![vec![0, 1], vec![2, 3]]
        );
        assert_eq!(
            scope_pane_rows(&[0, 1, 2, 3, 4], false),
            vec![vec![0, 1], vec![2, 3], vec![4]]
        );
        assert_eq!(
            scope_pane_rows(&[0, 1, 2, 3], true),
            vec![vec![0], vec![1], vec![2], vec![3]]
        );
    }

    #[test]
    fn resize_handles_conserve_total_weight_and_enforce_minimum_share() {
        let next = resize_adjacent(&[1.0, 1.0], 0, 100.0, 400.0);
        assert!((next[0] - 1.5).abs() < 1e-5);
        assert!((next[1] - 0.5).abs() < 1e-5);

        let clamped = resize_adjacent(&[1.0, 1.0], 0, 900.0, 400.0);
        assert!((clamped[0] + clamped[1] - 2.0).abs() < 1e-5);
        assert!(clamped[1] >= 0.23);

        assert!((resize_ratio(0.5, 100.0, 500.0) - 0.7).abs() < 1e-5);
        assert_eq!(resize_ratio(0.5, 900.0, 500.0), 0.85);
        assert_eq!(resize_ratio(0.5, -900.0, 500.0), 0.15);
    }

    #[test]
    fn sub_scope_title_pill_supports_double_click_inline_edit_and_escape_cancel() {
        use nsh_core::ViewKind;

        thread_local! {
            static LAST_TITLE: RefCell<Option<String>> = const { RefCell::new(None) };
        }
        #[component]
        fn TitleDemo(_props: PaneDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let custom = signal(None::<String>);
            effect(move || {
                LAST_TITLE.with_borrow_mut(|slot| *slot = custom.get());
            });
            sub_scope_title_pill("子示波器 1".into(), custom)
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.), px(120.)));
        core.mount_root(&Root::new::<TitleDemo>(PaneDemoProps::default));
        let initial = core.commit().unwrap();
        assert!(initial.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "子示波器 1"
        )));
        assert!(!initial.items.iter().any(|item| matches!(
            item,
            MountItem::Create {
                kind: ViewKind::Input,
                ..
            }
        )));

        let pill_id = initial
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .unwrap();

        assert!(core.component_event(
            pill_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 1,
                ..Default::default()
            }),
        ));
        assert!(
            core.commit()
                .is_none_or(|b| !b.items.iter().any(|item| matches!(
                    item,
                    MountItem::Create {
                        kind: ViewKind::Input,
                        ..
                    }
                )))
        );

        assert!(core.component_event(
            pill_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 2,
                ..Default::default()
            }),
        ));
        let edit_batch = core.commit().expect("inline input mounted on double click");
        let input_id = edit_batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .unwrap();

        core.component_event(
            input_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "力矩环波形".into(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            input_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "力矩环波形".into(),
                count: 1,
            },
        );
        let committed = core.commit().expect("reverted to display pill");
        assert!(committed.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "力矩环波形"
        )));
        LAST_TITLE.with_borrow(|slot| {
            assert_eq!(slot.as_deref(), Some("力矩环波形"));
        });

        let pill_id_2 = committed
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .unwrap();
        core.component_event(
            pill_id_2,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 2,
                ..Default::default()
            }),
        );
        let edit_batch_2 = core.commit().unwrap();
        let input_id_2 = edit_batch_2
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .unwrap();
        core.component_event(
            input_id_2,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "临时名字".into(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            input_id_2,
            EventKind::KeyPress,
            &EventPayload::Map(vec![(
                "key",
                nsh_core::PayloadValue::Str("Escape".to_owned()),
            )]),
        );
        let cancelled = core.commit().expect("reverted to display pill on Escape");
        assert!(cancelled.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "力矩环波形"
        )));
        LAST_TITLE.with_borrow(|slot| {
            assert_eq!(slot.as_deref(), Some("力矩环波形"));
        });
    }

    #[test]
    fn spectrum_split_handle_resizes_panes_and_fft_dropdown_omits_search_box() {
        use nsh_core::{NodeId, PointerType, ROOT_ID, TouchEvent, TouchPhase, TouchPoint};

        #[component]
        fn SplitDemo(_props: PaneDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let stack_h = signal(0.0_f32);
            let ratio = signal(0.5_f32);
            let band = signal(crate::ui::state::Band::default());
            let pts = signal(2048usize);
            let fft_plot = computed(|| None::<crate::ui::canvas_plot::SharedScopePlot>);
            view()
                .flex()
                .flex_col()
                .size_full()
                .p_1()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        stack_h.set(b.size.height.0);
                    },
                )
                .child(
                    view()
                        .test_id("demo-time-pane")
                        .flex_1()
                        .flex_grow(move || ratio.get().clamp(0.15, 0.85))
                        .w_full()
                        .min_h(px(0.0)),
                )
                .child(spectrum_resize_handle(stack_h, ratio))
                .child(spectrum::panel(fft_plot, band, pts, ratio))
        }

        let flush = |core: &mut Core<ApproxTextEngine>| {
            let mut events = Vec::new();
            for _ in 0..8 {
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events.drain(..) {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                let _ = core.commit();
            }
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.0), px(516.0)));
        core.mount_root(&Root::new::<SplitDemo>(PaneDemoProps::default));
        let batch = core.commit().unwrap();
        flush(&mut core);

        assert!(!batch.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text.contains("搜索选项")
        )));

        let find_id = |target: &str| -> NodeId {
            batch
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::ViewProps { id, props }
                        if props.test_id.as_deref() == Some(target) =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let time_id = find_id("demo-time-pane");
        let handle_id = find_id("scope-spectrum-split-handle");
        let spec_id = find_id("scope-spectrum");

        let h0_time = core.measure(time_id).unwrap().frame.size.height.0;
        let h0_spec = core.measure(spec_id).unwrap().frame.size.height.0;
        assert_eq!(h0_time, 250.0);
        assert_eq!(h0_spec, 250.0);

        let send_touch = |core: &mut Core<ApproxTextEngine>, phase: TouchPhase, y: f32, ts: f64| {
            let pt = TouchPoint {
                id: 1,
                target: handle_id,
                path: vec![handle_id],
                page: Point::new(px(200.0), px(y)),
                location: Point::new(px(200.0), px(2.5)),
                changed: true,
                pointer_type: PointerType::Mouse,
                pressure: if phase == TouchPhase::End { 0.0 } else { 0.5 },
                tilt_x: 0.0,
                tilt_y: 0.0,
                coalesced: Vec::new(),
                eraser: false,
                barrel: false,
            };
            let ev = TouchEvent {
                phase,
                timestamp: ts,
                points: vec![pt],
                activated: None,
                modifiers: Default::default(),
            };
            core.component_event(
                ROOT_ID,
                EventKind::Touch,
                &EventPayload::Touch(Box::new(ev)),
            );
            let _ = core.commit();
            flush(core);
        };

        send_touch(&mut core, TouchPhase::Start, 258.0, 10.0);
        send_touch(&mut core, TouchPhase::Move, 358.0, 26.0);
        send_touch(&mut core, TouchPhase::End, 358.0, 42.0);
        assert_eq!(core.measure(time_id).unwrap().frame.size.height.0, 350.0);
        assert_eq!(core.measure(spec_id).unwrap().frame.size.height.0, 150.0);

        core.component_event(
            handle_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 2,
                ..Default::default()
            }),
        );
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(core.measure(time_id).unwrap().frame.size.height.0, 250.0);
        assert_eq!(core.measure(spec_id).unwrap().frame.size.height.0, 250.0);
    }

    #[test]
    fn sub_scopes_sync_x_axis_without_syncing_y_axis() {
        use crate::ui::state::ScopeSelection;
        use nsh_core::{WheelDelta, WheelEvent};

        thread_local! {
            static CTX_SLOT: RefCell<Option<StudioCtx>> = const { RefCell::new(None) };
        }

        #[component]
        fn SubScopeSyncDemo(_props: PaneDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({}), true);
            {
                let mut buf = ctx.scope_buf.borrow_mut();
                buf.ingest_delta(&json!({
                    "seq": 5,
                    "channels": ["bus_voltage_v", "iq_a"],
                    "channelDefs": [
                        {"id": "bus_voltage_v", "label": "母线电压", "unit": "V"},
                        {"id": "iq_a", "label": "q轴电流", "unit": "A"}
                    ],
                    "rows": [
                        [0.0, 48.0, -2.0],
                        [1.0, 49.0, -1.0],
                        [2.0, 50.0, 0.0],
                        [3.0, 49.5, 1.0],
                        [4.0, 48.5, 2.0]
                    ]
                }));
            }
            ctx.scope_groups
                .borrow_mut()
                .insert("op::scope".into(), (vec![1], true));
            {
                let mut sels = ctx.scope_selections.borrow_mut();
                sels.insert(
                    "op::scope".into(),
                    ScopeSelection {
                        channels: vec!["bus_voltage_v".into()],
                        ..Default::default()
                    },
                );
                sels.insert(
                    "op::scope::sub1".into(),
                    ScopeSelection {
                        channels: vec!["iq_a".into()],
                        ..Default::default()
                    },
                );
            }
            CTX_SLOT.with_borrow_mut(|slot| *slot = Some(ctx.clone()));
            render_oscilloscope_block(&ctx, "op::scope", None)
        }

        let flush = |core: &mut Core<ApproxTextEngine>| {
            let mut events = Vec::new();
            for _ in 0..8 {
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events.drain(..) {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                let _ = core.commit();
            }
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(640.0)));
        core.mount_root(&Root::new::<SubScopeSyncDemo>(PaneDemoProps::default));
        let batch = core.commit().unwrap();
        flush(&mut core);

        let mut plots: Vec<_> = batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create { id, .. }
                    if core.listens(*id, EventKind::MouseMove)
                        && core.listens(*id, EventKind::Wheel) =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        plots.sort_by_key(|id| core.measure(*id).unwrap().page.y.0 as i32);
        assert_eq!(plots.len(), 2);

        let drag_plot =
            |core: &mut Core<ApproxTextEngine>, id, (x0, y0): (f32, f32), (x1, y1): (f32, f32)| {
                let p0 = Point::new(px(x0), px(y0));
                let p1 = Point::new(px(x1), px(y1));
                core.component_event(
                    id,
                    EventKind::PressDown,
                    &EventPayload::Press(PressEvent {
                        position: p0,
                        ..Default::default()
                    }),
                );
                core.component_event(
                    id,
                    EventKind::MouseMove,
                    &EventPayload::Mouse(MouseEvent::new(
                        p1,
                        p1,
                        Default::default(),
                        Some(MouseButton::Left),
                    )),
                );
                core.component_event(
                    id,
                    EventKind::MouseUp,
                    &EventPayload::Mouse(MouseEvent::default()),
                );
                let _ = core.commit();
                flush(core);
            };

        let read_modes = || {
            CTX_SLOT.with_borrow(|slot| {
                let ctx = slot.as_ref().unwrap();
                let sels = ctx.scope_selections.borrow();
                (
                    sels["op::scope"].time_view.mode,
                    sels["op::scope::sub1"].time_view.mode,
                )
            })
        };

        drag_plot(&mut core, plots[0], (300.0, 120.0), (360.0, 150.0));
        let (ScopeViewMode::Free(f0), ScopeViewMode::Free(f1)) = read_modes() else {
            panic!("expected both sub-scopes in Free X mode");
        };
        assert!(f0.x.is_some());
        assert_eq!(f0.x, f1.x, "sub-scopes must share X range");
        let y0_after_first = f0.y_left.expect("sub-scope 1 Y panned");
        assert!(
            y0_after_first.0 > 40.0,
            "sub-scope 1 Y stays in voltage range: {y0_after_first:?}"
        );
        assert_eq!(
            f1.y_left, None,
            "sub-scope 2 Y must not sync to sub-scope 1"
        );
        assert_eq!(f1.y_right, None);

        drag_plot(&mut core, plots[1], (300.0, 120.0), (250.0, 95.0));
        let (ScopeViewMode::Free(f0_b), ScopeViewMode::Free(f1_b)) = read_modes() else {
            panic!("expected both sub-scopes in Free X mode");
        };
        assert_ne!(f0_b.x, f0.x, "X panned by sub-scope 2");
        assert_eq!(f0_b.x, f1_b.x, "sub-scope 1 X synced with sub-scope 2");
        assert_eq!(
            f0_b.y_left,
            Some(y0_after_first),
            "sub-scope 1 Y must remain unaffected by sub-scope 2 drag"
        );
        let y1_after_second = f1_b.y_left.expect("sub-scope 2 Y panned independently");
        assert!(
            y1_after_second.1 < 20.0,
            "sub-scope 2 Y stays in current range: {y1_after_second:?}"
        );

        let center_pt = Point::new(px(320.0), px(120.0));
        core.component_event(
            plots[0],
            EventKind::Wheel,
            &EventPayload::Wheel(WheelEvent::new(
                center_pt,
                center_pt,
                WheelDelta::Points(Point::new(px(0.0), px(-40.0))),
                Default::default(),
            )),
        );
        let _ = core.commit();
        flush(&mut core);
        let (ScopeViewMode::Free(f0_c), ScopeViewMode::Free(f1_c)) = read_modes() else {
            panic!("expected both sub-scopes in Free X mode after wheel");
        };
        assert_ne!(f0_c.x, f0_b.x, "wheel zoomed X");
        assert_eq!(f0_c.x, f1_c.x, "wheel synced X across sub-scopes");
        assert_ne!(f0_c.y_left, Some(y0_after_first), "sub-scope 1 Y zoomed");
        assert_eq!(
            f1_c.y_left,
            Some(y1_after_second),
            "sub-scope 2 Y untouched by wheel on sub-scope 1"
        );

        let dbl_click_plot = |core: &mut Core<ApproxTextEngine>, id, (x, y): (f32, f32)| {
            let payload = EventPayload::Press(PressEvent {
                position: Point::new(px(x), px(y)),
                clicks: 2,
                ..Default::default()
            });
            core.component_event(id, EventKind::PressDown, &payload);
            core.component_event(
                id,
                EventKind::MouseUp,
                &EventPayload::Mouse(MouseEvent::default()),
            );
            core.component_event(id, EventKind::Press, &payload);
            let _ = core.commit();
            flush(core);
        };

        dbl_click_plot(&mut core, plots[1], (10.0, 120.0));
        let (ScopeViewMode::Free(f0_d), ScopeViewMode::Free(f1_d)) = read_modes() else {
            panic!("expected Free X mode preserved after Y gutter reset");
        };
        assert_eq!(f0_d.x, f0_c.x);
        assert_eq!(f1_d.x, f0_c.x);
        assert_eq!(f0_d.y_left, f0_c.y_left);
        assert_eq!(f1_d.y_left, None);

        dbl_click_plot(&mut core, plots[0], (320.0, 120.0));
        assert_eq!(read_modes(), (ScopeViewMode::All, ScopeViewMode::All));
    }
}
