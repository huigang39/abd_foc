use super::*;
use crate::state::{DisplayColumn, PositionView, ScopeTimeView, ScopeViewMode};
mod axes;
use axes::Axes;
mod control;
pub(crate) mod history;
mod spectrum;
mod time_domain;
use crate::canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, paint_scope_plot, scope_color};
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
    let ctx = ctx.clone();
    let id = id.to_owned();
    dynamic(move || {
        let single = ctx.position_view.get().single(&id);
        let editor = ctx.clone();
        let name = PositionView::label(axis);
        view()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .child(text("单圈").text_xs().text_color(pal::TEXT_SECONDARY))
            .child(toggle(
                &format!("position-turn-{id}"),
                format!("{name}位置单圈显示"),
                single,
                false,
                move |next| editor.set_single_turn(axis, *next),
            ))
            .into_element()
    })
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
    (0x2563EB, 0x7EA8FF),
    (0xD97706, 0xFFB547),
    (0x6E56C4, 0xB9A2FF),
    (0xDC2626, 0xFF6B70),
    (0x0D9488, 0x52D4C6),
    (0xC026D3, 0xE28EE4),
    (0xEA580C, 0xFB923C),
    (0x475569, 0xCBD5E1),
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

// Switching axes changes only layout. Keep each plot mounted so its frozen
// samples, channel styles and active cursors survive the change.
fn pane_layout(stacked: Signal<bool>) -> View {
    view().flex().size_full().min_w(px(0.)).min_h(px(0.))
        .style_with(move |s| if stacked.get() { s.flex_col() } else { s.flex_row() })
        .overflow_hidden().gap(px(2.)).bg(pal::BORDER)
}

fn pane_slot() -> View {
    view().flex().flex_col().flex_1().min_w(px(0.)).min_h(px(0.)).overflow_hidden()
}

fn layout_switch(stacked: Signal<bool>) -> AnyElement {
    choice_bar_reactive(
        move || if stacked.get() { "column" } else { "row" }.to_owned(),
        &[("column", "上下"), ("row", "左右")],
        true,
        false,
        move |mode| stacked.set(mode == "column"),
    )
}

pub(super) fn render_oscilloscope_block(
    ctx: &StudioCtx,
    panel_id: &str,
    tab: Option<&str>,
) -> AnyElement {
    let root = panel_id.to_owned();
    let (initial, vertical) = ctx.scope_groups.borrow().get(&root).cloned()
        .unwrap_or_else(|| (Vec::new(), true));
    let group = signal(initial);
    let stacked = signal(vertical);
    let groups = Rc::clone(&ctx.scope_groups);
    let panel = root.clone();
    effect(move || {
        groups.borrow_mut().insert(panel.clone(), (group.get(), stacked.get()));
    });
    let tab = tab.map(str::to_owned);
    let ctx = ctx.clone();
    dynamic(move || {
        let children = group.get();
        let mut area = pane_layout(stacked);
        for child in std::iter::once(0).chain(children.iter().copied()) {
            let key = if child == 0 { root.clone() } else { format!("{root}::sub{child}") };
            let preset = if child == 0 { tab.as_deref() } else { None };
            let mut controls = view().flex().flex_row().flex_shrink_0().items_center().gap_1();
            if child == 0 {
                let setup = ctx.clone();
                let base = root.clone();
                controls = controls.child(compact_btn("+ 子示波器", false, move || {
                    let mut panes = group.get_untracked();
                    let id = (1..).find(|i| !panes.contains(i)).unwrap();
                    let mut selections = setup.scope_selections.borrow_mut();
                    let next = selections.entry(format!("{base}::sub{id}")).or_default();
                    next.channels.clear();
                    next.hidden.clear();
                    drop(selections);
                    panes.push(id);
                    group.set(panes);
                }));
                if !children.is_empty() {
                    controls = controls.child(layout_switch(stacked));
                }
            } else {
                let close = ctx.clone();
                let id = key.clone();
                controls = controls
                    .child(text(format!("子示波器 {child}")).text_xs().text_color(pal::TEXT_SECONDARY))
                    .child(compact_icon_btn("x", "关闭子示波器", false, move || {
                        let mut panes = group.get_untracked();
                        panes.retain(|v| *v != child);
                        close.scope_selections.borrow_mut().remove(&id);
                        close.scope_spectra.borrow_mut().remove(&id);
                        group.set(panes);
                    }));
            }
            let chart = render_scope_pane(&ctx, &key, preset, controls.into_element());
            let target = ctx.pdo_drag.pane(&key);
            area = area.child(pane_slot().element_ref(&target).child(chart));
        }
        area.into_element()
    }).into_element()
}

