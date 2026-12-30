mod bode_canvas;
mod nyquist_canvas;

use super::*;
use crate::ui::{
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_flex, choice_bar_reactive, compact_icon_btn_stateful,
        dropdown_select, instrument_panel, num_input_box, section_card, status_badge,
        toggle_reactive,
    },
};
use bode_canvas::{BodeRenderInput, paint_bode_canvas};
use nsh_base::button;
use nsh_core::element::canvas;
use nyquist_canvas::{NyquistRenderInput, paint_nyquist_canvas};
use rt_shared::sysid::{
    SysIdConfig, SysIdMetrics, SysIdPoint, SysIdPreset, SysIdSnapshot, SysIdSpacing, SysIdViewMode,
    derived_points,
};
use std::cell::RefCell;

#[derive(Clone, PartialEq)]
struct SysIdControlState {
    connected: bool,
    effort_unit: String,
    running: bool,
    phase: String,
    config: SysIdConfig,
    grid_count: usize,
    estimated_total_s: f64,
}

#[derive(Clone, PartialEq)]
struct SysIdViewState {
    connected: bool,
    effort_unit: String,
    running: bool,
    phase: String,
    config: SysIdConfig,
    grid_count: usize,
    estimated_total_s: f64,
    step_index: usize,
    total_steps: usize,
    current_hz: f64,
    in_settle: bool,
    progress_pct: f64,
    points: Rc<Vec<SysIdPoint>>,
    metrics: SysIdMetrics,
    reference: Option<Rc<SysIdSnapshot>>,
}

fn loop_options() -> Vec<Value> {
    SysIdPreset::ALL
        .into_iter()
        .map(|preset| {
            json!({
                "value": preset.as_str(),
                "label": preset.label(),
                "note": preset.note()
            })
        })
        .collect()
}

fn excitation_native_unit(preset: SysIdPreset, effort_unit: &str) -> &str {
    match preset {
        SysIdPreset::IqClosed if !effort_unit.is_empty() => effort_unit,
        other => other.native_unit(),
    }
}

fn fmt_opt_hz(v: Option<f64>) -> String {
    match v {
        Some(f) if f >= 1000.0 => format!("{:.2} kHz", f / 1000.0),
        Some(f) if f >= 10.0 => format!("{f:.2} Hz"),
        Some(f) => format!("{f:.3} Hz"),
        None => "-".into(),
    }
}

fn fmt_opt_db(v: Option<f64>) -> String {
    v.map(|d| format!("{d:+.2} dB"))
        .unwrap_or_else(|| "-".into())
}

fn fmt_opt_deg(v: Option<f64>) -> String {
    v.map(|d| format!("{d:.1}°")).unwrap_or_else(|| "-".into())
}

fn fmt_opt_coh(v: Option<f64>) -> String {
    v.map(|c| format!("{c:.3}")).unwrap_or_else(|| "-".into())
}

