use super::runner::{CaseStatus, CharacteristicRecord};
use super::spec::{
    CharacteristicCaseSpec, CompanionDriveTransport, LoadRigMode, PowerSourceKind,
    TorqueSourceKind, project_actuator_nominal,
};
use super::{HardwareTestState, *};
use crate::ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, characteristic_view},
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_fixed, choice_bar_reactive, editable_input, empty_state,
        estimate_action_btn_width, num_input_box, status_badge, underline_tabs_bar_reactive,
    },
};
use nsh_base::{button, tab, tabs};
use nsh_core::{
    element::{element_ref, scroll},
    geometry::Axis,
};
use std::rc::Rc;

fn status_dot(status: CaseStatus) -> AnyElement {
    let spin = !nsh_core::element::reduce_motion();
    let slot = view()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .flex_shrink_0();
    match status {
        CaseStatus::Pending => slot
            .child(
                view()
                    .size(px(12.0))
                    .rounded_full()
                    .border_1()
                    .border_color(pal::BORDER_STRONG),
            )
            .into_element(),
        CaseStatus::Running => slot
            .child(
                icon_svg("loader-circle", 15.0)
                    .text_color(pal::ACCENT_BLUE)
                    .when(spin, |s| s.animate_spin()),
            )
            .into_element(),
        CaseStatus::Pass => slot
            .child(icon_svg("circle-check", 15.0).text_color(pal::brand_ink()))
            .into_element(),
        CaseStatus::Fail => slot
            .child(icon_svg("circle-x", 15.0).text_color(pal::DANGER))
            .into_element(),
        _ => slot
            .child(icon_svg("clock", 15.0).text_color(pal::WARNING))
            .into_element(),
    }
}

