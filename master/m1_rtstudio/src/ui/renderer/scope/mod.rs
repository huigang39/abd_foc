use super::*;
use crate::ui::state::{DisplayColumn, PositionView, ScopeTimeView, ScopeViewMode};
mod axes;
use axes::Axes;
mod control;
pub(crate) mod history;
mod spectrum;
mod time_domain;
use crate::ui::canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, paint_scope_plot, scope_color};
use spectrum::build_fft_plot;
use time_domain::{LocalScopeViewParams, build_time_plot};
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
}

#[derive(Clone, Debug, PartialEq)]
struct ScopeChannelStyle {
    color_pair: Option<(u32, u32)>,
    pattern: String,
    width: f32,
    show_points: bool,
    point_size: f32,
    y_axis: String,
}

impl Default for ScopeChannelStyle {
    fn default() -> Self {
        Self {
            color_pair: None,
            pattern: "solid".to_owned(),
            width: 1.85,
            show_points: false,
            point_size: 4.0,
            y_axis: "auto".to_owned(),
        }
    }
}

const SCOPE_SWATCH_PAIRS: [(u32, u32); 9] = [
    (0x629E12, 0xC8F26D),
    (0x3466CC, 0x7EA8FF),
    (0xBA6E0C, 0xFFB547),
    (0x6E56C4, 0xB9A2FF),
    (0xCE444A, 0xFF6B70),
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
) -> ScopeCurve {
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
        unit: def["unit"].as_str().unwrap_or("").to_owned(),
        rgb,
        right_axis,
        pattern: match style.map(|s| s.pattern.as_str()) {
            Some("dashed") => CurvePattern::Dashed,
            Some("dotted") => CurvePattern::Dotted,
            None if def["dashed"] == true => CurvePattern::Dashed,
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

#[derive(Clone, Copy)]
struct ScopeSync {
    is_history: bool,
    win_s_sig: Signal<f64>,
    view_mode_sig: Signal<ScopeViewMode>,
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
                .rows
                .front()
                .zip(b.rows.back())
                .map(|(a, z)| (z[0] - a[0]).max(MIN_TIME_SPAN_S))
                .unwrap_or(2.0);
            let time = if saved.time_view.generation == (b.epoch, b.clear_seq) {
                saved.time_view
            } else if is_history {
                ScopeTimeView {
                    generation: (b.epoch, b.clear_seq),
                    mode: ScopeViewMode::All,
                    frozen_t: None,
                }
            } else {
                ScopeTimeView::default()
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
        let sync = Self {
            is_history,
            win_s_sig: signal(saved.window.unwrap_or(default_win)),
            view_mode_sig: signal(restored_time.mode),
            scale_mode_sig: signal(saved.scale_mode.unwrap_or_else(|| "dual".to_owned())),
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
                    sync.view_mode_sig.set(ScopeViewMode::Follow);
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
                    let mut all_ids = Vec::with_capacity(children.len() + 1);
                    all_ids.push(0);
                    all_ids.extend(children.iter().copied());
                    let rows = scope_pane_rows(&all_ids, is_stacked);
                    let row_count = rows.len();
                    if row_weights.get_untracked().len() != row_count {
                        row_weights.set(vec![1.0_f32; row_count]);
                    }
                    if row_heights.get_untracked().len() != row_count {
                        row_heights.set(vec![SCROLL_ROW_DEFAULT_PX; row_count]);
                    }
                    let scrollable = row_count > 3;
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
                        } else {
                            row.flex_1()
                                .flex_grow(move || {
                                    row_weights.get().get(row_idx).copied().unwrap_or(1.0)
                                })
                                .min_h(px(0.))
                                .overflow_hidden()
                        };
                        let multi_col = row_ids.len() == 2;
                        for (col_idx, child) in row_ids.into_iter().enumerate() {
                            if col_idx > 0 {
                                row = row.child(vertical_resize_handle(container_w, col_ratio));
                            }
                            let is_sub = child != 0;
                            let key = if is_sub {
                                format!("{root}::sub{child}")
                            } else {
                                root.clone()
                            };
                            let preset = if is_sub { None } else { tab.as_deref() };
                            let pane_controls = if !is_sub {
                                let setup = ctx.clone();
                                let base = root.clone();
                                let max_sub_scopes = 6usize;
                                let at_limit = children.len() >= max_sub_scopes;
                                let mut controls = view()
                                    .flex()
                                    .flex_row()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .child(compact_btn("+ 子示波器", at_limit, move || {
                                        let mut panes = group.get_untracked();
                                        if panes.len() >= max_sub_scopes {
                                            return;
                                        }
                                        let id = (1..).find(|i| !panes.contains(i)).unwrap();
                                        let mut selections = setup.scope_selections.borrow_mut();
                                        let next = selections
                                            .entry(format!("{base}::sub{id}"))
                                            .or_default();
                                        next.channels.clear();
                                        next.hidden.clear();
                                        drop(selections);
                                        panes.push(id);
                                        group.set(panes);
                                    }));
                                if children.len() >= 2 {
                                    controls = controls.child(layout_switch(stacked));
                                }
                                controls.into_element()
                            } else {
                                let close = ctx.clone();
                                let id = key.clone();
                                button()
                                    .accessibility_label(format!("关闭子示波器 {child}"))
                                    .app_class(
                                        "transition duration-150 ease-out active:scale-[0.95]",
                                    )
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(22.0))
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
                                                text(format!("关闭子示波器 {child}"))
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(pal::TEXT_PRIMARY),
                                            ),
                                    )
                                    .on_press(move || {
                                        let mut panes = group.get_untracked();
                                        panes.retain(|v| *v != child);
                                        close.scope_selections.borrow_mut().remove(&id);
                                        close.scope_spectra.borrow_mut().remove(&id);
                                        group.set(panes);
                                        if !is_history {
                                            close.save_scope_state();
                                        }
                                    })
                                    .child(icon_svg("x", 12.0).text_color(pal::TEXT_SECONDARY))
                                    .into_element()
                            };
                            let chart = render_scope_pane(
                                &ctx,
                                &key,
                                preset,
                                &pane_source,
                                pane_history.clone(),
                                sync,
                                is_sub,
                                pane_controls,
                            );
                            let target = ctx.pdo_drag.pane(&key);
                            let mut slot = pane_slot(row_min_h).element_ref(&target).child(chart);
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
    pane_controls: AnyElement,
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
    let channel_styles = signal(std::collections::BTreeMap::<String, ScopeChannelStyle>::new());
    let style_pop_ch = signal(None::<String>);
    let add_ch_pop_open = signal(false);
    let add_ch_query = signal(String::new());
    let user_customized = signal(customized || is_sub);
    let ScopeSync {
        is_history: _,
        win_s_sig,
        view_mode_sig,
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
    let spectrum_view = ctx.scope_spectra.borrow_mut().panel(panel_id);
    let fft_band = signal(spectrum_view.get().band);
    effect(move || {
        spectrum_view.set(crate::ui::state::SpectrumView {
            enabled: show_fft_sig.get(),
            points: fft_points.get(),
            band: fft_band.get(),
        });
    });

    {
        let view_ctx = ctx.clone();
        let panel = panel_id.to_owned();
        let buf_sel = Rc::clone(&scope_buf_rc);
        effect(move || {
            let added = visible_channels.get();
            let hid = hidden_channels.get();
            let mode = view_mode_sig.get();
            let frozen_t = frozen_t_sig.get();
            let mut persist_changed = false;
            if user_customized.get()
                || mode != ScopeViewMode::Follow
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
                persist_changed = selection.channels != added
                    || selection.hidden != hid
                    || selection.window != next_win
                    || selection.scale_mode != next_scale
                    || selection.trigger != next_trigger;
                selection.time_view = ScopeTimeView {
                    generation: (b.epoch, b.clear_seq),
                    mode,
                    frozen_t,
                };
                selection.channels = added.clone();
                selection.hidden = hid.clone();
                selection.window = next_win;
                selection.scale_mode = next_scale;
                selection.trigger = next_trigger;
                selection.from = local_min_t_sig.get().map(|t| (b.epoch, t));
            }
            if persist_changed && !is_history {
                view_ctx.save_scope_state();
                view_ctx
                    .scope_channels_rev
                    .update(|n| *n = n.wrapping_add(1));
            }
            if is_history || view_ctx.active_scope().as_deref() != Some(panel.as_str()) {
                return;
            }
            let plotted: Vec<String> = added.into_iter().filter(|c| !hid.contains(c)).collect();
            if view_ctx.active_scope_channels.get_untracked() != plotted {
                view_ctx.active_scope_channels.set(plotted);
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
    let fast_conn = ctx.link_fast;
    let scope_connected = computed(move || fast_conn.get()["connected"] == true);
    let buf_time = Rc::clone(&scope_buf_rc);
    let time_plot_memo = computed(move || {
        if !is_history && !paused_sig.get() {
            let _ = scope_gen_sig.get();
        }
        let vis = plotted_channels_memo.get();
        let styles_map = channel_styles.get();
        let is_dark_mode = dark();
        let win_s = win_s_sig.get();
        let vm = view_mode_sig.get();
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
        let snapshot = frozen_samples.get();
        let b = buf_time.borrow();
        let (mut plot, summary, window) = build_time_plot(
            snapshot.as_deref().unwrap_or(&b),
            &LocalScopeViewParams {
                visible: &vis,
                styles: &styles_map,
                is_dark: is_dark_mode,
                show_value_labels: show_value_labels.get(),
                position_view: position_view.get(),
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
                show_overview: crate::ui::canvas_plot::show_overview(w, h),
            },
        );
        let has_points = plot.curves.iter().any(|c| !c.points.is_empty());
        if !is_history {
            plot.axes["paused"] = paused.into();
            if !has_points {
                let hint = if paused && !vis.is_empty() {
                    "已冻结"
                } else if vis.is_empty() {
                    "请先在上方或 PDO 面板添加要观察的通道"
                } else if !scope_connected.get() {
                    "未连接设备, 连接后将实时显示波形"
                } else {
                    "等待波形采样数据..."
                };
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
        (Rc::new(plot), summary, window)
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
                    .rows
                    .back()
                    .map_or(f64::NEG_INFINITY, |r| r[0]),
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
                view_mode_sig.set(ScopeViewMode::Follow);
                paused_sig.set(true);
            }
        });
    }
    let paints = Rc::clone(&ctx.scope_paints);
    let hover_samples = Rc::clone(&scope_buf_rc);
    let time_drawing = computed(move || {
        paints.set(paints.get().wrapping_add(1));
        let (plot_doc, _, _) = time_plot_memo.get();
        let (w, h) = time_chart_size.get();
        let frozen = frozen_samples.get();
        let live = hover_samples.borrow();
        let buf = frozen.as_deref().unwrap_or(&live);
        let view = position_view.get();
        let read = |curve: &ScopeCurve, t| time_domain::hover_value(buf, curve, t, &view);
        let (painter, _) =
            paint_scope_plot(&plot_doc, w, h, dark(), time_hover_x.get(), Some(&read));
        painter.finish()
    });
    let cursor_summary_memo = computed(move || {
        if show_cursors_sig.get() {
            time_plot_memo.get().1
        } else {
            None
        }
    });

    let buf_fft = Rc::clone(&scope_buf_rc);
    let fft_cache = RefCell::new(None::<(Instant, u64, Rc<ScopePlot>)>);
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
        let snapshot = frozen_samples.get();
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            vis.hash(&mut h);
            is_dark_mode.hash(&mut h);
            scale_m.hash(&mut h);
            pts.hash(&mut h);
            pos_view.hash(&mut h);
            paused.hash(&mut h);
            h.finish()
        };
        if !is_history
            && !paused
            && let Some((at, prev_key, ref prev_doc)) = *fft_cache.borrow()
            && prev_key == key
            && at.elapsed() < Duration::from_millis(100)
        {
            return Some(Rc::clone(prev_doc));
        }
        let b = buf_fft.borrow();
        let fft_doc = Rc::new(build_fft_plot(
            snapshot.as_deref().unwrap_or(&b),
            &vis,
            &styles_map,
            is_dark_mode,
            &scale_m,
            window,
            pts,
            pos_view,
        ));
        *fft_cache.borrow_mut() = Some((Instant::now(), key, Rc::clone(&fft_doc)));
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
    };

    let toolbar = ScopeToolbar {
        is_history,
        controls,
        win_s_sig,
        view_mode_sig,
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
        resume_after_measurement,
    };
    toolbar.bind_controls(ctx, panel_id, &scope_buf_rc);
    let (main_toolbar, sub_overlay) = if is_sub {
        (
            None,
            Some(
                view()
                    .absolute()
                    .top(px(6.0))
                    .right(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(picker::channel_picker_compact(controls))
                    .child(pane_controls)
                    .into_element(),
            ),
        )
    } else {
        (
            Some(toolbar.render(ctx, &scope_buf_rc, history, pane_controls)),
            None,
        )
    };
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
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .p_1()
                .gap_1()
                .child(
                    pannable_plot(
                        time_hover_x,
                        1.5,
                        move |dx| {
                            let (plot, _, _) = time_plot_memo.get_untracked();
                            let (_, width, x_min, x_max) =
                                plot.x_bounds(time_chart_size.get_untracked(), None);
                            if width > 10.0 {
                                let dt = -dx * (x_max - x_min) / width;
                                view_mode_sig.set(ScopeViewMode::Manual {
                                    x_min: x_min + dt,
                                    x_max: x_max + dt,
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
                                    let next_mode = if is_history {
                                        ScopeViewMode::All
                                    } else {
                                        match view_mode_sig.get_untracked() {
                                            ScopeViewMode::Follow
                                            | ScopeViewMode::Manual { .. } => ScopeViewMode::All,
                                            ScopeViewMode::All => ScopeViewMode::Follow,
                                        }
                                    };
                                    view_mode_sig.set(next_mode);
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
                        let size = time_chart_size.get_untracked();
                        let (left, plot_width, min, max) = plot.x_bounds(size, None);
                        let fraction =
                            ((f64::from(e.position.x.0) - left) / plot_width).clamp(0., 1.);
                        let (next, span) = wheel_view(
                            view_mode_sig.get_untracked(),
                            paused_sig.get_untracked() || is_history,
                            (min, max),
                            fraction,
                            factor,
                        );
                        win_s_sig.set(span);
                        view_mode_sig.set(next);
                    })
                    .child(
                        canvas(move || Painter::from(time_drawing.get()))
                            .w_full()
                            .h_full(),
                    ),
                )
                .child(dynamic(move || {
                    if show_fft_sig.get() {
                        spectrum::panel(fft_plot, fft_band)
                    } else {
                        view().into_element()
                    }
                }))
        })
        .when_some(sub_overlay, |v, ov| v.child(ov))
        .into_element()
}

fn pannable_plot(
    hover: Signal<Option<f64>>,
    threshold: f64,
    pan: impl Fn(f64) + 'static,
    click: impl Fn(&PressEvent) + 'static,
) -> View {
    let dragged = signal(false);
    let last_x = signal(None::<f64>);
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
            last_x.set(Some(f64::from(e.position.x.0)));
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let x = f64::from(e.position.x.0);
            if e.pressed_button == Some(MouseButton::Left) {
                let Some(previous) = last_x.get_untracked() else {
                    return;
                };
                let dx = x - previous;
                if dx != 0. && dx.abs() >= threshold {
                    dragged.set(true);
                    last_x.set(Some(x));
                    pan(dx);
                }
            } else if last_x.get_untracked().is_some() {
                last_x.set(None);
            }
            if hover.get_untracked() != Some(x) {
                hover.set(Some(x));
            }
        })
        .on_press(move |e: &PressEvent| {
            if !dragged.get_untracked() {
                click(e);
            }
        })
        .on_mouse_up(move |_: &MouseEvent| last_x.set(None))
        .on_mouse_leave(move |_: &MouseEvent| {
            last_x.set(None);
            hover.set(None);
        })
}

const MIN_TIME_SPAN_S: f64 = 0.005;

fn wheel_view(
    mode: ScopeViewMode,
    paused: bool,
    (min, max): (f64, f64),
    fraction: f64,
    factor: f64,
) -> (ScopeViewMode, f64) {
    let previous = (max - min).max(MIN_TIME_SPAN_S);
    let scaled = previous / factor;
    let span = if scaled.is_finite() {
        scaled.max(MIN_TIME_SPAN_S)
    } else {
        previous
    };
    if !paused && matches!(mode, ScopeViewMode::All | ScopeViewMode::Follow) {
        return (ScopeViewMode::Follow, span);
    }
    let start = min + fraction * (previous - span);
    (
        ScopeViewMode::Manual {
            x_min: start,
            x_max: start + span,
        },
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
        assert!(
            mode == ScopeViewMode::Manual {
                x_min: 15.,
                x_max: 115.
            }
        );
        let (panned, _) = wheel_view(mode, false, (15., 115.), 0.3, 2.);
        assert_eq!(
            panned,
            ScopeViewMode::Manual {
                x_min: 30.,
                x_max: 80.
            }
        );
        let (mode, w) = wheel_view(ScopeViewMode::Follow, true, (10., 70.), 0.5, 0.5);
        assert_eq!(w, 120.);
        assert!(
            mode == ScopeViewMode::Manual {
                x_min: -20.,
                x_max: 100.
            }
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
}
