use super::*;

#[derive(Clone, Copy)]
pub(super) struct ScopeToolbar {
    pub is_history: bool,
    pub resume_after_measurement: Signal<bool>,
    pub controls: ChannelControls,
    pub win_s_sig: Signal<f64>,
    pub view_mode_sig: Signal<ScopeViewMode>,
    pub trig_edge_sig: Signal<String>,
    pub trig_lvl_sig: Signal<f64>,
    pub show_fft_sig: Signal<bool>,
    pub fft_points: Signal<usize>,
    pub paused_sig: Signal<bool>,
    pub frozen_t_sig: Signal<Option<f64>>,
    pub local_min_t_sig: Signal<Option<f64>>,
    pub show_cursors_sig: Signal<bool>,
    pub cursor_a_sig: Signal<Option<f64>>,
    pub cursor_b_sig: Signal<Option<f64>>,
    pub next_cursor_b: Signal<bool>,
    pub show_channels: Signal<bool>,
    pub frozen_samples: Memo<Option<Rc<ScopeSampleBuffer>>>,
    pub time_plot_memo: Memo<(Rc<ScopePlot>, Option<Value>, std::ops::Range<usize>)>,
}

impl ScopeToolbar {
    pub(super) fn render(
        self,
        ctx: &StudioCtx,
        source_buf: &Rc<RefCell<ScopeSampleBuffer>>,
        history: Option<Rc<crate::ui::state::HistoryScopeData>>,
        pane_controls: AnyElement,
    ) -> AnyElement {
        let Self {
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
            local_min_t_sig: _,
            resume_after_measurement,
            show_cursors_sig,
            cursor_a_sig,
            cursor_b_sig,
            next_cursor_b,
            show_channels,
            frozen_samples,
            time_plot_memo,
        } = self;
        let ChannelControls {
            scale_mode_sig,
            trig_mode_sig,
            trig_ch_sig,
            channel_defs_memo,
            style_pop_ch,
            add_ch_pop_open,
            ..
        } = controls;
        let scope_buf_rc = source_buf;
        let link_full_sig = ctx.link_full;
        let win_interacting = signal(false);
        let options_open = signal(false);
        let sample_hz_sig = signal(
            ctx.link_full.get_untracked()["connection"]["sampleHz"]
                .as_f64()
                .unwrap_or(1000.0)
                .clamp(10.0, 50_000.0),
        );
        let sample_interacting = signal(false);
        if !is_history {
            let lf_hz = link_full_sig;
            effect(move || {
                let ext = lf_hz.get()["connection"]["sampleHz"]
                    .as_f64()
                    .unwrap_or(1000.0)
                    .clamp(10.0, 50_000.0);
                if !sample_interacting.get_untracked()
                    && (sample_hz_sig.get_untracked() - ext).abs() > 1e-6
                {
                    sample_hz_sig.set(ext);
                }
            });
        }
        let sample_span_memo = computed(move || 30_000.0_f64);
        let sample_unit_memo = computed(move || "Hz".to_owned());
        let win_span_memo = computed(move || 10.0_f64);
        let win_unit_memo = computed(move || "s".to_owned());
        let set_hz = live_parameter(ctx.clone(), "device.configure", "sampleHz");
        let c_csv_cb = ctx.clone();
        let c_cur_toast = ctx.clone();
        let labels = ctx.scope_value_labels;
        let position_ctx = ctx.clone();
        let position_view = ctx.position_view;
        let display = ctx.clone();
        let label_shortcut = ctx.clone();
        let b50 = Rc::clone(scope_buf_rc);
        let bpause = Rc::clone(scope_buf_rc);
        let bclr = Rc::clone(scope_buf_rc);
        let bfit = Rc::clone(scope_buf_rc);
        let history_csv_target = history.as_ref().and_then(|h| {
            let dir = h.unit_dir.clone()?;
            if let Some(sid) = h.session_id {
                Some((dir, "--session", sid))
            } else {
                h.calibration_id.map(|cid| (dir, "--calibration", cid))
            }
        });
        let settings = popover()
            .open(move || options_open.get())
            .placement(Placement::Bottom)
            .align(Align::Start)
            .offset(px(5.0))
            .on_open_change(move |ev: &PopoverEvent| {
                if let PopoverEvent::OpenChange(next, _) = ev {
                    options_open.set(*next);
                }
            })
            .trigger(
                view()
                    .focusable(true)
                    .role(AccessibilityRole::Button)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .h(px(26.0))
                    .px_2()
                    .rounded(px(6.0))
                    .cursor(Cursor::Pointer)
                    .bg(pal::RAISED_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .child(icon_svg("sliders", 13.0).text_color(pal::TEXT_SECONDARY))
                    .child(dynamic(move || {
                        let label = if is_history {
                            let scale = match scale_mode_sig.get().as_str() {
                                "single" => "单轴",
                                "normalized" => "归一化",
                                _ => "双轴",
                            };
                            if trig_mode_sig.get() == "normal" {
                                format!("{scale} · 边沿")
                            } else {
                                scale.to_owned()
                            }
                        } else {
                            let mode = match trig_mode_sig.get().as_str() {
                                "normal" => "边沿",
                                "single" => "单次",
                                _ => "连续",
                            };
                            format!("{} Hz · {mode}", sample_hz_sig.get().round())
                        };
                        text(label)
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .into_element()
                    }))
                    .child(icon_svg("chevron-down", 11.0).text_color(pal::TEXT_MUTED)),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(px(286.0))
                    .gap_2()
                    .p_3()
                    .rounded(px(10.0))
                    .app_class("shadow-xl")
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .when(!is_history, |v| {
                        v.child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(text("采样频率").text_xs().text_color(pal::TEXT_SECONDARY))
                                .child(view().w(px(104.0)).child(
                                    value_slider_box_with_default_max(
                                        sample_hz_sig,
                                        sample_interacting,
                                        sample_span_memo,
                                        Some(10.0),
                                        Some(50_000.0),
                                        Some(30_000.0),
                                        26.0,
                                        sample_unit_memo,
                                        move |v| {
                                            set_hz(v.round().max(10.0));
                                        },
                                    ),
                                )),
                        )
                    })
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(text("纵轴").text_xs().text_color(pal::TEXT_SECONDARY))
                            .child(choice_bar_reactive(
                                move || scale_mode_sig.get(),
                                &[
                                    ("dual", "双轴"),
                                    ("normalized", "归一化"),
                                    ("single", "单轴"),
                                ],
                                true,
                                false,
                                move |m| scale_mode_sig.set(m),
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(
                                text("右侧数值标签")
                                    .text_xs()
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(choice_bar_reactive(
                                move || if labels.get() { "on" } else { "off" }.to_owned(),
                                &[("on", "开启"), ("off", "关闭")],
                                true,
                                false,
                                move |mode| display.set_scope_value_labels(mode == "on"),
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(text("触发模式").text_xs().text_color(pal::TEXT_SECONDARY))
                            .child(choice_bar_reactive(
                                move || trig_mode_sig.get(),
                                if is_history {
                                    &[("auto", "关闭"), ("normal", "边沿")][..]
                                } else {
                                    &[("auto", "连续"), ("normal", "边沿"), ("single", "单次")][..]
                                },
                                true,
                                false,
                                move |m| {
                                    if !is_history
                                        && paused_sig.get_untracked()
                                        && trig_mode_sig.get_untracked() == "single"
                                    {
                                        paused_sig.set(false);
                                        frozen_t_sig.set(None);
                                    }
                                    if !is_history && m == "single" {
                                        view_mode_sig.set(ScopeViewMode::Follow);
                                        paused_sig.set(false);
                                        frozen_t_sig.set(None);
                                    }
                                    if is_history && m == "normal" {
                                        view_mode_sig.set(ScopeViewMode::Follow);
                                    }
                                    trig_mode_sig.set(m);
                                },
                            )),
                    )
                    .child(dynamic(move || {
                        if trig_mode_sig.get() == "auto" {
                            return view().into_element();
                        }
                        let b50 = Rc::clone(&b50);
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap_2()
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_center()
                                    .child(text("触发源").text_xs().text_color(pal::TEXT_SECONDARY))
                                    .child(dynamic(move || {
                                        let defs = channel_defs_memo.get();
                                        let cur_ch = trig_ch_sig.get();
                                        let opts: Vec<Value> = defs
                                            .iter()
                                            .filter(|d| d["hidden"].as_bool() != Some(true))
                                            .filter_map(|d| {
                                                let id = d["id"].as_str()?;
                                                let lbl = d["label"].as_str().unwrap_or(id);
                                                Some(json!({"value": id, "label": lbl}))
                                            })
                                            .collect();
                                        dropdown_select(
                                            &json!(cur_ch),
                                            &opts,
                                            "触发源",
                                            126.0,
                                            move |v| {
                                                if let Some(ch) = v.as_str() {
                                                    trig_ch_sig.set(ch.to_owned());
                                                }
                                            },
                                        )
                                    }))
                                    .child(choice_bar_reactive(
                                        move || trig_edge_sig.get(),
                                        &[("rising", "↑"), ("falling", "↓")],
                                        true,
                                        false,
                                        move |e| trig_edge_sig.set(e),
                                    )),
                            )
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        text("触发电平").text_xs().text_color(pal::TEXT_SECONDARY),
                                    )
                                    .child(dynamic(move || {
                                        let lvl = trig_lvl_sig.get();
                                        view()
                                            .w(px(110.0))
                                            .child(num_input_box(
                                                Some(lvl),
                                                "",
                                                None,
                                                false,
                                                None,
                                                false,
                                                move |n| trig_lvl_sig.set(n),
                                            ))
                                            .into_element()
                                    }))
                                    .child(compact_btn("50%", false, move || {
                                        let snapshot = frozen_samples.get_untracked();
                                        let samples = b50.borrow();
                                        let b = snapshot.as_deref().unwrap_or(&samples);
                                        let tc = trig_ch_sig.get_untracked();
                                        if let Some(pos) = b.channels.iter().position(|c| c == &tc)
                                        {
                                            let col = DisplayColumn::new(
                                                pos + 1,
                                                &tc,
                                                &position_view.get_untracked(),
                                            );
                                            let take_n = b.rows.len().min(512);
                                            let mut lo = f64::INFINITY;
                                            let mut hi = f64::NEG_INFINITY;
                                            for r in b.rows.iter().rev().take(take_n) {
                                                if let Some(v) = col.read(r)
                                                    && v.is_finite()
                                                {
                                                    lo = lo.min(v);
                                                    hi = hi.max(v);
                                                }
                                            }
                                            if lo.is_finite() && hi.is_finite() {
                                                trig_lvl_sig.set(
                                                    ((lo + hi) * 0.5 * 1000.0).round() / 1000.0,
                                                );
                                            }
                                        }
                                    })),
                            )
                            .into_element()
                    })),
            );
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .w_full()
            .px_2()
            .flex_shrink_0()
            .py_1()
            .gap_1()
            .bg(pal::card_bg())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .min_w(px(0.))
                    .max_w(relative(1.))
                    .items_center()
                    .gap(px(3.0))
                    .when(!is_history, |bar| {
                        let bp = Rc::clone(&bpause);
                        bar.child(dynamic(move || {
                            let is_paused = paused_sig.get();
                            let bp = Rc::clone(&bp);
                            compact_icon_btn(
                                if is_paused { "play" } else { "pause" },
                                if is_paused {
                                    "恢复波形"
                                } else {
                                    "冻结波形"
                                },
                                is_paused,
                                move || {
                                    self.pause(&bp.borrow(), !is_paused);
                                },
                            )
                        }))
                    })
                    .child(view().w(px(88.0)).child(value_slider_box_with_default_max(
                        win_s_sig,
                        win_interacting,
                        win_span_memo,
                        Some(MIN_TIME_SPAN_S),
                        None,
                        None,
                        26.0,
                        win_unit_memo,
                        move |v| {
                            let span = v.max(MIN_TIME_SPAN_S);
                            win_s_sig.set(span);
                            if is_history {
                                let (doc, _, _) = time_plot_memo.get_untracked();
                                let (lo, hi) = doc.x_range();
                                let center = (lo + hi) * 0.5;
                                view_mode_sig.set(ScopeViewMode::Manual {
                                    x_min: center - span * 0.5,
                                    x_max: center + span * 0.5,
                                });
                            } else {
                                match view_mode_sig.get_untracked() {
                                    ScopeViewMode::Manual { x_min, x_max }
                                        if paused_sig.get_untracked() =>
                                    {
                                        let center = (x_min + x_max) * 0.5;
                                        view_mode_sig.set(ScopeViewMode::Manual {
                                            x_min: center - span * 0.5,
                                            x_max: center + span * 0.5,
                                        });
                                    }
                                    _ => {
                                        view_mode_sig.set(ScopeViewMode::Follow);
                                    }
                                }
                            }
                        },
                    )))
                    .child(if is_history {
                        let bf = Rc::clone(&bfit);
                        compact_btn("全览", false, move || {
                            let b = bf.borrow();
                            if let (Some(a), Some(z)) = (b.rows.front(), b.rows.back()) {
                                win_s_sig.set((z[0] - a[0]).max(MIN_TIME_SPAN_S));
                            }
                            view_mode_sig.set(ScopeViewMode::All);
                        })
                    } else {
                        choice_bar_reactive(
                            move || {
                                match view_mode_sig.get() {
                                    ScopeViewMode::Follow => "follow",
                                    ScopeViewMode::All => "all",
                                    _ => "",
                                }
                                .to_owned()
                            },
                            &[("follow", "跟随"), ("all", "全览")],
                            true,
                            false,
                            move |mode| {
                                view_mode_sig.set(if mode == "all" {
                                    ScopeViewMode::All
                                } else {
                                    ScopeViewMode::Follow
                                });
                            },
                        )
                    })
                    .child(settings)
                    .child(dynamic(move || {
                        let cur_on = show_cursors_sig.get();
                        let c_cur_toast = c_cur_toast.clone();
                        compact_icon_btn(
                            "cursors",
                            if cur_on {
                                "关闭 A/B 游标"
                            } else {
                                "A/B 游标"
                            },
                            cur_on,
                            move || {
                                if cur_on {
                                    if !is_history && resume_after_measurement.get_untracked() {
                                        paused_sig.set(false);
                                        frozen_t_sig.set(None);
                                        resume_after_measurement.set(false);
                                    }
                                    show_cursors_sig.set(false);
                                    cursor_a_sig.set(None);
                                    cursor_b_sig.set(None);
                                } else {
                                    let (doc, _, _) = time_plot_memo.get_untracked();
                                    let (lo, hi) = doc.x_range();
                                    let Some(latest) = doc.axes["fullXMax"].as_f64() else {
                                        c_cur_toast.push_toast(
                                            "info",
                                            "暂无波形数据",
                                            "请先选择至少一个通道后再启用 A/B 游标测量",
                                        );
                                        return;
                                    };
                                    if !is_history {
                                        let freeze = !paused_sig.get_untracked();
                                        resume_after_measurement.set(freeze);
                                        if freeze {
                                            frozen_t_sig.set(Some(latest));
                                            paused_sig.set(true);
                                        }
                                    }
                                    let hi = latest.min(hi);
                                    let w = (hi - lo).max(1e-6);
                                    cursor_a_sig.set(Some(lo + w * 0.30));
                                    cursor_b_sig.set(Some(lo + w * 0.70));
                                    next_cursor_b.set(false);
                                    show_cursors_sig.set(true);
                                }
                            },
                        )
                    }))
                    .child(dynamic(move || {
                        let fft_on = show_fft_sig.get();
                        compact_icon_btn("spectrum", "频谱", fft_on, move || {
                            show_fft_sig.set(!fft_on);
                        })
                    }))
                    .child(dynamic(move || {
                        if !show_fft_sig.get() {
                            return view().into_element();
                        }
                        let sizes = spectrum::FFT_SIZES
                            .iter()
                            .map(|n| json!({"label":format!("{n} 点"),"value":n}))
                            .collect::<Vec<_>>();
                        view()
                            .w(px(98.))
                            .flex_shrink_0()
                            .child(dropdown_select(
                                &json!(fft_points.get()),
                                &sizes,
                                "FFT 点数",
                                98.,
                                move |value| {
                                    if let Some(n) = value.as_u64() {
                                        fft_points.set(n as usize);
                                    }
                                },
                            ))
                            .into_element()
                    }))
                    .child(dynamic(move || {
                        let on = labels.get();
                        let panel = label_shortcut.clone();
                        compact_icon_btn(
                            "value-tag",
                            if on {
                                "隐藏右侧数值标签"
                            } else {
                                "显示右侧数值标签"
                            },
                            on,
                            move || panel.set_scope_value_labels(!on),
                        )
                    }))
                    .child(dynamic(move || {
                        let on = show_channels.get();
                        compact_icon_btn(
                            if on { "eye" } else { "eye-off" },
                            if on {
                                "收起通道栏"
                            } else {
                                "显示通道栏"
                            },
                            on,
                            move || {
                                style_pop_ch.set(None);
                                add_ch_pop_open.set(false);
                                show_channels.set(!on);
                            },
                        )
                    }))
                    .when(!is_history, |bar| {
                        let c_live_csv = c_csv_cb.clone();
                        bar.child(compact_icon_btn("upload", "导出 CSV", false, move || {
                            c_live_csv.export_live_scope_csv_dialog();
                        }))
                        .child(compact_icon_btn(
                            "trash",
                            format!(
                                "清空波形 ({})",
                                crate::ui::state::SCOPE_CLEAR_SHORTCUT_LABEL
                            ),
                            false,
                            move || {
                                self.clear(&bclr.borrow());
                            },
                        ))
                    })
                    .when_some(history_csv_target, |bar, (unit_dir, flag, rec_id)| {
                        let c_hist_csv = c_csv_cb.clone();
                        bar.child(compact_icon_btn("upload", "导出 CSV", false, move || {
                            let Some(bin) = c_hist_csv.orch.discovered().rtlink_bin else {
                                c_hist_csv.push_toast("warning", "找不到 RTLink", "请检查工具路径");
                                return;
                            };
                            let owner = c_hist_csv.clone();
                            let dir = unit_dir.clone();
                            let is_curve = flag == "--calibration";
                            let title = if is_curve {
                                "选择校准曲线导出文件夹"
                            } else {
                                "选择 CSV 导出文件夹"
                            };
                            let sub = if is_curve {
                                dir.join("calibration")
                            } else {
                                dir.join(rt_shared::device_sn::SCOPE_DIR)
                            };
                            let default_dir = if sub.is_dir() { sub } else { dir.clone() };
                            c_hist_csv.spawn_task(async move {
                                let out_dir = match crate::connection::records::pick_export_folder(
                                    title,
                                    Some(&default_dir),
                                )
                                .await
                                {
                                    Ok(Some(chosen)) => chosen,
                                    Ok(None) => return,
                                    Err(err) => {
                                        owner.push_toast("danger", "无法选择导出文件夹", err);
                                        return;
                                    }
                                };
                                let res = nsh_core::element::blocking(move || {
                                    crate::connection::records::read(
                                        &bin,
                                        &dir,
                                        Some((flag, rec_id)),
                                        Some(&out_dir),
                                    )
                                })
                                .await
                                .unwrap_or_else(|_| Err("导出任务未完成".into()));
                                match res {
                                    Ok(doc) => owner.push_toast(
                                        "success",
                                        "已导出设备记录",
                                        doc["exportedPath"].as_str().unwrap_or(""),
                                    ),
                                    Err(err) => owner.push_toast("danger", "导出设备记录失败", err),
                                }
                            });
                        }))
                    })
                    .child(pane_controls),
            )
            .child(dynamic(move || {
                if show_channels.get() {
                    channels::channel_strip(&position_ctx, controls)
                } else {
                    view().into_element()
                }
            }))
            .into_element()
    }
}