pub(super) fn render_characteristic_sidebar(
    ctx: &StudioCtx,
    state: HardwareTestState,
) -> AnyElement {
    let c_sw = ctx.clone();
    let c_nom = ctx.clone();
    let c_rows = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w(move || {
            if c_sw.is_sidebar_collapsed("test") {
                px(crate::ui::state::SIDEBAR_RAIL_WIDTH)
            } else {
                px(c_sw.responsive().sidebar_width)
            }
        })
        .h_full()
        .flex_shrink_0()
        .bg(pal::sidebar_bg())
        .border_r_1()
        .border_color(pal::sidebar_border())
        .child(dynamic(move || {
            let collapsed = c_rows.is_sidebar_collapsed("test");
            let suite = state.suite.get();
            let cases = suite.characteristic_cases.clone();
            let sel = state.selected_char_id.get();

            if collapsed {
                let mut rail = view().flex().flex_col().w_full().p_1p5().gap_1();
                for c in cases {
                    let cid = c.id.clone();
                    let cid_rec = c.id.clone();
                    let is_sel = sel == c.id;
                    rail = rail.child(
                        button()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .h(px(34.0))
                            .rounded(px(8.0))
                            .cursor(Cursor::Pointer)
                            .bg(if is_sel {
                                pal::brand_soft()
                            } else {
                                pal::HOVER_CLEAR
                            })
                            .hover(|h| h.bg(pal::HOVER_WHISPER))
                            .on_press(move || state.selected_char_id.set(cid.clone()))
                            .child(dynamic(move || {
                                let st = state
                                    .char_records
                                    .get()
                                    .get(&cid_rec)
                                    .map(|r| r.status)
                                    .unwrap_or(CaseStatus::Pending);
                                status_dot(st)
                            })),
                    );
                }
                return scroll().flex_1().w_full().child(rail).into_element();
            }

            let mut list = view().flex().flex_col().w_full().gap_1();
            for c in cases {
                let cid_press = c.id.clone();
                let cid_sel = c.id.clone();
                let cid_rec = c.id.clone();
                let cid_dur = c.id.clone();
                let c_font = c_rows.clone();
                let c_h = c_rows.clone();
                list = list.child(
                    tab()
                        .selected(move || state.selected_char_id.get() == cid_sel)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .h(move || px(c_h.responsive().nav_row_height + 2.0))
                        .px_3()
                        .rounded(px(7.0))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_WHISPER))
                        .on_press(move || state.selected_char_id.set(cid_press.clone()))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .min_w(px(0.0))
                                .flex_1()
                                .child(dynamic(move || {
                                    let st = state
                                        .char_records
                                        .get()
                                        .get(&cid_rec)
                                        .map(|r| r.status)
                                        .unwrap_or(CaseStatus::Pending);
                                    status_dot(st)
                                }))
                                .child(
                                    text(c.title.clone())
                                        .truncate()
                                        .text_size(move || px(c_font.responsive().nav_font_size))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(dynamic(move || {
                            let recs = state.char_records.get();
                            let Some(r) = recs.get(&cid_dur) else {
                                return view().into_element();
                            };
                            let lbl = match r.status {
                                CaseStatus::Running => "扫点中".to_owned(),
                                CaseStatus::Fail => "失败".to_owned(),
                                CaseStatus::Pass if r.seconds > 0.0 => {
                                    format!("{:.1} s", r.seconds)
                                }
                                _ => return view().into_element(),
                            };
                            text(lbl)
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(if r.status == CaseStatus::Fail {
                                    pal::DANGER
                                } else {
                                    pal::TEXT_FAINT
                                })
                                .into_element()
                        })),
                );
            }

            let nom_card = dynamic(move || {
                let code = c_nom.code_state.get();
                let nom = project_actuator_nominal(&code);
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .mt_3()
                    .p_3()
                    .gap_2()
                    .rounded(px(9.0))
                    .bg(pal::card_bg())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("当前工程标称指标")
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(nominal_kv_row(
                        "额定 / 峰值力矩",
                        format!(
                            "{:.1} / {:.1} N·m",
                            nom.rated_output_torque_nm, nom.max_output_torque_nm
                        ),
                    ))
                    .child(nominal_kv_row(
                        "额定 / 峰值转速",
                        format!(
                            "{:.1} / {:.1} rpm",
                            nom.rated_output_rpm, nom.max_output_rpm
                        ),
                    ))
                    .child(nominal_kv_row(
                        "额定 / 峰值电流",
                        format!("{:.2} / {:.2} A", nom.rated_current_a, nom.max_current_a),
                    ))
                    .child(nominal_kv_row(
                        "减速比 / 极对数",
                        format!("{:.1} : 1 · {} 对极", nom.reducer_ratio, nom.pole_pairs),
                    ))
                    .into_element()
            });

            scroll()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_2p5()
                        .gap_1p5()
                        .child(
                            text("自动特性扫点项目")
                                .px_2()
                                .py_1()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_MUTED),
                        )
                        .child(
                            tabs()
                                .orientation(Some(Axis::Vertical))
                                .relative()
                                .flex()
                                .flex_col()
                                .w_full()
                                .gap_1()
                                .indicator_class("inset-x-[2px] rounded-[7px] shadow-xs transition-all ease-spring-[540,36]")
                                .indicator_style(|s| {
                                    s.bg(pal::brand_soft())
                                        .border_1()
                                        .border_color(pal::brand_border())
                                })
                                .child(list),
                        )
                        .child(nom_card),
                )
                .into_element()
        }))
        .into_element()
}