fn metric_tile(label: &'static str, value: String, tone: &'static str) -> AnyElement {
    let val_color = match tone {
        "success" => pal::SUCCESS,
        "warning" => pal::WARNING,
        "danger" => pal::DANGER,
        _ => pal::TEXT_PRIMARY,
    };
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(104.0))
        .px_2p5()
        .py_1p5()
        .gap_0p5()
        .rounded(px(6.0))
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .child(text(label).text_size(px(10.5)).text_color(pal::TEXT_MUTED))
        .child(
            text(value)
                .app_class("tabular-nums")
                .font_family(pal::FONT_MONO)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(val_color),
        )
        .into_element()
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let chart_kind = signal("bode".to_owned());
    let view_mode_sig = signal("measured".to_owned());
    let plot_size = signal((640.0_f32, 420.0_f32));
    let hover_pos = signal(None::<(f32, f32)>);

    let c_hz = ctx.clone();
    let sample_hz_memo = computed(move || {
        c_hz.link_fast.get()["actualSampleHz"]
            .as_f64()
            .unwrap_or(0.0)
            .round()
    });

    let c_meta = ctx.clone();
    let points_cache: RefCell<(usize, Option<f64>, Rc<Vec<SysIdPoint>>)> =
        RefCell::new((0, None, Rc::new(Vec::new())));
    let ref_cache: RefCell<(String, usize, Option<Rc<SysIdSnapshot>>)> =
        RefCell::new((String::new(), 0, None));
    let state_memo = computed(move || {
        let full = c_meta.link_full.get();
        let fast = c_meta.link_fast.get();
        let connected = fast["connected"].as_bool() == Some(true);
        let effort_unit = fast["effortUnit"]
            .as_str()
            .or_else(|| full["effortUnit"].as_str())
            .unwrap_or("A")
            .to_owned();
        let s = if fast.get("sysid").is_some_and(Value::is_object) {
            &fast["sysid"]
        } else {
            &full["sysid"]
        };
        let mut config =
            serde_json::from_value::<SysIdConfig>(s["config"].clone()).unwrap_or_default();
        config.sanitize();

        let pts_arr = s["points"].as_array();
        let pts_len = pts_arr.map_or(0, Vec::len);
        let last_pt_hz = pts_arr
            .and_then(|a| a.last())
            .and_then(|p| p["hz"].as_f64());
        let points = {
            let mut pc = points_cache.borrow_mut();
            if pc.0 == pts_len && pc.1 == last_pt_hz {
                Rc::clone(&pc.2)
            } else {
                let parsed = Rc::new(
                    serde_json::from_value::<Vec<SysIdPoint>>(s["points"].clone())
                        .unwrap_or_default(),
                );
                *pc = (pts_len, last_pt_hz, Rc::clone(&parsed));
                parsed
            }
        };

        let metrics =
            serde_json::from_value::<SysIdMetrics>(s["metrics"].clone()).unwrap_or_default();

        let reference = if s["reference"].is_object() {
            let r_lbl = s["reference"]["label"].as_str().unwrap_or("").to_owned();
            let r_len = s["reference"]["points"].as_array().map_or(0, Vec::len);
            let mut rc = ref_cache.borrow_mut();
            if rc.0 == r_lbl && rc.1 == r_len && rc.2.is_some() {
                rc.2.clone()
            } else {
                let parsed = serde_json::from_value::<SysIdSnapshot>(s["reference"].clone())
                    .ok()
                    .map(Rc::new);
                *rc = (r_lbl, r_len, parsed.clone());
                parsed
            }
        } else {
            *ref_cache.borrow_mut() = (String::new(), 0, None);
            None
        };

        SysIdViewState {
            connected,
            effort_unit,
            running: s["running"].as_bool().unwrap_or(false),
            phase: s["phase"].as_str().unwrap_or("idle").to_owned(),
            grid_count: s["gridCount"]
                .as_u64()
                .unwrap_or(config.frequency_grid().len() as u64) as usize,
            estimated_total_s: s["estimatedTotalS"]
                .as_f64()
                .unwrap_or_else(|| config.estimated_total_s()),
            step_index: s["stepIndex"].as_u64().unwrap_or(0) as usize,
            total_steps: s["totalSteps"].as_u64().unwrap_or(0) as usize,
            current_hz: s["currentHz"].as_f64().unwrap_or(0.0),
            in_settle: s["inSettle"].as_bool().unwrap_or(false),
            progress_pct: s["progressPct"].as_f64().unwrap_or(0.0),
            config,
            points,
            metrics,
            reference,
        }
    });

    let derived_memo = computed(move || {
        let st = state_memo.get();
        let vm = SysIdViewMode::parse(&view_mode_sig.get());
        let pts = Rc::new(derived_points(&st.points, vm));
        let ref_pts = Rc::new(
            st.reference
                .as_ref()
                .map(|r| derived_points(&r.points, vm))
                .unwrap_or_default(),
        );
        (vm, pts, ref_pts)
    });

    let ctrl_memo = computed(move || {
        let st = state_memo.get();
        SysIdControlState {
            connected: st.connected,
            effort_unit: st.effort_unit,
            running: st.running,
            phase: st.phase,
            config: st.config,
            grid_count: st.grid_count,
            estimated_total_s: st.estimated_total_s,
        }
    });

    let c = ctx.clone();
    instrument_panel(move || {
        let c_vis = c.clone();
        let visual = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.0))
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(choice_bar_reactive(
                                move || chart_kind.get(),
                                &[("bode", "伯德图"), ("nyquist", "奈奎斯特图")],
                                false,
                                true,
                                move |next| chart_kind.set(next),
                            ))
                            .child(view().w(px(1.0)).h(px(16.0)).bg(pal::BORDER))
                            .child(choice_bar_reactive(
                                move || view_mode_sig.get(),
                                &[
                                    ("measured", "闭环 T"),
                                    ("open_loop", "开环 L"),
                                    ("sensitivity", "灵敏度 S"),
                                ],
                                false,
                                true,
                                move |next| view_mode_sig.set(next),
                            )),
                    )
                    .child(dynamic(move || {
                        let st = state_memo.get();
                        let has_pts = !st.points.is_empty();
                        let has_ref = st.reference.is_some();
                        let c_pin = c_vis.clone();
                        let c_unpin = c_vis.clone();
                        let c_csv = c_vis.clone();
                        let c_clr = c_vis.clone();
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(action_btn(
                                if has_ref {
                                    "更新对比"
                                } else {
                                    "存为对比"
                                },
                                Some("layers"),
                                BtnTone::Outline,
                                !has_pts || st.running,
                                move || {
                                    c_pin.call_rtlink(
                                        "sysid.pin_reference",
                                        json!({}),
                                        Some("已固定为对比参考曲线"),
                                    );
                                },
                            ))
                            .when(has_ref, |row| {
                                row.child(action_btn(
                                    "清除对比",
                                    Some("x"),
                                    BtnTone::Outline,
                                    false,
                                    move || {
                                        c_unpin.call_rtlink(
                                            "sysid.clear_reference",
                                            json!({}),
                                            None,
                                        );
                                    },
                                ))
                            })
                            .child(action_btn(
                                "导出 CSV",
                                Some("download"),
                                BtnTone::Outline,
                                !has_pts,
                                move || {
                                    c_csv.call_rtlink(
                                        "sysid.export_csv",
                                        json!({}),
                                        Some("频响数据已导出"),
                                    );
                                },
                            ))
                            .child(compact_icon_btn_stateful(
                                "trash",
                                "清空辨识数据",
                                false,
                                !has_pts || st.running,
                                move || {
                                    c_clr.call_rtlink("sysid.clear", json!({}), None);
                                },
                            ))
                            .into_element()
                    })),
            )
            .child(dynamic(move || {
                let st = state_memo.get();
                let m = &st.metrics;
                let vm = SysIdViewMode::parse(&view_mode_sig.get());
                let coh_tone = match m.mean_coherence {
                    Some(c) if c >= 0.85 => "success",
                    Some(c) if c >= 0.6 => "warning",
                    Some(_) => "danger",
                    None => "neutral",
                };
                let tiles = match vm {
                    SysIdViewMode::Measured => vec![
                        metric_tile("-3 dB 带宽", fmt_opt_hz(m.bandwidth_3db_hz), "neutral"),
                        metric_tile(
                            "谐振峰值",
                            match (m.peak_gain_db, m.peak_freq_hz) {
                                (Some(db), Some(f)) => format!("{db:+.2} dB @ {f:.1} Hz"),
                                _ => "-".into(),
                            },
                            match m.peak_gain_db {
                                Some(db) if db > 6.0 => "danger",
                                Some(db) if db > 3.0 => "warning",
                                _ => "neutral",
                            },
                        ),
                        metric_tile("低频增益", fmt_opt_db(m.dc_gain_db), "neutral"),
                        metric_tile("平均相干度 γ²", fmt_opt_coh(m.mean_coherence), coh_tone),
                    ],
                    SysIdViewMode::OpenLoop => {
                        let pm_tone = match m.phase_margin_deg {
                            Some(pm) if pm >= 40.0 => "success",
                            Some(pm) if pm >= 20.0 => "warning",
                            Some(_) => "danger",
                            None => "neutral",
                        };
                        let gm_tone = match m.gain_margin_db {
                            Some(gm) if gm >= 6.0 => "success",
                            Some(gm) if gm >= 2.0 => "warning",
                            Some(_) => "danger",
                            None => "neutral",
                        };
                        vec![
                            metric_tile("截止频率 fc", fmt_opt_hz(m.crossover_hz), "neutral"),
                            metric_tile("相位裕度 PM", fmt_opt_deg(m.phase_margin_deg), pm_tone),
                            metric_tile("幅值裕度 GM", fmt_opt_db(m.gain_margin_db), gm_tone),
                            metric_tile("平均相干度 γ²", fmt_opt_coh(m.mean_coherence), coh_tone),
                        ]
                    }
                    SysIdViewMode::Sensitivity => {
                        let ms_tone = match m.sensitivity_peak_db {
                            Some(ms) if ms <= 6.0 => "success",
                            Some(ms) if ms <= 9.0 => "warning",
                            Some(_) => "danger",
                            None => "neutral",
                        };
                        vec![
                            metric_tile(
                                "灵敏度峰值 Ms",
                                fmt_opt_db(m.sensitivity_peak_db),
                                ms_tone,
                            ),
                            metric_tile("峰值频率", fmt_opt_hz(m.sensitivity_peak_hz), "neutral"),
                            metric_tile(
                                "低频抑扰",
                                fmt_opt_db(m.low_freq_sensitivity_db),
                                "neutral",
                            ),
                            metric_tile("平均相干度 γ²", fmt_opt_coh(m.mean_coherence), coh_tone),
                        ]
                    }
                };
                let mut row = view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(pal::BORDER);
                for tile in tiles {
                    row = row.child(tile);
                }
                row.into_element()
            }))
            .child(
                view()
                    .relative()
                    .flex_1()
                    .min_h(px(220.0))
                    .w_full()
                    .overflow_hidden()
                    .cursor(Cursor::Crosshair)
                    .on_layout(
                        move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                            let next = (
                                b.size.width.0.round().max(300.0),
                                b.size.height.0.round().max(220.0),
                            );
                            if plot_size.get_untracked() != next {
                                plot_size.set(next);
                            }
                        },
                    )
                    .on_mouse_move(move |e: &MouseEvent| {
                        hover_pos.set(Some((e.position.x.0, e.position.y.0)));
                    })
                    .on_mouse_leave(move |_: &MouseEvent| {
                        hover_pos.set(None);
                    })
                    .child(
                        canvas(move || {
                            let st = state_memo.get();
                            let (vm, pts, ref_pts) = derived_memo.get();
                            let (w, h) = plot_size.get();
                            if chart_kind.get() == "nyquist" {
                                paint_nyquist_canvas(&NyquistRenderInput {
                                    width: w,
                                    height: h,
                                    points: &pts,
                                    ref_points: &ref_pts,
                                    hover_pos: hover_pos.get(),
                                    is_dark: dark(),
                                })
                            } else {
                                paint_bode_canvas(&BodeRenderInput {
                                    width: w,
                                    height: h,
                                    points: &pts,
                                    ref_points: &ref_pts,
                                    metrics: &st.metrics,
                                    view_mode: vm,
                                    start_hz: st.config.start_hz,
                                    end_hz: st.config.end_hz,
                                    running: st.running,
                                    current_hz: st.current_hz,
                                    in_settle: st.in_settle,
                                    hover_x: hover_pos.get().map(|(x, _)| x),
                                    is_dark: dark(),
                                })
                            }
                        })
                        .size_full(),
                    )
                    .child(dynamic(move || {
                        let st = state_memo.get();
                        if !st.points.is_empty() || st.reference.is_some() || st.running {
                            return view().into_element();
                        }
                        crate::ui::widgets::empty_state_overlay("bode", "暂无频率响应曲线")
                    })),
            )
            .child(dynamic(move || {
                let st = state_memo.get();
                let preset = st.config.preset;
                let live_hz = sample_hz_memo.get();
                let fs_txt = st
                    .metrics
                    .mean_sample_hz
                    .filter(|&v| v > 1.0)
                    .or_else(|| (live_hz > 1.0).then_some(live_hz))
                    .map(|fs| format!("采样 {fs:.0} Hz · 奈奎斯特 {:.0} Hz", fs * 0.5))
                    .unwrap_or_else(|| "采样率待连接".into());
                let ref_txt = st
                    .reference
                    .as_ref()
                    .map(|r| format!("对比参考: {} ({})", r.label, r.points.len()))
                    .unwrap_or_default();
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .bg(pal::card_subtle())
                    .border_t_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(format!("{} · {}", preset.label(), preset.note()))
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    )
                    .when(!ref_txt.is_empty(), |row| {
                        row.child(text(ref_txt).text_xs().text_color(pal::WARNING))
                    })
                    .child(
                        text(fs_txt)
                            .app_class("tabular-nums")
                            .font_family(pal::FONT_MONO)
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                    )
                    .into_element()
            }))
            .into_element();

        let c_ctrl = c.clone();
        let controls = dynamic(move || {
            let st = ctrl_memo.get();
            let units = c_ctrl.display_units.get();
            let cfg = st.config.clone();
            let locked = st.running;
            let native_unit = excitation_native_unit(cfg.preset, &st.effort_unit);
            let (exc_unit, exc_scale) = units.convert_unit(native_unit);

            let c_loop = c_ctrl.clone();
            let loop_dd = view()
                .w_full()
                .opacity(if locked { 0.55 } else { 1.0 })
                .pointer_events(if locked {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                })
                .child(dropdown_select(
                    &json!(cfg.preset.as_str()),
                    &loop_options(),
                    "选择辨识环路",
                    0.0,
                    move |v| {
                        if !locked {
                            c_loop.call_rtlink("sysid.set_params", json!({"preset": v}), None);
                        }
                    },
                ))
                .into_element();

            let mk_num = |label: &'static str,
                          key: &'static str,
                          val: f64,
                          unit: &str,
                          scale: f64,
                          lo: Option<f64>,
                          hi: Option<f64>,
                          is_int: bool,
                          header_extra: Option<AnyElement>|
             -> AnyElement {
                let c_num = c_ctrl.clone();
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(110.0))
                    .gap_1()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .h(px(20.0))
                            .child(
                                text(label)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .when_some(header_extra, |r, el| r.child(el)),
                    )
                    .child(num_input_box(
                        Some(val * scale),
                        unit,
                        lo.map(|v| v * scale),
                        false,
                        hi.map(|v| v * scale),
                        locked,
                        move |n| {
                            let native = if scale == 1.0 { n } else { n / scale };
                            let mut patch = serde_json::Map::new();
                            let out = if is_int {
                                json!(native.round() as i64)
                            } else {
                                json!(native)
                            };
                            patch.insert(key.into(), out);
                            c_num.call_rtlink("sysid.set_params", Value::Object(patch), None);
                        },
                    ))
                    .into_element()
            };

            let c_sp = c_ctrl.clone();
            let cur_spacing = cfg.spacing.as_str().to_owned();
            let spacing_bar = view()
                .w_full()
                .opacity(if locked { 0.55 } else { 1.0 })
                .pointer_events(if locked {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                })
                .child(choice_bar_reactive(
                    move || cur_spacing.clone(),
                    &[("log", "对数步进"), ("linear", "线性步长")],
                    true,
                    true,
                    move |next| {
                        if !locked {
                            c_sp.call_rtlink("sysid.set_params", json!({"spacing": next}), None);
                        }
                    },
                ));

            let c_cap = c_ctrl.clone();
            let cap_disabled = !st.connected || locked;
            let capture_btn = button()
                .disabled(cap_disabled)
                .flex()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .px_1p5()
                .gap_1()
                .rounded(px(5.0))
                .bg(pal::RAISED_BG)
                .border_1()
                .border_color(pal::control_border())
                .cursor(if cap_disabled {
                    Cursor::Default
                } else {
                    Cursor::Pointer
                })
                .opacity(if cap_disabled { 0.5 } else { 1.0 })
                .on_press(move || {
                    if !cap_disabled {
                        c_cap.call_rtlink("sysid.capture_offset", json!({}), None);
                    }
                })
                .child(icon_svg("target", 10.5).text_color(pal::TEXT_SECONDARY))
                .child(text("当前值").text_size(px(10.5)).text_color(pal::TEXT_SECONDARY))
                .into_element();

            let c_auto = c_ctrl.clone();
            let auto_disable_val = cfg.auto_disable;
            let auto_disable_cell = view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(110.0))
                .gap_1()
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(20.0))
                        .child(
                            text("完成后失能")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                )
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .h(px(30.0))
                        .px_2p5()
                        .rounded(px(7.0))
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(if auto_disable_val { "自动失能" } else { "保持使能" })
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(toggle_reactive(
                            "sysid-auto-disable",
                            "扫频完成后自动失能".into(),
                            move || auto_disable_val,
                            move || locked,
                            move |v| {
                                c_auto.call_rtlink(
                                    "sysid.set_params",
                                    json!({"autoDisable": *v}),
                                    None,
                                );
                            },
                        )),
                );

            let sweep_hdr = Some(
                text(format!(
                    "{} 点 · {:.1} s",
                    st.grid_count, st.estimated_total_s
                ))
                .app_class("tabular-nums")
                .font_family(pal::FONT_MONO)
                .text_xs()
                .text_color(pal::TEXT_MUTED)
                .into_element(),
            );

            let end_hz_for_warn = cfg.end_hz;
            let sweep_body = view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(spacing_bar)
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(mk_num(
                            "起始频率",
                            "startHz",
                            cfg.start_hz,
                            "Hz",
                            1.0,
                            Some(0.05),
                            Some(2000.0),
                            false,
                            None,
                        ))
                        .child(mk_num(
                            "终止频率",
                            "endHz",
                            cfg.end_hz,
                            "Hz",
                            1.0,
                            Some(0.1),
                            Some(2000.0),
                            false,
                            None,
                        )),
                )
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(if cfg.spacing == SysIdSpacing::Log {
                            mk_num(
                                "频率点数",
                                "points",
                                f64::from(cfg.points),
                                "点",
                                1.0,
                                Some(2.0),
                                Some(200.0),
                                true,
                                None,
                            )
                        } else {
                            mk_num(
                                "频率步长",
                                "stepHz",
                                cfg.step_hz,
                                "Hz",
                                1.0,
                                Some(0.05),
                                Some(500.0),
                                false,
                                None,
                            )
                        })
                        .child(mk_num(
                            "单点时长",
                            "dwellS",
                            cfg.dwell_s,
                            "s",
                            1.0,
                            Some(0.1),
                            Some(30.0),
                            false,
                            None,
                        )),
                )
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(mk_num(
                            "激励幅值",
                            "amplitude",
                            cfg.amplitude,
                            &exc_unit,
                            exc_scale,
                            Some(0.001),
                            Some(1000.0),
                            false,
                            None,
                        ))
                        .child(mk_num(
                            "直流偏置",
                            "offset",
                            cfg.offset,
                            &exc_unit,
                            exc_scale,
                            None,
                            None,
                            false,
                            Some(capture_btn),
                        )),
                )
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(mk_num(
                            "稳定舍弃",
                            "settleS",
                            cfg.settle_s,
                            "s",
                            1.0,
                            Some(0.0),
                            Some(10.0),
                            false,
                            None,
                        ))
                        .child(auto_disable_cell),
                )
                .child(dynamic(move || {
                    let live = state_memo.get();
                    let live_hz = sample_hz_memo.get();
                    let warn =
                        live.connected && live_hz > 10.0 && end_hz_for_warn > live_hz * 0.35;
                    if !warn {
                        return view().into_element();
                    }
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .items_start()
                        .w_full()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .gap_1p5()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(6.0))
                        .bg(pal::WARNING_SOFT)
                        .border_1()
                        .border_color(pal::WARNING_BORDER)
                        .child(
                            icon_svg("triangle-alert", 13.0)
                                .flex_shrink_0()
                                .mt(px(1.5))
                                .text_color(pal::WARNING),
                        )
                        .child(
                            text(format!(
                                "终止频率接近当前采样率 ({live_hz:.0} Hz) 混叠区, 建议提高采样率或降低终止频率"
                            ))
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .text_color(pal::WARNING),
                        )
                        .into_element()
                }))
                .into_element();

            let (badge_lbl, badge_tone) = match st.phase.as_str() {
                "enabling" => ("等待使能", "info"),
                "running" => ("扫频中", "info"),
                "completed" => ("已完成", "success"),
                "aborted" => ("已中止", "warning"),
                _ => ("空闲", "neutral"),
            };
            let run_hdr = Some(status_badge(badge_lbl, badge_tone));
            let c_start = c_ctrl.clone();
            let c_stop = c_ctrl.clone();
            let run_body = view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2()
                .child(
                    view()
                        .test_id("sysid-aliasing-warn")
                        .flex()
                        .flex_row()
                        .w_full()
                        .child(if st.running {
                            action_btn_flex(
                                "停止扫频",
                                Some("stop"),
                                BtnTone::Danger,
                                false,
                                true,
                                false,
                                move || {
                                    c_stop.call_rtlink("sysid.stop", json!({}), None);
                                },
                            )
                        } else {
                            action_btn_flex(
                                "开始扫频",
                                Some("play"),
                                BtnTone::Primary,
                                !st.connected,
                                true,
                                false,
                                move || {
                                    c_start.call_rtlink("sysid.start", json!({}), None);
                                },
                            )
                        }),
                )
                .when(st.running, |col| {
                    col.child(dynamic(move || {
                        let live = state_memo.get();
                        let pct = live.progress_pct.clamp(0.0, 100.0) as f32;
                        let stage = if live.phase == "enabling" {
                            "正在切换模式并等待使能...".to_owned()
                        } else {
                            format!(
                                "{pct:.0}% · 频点 {}/{} · {:.2} Hz · {}",
                                (live.step_index + 1).min(live.total_steps.max(1)),
                                live.total_steps.max(1),
                                live.current_hz,
                                if live.in_settle { "稳定中" } else { "采集中" }
                            )
                        };
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap_1()
                            .child(
                                view()
                                    .w_full()
                                    .h(px(5.5))
                                    .rounded_full()
                                    .bg(pal::MUTED_BG)
                                    .overflow_hidden()
                                    .child(
                                        view()
                                            .h_full()
                                            .w(relative(pct / 100.0))
                                            .bg(pal::ACCENT_BLUE),
                                    ),
                            )
                            .child(
                                text(stage)
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                            .into_element()
                    }))
                })
                .into_element();

            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(section_card("辨识环路", "", None, loop_dd))
                .child(section_card("扫频参数", "", sweep_hdr, sweep_body))
                .child(section_card("扫频执行", "", run_hdr, run_body))
                .into_element()
        })
        .into_element();

        (visual, controls)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_shared::sysid::compute_metrics;

    #[test]
    fn loop_options_cover_all_five_closed_loops_in_order() {
        let opts = loop_options();
        let values: Vec<_> = opts.iter().filter_map(|o| o["value"].as_str()).collect();
        assert_eq!(
            values,
            vec![
                "position_closed",
                "velocity_closed",
                "torque_closed",
                "iq_closed",
                "id_closed",
            ]
        );
    }

    #[test]
    fn bode_and_nyquist_canvases_paint_all_views_without_panicking() {
        let points: Vec<SysIdPoint> = [0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0]
            .into_iter()
            .map(|hz| {
                let x = hz / 10.0;
                let denom = 1.0 + x * x;
                let re = 1.0 / denom;
                let im = -x / denom;
                SysIdPoint {
                    hz,
                    re,
                    im,
                    mag_db: 20.0 * re.hypot(im).log10(),
                    phase_deg: im.atan2(re).to_degrees(),
                    coherence: 0.99,
                    input_amp: 1.0,
                    output_amp: re.hypot(im),
                    samples: 400,
                    sample_hz: 1000.0,
                }
            })
            .collect();
        let metrics = compute_metrics(&points);
        for vm in [
            SysIdViewMode::Measured,
            SysIdViewMode::OpenLoop,
            SysIdViewMode::Sensitivity,
        ] {
            let derived = derived_points(&points, vm);
            let _ = paint_bode_canvas(&BodeRenderInput {
                width: 720.0,
                height: 460.0,
                points: &derived,
                ref_points: &derived,
                metrics: &metrics,
                view_mode: vm,
                start_hz: 0.5,
                end_hz: 50.0,
                running: true,
                current_hz: 5.0,
                in_settle: false,
                hover_x: Some(320.0),
                is_dark: true,
            })
            .finish();
            let _ = paint_nyquist_canvas(&NyquistRenderInput {
                width: 720.0,
                height: 460.0,
                points: &derived,
                ref_points: &derived,
                hover_pos: Some((360.0, 230.0)),
                is_dark: false,
            })
            .finish();
        }
    }

    #[test]
    fn workbench_registers_sysid_panel_in_operate_workspace() {
        let doc = crate::ui::workbench::load_repo_workbench();
        let target = crate::ui::workbench::panels::find(&doc, "sysid_panel", "operate").unwrap();
        assert_eq!(target.workspace, "operate");
        assert_eq!(target.id, "op::sysid");
    }

    #[test]
    fn aliasing_warning_wraps_inside_narrow_sidebar_without_overflowing() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

        crate::install();

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct SysIdWarnProps {}

        #[component]
        fn SysIdWarnHarness(_props: SysIdWarnProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(doc, true);
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "actualSampleHz": 3794.0,
                "sysid": {
                    "phase": "idle",
                    "running": false,
                    "gridCount": 30,
                    "estimatedTotalS": 15.0,
                    "config": {
                        "preset": "velocity_closed",
                        "spacing": "log",
                        "startHz": 1.0,
                        "endHz": 1800.0,
                        "points": 30,
                        "dwellS": 0.5,
                        "settleS": 0.2,
                        "amplitude": 1.0,
                        "offset": 0.0,
                        "autoDisable": true
                    }
                }
            })));
            view().w(px(900.0)).h(px(720.0)).child(render(&ctx))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(720.0)));
        core.mount_root(&Root::new::<SysIdWarnHarness>(SysIdWarnProps::default));
        let batch = core.commit().expect("mount sysid");
        let box_id = batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("sysid-aliasing-warn") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("aliasing warning container");
        let txt_id = batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Text { id, text, .. } if text.text.contains("混叠区") => Some(*id),
                _ => None,
            })
            .expect("aliasing warning text");

        let box_m = core.measure(box_id).expect("measure warning box");
        let txt_m = core.measure(txt_id).expect("measure warning text");
        assert!(
            txt_m.frame.origin.x.0 + txt_m.frame.size.width.0 <= box_m.frame.size.width.0 + 0.5,
            "warning text overflowed box: text={:?}, box={:?}",
            txt_m.frame,
            box_m.frame
        );
    }
}
