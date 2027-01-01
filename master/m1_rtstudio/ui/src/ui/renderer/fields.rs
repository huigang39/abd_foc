use super::*;
use crate::ui::state::PendingUnsavedAction;

pub(super) fn render_segmented_tabs_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let val_path = block["valuePath"].as_str().unwrap_or("").to_owned();
    let variant = block["variant"].as_str().unwrap_or("tabs");
    let fill = block["fill"].as_bool().unwrap_or(true);
    let compact = block["compact"].as_bool().unwrap_or(false);
    let opts = block["options"].as_array().cloned().unwrap_or_default();
    let on_change = block["onChange"].clone();
    let needs_fast = path_needs_fast_link(&val_path);

    let c_cur = ctx.clone();
    let cur_memo = computed(move || {
        with_tracked_data(&c_cur, needs_fast, false, |dc| {
            value_to_plain_str(dc.resolve_ref(&val_path))
        })
    });
    let c_act = ctx.clone();
    let on_sel = move |next: String| {
        c_act.execute_action(&on_change, json!(next), None);
    };

    if variant == "underline" {
        let pairs: Vec<_> = opts
            .iter()
            .filter_map(|o| Some((o["value"].as_str()?, o["label"].as_str()?)))
            .collect();
        underline_tabs_bar_reactive(move || cur_memo.get(), &pairs, fill, on_sel)
    } else {
        let items = opts
            .iter()
            .filter_map(|o| {
                Some(crate::ui::widgets::Segment::new(
                    o["value"].as_str()?,
                    o["label"].as_str()?,
                    o["icon"]
                        .as_str()
                        .or_else(|| crate::ui::theme::tab_icon(o["value"].as_str()?)),
                    o["disabled"] == true,
                ))
            })
            .collect();
        crate::ui::widgets::segment_tabs(
            move || cur_memo.get(),
            items,
            compact,
            fill,
            variant == "choice",
            on_sel,
        )
    }
}

fn clean_scaled_float(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    format!("{value:.12e}").parse::<f64>().unwrap_or(value)
}