fn nominal_kv_row(k: &str, v: String) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .gap_2()
        .child(text(k.to_owned()).text_xs().text_color(pal::TEXT_MUTED))
        .child(
            text(v)
                .app_class("tabular-nums")
                .text_xs()
                .font_family(pal::FONT_MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

fn build_characteristic_plot(
    case: &CharacteristicCaseSpec,
    rec: &CharacteristicRecord,
) -> Option<ScopePlot> {
    if rec.curves.is_empty() || rec.curves.iter().all(|c| c.points.is_empty()) {
        return None;
    }
    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    for c in &rec.curves {
        for p in &c.points {
            if p[0].is_finite() && p[1].is_finite() {
                x_min = x_min.min(p[0]);
                x_max = x_max.max(p[0]);
            }
        }
    }
    if !x_min.is_finite() || !x_max.is_finite() {
        return None;
    }
    let span = (x_max - x_min).abs().max(0.5);
    let pad_min = if x_min >= 0.0 {
        (x_min - span * 0.03).max(0.0)
    } else {
        x_min - span * 0.04
    };
    let pad_max = x_max + span * 0.04;
    let curves: Vec<ScopeCurve> = rec
        .curves
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.points.is_empty())
        .map(|(idx, c)| ScopeCurve {
            label: c.label.clone(),
            source_col: idx,
            unit: c.unit.clone(),
            rgb: c.rgb,
            points: c.points.clone(),
            right_axis: c.right_axis,
            pattern: if c.dashed {
                CurvePattern::Dashed
            } else {
                CurvePattern::Solid
            },
            line_width: if c.dashed { 1.6 } else { 2.2 },
            point_size: if c.dashed { 0.0 } else { 5.0 },
            normalization: None,
            latest: c.points.last().map(|p| format!("{:.3}", p[1])),
            overview: Vec::new(),
        })
        .collect();
    if curves.is_empty() {
        return None;
    }
    Some(ScopePlot {
        axes: json!({
            "compact": false,
            "xMin": pad_min,
            "xMax": pad_max,
            "xUnit": case.x_unit,
            "xLabel": case.x_label,
        }),
        curves,
    })
}

pub(super) fn render_characteristic_workspace(
    ctx: &StudioCtx,
    state: HardwareTestState,
) -> AnyElement {
    let view_tab = signal(String::from("chart"));
    let c_pad = ctx.clone();
    let c_main = ctx.clone();

    scroll()
        .flex_1()
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .child(
            view()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .p(move || px(c_pad.responsive().page_padding))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_start()
                        .w_full()
                        .max_w(px(1680.0))
                        .gap_3p5()
                        .child(render_char_left_pane(&c_main, state, view_tab))
                        .child(render_char_right_config(&c_main, state)),
                ),
        )
        .into_element()
}

