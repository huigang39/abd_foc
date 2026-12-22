use super::*;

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

#[allow(clippy::too_many_arguments)]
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
    value_slider_box_with_commit_mode(
        val_sig,
        interacting_sig,
        base_span_sig,
        min_bound,
        max_bound,
        default_max,
        height_px,
        disabled,
        unit_sig,
        false,
        on_change,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_box_with_commit_mode(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
    unit_sig: Memo<String>,
    commit_on_release: bool,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    slider_impl(
        val_sig,
        interacting_sig,
        base_span_sig,
        min_bound,
        max_bound,
        default_max,
        height_px,
        disabled,
        unit_sig,
        false,
        commit_on_release,
        on_change,
    )
}

pub fn tuning_slider(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    min: f64,
    max: f64,
    visual_max: f64,
    disabled: bool,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    slider_impl(
        val_sig,
        interacting_sig,
        computed(move || visual_max - min),
        Some(min),
        Some(max),
        Some(visual_max),
        32.0,
        disabled,
        computed(String::new),
        true,
        false,
        on_change,
    )
}

fn gain_text(value: f64) -> String {
    (value as f32).to_string()
}

fn parse_gain(raw: &str, min: Option<f64>, max: Option<f64>) -> Option<f64> {
    let value = raw.trim().parse::<f64>().ok()?;
    let device_value = value as f32;
    (device_value.is_finite()
        && (value == 0.0 || device_value != 0.0)
        && min.is_none_or(|lo| value >= lo)
        && max.is_none_or(|hi| value <= hi))
    .then_some(value)
}

#[allow(clippy::too_many_arguments)]
fn slider_impl(
    val_sig: Signal<f64>,
    interacting_sig: Signal<bool>,
    base_span_sig: Memo<f64>,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
    unit_sig: Memo<String>,
    raw_gain: bool,
    commit_on_release: bool,
    on_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let editing = signal(false);
    let dragging = signal(false);
    let locked_span = signal(None::<f64>);
    let hovered = signal(false);
    let box_w = signal(60.0_f32);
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
        if !raw_gain && v.abs() < 1e-12 { 0.0 } else { v }
    };
    let parse_edit = move |s: &str| {
        if raw_gain {
            parse_gain(s, min_bound, max_bound)
        } else {
            parse_si_input(s, edit_scale.get_untracked(), &unit_sig.get_untracked())
                .filter(|v| v.is_finite())
                .map(clamp_slider_val)
        }
    };

    let cb_drag = on_change.clone();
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
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .w_full()
        .h(px(h_px))
        .flex_shrink_0()
        .when(disabled, |s| {
            s.opacity(0.46).pointer_events(PointerEvents::None)
        });
    outer
        .child(dynamic(move || {
            if !disabled && editing.get() {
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
                    .bg(pal::field_bg())
                    .border_1()
                    .border_color(pal::primary_border())
                    .overflow_hidden()
                    .child(
                        crate::ui::widgets::editable_input(draft, input_ref)
                            .test_id("value-slider-input")
                            .app_class("tabular-nums")
                            .flex_1()
                            .min_w(px(36.0))
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .bg(AdaptiveColor::TRANSPARENT)
                            .placeholder("输入数值...")
                            .on_key_press(move |key: &str| {
                                if key == "Escape" {
                                    editing.set(false);
                                    interacting_sig.set(false);
                                }
                            })
                            .on_submit(move |s: &str| {
                                if let Some(parsed) = parse_edit(s) {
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
                                if let Some(parsed) = parse_edit(&draft.get_untracked()) {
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
            let changed = cb_drag.clone();
            let cb_rel = cb_drag.clone();
            let cb_term = cb_drag.clone();
            let in_ref_focus = input_ref;

            view()
                .size_full()
                .test_id("value-slider-drag")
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
                    let decimals = if raw_gain {
                        6.0
                    } else if st.visual_span >= 500.0 {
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
                        val_sig.set(next);
                        if !commit_on_release {
                            changed(next);
                        }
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
                        let use_si =
                            (cur_v.abs() >= 1000.0 && !cur_u.starts_with('K') && cur_u != "s")
                                || (cur_v != 0.0 && cur_v.abs() <= 0.001);
                        if raw_gain {
                            draft.set(gain_text(cur_v));
                        } else if use_si {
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
                        let r = in_ref_focus;
                        spawn(async move {
                            next_frame().await;
                            r.focus();
                        });
                    } else {
                        interacting_sig.set(false);
                        if commit_on_release && st.active && st.moved {
                            cb_rel(val_sig.get_untracked());
                        }
                    }
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    let st = *ds_term.borrow();
                    ds_term.borrow_mut().active = false;
                    dragging.set(false);
                    locked_span.set(None);
                    interacting_sig.set(false);
                    if commit_on_release && st.active && st.moved {
                        cb_term(val_sig.get_untracked());
                    }
                })
                .child(
                    canvas(move || {
                        let sp = active_span.get();
                        let vis_bounds =
                            fixed_bounds.or_else(|| min_bound.map(|lo| (lo, lo + sp.max(1e-6))));
                        let value = clamp_slider_val(val_sig.get());
                        paint_value_slider_canvas(
                            box_w.get(),
                            h_px,
                            value,
                            sp,
                            vis_bounds,
                            &unit_sig.get(),
                            dragging.get(),
                            hovered.get(),
                            dark(),
                            raw_gain.then(|| gain_text(value)),
                        )
                    })
                    .size_full()
                    .on_layout(
                        move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                            let w = b.size.width.0.max(60.0);
                            if (w - box_w.get_untracked()).abs() >= 1.0 {
                                box_w.set(w);
                            }
                        },
                    ),
                )
                .into_element()
        }))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_round_trip_as_raw_float32_without_si_scaling() {
        for (value, text) in [
            (0.000001_f32, "0.000001"),
            (0.000125, "0.000125"),
            (0.025, "0.025"),
            (1000.0, "1000"),
        ] {
            assert_eq!(gain_text(f64::from(value)), text);
            assert_eq!(
                parse_gain(text, Some(0.0), Some(1000.0)).unwrap() as f32,
                value
            );
        }
    }

    #[test]
    fn gain_input_rejects_out_of_range_and_unrepresentable_values() {
        for input in ["", "-1", "1000.1", "NaN", "inf", "1e-80", "1m", "2k"] {
            assert_eq!(parse_gain(input, Some(0.0), Some(1000.0)), None);
        }
        assert_eq!(
            parse_gain(" 1.25e-4 ", Some(0.0), Some(1.0)),
            Some(0.000125)
        );
    }
}