pub(super) fn render_field_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let raw_lbl = block["label"].as_str().unwrap_or("").to_owned();
    let (control_kind, val_path, opts_path) = if block["projectPicker"] == true {
        (
            "project_picker".to_owned(),
            "$code/projectPath".to_owned(),
            Some("$code/presets/projectChoices".to_owned()),
        )
    } else {
        (
            block["control"].as_str().unwrap_or("text").to_owned(),
            block["valuePath"].as_str().unwrap_or("").to_owned(),
            block["optionsPath"].as_str().map(str::to_owned),
        )
    };
    let inline_opts = block["options"].as_array().cloned();
    let unit = block["unit"].as_str().unwrap_or("").to_owned();
    let display_scale = block["displayScale"]
        .as_f64()
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0);
    let min = block["min"].as_f64();
    let excl = block["exclusiveMin"].as_bool().unwrap_or(false);
    let max = block["max"].as_f64();
    let max_w = block["maxWidth"].as_f64().unwrap_or(0.0) as f32;
    let monospace = block["monospace"] == true;
    let readonly = block["readonly"].as_bool().unwrap_or(false);
    let dis_when = block.get("disabledWhen").filter(|v| !v.is_null()).cloned();
    let placeholder = block["placeholder"].as_str().unwrap_or("-").to_owned();
    let empty_placeholder = block["emptyPlaceholder"].as_str().map(str::to_owned);
    let on_change = block["onChange"].clone();
    let on_click = block["onClick"].clone();
    let btn_lbl_tpl = block["buttonLabel"].as_str().unwrap_or("").to_owned();
    let btn_icon = block["icon"]
        .as_str()
        .or_else(|| block["buttonIcon"].as_str())
        .map(str::to_owned);
    let btn_tone = parse_btn_tone(block["tone"].as_str());
    let trailing = block["trailingAction"].clone();
    let span_path = block["spanPath"].as_str().map(str::to_owned);
    let def_span = block["defaultSpan"].as_f64().unwrap_or(20.0);
    let bare_control = block["bareControl"].as_bool() == Some(true);
    let inline = block["inline"] == true;

    if control_kind == "slider_number" {
        let clamp_init = move |mut v: f64| -> f64 {
            if let Some(lo) = min {
                v = v.max(lo);
            }
            if let Some(hi) = max {
                v = v.min(hi);
            }
            v
        };
        let init_v =
            clamp_init(ctx.with_data_untracked(|dc| dc.resolve(&val_path).as_f64().unwrap_or(0.0)));
        let val_sig = signal(init_v);
        let interacting_sig = signal(false);
        let disposed = Rc::new(std::cell::Cell::new(false));
        {
            let disposed = Rc::clone(&disposed);
            cleanup(move || disposed.set(true));
        }
        let in_flight = Rc::new(std::cell::Cell::new(false));
        let pending_val = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_sent = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_commit_ts = Rc::new(RefCell::new(None::<Instant>));
        let last_ext = Rc::new(RefCell::new(init_v));

        {
            let c_sync = ctx.clone();
            let vp_sync = val_path.clone();
            let last_ext = Rc::clone(&last_ext);
            let inf_sync = Rc::clone(&in_flight);
            let sent_sync = Rc::clone(&last_sent);
            let ts_sync = Rc::clone(&last_commit_ts);
            effect(move || {
                let raw_ext = with_tracked_data(&c_sync, true, false, |dc| {
                    dc.resolve(&vp_sync).as_f64().unwrap_or(0.0)
                });
                let ext_v = clamp_init(raw_ext);
                let mut prev = last_ext.borrow_mut();
                if (ext_v - *prev).abs() > 1e-9 {
                    *prev = ext_v;
                    if interacting_sig.get_untracked() || inf_sync.get() {
                        return;
                    }
                    let within_cooldown = ts_sync
                        .borrow()
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(380));
                    let is_own_echo = sent_sync.get().is_some_and(|s| (s - ext_v).abs() < 1e-6);
                    if is_own_echo {
                        return;
                    }
                    let is_external_zero_reset =
                        ext_v.abs() < 1e-9 && sent_sync.get().is_some_and(|s| s.abs() > 1e-6);
                    if within_cooldown && !is_external_zero_reset {
                        return;
                    }
                    if (val_sig.get_untracked() - ext_v).abs() > 1e-9 {
                        sent_sync.set(None);
                        val_sig.set(ext_v);
                    }
                }
            });
        }

        let c_span = ctx.clone();
        let sp_opt = span_path;
        let span_memo = computed(move || {
            with_tracked_data(&c_span, false, false, |dc| {
                sp_opt
                    .as_ref()
                    .and_then(|sp| dc.resolve(sp).as_f64())
                    .unwrap_or(def_span)
                    .abs()
                    .max(1.0)
            })
        });

        let c_unit = ctx.clone();
        let explicit_unit = unit;
        let unit_memo = computed(move || {
            if !explicit_unit.is_empty() {
                return explicit_unit.clone();
            }
            with_tracked_data(&c_unit, true, false, |dc| {
                dc.resolve("$link/targetUnit")
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            })
        });

        let c_act = ctx.clone();
        let act = on_change;
        let commit_on_release = block["commitOnRelease"].as_bool().unwrap_or_else(|| {
            act["action"].as_str() == Some("invoke")
                && act["method"].as_str() == Some("device.configure")
        });

        let default_max = block["defaultMax"].as_f64();
        let slider_h = if min.is_some() && (max.is_some() || default_max.is_some()) {
            30.0
        } else {
            36.0
        };
        let dis_slider_memo = {
            let c_dis = ctx.clone();
            let dw = dis_when.clone();
            let tf = dw
                .as_ref()
                .and_then(|d| d["path"].as_str())
                .is_some_and(path_needs_fast_link);
            computed(move || {
                readonly
                    || dw.as_ref().is_some_and(|cond| {
                        with_tracked_data(&c_dis, tf, false, |dc| dc.eval_when(cond))
                    })
            })
        };

        let trailing_obj = block
            .get("trailingAction")
            .filter(|v| v.is_object())
            .cloned();
        let c_trail = ctx.clone();
        let slider_row = dynamic(move || {
            let is_dis = dis_slider_memo.get();
            let c_act_in = c_act.clone();
            let act_in = act.clone();
            let vp_in = val_path.clone();
            let disp_in = Rc::clone(&disposed);
            let inf_in = Rc::clone(&in_flight);
            let pend_in = Rc::clone(&pending_val);
            let sent_in = Rc::clone(&last_sent);
            let ts_in = Rc::clone(&last_commit_ts);
            let ext_in = Rc::clone(&last_ext);
            let slider_ctrl = value_slider_box_with_commit_mode(
                val_sig,
                interacting_sig,
                span_memo,
                min,
                max,
                default_max,
                slider_h,
                is_dis,
                unit_memo,
                commit_on_release,
                move |v| {
                    *ts_in.borrow_mut() = Some(Instant::now());
                    sent_in.set(Some(v));
                    if act_in["action"].as_str() == Some("invoke")
                        && act_in["service"].as_str() == Some("rtlink")
                    {
                        pend_in.set(Some(v));
                        if inf_in.get() {
                            return;
                        }
                        inf_in.set(true);
                        let c_pump = c_act_in.clone();
                        let act_pump = act_in.clone();
                        let vp_pump = vp_in.clone();
                        let disp_pump = Rc::clone(&disp_in);
                        let inf_pump = Rc::clone(&inf_in);
                        let pend_pump = Rc::clone(&pend_in);
                        let sent_pump = Rc::clone(&sent_in);
                        let ts_pump = Rc::clone(&ts_in);
                        let ext_pump = Rc::clone(&ext_in);
                        c_act_in.spawn_task(async move {
                            while let Some(next_v) = pend_pump.take() {
                                sent_pump.set(Some(next_v));
                                *ts_pump.borrow_mut() = Some(Instant::now());
                                let method = act_pump["method"]
                                    .as_str()
                                    .unwrap_or("pdo.write")
                                    .to_owned();
                                let params = c_pump.with_data_untracked(|dc| {
                                    dc.materialize_params(&act_pump["params"], &json!(next_v), None)
                                });
                                let still_scrubbing =
                                    !disp_pump.get() && interacting_sig.get_untracked();
                                let orch = std::sync::Arc::clone(&c_pump.orch);
                                let res = nsh_core::element::blocking(move || {
                                    let out = orch.call("rtlink", &method, params);
                                    if still_scrubbing {
                                        std::thread::sleep(Duration::from_millis(13));
                                    }
                                    out
                                })
                                .await;
                                match res {
                                    Ok(Ok(payload)) if pend_pump.get().is_none() => {
                                        c_pump.apply_rtlink_payload(payload, None);
                                        if commit_on_release
                                            && !disp_pump.get()
                                            && !interacting_sig.get_untracked()
                                        {
                                            let confirmed =
                                                clamp_init(c_pump.with_data_untracked(|dc| {
                                                    dc.resolve(&vp_pump).as_f64().unwrap_or(next_v)
                                                }));
                                            *ext_pump.borrow_mut() = confirmed;
                                            sent_pump.set(Some(confirmed));
                                            val_sig.try_set(confirmed);
                                        }
                                    }
                                    Ok(Ok(_)) => (),
                                    Ok(Err(e)) => {
                                        pend_pump.set(None);
                                        sent_pump.set(None);
                                        val_sig.try_set(*ext_pump.borrow());
                                        c_pump.push_toast("danger", "参数更新失败", e);
                                        break;
                                    }
                                    Err(_) => {
                                        pend_pump.set(None);
                                        sent_pump.set(None);
                                        val_sig.try_set(*ext_pump.borrow());
                                        c_pump.push_toast(
                                            "danger",
                                            "参数更新失败",
                                            "通信任务异常退出",
                                        );
                                        break;
                                    }
                                }
                            }
                            inf_pump.set(false);
                        });
                    } else {
                        c_act_in.execute_action(&act_in, json!(v), None);
                    }
                },
            );
            if let Some(ref tr_spec) = trailing_obj {
                let mut tr_eff = tr_spec.clone();
                if is_dis
                    && tr_eff.get("disabledWhen").is_none()
                    && let Some(ref dw_c) = dis_when
                {
                    tr_eff["disabledWhen"] = dw_c.clone();
                }
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .child(view().flex_1().min_w(px(0.0)).child(slider_ctrl))
                    .child(render_button_spec_opts(&c_trail, &tr_eff, false, false))
                    .into_element()
            } else {
                slider_ctrl
            }
        })
        .into_element();
        if raw_lbl.is_empty() {
            return slider_row;
        }
        return view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text(raw_lbl)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(slider_row)
            .into_element();
    }

    let track_dis_fast = dis_when
        .as_ref()
        .and_then(|d| d["path"].as_str())
        .is_some_and(path_needs_fast_link);

    if control_kind == "multiselect" {
        let c_sel = ctx.clone();
        let vp_sel = val_path.clone();
        let init_vec = ctx.with_data_untracked(|dc| {
            if vp_sel.is_empty() {
                Vec::new()
            } else {
                dc.rows(&vp_sel).to_vec()
            }
        });
        let sel_sig = signal(init_vec);
        let backend_sel = computed(move || {
            with_tracked_data(&c_sel, false, false, |dc| {
                if vp_sel.is_empty() {
                    Vec::new()
                } else {
                    dc.rows(&vp_sel).to_vec()
                }
            })
        });
        effect(move || {
            let next = backend_sel.get();
            if sel_sig.get_untracked() != next {
                sel_sig.set(next);
            }
        });

        let c_opts = ctx.clone();
        let opts_memo = computed(move || {
            with_tracked_data(&c_opts, false, false, |dc| {
                if let Some(ref op) = opts_path {
                    dc.rows(op).to_vec()
                } else {
                    inline_opts.clone().unwrap_or_default()
                }
            })
        });
        let c_lbl = ctx.clone();
        let raw_lbl_memo = raw_lbl.clone();
        let lbl_memo = computed(move || {
            with_tracked_data(&c_lbl, false, false, |dc| dc.interpolate(&raw_lbl_memo))
        });

        let c = ctx.clone();
        return dynamic(move || {
            let opts = opts_memo.get();
            let lbl = lbl_memo.get();
            let c_act = c.clone();
            let act_chg = on_change.clone();
            let mut inner_ctrl = multi_chip_selector_reactive(sel_sig, &opts, move |next| {
                c_act.execute_action(&act_chg, Value::Array(next), None);
            });
            if trailing.is_object() {
                inner_ctrl = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .child(view().flex_1().min_w(px(0.0)).child(inner_ctrl))
                    .child(render_button_spec(&c, &trailing))
                    .into_element();
            }
            if raw_lbl.is_empty() && bare_control {
                return inner_ctrl;
            }
            field_cell(lbl, "", None, inner_ctrl)
        })
        .into_element();
    }

    #[derive(Clone, PartialEq)]
    struct FieldViewSlice {
        eff_readonly: bool,
        lbl: String,
        cur_val: Value,
        opts: Vec<Value>,
        btn_txt: String,
        btn_tip: Option<String>,
    }

    let rejection =
        (control_kind == "text" && on_change["method"] == "project.mutate").then(|| {
            let history = ctx.notifications;
            let key = StudioCtx::configuration_key(&on_change["params"]);
            computed(move || {
                history.with(|items| {
                    items
                        .iter()
                        .find(|n| n.key.as_ref() == Some(&key) && n.is_error())
                        .map(|n| n.created_at)
                })
            })
        });
    let has_dynamic_opts = opts_path.is_some();
    let keep_dropdown = control_kind == "dropdown"
        || opts_path
            .as_deref()
            .is_some_and(|p| p.starts_with("$link/connection/"));
    let static_binary_opts = if control_kind == "select" && !has_dynamic_opts && !readonly {
        let filtered = filter_selectable_options(inline_opts.as_deref().unwrap_or(&[]));
        binary_choice_eligible(&filtered, max_w).then_some(filtered)
    } else {
        None
    };
    if matches!(control_kind.as_str(), "switch" | "boolean") || static_binary_opts.is_some() {
        let c_ro = ctx.clone();
        let dis_ro = dis_when.clone();
        let eff_ro = computed(move || {
            readonly
                || dis_ro.as_ref().is_some_and(|cond| {
                    with_tracked_data(&c_ro, track_dis_fast, false, |dc| dc.eval_when(cond))
                })
        });
        let c_val = ctx.clone();
        let vp_val = val_path.clone();
        let cur_memo = computed(move || {
            if let Some(rejection) = rejection.as_ref() {
                let _ = rejection.get();
            }
            if vp_val.is_empty() {
                Value::Null
            } else {
                with_tracked_data(&c_val, track_dis_fast, false, |dc| dc.resolve(&vp_val))
            }
        });
        let c_act = ctx.clone();
        let act_chg = on_change.clone();
        let mut inner_ctrl = if let Some(opts) = static_binary_opts {
            binary_choice_select_reactive(
                move || cur_memo.get(),
                &opts,
                max_w,
                move || eff_ro.get(),
                move |v| {
                    if !eff_ro.get_untracked() {
                        c_act.execute_action(&act_chg, v, None);
                    }
                },
            )
        } else {
            let bool_max_w = if bare_control {
                max_w
            } else if max_w > 0.0 {
                max_w.min(120.0)
            } else {
                120.0
            };
            enable_select_reactive(
                move || cur_memo.get().as_bool().unwrap_or(false),
                bool_max_w,
                move || eff_ro.get(),
                move |b| {
                    if !eff_ro.get_untracked() {
                        c_act.execute_action(&act_chg, json!(b), None);
                    }
                },
            )
        };
        if trailing.is_object() {
            inner_ctrl = view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(view().flex_1().min_w(px(0.0)).child(inner_ctrl))
                .child(render_button_spec(ctx, &trailing))
                .into_element();
        }
        if raw_lbl.is_empty() && bare_control {
            return inner_ctrl;
        }
        let c_lbl = ctx.clone();
        let raw_lbl_c = raw_lbl.clone();
        let lbl_memo = computed(move || {
            if raw_lbl_c.contains("{{") {
                with_tracked_data(&c_lbl, false, false, |dc| dc.interpolate(&raw_lbl_c))
            } else {
                raw_lbl_c.clone()
            }
        });
        if inline {
            return view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_3()
                .child(
                    text(move || lbl_memo.get())
                        .w(px(74.))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(inner_ctrl),
                )
                .into_element();
        }
        return view()
            .flex()
            .flex_col()
            .gap_1()
            .min_w(px(170.0))
            .flex_1()
            .when(!raw_lbl.is_empty(), |col| {
                col.child(
                    text(move || lbl_memo.get())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
            })
            .child(inner_ctrl)
            .into_element();
    }

    let c_slice = ctx.clone();
    let raw_lbl_slice = raw_lbl.clone();
    let is_btn = control_kind == "button";
    let slice_memo = computed(move || {
        with_tracked_data(&c_slice, track_dis_fast, false, |dc| {
            let eff_readonly = readonly || dis_when.as_ref().is_some_and(|cond| dc.eval_when(cond));
            let lbl = dc.interpolate(&raw_lbl_slice);
            let cur_val = if val_path.is_empty() {
                Value::Null
            } else {
                dc.resolve(&val_path)
            };
            let opts: Vec<Value> = if let Some(ref op) = opts_path {
                dc.rows(op).to_vec()
            } else {
                inline_opts.clone().unwrap_or_default()
            };
            let (btn_txt, btn_tip) = if is_btn {
                button_field_display(&cur_val, || dc.interpolate(&btn_lbl_tpl))
            } else {
                (String::new(), None)
            };
            FieldViewSlice {
                eff_readonly,
                lbl,
                cur_val,
                opts,
                btn_txt,
                btn_tip,
            }
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        if let Some(rejection) = rejection.as_ref() {
            let _ = rejection.get();
        }
        let FieldViewSlice {
            eff_readonly,
            lbl,
            cur_val,
            opts,
            btn_txt,
            btn_tip,
        } = slice_memo.get();

        let c_act = c.clone();
        let act_chg = on_change.clone();
        let act_clk = on_click.clone();

        let mut inner_ctrl = match control_kind.as_str() {
            "project_picker" => {
                let selected = opts
                    .iter()
                    .find(|row| row["value"] == cur_val)
                    .map(|row| &row["value"])
                    .unwrap_or(&Value::Null);
                if opts.is_empty() {
                    crate::ui::widgets::readonly_dropdown(selected, &[], "暂无可打开的工程", max_w)
                } else {
                    crate::ui::widgets::dropdown_with_commit(
                        selected,
                        &opts,
                        &placeholder,
                        max_w,
                        false,
                        move |path| {
                            let state = c_act.code_state.get_untracked();
                            if path == state["projectPath"] || eff_readonly {
                                return;
                            }
                            let Some(path_str) = path.as_str() else {
                                return;
                            };
                            c_act.confirm_or_run_unsaved_action(PendingUnsavedAction::OpenPath(
                                std::path::PathBuf::from(path_str),
                            ));
                        },
                    )
                }
            }
            "button" => view()
                .flex()
                .flex_row()
                .w_full()
                .min_w(px(0.0))
                .when(max_w > 0.0, |s| s.max_w(px(max_w)))
                .child(action_btn_flex_with_tooltip(
                    btn_txt,
                    btn_icon.as_deref(),
                    btn_tone,
                    eff_readonly,
                    btn_tip.as_deref(),
                    move || {
                        c_act.execute_action(&act_clk, Value::Null, None);
                    },
                ))
                .into_element(),
            "switch" | "boolean" => enable_select(
                cur_val.as_bool().unwrap_or(false),
                if bare_control {
                    max_w
                } else if max_w > 0.0 {
                    max_w.min(120.0)
                } else {
                    120.0
                },
                eff_readonly,
                move |b| {
                    if !eff_readonly {
                        c_act.execute_action(&act_chg, json!(b), None);
                    }
                },
            ),
            "dropdown" if opts.is_empty() => crate::ui::widgets::readonly_dropdown(
                &Value::Null,
                &[],
                empty_placeholder.as_deref().unwrap_or(&placeholder),
                max_w,
            ),
            "select" if readonly => {
                let label = opts
                    .iter()
                    .find(|o| o["value"] == cur_val)
                    .and_then(|o| o["label"].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| value_to_plain_str(&cur_val));
                view()
                    .w_full()
                    .when(max_w > 0.0, |s| s.max_w(px(max_w)))
                    .child(text_input_box(&label, &placeholder, true, |_| {}))
                    .into_element()
            }
            "select" | "dropdown" => {
                if !keep_dropdown {
                    choice_or_dropdown_select(
                        &cur_val,
                        &opts,
                        &placeholder,
                        max_w,
                        eff_readonly,
                        move |v| {
                            c_act.execute_action(&act_chg, v, None);
                        },
                    )
                } else if eff_readonly {
                    let cur_str = value_to_plain_str(&cur_val);
                    crate::ui::widgets::readonly_dropdown(
                        &cur_val,
                        &opts,
                        if cur_str.is_empty() {
                            &placeholder
                        } else {
                            &cur_str
                        },
                        max_w,
                    )
                } else {
                    dropdown_select(&cur_val, &opts, &placeholder, max_w, move |v| {
                        c_act.execute_action(&act_chg, v, None);
                    })
                }
            }
            "number" | "integer" if eff_readonly && cur_val.is_null() => {
                text_input_box(&placeholder, "", true, |_| {}).into_element()
            }
            "number" | "integer" => num_input_box(
                cur_val.as_f64().map(|v| {
                    if display_scale == 1.0 {
                        v
                    } else {
                        clean_scaled_float(v * display_scale)
                    }
                }),
                &unit,
                min,
                excl,
                max,
                eff_readonly,
                move |n| {
                    let stored = if display_scale == 1.0 {
                        n
                    } else {
                        clean_scaled_float(n / display_scale)
                    };
                    c_act.execute_action(&act_chg, json!(stored), None);
                },
            ),
            _ => text_input_box(&value_to_plain_str(&cur_val), "", eff_readonly, move |s| {
                if !eff_readonly {
                    c_act.execute_action(&act_chg, json!(s), None);
                }
            })
            .when(monospace, |s| s.font_family(pal::FONT_MONO))
            .when(max_w > 0.0, |s| s.max_w(px(max_w)))
            .into_element(),
        };

        if trailing.is_object() {
            inner_ctrl = view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(view().flex_1().min_w(px(0.0)).child(inner_ctrl))
                .child(render_button_spec(&c, &trailing))
                .into_element();
        }

        if raw_lbl.is_empty() && bare_control {
            return inner_ctrl;
        }
        if inline {
            return view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_3()
                .child(
                    text(lbl)
                        .w(px(74.))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(inner_ctrl),
                )
                .into_element();
        }
        field_cell(lbl, "", None, inner_ctrl)
    })
    .into_element()
}

fn button_field_display(
    cur_val: &Value,
    fallback: impl FnOnce() -> String,
) -> (String, Option<String>) {
    let picked_path = cur_val.as_str().map(str::trim).filter(|s| !s.is_empty());
    let picked_name = picked_path
        .and_then(|s| std::path::Path::new(s).file_name())
        .and_then(|n| n.to_str())
        .map(str::to_owned);
    match (picked_path, picked_name) {
        (Some(full), Some(name)) => (name, Some(full.to_owned())),
        _ => (fallback(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_field_shows_file_name_and_keeps_full_path_tooltip() {
        let full = "/projects/NEO_100P/build/slave.hex";
        let (label, tip) = button_field_display(&json!(full), || "选择固件...".into());
        assert_eq!(label, "slave.hex");
        assert_eq!(tip.as_deref(), Some(full));

        let (empty_label, empty_tip) = button_field_display(&json!(""), || "选择固件...".into());
        assert_eq!(empty_label, "选择固件...");
        assert_eq!(empty_tip, None);
    }

    #[test]
    fn slider_number_text_submit_persists_rtlink_configure_across_edit_exit() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId,
            PointerType, ROOT_ID, TouchEvent, TouchPhase, TouchPoint, element::Root,
        };

        crate::install();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let orch =
            std::sync::Arc::new(crate::ui::cli_client::CliOrchestrator::for_test(None, None));

        let initial = orch
            .call("rtlink", "device.configure", json!({"sampleHz": 5000.0}))
            .unwrap();
        assert_eq!(initial["connection"]["sampleHz"], 5000.0);

        thread_local! {
            static SAMPLE_HZ: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
            static HARNESS_ORCH: RefCell<Option<std::sync::Arc<crate::ui::cli_client::CliOrchestrator>>> =
                const { RefCell::new(None) };
            static HARNESS_INIT: RefCell<Value> = const { RefCell::new(Value::Null) };
        }
        SAMPLE_HZ.with(|c| c.set(0.0));
        HARNESS_ORCH.with(|slot| *slot.borrow_mut() = Some(std::sync::Arc::clone(&orch)));
        HARNESS_INIT.with(|slot| *slot.borrow_mut() = initial);

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct SliderFieldHarnessProps {}

        #[component]
        fn SliderFieldHarness(
            _props: SliderFieldHarnessProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let mut ctx = StudioCtx::new_headless(doc, true);
            ctx.orch = HARNESS_ORCH.with(|slot| slot.borrow().clone().unwrap());
            let init_state = HARNESS_INIT.with(|slot| slot.borrow().clone());
            ctx.apply_rtlink_payload(init_state, None);
            let ctx_eff = ctx.clone();
            effect(move || {
                let hz = ctx_eff.link_full.get()["connection"]["sampleHz"]
                    .as_f64()
                    .unwrap_or(0.0);
                SAMPLE_HZ.with(|c| c.set(hz));
            });

            let spec = json!({
                "kind": "field",
                "control": "slider_number",
                "label": "周期频率",
                "valuePath": "$link/connection/sampleHz",
                "unit": "Hz",
                "min": 10,
                "max": 10000,
                "onChange": {
                    "action": "invoke",
                    "service": "rtlink",
                    "method": "device.configure",
                    "params": {
                        "sampleHz": "$value"
                    }
                }
            });
            view()
                .w(px(360.0))
                .p_2()
                .child(render_field_block(&ctx, &spec))
        }

        let flush = |core: &mut Core<ApproxTextEngine>, batches: &mut Vec<MountBatch>| {
            let mut events = Vec::new();
            for _ in 0..8 {
                core.run_component_tasks();
                core.take_events(&mut events);
                if events.is_empty() {
                    if let Some(b) = core.commit() {
                        batches.push(b);
                    }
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

        let find_input = |batches: &[MountBatch]| -> Option<NodeId> {
            batches.iter().rev().find_map(|batch| {
                batch.items.iter().rev().find_map(|item| match item {
                    MountItem::Input { id, .. } => Some(*id),
                    _ => None,
                })
            })
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(160.0)));
        core.set_task_runtime(rt.handle().clone());
        core.mount_root(&Root::new::<SliderFieldHarness>(
            SliderFieldHarnessProps::default,
        ));
        let mut batches = Vec::new();
        if let Some(b) = core.commit() {
            batches.push(b);
        }
        flush(&mut core, &mut batches);

        let submit_value = |core: &mut Core<ApproxTextEngine>,
                            batches: &mut Vec<MountBatch>,
                            raw_txt: &str,
                            expected_hz: f64,
                            ts_base: f64| {
            let drag_id = find_test_id(batches, "value-slider-drag").expect("slider drag");
            let outer_id = find_parent(batches, drag_id).expect("slider outer");
            for (phase, ts) in [
                (TouchPhase::Start, ts_base),
                (TouchPhase::End, ts_base + 5.0),
            ] {
                let pt = TouchPoint {
                    id: 1,
                    target: drag_id,
                    path: vec![drag_id, outer_id, ROOT_ID],
                    page: Point::new(px(80.0), px(40.0)),
                    location: Point::new(px(80.0), px(40.0)),
                    changed: true,
                    pointer_type: PointerType::Mouse,
                    pressure: if phase == TouchPhase::End { 0.0 } else { 0.5 },
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    coalesced: Vec::new(),
                    eraser: false,
                    barrel: false,
                };
                core.component_event(
                    ROOT_ID,
                    EventKind::Touch,
                    &EventPayload::Touch(Box::new(TouchEvent {
                        phase,
                        timestamp: ts,
                        points: vec![pt],
                        activated: None,
                        modifiers: Default::default(),
                    })),
                );
                if let Some(b) = core.commit() {
                    batches.push(b);
                }
                flush(core, batches);
            }

            let input_id = find_input(batches).expect("slider input mounted");
            core.component_event(
                input_id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: raw_txt.to_owned(),
                    count: 1,
                },
            );
            if let Some(b) = core.commit() {
                batches.push(b);
            }
            core.component_event(
                input_id,
                EventKind::SubmitEditing,
                &EventPayload::Text {
                    text: raw_txt.to_owned(),
                    count: 1,
                },
            );
            if let Some(b) = core.commit() {
                batches.push(b);
            }

            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                flush(core, batches);
                let cur = SAMPLE_HZ.with(|c| c.get());
                if (cur - expected_hz).abs() < 1e-6 {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "sampleHz did not update to {expected_hz}, got {cur}"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };

        assert_eq!(SAMPLE_HZ.with(|c| c.get()), 5000.0);
        submit_value(&mut core, &mut batches, "1000", 1000.0, 10.0);
        let queried_1 = orch.call("rtlink", "device.query", json!({})).unwrap();
        assert_eq!(queried_1["connection"]["sampleHz"], 1000.0);

        submit_value(&mut core, &mut batches, "2500", 2500.0, 50.0);
        let queried_2 = orch.call("rtlink", "device.query", json!({})).unwrap();
        assert_eq!(queried_2["connection"]["sampleHz"], 2500.0);

        HARNESS_ORCH.with(|slot| *slot.borrow_mut() = None);
        orch.shutdown();
    }
}
