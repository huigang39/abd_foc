use super::runner::{CaseStatus, CharacteristicRecord};
use super::spec::{BenchPreset, CharacteristicCaseSpec};
use super::{HardwareTestState, ZHIFANG_BENCH_DOCK_ID, *};
use crate::ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, characteristic_view},
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_fixed, empty_state, estimate_action_btn_width,
        num_input_box, sidebar_rail_divider, sidebar_rail_tooltip, status_badge,
        underline_tabs_bar_reactive,
    },
};
use nsh_base::{button, tab, tabs};
use nsh_core::{element::scroll, geometry::Axis};
use std::rc::Rc;

#[derive(Clone, PartialEq)]
struct CharGroupBlock {
    key: String,
    title: String,
    collapsed: bool,
    cases: Vec<CharacteristicCaseSpec>,
}

#[derive(Clone, PartialEq)]
struct CharStageBlock {
    id: String,
    key: String,
    title: String,
    collapsed: bool,
    case_ids: Vec<String>,
    groups: Vec<CharGroupBlock>,
}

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

pub(super) fn render_characteristic_sidebar_body(
    ctx: &StudioCtx,
    state: HardwareTestState,
    collapsed: bool,
) -> AnyElement {
    let c_rows = ctx.clone();

    let stages_memo = computed(move || {
        let suite = state.suite.get();
        let collapsed_groups = state.collapsed_groups.get();
        let mut stages: Vec<CharStageBlock> = Vec::new();

        for case in &suite.characteristic_cases {
            let st_id = if case.stage.is_empty() {
                "bench"
            } else {
                case.stage.as_str()
            };
            let st_title = if case.stage_title.is_empty() {
                match st_id {
                    "no_load" => "空载测试",
                    "pendulum" => "单摆测试",
                    _ => "台架测试",
                }
            } else {
                case.stage_title.as_str()
            };
            let st_key = format!("char_stage::{st_id}");
            let grp_id = if case.group.is_empty() {
                "general"
            } else {
                case.group.as_str()
            };
            let grp_title = if case.group_title.is_empty() {
                "默认分组"
            } else {
                case.group_title.as_str()
            };
            let grp_key = format!("char::{st_id}::{grp_id}");

            let st_idx = match stages.iter().position(|s| s.id == st_id) {
                Some(i) => i,
                None => {
                    stages.push(CharStageBlock {
                        id: st_id.to_owned(),
                        key: st_key.clone(),
                        title: st_title.to_owned(),
                        collapsed: collapsed_groups.contains(&st_key),
                        case_ids: Vec::new(),
                        groups: Vec::new(),
                    });
                    stages.len() - 1
                }
            };
            stages[st_idx].case_ids.push(case.id.clone());

            let grp_idx = match stages[st_idx].groups.iter().position(|g| g.key == grp_key) {
                Some(i) => i,
                None => {
                    stages[st_idx].groups.push(CharGroupBlock {
                        key: grp_key.clone(),
                        title: grp_title.to_owned(),
                        collapsed: collapsed_groups.contains(&grp_key),
                        cases: Vec::new(),
                    });
                    stages[st_idx].groups.len() - 1
                }
            };
            stages[st_idx].groups[grp_idx].cases.push(case.clone());
        }
        stages
    });

    dynamic(move || {
        let stages = stages_memo.get();
        if stages.is_empty() {
            if collapsed {
                return view()
                    .flex()
                    .flex_1()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(icon_svg("activity", 16.0).text_color(pal::TEXT_FAINT))
                    .into_element();
            }
            return empty_state("activity", "暂无特性测试项");
        }

        if collapsed {
            let mut rail = view().flex().flex_col().w_full().gap_1();
            let mut first_group = true;
            for st in stages {
                for grp in st.groups {
                    if !first_group {
                        rail = rail.child(sidebar_rail_divider());
                    }
                    first_group = false;
                    for c in grp.cases {
                        let cid_press = c.id.clone();
                        let cid_sel = c.id.clone();
                        let cid_hov = c.id.clone();
                        let cid_rec = c.id.clone();
                        let sub = format!("{} · {}", st.title, grp.title);
                        rail = rail.child(
                            tab()
                                .selected(move || state.selected_char_id.get() == cid_sel)
                                .app_class(
                                    "transition-transform duration-150 ease-out active:scale-[0.92]",
                                )
                                .flex()
                                .items_center()
                                .justify_center()
                                .w_full()
                                .h(px(34.0))
                                .rounded(px(8.0))
                                .cursor(Cursor::Pointer)
                                .hover(|h| {
                                    h.bg(move || {
                                        if state.selected_char_id.get() == cid_hov {
                                            pal::HOVER_CLEAR
                                        } else {
                                            pal::HOVER_WHISPER
                                        }
                                    })
                                })
                                .tooltip(sidebar_rail_tooltip(c.title.clone(), Some(sub)))
                                .on_press(move || state.selected_char_id.set(cid_press.clone()))
                                .child(dynamic(move || {
                                    let rec_st = state
                                        .char_records
                                        .get()
                                        .get(&cid_rec)
                                        .map(|r| r.status)
                                        .unwrap_or(CaseStatus::Pending);
                                    status_dot(rec_st)
                                })),
                        );
                    }
                }
            }
            return scroll()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .bg(pal::sidebar_bg())
                .child(
                    tabs()
                        .orientation(Some(Axis::Vertical))
                        .relative()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_1p5()
                        .gap_1()
                        .indicator_class(crate::ui::theme::SIDEBAR_RAIL_INDICATOR_CLASS)
                        .indicator_style(|s| {
                            s.bg(pal::brand_soft())
                                .border_1()
                                .border_color(pal::brand_border())
                        })
                        .child(rail),
                )
                .into_element();
        }

        let mut list = view().flex().flex_col().w_full().gap_1();
        for (st_idx, st) in stages.into_iter().enumerate() {
            let st_collapsed = st.collapsed;
            let st_key = st.key.clone();
            let st_ids = Rc::new(st.case_ids);
            let c_sf = c_rows.clone();

            list = list.child(
                view()
                    .w_full()
                    .when(st_idx > 0, |v| {
                        v.mt_3()
                            .pt_2p5()
                            .border_t_1()
                            .border_color(pal::BORDER)
                    })
                    .child(
                        button()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(32.0))
                            .px_2()
                            .rounded(px(6.0))
                            .cursor(Cursor::Pointer)
                            .bg(pal::HOVER_CLEAR)
                            .hover(|h| h.bg(pal::HOVER_WHISPER))
                            .on_press(move || state.toggle_group(&st_key))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        view()
                                            .app_class(
                                                "transition-transform ease-spring-[520,34]",
                                            )
                                            .rotate(if st_collapsed {
                                                deg(-90.0)
                                            } else {
                                                deg(0.0)
                                            })
                                            .flex_shrink_0()
                                            .child(
                                                icon_svg("chevron-down", 14.0)
                                                    .text_color(pal::TEXT_MUTED),
                                            ),
                                    )
                                    .child(
                                        text(st.title)
                                            .text_size(move || {
                                                px(c_sf.responsive().nav_font_size + 2.0)
                                            })
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                            )
                            .child(dynamic(move || {
                                let recs = state.char_records.get();
                                let total = st_ids.len();
                                let pass = st_ids
                                    .iter()
                                    .filter(|id| {
                                        recs.get(id.as_str())
                                            .is_some_and(|r| r.status == CaseStatus::Pass)
                                    })
                                    .count();
                                let fail = st_ids
                                    .iter()
                                    .filter(|id| {
                                        recs.get(id.as_str())
                                            .is_some_and(|r| r.status == CaseStatus::Fail)
                                    })
                                    .count();
                                let color = if fail > 0 {
                                    pal::DANGER
                                } else if pass == total && total > 0 {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_FAINT
                                };
                                text(format!("{pass}/{total}"))
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(color)
                                    .into_element()
                            })),
                    ),
            );

            if !st_collapsed {
                for (grp_idx, grp) in st.groups.into_iter().enumerate() {
                    let is_collapsed = grp.collapsed;
                    let gkey = grp.key.clone();
                    let c_gf = c_rows.clone();
                    list = list.child(
                        button()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(28.0))
                            .when(grp_idx > 0, |b| b.mt_1())
                            .pl_3()
                            .pr_2()
                            .rounded(px(6.0))
                            .cursor(Cursor::Pointer)
                            .bg(pal::HOVER_CLEAR)
                            .hover(|h| h.bg(pal::HOVER_WHISPER))
                            .on_press(move || state.toggle_group(&gkey))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        view()
                                            .app_class(
                                                "transition-transform ease-spring-[520,34]",
                                            )
                                            .rotate(if is_collapsed {
                                                deg(-90.0)
                                            } else {
                                                deg(0.0)
                                            })
                                            .flex_shrink_0()
                                            .child(
                                                icon_svg("chevron-down", 13.0)
                                                    .text_color(pal::TEXT_MUTED),
                                            ),
                                    )
                                    .child(
                                        text(grp.title)
                                            .text_size(move || {
                                                px(c_gf.responsive().nav_font_size + 0.5)
                                            })
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_SECONDARY),
                                    ),
                            ),
                    );

                    if !is_collapsed {
                        for c in grp.cases {
                            let cid_press = c.id.clone();
                            let cid_sel = c.id.clone();
                            let cid_hov = c.id.clone();
                            let cid_txt = c.id.clone();
                            let cid_rec = c.id.clone();
                            let cid_dur = c.id.clone();
                            let c_font = c_rows.clone();
                            let c_h = c_rows.clone();
                            list = list.child(
                                tab()
                                    .selected(move || state.selected_char_id.get() == cid_sel)
                                    .app_class(
                                        "transition-transform duration-150 ease-out active:scale-[0.98]",
                                    )
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .h(move || px(c_h.responsive().nav_row_height))
                                    .pl_5()
                                    .pr_2p5()
                                    .rounded(px(7.0))
                                    .cursor(Cursor::Pointer)
                                    .hover(|h| {
                                        h.bg(move || {
                                            if state.selected_char_id.get() == cid_hov {
                                                pal::HOVER_CLEAR
                                            } else {
                                                pal::HOVER_WHISPER
                                            }
                                        })
                                    })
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
                                                let rec_st = state
                                                    .char_records
                                                    .get()
                                                    .get(&cid_rec)
                                                    .map(|r| r.status)
                                                    .unwrap_or(CaseStatus::Pending);
                                                status_dot(rec_st)
                                            }))
                                            .child(
                                                text(c.title.clone())
                                                    .truncate()
                                                    .text_size(move || {
                                                        px(c_font.responsive().nav_font_size)
                                                    })
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(move || {
                                                        if state.selected_char_id.get() == cid_txt {
                                                            pal::brand_ink()
                                                        } else {
                                                            pal::TEXT_PRIMARY
                                                        }
                                                    }),
                                            ),
                                    )
                                    .child(dynamic(move || {
                                        let recs = state.char_records.get();
                                        let Some(r) = recs.get(&cid_dur) else {
                                            return view().into_element();
                                        };
                                        let lbl = match r.status {
                                            CaseStatus::Running => "测试中".to_owned(),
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
                    }
                }
            }
        }

        scroll()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .bg(pal::sidebar_bg())
            .child(
                tabs()
                    .orientation(Some(Axis::Vertical))
                    .relative()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1()
                    .indicator_class(crate::ui::theme::SIDEBAR_NAV_INDICATOR_CLASS)
                    .indicator_style(|s| {
                        s.bg(pal::brand_soft())
                            .border_1()
                            .border_color(pal::brand_border())
                    })
                    .child(list),
            )
            .into_element()
    })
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
            point_size: if c.dashed || c.points.len() > 36 {
                0.0
            } else {
                4.5
            },
            normalization: None,
            latest: c.points.last().map(|p| format!("{:.3}", p[1])),
            overview: Vec::new(),
        })
        .collect();
    if curves.is_empty() {
        return None;
    }
    let x_title = if case.x_unit.is_empty() {
        case.x_label.clone()
    } else {
        format!("{} ({})", case.x_label, case.x_unit)
    };
    Some(ScopePlot {
        axes: json!({
            "compact": false,
            "hoverOverlay": true,
            "xMin": pad_min,
            "xMax": pad_max,
            "xUnit": case.x_unit,
            "xLabel": x_title,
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

        let btn_w = estimate_action_btn_width(&["开始测试", "停止", "重新测试"], true, false);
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
                ("重新测试", "refresh", BtnTone::Outline)
            } else {
                ("开始测试", "play", BtnTone::Primary)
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
            .unwrap_or_else(|| "回填参数".into());

        let show_live_detail =
            !rec.detail.is_empty() && matches!(rec.status, CaseStatus::Running | CaseStatus::Fail);

        let header_card = view()
            .flex()
            .flex_col()
            .w_full()
            .px_4()
            .py_3p5()
            .gap_2()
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
                            .gap_2p5()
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
            .when(show_live_detail, |card| {
                card.child(text(rec.detail.clone()).text_sm().text_color(
                    if rec.status == CaseStatus::Fail {
                        pal::DANGER
                    } else {
                        pal::TEXT_SECONDARY
                    },
                ))
            });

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
                        .px_3p5()
                        .py_3()
                        .gap_1p5()
                        .rounded(px(10.0))
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::control_border())
                        .child(
                            text(kpi.label.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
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
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(val_color),
                                )
                                .when(!kpi.unit.is_empty(), |r| {
                                    r.child(
                                        text(kpi.unit.clone())
                                            .text_sm()
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                }),
                        ),
                );
            }
            col = col.child(kpi_row);
        }

        let case_plot = case.clone();
        let rec_plot = Rc::new(rec.clone());
        let pts = Rc::new(rec.points.clone());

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
                    .gap_3()
                    .bg(pal::card_bg())
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(underline_tabs_bar_reactive(
                        move || view_tab.get(),
                        &[("chart", "特性曲线"), ("table", "采样数据")],
                        false,
                        move |v| view_tab.set(v),
                    ))
                    .when(!pts.is_empty(), |hdr| {
                        hdr.child(
                            text(format!("{} 点", pts.len()))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                        )
                    }),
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
                            .flex()
                            .flex_col()
                            .w_full()
                            .h(px(400.0))
                            .p_2()
                            .child(characteristic_view(plot, "characteristic-bench-plot"))
                            .into_element()
                    } else {
                        view()
                            .w_full()
                            .h(px(360.0))
                            .child(empty_state("activity", "点击\"开始测试\"采集数据"))
                            .into_element()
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
            .h(px(320.0))
            .child(empty_state("table", "暂无采样数据"))
            .into_element();
    }
    let cols = [
        ("#", false),
        ("电流 A", true),
        ("力矩 N·m", true),
        ("转速 rpm", true),
        ("母线 V", true),
        ("输入 W", true),
        ("机械 W", true),
        ("效率 %", true),
        ("电机 °C", true),
    ];
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(580.0))
        .px_3()
        .py_2()
        .gap_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER);
    for (lbl, flex_col) in cols {
        hdr = hdr.child(
            text(lbl)
                .when(!flex_col, |t| t.w(px(36.0)).flex_shrink_0())
                .when(flex_col, |t| t.flex_1().min_w(px(56.0)))
                .truncate()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        );
    }

    let mut rows = view().flex().flex_col().w_full().min_w(px(580.0));
    for (i, p) in points.iter().enumerate() {
        let cells = [
            (format!("{}", p.index), false),
            (format!("{:.3}", p.current_a), true),
            (format!("{:.3}", p.torque_nm), true),
            (format!("{:.1}", p.velocity_rpm), true),
            (format!("{:.2}", p.bus_voltage_v), true),
            (format!("{:.1}", p.input_power_w), true),
            (format!("{:.1}", p.mech_power_w), true),
            (format!("{:.1}", p.efficiency_pct), true),
            (format!("{:.1}", p.motor_temp_c), true),
        ];
        let mut r = view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_3()
            .py_1p5()
            .gap_1p5()
            .when(i > 0, |v| v.border_t_1().border_color(pal::BORDER));
        for (val, flex_col) in cells {
            r = r.child(
                text(val)
                    .app_class("tabular-nums")
                    .when(!flex_col, |t| t.w(px(36.0)).flex_shrink_0())
                    .when(flex_col, |t| t.flex_1().min_w(px(56.0)))
                    .truncate()
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_PRIMARY),
            );
        }
        rows = rows.child(r);
    }

    scroll()
        .horizontal()
        .w_full()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .child(hdr)
                .child(scroll().w_full().max_h(px(360.0)).child(rows)),
        )
        .into_element()
}

