use super::*;
use crate::ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    state::live_parameter,
    theme::{dark, pal},
    widgets::{
        BtnTone, action_btn_flex, choice_bar_reactive, compact_btn, dropdown_select,
        make_synced_slider, section_card, status_badge, toggle_reactive,
    },
};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::{Painter, canvas},
};
use rt_shared::sound::AcousticTargetCurve;

#[derive(Clone, PartialEq)]
struct PlotPoint {
    hz: f64,
    rel_db: f64,
    noise_rel_db: f64,
    comp_db: f64,
    predicted_db: f64,
}

#[derive(Clone, PartialEq)]
struct PeakTag {
    hz: f64,
    rel_db: f64,
    prominence_db: f64,
}

fn fmt_hz(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.0} Hz")
    }
}

fn fmt_hz_short(hz: f64) -> String {
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        if (khz - khz.round()).abs() < 0.05 {
            format!("{:.0}k", khz)
        } else {
            format!("{khz:.1}k")
        }
    } else {
        format!("{hz:.0}")
    }
}

fn extract_plot_data(
    acoustic: &Value,
) -> (
    Vec<PlotPoint>,
    Vec<PeakTag>,
    AcousticTargetCurve,
    bool,
    f64,
    f64,
    f64,
) {
    let running = acoustic["running"] == true;
    let current_hz = acoustic["currentHz"].as_f64().unwrap_or(0.0);
    let target_curve = acoustic["profile"]["targetCurve"]
        .as_str()
        .or_else(|| acoustic["config"]["targetCurve"].as_str())
        .and_then(AcousticTargetCurve::parse)
        .unwrap_or(AcousticTargetCurve::Natural);
    let start_hz = acoustic["config"]["startHz"].as_f64().unwrap_or(120.0);
    let end_hz = acoustic["config"]["endHz"].as_f64().unwrap_or(6400.0);

    let src = if running {
        acoustic["livePoints"].as_array()
    } else {
        acoustic["profile"]["points"]
            .as_array()
            .filter(|a| !a.is_empty())
            .or_else(|| acoustic["livePoints"].as_array())
    };

    let mut points = Vec::new();
    let mut has_comp = false;
    if let Some(arr) = src {
        for item in arr {
            let Some(hz) = item["hz"].as_f64() else {
                continue;
            };
            let rel_db = item["relDb"].as_f64().unwrap_or(0.0);
            let raw_dbfs = item["rawDbfs"].as_f64().unwrap_or(-30.0);
            let noise_dbfs = item["noiseDbfs"].as_f64().unwrap_or(-70.0);
            let ref_db = raw_dbfs - rel_db;
            let noise_rel_db = noise_dbfs - ref_db;
            let comp_db = item["compDb"].as_f64().unwrap_or(0.0);
            let predicted_db = item["predictedDb"].as_f64().unwrap_or(rel_db);
            if comp_db.abs() > 0.05 {
                has_comp = true;
            }
            points.push(PlotPoint {
                hz,
                rel_db,
                noise_rel_db,
                comp_db,
                predicted_db,
            });
        }
    }

    let mut peaks = Vec::new();
    if !running && let Some(arr) = acoustic["profile"]["resonances"].as_array() {
        for item in arr {
            if let (Some(hz), Some(rel_db), Some(prom)) = (
                item["hz"].as_f64(),
                item["relDb"].as_f64(),
                item["prominenceDb"].as_f64(),
            ) {
                peaks.push(PeakTag {
                    hz,
                    rel_db,
                    prominence_db: prom,
                });
            }
        }
    }

    (
        points,
        peaks,
        target_curve,
        has_comp && !running,
        current_hz,
        start_hz,
        end_hz,
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_acoustic_frf_canvas(
    width: f32,
    height: f32,
    points: &[PlotPoint],
    peaks: &[PeakTag],
    target_curve: AcousticTargetCurve,
    show_comp: bool,
    comp_enabled: bool,
    running: bool,
    current_hz: f64,
    start_hz: f64,
    end_hz: f64,
    is_dark: bool,
) -> Painter {
    let w = width.max(260.0);
    let h = height.max(180.0);
    let pad_l = 44.0_f32;
    let pad_r = 18.0_f32;
    let pad_t = 28.0_f32;
    let pad_b = 26.0_f32;
    let plot_w = (w - pad_l - pad_r).max(60.0);
    let plot_h = (h - pad_t - pad_b).max(60.0);

    let bg = if is_dark {
        [18, 21, 27]
    } else {
        [249, 250, 252]
    };
    let grid = if is_dark {
        [38, 43, 52]
    } else {
        [226, 229, 235]
    };
    let zero_line = if is_dark {
        [72, 80, 94]
    } else {
        [176, 182, 194]
    };
    let axis_txt = if is_dark {
        [146, 152, 164]
    } else {
        [96, 102, 114]
    };
    let raw_col = if is_dark {
        [251, 146, 60]
    } else {
        [234, 88, 12]
    };
    let pred_col = if is_dark {
        [52, 211, 153]
    } else {
        [5, 150, 105]
    };
    let eq_col = if is_dark {
        [96, 165, 250]
    } else {
        [37, 99, 235]
    };
    let peak_col = if is_dark {
        [248, 113, 113]
    } else {
        [220, 38, 38]
    };
    let cursor_col = if is_dark {
        [250, 204, 21]
    } else {
        [202, 138, 4]
    };

    let f_min = start_hz.clamp(80.0, 200.0).min(100.0);
    let f_max = end_hz.clamp(4000.0, 7400.0).max(6800.0);
    let log_min = f_min.log10();
    let log_span = (f_max.log10() - log_min).max(0.5);
    let db_min = -24.0_f64;
    let db_max = 18.0_f64;
    let db_span = db_max - db_min;

    let x_of = |hz: f64| -> f32 {
        let safe_hz = if hz.is_finite() { hz } else { f_min };
        let t = ((safe_hz.clamp(f_min, f_max).log10() - log_min) / log_span) as f32;
        pad_l + t * plot_w
    };
    let y_of = |db: f64| -> f32 {
        let safe_db = if db.is_finite() { db } else { db_min };
        let t = ((safe_db.clamp(db_min, db_max) - db_min) / db_span) as f32;
        pad_t + (1.0 - t) * plot_h
    };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill();

    for &db in &[-24.0, -18.0, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0] {
        let y = y_of(db);
        let is_zero = db.abs() < 0.01;
        let col = if is_zero { zero_line } else { grid };
        p = p
            .stroke_style(rgb_c(col[0], col[1], col[2]))
            .line_width(if is_zero { 1.2 } else { 0.8 })
            .begin_path()
            .move_to(pad_l, y)
            .line_to(w - pad_r, y)
            .stroke()
            .font("500 10px ui-monospace, 'SF Mono', Consolas, monospace")
            .fill_style(rgb_c(axis_txt[0], axis_txt[1], axis_txt[2]))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(
                &if db > 0.0 {
                    format!("+{db:.0}")
                } else {
                    format!("{db:.0}")
                },
                pad_l - 6.0,
                y,
            );
    }

    for &hz in &[
        100.0, 200.0, 300.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 6400.0,
    ] {
        if hz < f_min * 0.99 || hz > f_max * 1.01 {
            continue;
        }
        let x = x_of(hz);
        p = p
            .stroke_style(rgb_c(grid[0], grid[1], grid[2]))
            .line_width(0.8)
            .begin_path()
            .move_to(x, pad_t)
            .line_to(x, pad_t + plot_h)
            .stroke()
            .font("500 10px ui-monospace, 'SF Mono', Consolas, monospace")
            .fill_style(rgb_c(axis_txt[0], axis_txt[1], axis_txt[2]))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Top)
            .fill_text(&fmt_hz_short(hz), x, pad_t + plot_h + 6.0);
    }

    p = p
        .font("500 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
        .fill_style(rgb_c(axis_txt[0], axis_txt[1], axis_txt[2]))
        .text_align(CanvasTextAlign::Left)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_text("dB", 8.0, pad_t * 0.5);

    let target_steps = 48usize;
    p = p
        .stroke_style(rgba_c(axis_txt[0], axis_txt[1], axis_txt[2], 0.55))
        .line_width(1.1)
        .begin_path();
    for i in 0..=target_steps {
        let frac = i as f64 / target_steps as f64;
        let hz = 10.0_f64.powf(log_min + frac * log_span);
        let x = x_of(hz);
        let y = y_of(target_curve.target_db_at(hz));
        if i == 0 {
            p = p.move_to(x, y);
        } else {
            p = p.line_to(x, y);
        }
    }
    p = p.stroke();

    if points.len() >= 2 {
        p = p
            .fill_style(rgba_c(axis_txt[0], axis_txt[1], axis_txt[2], 0.10))
            .begin_path()
            .move_to(x_of(points[0].hz), pad_t + plot_h);
        for pt in points {
            p = p.line_to(x_of(pt.hz), y_of(pt.noise_rel_db));
        }
        p = p
            .line_to(x_of(points[points.len() - 1].hz), pad_t + plot_h)
            .close_path()
            .fill();

        if show_comp {
            let eq_alpha = if comp_enabled { 0.88 } else { 0.35 };
            p = p
                .stroke_style(rgba_c(eq_col[0], eq_col[1], eq_col[2], eq_alpha))
                .line_width(1.6)
                .begin_path();
            for (i, pt) in points.iter().enumerate() {
                let x = x_of(pt.hz);
                let y = y_of(pt.comp_db);
                if i == 0 {
                    p = p.move_to(x, y);
                } else {
                    p = p.line_to(x, y);
                }
            }
            p = p.stroke();
        }

        p = p
            .stroke_style(rgba_c(
                raw_col[0],
                raw_col[1],
                raw_col[2],
                if show_comp && comp_enabled {
                    0.72
                } else {
                    0.96
                },
            ))
            .line_width(if show_comp && comp_enabled { 1.8 } else { 2.3 })
            .begin_path();
        for (i, pt) in points.iter().enumerate() {
            let x = x_of(pt.hz);
            let y = y_of(pt.rel_db);
            if i == 0 {
                p = p.move_to(x, y);
            } else {
                p = p.line_to(x, y);
            }
        }
        p = p.stroke();

        if show_comp {
            let pred_alpha = if comp_enabled { 0.98 } else { 0.35 };
            p = p
                .stroke_style(rgba_c(pred_col[0], pred_col[1], pred_col[2], pred_alpha))
                .line_width(if comp_enabled { 2.5 } else { 1.5 })
                .begin_path();
            for (i, pt) in points.iter().enumerate() {
                let x = x_of(pt.hz);
                let y = y_of(pt.predicted_db);
                if i == 0 {
                    p = p.move_to(x, y);
                } else {
                    p = p.line_to(x, y);
                }
            }
            p = p.stroke();
        }

        if running && let Some(last) = points.last() {
            let lx = x_of(last.hz);
            let ly = y_of(last.rel_db);
            p = p
                .fill_style(rgba_c(raw_col[0], raw_col[1], raw_col[2], 0.28))
                .begin_path()
                .arc(lx, ly, 7.0, 0.0, std::f32::consts::TAU)
                .fill()
                .fill_style(rgb_c(raw_col[0], raw_col[1], raw_col[2]))
                .begin_path()
                .arc(lx, ly, 3.2, 0.0, std::f32::consts::TAU)
                .fill();
        }
    }

    if running && current_hz >= f_min * 0.8 {
        let cx = x_of(current_hz);
        p = p
            .stroke_style(rgba_c(cursor_col[0], cursor_col[1], cursor_col[2], 0.85))
            .line_width(1.4)
            .begin_path()
            .move_to(cx, pad_t)
            .line_to(cx, pad_t + plot_h)
            .stroke();
    }

    for pk in peaks {
        let px = x_of(pk.hz);
        let py = y_of(pk.rel_db);
        let lbl = format!("{} +{:.1}dB", fmt_hz_short(pk.hz), pk.prominence_db);
        let tag_w = (lbl.len() as f32 * 5.8 + 10.0).max(58.0);
        let tag_x = (px - tag_w * 0.5).clamp(pad_l + 2.0, w - pad_r - tag_w - 2.0);
        let tag_y = (py - 22.0).max(pad_t + 3.0);
        p = p
            .fill_style(rgb_c(peak_col[0], peak_col[1], peak_col[2]))
            .begin_path()
            .arc(px, py, 3.2, 0.0, std::f32::consts::TAU)
            .fill()
            .fill_style(rgba_c(peak_col[0], peak_col[1], peak_col[2], 0.18))
            .begin_path()
            .rect(rect_bounds(tag_x, tag_y, tag_w, 16.0))
            .fill()
            .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
            .fill_style(rgb_c(peak_col[0], peak_col[1], peak_col[2]))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&lbl, tag_x + tag_w * 0.5, tag_y + 8.0);
    }

    let legend = [
        ("实测频响", raw_col),
        ("补偿后", pred_col),
        ("逆补偿EQ", eq_col),
        ("目标曲线", axis_txt),
    ];
    let mut lx = w - pad_r;
    for &(label, col) in legend.iter().rev() {
        let item_w = label.chars().count() as f32 * 10.5 + 18.0;
        lx -= item_w;
        p = p
            .fill_style(rgb_c(col[0], col[1], col[2]))
            .begin_path()
            .rect(rect_bounds(lx, pad_t * 0.5 - 2.0, 10.0, 3.5))
            .fill()
            .font("500 10.5px sans-serif")
            .fill_style(rgb_c(axis_txt[0], axis_txt[1], axis_txt[2]))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(label, lx + 14.0, pad_t * 0.5);
        lx -= 8.0;
    }

    p
}

pub(super) fn render_workspace(
    ctx: &StudioCtx,
    canvas_size: Signal<(f32, f32)>,
    is_conn: bool,
    audio_supported: bool,
    audio_transport_supported: bool,
) -> AnyElement {
    let c = ctx.clone();
    let full = ctx.link_full;
    let fast = ctx.link_fast;

    let single_conn = computed(move || {
        fast.get()
            .get("connected")
            .and_then(Value::as_bool)
            .unwrap_or(is_conn)
    });
    let transport = computed(move || {
        fast.get()["transport"]
            .as_str()
            .unwrap_or("debugger")
            .to_owned()
    });
    let can_sweep = computed(move || {
        single_conn.get()
            && (transport.get() == "virtual" || (audio_supported && audio_transport_supported))
    });

    let header_status_memo = computed(move || {
        let f = full.get();
        let fa = fast.get();
        let ac_full = &f["sound"]["acoustic"];
        let ac_fast = &fa["sound"]["acoustic"];
        let running = ac_fast["running"] == true;
        let phase = ac_fast["phase"].as_str().unwrap_or("idle").to_owned();
        let step = ac_fast["currentStep"].as_u64().unwrap_or(0);
        let total = ac_fast["totalSteps"].as_u64().unwrap_or(0);
        let cur_hz_tenths = (ac_fast["currentHz"].as_f64().unwrap_or(0.0) * 10.0).round() as i64;
        let has_profile = ac_fast["hasProfile"] == true;
        let simulated = ac_full["simulated"] == true || transport.get() == "virtual";
        let motor_label = ac_full["motorLabel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("当前电机")
            .to_owned();
        let err_msg = ac_fast["error"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        (
            running,
            phase,
            step,
            total,
            cur_hz_tenths,
            has_profile,
            simulated,
            motor_label,
            err_msg,
        )
    });

    let c_err_toast = ctx.clone();
    let last_ac_err = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    effect(move || {
        let msg = header_status_memo.get().8.unwrap_or_default();
        let mut prev = last_ac_err.borrow_mut();
        if msg != *prev {
            *prev = msg.clone();
            if !msg.is_empty() {
                c_err_toast.push_keyed_toast("sound-acoustic-error", "danger", "声学辨识失败", msg);
            }
        }
    });

    let progress_meter_memo = computed(move || {
        let fa = fast.get();
        let ac = &fa["sound"]["acoustic"];
        if ac["running"] != true {
            return None;
        }
        let pct =
            (ac["progressPct"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0) * 10.0).round() as u32;
        let mic_pct =
            (ac["micLevelPct"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0) * 10.0).round() as u32;
        Some((pct, mic_pct))
    });

    let comp_btn_memo = computed(move || {
        let fa = fast.get();
        let ac = &fa["sound"]["acoustic"];
        (
            ac["compEnabled"] == true,
            ac["hasProfile"] == true,
            ac["running"] == true,
        )
    });

    let run_btn_memo = computed(move || {
        let fa = fast.get();
        let ac = &fa["sound"]["acoustic"];
        (
            ac["running"] == true,
            ac["hasProfile"] == true,
            can_sweep.get(),
        )
    });

    let c_run = c.clone();
    let c_comp = c.clone();
    let header_bar = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .w_full()
        .h(px(42.0))
        .px_3()
        .gap_2()
        .bg(pal::card_bg())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(dynamic(move || {
            let (
                running,
                phase,
                step,
                total,
                cur_hz_tenths,
                has_profile,
                simulated,
                motor_label,
                err_msg,
            ) = header_status_memo.get();
            let cur_hz = cur_hz_tenths as f64 / 10.0;

            let (badge_txt, badge_tone) = if running {
                if phase == "noise_floor" {
                    ("底噪采样".to_owned(), "info")
                } else {
                    (
                        format!("扫频 {step}/{total} · {}", fmt_hz(cur_hz)),
                        "warning",
                    )
                }
            } else if err_msg.is_some() {
                ("辨识失败".to_owned(), "danger")
            } else if has_profile {
                ("已辨识".to_owned(), "success")
            } else {
                ("待辨识".to_owned(), "neutral")
            };

            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(status_badge(&badge_txt, badge_tone))
                .child(
                    text(motor_label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(simulated, |row| row.child(status_badge("虚拟", "info")))
                .into_element()
        }))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(dynamic(move || {
                    let Some((pct_tenths, mic_tenths)) = progress_meter_memo.get() else {
                        return view().into_element();
                    };
                    let pct = f64::from(pct_tenths) / 10.0;
                    let mic_pct = f64::from(mic_tenths) / 10.0;
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            view()
                                .w(px(76.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(pal::BORDER)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(px((76.0 * pct / 100.0) as f32))
                                        .bg(pal::ACCENT_BLUE),
                                ),
                        )
                        .child(
                            text(format!("{pct:.0}%"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(
                            view()
                                .w(px(42.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(pal::BORDER)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(px((42.0 * mic_pct / 100.0) as f32))
                                        .bg(pal::SUCCESS),
                                ),
                        )
                        .into_element()
                }))
                .child(dynamic(move || {
                    let (comp_on, has_profile, running) = comp_btn_memo.get();
                    let cc = c_comp.clone();
                    action_btn_flex(
                        if comp_on {
                            "声学补偿: 开"
                        } else {
                            "声学补偿: 关"
                        },
                        Some("sliders"),
                        if comp_on {
                            BtnTone::Primary
                        } else {
                            BtnTone::Outline
                        },
                        !has_profile || running,
                        false,
                        true,
                        move || {
                            cc.call_rtlink(
                                "acoustic.toggle_comp",
                                json!({"enabled": !comp_on}),
                                None,
                            );
                        },
                    )
                }))
                .child(dynamic(move || {
                    let (running, has_profile, allow_start) = run_btn_memo.get();
                    let cr = c_run.clone();
                    action_btn_flex(
                        if running {
                            "中止"
                        } else if has_profile {
                            "重新辨识"
                        } else {
                            "开始辨识"
                        },
                        Some(if running { "stop" } else { "activity" }),
                        if running {
                            BtnTone::Danger
                        } else {
                            BtnTone::Primary
                        },
                        !running && !allow_start,
                        false,
                        true,
                        move || {
                            if running {
                                cr.call_rtlink("acoustic.stop", json!({}), None);
                            } else {
                                cr.call_rtlink("acoustic.start", json!({}), None);
                            }
                        },
                    )
                })),
        );

    let plot_fast_memo = computed(move || {
        let fa = fast.get();
        let ac = &fa["sound"]["acoustic"];
        (
            ac["running"] == true,
            ac["compEnabled"] == true,
            (ac["currentHz"].as_f64().unwrap_or(0.0) * 10.0).round() as i64,
        )
    });

    let plot_empty_memo = computed(move || {
        let (running, _, _) = plot_fast_memo.get();
        if running {
            return false;
        }
        let lf = full.get();
        extract_plot_data(&lf["sound"]["acoustic"]).0.is_empty()
    });

    let plot_box = view()
        .relative()
        .flex_1()
        .w_full()
        .min_h(px(200.0))
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let nw = b.size.width.0.max(260.0);
                let nh = b.size.height.0.max(180.0);
                let (ow, oh) = canvas_size.get_untracked();
                if (nw - ow).abs() >= 1.5 || (nh - oh).abs() >= 1.5 {
                    canvas_size.set((nw, nh));
                }
            },
        )
        .child(
            canvas(move || {
                let (w, h) = canvas_size.get();
                let lf = full.get();
                let (running, comp_on, cur_hz_tenths) = plot_fast_memo.get();
                let cur_hz = cur_hz_tenths as f64 / 10.0;
                let ac_full = &lf["sound"]["acoustic"];
                let (points, peaks, target_curve, show_comp, _, start_hz, end_hz) =
                    extract_plot_data(ac_full);
                paint_acoustic_frf_canvas(
                    w,
                    h,
                    &points,
                    &peaks,
                    target_curve,
                    show_comp,
                    comp_on,
                    running,
                    cur_hz,
                    start_hz,
                    end_hz,
                    dark(),
                )
            })
            .size_full(),
        )
        .child(dynamic(move || {
            if !plot_empty_memo.get() {
                return view().into_element();
            }
            crate::ui::widgets::empty_state_overlay(
                "speaker",
                "连接电机并点击 开始辨识 采集声学频响曲线",
            )
        }));

    let kpi_strip = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .w_full()
        .px_3()
        .py_2()
        .gap_2()
        .bg(pal::card_subtle())
        .border_t_1()
        .border_color(pal::BORDER)
        .child(dynamic(move || {
            let lf = full.get();
            let prof = &lf["sound"]["acoustic"]["profile"];
            let has_prof = prof.is_object();
            let before = prof["flatnessBeforeDb"].as_f64().unwrap_or(0.0);
            let after = prof["flatnessAfterDb"].as_f64().unwrap_or(0.0);
            let snr = prof["avgSnrDb"].as_f64().unwrap_or(0.0);
            let bands = prof["filter"]["bands"].as_array().map_or(0, Vec::len);
            let makeup = prof["filter"]["makeupGainDb"].as_f64().unwrap_or(0.0);
            let top_peak = prof["resonances"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|p| Some((p["hz"].as_f64()?, p["prominenceDb"].as_f64()?)));

            let mk_kpi = |lbl: &str, val: String, accent: bool| {
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(pal::card_bg())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(lbl.to_owned())
                            .text_size(px(11.0))
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        text(val)
                            .app_class("tabular-nums")
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_family(pal::FONT_MONO)
                            .text_color(if accent {
                                pal::SUCCESS
                            } else {
                                pal::TEXT_PRIMARY
                            }),
                    )
            };

            let flat_txt = if has_prof {
                format!("±{before:.1} → ±{after:.1} dB")
            } else {
                "--".to_owned()
            };
            let peak_txt = match top_peak {
                Some((hz, pr)) => format!("{} (+{pr:.1} dB)", fmt_hz(hz)),
                None => "--".to_owned(),
            };
            let snr_txt = if has_prof {
                format!("{snr:.1} dB")
            } else {
                "--".to_owned()
            };
            let filt_txt = if has_prof {
                format!("{bands} 段 · {makeup:+.1} dB")
            } else {
                "--".to_owned()
            };

            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .w_full()
                .gap_2()
                .child(mk_kpi("平直度", flat_txt, has_prof && after < before))
                .child(mk_kpi("主共振峰", peak_txt, false))
                .child(mk_kpi("信噪比", snr_txt, false))
                .child(mk_kpi("逆补偿EQ", filt_txt, false))
                .into_element()
        }));

    view()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.))
        .child(header_bar)
        .child(plot_box)
        .child(kpi_strip)
        .into_element()
}

pub(super) fn render_sidebar_cards(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let full = ctx.link_full;
    let fast = ctx.link_fast;

    let running_sig = computed(move || fast.get()["sound"]["acoustic"]["running"] == true);
    let comp_on_sig = computed(move || fast.get()["sound"]["acoustic"]["compEnabled"] == true);
    let has_prof_sig = computed(move || fast.get()["sound"]["acoustic"]["hasProfile"] == true);
    let dev_id_sig = computed(move || {
        full.get()["sound"]["acoustic"]["deviceId"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    });
    let axis_sig = computed(move || {
        full.get()["sound"]["acoustic"]["config"]["axisMode"]
            .as_str()
            .unwrap_or("d")
            .to_owned()
    });
    let amp_sig = computed(move || {
        fast.get()["sound"]["acoustic"]["amplitudeA"]
            .as_f64()
            .or_else(|| full.get()["sound"]["acoustic"]["config"]["amplitudeA"].as_f64())
            .unwrap_or(0.45)
    });
    let points_sig = computed(move || {
        full.get()["sound"]["acoustic"]["config"]["points"]
            .as_u64()
            .unwrap_or(36)
            .to_string()
    });
    let band_preset_sig = computed(move || {
        let cfg = &full.get()["sound"]["acoustic"]["config"];
        let s = cfg["startHz"].as_f64().unwrap_or(120.0);
        let e = cfg["endHz"].as_f64().unwrap_or(6400.0);
        if (s - 180.0).abs() < 15.0 && (e - 4800.0).abs() < 200.0 {
            "vocal".to_owned()
        } else if s <= 105.0 && e >= 6700.0 {
            "wide".to_owned()
        } else {
            "std".to_owned()
        }
    });
    let target_sig = computed(move || {
        full.get()["sound"]["acoustic"]["config"]["targetCurve"]
            .as_str()
            .unwrap_or("natural")
            .to_owned()
    });
    let boost_sig = computed(move || {
        fast.get()["sound"]["acoustic"]["maxBoostDb"]
            .as_f64()
            .or_else(|| full.get()["sound"]["acoustic"]["config"]["maxBoostDb"].as_f64())
            .unwrap_or(7.5)
    });
    let cut_sig = computed(move || {
        fast.get()["sound"]["acoustic"]["maxCutDb"]
            .as_f64()
            .or_else(|| full.get()["sound"]["acoustic"]["config"]["maxCutDb"].as_f64())
            .unwrap_or(14.0)
    });

    let c_dev = c.clone();
    let c_ref = c.clone();
    let c_ax = c.clone();
    let c_band = c.clone();
    let c_pts = c.clone();
    let c_amp = c.clone();
    let c_toggle = c.clone();
    let c_tgt = c.clone();
    let c_boost = c.clone();
    let c_cut = c.clone();
    let c_saved = c.clone();

    let (_, amp_slider) = make_synced_slider(
        amp_sig.get_untracked(),
        amp_sig,
        computed(|| 2.0),
        Some(0.05),
        Some(3.0),
        Some(2.0),
        28.0,
        false,
        computed(|| "A".to_owned()),
        live_parameter(c_amp, "acoustic.set_params", "amplitudeA"),
    );

    let (_, boost_slider) = make_synced_slider(
        boost_sig.get_untracked(),
        boost_sig,
        computed(|| 12.0),
        Some(0.0),
        Some(12.0),
        None,
        28.0,
        false,
        computed(|| "dB".to_owned()),
        live_parameter(c_boost, "acoustic.set_params", "maxBoostDb"),
    );

    let (_, cut_slider) = make_synced_slider(
        cut_sig.get_untracked(),
        cut_sig,
        computed(|| 18.0),
        Some(0.0),
        Some(18.0),
        None,
        28.0,
        false,
        computed(|| "dB".to_owned()),
        live_parameter(c_cut, "acoustic.set_params", "maxCutDb"),
    );

    let live_devs_sig = computed(move || {
        full.get()["sound"]["audio"]["liveDevices"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    });
    let saved_profiles_sig = computed(move || {
        let lf = full.get();
        let ac = &lf["sound"]["acoustic"];
        (
            ac["profile"]["motorKey"].as_str().unwrap_or("").to_owned(),
            ac["savedProfiles"].as_array().cloned().unwrap_or_default(),
        )
    });

    let sweep_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .child(
                            text("收音麦克风")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(compact_btn("刷新", false, move || {
                            c_ref.call_rtlink("audio.live_devices", json!({}), None);
                        })),
                )
                .child(dynamic(move || {
                    let devs = live_devs_sig.get();
                    let cur_dev = dev_id_sig.get();
                    let mut opts = vec![json!({"value": "", "label": "默认麦克风"})];
                    for d in &devs {
                        if let (Some(id), Some(lbl)) = (d["id"].as_str(), d["label"].as_str()) {
                            opts.push(json!({"value": id, "label": lbl}));
                        }
                    }
                    let cd = c_dev.clone();
                    dropdown_select(&json!(cur_dev), &opts, "默认麦克风", 0.0, move |v| {
                        let s = v.as_str().unwrap_or("");
                        cd.call_rtlink("acoustic.set_params", json!({"deviceId": s}), None);
                    })
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text("注入轴")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || axis_sig.get(),
                    &[("d", "d 轴"), ("q", "q 轴"), ("split", "分频")],
                    true,
                    false,
                    move |v| {
                        c_ax.call_rtlink("acoustic.set_params", json!({"torqueAxis": v}), None);
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_0p5()
                .child(
                    text("扫频电流")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(amp_slider),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text("频段")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || band_preset_sig.get(),
                    &[("std", "标准"), ("vocal", "人声"), ("wide", "全频")],
                    true,
                    false,
                    move |v| {
                        let (s, e) = match v.as_str() {
                            "vocal" => (180.0, 4800.0),
                            "wide" => (100.0, 6800.0),
                            _ => (120.0, 6400.0),
                        };
                        c_band.call_rtlink(
                            "acoustic.set_params",
                            json!({"startHz": s, "endHz": e}),
                            None,
                        );
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text("频点数")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || points_sig.get(),
                    &[("24", "24"), ("36", "36"), ("48", "48")],
                    true,
                    false,
                    move |v| {
                        let n = v.parse::<u64>().unwrap_or(36);
                        c_pts.call_rtlink("acoustic.set_params", json!({"points": n}), None);
                    },
                )),
        )
        .into_element();

    let comp_header_right = Some(
        dynamic(move || {
            if !has_prof_sig.get() {
                status_badge("未辨识", "neutral")
            } else if comp_on_sig.get() {
                status_badge("已启用", "success")
            } else {
                status_badge("原声", "neutral")
            }
        })
        .into_element(),
    );

    let comp_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    text("启用声学补偿")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(toggle_reactive(
                    "acoustic-comp-enabled",
                    "声学补偿".into(),
                    move || comp_on_sig.get(),
                    move || !has_prof_sig.get() || running_sig.get(),
                    move |next| {
                        let on = *next;
                        c_toggle.call_rtlink("acoustic.toggle_comp", json!({"enabled": on}), None);
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text("目标曲线")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || target_sig.get(),
                    &[("flat", "平直"), ("natural", "自然"), ("vocal", "人声")],
                    true,
                    false,
                    move |v| {
                        c_tgt.call_rtlink("acoustic.set_params", json!({"targetCurve": v}), None);
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap_0p5()
                        .child(
                            text("最大增益")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(boost_slider),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap_0p5()
                        .child(
                            text("最大衰减")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(cut_slider),
                ),
        )
        .into_element();

    let saved_card = dynamic(move || {
        let (active_key, arr) = saved_profiles_sig.get();
        if arr.is_empty() {
            return view().into_element();
        }
        let mut list = view().flex().flex_col().w_full().gap_1p5();
        for item in &arr {
            let key = item["motorKey"].as_str().unwrap_or("").to_owned();
            let lbl = item["motorLabel"].as_str().unwrap_or(&key).to_owned();
            let after = item["flatnessAfterDb"].as_f64().unwrap_or(0.0);
            let is_active = key == active_key;
            let k_sel = key.clone();
            let k_del = key.clone();
            let cs = c_saved.clone();
            let cd = c_saved.clone();
            list = list.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded(px(6.0))
                    .bg(if is_active {
                        pal::brand_soft()
                    } else {
                        pal::card_subtle()
                    })
                    .border_1()
                    .border_color(if is_active {
                        pal::ACCENT_BLUE
                    } else {
                        pal::BORDER
                    })
                    .gap_1p5()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap_1p5()
                            .child(
                                text(lbl)
                                    .truncate()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(
                                text(format!("±{after:.1}dB"))
                                    .app_class("tabular-nums")
                                    .text_size(px(10.5))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED),
                            ),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(compact_btn(
                                if is_active { "当前" } else { "选用" },
                                is_active,
                                move || {
                                    cs.call_rtlink(
                                        "acoustic.select_profile",
                                        json!({"motorKey": k_sel}),
                                        None,
                                    );
                                },
                            ))
                            .child(compact_btn("删", false, move || {
                                cd.call_rtlink(
                                    "acoustic.delete_profile",
                                    json!({"motorKey": k_del}),
                                    None,
                                );
                            })),
                    ),
            );
        }
        section_card("已保存电机", "", None, list.into_element())
    });

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(section_card("扫频参数", "", None, sweep_body))
        .child(section_card("声学补偿", "", comp_header_right, comp_body))
        .child(saved_card)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_shared::sound::{
        AcousticProfile, AcousticSweepConfig, AcousticTargetCurve, analyze_step_capture,
        measure_noise_floor_rms, simulate_motor_acoustic_response,
    };

    #[test]
    fn extract_and_paint_acoustic_frf_handles_empty_and_calibrated_profile() {
        let empty = json!({
            "running": false,
            "config": {"startHz": 120.0, "endHz": 6400.0, "targetCurve": "natural"},
            "livePoints": [],
            "profile": null
        });
        let (pts, peaks, tgt, show_comp, _, s, e) = extract_plot_data(&empty);
        assert!(pts.is_empty());
        assert!(peaks.is_empty());
        assert!(!show_comp);
        let _ = paint_acoustic_frf_canvas(
            640.0, 320.0, &pts, &peaks, tgt, show_comp, false, false, 0.0, s, e, true,
        );

        let cfg = AcousticSweepConfig {
            points: 20,
            target_curve: AcousticTargetCurve::Flat,
            ..AcousticSweepConfig::default()
        };
        let freqs = cfg.frequencies();
        let silence = simulate_motor_acoustic_response(0.0, 0.45, 4800, 16_000.0, 9);
        let noise_rms = measure_noise_floor_rms(&silence, 16_000.0, &freqs);
        let raw_pts: Vec<_> = freqs
            .iter()
            .enumerate()
            .map(|(i, &hz)| {
                let cap = simulate_motor_acoustic_response(hz, 0.45, 2000, 16_000.0, 50 + i as u64);
                analyze_step_capture(&cap, 16_000.0, hz, noise_rms[i])
            })
            .collect();
        let prof = AcousticProfile::from_sweep(
            "uid:TEST".into(),
            "NEO-Test".into(),
            1_700_000_000_000,
            16_000,
            cfg,
            raw_pts,
            true,
        );
        let full_ac = json!({
            "running": false,
            "compEnabled": true,
            "config": cfg,
            "livePoints": [],
            "profile": prof
        });
        let (pts, peaks, tgt, show_comp, _, s, e) = extract_plot_data(&full_ac);
        assert_eq!(pts.len(), 20);
        assert!(show_comp);
        assert!(!peaks.is_empty());
        let _ = paint_acoustic_frf_canvas(
            720.0, 360.0, &pts, &peaks, tgt, show_comp, true, false, 0.0, s, e, false,
        );
    }

    #[test]
    fn start_and_stop_buttons_do_not_remount_on_fast_telemetry_ticks() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
            element::Root,
        };

        type StepFn = Box<dyn FnOnce(&StudioCtx)>;
        thread_local! {
            static STEP: std::cell::RefCell<Option<StepFn>> =
                const { std::cell::RefCell::new(None) };
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct AcousticHeaderProps {}

        #[component]
        fn AcousticHeaderDemo(
            _props: AcousticHeaderProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({}), true);
            ctx.link_full.set(Rc::new(json!({
                "connected": true,
                "transport": "debugger",
                "sound": {
                    "audio": {"supported": true, "transportSupported": true},
                    "acoustic": {
                        "running": false,
                        "phase": "idle",
                        "hasProfile": false,
                        "compEnabled": false,
                        "motorLabel": "NEO-Test",
                        "config": {"startHz": 120.0, "endHz": 6400.0, "targetCurve": "natural"},
                        "livePoints": [],
                        "profile": null
                    }
                }
            })));
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "transport": "debugger",
                "revision": 1,
                "txpdoValues": {"motor_position_rad": 0.1},
                "sound": {
                    "acoustic": {
                        "running": false,
                        "phase": "idle",
                        "progressPct": 0.0,
                        "micLevelPct": 0.0,
                        "currentHz": 0.0,
                        "currentStep": 0,
                        "totalSteps": 0,
                        "hasProfile": false,
                        "compEnabled": false
                    }
                }
            })));
            let canvas_size = signal((640.0_f32, 320.0_f32));
            let c_drv = ctx.clone();
            view()
                .flex()
                .flex_col()
                .size_full()
                .child(view().test_id("acoustic-driver").on_press(move || {
                    if let Some(f) = STEP.with(|slot| slot.borrow_mut().take()) {
                        f(&c_drv);
                    }
                }))
                .child(render_workspace(&ctx, canvas_size, true, true, true))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(520.0)));
        core.mount_root(&Root::new::<AcousticHeaderDemo>(
            AcousticHeaderProps::default,
        ));
        let mut items = core.commit().expect("initial mount").items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("acoustic-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver node");

        let find_live_text_id =
            |core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str| -> NodeId {
                items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        MountItem::Text { id, text, .. }
                            if text.text.as_str() == needle && core.measure(*id).is_some() =>
                        {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing live text node {needle:?}"))
            };

        fn run_step(
            core: &mut Core<ApproxTextEngine>,
            driver: NodeId,
            items: &mut Vec<MountItem>,
            f: impl FnOnce(&StudioCtx) + 'static,
        ) {
            STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(f)));
            assert!(core.component_event(
                driver,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            if let Some(batch) = core.commit() {
                items.extend(batch.items);
            }
        }

        let start_id_before = find_live_text_id(&core, &items, "开始辨识");
        let comp_id_before = find_live_text_id(&core, &items, "声学补偿: 关");

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "transport": "debugger",
                "revision": 2,
                "txpdoValues": {"motor_position_rad": 0.25},
                "sound": {
                    "acoustic": {
                        "running": false,
                        "phase": "idle",
                        "progressPct": 0.0,
                        "micLevelPct": 0.0,
                        "currentHz": 0.0,
                        "currentStep": 0,
                        "totalSteps": 0,
                        "hasProfile": false,
                        "compEnabled": false
                    }
                }
            })));
        });

        assert_eq!(
            find_live_text_id(&core, &items, "开始辨识"),
            start_id_before,
            "start button must not remount on fast telemetry ticks"
        );
        assert_eq!(
            find_live_text_id(&core, &items, "声学补偿: 关"),
            comp_id_before,
            "comp button must not remount on fast telemetry ticks"
        );

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "transport": "debugger",
                "revision": 3,
                "txpdoValues": {"motor_position_rad": 0.26},
                "sound": {
                    "acoustic": {
                        "running": true,
                        "phase": "sweeping",
                        "progressPct": 12.0,
                        "micLevelPct": 35.0,
                        "currentHz": 440.0,
                        "currentStep": 4,
                        "totalSteps": 36,
                        "hasProfile": false,
                        "compEnabled": false
                    }
                }
            })));
        });
        let stop_id_before = find_live_text_id(&core, &items, "中止");

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "transport": "debugger",
                "revision": 4,
                "txpdoValues": {"motor_position_rad": 0.28},
                "sound": {
                    "acoustic": {
                        "running": true,
                        "phase": "sweeping",
                        "progressPct": 28.0,
                        "micLevelPct": 62.0,
                        "currentHz": 880.0,
                        "currentStep": 9,
                        "totalSteps": 36,
                        "hasProfile": false,
                        "compEnabled": false
                    }
                }
            })));
        });

        assert_eq!(
            find_live_text_id(&core, &items, "中止"),
            stop_id_before,
            "stop button must not remount as sweep progress/mic meters update"
        );
    }

    #[test]
    fn playback_snapshot_projects_exact_acoustic_slider_params_from_full_state() {
        let full_midi = json!({
            "acoustic": {
                "running": true,
                "phase": "sweeping",
                "progressPct": 25.0,
                "currentHz": 440.0,
                "currentStep": 9,
                "totalSteps": 36,
                "micLevelPct": 40.0,
                "compEnabled": false,
                "hasProfile": false,
                "config": {
                    "amplitudeA": 0.7491,
                    "maxBoostDb": 7.542,
                    "maxCutDb": 14.128
                },
                "livePoints": [{"hz": 120.0}, {"hz": 150.0}],
                "profile": null,
                "savedProfiles": [],
                "error": null
            }
        });
        let snap = super::playback_snapshot(&full_midi);
        let ac = &snap["acoustic"];
        assert_eq!(ac["amplitudeA"].as_f64(), Some(0.7491));
        assert_eq!(ac["maxBoostDb"].as_f64(), Some(7.542));
        assert_eq!(ac["maxCutDb"].as_f64(), Some(14.128));
        assert_eq!(ac["liveCount"].as_u64(), Some(2));
        assert!(ac.get("livePoints").is_none());
        assert!(ac.get("savedProfiles").is_none());
    }
}