fn render_char_left_pane(
    ctx: &StudioCtx,
    state: HardwareTestState,
    view_tab: Signal<String>,
) -> AnyElement {
    let c_act = ctx.clone();
    let c_wb = ctx.clone();

    dynamic(move || {
        let suite = state.suite.get();
        let sel_id = state.selected_char_id.get();
        let Some(case) = suite
            .characteristic_cases
            .iter()
            .find(|c| c.id == sel_id)
            .or_else(|| suite.characteristic_cases.first())
            .cloned()
        else {
            return empty_state("activity", "未配置特性测试项目");
        };
        let rec = state
            .char_records
            .get()
            .get(&case.id)
            .cloned()
            .unwrap_or_default();
        let running_id = state.running_id.get();
        let batch = state.batch_running.get();
        let any_running = running_id.is_some() || batch;

        let cid_run = case.id.clone();
        let cid_wb = case.id.clone();
        let c_run_btn = c_act.clone();
        let c_wb_btn = c_wb.clone();

        let btn_w = estimate_action_btn_width(&["开始扫点", "停止", "重新扫点"], true, false);
        let run_btn = if any_running {
            action_btn_fixed(
                btn_w,
                "停止",
                Some("stop"),
                BtnTone::Danger,
                false,
                move || state.stop_active(&c_run_btn),
            )
        } else {
            let (lbl, ico, tone) = if matches!(rec.status, CaseStatus::Pass | CaseStatus::Fail) {
                ("重新扫点", "refresh", BtnTone::Outline)
            } else {
                ("开始扫点", "play", BtnTone::Primary)
            };
            action_btn_fixed(btn_w, lbl, Some(ico), tone, false, move || {
                state.start_characteristic(&c_run_btn, &cid_run);
            })
        };

        let can_wb = case.supports_writeback
            && rec.status == CaseStatus::Pass
            && !rec.writeback.is_null()
            && !any_running;
        let wb_label = case
            .writeback_label
            .clone()
            .unwrap_or_else(|| "回填工程参数".into());

        let header_card = view()
            .flex()
            .flex_col()
            .w_full()
            .p_4()
            .gap_2p5()
            .rounded(px(12.0))
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .app_class("shadow-2xs")
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap_2p5()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .min_w(px(0.0))
                            .child(
                                text(case.title.clone())
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(status_badge(rec.status.label(), rec.status.tone()))
                            .when(rec.seconds > 0.0, |v| {
                                v.child(
                                    text(format!("{:.2} s", rec.seconds))
                                        .app_class("tabular-nums")
                                        .text_xs()
                                        .font_family(pal::FONT_MONO)
                                        .text_color(pal::TEXT_MUTED),
                                )
                            }),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .when(case.supports_writeback, |v| {
                                v.child(action_btn(
                                    wb_label,
                                    Some("download"),
                                    BtnTone::Outline,
                                    !can_wb,
                                    move || {
                                        state.apply_characteristic_writeback(&c_wb_btn, &cid_wb)
                                    },
                                ))
                            })
                            .child(run_btn),
                    ),
            )
            .child(
                text(if rec.detail.is_empty() {
                    case.summary.clone()
                } else {
                    rec.detail.clone()
                })
                .text_xs()
                .line_height(px(19.0))
                .text_color(if rec.status == CaseStatus::Fail {
                    pal::DANGER
                } else {
                    pal::TEXT_SECONDARY
                }),
            );

        let mut col = view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(460.0))
            .gap_3()
            .child(header_card);

        if !rec.kpis.is_empty() {
            let mut kpi_row = view().flex().flex_row().flex_wrap().w_full().gap_2p5();
            for kpi in &rec.kpis {
                let val_color = match kpi.tone.as_str() {
                    "success" => pal::brand_ink(),
                    "warning" => pal::WARNING,
                    "danger" => pal::DANGER,
                    _ => pal::TEXT_PRIMARY,
                };
                kpi_row = kpi_row.child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(156.0))
                        .p_3()
                        .gap_1()
                        .rounded(px(10.0))
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::control_border())
                        .child(
                            text(kpi.label.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_MUTED),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_baseline()
                                .gap_1()
                                .child(
                                    text(kpi.value.clone())
                                        .app_class("tabular-nums")
                                        .font_family(pal::FONT_MONO)
                                        .text_lg()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(val_color),
                                )
                                .when(!kpi.unit.is_empty(), |r| {
                                    r.child(
                                        text(kpi.unit.clone())
                                            .text_xs()
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                }),
                        )
                        .when(!kpi.nominal.is_empty(), |c| {
                            c.child(
                                text(kpi.nominal.clone())
                                    .app_class("tabular-nums")
                                    .text_size(px(11.0))
                                    .text_color(pal::TEXT_FAINT),
                            )
                        }),
                );
            }
            col = col.child(kpi_row);
        }

        let case_plot = case.clone();
        let rec_plot = Rc::new(rec.clone());
        let pts = Rc::new(rec.points.clone());
        let instr = case.instructions.clone();

        let chart_card = view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(12.0))
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .app_class("shadow-2xs")
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .px_3p5()
                    .bg(pal::card_bg())
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(underline_tabs_bar_reactive(
                        move || view_tab.get(),
                        &[("chart", "实时特性曲线"), ("table", "采样点数据表")],
                        false,
                        move |v| view_tab.set(v),
                    ))
                    .child(
                        text(format!("已采集 {} 点", pts.len()))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    ),
            )
            .child({
                let pts_tbl = Rc::clone(&pts);
                let rec_p = Rc::clone(&rec_plot);
                dynamic(move || {
                    if view_tab.get() == "table" {
                        return render_points_table(&pts_tbl);
                    }
                    if let Some(plot) = build_characteristic_plot(&case_plot, &rec_p) {
                        view()
                            .w_full()
                            .h(px(380.0))
                            .p_2()
                            .child(characteristic_view(plot, "characteristic-bench-plot"))
                            .into_element()
                    } else {
                        let mut guide = view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .h(px(340.0))
                            .p_6()
                            .gap_2()
                            .child(icon_svg("activity", 28.0).text_color(pal::TEXT_FAINT))
                            .child(
                                text("点击右上角\"开始扫点\"自动采集并实时绘制特性曲线")
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            );
                        for line in &instr {
                            guide = guide
                                .child(text(line.clone()).text_xs().text_color(pal::TEXT_MUTED));
                        }
                        guide.into_element()
                    }
                })
            });

        col.child(chart_card).into_element()
    })
    .into_element()
}

