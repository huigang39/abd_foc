use super::{
    ShelfState,
    detail_views::{empty_box, render_database_tab, verdict_label, verdict_tone},
    store::{ShelfModel, format_bytes, format_compact_count},
};
use nsh_base::{button, tab, tabs};
use nsh_core::{
    element::{SubmitBehavior, element_ref, scroll},
    geometry::Axis,
    prelude::*,
};
use rtstudio_ui::{
    state::StudioCtx,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, choice_bar_reactive, editable_input, kpi_tile, page_header_bar,
        page_header_title, section_card, status_badge,
    },
};

pub(super) fn render(ctx: &StudioCtx, state: ShelfState) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .rounded_lg()
        .bg(pal::app_bg())
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(render_header())
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(render_model_sidebar(ctx, state))
                .child(render_main_pane(ctx, state)),
        )
        .into_element()
}

fn render_header() -> AnyElement {
    page_header_bar()
        .child(page_header_title("shelf", "货架"))
        .into_element()
}

fn render_model_sidebar(ctx: &StudioCtx, state: ShelfState) -> AnyElement {
    let c_sw = ctx.clone();
    let code_sig = ctx.code_state;
    let active_proj_memo = computed(move || {
        code_sig.get()["projectName"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    });

    view()
        .flex()
        .flex_col()
        .w(move || px(c_sw.responsive().sidebar_width))
        .h_full()
        .flex_shrink_0()
        .bg(pal::sidebar_bg())
        .border_r_1()
        .border_color(pal::sidebar_border())
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_2p5()
                .py_2()
                .gap_2()
                .border_b_1()
                .border_color(pal::sidebar_border())
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .h(px(28.0))
                        .px_2()
                        .gap_1p5()
                        .rounded(px(7.0))
                        .bg(pal::field_bg())
                        .border_1()
                        .border_color(pal::FIELD_BORDER)
                        .child(icon_svg("search", 12.5).text_color(pal::TEXT_FAINT))
                        .child(
                            editable_input(state.search, element_ref())
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY)
                                .bg(AdaptiveColor::TRANSPARENT)
                                .placeholder("搜索型号, 驱动板或编号..."),
                        ),
                )
                .child(choice_bar_reactive(
                    move || state.model_filter.get(),
                    &[("all", "全部型号"), ("with_units", "已有编号")],
                    true,
                    true,
                    move |v| state.model_filter.set(v),
                )),
        )
        .child(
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
                        .indicator_class("inset-x-[10px] rounded-[7px] shadow-2xs")
                        .indicator_style(|s| {
                            s.bg(pal::brand_soft())
                                .border_1()
                                .border_color(pal::brand_border())
                        })
                        .child(dynamic(move || {
                            let models = state.models.get();
                            let filter = state.model_filter.get();
                            let query = state.search.get().trim().to_lowercase();
                            let active_proj = active_proj_memo.get();

                            let visible: Vec<&ShelfModel> = models
                                .iter()
                                .filter(|m| filter != "with_units" || !m.units.is_empty())
                                .filter(|m| model_matches_query(m, &query))
                                .collect();

                            if state.loading.get() && models.is_empty() {
                                return view()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w_full()
                                    .py_10()
                                    .child(
                                        text("正在扫描货架目录...")
                                            .text_xs()
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                    .into_element();
                            }

                            if visible.is_empty() {
                                return view()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w_full()
                                    .px_3()
                                    .py_10()
                                    .child(
                                        text("没有匹配的关节模组型号")
                                            .text_xs()
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                    .into_element();
                            }

                            let mut list = view().flex().flex_col().w_full().gap_1();
                            for model in visible {
                                list = list.child(render_model_nav_item(
                                    state,
                                    model,
                                    model.name == active_proj,
                                ));
                            }
                            list.into_element()
                        })),
                ),
        )
        .into_element()
}

fn model_matches_query(model: &ShelfModel, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    model.name.to_lowercase().contains(query)
        || model.actuator_name.to_lowercase().contains(query)
        || model.board_model.to_lowercase().contains(query)
        || model.mcu.to_lowercase().contains(query)
        || model.encoder_name.to_lowercase().contains(query)
        || model
            .torque_sensor
            .as_deref()
            .is_some_and(|s| s.to_lowercase().contains(query))
        || model
            .units
            .iter()
            .any(|u| u.sn.to_lowercase().contains(query))
}

