use super::*;
mod canvas;
mod config;
mod labels;
mod waveform;
use crate::ui::{
    state::with_tracked_data,
    theme::{dark, pal},
    widgets::{choice_bar_reactive, compact_btn, compact_btn_with_icon_fixed},
};
use canvas::{PwmTimingViewport, paint_pwm_timing_canvas, pwm_timing_plot_x_bounds};
use config::TimingPaths;
use labels::PwmTimingLabels;
use nsh_core::element::{ClaimRequest, ResponderEvent, TouchClaim, canvas};
use std::time::{Duration, Instant};

fn timing_spans(divider: u32) -> (f64, f64, f64) {
    let div = f64::from(divider.clamp(1, 8));
    let micro_span = (div * 2.2).max(2.2);
    let default_span = (div * 4.2).clamp(4.0, 8.4);
    let default_start = -0.05 * default_span;
    (micro_span, default_span, default_start)
}

pub(super) fn render(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let h_px = block["height"].as_f64().unwrap_or(480.0) as f32;
    let labels = Rc::new(PwmTimingLabels::from_block(block));

    let paths = TimingPaths::new(block);
    let c = ctx.clone();
    let config = computed(move || with_tracked_data(&c, false, false, |dc| paths.read(dc)));
    let init_div = config.get_untracked().divider;
    let (_, init_default_span, init_default_start) = timing_spans(init_div);
    let env_span = 12.6_f64;

    let box_w = signal(760.0_f32);
    let vp_sig = signal((init_default_start, init_default_span));
    let playing_sig = signal(true);
    let dragging_sig = signal(false);
    let hover_x_sig = signal(None::<f32>);
    let anim_sig = signal((0.18_f64, 0.35_f64));
    {
        let last_div = std::cell::Cell::new(init_div);
        effect(move || {
            let div = config.get().divider;
            if last_div.replace(div) != div {
                let (_, default_span, default_start) = timing_spans(div);
                vp_sig.set((default_start, default_span));
            }
        });
    }

    let alive = Rc::new(std::cell::Cell::new(true));
    let alive_drop = Rc::clone(&alive);
    cleanup(move || alive_drop.set(false));
    let anim_alive = Rc::clone(&alive);
    spawn(async move {
        let mut last = Instant::now();
        loop {
            if !anim_alive.get() {
                break;
            }
            if !playing_sig.get_untracked() || dragging_sig.get_untracked() {
                nsh_core::element::timer(Duration::from_millis(80)).await;
                last = Instant::now();
                continue;
            }
            nsh_core::element::next_frame().await;
            if !anim_alive.get() {
                break;
            }
            let dt = last.elapsed().as_secs_f64().min(0.1);
            last = Instant::now();
            let (af, mp) = anim_sig.get_untracked();
            anim_sig.set((
                (af + dt * 0.0085 / 0.03).rem_euclid(1.0),
                (mp + dt * 0.032 / 0.03) % std::f64::consts::TAU,
            ));
        }
    });

    let drag_anchor = Rc::new(std::cell::Cell::new((0.0_f32, init_default_start)));
    let da_grant = Rc::clone(&drag_anchor);
    let da_move = Rc::clone(&drag_anchor);
    let summary_isr = labels.isr_name.clone();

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
                .w_full()
                .gap_2()
                .child(
                    text(move || SharedString::from(config.get().summary_text(&summary_isr)))
                        .app_class("tabular-nums")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_MUTED),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap_1p5()
                        .child(choice_bar_reactive(
                            move || {
                                let (micro_span, default_span, _) =
                                    timing_spans(config.get().divider);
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
                                let (micro_span, default_span, _) =
                                    timing_spans(config.get_untracked().divider);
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
                            compact_btn_with_icon_fixed(
                                60.0,
                                if is_play { "暂停" } else { "动态" },
                                Some(if is_play { "pause" } else { "play" }),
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
                                .w(px(54.0))
                                .flex_shrink_0()
                                .h(px(24.0))
                                .px_1p5()
                                .rounded(px(6.0))
                                .bg(pal::card_subtle())
                                .border_1()
                                .border_color(pal::BORDER)
                                .child(
                                    text(move || {
                                        let (_, default_span, _) =
                                            timing_spans(config.get().divider);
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
                            let (_, default_span, default_start) =
                                timing_spans(config.get_untracked().divider);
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
                        let (_, default_span, default_start) =
                            timing_spans(config.get_untracked().divider);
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
                        let timing = config.get();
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
                        paint_pwm_timing_canvas(box_w.get(), h_px, timing, vp, &labels, dark())
                    })
                    .w_full()
                    .h_full(),
                ),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct TimingToolbarDemoProps {}

    #[component]
    fn TimingToolbarDemo(_props: TimingToolbarDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let block = json!({
            "isrName": "FOC 中断",
            "isrTrackTitle": "FOC 中断",
            "uFundLabel": "U 相 CCR (1−D)",
            "height": 480
        });
        render(&ctx, &block)
    }

    #[test]
    fn summary_text_shares_row_with_timing_controls() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1056.0), px(560.0)));
        core.mount_root(&Root::new::<TimingToolbarDemo>(
            TimingToolbarDemoProps::default,
        ));
        let commit = core.commit().expect("mount timing panel");
        let mut summary_rect = None;
        let mut micro_rect = None;
        let mut reset_rect = None;
        for item in &commit.items {
            if let MountItem::Text { id, text, .. } = item
                && let Some(bounds) = core.measure(*id)
            {
                let rect = (
                    bounds.page.x.0,
                    bounds.page.y.0,
                    bounds.frame.size.width.0,
                    bounds.frame.size.height.0,
                );
                if text.text.as_str().starts_with("PWM 20.0 kHz") {
                    summary_rect = Some(rect);
                } else if text.text.as_str() == "微观时序" {
                    micro_rect = Some(rect);
                } else if text.text.as_str() == "复位" {
                    reset_rect = Some(rect);
                }
            }
        }
        let s = summary_rect.expect("summary text mounted");
        let m = micro_rect.expect("micro preset mounted");
        let r = reset_rect.expect("reset button mounted");
        let s_cy = s.1 + s.3 * 0.5;
        let m_cy = m.1 + m.3 * 0.5;
        let r_cy = r.1 + r.3 * 0.5;
        assert!(
            (s_cy - m_cy).abs() < 4.0 && (s_cy - r_cy).abs() < 4.0,
            "expected same row: summary={s:?}, micro={m:?}, reset={r:?}"
        );
        assert!(
            s.0 + s.2 < m.0,
            "expected summary left of controls without overlap: summary={s:?}, micro={m:?}"
        );
    }
}