fn render_points_table(points: &[super::runner::CharacteristicPoint]) -> AnyElement {
    if points.is_empty() {
        return view()
            .w_full()
            .h(px(280.0))
            .child(empty_state("table", "尚未采集数据点"))
            .into_element();
    }
    let cols = [
        ("#", 38.0),
        ("电流 A", 76.0),
        ("力矩 N·m", 84.0),
        ("转速 rpm", 82.0),
        ("母线 V", 72.0),
        ("输入 W", 78.0),
        ("机械 W", 78.0),
        ("效率 %", 70.0),
        ("电机 °C", 74.0),
    ];
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .px_3()
        .py_2()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER);
    for (lbl, w) in cols {
        hdr = hdr.child(
            text(lbl)
                .w(px(w))
                .flex_shrink_0()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        );
    }

    let mut rows = view().flex().flex_col().w_full();
    for (i, p) in points.iter().enumerate() {
        let cells = [
            (format!("{}", p.index), 38.0),
            (format!("{:.3}", p.current_a), 76.0),
            (format!("{:.3}", p.torque_nm), 84.0),
            (format!("{:.1}", p.velocity_rpm), 82.0),
            (format!("{:.2}", p.bus_voltage_v), 72.0),
            (format!("{:.1}", p.input_power_w), 78.0),
            (format!("{:.1}", p.mech_power_w), 78.0),
            (format!("{:.1}", p.efficiency_pct), 70.0),
            (format!("{:.1}", p.motor_temp_c), 74.0),
        ];
        let mut r = view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_3()
            .py_1p5()
            .when(i > 0, |v| v.border_t_1().border_color(pal::BORDER));
        for (val, w) in cells {
            r = r.child(
                text(val)
                    .app_class("tabular-nums")
                    .w(px(w))
                    .flex_shrink_0()
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_PRIMARY),
            );
        }
        rows = rows.child(r);
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .child(hdr)
        .child(scroll().w_full().max_h(px(340.0)).child(rows))
        .into_element()
}

fn config_row(label: &str, control: AnyElement) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_MUTED),
        )
        .child(control)
        .into_element()
}

fn text_field_input(
    initial: String,
    placeholder: &'static str,
    on_commit: impl Fn(String) + 'static,
) -> AnyElement {
    let sig = signal(initial);
    editable_input(sig, element_ref())
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .rounded(px(6.0))
        .bg(pal::field_bg())
        .border_1()
        .border_color(pal::control_border())
        .text_xs()
        .font_family(pal::FONT_MONO)
        .text_color(pal::TEXT_PRIMARY)
        .placeholder(placeholder)
        .on_blur(move || on_commit(sig.get_untracked().trim().to_owned()))
        .into_element()
}

fn render_char_right_config(_ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w(px(344.0))
        .flex_shrink_0()
        .gap_3()
        .child(render_bench_rig_card(state))
        .child(render_sweep_params_card(state))
        .into_element()
}

