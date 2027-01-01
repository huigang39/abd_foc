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

fn parse_gain_checked(
    raw: &str,
    min: Option<f64>,
    max: Option<f64>,
) -> Result<f64, (&'static str, String)> {
    let Some(value) = eval_math_expr(raw) else {
        return Err(explain_raw_number_error(raw));
    };
    let device_value = value as f32;
    if !device_value.is_finite() || (value != 0.0 && device_value == 0.0) {
        return Err(("输入值超出范围", "数值超出单精度浮点数可表示范围".into()));
    }
    if min.is_some_and(|lo| value < lo) || max.is_some_and(|hi| value > hi) {
        return Err((
            "输入值超出范围",
            format!("有效范围为 {}", format_range_bounds(min, false, max)),
        ));
    }
    Ok(value)
}

#[cfg(test)]
fn parse_gain(raw: &str, min: Option<f64>, max: Option<f64>) -> Option<f64> {
    parse_gain_checked(raw, min, max).ok()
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
    let toast_ctx = use_context::<crate::ui::state::StudioCtx>();
    let editing = signal(false);
    let dragging = signal(false);
    let locked_span = signal(None::<f64>);
    let hovered = signal(false);
    let box_w = signal(60.0_f32);
    let edit_scale = signal(1.0_f64);
    let edit_unit_disp = signal(String::new());
    let custom_unit = signal(None::<(String, f64)>);
    let prev_base_unit = Rc::new(RefCell::new(unit_sig.get_untracked()));
    {
        let prev_base_unit = Rc::clone(&prev_base_unit);
        effect(move || {
            let next_u = unit_sig.get();
            let mut prev = prev_base_unit.borrow_mut();
            if *prev != next_u {
                *prev = next_u;
                custom_unit.set(None);
            }
        });
    }
    let active_unit_scale = computed(move || {
        if let Some((u, sc)) = custom_unit.get() {
            (u, sc)
        } else {
            (normalize_unit_label(&unit_sig.get()), 1.0)
        }
    });
    let draft = signal(String::new());
    let initial_draft = Rc::new(RefCell::new(String::new()));
    let drag_state = Rc::new(RefCell::new(ValueSliderDragState::default()));
    let outer_ref = element_ref();
    let input_ref = element_ref();
    let h_px = height_px.max(26.0);
    cleanup(move || {
        interacting_sig.try_set(false);
    });
    let bipolar_cap = default_max
        .zip(min_bound)
        .zip(max_bound)
        .and_then(|((dm, lo), hi)| {
            (lo < 0.0 && hi > 0.0 && hi > lo).then(|| (dm.max(1e-6), hi.max(-lo)))
        });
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
    let parse_edit =
        move |s: &str| -> Result<(f64, Option<(String, f64)>), (&'static str, String)> {
            if raw_gain {
                parse_gain_checked(s, min_bound, max_bound).map(|v| (v, None))
            } else {
                let cur_u = unit_sig.get_untracked();
                parse_unit_expr(s, edit_scale.get_untracked(), &cur_u)
                    .filter(|p| p.canonical_value.is_finite())
                    .map(|p| (clamp_slider_val(p.canonical_value), p.explicit_unit))
                    .ok_or_else(|| explain_unit_input_error(s, &cur_u))
            }
        };

    let cb_drag = on_change.clone();
    let cb_commit = on_change;
    let commit_edit = {
        let initial_draft = Rc::clone(&initial_draft);
        move |raw: &str| {
            if !editing.get_untracked() {
                return;
            }
            editing.set(false);
            interacting_sig.set(false);
            if raw.trim() == initial_draft.borrow().trim() {
                return;
            }
            match parse_edit(raw) {
                Ok((parsed, explicit_unit)) => {
                    if let Some(ref ctx) = toast_ctx {
                        ctx.clear_input_warning();
                    }
                    if let Some(unit_override) = explicit_unit {
                        custom_unit.set(Some(unit_override));
                    }
                    val_sig.set(parsed);
                    cb_commit(parsed);
                }
                Err((title, detail)) => {
                    if let Some(ref ctx) = toast_ctx {
                        ctx.notify_input_warning(title, detail);
                    }
                }
            }
        }
    };
    let cancel_edit = move || {
        if !editing.get_untracked() {
            return;
        }
        editing.set(false);
        interacting_sig.set(false);
    };

    let active_span = computed(move || {
        if let Some((lo, hi)) = fixed_bounds {
            (hi - lo).max(1e-6)
        } else if let Some((dm, cap)) = bipolar_cap {
            let v = val_sig.get().abs();
            let base = nice_slider_span(dm.max(v * 1.25)).min(cap).max(1e-6);
            if let Some(sp) = locked_span.get() {
                let next = if v > sp {
                    nice_slider_span(v * 1.15)
                } else {
                    sp
                };
                next.min(cap).max(1e-6)
            } else {
                base
            }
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
        .element_ref(&outer_ref)
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .w_full()
        .h(px(h_px))
        .flex_shrink_0()
        .when(disabled, |s| {
            s.opacity(0.46).pointer_events(PointerEvents::None)
        });
    let initial_draft_rel = Rc::clone(&initial_draft);
    outer
        .child(dynamic(move || {
            if !disabled && editing.get() {
                let u_txt = edit_unit_disp.get();
                let commit_sub = commit_edit.clone();
                return view()
                    .focusable(false)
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
                            .auto_focus(true)
                            .select_text_on_focus(true)
                            .placeholder("输入数值...")
                            .on_key_press(move |key: &str| {
                                if key == "Escape" {
                                    cancel_edit();
                                }
                            })
                            .on_submit(move |s: &str| {
                                commit_sub(s);
                            })
                            .on_blur(move || {
                                cancel_edit();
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
            let initial_draft_rel = Rc::clone(&initial_draft_rel);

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
                    } else if let Some((dm, cap)) = bipolar_cap {
                        nice_slider_span(dm.max(cur_v.abs() * 1.25))
                            .min(cap)
                            .max(1e-6)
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
                    let full_range = if fixed_bounds.is_some()
                        || (min_bound.is_some() && bipolar_cap.is_none())
                    {
                        st.visual_span.max(1e-6)
                    } else {
                        (st.visual_span * 2.0).max(1e-6)
                    };
                    let scale = if e.modifiers.shift { 0.1 } else { 1.0 };
                    st.raw_val = clamp_slider_val(st.raw_val + (dx / w) * full_range * scale);
                    if fixed_bounds.is_none()
                        && bipolar_cap.is_none()
                        && let Some(lo) = min_bound
                    {
                        let min_sp = default_max
                            .map(|dm| (dm - lo).max(1e-6))
                            .unwrap_or_else(|| base_span_sig.get_untracked().max(1e-6));
                        st.visual_span = (st.raw_val - lo).max(min_sp);
                    }
                    let (_, cur_sc) = active_unit_scale.get_untracked();
                    let eff_sc = if !raw_gain && cur_sc.is_finite() && cur_sc.abs() > 1e-30 {
                        cur_sc
                    } else {
                        1.0
                    };
                    let disp_span = (st.visual_span / eff_sc).abs().max(1e-9);
                    let decimals = if raw_gain {
                        6.0
                    } else if disp_span >= 500.0 {
                        0.0
                    } else {
                        (4.0 - disp_span.log10().floor()).clamp(1.0, 4.0)
                    };
                    let factor = 10.0_f64.powf(decimals);
                    let next = clamp_slider_val(
                        ((st.raw_val / eff_sc) * factor).round() / factor * eff_sc,
                    );
                    let visual_span = st.visual_span;
                    drop(st);
                    if fixed_bounds.is_none() {
                        if let Some((_, cap)) = bipolar_cap {
                            if next.abs() > visual_span {
                                let next_span = nice_slider_span(next.abs() * 1.15).min(cap);
                                if locked_span.get_untracked() != Some(next_span) {
                                    locked_span.set(Some(next_span));
                                }
                            }
                        } else if min_bound.is_some() {
                            if locked_span.get_untracked() != Some(visual_span) {
                                locked_span.set(Some(visual_span));
                            }
                        } else if next.abs() > visual_span {
                            let next_span = nice_slider_span(next.abs() * 1.15);
                            if locked_span.get_untracked() != Some(next_span) {
                                locked_span.set(Some(next_span));
                            }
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
                        let init_txt = if raw_gain {
                            gain_text(cur_v)
                        } else {
                            let (disp_u, sc) = active_unit_scale.get_untracked();
                            edit_unit_disp.set(disp_u);
                            edit_scale.set(sc);
                            format_in_unit(Some(cur_v), sc)
                        };
                        *initial_draft_rel.borrow_mut() = init_txt.clone();
                        draft.set(init_txt);
                        editing.set(true);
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
                        let vis_bounds = fixed_bounds.or_else(|| {
                            if bipolar_cap.is_some() {
                                None
                            } else {
                                min_bound.map(|lo| (lo, lo + sp.max(1e-6)))
                            }
                        });
                        let value = clamp_slider_val(val_sig.get());
                        let (disp_u, sc) = active_unit_scale.get();
                        let eff_sc = if !raw_gain && sc.is_finite() && sc.abs() > 1e-30 {
                            sc
                        } else {
                            1.0
                        };
                        paint_value_slider_canvas(
                            box_w.get(),
                            h_px,
                            value / eff_sc,
                            sp / eff_sc,
                            vis_bounds.map(|(lo, hi)| (lo / eff_sc, hi / eff_sc)),
                            &disp_u,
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
        .child(when(
            move || !disabled && editing.get(),
            move || {
                overlay()
                    .test_id("value-slider-outside-watch")
                    .anchor(&outer_ref)
                    .pointer_events(PointerEvents::None)
                    .focusable(false)
                    .w(px(0.0))
                    .h(px(0.0))
                    .on_cancel(move || {
                        cancel_edit();
                    })
                    .on_press_outside(move |_: &Point<Points>| {
                        cancel_edit();
                    })
            },
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
        PointerType, ROOT_ID, TouchEvent, TouchPhase, TouchPoint, ViewKind, element::Root,
    };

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
        for input in [
            "", "-1", "1000.1", "NaN", "inf", "1e-80", "1m", "2k", ",100", "100,",
        ] {
            assert_eq!(parse_gain(input, Some(0.0), Some(1000.0)), None);
        }
        assert_eq!(
            parse_gain(" 1.25e-4 ", Some(0.0), Some(1.0)),
            Some(0.000125)
        );
        assert_eq!(parse_gain("1,000", Some(0.0), Some(1000.0)), Some(1000.0));
        assert_eq!(
            parse_gain_checked("1,000,", Some(0.0), Some(1000.0))
                .unwrap_err()
                .0,
            "输入格式无效"
        );
        assert_eq!(
            parse_gain_checked("1000.1", Some(0.0), Some(1000.0))
                .unwrap_err()
                .0,
            "输入值超出范围"
        );
        assert_eq!(
            parse_gain_checked("1e-80", Some(0.0), Some(1000.0))
                .unwrap_err()
                .0,
            "输入值超出范围"
        );
    }

    #[test]
    fn click_outside_exits_slider_input_and_commits_once() {
        thread_local! {
            static VAL: Cell<f64> = const { Cell::new(10.0) };
            static INTERACTING: Cell<bool> = const { Cell::new(false) };
            static COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
        }

        VAL.with(|c| c.set(10.0));
        INTERACTING.with(|c| c.set(false));
        COMMITS.with(|c| c.borrow_mut().clear());

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct SliderHarnessProps {}

        #[component]
        fn SliderHarness(_props: SliderHarnessProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let val = signal(10.0_f64);
            let interacting = signal(false);
            effect(move || VAL.with(|c| c.set(val.get())));
            effect(move || INTERACTING.with(|c| c.set(interacting.get())));
            view()
                .flex()
                .flex_col()
                .size_full()
                .child(view().test_id("blank-area").w_full().h(px(120.0)))
                .child(value_slider_box_with_bounds(
                    val,
                    interacting,
                    computed(|| 100.0),
                    Some(0.0),
                    Some(100.0),
                    30.0,
                    computed(|| "Hz".to_owned()),
                    move |v| COMMITS.with(|c| c.borrow_mut().push(v)),
                ))
        }

        let flush = |core: &mut Core<ApproxTextEngine>, batches: &mut Vec<MountBatch>| {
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
                if let Some(b) = core.commit() {
                    batches.push(b);
                }
            }
            core.take_events(&mut events);
            assert!(events.is_empty());
        };

        let find_test_id = |batches: &[MountBatch], target: &str| -> Option<NodeId> {
            batches.iter().rev().find_map(|batch| {
                batch.items.iter().rev().find_map(|item| match item {
                    MountItem::ViewProps { id, props }
                        if props.test_id.as_deref() == Some(target) =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
            })
        };

        let find_parent = |batches: &[MountBatch], child: NodeId| -> Option<NodeId> {
            batches.iter().rev().find_map(|batch| {
                batch.items.iter().rev().find_map(|item| match item {
                    MountItem::Insert {
                        parent, child: c, ..
                    } if *c == child => Some(*parent),
                    _ => None,
                })
            })
        };

        let find_input = |batches: &[MountBatch]| -> Option<(NodeId, nsh_core::InputConfig)> {
            batches.iter().rev().find_map(|batch| {
                batch.items.iter().rev().find_map(|item| match item {
                    MountItem::Input { id, config } => Some((*id, (**config).clone())),
                    _ => None,
                })
            })
        };

        let send_touch = |core: &mut Core<ApproxTextEngine>,
                          batches: &mut Vec<MountBatch>,
                          phase: TouchPhase,
                          target: NodeId,
                          path: Vec<NodeId>,
                          x: f32,
                          y: f32,
                          ts: f64| {
            let pt = TouchPoint {
                id: 1,
                target,
                path,
                page: Point::new(px(x), px(y)),
                location: Point::new(px(x), px(y)),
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
            if let Some(b) = core.commit() {
                batches.push(b);
            }
            flush(core, batches);
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(240.0)));
        core.mount_root(&Root::new::<SliderHarness>(SliderHarnessProps::default));
        let mut batches = Vec::new();
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);

        let blank_id = find_test_id(&batches, "blank-area").expect("blank area");
        let drag_id = find_test_id(&batches, "value-slider-drag").expect("slider drag");
        let outer_id = find_parent(&batches, drag_id).expect("slider outer");

        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            drag_id,
            vec![drag_id, outer_id, ROOT_ID],
            80.0,
            135.0,
            10.0,
        );
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::End,
            drag_id,
            vec![drag_id, outer_id, ROOT_ID],
            80.0,
            135.0,
            20.0,
        );

        let (input_id, cfg) = find_input(&batches).expect("slider entered edit mode");
        assert!(cfg.auto_focus);
        assert!(cfg.select_text_on_focus);
        assert!(INTERACTING.with(|c| c.get()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            input_id,
            vec![input_id, outer_id, ROOT_ID],
            80.0,
            135.0,
            30.0,
        );
        assert!(
            !batches.iter().any(|b| b.items.iter().any(|item| matches!(
                item,
                MountItem::ViewProps { props, .. } if props.test_id.as_deref() == Some("value-slider-drag")
            ))),
            "pressing inside the slider edit box must keep editing active"
        );
        assert!(INTERACTING.with(|c| c.get()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            blank_id,
            vec![blank_id, ROOT_ID],
            10.0,
            10.0,
            40.0,
        );
        let drag_id_2 =
            find_test_id(&batches, "value-slider-drag").expect("outside click must exit input");
        assert!(!INTERACTING.with(|c| c.get()));
        assert!(COMMITS.with(|c| c.borrow().is_empty()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            drag_id_2,
            vec![drag_id_2, outer_id, ROOT_ID],
            80.0,
            135.0,
            50.0,
        );
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::End,
            drag_id_2,
            vec![drag_id_2, outer_id, ROOT_ID],
            80.0,
            135.0,
            60.0,
        );
        let (input_id_2, _) = find_input(&batches).expect("second edit input");
        assert!(batches.iter().any(|b| b.items.iter().any(|item| matches!(
            item,
            MountItem::Create {
                id,
                kind: ViewKind::Input,
                ..
            } if *id == input_id_2
        ))));

        core.component_event(
            input_id_2,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "42.5".to_owned(),
                count: 1,
            },
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);

        batches.clear();
        core.component_event(input_id_2, EventKind::Blur, &EventPayload::None);
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            blank_id,
            vec![blank_id, ROOT_ID],
            15.0,
            15.0,
            70.0,
        );
        let drag_id_3 =
            find_test_id(&batches, "value-slider-drag").expect("edited input must exit on click");
        assert!((VAL.with(|c| c.get()) - 10.0).abs() < 1e-9);
        assert!(COMMITS.with(|c| c.borrow().is_empty()));
        assert!(!INTERACTING.with(|c| c.get()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            drag_id_3,
            vec![drag_id_3, outer_id, ROOT_ID],
            80.0,
            135.0,
            72.0,
        );
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::End,
            drag_id_3,
            vec![drag_id_3, outer_id, ROOT_ID],
            80.0,
            135.0,
            74.0,
        );
        let (input_id_2b, _) = find_input(&batches).expect("submit edit input");
        core.component_event(
            input_id_2b,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "42.5".to_owned(),
                count: 1,
            },
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);
        batches.clear();
        core.component_event(
            input_id_2b,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "42.5".to_owned(),
                count: 1,
            },
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);
        let drag_id_3 =
            find_test_id(&batches, "value-slider-drag").expect("submit must exit input");
        assert!((VAL.with(|c| c.get()) - 42.5).abs() < 1e-9);
        assert_eq!(COMMITS.with(|c| c.borrow().clone()), vec![42.5]);
        assert!(!INTERACTING.with(|c| c.get()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            drag_id_3,
            vec![drag_id_3, outer_id, ROOT_ID],
            80.0,
            135.0,
            80.0,
        );
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::End,
            drag_id_3,
            vec![drag_id_3, outer_id, ROOT_ID],
            80.0,
            135.0,
            90.0,
        );
        let (input_id_3, _) = find_input(&batches).expect("third edit input");
        let overlay_id_3 = find_test_id(&batches, "value-slider-outside-watch")
            .expect("edit mode watcher overlay");
        core.component_event(
            input_id_3,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "99".to_owned(),
                count: 1,
            },
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);

        batches.clear();
        core.component_event(overlay_id_3, EventKind::Cancel, &EventPayload::None);
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);
        let drag_id_4 =
            find_test_id(&batches, "value-slider-drag").expect("overlay cancel must exit input");
        assert!((VAL.with(|c| c.get()) - 42.5).abs() < 1e-9);
        assert_eq!(COMMITS.with(|c| c.borrow().clone()), vec![42.5]);
        assert!(!INTERACTING.with(|c| c.get()));

        batches.clear();
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::Start,
            drag_id_4,
            vec![drag_id_4, outer_id, ROOT_ID],
            80.0,
            135.0,
            100.0,
        );
        send_touch(
            &mut core,
            &mut batches,
            TouchPhase::End,
            drag_id_4,
            vec![drag_id_4, outer_id, ROOT_ID],
            80.0,
            135.0,
            110.0,
        );
        let (input_id_4, _) = find_input(&batches).expect("fourth edit input");
        core.component_event(
            input_id_4,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "88".to_owned(),
                count: 1,
            },
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);

        batches.clear();
        core.component_event(
            input_id_4,
            EventKind::KeyPress,
            &EventPayload::Map(vec![(
                "key",
                nsh_core::PayloadValue::Str("Escape".to_owned()),
            )]),
        );
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);
        assert!(find_test_id(&batches, "value-slider-drag").is_some());
        assert!((VAL.with(|c| c.get()) - 42.5).abs() < 1e-9);
        assert_eq!(COMMITS.with(|c| c.borrow().clone()), vec![42.5]);
        assert!(!INTERACTING.with(|c| c.get()));
    }
}