fn config_row(label: &str, control: AnyElement) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1p5()
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .child(control)
        .into_element()
}

fn render_char_right_config(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w(px(328.0))
        .flex_shrink_0()
        .gap_3()
        .child(render_bench_rig_card(ctx, state))
        .child(render_sweep_params_card(state))
        .into_element()
}

fn render_bench_rig_card(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let c_open = ctx.clone();
    let is_bench_memo = computed(move || {
        let suite = state.suite.get();
        let sel_id = state.selected_char_id.get();
        suite
            .characteristic_cases
            .iter()
            .find(|c| c.id == sel_id)
            .is_some_and(|c| c.stage == "bench")
    });
    let active_preset = computed(move || state.bench_rig.get().preset);

    dynamic(move || {
        if !is_bench_memo.get() {
            return view().into_element();
        }

        let presets = [
            BenchPreset::Dyn200Powder,
            BenchPreset::AndDualMotor,
            BenchPreset::ZhifangDualMotor,
        ];

        let mut preset_tabs = tabs()
            .orientation(Some(Axis::Vertical))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .gap_1p5()
            .indicator_class("inset-x-0 rounded-[8px] shadow-2xs transition-all ease-spring-[540,38]")
            .indicator_style(|s| {
                s.bg(pal::brand_soft())
                    .border_1()
                    .border_color(pal::brand_border())
            });

        for preset in presets {
            preset_tabs = preset_tabs.child(
                tab()
                    .relative()
                    .selected(move || active_preset.get() == preset)
                    .app_class("transition-all duration-150 ease-out active:scale-[0.985]")
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(34.0))
                    .px_3()
                    .gap_2p5()
                    .rounded(px(8.0))
                    .cursor(Cursor::Pointer)
                    .border_1()
                    .border_color(move || {
                        if active_preset.get() == preset {
                            pal::HOVER_CLEAR
                        } else {
                            pal::control_border()
                        }
                    })
                    .hover(move |h| {
                        h.bg(move || {
                            if active_preset.get() == preset {
                                pal::HOVER_CLEAR
                            } else {
                                pal::HOVER_WHISPER
                            }
                        })
                    })
                    .on_press(move || {
                        state.update_bench_rig(|r| r.apply_preset(preset));
                    })
                    .child(
                        view()
                            .app_class("transition-colors duration-150 ease-out")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(14.0))
                            .rounded_full()
                            .border_1()
                            .border_color(move || {
                                if active_preset.get() == preset {
                                    pal::brand_ink()
                                } else {
                                    pal::BORDER_STRONG
                                }
                            })
                            .child(
                                view()
                                    .app_class("transition-all ease-spring-[540,36]")
                                    .size(px(7.0))
                                    .rounded_full()
                                    .bg(pal::brand_ink())
                                    .opacity(move || {
                                        if active_preset.get() == preset {
                                            1.0_f32
                                        } else {
                                            0.0_f32
                                        }
                                    }),
                            ),
                    )
                    .child(
                        text(preset.label())
                            .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if active_preset.get() == preset {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_PRIMARY
                                }
                            }),
                    ),
            );
        }

        let c_zf_open = c_open.clone();
        let body = view()
            .flex()
            .flex_col()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .child(preset_tabs)
            .child(dynamic(move || {
                if active_preset.get() != BenchPreset::ZhifangDualMotor {
                    return view().into_element();
                }
                let c_btn = c_zf_open.clone();
                view()
                    .app_class(
                        "transition-all ease-spring-[520,36] starting:opacity-0 starting:-translate-y-1 starting:scale-[0.98]",
                    )
                    .child(action_btn(
                        "打开志方台架面板",
                        Some("gauge"),
                        BtnTone::Outline,
                        false,
                        move || state.open_dock(&c_btn, ZHIFANG_BENCH_DOCK_ID),
                    ))
                    .into_element()
            }));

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
                        text("台架配置")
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
            "char_peak_speed" | "char_no_load_torque_noise" => {
                body = body
                    .child(config_row(
                        "转速档数",
                        num_input_box(
                            Some(cfg.no_load_speed_steps as f64),
                            "档",
                            Some(3.0),
                            false,
                            Some(20.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.no_load_speed_steps = (v.round() as usize).clamp(3, 20)
                                })
                            },
                        ),
                    ))
                    .child(config_row(
                        "单档稳态时长",
                        num_input_box(
                            Some(cfg.speed_step_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(10000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.speed_step_dwell_ms = v.round() as u64
                                })
                            },
                        ),
                    ));
            }
            "char_speed_ripple"
            | "char_torque_ripple"
            | "char_rated_torque_noise"
            | "char_reversal_peak_torque" => {
                body = body.child(config_row(
                    "连续采样时长",
                    num_input_box(
                        Some(cfg.ripple_window_s),
                        "s",
                        Some(1.0),
                        false,
                        Some(120.0),
                        false,
                        move |v| state.update_char_config(|c| c.ripple_window_s = v),
                    ),
                ));
            }
            "char_no_load_startup_current"
            | "char_no_load_breakaway_torque"
            | "char_backdrive_start_torque" => {
                body = body
                    .child(config_row(
                        "周向测试点位数",
                        num_input_box(
                            Some(cfg.breakaway_trials as f64),
                            "点",
                            Some(3.0),
                            false,
                            Some(16.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.breakaway_trials = (v.round() as usize).clamp(3, 16)
                                })
                            },
                        ),
                    ))
                    .child(config_row(
                        "单点位斜坡时长",
                        num_input_box(
                            Some(cfg.speed_step_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(10000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.speed_step_dwell_ms = v.round() as u64
                                })
                            },
                        ),
                    ));
            }
            "char_torque_response" | "char_startup_inrush_current" => {
                body = body.child(config_row(
                    "单次采样窗口",
                    num_input_box(
                        Some(cfg.transient_window_ms as f64),
                        "ms",
                        Some(200.0),
                        false,
                        Some(5000.0),
                        false,
                        move |v| {
                            state.update_char_config(|c| c.transient_window_ms = v.round() as u64)
                        },
                    ),
                ));
            }
            "char_collision_latency" | "char_eccentric_impact" => {
                body = body
                    .child(config_row(
                        "触发阈值",
                        num_input_box(
                            Some(cfg.collision_threshold_pct),
                            "%",
                            Some(2.0),
                            false,
                            Some(80.0),
                            false,
                            move |v| state.update_char_config(|c| c.collision_threshold_pct = v),
                        ),
                    ))
                    .child(config_row(
                        "单次采样窗口",
                        num_input_box(
                            Some(cfg.transient_window_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(5000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.transient_window_ms = v.round() as u64
                                })
                            },
                        ),
                    ));
            }
            "char_kt" => {
                body = body
                    .child(config_row(
                        "电流点数",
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
                        "最大电流倍数",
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
                        "单点稳态时长",
                        num_input_box(
                            Some(cfg.kt_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(10000.0),
                            false,
                            move |v| state.update_char_config(|c| c.kt_dwell_ms = v.round() as u64),
                        ),
                    ))
                    .child(config_row(
                        "高流冷却间隔",
                        num_input_box(
                            Some(cfg.kt_cooldown_ms as f64),
                            "ms",
                            Some(0.0),
                            false,
                            Some(15000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.kt_cooldown_ms = v.round() as u64)
                            },
                        ),
                    ));
            }
            "char_min_detectable_torque" | "char_torque_loop_accuracy" => {
                body = body
                    .child(config_row(
                        "测试阶梯数",
                        num_input_box(
                            Some(cfg.kt_point_count as f64),
                            "档",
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
                        "单档稳态时长",
                        num_input_box(
                            Some(cfg.kt_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(10000.0),
                            false,
                            move |v| state.update_char_config(|c| c.kt_dwell_ms = v.round() as u64),
                        ),
                    ));
            }
            "char_torque_loop_bandwidth" => {
                body = body
                    .child(config_row(
                        "最高频率",
                        num_input_box(
                            Some(cfg.bandwidth_max_hz),
                            "Hz",
                            Some(10.0),
                            false,
                            Some(500.0),
                            false,
                            move |v| state.update_char_config(|c| c.bandwidth_max_hz = v),
                        ),
                    ))
                    .child(config_row(
                        "频点数量",
                        num_input_box(
                            Some(cfg.bandwidth_points as f64),
                            "点",
                            Some(4.0),
                            false,
                            Some(24.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| {
                                    c.bandwidth_points = (v.round() as usize).clamp(4, 24)
                                })
                            },
                        ),
                    ))
                    .child(config_row(
                        "单频点驻留时长",
                        num_input_box(
                            Some(cfg.bandwidth_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(5000.0),
                            false,
                            move |v| {
                                state
                                    .update_char_config(|c| c.bandwidth_dwell_ms = v.round() as u64)
                            },
                        ),
                    ));
            }
            "char_tn" => {
                body = body
                    .child(config_row(
                        "转速档数",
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
                        "负载档数",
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
                    ))
                    .child(config_row(
                        "单点稳态时长",
                        num_input_box(
                            Some(cfg.tn_point_dwell_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(10000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.tn_point_dwell_ms = v.round() as u64)
                            },
                        ),
                    ));
            }
            "char_rated_thermal" => {
                body = body
                    .child(config_row(
                        "连续测试时长",
                        num_input_box(
                            Some(cfg.rated_duration_s),
                            "s",
                            Some(30.0),
                            false,
                            Some(14400.0),
                            false,
                            move |v| state.update_char_config(|c| c.rated_duration_s = v),
                        ),
                    ))
                    .child(config_row(
                        "热平衡斜率",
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
            "char_sensor_temp_drift" => {
                body = body.child(config_row(
                    "温漂考核时长",
                    num_input_box(
                        Some(cfg.sensor_drift_duration_s),
                        "s",
                        Some(30.0),
                        false,
                        Some(7200.0),
                        false,
                        move |v| state.update_char_config(|c| c.sensor_drift_duration_s = v),
                    ),
                ));
            }
            "char_peak_torque" | "char_overload" => {
                body = body
                    .child(config_row(
                        "脉冲保持时长",
                        num_input_box(
                            Some(cfg.peak_pulse_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(5000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.peak_pulse_ms = v.round() as u64)
                            },
                        ),
                    ))
                    .child(config_row(
                        "过载冷却间隔",
                        num_input_box(
                            Some(cfg.peak_cooldown_ms as f64),
                            "ms",
                            Some(200.0),
                            false,
                            Some(15000.0),
                            false,
                            move |v| {
                                state.update_char_config(|c| c.peak_cooldown_ms = v.round() as u64)
                            },
                        ),
                    ));
            }
            _ => {}
        }

        if matches!(
            sel_id.as_str(),
            "char_speed_ripple"
                | "char_peak_speed"
                | "char_startup_inrush_current"
                | "char_no_load_torque_noise"
                | "char_rated_thermal"
                | "char_tn"
                | "char_collision_latency"
        ) {
            body = body.child(config_row(
                "加减速斜坡时长",
                num_input_box(
                    Some(cfg.vel_ramp_ms as f64),
                    "ms",
                    Some(100.0),
                    false,
                    Some(15000.0),
                    false,
                    move |v| {
                        state.update_char_config(|c| {
                            c.vel_ramp_ms = (v.round() as u64).clamp(20, 15000)
                        })
                    },
                ),
            ));
        }

        let is_pendulum = state
            .suite
            .get()
            .characteristic_cases
            .iter()
            .find(|c| c.id == sel_id)
            .is_some_and(|c| c.stage == "pendulum");
        if is_pendulum {
            body = body.child(config_row(
                "最大摆角限制",
                num_input_box(
                    Some(cfg.pendulum_max_angle_deg),
                    "°",
                    Some(10.0),
                    false,
                    Some(150.0),
                    false,
                    move |v| {
                        state
                            .update_char_config(|c| c.pendulum_max_angle_deg = v.clamp(10.0, 150.0))
                    },
                ),
            ));
        }

        body = body
            .child(config_row(
                "绕组温度上限",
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
                "驱动板温度上限",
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
                        text("测试参数")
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