fn render_bench_rig_card(state: HardwareTestState) -> AnyElement {
    dynamic(move || {
        let rig = state.bench_rig.get();
        let sel_id = state.selected_char_id.get();
        let is_no_load = sel_id == "char_no_load";

        let mut body = view().flex().flex_col().w_full().p_3p5().gap_3();

        if is_no_load {
            body = body.child(
                view()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(7.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("空载特性测试使用空载自由轴模式, 自动断开陪测负载.")
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    ),
            );
        } else {
            body = body.child(config_row(
                "台架加载方式",
                choice_bar_reactive(
                    move || state.bench_rig.get().load_mode.as_str().to_owned(),
                    &[
                        ("dual_motor", "对拖"),
                        ("locked_rotor", "堵转"),
                        ("modbus_dyno", "测功机"),
                        ("external_manual", "外控"),
                    ],
                    true,
                    false,
                    move |v| {
                        state.update_bench_rig(|r| r.load_mode = LoadRigMode::parse(&v));
                    },
                ),
            ));

            match rig.load_mode {
                LoadRigMode::DualMotor => {
                    body = body.child(config_row(
                        "陪测电机连接",
                        choice_bar_reactive(
                            move || {
                                state
                                    .bench_rig
                                    .get()
                                    .companion_transport
                                    .as_str()
                                    .to_owned()
                            },
                            &[
                                ("virtual", "虚拟对拖负载"),
                                ("daemon_rpc", "陪测 RTLink 节点"),
                            ],
                            true,
                            false,
                            move |v| {
                                state.update_bench_rig(|r| {
                                    r.companion_transport = CompanionDriveTransport::parse(&v)
                                });
                            },
                        ),
                    ));
                    if rig.companion_transport == CompanionDriveTransport::DaemonRpc {
                        body = body.child(config_row(
                            "陪测 RTLink 地址 (IP:Port)",
                            text_field_input(
                                rig.companion_endpoint.clone(),
                                "127.0.0.1:19812",
                                move |v| state.update_bench_rig(|r| r.companion_endpoint = v),
                            ),
                        ));
                    }
                }
                LoadRigMode::ModbusDyno => {
                    body = body
                        .child(config_row(
                            "测功机串口 (RS-485)",
                            text_field_input(rig.dyno_port.clone(), "如 COM5", move |v| {
                                state.update_bench_rig(|r| r.dyno_port = v)
                            }),
                        ))
                        .child(config_row(
                            "加载换算系数 (寄存器值 / N·m)",
                            num_input_box(
                                Some(rig.dyno_scale_per_nm),
                                "1/N·m",
                                Some(0.1),
                                false,
                                Some(10000.0),
                                false,
                                move |v| state.update_bench_rig(|r| r.dyno_scale_per_nm = v),
                            ),
                        ));
                }
                _ => {}
            }
        }

        body = body.child(config_row(
            "力矩与转速采集源",
            choice_bar_reactive(
                move || state.bench_rig.get().torque_source.as_str().to_owned(),
                &[
                    ("builtin", "内置"),
                    ("dyn200_modbus", "DYN-200"),
                    ("external_sensor", "蓝点/三木禾"),
                ],
                true,
                false,
                move |v| state.update_bench_rig(|r| r.torque_source = TorqueSourceKind::parse(&v)),
            ),
        ));

        if rig.torque_source != TorqueSourceKind::Builtin {
            body = body.child(config_row(
                "外置扭矩传感器串口",
                text_field_input(rig.torque_port.clone(), "如 COM6", move |v| {
                    state.update_bench_rig(|r| r.torque_port = v)
                }),
            ));
        }

        body = body.child(config_row(
            "输入电功率采集源",
            choice_bar_reactive(
                move || state.bench_rig.get().power_source.as_str().to_owned(),
                &[
                    ("board_estimate", "母线遥测估算"),
                    ("modbus_meter", "外置功率计"),
                ],
                true,
                false,
                move |v| state.update_bench_rig(|r| r.power_source = PowerSourceKind::parse(&v)),
            ),
        ));

        if rig.power_source == PowerSourceKind::ModbusMeter {
            body = body.child(config_row(
                "功率计/程控电源串口",
                text_field_input(rig.power_port.clone(), "如 COM7", move |v| {
                    state.update_bench_rig(|r| r.power_port = v)
                }),
            ));
        }

        view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(12.0))
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .app_class("shadow-2xs")
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .min_h(px(42.0))
                    .px_3p5()
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("测功台架配置")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .child(body)
            .into_element()
    })
    .into_element()
}