fn render_scope_pane(ctx: &StudioCtx, panel_id: &str, tab: Option<&str>, pane_controls: AnyElement) -> AnyElement {
    let time_chart_size = signal((820.0_f64, 420.0_f64));
    let time_hover_x = signal(None::<f64>);
    let last_wheel = Rc::new(RefCell::new(Instant::now() - Duration::from_secs(1)));

    let scope_gen_sig = ctx.scope_gen;
    let meta_gen = ctx.scope_metadata;
    let scope_buf_rc = Rc::clone(&ctx.scope_buf);

    let selection = ctx.scope_selections.borrow().get(panel_id).cloned();
    let customized = selection.is_some() || tab.is_some();
    let wait_for_preset =
        std::cell::Cell::new(selection.is_none() && scope_buf_rc.borrow().preset_tabs.is_none());
    let saved = selection
        .or_else(|| scope_buf_rc.borrow().scope_defaults(tab))
        .unwrap_or_default();
    let start = saved
        .from
        .filter(|v| v.0 == scope_buf_rc.borrow().epoch)
        .map(|v| v.1);
    let init_vis = if customized || !saved.channels.is_empty() {
        saved.channels
    } else {
        let b = scope_buf_rc.borrow();
        if !b.default_visible.is_empty() {
            b.default_visible.clone()
        } else {
            ctx.scope_frame.get_untracked()["channelChips"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["active"].as_bool() == Some(true))
                .filter_map(|c| c["id"].as_str().map(str::to_owned))
                .collect()
        }
    };
    let visible_channels = signal(init_vis);
    let hidden_channels = signal(saved.hidden);
    let channel_styles = signal(std::collections::BTreeMap::<String, ScopeChannelStyle>::new());
    let style_pop_ch = signal(None::<String>);
    let add_ch_pop_open = signal(false);
    let add_ch_query = signal(String::new());
    let user_customized = signal(customized);
    let win_s_sig = signal(saved.window.unwrap_or(2.0_f64));
    // The dock remounts plots when its layout changes. Keep the inspected
    // interval in the same recording, never across a clear or reconnect.
    let restored_time = {
        let b = scope_buf_rc.borrow();
        if saved.time_view.generation == (b.epoch, b.clear_seq) {
            saved.time_view
        } else {
            ScopeTimeView::default()
        }
    };
    let view_mode_sig = signal(restored_time.mode);
    let scale_mode_sig = signal(saved.scale_mode.unwrap_or_else(|| "dual".to_owned()));
    let (mode, channel, edge, level) = trigger_values(&saved.trigger);
    let trig_mode_sig = signal(mode);
    let trig_ch_sig = signal(channel);
    let trig_edge_sig = signal(edge);
    let trig_lvl_sig = signal(level);
    let spectrum_view = ctx.scope_spectra.borrow_mut().panel(panel_id);
    let restored = spectrum_view.get();
    let show_fft_sig = signal(restored.enabled);
    let fft_points = signal(restored.points);
    let fft_band = signal(restored.band);
    effect(move || {
        spectrum_view.set(crate::state::SpectrumView {
            enabled: show_fft_sig.get(),
            points: fft_points.get(),
            band: fft_band.get(),
        });
    });
    let paused_sig = signal(restored_time.frozen_t.is_some());
    let frozen_t_sig = signal(restored_time.frozen_t);
    let local_min_t_sig = signal(start);
    let show_cursors_sig = signal(false);
    let cursor_a_sig = signal(None::<f64>);
    let cursor_b_sig = signal(None::<f64>);
    let next_cursor_b = signal(false);

    let pause_source = Rc::clone(&scope_buf_rc);
    let frozen_samples = computed(move || {
        paused_sig
            .get()
            .then(|| Rc::new(pause_source.borrow().clone()))
    });

    {
        let view_ctx = ctx.clone();
        let panel = panel_id.to_owned();
        effect(move || {
            let added = visible_channels.get();
            let hid = hidden_channels.get();
            let mode = view_mode_sig.get();
            let frozen_t = frozen_t_sig.get();
            if user_customized.get() || mode != ScopeViewMode::Follow || paused_sig.get()
                || win_s_sig.get() != 2.0 || scale_mode_sig.get() != "dual"
                || trig_mode_sig.get() != "auto" || !trig_ch_sig.get().is_empty()
                || trig_edge_sig.get() != "rising" || trig_lvl_sig.get() != 0.
                || local_min_t_sig.get().is_some()
                || view_ctx.scope_selections.borrow().contains_key(&panel)
            {
                let mut views = view_ctx.scope_selections.borrow_mut();
                let selection = views.entry(panel.clone()).or_default();
                let b = view_ctx.scope_buf.borrow();
                selection.time_view = ScopeTimeView {
                    generation: (b.epoch, b.clear_seq),
                    mode,
                    frozen_t,
                };
                selection.channels = added.clone();
                selection.hidden = hid.clone();
                selection.window = Some(win_s_sig.get());
                selection.scale_mode = Some(scale_mode_sig.get());
                selection.trigger = json!({"mode":trig_mode_sig.get(), "channel":trig_ch_sig.get(), "edge":trig_edge_sig.get(), "level":trig_lvl_sig.get()});
                selection.from = local_min_t_sig
                    .get()
                    .map(|t| (b.epoch, t));
            }
            if view_ctx.active_scope().as_deref() != Some(panel.as_str()) {
                return;
            }
            let plotted: Vec<String> = added.into_iter().filter(|c| !hid.contains(c)).collect();
            if view_ctx.active_scope_channels.get_untracked() != plotted {
                view_ctx.active_scope_channels.set(plotted);
            }
        });
    }
    {
        let buf_seed = Rc::clone(&scope_buf_rc);
        let tab = tab.map(str::to_owned);
        let initial = buf_seed.borrow();
        let last_reset = std::cell::Cell::new((initial.epoch, initial.clear_seq));
        drop(initial);
        effect(move || {
            let _ = meta_gen.get();
            let b = buf_seed.borrow();
            let generation = (b.epoch, b.clear_seq);
            if last_reset.replace(generation) != generation {
                local_min_t_sig.set(None);
                frozen_t_sig.set(None);
                paused_sig.set(false);
                view_mode_sig.set(ScopeViewMode::Follow);
                show_cursors_sig.set(false);
                cursor_a_sig.set(None);
                cursor_b_sig.set(None);
            }
            if b.preset_tabs.is_some()
                && wait_for_preset.replace(false)
                && (!user_customized.get_untracked() || tab.is_some())
                && let Some(selection) = b.scope_defaults(tab.as_deref())
            {
                if !selection.channels.is_empty() {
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
            if !user_customized.get_untracked()
                && visible_channels.get_untracked().is_empty()
                && !b.default_visible.is_empty()
            {
                visible_channels.set(b.default_visible.clone());
            }
            if trig_mode_sig.get() == "auto" {
                if !trig_ch_sig.get_untracked().is_empty() {
                    trig_ch_sig.set(String::new());
                }
            } else if !b.channels.is_empty() && !b.channels.contains(&trig_ch_sig.get_untracked()) {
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
        let _ = meta_gen.get();
        let b = buf_meta.borrow();
        if !b.channel_defs.is_empty() {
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
    let buf_time = Rc::clone(&scope_buf_rc);
    let time_plot_memo = computed(move || {
        if !paused_sig.get() {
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
        let paused = paused_sig.get();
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
                show_overview: crate::canvas_plot::show_overview(w, h),
            },
        );
        plot.axes["paused"] = paused.into();
        if paused && !vis.is_empty() {
            plot.axes["emptyHint"] = "已冻结，点击播放继续".into();
        }
        (Rc::new(plot), summary, window)
    });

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
    let fft_plot = computed(move || {
        if !show_fft_sig.get() {
            return None;
        }
        if !paused_sig.get() {
            let _ = scope_gen_sig.get();
        }
        let vis = plotted_channels_memo.get();
        let styles_map = channel_styles.get();
        let is_dark_mode = dark();
        let scale_m = scale_mode_sig.get();
        let window = time_plot_memo.get().2;
        let snapshot = frozen_samples.get();
        let b = buf_fft.borrow();
        let fft_doc = build_fft_plot(
            snapshot.as_deref().unwrap_or(&b),
            &vis,
            &styles_map,
            is_dark_mode,
            &scale_m,
            window,
            fft_points.get(),
            position_view.get(),
        );
        Some(Rc::new(fft_doc))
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
        frozen_samples,
        time_plot_memo,
        resume_after_measurement: signal(false),
    };
    toolbar.bind_controls(ctx, panel_id);
    let toolbar = toolbar.render(ctx, pane_controls);
    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::app_bg())
        .child(toolbar)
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
                                if !is_dbl {
                                    if let Some((prev_t, ox, oy)) = *lpt.borrow()
                                        && now.duration_since(prev_t) <= Duration::from_millis(380)
                                        && (px_x - ox).hypot(px_y - oy) <= 10.0
                                    {
                                        is_dbl = true;
                                    }
                                }
                                if is_dbl {
                                    *lpt.borrow_mut() = None;
                                    let next_mode = match view_mode_sig.get_untracked() {
                                        ScopeViewMode::Follow | ScopeViewMode::Manual { .. } => {
                                            ScopeViewMode::All
                                        }
                                        ScopeViewMode::All => ScopeViewMode::Follow,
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
                            paused_sig.get_untracked(),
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
        .into_element()
}

// Mouse moves also arrive when a dock splitter or a channel is dragged
// across the plot. Only a primary press inside this plot can start a pan.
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
        // Short pans may still generate a click on release.
        .on_press(move |e: &PressEvent| {
            if !dragged.get_untracked() {
                click(e);
            }
        })
        // PressUp also fires when motion cancels a click, before button release.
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
    let span = if scaled.is_finite() { scaled.max(MIN_TIME_SPAN_S) } else { previous };
    // Wheel zoom leaves live overview at the latest sample. Paused and
    // manually panned plots keep the time under the pointer fixed.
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
        assert!(mode == ScopeViewMode::Manual { x_min: 15., x_max: 115. });
        let (panned, _) = wheel_view(mode, false, (15., 115.), 0.3, 2.);
        assert_eq!(panned, ScopeViewMode::Manual { x_min: 30., x_max: 80. });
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

    #[component]
    fn PaneDemo(_props: PaneDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let stacked = signal(true);
        pane_layout(stacked)
            .child(pane_slot().on_press(move || stacked.set(false)))
            .child(pane_slot().on_press(move || stacked.set(true)))
    }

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
            pane_layout(signal(true)).child(plot(0)).child(plot(1))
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
        // The divider owns the press, but the pointer passes over a resizing plot.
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
    fn scopes_switch_between_rows_and_columns_without_remounting() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.), px(600.)));
        let root = Root::new::<PaneDemo>(PaneDemoProps::default);
        core.mount_root(&root);
        let initial = core.commit().unwrap();
        let mut panes = initial.items.iter().filter_map(|item| match item {
            MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
            _ => None,
        }).collect::<Vec<_>>();
        panes.sort_by_key(|id| core.measure(*id).unwrap().page.y.0 as i32);
        assert_eq!(panes.len(), 2);
        for axis in [0, 1, 0] {
            let a = core.measure(panes[0]).unwrap();
            let b = core.measure(panes[1]).unwrap();
            assert_eq!(a.frame.size, b.frame.size);
            if axis == 0 {
                assert_eq!(a.frame.size, Size::new(px(800.), px(299.)));
                assert_eq!(b.page.y - a.page.y, px(301.));
            } else {
                assert_eq!(a.frame.size, Size::new(px(399.), px(600.)));
                assert_eq!(b.page.x - a.page.x, px(401.));
            }
            assert!(core.component_event(panes[axis], EventKind::Press,
                &EventPayload::Press(PressEvent::default())));
            core.commit();
        }
    }
}