fn render_model_nav_item(
    state: ShelfState,
    model: &ShelfModel,
    is_active_project: bool,
) -> AnyElement {
    let name = model.name.clone();
    let name_sel = name.clone();
    let name_hov = name.clone();
    let name_txt = name.clone();
    let name_press = name.clone();

    let mut sub_parts = Vec::new();
    if !model.actuator_name.is_empty() {
        sub_parts.push(model.actuator_name.clone());
    }
    if !model.board_model.is_empty() {
        sub_parts.push(model.board_model.clone());
    }
    let sub_text = sub_parts.join(" · ");
    let unit_cnt = model.units.len();
    let assigned_cnt = model.assigned_unit_count();

    tab()
        .selected(move || state.selected_model.get().as_deref() == Some(name_sel.as_str()))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_2p5()
        .py_2()
        .gap_2()
        .rounded(px(7.0))
        .cursor(Cursor::Pointer)
        .hover(move |h| {
            h.bg(move || {
                if state.selected_model.get().as_deref() == Some(name_hov.as_str()) {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .on_press(move || state.select_model(name_press.clone()))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap_0p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            text(name)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || {
                                    if state.selected_model.get().as_deref()
                                        == Some(name_txt.as_str())
                                    {
                                        pal::brand_ink()
                                    } else {
                                        pal::TEXT_PRIMARY
                                    }
                                }),
                        )
                        .when(is_active_project, |v| {
                            v.child(
                                view()
                                    .px_1p5()
                                    .rounded_full()
                                    .bg(pal::ACCENT_BLUE_SOFT)
                                    .border_1()
                                    .border_color(pal::ACCENT_BLUE_BORDER)
                                    .child(
                                        text("当前")
                                            .text_size(px(10.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::ACCENT_BLUE),
                                    ),
                            )
                        }),
                )
                .child(
                    text(if sub_text.is_empty() {
                        "—".into()
                    } else {
                        sub_text
                    })
                    .text_xs()
                    .text_color(pal::TEXT_FAINT),
                ),
        )
        .child(
            view()
                .px_2()
                .py_0p5()
                .rounded_full()
                .bg(if assigned_cnt > 0 {
                    pal::brand_soft()
                } else if unit_cnt > 0 {
                    pal::MUTED_BG
                } else {
                    pal::HOVER_CLEAR
                })
                .border_1()
                .border_color(if assigned_cnt > 0 {
                    pal::brand_border()
                } else {
                    pal::BORDER
                })
                .child(
                    text(if unit_cnt == 0 {
                        "0".into()
                    } else if assigned_cnt > 0 {
                        format!("{assigned_cnt} 台")
                    } else {
                        format!("{unit_cnt} 项")
                    })
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if assigned_cnt > 0 {
                        pal::brand_ink()
                    } else {
                        pal::TEXT_FAINT
                    }),
                ),
        )
        .into_element()
}

fn render_main_pane(ctx: &StudioCtx, state: ShelfState) -> AnyElement {
    let c = ctx.clone();
    let route_memo = computed(move || {
        let sel_sn = state.selected_sn.get();
        let sel_model = state.selected_model.get();
        if let Some(sn) = sel_sn {
            return (sel_model, Some(sn));
        }
        let models = state.models.get();
        let eff_model = sel_model
            .filter(|name| models.iter().any(|m| m.name == *name))
            .or_else(|| models.first().map(|m| m.name.clone()));
        (eff_model, None)
    });
    view()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .overflow_hidden()
        .child(dynamic(move || match route_memo.get() {
            (model_name, Some(sn)) => {
                render_unit_detail_view(&c, state, model_name.unwrap_or_default(), sn)
            }
            (Some(model_name), None) => render_model_shelf_view(&c, state, model_name),
            (None, None) => empty_box("shelf", "当前工作区未发现关节模组型号"),
        }))
        .into_element()
}

#[derive(Clone, PartialEq)]
struct ModelOverviewSpec {
    project_path: std::path::PathBuf,
    actuator_name: String,
    reducer_ratio: Option<f64>,
    rated_output_torque_nm: Option<f64>,
    max_output_torque_nm: Option<f64>,
    board_model: String,
    rated_current_a: Option<f64>,
    max_current_a: Option<f64>,
    encoder_name: String,
    encoder_detail: String,
    torque_sensor: Option<String>,
    torque_sensor_interface: Option<String>,
}

fn render_model_shelf_view(ctx: &StudioCtx, state: ShelfState, model_name: String) -> AnyElement {
    let code_sig = ctx.code_state;
    let link_sig = ctx.link_fast;
    let model_name_active = model_name.clone();
    let is_active_memo = computed(move || {
        code_sig.get()["projectName"].as_str() == Some(model_name_active.as_str())
    });
    let live_sn_memo = computed(move || {
        let fast = link_sig.get();
        if fast["connected"] == true {
            Some(fast["deviceSn"].as_str().unwrap_or("").to_owned())
        } else {
            None
        }
    });

    let m_ov = model_name.clone();
    let overview_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_ov)
            .map(|m| ModelOverviewSpec {
                project_path: m.project_path.clone(),
                actuator_name: m.actuator_name.clone(),
                reducer_ratio: m.reducer_ratio,
                rated_output_torque_nm: m.rated_output_torque_nm,
                max_output_torque_nm: m.max_output_torque_nm,
                board_model: m.board_model.clone(),
                rated_current_a: m.rated_current_a,
                max_current_a: m.max_current_a,
                encoder_name: m.encoder_name.clone(),
                encoder_detail: m.encoder_detail.clone(),
                torque_sensor: m.torque_sensor.clone(),
                torque_sensor_interface: m.torque_sensor_interface.clone(),
            })
    });

    let m_keys = model_name.clone();
    let unit_keys_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_keys)
            .map(|m| {
                m.units
                    .iter()
                    .map(|u| (u.sn.clone(), u.is_unassigned))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });

    let c_open = ctx.clone();
    let c_add = ctx.clone();
    let c_add_sub = ctx.clone();
    let c_grid = ctx.clone();
    let m_grid = model_name.clone();

    let header_actions = dynamic(move || {
        let is_active = is_active_memo.get();
        let Some(ov) = overview_memo.get() else {
            return view().into_element();
        };
        let c = c_open.clone();
        let p = ov.project_path;
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .when(is_active, |v| v.child(status_badge("当前打开工程", "info")))
            .when(!is_active, |v| {
                v.child(action_btn(
                    "打开此工程",
                    Some("folder"),
                    BtnTone::Primary,
                    false,
                    move || state.open_model_project(&c, p.clone()),
                ))
            })
            .into_element()
    })
    .into_element();

    let overview_body = dynamic(move || {
        let Some(model) = overview_memo.get() else {
            return view().into_element();
        };
        let mut actuator_parts = Vec::new();
        if let Some(ratio) = model.reducer_ratio {
            actuator_parts.push(format!("减速比 {}:1", format_trim_f64(ratio)));
        }
        match (model.rated_output_torque_nm, model.max_output_torque_nm) {
            (Some(r), Some(m)) => actuator_parts.push(format!(
                "额定/峰值 {} / {} N·m",
                format_trim_f64(r),
                format_trim_f64(m)
            )),
            (Some(r), None) => actuator_parts.push(format!("额定 {} N·m", format_trim_f64(r))),
            _ => {}
        }
        let actuator_sub = (!actuator_parts.is_empty()).then(|| actuator_parts.join(" · "));

        let board_sub = match (model.rated_current_a, model.max_current_a) {
            (Some(r), Some(m)) => Some(format!(
                "额定/峰值 {} / {} A",
                format_trim_f64(r),
                format_trim_f64(m)
            )),
            (Some(r), None) => Some(format!("额定 {} A", format_trim_f64(r))),
            _ => None,
        };
        let encoder_sub = (!model.encoder_detail.is_empty()).then(|| model.encoder_detail.clone());
        let sensor_txt = model.torque_sensor.clone().unwrap_or_else(|| "无".into());

        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap_2p5()
                    .child(kpi_tile(
                        "执行器",
                        if model.actuator_name.is_empty() {
                            "—".into()
                        } else {
                            model.actuator_name
                        },
                        "",
                        actuator_sub,
                    ))
                    .child(kpi_tile(
                        "驱动板",
                        if model.board_model.is_empty() {
                            "—".into()
                        } else {
                            model.board_model
                        },
                        "",
                        board_sub,
                    ))
                    .child(kpi_tile("编码器", model.encoder_name, "", encoder_sub))
                    .child(kpi_tile(
                        "力矩传感器",
                        sensor_txt,
                        "",
                        model.torque_sensor_interface,
                    )),
            )
            .into_element()
    })
    .into_element();

    let add_unit_bar = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w(px(190.0))
                .h(px(28.0))
                .px_2()
                .rounded(px(7.0))
                .bg(pal::field_bg())
                .border_1()
                .border_color(pal::FIELD_BORDER)
                .child(
                    editable_input(state.new_sn_draft, element_ref())
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .bg(AdaptiveColor::TRANSPARENT)
                        .placeholder("输入新编号 (如 5 / SN-01)")
                        .submit_behavior(SubmitBehavior::Submit)
                        .on_submit(move |_: &str| state.add_unit_from_draft(&c_add_sub)),
                ),
        )
        .child(action_btn(
            "新增编号",
            Some("plus"),
            BtnTone::Outline,
            false,
            move || state.add_unit_from_draft(&c_add),
        ))
        .into_element();

    let units_body = dynamic(move || {
        let keys = unit_keys_memo.get();
        if keys.is_empty() {
            return empty_box("shelf", "该型号下暂无已入库编号");
        }
        let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
        for (unit_sn, unit_unassigned) in keys {
            let sn_live = unit_sn.clone();
            let is_live = computed(move || {
                if !is_active_memo.get() {
                    return false;
                }
                match live_sn_memo.get() {
                    Some(sn) => {
                        (unit_unassigned && sn.is_empty()) || (!unit_unassigned && sn == sn_live)
                    }
                    None => false,
                }
            });
            grid = grid.child(render_unit_card(
                &c_grid,
                state,
                &m_grid,
                unit_sn,
                unit_unassigned,
                is_live,
            ));
        }
        grid.into_element()
    })
    .into_element();

    let units_card = view()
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
                .gap_3()
                .px_3p5()
                .py_2()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(move || format!("样品 ({})", unit_keys_memo.get().len()))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(add_unit_bar),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .p_3()
                .gap_2p5()
                .child(units_body),
        );

    scroll()
        .flex_1()
        .size_full()
        .bg(pal::app_bg())
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(1240.0))
                .p_4()
                .gap_3()
                .child(section_card(
                    model_name,
                    "",
                    Some(header_actions),
                    overview_body,
                ))
                .child(units_card),
        )
        .into_element()
}