fn render_sweep_params_card(state: HardwareTestState) -> AnyElement {
    dynamic(move || {
        let cfg = state.char_config.get();
        let sel_id = state.selected_char_id.get();
        let mut body = view().flex().flex_col().w_full().p_3p5().gap_2p5();

        match sel_id.as_str() {
            "char_no_load" => {
                body = body.child(config_row(
                    "空载扫速阶梯点数",
                    num_input_box(
                        Some(cfg.no_load_speed_steps as f64),
                        "点",
                        Some(3.0),
                        false,
                        Some(16.0),
                        false,
                        move |v| {
                            state.update_char_config(|c| {
                                c.no_load_speed_steps = (v.round() as usize).clamp(3, 16)
                            })
                        },
                    ),
                ));
            }
            "char_kt_linearity" => {
                body = body
                    .child(config_row(
                        "Kt 扫描电流点数",
                        num_input_box(
                            Some(cfg.kt_point_count as f64),
                            "点",
                            Some(4.0),
                            false,
                            Some(24.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.kt_point_count = (v.round() as usize).clamp(4, 24)
                                })
                            },
                        ),
                    ))
                    .child(config_row(
                        "最大扫描电流倍数 (相对额定)",
                        num_input_box(
                            Some(cfg.kt_max_current_ratio),
                            "x",
                            Some(0.5),
                            false,
                            Some(3.5),
                            false,
                            move |v| state.update_char_config(|c| c.kt_max_current_ratio = v),
                        ),
                    ))
                    .child(config_row(
                        "单点稳态采样窗口",
                        num_input_box(
                            Some(cfg.kt_dwell_ms as f64),
                            "ms",
                            Some(100.0),
                            false,
                            Some(3000.0),
                            false,
                            move |v| state.update_char_config(|c| c.kt_dwell_ms = v.round() as u64),
                        ),
                    ));
            }
            "char_tn_efficiency" => {
                body = body
                    .child(config_row(
                        "转速阶梯数",
                        num_input_box(
                            Some(cfg.tn_speed_steps as f64),
                            "档",
                            Some(3.0),
                            false,
                            Some(12.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.tn_speed_steps = (v.round() as usize).clamp(3, 12)
                                })
                            },
                        ),
                    ))
                    .child(config_row(
                        "每转速负载阶梯数",
                        num_input_box(
                            Some(cfg.tn_load_steps as f64),
                            "档",
                            Some(2.0),
                            false,
                            Some(10.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.tn_load_steps = (v.round() as usize).clamp(2, 10)
                                })
                            },
                        ),
                    ));
            }
            "char_rated_thermal" => {
                body = body
                    .child(config_row(
                        "额定连续考核时长",
                        num_input_box(
                            Some(cfg.rated_duration_s),
                            "s",
                            Some(1.0),
                            false,
                            Some(7200.0),
                            false,
                            move |v| state.update_char_config(|c| c.rated_duration_s = v),
                        ),
                    ))
                    .child(config_row(
                        "热平衡判定温升斜率",
                        num_input_box(
                            Some(cfg.rated_equilibrium_slope_c_per_min),
                            "°C/min",
                            Some(0.05),
                            false,
                            Some(5.0),
                            false,
                            move |v| {
                                state
                                    .update_char_config(|c| c.rated_equilibrium_slope_c_per_min = v)
                            },
                        ),
                    ));
            }
            "char_peak_overload" => {
                body = body
                    .child(config_row(
                        "单次峰值脉冲宽度",
                        num_input_box(
                            Some(cfg.peak_pulse_ms as f64),
                            "ms",
                            Some(120.0),
                            false,
                            Some(3000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.peak_pulse_ms = v.round() as u64)
                            },
                        ),
                    ))
                    .child(config_row(
                        "脉冲间冷却间隔",
                        num_input_box(
                            Some(cfg.peak_cooldown_ms as f64),
                            "ms",
                            Some(100.0),
                            false,
                            Some(5000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.peak_cooldown_ms = v.round() as u64)
                            },
                        ),
                    ));
            }
            _ => {}
        }

        body = body
            .child(config_row(
                "电机绕组过温保护停机红线",
                num_input_box(
                    Some(cfg.max_motor_temp_c),
                    "°C",
                    Some(40.0),
                    false,
                    Some(150.0),
                    false,
                    move |v| state.update_char_config(|c| c.max_motor_temp_c = v),
                ),
            ))
            .child(config_row(
                "驱动板过温保护停机红线",
                num_input_box(
                    Some(cfg.max_inverter_temp_c),
                    "°C",
                    Some(40.0),
                    false,
                    Some(120.0),
                    false,
                    move |v| state.update_char_config(|c| c.max_inverter_temp_c = v),
                ),
            ));

        view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(12.0))
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .app_class("shadow-2xs")
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .min_h(px(42.0))
                    .px_3p5()
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("扫点与安全保护参数")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(action_btn(
                        "默认",
                        Some("refresh"),
                        BtnTone::Ghost,
                        false,
                        move || state.reset_char_config(),
                    )),
            )
            .child(body)
            .into_element()
    })
    .into_element()
}
