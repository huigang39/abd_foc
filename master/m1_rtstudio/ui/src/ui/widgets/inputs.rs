use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static INPUT_MOUNT_GEN: AtomicU64 = AtomicU64::new(1);

fn next_input_mount_key() -> u64 {
    INPUT_MOUNT_GEN.fetch_add(1, Ordering::Relaxed)
}

pub fn editable_input(draft: Signal<String>, field: ElementRef) -> nsh_core::element::Input {
    input()
        .element_ref(&field)
        .value(move || draft.get())
        .on_change(move |s: &str| draft.set(s.to_owned()))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                field.set_selection(0, draft.with_untracked(|s| s.encode_utf16().count()) as u32);
            }
        })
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
    let clamped_init = val
        .and_then(|v| clamp_num_bounds(v, min, exclusive_min, max))
        .or(val);
    let init_unit = normalize_unit_label(&canonical_unit);
    let init_scale = 1.0_f64;
    let init_txt = format_in_unit(clamped_init, init_scale);
    let draft = signal(init_txt.clone());
    let committed_draft = Rc::new(RefCell::new(init_txt.clone()));
    let disp_unit_sig = signal(init_unit);
    let scale_sig = signal(init_scale);
    let invalid_sig = signal(false);
    let toast_ctx = use_context::<crate::ui::state::StudioCtx>();
    let range_tip = format_range_bounds(min, exclusive_min, max);
    let cb_sub = on_commit;

    let mut box_row = view()
        .app_class("shadow-2xs hover:shadow-xs transition-all duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(if readonly {
            pal::MUTED_BG
        } else {
            pal::field_bg()
        })
        .border_1()
        .border_color(move || {
            if readonly {
                pal::BORDER
            } else if invalid_sig.get() {
                pal::DANGER_BORDER
            } else {
                pal::FIELD_BORDER
            }
        })
        .when(!readonly, |s| {
            s.hover(move |h| {
                h.border_color(move || {
                    if invalid_sig.get() {
                        pal::DANGER
                    } else {
                        pal::brand_border()
                    }
                })
            })
        });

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
        let cu_sub = canonical_unit;
        let cd_esc = Rc::clone(&committed_draft);
        let cd_sub = Rc::clone(&committed_draft);
        let cd_blur = committed_draft;
        let mount_key = signal(0u64);
        let edited = Rc::new(Cell::new(false));
        let placeholder_txt = if range_tip != "-" {
            range_tip
        } else {
            "0".into()
        };

        box_row = box_row.child(dynamic(move || {
            let key = mount_key.get();
            edited.set(false);
            let cu_sub = cu_sub.clone();
            let cd_esc = Rc::clone(&cd_esc);
            let cd_sub = Rc::clone(&cd_sub);
            let cd_blur = Rc::clone(&cd_blur);
            let cb_sub = cb_sub.clone();
            let toast_sub = toast_ctx.clone();
            let edited_chg = Rc::clone(&edited);
            let edited_esc = Rc::clone(&edited);
            let edited_sub = Rc::clone(&edited);
            let edited_blur = Rc::clone(&edited);

            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .key(key.to_string())
                .app_class("tabular-nums")
                .flex_1()
                .min_w(px(50.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(placeholder_txt.clone())
                .on_change(move |s: &str| {
                    if invalid_sig.get_untracked() {
                        invalid_sig.set(false);
                    }
                    edited_chg.set(true);
                    draft.set(s.to_owned());
                })
                .on_key_press(move |key_name: &str| {
                    if key_name == "Escape" {
                        if invalid_sig.get_untracked() {
                            invalid_sig.set(false);
                        }
                        draft.set(cd_esc.borrow().clone());
                        if edited_esc.replace(false) {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_submit(move |s: &str| {
                    let was_edited = edited_sub.replace(false);
                    if s.trim() == cd_sub.borrow().as_str() {
                        if invalid_sig.get_untracked() {
                            invalid_sig.set(false);
                        }
                        if was_edited {
                            mount_key.set(next_input_mount_key());
                        }
                        return;
                    }
                    let cur_sc = scale_sig.get_untracked();
                    match parse_unit_expr(s, cur_sc, &cu_sub) {
                        Some(parsed_in) => {
                            if let Some(parsed) =
                                clamp_num_bounds(parsed_in.canonical_value, min, exclusive_min, max)
                            {
                                if invalid_sig.get_untracked() {
                                    invalid_sig.set(false);
                                }
                                if let Some(ref ctx) = toast_sub {
                                    ctx.clear_input_warning();
                                }
                                let next_sc =
                                    if let Some((next_u, explicit_sc)) = parsed_in.explicit_unit {
                                        disp_unit_sig.set(next_u);
                                        scale_sig.set(explicit_sc);
                                        explicit_sc
                                    } else {
                                        cur_sc
                                    };
                                let next_txt = format_in_unit(Some(parsed), next_sc);
                                *cd_sub.borrow_mut() = next_txt.clone();
                                draft.set(next_txt);
                                mount_key.set(next_input_mount_key());
                                cb_sub(parsed);
                            } else {
                                invalid_sig.set(true);
                                if let Some(ref ctx) = toast_sub {
                                    let lo = min.unwrap_or(0.0);
                                    let disp_u = disp_unit_sig.get_untracked();
                                    let u_part = if disp_u.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" {disp_u}")
                                    };
                                    ctx.notify_input_warning(
                                        "输入值超出范围",
                                        format!(
                                            "数值须大于 {}{u_part}",
                                            format_in_unit(Some(lo), cur_sc)
                                        ),
                                    );
                                }
                                draft.set(cd_sub.borrow().clone());
                                if was_edited {
                                    mount_key.set(next_input_mount_key());
                                }
                            }
                        }
                        None => {
                            invalid_sig.set(true);
                            if let Some(ref ctx) = toast_sub {
                                let (title, detail) = explain_unit_input_error(s, &cu_sub);
                                ctx.notify_input_warning(title, detail);
                            }
                            draft.set(cd_sub.borrow().clone());
                            if was_edited {
                                mount_key.set(next_input_mount_key());
                            }
                        }
                    }
                })
                .on_blur(move || {
                    if invalid_sig.get_untracked() {
                        invalid_sig.set(false);
                    }
                    if edited_blur.replace(false) {
                        draft.set(cd_blur.borrow().clone());
                        mount_key.set(next_input_mount_key());
                    }
                })
                .into_element()
        }));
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

fn strict_sdo_bounds(
    v: f64,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
    integer: bool,
) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    if let Some(lo) = min {
        if exclusive_min {
            if v <= lo {
                return None;
            }
        } else if v < lo {
            return None;
        }
    }
    if let Some(hi) = max
        && v > hi
    {
        return None;
    }
    if integer {
        if (v - v.round()).abs() >= 1e-9 {
            return None;
        }
        return Some(v.round());
    }
    Some(if v.abs() < 1e-15 { 0.0 } else { v })
}

#[allow(clippy::too_many_arguments)]
pub fn sdo_num_input_box(
    val: Option<f64>,
    unit: &str,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
    integer: bool,
    readonly: bool,
    dirty: impl Fn() -> bool + 'static,
    on_stage: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let canonical_unit = unit.to_owned();
    let clamped_init = val
        .and_then(|v| clamp_num_bounds(v, min, exclusive_min, max))
        .map(|v| if integer { v.round() } else { v })
        .or(val);
    let init_unit = normalize_unit_label(&canonical_unit);
    let init_scale = 1.0_f64;
    let init_txt = format_in_unit(clamped_init, init_scale);
    let draft = signal(init_txt.clone());
    let committed_draft = Rc::new(RefCell::new(init_txt.clone()));
    let committed_val = Rc::new(Cell::new(clamped_init));
    let disp_unit_sig = signal(init_unit);
    let scale_sig = signal(init_scale);
    let invalid_sig = signal(false);
    let toast_ctx = use_context::<crate::ui::state::StudioCtx>();
    let range_tip = format_range_bounds(min, exclusive_min, max);
    let dirty_rc = Rc::new(dirty);
    let dirty_border = Rc::clone(&dirty_rc);
    let cb_stage = on_stage;

    let mut box_row = view()
        .app_class("shadow-2xs hover:shadow-xs transition-all duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(if readonly {
            pal::MUTED_BG
        } else {
            pal::field_bg()
        })
        .border_1()
        .border_color(move || {
            if readonly {
                pal::BORDER
            } else if invalid_sig.get() {
                pal::DANGER_BORDER
            } else if dirty_border() {
                pal::brand_border()
            } else {
                pal::FIELD_BORDER
            }
        })
        .when(!readonly, |s| {
            s.hover(move |h| {
                h.border_color(move || {
                    if invalid_sig.get() {
                        pal::DANGER
                    } else {
                        pal::brand_border()
                    }
                })
            })
        });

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
        let cu_sub = canonical_unit;
        let cd_esc = Rc::clone(&committed_draft);
        let cd_sub = Rc::clone(&committed_draft);
        let cd_blur = committed_draft;
        let cv_chg = Rc::clone(&committed_val);
        let cv_esc = Rc::clone(&committed_val);
        let cv_sub = Rc::clone(&committed_val);
        let cv_blur = committed_val;
        let mount_key = signal(0u64);
        let edited = Rc::new(Cell::new(false));
        let placeholder_txt = if range_tip != "-" {
            range_tip
        } else {
            "0".into()
        };

        box_row = box_row.child(dynamic(move || {
            let key = mount_key.get();
            edited.set(false);
            let cu_chg = cu_sub.clone();
            let cu_blur = cu_sub.clone();
            let cu_sub = cu_sub.clone();
            let cd_esc = Rc::clone(&cd_esc);
            let cd_sub = Rc::clone(&cd_sub);
            let cd_blur = Rc::clone(&cd_blur);
            let cv_chg = Rc::clone(&cv_chg);
            let cv_esc = Rc::clone(&cv_esc);
            let cv_sub = Rc::clone(&cv_sub);
            let cv_blur = Rc::clone(&cv_blur);
            let cb_chg = cb_stage.clone();
            let cb_esc = cb_stage.clone();
            let cb_blur = cb_stage.clone();
            let cb_sub = cb_stage.clone();
            let toast_sub = toast_ctx.clone();
            let edited_chg = Rc::clone(&edited);
            let edited_esc = Rc::clone(&edited);
            let edited_sub = Rc::clone(&edited);
            let edited_blur = Rc::clone(&edited);

            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .key(key.to_string())
                .app_class("tabular-nums")
                .flex_1()
                .min_w(px(50.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(placeholder_txt.clone())
                .on_change(move |s: &str| {
                    if invalid_sig.get_untracked() {
                        invalid_sig.set(false);
                    }
                    edited_chg.set(true);
                    draft.set(s.to_owned());
                    let cur_sc = scale_sig.get_untracked();
                    if let Some(parsed_in) = parse_unit_expr(s, cur_sc, &cu_chg)
                        && let Some(valid) = strict_sdo_bounds(
                            parsed_in.canonical_value,
                            min,
                            exclusive_min,
                            max,
                            integer,
                        )
                    {
                        cb_chg(valid);
                    } else if let Some(prev) = cv_chg.get() {
                        cb_chg(prev);
                    }
                })
                .on_key_press(move |key_name: &str| {
                    if key_name == "Escape" {
                        if invalid_sig.get_untracked() {
                            invalid_sig.set(false);
                        }
                        draft.set(cd_esc.borrow().clone());
                        if let Some(prev) = cv_esc.get() {
                            cb_esc(prev);
                        }
                        if edited_esc.replace(false) {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_submit(move |s: &str| {
                    let was_edited = edited_sub.replace(false);
                    if s.trim() == cd_sub.borrow().as_str() {
                        if invalid_sig.get_untracked() {
                            invalid_sig.set(false);
                        }
                        if was_edited {
                            mount_key.set(next_input_mount_key());
                        }
                        return;
                    }
                    let cur_sc = scale_sig.get_untracked();
                    match parse_unit_expr(s, cur_sc, &cu_sub) {
                        Some(parsed_in) => {
                            if integer
                                && (parsed_in.canonical_value - parsed_in.canonical_value.round())
                                    .abs()
                                    >= 1e-9
                            {
                                invalid_sig.set(true);
                                if let Some(ref ctx) = toast_sub {
                                    ctx.notify_input_warning("输入值须为整数", "此参数仅接受整数");
                                }
                                draft.set(cd_sub.borrow().clone());
                                if let Some(prev) = cv_sub.get() {
                                    cb_sub(prev);
                                }
                                if was_edited {
                                    mount_key.set(next_input_mount_key());
                                }
                                return;
                            }
                            if let Some(parsed) =
                                clamp_num_bounds(parsed_in.canonical_value, min, exclusive_min, max)
                            {
                                let final_v = if integer { parsed.round() } else { parsed };
                                if invalid_sig.get_untracked() {
                                    invalid_sig.set(false);
                                }
                                if let Some(ref ctx) = toast_sub {
                                    ctx.clear_input_warning();
                                }
                                let next_sc =
                                    if let Some((next_u, explicit_sc)) = parsed_in.explicit_unit {
                                        disp_unit_sig.set(next_u);
                                        scale_sig.set(explicit_sc);
                                        explicit_sc
                                    } else {
                                        cur_sc
                                    };
                                let next_txt = format_in_unit(Some(final_v), next_sc);
                                *cd_sub.borrow_mut() = next_txt.clone();
                                cv_sub.set(Some(final_v));
                                draft.set(next_txt);
                                mount_key.set(next_input_mount_key());
                                cb_sub(final_v);
                            } else {
                                invalid_sig.set(true);
                                if let Some(ref ctx) = toast_sub {
                                    let lo = min.unwrap_or(0.0);
                                    let disp_u = disp_unit_sig.get_untracked();
                                    let u_part = if disp_u.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" {disp_u}")
                                    };
                                    ctx.notify_input_warning(
                                        "输入值超出范围",
                                        format!(
                                            "数值须大于 {}{u_part}",
                                            format_in_unit(Some(lo), cur_sc)
                                        ),
                                    );
                                }
                                draft.set(cd_sub.borrow().clone());
                                if let Some(prev) = cv_sub.get() {
                                    cb_sub(prev);
                                }
                                if was_edited {
                                    mount_key.set(next_input_mount_key());
                                }
                            }
                        }
                        None => {
                            invalid_sig.set(true);
                            if let Some(ref ctx) = toast_sub {
                                let (title, detail) = explain_unit_input_error(s, &cu_sub);
                                ctx.notify_input_warning(title, detail);
                            }
                            draft.set(cd_sub.borrow().clone());
                            if let Some(prev) = cv_sub.get() {
                                cb_sub(prev);
                            }
                            if was_edited {
                                mount_key.set(next_input_mount_key());
                            }
                        }
                    }
                })
                .on_blur(move || {
                    if invalid_sig.get_untracked() {
                        invalid_sig.set(false);
                    }
                    if edited_blur.replace(false) {
                        let cur_txt = draft.get_untracked();
                        let cur_sc = scale_sig.get_untracked();
                        if let Some(parsed_in) = parse_unit_expr(&cur_txt, cur_sc, &cu_blur)
                            && let Some(valid) = strict_sdo_bounds(
                                parsed_in.canonical_value,
                                min,
                                exclusive_min,
                                max,
                                integer,
                            )
                        {
                            let next_sc =
                                if let Some((next_u, explicit_sc)) = parsed_in.explicit_unit {
                                    disp_unit_sig.set(next_u);
                                    scale_sig.set(explicit_sc);
                                    explicit_sc
                                } else {
                                    cur_sc
                                };
                            let next_txt = format_in_unit(Some(valid), next_sc);
                            *cd_blur.borrow_mut() = next_txt.clone();
                            cv_blur.set(Some(valid));
                            draft.set(next_txt);
                            mount_key.set(next_input_mount_key());
                            cb_blur(valid);
                        } else {
                            draft.set(cd_blur.borrow().clone());
                            if let Some(prev) = cv_blur.get() {
                                cb_blur(prev);
                            }
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .into_element()
        }));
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

pub fn text_input_box(
    val: &str,
    placeholder: &str,
    readonly: bool,
    on_commit: impl Fn(String) + Clone + 'static,
) -> nsh_core::element::View {
    let initial = val.to_owned();
    let ph = placeholder.to_owned();
    let draft = signal(initial.clone());
    let committed_draft = Rc::new(RefCell::new(initial.clone()));
    let cb_sub = on_commit;

    let mut box_row = view()
        .app_class("shadow-2xs hover:shadow-xs transition-all duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .h(px(30.0))
        .px_2p5()
        .rounded(px(7.0))
        .bg(if readonly {
            pal::MUTED_BG
        } else {
            pal::field_bg()
        })
        .border_1()
        .border_color(if readonly {
            pal::BORDER
        } else {
            pal::FIELD_BORDER
        })
        .when(!readonly, |s| {
            s.hover(|h| h.border_color(pal::brand_border()))
        });

    if readonly {
        let display = if initial.is_empty() {
            "-".into()
        } else {
            initial.clone()
        };
        box_row = box_row.child(
            text(display)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .text_color(pal::TEXT_SECONDARY),
        );
        if !initial.is_empty() {
            box_row = box_row.tooltip(
                view()
                    .px_2()
                    .py_1()
                    .rounded(px(5.0))
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .child(text(initial).text_xs().text_color(pal::TEXT_PRIMARY)),
            );
        }
    } else {
        let mount_key = signal(0u64);
        let edited = Rc::new(Cell::new(false));
        box_row = box_row.child(dynamic(move || {
            let key = mount_key.get();
            edited.set(false);
            let cd_esc = Rc::clone(&committed_draft);
            let cd_sub = Rc::clone(&committed_draft);
            let cd_blur = Rc::clone(&committed_draft);
            let cb_sub = cb_sub.clone();
            let edited_chg = Rc::clone(&edited);
            let edited_esc = Rc::clone(&edited);
            let edited_sub = Rc::clone(&edited);
            let edited_blur = Rc::clone(&edited);
            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .key(key.to_string())
                .w_full()
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(ph.clone())
                .on_change(move |s: &str| {
                    edited_chg.set(true);
                    draft.set(s.to_owned());
                })
                .on_key_press(move |key_name: &str| {
                    if key_name == "Escape" {
                        draft.set(cd_esc.borrow().clone());
                        if edited_esc.replace(false) {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_submit(move |s: &str| {
                    let was_edited = edited_sub.replace(false);
                    let next = s.to_owned();
                    if *cd_sub.borrow() != next {
                        *cd_sub.borrow_mut() = next.clone();
                        mount_key.set(next_input_mount_key());
                        cb_sub(next);
                    } else if was_edited {
                        mount_key.set(next_input_mount_key());
                    }
                })
                .on_blur(move || {
                    if edited_blur.replace(false) {
                        draft.set(cd_blur.borrow().clone());
                        mount_key.set(next_input_mount_key());
                    }
                })
                .into_element()
        }));
    }
    box_row
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Command, Core, EventKind, EventPayload, MountItem, PressEvent, ViewKind,
        element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct FieldsProps {}

    #[component]
    fn Fields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .child(text_input_box("初始值", "", false, |_| {}))
            .child(num_input_box(
                Some(-12.345),
                "rad/s",
                None,
                false,
                None,
                false,
                |_| {},
            ))
    }

    #[component]
    fn MonospaceFields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .font_family(pal::FONT_UI)
            .child(text_input_box("0x80000000", "", false, |_| {}).font_family(pal::FONT_MONO))
            .child(text_input_box("0x80002000", "", true, |_| {}).font_family(pal::FONT_MONO))
    }

    #[test]
    fn monospace_input_keeps_the_same_font_while_typing_and_read_only() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<MonospaceFields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let (id, style) = mounted
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Input { id, config } => Some((*id, &config.style)),
                _ => None,
            })
            .unwrap();
        let face = Some(nsh_core::FontFamily::new(pal::FONT_MONO));
        assert_eq!(style.font_family, face);
        assert!(mounted.items.iter().any(|item| matches!(item,
            MountItem::Text { text, .. } if text.text == "0x80002000"
                && text.spans.iter().all(|span| span.style.font_family == face)
        )));
        core.component_event(
            id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "0x80002000".to_owned(),
                count: 1,
            },
        );
        if let Some(update) = core.commit() {
            for item in &update.items {
                if let MountItem::Input { config, .. } = item {
                    assert_eq!(config.style.font_family, face);
                }
            }
        }
    }

    #[test]
    fn double_click_selects_the_current_draft_in_utf16_units() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<Fields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let inputs = mounted
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(inputs.len(), 2);
        for (id, txt) in inputs
            .into_iter()
            .zip(["D:/中文 工程/🧭.json", "-123.456e-07"])
        {
            core.component_event(
                id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: txt.to_owned(),
                    count: 1,
                },
            );
            core.commit();
            for clicks in [1, 2] {
                let event = PressEvent {
                    clicks,
                    ..Default::default()
                };
                assert!(core.component_event(id, EventKind::Press, &EventPayload::Press(event)));
                let range = core.commit().and_then(|batch| {
                    batch.items.iter().find_map(|item| match item {
                        MountItem::Command {
                            id: target,
                            command: Command::SetSelection { start, end },
                            ..
                        } if *target == id => Some((*start, *end)),
                        _ => None,
                    })
                });
                assert_eq!(
                    range,
                    (clicks == 2).then_some((0, txt.encode_utf16().count() as u32))
                );
            }
        }
    }

    #[test]
    fn num_input_box_remounts_fresh_native_input_after_edit_commit() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<Fields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let num_id = mounted
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .nth(1)
            .unwrap();

        core.component_event(num_id, EventKind::Blur, &EventPayload::None);
        let untouched = core.commit();
        assert!(
            untouched
                .as_ref()
                .is_none_or(|b| !b.items.iter().any(|item| matches!(
                    item,
                    MountItem::Create {
                        kind: ViewKind::Input,
                        ..
                    }
                ))),
            "blur without edits must not recreate the native input"
        );

        core.component_event(
            num_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "2".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            num_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "2".to_owned(),
                count: 1,
            },
        );
        let batch = core.commit().expect("remount batch after submit");
        let new_id = batch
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
            .expect("edited input must remount with a fresh native view");
        assert_ne!(new_id, num_id);
        assert!(batch.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { id, text, .. } if *id == new_id && text == "2"
        )));
    }

    #[test]
    fn inputs_commit_only_on_enter_and_revert_on_blur() {
        thread_local! {
            static NUM_COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
            static TXT_COMMITS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }
        NUM_COMMITS.with(|c| c.borrow_mut().clear());
        TXT_COMMITS.with(|c| c.borrow_mut().clear());

        #[component]
        fn TrackedFields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            view()
                .child(text_input_box("alpha", "", false, |s| {
                    TXT_COMMITS.with(|c| c.borrow_mut().push(s));
                }))
                .child(num_input_box(
                    Some(10.0),
                    "Hz",
                    Some(0.0),
                    false,
                    Some(100.0),
                    false,
                    |n| {
                        NUM_COMMITS.with(|c| c.borrow_mut().push(n));
                    },
                ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<TrackedFields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let ids: Vec<_> = mounted
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(ids.len(), 2);

        core.component_event(
            ids[0],
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "beta".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(ids[0], EventKind::Blur, &EventPayload::None);
        let txt_blur = core.commit().expect("remount reverted text input");
        assert!(TXT_COMMITS.with(|c| c.borrow().is_empty()));
        assert!(txt_blur.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "alpha"
        )));

        core.component_event(
            ids[1],
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "55".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(ids[1], EventKind::Blur, &EventPayload::None);
        let num_blur = core.commit().expect("remount reverted num input");
        assert!(NUM_COMMITS.with(|c| c.borrow().is_empty()));
        let new_num_id = num_blur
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
        assert!(num_blur.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { id, text, .. } if *id == new_num_id && text == "10"
        )));

        core.component_event(
            new_num_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "42".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            new_num_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "42".to_owned(),
                count: 1,
            },
        );
        core.commit();
        assert_eq!(NUM_COMMITS.with(|c| c.borrow().clone()), vec![42.0]);
    }

    #[test]
    fn num_input_box_keeps_unit_fixed_unless_user_types_explicit_unit_and_evaluates_math() {
        thread_local! {
            static COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
        }
        COMMITS.with(|c| c.borrow_mut().clear());

        #[component]
        fn DegField(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            num_input_box(Some(1200.0), "deg", None, false, None, false, |n| {
                COMMITS.with(|c| c.borrow_mut().push(n));
            })
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<DegField>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "1200"
        )));
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "deg"
        )));
        let mut cur_id = mounted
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

        let submit = |core: &mut Core<ApproxTextEngine>, id: &mut nsh_core::NodeId, s: &str| {
            core.component_event(
                *id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: s.to_owned(),
                    count: 1,
                },
            );
            core.commit();
            core.component_event(
                *id,
                EventKind::SubmitEditing,
                &EventPayload::Text {
                    text: s.to_owned(),
                    count: 1,
                },
            );
            let batch = core.commit().expect("submit remount");
            *id = batch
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
            batch
        };

        let b1 = submit(&mut core, &mut cur_id, "259-10");
        assert!(b1.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "249"
        )));
        assert!(!b1.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "kdeg"
        )));

        let b2 = submit(&mut core, &mut cur_id, "360*3");
        assert!(b2.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "1080"
        )));
        assert!(!b2.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "kdeg"
        )));

        let b3 = submit(&mut core, &mut cur_id, "1.5 kdeg");
        assert!(b3.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "1.5"
        )));
        assert!(b3.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "kdeg"
        )));

        let b4 = submit(&mut core, &mut cur_id, "2 + 0.5");
        assert!(b4.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "2.5"
        )));

        let b5 = submit(&mut core, &mut cur_id, "720 deg");
        assert!(b5.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "720"
        )));
        assert!(b5.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "deg"
        )));

        let b6 = submit(&mut core, &mut cur_id, "524,288");
        assert!(b6.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "524288"
        )));

        let b7 = submit(&mut core, &mut cur_id, "1\u{ff0c}000 + 2,500.5");
        assert!(b7.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "3500.5"
        )));

        let b8 = submit(&mut core, &mut cur_id, "1,000,");
        assert!(b8.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "3500.5"
        )));

        assert_eq!(
            COMMITS.with(|c| c.borrow().clone()),
            vec![249.0, 1080.0, 1500.0, 2500.0, 720.0, 524_288.0, 3500.5]
        );
    }

    #[test]
    fn invalid_num_input_emits_warning_toast_and_clears_when_corrected() {
        thread_local! {
            static NOTIFS: RefCell<Vec<crate::ui::state::ToastItem>> = const { RefCell::new(Vec::new()) };
            static VISIBLE: RefCell<Vec<(u64, nsh_base::ToastTransitionStatus)>> = const { RefCell::new(Vec::new()) };
            static COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
        }
        NOTIFS.with(|s| s.borrow_mut().clear());
        VISIBLE.with(|s| s.borrow_mut().clear());
        COMMITS.with(|c| c.borrow_mut().clear());

        #[component]
        fn GuardedDegField(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = crate::ui::state::StudioCtx::new_headless(json!({}), false);
            let notifs = ctx.notifications;
            let visible = ctx.visible_toasts;
            effect(move || NOTIFS.with(|s| *s.borrow_mut() = notifs.get()));
            effect(move || VISIBLE.with(|s| *s.borrow_mut() = visible.get()));
            num_input_box(
                Some(10.0),
                "deg",
                Some(0.0),
                true,
                Some(2000.0),
                false,
                |n| {
                    COMMITS.with(|c| c.borrow_mut().push(n));
                },
            )
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<GuardedDegField>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let mut cur_id = mounted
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

        let submit = |core: &mut Core<ApproxTextEngine>, id: &mut nsh_core::NodeId, s: &str| {
            core.component_event(
                *id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: s.to_owned(),
                    count: 1,
                },
            );
            core.commit();
            core.component_event(
                *id,
                EventKind::SubmitEditing,
                &EventPayload::Text {
                    text: s.to_owned(),
                    count: 1,
                },
            );
            let batch = core.commit().expect("submit remount");
            *id = batch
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
        };

        submit(&mut core, &mut cur_id, "1,000,");
        let items = NOTIFS.with(|s| s.borrow().clone());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].tone, "warning");
        assert_eq!(items[0].title, "输入格式无效");
        assert!(
            items[0].detail.contains("分隔符位置有误"),
            "{}",
            items[0].detail
        );
        assert_eq!(VISIBLE.with(|s| s.borrow().len()), 1);

        submit(&mut core, &mut cur_id, "100 Hz");
        let items = NOTIFS.with(|s| s.borrow().clone());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "单位不匹配");
        assert!(items[0].detail.contains("deg"), "{}", items[0].detail);
        assert_eq!(VISIBLE.with(|s| s.borrow().len()), 1);

        submit(&mut core, &mut cur_id, "0");
        let items = NOTIFS.with(|s| s.borrow().clone());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "输入值超出范围");
        assert!(
            items[0].detail.contains("数值须大于 0 deg"),
            "{}",
            items[0].detail
        );

        submit(&mut core, &mut cur_id, "1,200");
        assert_eq!(COMMITS.with(|c| c.borrow().clone()), vec![1200.0]);
        assert!(
            VISIBLE
                .with(|s| s.borrow().clone())
                .iter()
                .all(|(_, st)| *st == nsh_base::ToastTransitionStatus::Ending)
        );
    }

    #[test]
    fn dynamic_wrapped_invalid_num_input_preserves_owner_and_updates_border() {
        thread_local! {
            static OUTER_RUNS: Cell<usize> = const { Cell::new(0) };
            static COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
        }
        OUTER_RUNS.with(|c| c.set(0));
        COMMITS.with(|c| c.borrow_mut().clear());

        #[component]
        fn DynamicGuardedField(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = crate::ui::state::StudioCtx::new_headless(json!({}), false);
            let gate = signal(10.0_f64);
            let _ = ctx;
            dynamic(move || {
                OUTER_RUNS.with(|c| c.set(c.get() + 1));
                num_input_box(
                    Some(gate.get()),
                    "deg",
                    Some(0.0),
                    true,
                    Some(2000.0),
                    false,
                    |n| {
                        COMMITS.with(|c| c.borrow_mut().push(n));
                    },
                )
            })
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<DynamicGuardedField>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        assert_eq!(OUTER_RUNS.with(|c| c.get()), 1);
        let mut cur_id = mounted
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

        for bad in ["abc", "100 Hz", "0"] {
            core.component_event(
                cur_id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: bad.to_owned(),
                    count: 1,
                },
            );
            core.commit();
            core.component_event(
                cur_id,
                EventKind::SubmitEditing,
                &EventPayload::Text {
                    text: bad.to_owned(),
                    count: 1,
                },
            );
            let batch = core
                .commit()
                .expect("remount reverted input on invalid submit");
            assert_eq!(
                OUTER_RUNS.with(|c| c.get()),
                1,
                "invalid_sig must not re-run enclosing dynamic region"
            );
            cur_id = batch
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
        }

        core.component_event(
            cur_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "45".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            cur_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "45".to_owned(),
                count: 1,
            },
        );
        core.commit();
        assert_eq!(OUTER_RUNS.with(|c| c.get()), 1);
        assert_eq!(COMMITS.with(|c| c.borrow().clone()), vec![45.0]);
    }
}