fn render_unit_card(
    ctx: &StudioCtx,
    state: ShelfState,
    model_name: &str,
    unit_sn: String,
    unit_unassigned: bool,
    is_live: Memo<bool>,
) -> AnyElement {
    let title = if unit_unassigned {
        "未知 SN (_unassigned)".to_owned()
    } else {
        format!("编号 {unit_sn}")
    };
    let c_open = ctx.clone();
    let m_open = model_name.to_owned();
    let sn_open = unit_sn.clone();
    let m_memo = model_name.to_owned();
    let sn_memo = unit_sn;
    let unit_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_memo)
            .and_then(|m| m.units.iter().find(|u| u.sn == sn_memo))
            .cloned()
    });

    button()
        .flex()
        .flex_col()
        .w(px(340.0))
        .min_w(px(280.0))
        .flex_grow(1.0)
        .p_3p5()
        .gap_2p5()
        .rounded(px(12.0))
        .cursor(Cursor::Pointer)
        .bg(pal::card_bg())
        .border_1()
        .border_color(move || {
            if is_live.get() {
                pal::brand_border()
            } else {
                pal::control_border()
            }
        })
        .app_class("shadow-2xs transition-colors duration-150 ease-out")
        .hover(|h| h.bg(pal::card_subtle()).border_color(pal::primary_border()))
        .on_press(move || state.open_unit(&c_open, m_open.clone(), sn_open.clone()))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icon_svg("cpu", 15.0).text_color(if unit_unassigned {
                            pal::TEXT_MUTED
                        } else {
                            pal::brand_ink()
                        }))
                        .child(
                            text(title)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(dynamic(move || {
                            if is_live.get() {
                                status_badge("在线", "success")
                            } else {
                                view().into_element()
                            }
                        }))
                        .child(icon_svg("chevron-right", 14.0).text_color(pal::TEXT_FAINT)),
                ),
        )
        .child(dynamic(move || {
            let Some(unit) = unit_memo.get() else {
                return view().into_element();
            };
            let test_badge = match &unit.latest_test_verdict {
                Some(v) => status_badge(
                    format!("验收 {} ({})", verdict_label(v), unit.latest_test_summary),
                    verdict_tone(v),
                ),
                None => status_badge("暂无验收报告", "neutral"),
            };
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(test_badge)
                        .when(unit.calibration_count > 0, |v| {
                            v.child(status_badge(
                                format!("{} 次校准", unit.calibration_count),
                                "info",
                            ))
                        })
                        .when(unit.error_event_count > 0, |v| {
                            v.child(status_badge(
                                format!("{} 条故障", unit.error_event_count),
                                "warning",
                            ))
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .w_full()
                        .gap_x_4()
                        .gap_y_1()
                        .child(mini_stat("会话", unit.session_count.to_string()))
                        .child(mini_stat("参数", unit.param_snapshot_count.to_string()))
                        .child(mini_stat("数据库", unit.db_file_count.to_string()))
                        .child(mini_stat(
                            "示波器",
                            format_compact_count(unit.scope_sample_count),
                        ))
                        .child(mini_stat("报告", unit.test_report_count.to_string()))
                        .child(mini_stat(
                            "截屏录屏",
                            (unit.screenshot_count + unit.recording_count).to_string(),
                        ))
                        .when(unit.backup_count > 0, |v| {
                            v.child(mini_stat("备份", unit.backup_count.to_string()))
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .pt_2()
                        .border_t_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(if unit.last_activity.is_empty() {
                                "暂无活动时间".into()
                            } else {
                                format!("最近更新 {}", unit.last_activity)
                            })
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                        )
                        .child(
                            text(format_bytes(unit.total_bytes))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                        ),
                )
                .into_element()
        }))
        .into_element()
}

fn mini_stat(label: &str, value: String) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            text(label.to_owned())
                .text_xs()
                .line_height(px(16.0))
                .text_color(pal::TEXT_FAINT),
        )
        .child(
            text(value)
                .app_class("tabular-nums")
                .text_xs()
                .line_height(px(16.0))
                .font_family(pal::FONT_MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

fn render_unit_detail_view(
    ctx: &StudioCtx,
    state: ShelfState,
    model_name: String,
    sn: String,
) -> AnyElement {
    let sn_display = if sn == "_unassigned" {
        "未知 SN (_unassigned)".to_owned()
    } else {
        format!("编号 {sn}")
    };
    let c_body = ctx.clone();
    let header_meta = computed(move || {
        state
            .detail
            .get()
            .map(|d| (d.total_bytes, d.last_activity.clone()))
    });
    let has_detail = computed(move || state.detail.get().is_some());
    let show_loading = computed(move || state.detail_loading.get() && !has_detail.get());

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_4()
                .py_3()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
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
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(format!("{model_name} / {sn_display}"))
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(dynamic(move || {
                                    let Some((total_bytes, last_activity)) = header_meta.get()
                                    else {
                                        return view().into_element();
                                    };
                                    text(format!(
                                        "{} · 最近更新 {}",
                                        format_bytes(total_bytes),
                                        if last_activity.is_empty() {
                                            "—"
                                        } else {
                                            &last_activity
                                        }
                                    ))
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED)
                                    .into_element()
                                })),
                        ),
                ),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .bg(pal::app_bg())
                .overflow_hidden()
                .child(dynamic(move || {
                    if show_loading.get() {
                        return view()
                            .flex()
                            .flex_1()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .py_12()
                            .gap_2()
                            .child(
                                icon_svg("loader-circle", 20.0)
                                    .text_color(pal::brand_ink())
                                    .animate_spin(),
                            )
                            .child(
                                text("正在读取设备测试数据与 SQLite 数据库...")
                                    .text_sm()
                                    .text_color(pal::TEXT_MUTED),
                            )
                            .into_element();
                    }
                    if !has_detail.get() {
                        return view()
                            .flex()
                            .flex_1()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .child(empty_box("database", "未能加载该编号数据"))
                            .into_element();
                    }
                    render_detail_body(&c_body, state)
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_start()
                .flex_shrink_0()
                .w_full()
                .px_4()
                .py_2p5()
                .bg(pal::card_bg())
                .border_t_1()
                .border_color(pal::BORDER)
                .child(action_btn(
                    "返回",
                    Some("guide-left"),
                    BtnTone::Outline,
                    false,
                    move || state.back_to_model(),
                )),
        )
        .into_element()
}

fn render_detail_body(ctx: &StudioCtx, state: ShelfState) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .max_w(px(1680.0))
        .p_4()
        .overflow_hidden()
        .child(render_database_tab(ctx, state))
        .into_element()
}

fn format_trim_f64(v: f64) -> String {
    let raw = format!("{v:.2}");
    raw.trim_end_matches('0').trim_end_matches('.').to_owned()
}
