use super::*;

pub(super) fn render_pwm_timing_diagram_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let pwm_path = block["pwmHzPath"]
        .as_str()
        .unwrap_or("$code/v3/board/power/pwmHz")
        .to_owned();
    let div_path = block["dividerPath"]
        .as_str()
        .unwrap_or("$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider")
        .to_owned();
    let dt_path = block["deadtimePath"]
        .as_str()
        .unwrap_or("$code/v3/board/power/deadtimeNs")
        .to_owned();
    let h_px = block["height"].as_f64().unwrap_or(392.0) as f32;
    let mut labels = PwmTimingLabels::default();
    if let Some(s) = block["isrName"].as_str().filter(|s| !s.is_empty()) {
        labels.isr_name = s.to_owned();
    }
    if let Some(s) = block["isrTrackTitle"].as_str().filter(|s| !s.is_empty()) {
        labels.isr_track_title = s.to_owned();
    }
    if let Some(s) = block["isrTrackSubtitle"].as_str().filter(|s| !s.is_empty()) {
        labels.isr_track_subtitle = s.to_owned();
    }
    if let Some(s) = block["uFundLabel"].as_str().filter(|s| !s.is_empty()) {
        labels.u_fund_label = s.to_owned();
    }
    if let Some(arr) = block["stages"].as_array() {
        for (i, item) in arr.iter().take(4).enumerate() {
            if let Some(full) = item["title"].as_str().filter(|s| !s.is_empty()) {
                let short = item["short"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(full);
                labels.stages[i] = (full.to_owned(), short.to_owned());
            }
        }
    }
    let labels = Rc::new(labels);

    let init_div = ctx.with_data_untracked(|dc| {
        dc.resolve(&div_path)
            .as_u64()
            .or_else(|| dc.resolve(&div_path).as_f64().map(|x| x.round() as u64))
            .unwrap_or(1)
            .clamp(1, 8) as f64
    });
    let micro_span = (init_div * 2.2).max(2.2);
    let default_span = (init_div * 4.2).clamp(4.0, 8.4);
    let env_span = 12.6_f64;
    let default_start = -0.05 * default_span;

    let box_w = signal(760.0_f32);
    let vp_sig = signal((default_start, default_span));
    let playing_sig = signal(true);
    let dragging_sig = signal(false);
    let hover_x_sig = signal(None::<f32>);
    let anim_sig = signal((0.18_f64, 0.35_f64));

    spawn(async move {
        let mut last = Instant::now();
        loop {
            if !playing_sig.get_untracked() || dragging_sig.get_untracked() {
                nsh_core::element::timer(Duration::from_millis(50)).await;
                last = Instant::now();
                continue;
            }
            nsh_core::element::next_frame().await;
            let dt = last.elapsed().as_secs_f64().min(0.1);
            last = Instant::now();
            let (af, mp) = anim_sig.get_untracked();
            anim_sig.set((
                (af + dt * 0.0085 / 0.03).rem_euclid(1.0),
                (mp + dt * 0.032 / 0.03) % std::f64::consts::TAU,
            ));
        }
    });

    let drag_anchor = Rc::new(std::cell::Cell::new((0.0_f32, default_start)));
    let da_grant = Rc::clone(&drag_anchor);
    let da_move = Rc::clone(&drag_anchor);
    let c = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("滚轮缩放 · 拖拽平移 · 双击复位")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(choice_bar_reactive(
                            move || {
                                let (_, sp) = vp_sig.get();
                                if (sp - micro_span).abs() < 0.35 {
                                    "micro".into()
                                } else if (sp - default_span).abs() < 0.55 {
                                    "std".into()
                                } else if (sp - env_span).abs() < 1.2 {
                                    "env".into()
                                } else {
                                    String::new()
                                }
                            },
                            &[("micro", "微观时序"), ("std", "标准"), ("env", "基波包络")],
                            true,
                            false,
                            move |preset| {
                                let target_sp = match preset.as_str() {
                                    "micro" => micro_span,
                                    "env" => env_span,
                                    _ => default_span,
                                };
                                vp_sig.set((-0.05 * target_sp, target_sp));
                            },
                        ))
                        .child(dynamic(move || {
                            let is_play = playing_sig.get();
                            compact_btn(
                                if is_play { "⏸ 暂停" } else { "▶ 动态" },
                                is_play,
                                move || playing_sig.set(!is_play),
                            )
                        }))
                        .child(compact_btn("−", false, move || {
                            let (u0, sp) = vp_sig.get_untracked();
                            let center = u0 + sp * 0.5;
                            let next_sp = (sp * 1.35).clamp(0.04, 24.0);
                            vp_sig.set((center - next_sp * 0.5, next_sp));
                        }))
                        .child(
                            view()
                                .flex()
                                .items_center()
                                .justify_center()
                                .min_w(px(46.0))
                                .h(px(24.0))
                                .px_1p5()
                                .rounded(px(6.0))
                                .bg(pal::CARD_SUBTLE)
                                .border_1()
                                .border_color(pal::BORDER)
                                .child(
                                    text(move || {
                                        let (_, sp) = vp_sig.get();
                                        let ratio = (default_span / sp.max(0.01)).clamp(0.1, 99.0);
                                        SharedString::from(format!("{ratio:.1}×"))
                                    })
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                                ),
                        )
                        .child(compact_btn("+", false, move || {
                            let (u0, sp) = vp_sig.get_untracked();
                            let center = u0 + sp * 0.5;
                            let next_sp = (sp / 1.35).clamp(0.04, 24.0);
                            vp_sig.set((center - next_sp * 0.5, next_sp));
                        }))
                        .child(compact_btn("复位", false, move || {
                            vp_sig.set((default_start, default_span));
                        })),
                ),
        )
        .child(
            view()
                .w_full()
                .h(px(h_px))
                .rounded(px(8.0))
                .overflow_hidden()
                .cursor(Cursor::EwResize)
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let w = b.size.width.0.max(360.0);
                        if (w - box_w.get_untracked()).abs() >= 2.0 {
                            box_w.set(w);
                        }
                    },
                )
                .on_mouse_move(move |e: &MouseEvent| {
                    hover_x_sig.set(Some(e.position.x.0));
                })
                .on_mouse_leave(move |_: &MouseEvent| {
                    hover_x_sig.set(None);
                })
                .on_press(move |e: &PressEvent| {
                    if e.clicks >= 2 {
                        vp_sig.set((default_start, default_span));
                    }
                })
                .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                    req.claim();
                }))
                .keep_touches(true)
                .on_responder_grant(move |e: &ResponderEvent| {
                    let (u0, _) = vp_sig.get_untracked();
                    da_grant.set((e.gesture.delta.x.0, u0));
                    dragging_sig.set(true);
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let (gx0, u0_anchor) = da_move.get();
                    let dx_px = f64::from(e.gesture.delta.x.0 - gx0);
                    let (_, plot_w) = pwm_timing_plot_x_bounds(box_w.get_untracked());
                    let (_, sp) = vp_sig.get_untracked();
                    let du = -(dx_px / f64::from(plot_w.max(80.0))) * sp;
                    vp_sig.set(((u0_anchor + du).clamp(-16.0, 36.0), sp));
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    dragging_sig.set(false);
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    dragging_sig.set(false);
                })
                .on_wheel(move |e: &WheelEvent| {
                    let (dx, dy) = e.delta.xy();
                    let (pad_l, plot_w) = pwm_timing_plot_x_bounds(box_w.get_untracked());
                    let (mut u0, mut sp) = vp_sig.get_untracked();
                    if dx.abs() > 0.1 {
                        u0 += (f64::from(dx) / f64::from(plot_w.max(80.0))) * sp * 0.85;
                    }
                    if dy.abs() > 0.1 {
                        let mx = hover_x_sig.get_untracked().unwrap_or(pad_l + plot_w * 0.5);
                        let frac = f64::from(((mx - pad_l) / plot_w.max(80.0)).clamp(0.0, 1.0));
                        let anchor_u = u0 + frac * sp;
                        let factor =
                            (1.0 + f64::from(dy).clamp(-40.0, 40.0) * 0.014).clamp(0.65, 1.55);
                        sp = (sp * factor).clamp(0.04, 24.0);
                        u0 = anchor_u - frac * sp;
                    }
                    vp_sig.set((u0.clamp(-16.0, 36.0), sp));
                })
                .child(
                    canvas(move || {
                        let (pwm_hz, div, dt_ns) = with_tracked_data(&c, false, false, |dc| {
                            let p = dc.resolve(&pwm_path).as_f64().unwrap_or(20_000.0);
                            let d = dc
                                .resolve(&div_path)
                                .as_u64()
                                .or_else(|| {
                                    dc.resolve(&div_path).as_f64().map(|x| x.round() as u64)
                                })
                                .unwrap_or(1)
                                .max(1) as u32;
                            let dt = dc.resolve(&dt_path).as_f64().unwrap_or(500.0);
                            (p, d, dt)
                        });
                        let (u_start, u_span) = vp_sig.get();
                        let (anim_frac, mod_phase) = anim_sig.get();
                        let vp = PwmTimingViewport {
                            u_start,
                            u_span,
                            anim_frac,
                            mod_phase,
                            playing: playing_sig.get(),
                            hover_x: hover_x_sig.get(),
                        };
                        paint_pwm_timing_canvas(
                            box_w.get(),
                            h_px,
                            pwm_hz,
                            div,
                            dt_ns,
                            vp,
                            &labels,
                            dark(),
                        )
                    })
                    .w_full()
                    .h_full(),
                ),
        )
        .into_element()
}
