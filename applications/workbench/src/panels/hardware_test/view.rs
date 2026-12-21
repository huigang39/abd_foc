use super::runner::{COMM_TRANSPORTS, CaseRecord, CaseStatus, transport_label};
use super::spec::{SuiteDefaults, TestCaseSpec};
use super::{
    ENCODER_VARIANTS, HardwareTestState, TEST_DETAIL_PANEL, TEST_WORKSPACE_ID,
    default_test_dock_layout, is_comm_case, *,
};
use nsh_base::{
    button,
    dock::{
        DockAreaApi, DockAreaLayout, DockDropIndicator, DockPanel, DockPanelOptions, DockPlacement,
        DockTab, dock_area,
    },
    tab, tabs,
    text_view::{MarkdownOptions, TextViewPart as Part, TextViewParts, text_view},
};
use nsh_core::{
    ContextMenuEvent, MouseEvent,
    element::{element_ref, scroll},
    geometry::Axis,
};
use rtstudio_ui::{
    renderer::render_dock_panel_body,
    shell::detach_panel,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, choice_bar_reactive, compact_icon_btn, dropdown_select,
        editable_input, page_header_bar, page_header_title, status_badge,
        underline_tabs_bar_reactive, value_slider_box_opts,
    },
};
use std::{cell::RefCell, rc::Rc};

pub(super) fn render(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    install_markdown_styles();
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
        .child(render_header(ctx, state))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(render_master_list(ctx, state))
                .child(render_test_dock_area(ctx, state)),
        )
        .into_element()
}

fn install_markdown_styles() {
    provide_context(
        TextViewParts::new()
            .part(Part::Root, |s| {
                s.min_w(px(0.0))
                    .text_sm()
                    .line_height(px(22.0))
                    .text_color(pal::TEXT_PRIMARY)
                    .gap(px(8.0))
            })
            .part(Part::Heading, |s| {
                s.text_size(px(15.0)).line_height(px(22.0)).mt(px(4.0))
            })
            .part(Part::Heading1, |s| {
                s.text_size(px(18.0)).line_height(px(26.0))
            })
            .part(Part::Heading2, |s| {
                s.text_size(px(16.0)).line_height(px(24.0))
            })
            .part(Part::TableHead, |s| s.bg(pal::card_subtle()))
            .part(Part::CodeBlock, |s| {
                s.rounded(px(8.0)).bg(pal::card_subtle())
            })
            .part(Part::Link, |s| s.text_color(pal::ACCENT_BLUE)),
    );
}

fn render_header(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let c_start = ctx.clone();
    let c_rst = ctx.clone();
    let c_shelf = ctx.clone();
    let c_exp = ctx.clone();

    page_header_bar()
        .child(page_header_title("clipboard-check", "测试"))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(dynamic(move || {
                    let suite = state.suite.get();
                    let code = c_start.code_state.get();
                    let recs = state.records.get();
                    let active_group = state.active_group.get();
                    let filter = state.filter.get();
                    let running_id = state.running_id.get();
                    let batch = state.batch_running.get();
                    let any_running = running_id.is_some() || batch;
                    let c_act = c_start.clone();
                    if any_running {
                        return action_btn(
                            "停止",
                            Some("stop"),
                            BtnTone::Danger,
                            false,
                            move || state.stop_active(&c_act),
                        );
                    }
                    let visible = HardwareTestState::visible_cases(
                        &suite,
                        &code,
                        &recs,
                        &active_group,
                        &filter,
                    );
                    let selected_id = resolve_selected_id(&visible, state.expanded_id.get());
                    let Some(case_id) = selected_id else {
                        return action_btn("开始", Some("play"), BtnTone::Primary, true, || {});
                    };
                    let rec = recs.get(&case_id).cloned().unwrap_or_default();
                    let (label, icon, tone) = if matches!(
                        rec.status,
                        CaseStatus::Pass | CaseStatus::Fail | CaseStatus::Skip
                    ) {
                        ("重测", "refresh", BtnTone::Outline)
                    } else {
                        ("开始", "play", BtnTone::Primary)
                    };
                    action_btn(label, Some(icon), tone, false, move || {
                        state.start_case(&c_act, &case_id);
                    })
                }))
                .child(action_btn(
                    "存至货架",
                    Some("shelf"),
                    BtnTone::Subtle,
                    false,
                    move || state.save_report_to_shelf(&c_shelf),
                ))
                .child(action_btn(
                    "导出报告",
                    Some("save"),
                    BtnTone::Outline,
                    false,
                    move || state.export_report_dialog(&c_exp),
                ))
                .child(action_btn(
                    "重置",
                    Some("refresh"),
                    BtnTone::Ghost,
                    false,
                    move || state.reset_all(&c_rst),
                )),
        )
        .into_element()
}

fn test_dock_tab_meta(ctx: &StudioCtx, panel_id: &str) -> (String, String) {
    if panel_id == TEST_DETAIL_PANEL {
        return ("测试详情".into(), "clipboard-check".into());
    }
    let doc = ctx.workbench.get_untracked();
    let panels = doc["workspaces"]
        .as_array()
        .and_then(|arr| arr.iter().find(|w| w["id"] == TEST_WORKSPACE_ID))
        .map(|ws| rtstudio_ui::workbench::panels::dock_panels(&doc, ws))
        .unwrap_or_else(|| rtstudio_ui::workbench::panels::shared_dock_panels(&doc).to_vec());
    if let Some(spec) = rtstudio_ui::workbench::panels::resolve(&panels, panel_id) {
        if spec["scopeTab"].is_string() {
            let _ = ctx.scope_metadata.get();
            let title = rtstudio_ui::workbench::panels::dynamic_title(
                &panels,
                panel_id,
                &ctx.scope_buf.borrow(),
                &ctx.link_fast.get_untracked(),
            )
            .unwrap_or_else(|| panel_id.to_owned());
            return (title, "scope".into());
        }
        return (
            spec["title"].as_str().unwrap_or(panel_id).to_owned(),
            spec["icon"].as_str().unwrap_or("layout").to_owned(),
        );
    }
    ("面板".into(), "layout".into())
}

fn render_test_dock_area(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let mut panel_opts = Vec::new();
    let mut detail_opt = DockPanelOptions::new(TEST_DETAIL_PANEL.to_owned());
    detail_opt.closable = Some(false);
    detail_opt.zoomable = Some(true);
    panel_opts.push(detail_opt);
    let wb = ctx.workbench.get_untracked();
    if let Some(ws) = wb["workspaces"]
        .as_array()
        .and_then(|arr| arr.iter().find(|w| w["id"] == TEST_WORKSPACE_ID))
    {
        for p in rtstudio_ui::workbench::panels::dock_panels(&wb, ws) {
            if let Some(pid) = p["id"].as_str() {
                let mut opt = DockPanelOptions::new(pid.to_owned());
                opt.closable = Some(p["closable"].as_bool().unwrap_or(true));
                opt.zoomable = Some(p["zoomable"].as_bool().unwrap_or(true));
                panel_opts.push(opt);
            }
        }
    }

    let layouts_sig = ctx.dock_layouts;
    let dock_ref = ctx.dock_ref.clone();
    let ref_for_tab = dock_ref.clone();
    let ref_for_tbar = dock_ref.clone();
    let c_tab = ctx.clone();
    let c_drag = ctx.clone();
    let c_panel = ctx.clone();
    let c_opts = ctx.clone();

    let area = dock_area()
        .layout(move || {
            layouts_sig
                .get()
                .get(TEST_WORKSPACE_ID)
                .cloned()
                .unwrap_or_else(default_test_dock_layout)
        })
        .panels(move || {
            let mut opts = panel_opts.clone();
            for id in c_opts.tracked_floating_panel_ids() {
                if let Some(opt) = opts.iter_mut().find(|p| p.id.as_str() == id) {
                    opt.visible = Some(false);
                } else {
                    let mut opt = DockPanelOptions::new(id);
                    opt.visible = Some(false);
                    opts.push(opt);
                }
            }
            opts
        })
        .group_class("bg-[#F6F6F9] dark:bg-[#16191F]")
        .tab_bar_class(
            "flex-row items-center h-8 px-1.5 gap-0.5 bg-[#F1F2F5] dark:bg-[#1A1D23] border-b border-[#E4E4E7] dark:border-[#2D3036]",
        )
        .tab_class("flex-row items-center select-none cursor-pointer")
        .content_class("bg-[#F6F6F9] dark:bg-[#16191F]")
        .dock_class("bg-[#F6F6F9] dark:bg-[#16191F]")
        .handle_class(
            "bg-[#E4E4E7] dark:bg-[#2D3036] group-hover:bg-[#8CBA22] dark:group-hover:bg-[#C4EC6A] group-active:bg-[#4A840A] dark:group-active:bg-[#D0F280] transition-colors duration-150 ease-out",
        )
        .handle_thumb_class(
            "h-7 w-[4px] rounded-full bg-[#CACBCD] dark:bg-[#393C42] opacity-70 scale-y-75 group-hover:opacity-100 group-hover:scale-y-110 group-hover:w-[5px] group-hover:bg-[#4A840A] dark:group-hover:bg-[#C8F26D] group-active:opacity-100 group-active:scale-y-125 group-active:bg-[#4A840A] dark:group-active:bg-[#D0F280] transition-all ease-spring-[620,36]",
        )
        .drop_indicator_class(
            "rounded-lg border-2 border-[#4A840A] dark:border-[#C4EC6A] bg-[#8CC01D]/15",
        )
        .render_tab(move |tab: &DockTab| {
            let pid_str = tab.panel.as_str();
            let (title, icon) = test_dock_tab_meta(&c_tab, pid_str);
            let is_active = tab.active;
            let closable = pid_str != TEST_DETAIL_PANEL;
            let pid_close = tab.panel.clone();
            let area_close = ref_for_tab.clone();
            let can_float = pid_str.starts_with("op::");
            let c_float = c_tab.clone();
            let float_id = pid_str.to_owned();

            view()
                .flex()
                .flex_row()
                .items_center()
                .h(px(25.0))
                .px_2p5()
                .gap_1p5()
                .rounded(px(6.0))
                .bg(if is_active {
                    pal::card_bg()
                } else {
                    pal::HOVER_CLEAR
                })
                .when(is_active, |s| {
                    s.border_1()
                        .border_color(pal::control_border())
                        .app_class("shadow-2xs")
                })
                .hover(|h| {
                    if !is_active {
                        h.bg(pal::HOVER_WHISPER)
                    } else {
                        h
                    }
                })
                .when(can_float, |v| {
                    v.on_context_menu(move |_: &ContextMenuEvent| {
                        detach_panel(&c_float, &float_id, None);
                    })
                })
                .child(icon_svg(&icon, 12.5).text_color(if is_active {
                    pal::TEXT_PRIMARY
                } else {
                    pal::TEXT_FAINT
                }))
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_active {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_MUTED
                        }),
                )
                .when(closable, |r| {
                    r.child(
                        view()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(15.0))
                            .ml_0p5()
                            .rounded(px(3.0))
                            .hover(|h| h.bg(pal::ACTIVE_SURFACE))
                            .on_press(move || {
                                if let Some(api) = area_close.api::<DockAreaApi>() {
                                    api.remove_panel(pid_close.clone());
                                }
                            })
                            .child(icon_svg("close", 10.0).text_color(pal::TEXT_FAINT)),
                    )
                })
        })
        .render_toolbar(move |tab: &DockTab| {
            let group_id = tab.group;
            let zoomed = tab.zoomed;
            let area_z = ref_for_tbar.clone();
            let zoom_label = if zoomed { "还原面板" } else { "最大化面板" };
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .gap_1()
                .pr_1()
                .child(
                    button()
                        .accessibility_label(zoom_label)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.0))
                        .rounded(px(4.0))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .on_press(move || {
                            if let Some(api) = area_z.api::<DockAreaApi>() {
                                api.toggle_zoom(Some(group_id));
                            }
                        })
                        .child(
                            icon_svg(if zoomed { "minimize" } else { "maximize" }, 13.5)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                )
        })
        .render_drag_preview(move |tab: &DockTab| {
            let (title, icon) = test_dock_tab_meta(&c_drag, tab.panel.as_str());
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_3()
                .py_1p5()
                .rounded_md()
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::BORDER_STRONG)
                .child(icon_svg(&icon, 13.0).text_color(pal::TEXT_PRIMARY))
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
        })
        .render_drop_indicator(|_: &DockDropIndicator| {
            view()
                .size_full()
                .rounded_lg()
                .bg(pal::DROP_ZONE_BG)
                .border_2()
                .border_color(pal::DROP_ZONE_BORDER)
        })
        .render_empty(|_: &DockPlacement| view().size_full().bg(pal::app_bg()))
        .render_panel(move |panel: &DockPanel| {
            let pid = panel.id.as_str();
            if pid == TEST_DETAIL_PANEL {
                return render_detail_pane(&c_panel, state);
            }
            let pid_owned = pid.to_owned();
            let c = c_panel.clone();
            let c_det = c_panel.clone();
            let detached = computed(move || c_det.is_panel_floating(&pid_owned));
            let pid_lookup = pid.to_owned();
            let body = dynamic(move || {
                if detached.get() {
                    return view().into_element();
                }
                let doc = c.workbench.get();
                let specs = doc["workspaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|w| w["id"] == "operate")
                    .and_then(|w| w["panels"].as_array())
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                match rtstudio_ui::workbench::panels::resolve(specs, &pid_lookup) {
                    Some(spec) => nsh_core::element::untracked(|| {
                        render_dock_panel_body(&c, &spec)
                    }),
                    None => view()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_full()
                        .child(text("未找到对应面板").text_sm().text_color(pal::TEXT_MUTED))
                        .into_element(),
                }
            })
            .into_element();
            let media = c_panel.media_panel;
            let name = pid.to_owned();
            view()
                .size_full()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .on_mouse_enter(move |_: &MouseEvent| {
                    if media.get_untracked() != name {
                        media.set(name.clone());
                    }
                })
                .child(body)
                .into_element()
        })
        .on_layout_change(move |next: &DockAreaLayout| {
            let mut map = layouts_sig.get_untracked();
            map.insert(TEST_WORKSPACE_ID.to_owned(), next.clone());
            layouts_sig.set(map);
        })
        .component_ref(&dock_ref)
        .flex_1()
        .size_full();

    view()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .child(area)
        .child(ctx.pdo_drag_indicator())
        .into_element()
}

#[derive(Clone, PartialEq)]
struct MasterGroupSection {
    id: String,
    title: String,
    collapsed: bool,
    applicable_ids: Vec<String>,
    visible_cases: Vec<TestCaseSpec>,
}

fn render_master_list(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let c_sw = ctx.clone();
    let c_row = ctx.clone();
    let c_list = ctx.clone();
    let c_sel = ctx.clone();
    let empty_recs = std::collections::BTreeMap::<String, CaseRecord>::new();

    let sections = computed(move || {
        let suite = state.suite.get();
        let code = c_list.code_state.get();
        let active_group = state.active_group.get();
        let collapsed_groups = state.collapsed_groups.get();
        let filter = state.filter.get();
        let applicable = HardwareTestState::applicable_cases(&suite, &code);
        let visible = if filter == "failed" {
            let recs = state.records.get();
            HardwareTestState::visible_cases(&suite, &code, &recs, &active_group, &filter)
        } else {
            HardwareTestState::visible_cases(&suite, &code, &empty_recs, &active_group, &filter)
        };

        let mut out = Vec::new();
        for group in &suite.groups {
            if active_group != "all" && active_group != group.id {
                continue;
            }
            let visible_cases: Vec<TestCaseSpec> = visible
                .iter()
                .filter(|c| c.group == group.id)
                .cloned()
                .collect();
            if visible_cases.is_empty() {
                continue;
            }
            let applicable_ids: Vec<String> = applicable
                .iter()
                .filter(|c| c.group == group.id)
                .map(|c| c.id.clone())
                .collect();
            out.push(MasterGroupSection {
                id: group.id.clone(),
                title: group.title.clone(),
                collapsed: collapsed_groups.contains(&group.id),
                applicable_ids,
                visible_cases,
            });
        }
        out
    });

    let selected_id = computed(move || {
        let suite = state.suite.get();
        let code = c_sel.code_state.get();
        let recs = state.records.get();
        let active_group = state.active_group.get();
        let filter = state.filter.get();
        let visible =
            HardwareTestState::visible_cases(&suite, &code, &recs, &active_group, &filter);
        resolve_selected_id(&visible, state.expanded_id.get())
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
                .px_2()
                .pt_1()
                .bg(pal::card_bg())
                .child(underline_tabs_bar_reactive(
                    move || state.filter.get(),
                    &[
                        ("all", "全部"),
                        ("auto", "自动"),
                        ("manual", "人工"),
                        ("failed", "失败"),
                    ],
                    true,
                    move |v| state.filter.set(v),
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
                            let groups = sections.get();
                            if groups.is_empty() {
                                return view()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .w_full()
                                    .px_4()
                                    .py_10()
                                    .child(
                                        text("当前筛选条件下没有测试项")
                                            .text_sm()
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                    .into_element();
                            }

                            let mut list = view().flex().flex_col().w_full().gap_1();
                            for (idx, group) in groups.into_iter().enumerate() {
                                let is_collapsed = group.collapsed;
                                let gid = group.id.clone();
                                let app_ids = Rc::new(group.applicable_ids);
                                let c_gf = c_row.clone();

                                list = list.child(
                                    button()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .w_full()
                                        .h(px(32.0))
                                        .when(idx > 0, |b| b.mt_2p5())
                                        .px_2()
                                        .rounded(px(6.0))
                                        .cursor(Cursor::Pointer)
                                        .bg(pal::HOVER_CLEAR)
                                        .hover(|h| h.bg(pal::HOVER_WHISPER))
                                        .on_press(move || state.toggle_group(&gid))
                                        .child(
                                            view()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    icon_svg(
                                                        if is_collapsed {
                                                            "chevron-right"
                                                        } else {
                                                            "chevron-down"
                                                        },
                                                        14.0,
                                                    )
                                                    .text_color(pal::TEXT_MUTED),
                                                )
                                                .child(
                                                    text(group.title)
                                                        .text_size(move || {
                                                            px(c_gf.responsive().nav_font_size
                                                                + 2.0)
                                                        })
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(pal::TEXT_PRIMARY),
                                                ),
                                        )
                                        .child(dynamic(move || {
                                            let recs = state.records.get();
                                            let g_total = app_ids.len();
                                            let g_pass = app_ids
                                                .iter()
                                                .filter(|id| {
                                                    recs.get(id.as_str()).is_some_and(|r| {
                                                        r.status == CaseStatus::Pass
                                                    })
                                                })
                                                .count();
                                            let g_fail = app_ids
                                                .iter()
                                                .filter(|id| {
                                                    recs.get(id.as_str()).is_some_and(|r| {
                                                        r.status == CaseStatus::Fail
                                                    })
                                                })
                                                .count();
                                            let count_color = if g_fail > 0 {
                                                pal::DANGER
                                            } else if g_pass == g_total && g_total > 0 {
                                                pal::brand_ink()
                                            } else {
                                                pal::TEXT_FAINT
                                            };
                                            text(format!("{g_pass}/{g_total}"))
                                                .app_class("tabular-nums")
                                                .text_xs()
                                                .font_family(pal::FONT_MONO)
                                                .text_color(count_color)
                                                .into_element()
                                        })),
                                );

                                if !is_collapsed {
                                    for case in group.visible_cases {
                                        list = list.child(render_master_row(
                                            &c_row,
                                            state,
                                            &case,
                                            selected_id,
                                        ));
                                    }
                                }
                            }
                            list.into_element()
                        })),
                ),
        )
        .into_element()
}

fn optional_tag() -> AnyElement {
    view()
        .flex()
        .items_center()
        .justify_center()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.0))
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .flex_shrink_0()
        .child(
            text("选测")
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

fn render_master_row(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    selected_id: Memo<Option<String>>,
) -> AnyElement {
    let c_rh = ctx.clone();
    let c_rf = ctx.clone();
    let cid_press = case.id.clone();
    let cid_sel = case.id.clone();
    let cid_hov = case.id.clone();
    let cid_txt = case.id.clone();
    let cid_ico = case.id.clone();
    let cid_skip = case.id.clone();
    let cid_hint = case.id.clone();

    let is_selected = move || selected_id.get().as_deref() == Some(cid_sel.as_str());
    let is_sel_hov = move || selected_id.get().as_deref() == Some(cid_hov.as_str());
    let is_sel_txt = move || selected_id.get().as_deref() == Some(cid_txt.as_str());

    tab()
        .selected(is_selected)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.98]")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(move || px(c_rh.responsive().nav_row_height))
        .pl_4()
        .pr_2p5()
        .rounded(px(7.0))
        .cursor(Cursor::Pointer)
        .hover(|h| {
            h.bg(move || {
                if is_sel_hov() {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .on_press(move || state.select_case(cid_press.clone()))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .gap_1p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .min_w(px(0.0))
                        .flex_1()
                        .child(dynamic(move || {
                            let status = state
                                .records
                                .get()
                                .get(&cid_ico)
                                .map(|r| r.status)
                                .unwrap_or(CaseStatus::Pending);
                            status_dot_icon(status)
                        }))
                        .child(
                            text(case.title.clone())
                                .app_class("transition-colors duration-200 ease-out")
                                .text_size(move || px(c_rf.responsive().nav_font_size))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    let skipped = state
                                        .records
                                        .get()
                                        .get(&cid_skip)
                                        .is_some_and(|r| r.status == CaseStatus::Skip);
                                    if skipped {
                                        pal::TEXT_MUTED
                                    } else if is_sel_txt() {
                                        pal::brand_ink()
                                    } else {
                                        pal::TEXT_PRIMARY
                                    }
                                }),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0()
                        .when(case.optional, |v| v.child(optional_tag()))
                        .child(dynamic(move || {
                            let recs = state.records.get();
                            let Some(rec) = recs.get(&cid_hint) else {
                                return view().into_element();
                            };
                            let status_hint: Option<(String, pal::AdaptiveColorAlias, bool)> =
                                match rec.status {
                                    CaseStatus::Running => {
                                        Some(("测试中".into(), pal::ACCENT_BLUE, false))
                                    }
                                    CaseStatus::WaitingJudge => {
                                        Some(("待判定".into(), pal::WARNING, false))
                                    }
                                    CaseStatus::Fail => Some(("失败".into(), pal::DANGER, false)),
                                    CaseStatus::Skip => {
                                        Some(("跳过".into(), pal::TEXT_FAINT, false))
                                    }
                                    CaseStatus::Pass if rec.seconds > 0.0 => Some((
                                        format!("{:.1}s", rec.seconds),
                                        pal::TEXT_FAINT,
                                        true,
                                    )),
                                    _ => None,
                                };
                            let Some((lbl, color, mono)) = status_hint else {
                                return view().into_element();
                            };
                            text(lbl)
                                .app_class("tabular-nums")
                                .text_xs()
                                .when(mono, |t| t.font_family(pal::FONT_MONO))
                                .font_weight(if rec.status == CaseStatus::Fail {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(color)
                                .flex_shrink_0()
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn status_dot_icon(status: CaseStatus) -> AnyElement {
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
                    .animate_spin(),
            )
            .into_element(),
        CaseStatus::WaitingJudge => slot
            .child(icon_svg("clock", 15.0).text_color(pal::WARNING))
            .into_element(),
        CaseStatus::Pass => slot
            .child(icon_svg("circle-check", 15.0).text_color(pal::brand_ink()))
            .into_element(),
        CaseStatus::Fail => slot
            .child(icon_svg("circle-x", 15.0).text_color(pal::DANGER))
            .into_element(),
        CaseStatus::Skip => slot
            .child(icon_svg("minus", 14.0).text_color(pal::TEXT_FAINT))
            .into_element(),
    }
}

fn resolve_selected_id(visible: &[TestCaseSpec], requested: Option<String>) -> Option<String> {
    if let Some(id) = requested
        && visible.iter().any(|c| c.id == id)
    {
        return Some(id);
    }
    visible.first().map(|c| c.id.clone())
}

fn render_detail_pane(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let c_body = ctx.clone();
    let c_foot = ctx.clone();
    let c_pad_body = ctx.clone();
    let c_pad_foot = ctx.clone();
    let link_fast = ctx.link_fast;
    let live_transport = computed(move || {
        link_fast.with(|fast| {
            let connected = fast["connected"] == true;
            let tr = if connected {
                fast["transport"].as_str().unwrap_or("").to_owned()
            } else {
                String::new()
            };
            (connected, tr)
        })
    });
    let link_full = ctx.link_full;
    let sdo_live_options = computed(move || {
        link_full.with(|full| {
            let mut out = Vec::new();
            if let Some(entries) = full["sdoEntries"].as_array() {
                for e in entries {
                    if e["writable"] != true || e["type"] != "f32" {
                        continue;
                    }
                    let Some(id) = e["id"].as_str() else {
                        continue;
                    };
                    let group = e["group"].as_str().unwrap_or("").trim();
                    let raw_lbl = e["label"]
                        .as_str()
                        .or_else(|| e["name"].as_str())
                        .unwrap_or(id)
                        .trim();
                    let label = if group.is_empty() || raw_lbl.starts_with(group) {
                        raw_lbl.to_owned()
                    } else {
                        format!("{group} · {raw_lbl}")
                    };
                    let note = e["index"].as_str().map(str::to_owned).unwrap_or_else(|| {
                        id.strip_prefix("param.")
                            .map_or_else(|| id.to_owned(), |h| format!("0x{h}"))
                    });
                    out.push((id.to_owned(), label, note));
                }
            }
            out
        })
    });
    let viewport_w = signal(0.0_f32);
    let is_stacked = computed(move || {
        let w = viewport_w.get();
        w > 0.0 && w < 720.0
    });
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .size_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .bg(pal::app_bg())
                .overflow_hidden()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let w = b.size.width.0.floor().max(0.0);
                        if (w - viewport_w.get_untracked()).abs() >= 4.0 {
                            viewport_w.set(w);
                        }
                    },
                )
                .child(dynamic(move || {
                    let stacked = is_stacked.get();
                    let c_inner = c_body.clone();
                    let c_pad = c_pad_body.clone();
                    let content = dynamic(move || {
                        let suite = state.suite.get();
                        let code = c_inner.code_state.get();
                        let recs = state.records.get();
                        let active_group = state.active_group.get();
                        let filter = state.filter.get();
                        let running_id = state.running_id.get();
                        let visible = HardwareTestState::visible_cases(
                            &suite,
                            &code,
                            &recs,
                            &active_group,
                            &filter,
                        );
                        let selected_id = resolve_selected_id(&visible, state.expanded_id.get());

                        let Some(sel_id) = selected_id else {
                            return render_empty_detail();
                        };
                        let Some(case) = visible.iter().find(|it| it.id == sel_id) else {
                            return render_empty_detail();
                        };
                        let rec = recs.get(&case.id).cloned().unwrap_or_default();
                        let any_running = running_id.is_some();

                        render_case_detail(
                            &c_inner,
                            state,
                            case,
                            &rec,
                            &suite.defaults,
                            &code,
                            any_running,
                            viewport_w,
                            stacked,
                            live_transport,
                            sdo_live_options,
                        )
                    });

                    if stacked {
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
                                            .flex_col()
                                            .w_full()
                                            .max_w(px(1680.0))
                                            .child(content),
                                    ),
                            )
                            .into_element()
                    } else {
                        view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .flex_1()
                            .size_full()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .p(move || px(c_pad.responsive().page_padding))
                            .overflow_hidden()
                            .child(
                                view()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .size_full()
                                    .min_w(px(0.0))
                                    .min_h(px(0.0))
                                    .max_w(px(1680.0))
                                    .overflow_hidden()
                                    .child(content),
                            )
                            .into_element()
                    }
                })),
        )
        .child(dynamic(move || {
            let suite = state.suite.get();
            let code = c_foot.code_state.get();
            let recs = state.records.get();
            let active_group = state.active_group.get();
            let filter = state.filter.get();
            let running_id = state.running_id.get();
            let visible =
                HardwareTestState::visible_cases(&suite, &code, &recs, &active_group, &filter);
            let selected_id = resolve_selected_id(&visible, state.expanded_id.get());
            let Some(sel_id) = selected_id else {
                return view().into_element();
            };
            let Some(cur_idx) = visible.iter().position(|it| it.id == sel_id) else {
                return view().into_element();
            };
            let case = &visible[cur_idx];
            let rec = recs.get(&case.id).cloned().unwrap_or_default();
            let this_running = running_id.as_deref() == Some(case.id.as_str());

            render_detail_bottom_bar(
                &c_foot,
                &c_pad_foot,
                state,
                case,
                &rec,
                cur_idx,
                visible.len(),
                this_running,
            )
        }))
        .into_element()
}

fn render_empty_detail() -> AnyElement {
    view()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w_full()
        .py_12()
        .rounded(px(12.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .gap_2()
        .child(icon_svg("clipboard-check", 24.0).text_color(pal::TEXT_FAINT))
        .child(
            text("当前筛选条件下没有可显示的测试项")
                .text_sm()
                .text_color(pal::TEXT_MUTED),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn render_case_detail(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
    base_defaults: &SuiteDefaults,
    code: &Value,
    any_running: bool,
    pane_w: Signal<f32>,
    stacked: bool,
    live_transport: Memo<(bool, String)>,
    sdo_live_options: Memo<Vec<(String, String, String)>>,
) -> AnyElement {
    let c_gap1 = ctx.clone();
    let c_gap2 = ctx.clone();
    let c_gap3 = ctx.clone();
    let mut main_col = view()
        .flex()
        .flex_col()
        .when(!stacked, |v| {
            v.flex_1()
                .h_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
        })
        .when(stacked, |v| v.w_full())
        .gap(move || px(c_gap1.responsive().gap));

    main_col = main_col.child(render_execution_card(ctx, state, case, rec));

    if is_comm_case(&case.id) {
        main_col = main_col.child(render_comm_transports_strip(
            ctx,
            state,
            case,
            rec,
            any_running,
            live_transport,
        ));
    } else if case.id == "cal_encoder" {
        main_col = main_col.child(render_encoder_variants_strip(ctx, state));
    }

    main_col = main_col.child(render_note_card(state, case, rec, stacked));

    let side_card = render_criteria_card(state, case, base_defaults, code, sdo_live_options);
    let records_card = render_records_card(ctx, state, case, rec);

    let side_col = view()
        .flex()
        .flex_col()
        .gap(move || px(c_gap3.responsive().gap))
        .when(!stacked, |v| {
            v.h_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .flex_shrink_0()
                .w(move || px((pane_w.get() * 0.30).clamp(284.0, 408.0).round()))
        })
        .when(stacked, |v| v.w_full())
        .child(side_card)
        .child(records_card);

    view()
        .flex()
        .when(!stacked, |v| {
            v.flex_row()
                .flex_1()
                .size_full()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .items_stretch()
                .overflow_hidden()
        })
        .when(stacked, |v| v.flex_col().w_full())
        .gap(move || px(c_gap2.responsive().gap))
        .child(main_col)
        .child(side_col)
        .into_element()
}

fn default_manual_criteria(case: &TestCaseSpec, code: &Value) -> String {
    let motor = &code["v3"]["actuator"]["motor"];
    let reducer = &code["v3"]["actuator"]["reducer"];
    match case.id.as_str() {
        "perf_rated_load" => {
            let mut parts = Vec::new();
            if let Some(v) = motor["ratedSpeedRpm"].as_f64() {
                parts.push(format!("额定转速 {v:.0} rpm"));
            }
            if let Some(v) = motor["ratedCurrentA"].as_f64() {
                parts.push(format!("额定电流 {v:.2} A"));
            }
            if let Some(v) = reducer["ratedOutputTorqueNm"].as_f64() {
                parts.push(format!("额定力矩 {v:.1} N·m"));
            }
            if parts.is_empty() {
                case.summary.clone()
            } else {
                format!("{}, 持续运行温升稳定无预警.", parts.join(" / "))
            }
        }
        "perf_peak_load" => {
            let mut parts = Vec::new();
            if let Some(v) = motor["maxCurrentA"].as_f64() {
                parts.push(format!("峰值电流 {v:.2} A"));
            }
            if let Some(v) = reducer["maxOutputTorqueNm"].as_f64() {
                parts.push(format!("峰值力矩 {v:.1} N·m"));
            }
            if let Some(v) = motor["maxSpeedRpm"].as_f64() {
                parts.push(format!("最高转速 {v:.0} rpm"));
            }
            if parts.is_empty() {
                case.summary.clone()
            } else {
                format!("{}, 短时加载稳定不误触发过流.", parts.join(" / "))
            }
        }
        _ => case.summary.clone(),
    }
}

fn threshold_field(label: &str, editor: AnyElement) -> AnyElement {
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
        .child(editor)
        .into_element()
}

fn sdo_parameter_options(
    live_options: &[(String, String, String)],
    code: &Value,
    current_key: &str,
) -> Vec<Value> {
    let mut options: Vec<Value> = live_options
        .iter()
        .map(|(id, label, note)| json!({"value": id, "label": label, "note": note}))
        .collect();
    if options.is_empty()
        && let Some(preview) = code["sdoPreview"].as_array()
    {
        for row in preview {
            let Some(idx) = row["index"].as_str() else {
                continue;
            };
            let hex = idx.trim_start_matches("0x").trim_start_matches("0X");
            if hex.is_empty() {
                continue;
            }
            let id = format!("param.{hex}");
            let group = row["group"].as_str().unwrap_or("").trim();
            let raw_lbl = row["label"]
                .as_str()
                .or_else(|| row["name"].as_str())
                .unwrap_or(idx)
                .trim();
            let label = if group.is_empty() || raw_lbl.starts_with(group) {
                raw_lbl.to_owned()
            } else {
                format!("{group} · {raw_lbl}")
            };
            options.push(json!({"value": id, "label": label, "note": idx}));
        }
    }
    if !options
        .iter()
        .any(|o| o["value"].as_str() == Some(current_key))
    {
        let note = current_key
            .strip_prefix("param.")
            .map(|h| format!("0x{h}"))
            .unwrap_or_else(|| current_key.to_owned());
        let label = if current_key == "param.3110" {
            "电流环 · 带宽".to_owned()
        } else {
            note.clone()
        };
        options.insert(
            0,
            json!({"value": current_key, "label": label, "note": note}),
        );
    }
    options
}

#[allow(clippy::too_many_arguments)]
fn threshold_slider(
    state: HardwareTestState,
    get_val: impl Fn(&SuiteDefaults) -> f64 + Clone + 'static,
    set_val: impl Fn(&mut SuiteDefaults, f64) + Clone + 'static,
    unit: &'static str,
    min: f64,
    max: f64,
    default_max: Option<f64>,
    integer: bool,
) -> AnyElement {
    let init_v = get_val(&state.thresholds.get_untracked()).clamp(min, max);
    let val_sig = signal(init_v);
    let interacting_sig = signal(false);
    let ext_memo = computed(move || get_val(&state.thresholds.get()).clamp(min, max));
    effect(move || {
        let ext = ext_memo.get();
        if interacting_sig.get_untracked() {
            return;
        }
        if (val_sig.get_untracked() - ext).abs() > 1e-9 {
            val_sig.set(ext);
        }
    });
    let span = default_max
        .map(|dm| (dm - min).max(1e-6))
        .unwrap_or_else(|| (max - min).max(1e-6));
    let unit_owned = unit.to_owned();
    value_slider_box_opts(
        val_sig,
        interacting_sig,
        computed(move || span),
        Some(min),
        Some(max),
        default_max,
        30.0,
        false,
        computed(move || unit_owned.clone()),
        move |raw| {
            let v = if integer {
                raw.round().clamp(min, max)
            } else {
                raw.clamp(min, max)
            };
            if integer && (val_sig.get_untracked() - v).abs() > 1e-9 {
                val_sig.set(v);
            }
            let setter = set_val.clone();
            state.update_threshold(|d| setter(d, v));
        },
    )
}

fn thresholds_modified_for_case(
    case_id: &str,
    default_duration_s: Option<f64>,
    t: &SuiteDefaults,
    base: &SuiteDefaults,
) -> bool {
    let base_diff = match case_id {
        "board_power_thermal" => {
            (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6
                || (t.min_bus_v - base.min_bus_v).abs() > 1e-6
                || (t.max_bus_v - base.max_bus_v).abs() > 1e-6
                || (t.min_temp_c - base.min_temp_c).abs() > 1e-6
                || (t.max_temp_c - base.max_temp_c).abs() > 1e-6
        }
        "sensor_static" => (t.max_encoder_jitter_rad - base.max_encoder_jitter_rad).abs() > 1e-6,
        "torque_sensor_static" => {
            (t.max_torque_jitter_nm - base.max_torque_jitter_nm).abs() > 1e-6
                || (t.max_torque_static_abs_nm - base.max_torque_static_abs_nm).abs() > 1e-6
        }
        "comm_pdo_test" => (t.min_sample_hz - base.min_sample_hz).abs() > 1e-6,
        "comm_sdo_test" | "sdo_flash_reboot" | "power_cycle_manual" => {
            t.sdo_test_key != base.sdo_test_key
        }
        "ctrl_mode_csv" => {
            (t.low_speed_rad_s - base.low_speed_rad_s).abs() > 1e-6
                || (t.max_zero_speed_rms - base.max_zero_speed_rms).abs() > 1e-6
                || (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6
                || (t.max_low_speed_current_a - base.max_low_speed_current_a).abs() > 1e-6
        }
        "ctrl_mode_pv" => {
            (t.low_speed_rad_s - base.low_speed_rad_s).abs() > 1e-6
                || (t.max_low_speed_current_a - base.max_low_speed_current_a).abs() > 1e-6
        }
        "ctrl_mode_pp" | "ctrl_mode_pt" | "ctrl_mode_csp" | "ctrl_mode_cst" | "ctrl_mode_pd" => {
            (t.max_low_speed_current_a - base.max_low_speed_current_a).abs() > 1e-6
        }
        "safety_state_guard" => (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6,
        "scope_live_stream" => t.min_scope_frames != base.min_scope_frames,
        _ => false,
    };
    let dur_diff = default_duration_s
        .is_some_and(|def_dur| (t.duration_for(case_id, def_dur) - def_dur).abs() > 1e-6);
    base_diff || dur_diff
}

fn render_criteria_card(
    state: HardwareTestState,
    case: &TestCaseSpec,
    base: &SuiteDefaults,
    code: &Value,
    sdo_live_options: Memo<Vec<(String, String, String)>>,
) -> AnyElement {
    let mut fields: Vec<AnyElement> = Vec::new();

    match case.id.as_str() {
        "board_power_thermal" => {
            fields.push(threshold_field(
                "静止电流 RMS 上限",
                threshold_slider(
                    state,
                    |d| d.max_zero_current_rms,
                    |d, v| d.max_zero_current_rms = v,
                    "A",
                    0.05,
                    50.0,
                    Some(10.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "母线下限",
                threshold_slider(
                    state,
                    |d| d.min_bus_v,
                    |d, v| d.min_bus_v = v,
                    "V",
                    0.0,
                    200.0,
                    Some(80.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "母线上限",
                threshold_slider(
                    state,
                    |d| d.max_bus_v,
                    |d, v| d.max_bus_v = v,
                    "V",
                    0.0,
                    200.0,
                    Some(100.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "温度下限",
                threshold_slider(
                    state,
                    |d| d.min_temp_c,
                    |d, v| d.min_temp_c = v,
                    "°C",
                    -40.0,
                    150.0,
                    None,
                    false,
                ),
            ));
            fields.push(threshold_field(
                "温度上限",
                threshold_slider(
                    state,
                    |d| d.max_temp_c,
                    |d, v| d.max_temp_c = v,
                    "°C",
                    -40.0,
                    150.0,
                    None,
                    false,
                ),
            ));
        }
        "sensor_static" => {
            fields.push(threshold_field(
                "编码器抖动上限",
                threshold_slider(
                    state,
                    |d| d.max_encoder_jitter_rad,
                    |d, v| d.max_encoder_jitter_rad = v,
                    "rad",
                    0.0001,
                    1.0,
                    Some(0.1),
                    false,
                ),
            ));
        }
        "torque_sensor_static" => {
            fields.push(threshold_field(
                "力矩抖动上限",
                threshold_slider(
                    state,
                    |d| d.max_torque_jitter_nm,
                    |d, v| d.max_torque_jitter_nm = v,
                    "N·m",
                    0.001,
                    50.0,
                    Some(5.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "静止绝对值上限",
                threshold_slider(
                    state,
                    |d| d.max_torque_static_abs_nm,
                    |d, v| d.max_torque_static_abs_nm = v,
                    "N·m",
                    0.1,
                    200.0,
                    Some(50.0),
                    false,
                ),
            ));
        }
        "comm_pdo_test" => {
            fields.push(threshold_field(
                "最低采样率",
                threshold_slider(
                    state,
                    |d| d.min_sample_hz,
                    |d, v| d.min_sample_hz = v,
                    "Hz",
                    1.0,
                    4000.0,
                    Some(200.0),
                    false,
                ),
            ));
        }
        "comm_sdo_test" | "sdo_flash_reboot" | "power_cycle_manual" => {
            let code_sdo = code.clone();
            fields.push(threshold_field(
                "读写测试参数",
                dynamic(move || {
                    let cur_key = state.thresholds.get().sdo_test_key.clone();
                    let live_opts = sdo_live_options.get();
                    let opts = sdo_parameter_options(&live_opts, &code_sdo, &cur_key);
                    dropdown_select(
                        &json!(cur_key),
                        &opts,
                        "选择测试参数",
                        0.0,
                        move |v| {
                            if let Some(key) = v.as_str()
                                && !key.trim().is_empty()
                            {
                                state.update_threshold(|d| d.sdo_test_key = key.trim().to_owned());
                            }
                        },
                    )
                })
                .into_element(),
            ));
        }
        "ctrl_mode_csv" => {
            fields.push(threshold_field(
                "测试速度",
                threshold_slider(
                    state,
                    |d| d.low_speed_rad_s,
                    |d, v| d.low_speed_rad_s = v,
                    "rad/s",
                    0.1,
                    20.0,
                    Some(5.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "零速速度 RMS",
                threshold_slider(
                    state,
                    |d| d.max_zero_speed_rms,
                    |d, v| d.max_zero_speed_rms = v,
                    "rad/s",
                    0.001,
                    5.0,
                    Some(1.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "零速电流 RMS",
                threshold_slider(
                    state,
                    |d| d.max_zero_current_rms,
                    |d, v| d.max_zero_current_rms = v,
                    "A",
                    0.05,
                    50.0,
                    Some(10.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "峰值电流限幅",
                threshold_slider(
                    state,
                    |d| d.max_low_speed_current_a,
                    |d, v| d.max_low_speed_current_a = v,
                    "A",
                    0.2,
                    100.0,
                    Some(30.0),
                    false,
                ),
            ));
        }
        "ctrl_mode_pv" => {
            fields.push(threshold_field(
                "基准速度",
                threshold_slider(
                    state,
                    |d| d.low_speed_rad_s,
                    |d, v| d.low_speed_rad_s = v,
                    "rad/s",
                    0.1,
                    20.0,
                    Some(5.0),
                    false,
                ),
            ));
            fields.push(threshold_field(
                "峰值电流限幅",
                threshold_slider(
                    state,
                    |d| d.max_low_speed_current_a,
                    |d, v| d.max_low_speed_current_a = v,
                    "A",
                    0.2,
                    100.0,
                    Some(30.0),
                    false,
                ),
            ));
        }
        "ctrl_mode_pp" | "ctrl_mode_pt" | "ctrl_mode_csp" | "ctrl_mode_cst" | "ctrl_mode_pd" => {
            fields.push(threshold_field(
                "峰值电流限幅",
                threshold_slider(
                    state,
                    |d| d.max_low_speed_current_a,
                    |d, v| d.max_low_speed_current_a = v,
                    "A",
                    0.2,
                    100.0,
                    Some(30.0),
                    false,
                ),
            ));
        }
        "safety_state_guard" => {
            fields.push(threshold_field(
                "失能电流 RMS 上限",
                threshold_slider(
                    state,
                    |d| d.max_zero_current_rms,
                    |d, v| d.max_zero_current_rms = v,
                    "A",
                    0.05,
                    50.0,
                    Some(10.0),
                    false,
                ),
            ));
        }
        "scope_live_stream" => {
            fields.push(threshold_field(
                "最低新增采样帧",
                threshold_slider(
                    state,
                    |d| d.min_scope_frames as f64,
                    |d, v| d.min_scope_frames = v.round().max(1.0) as u64,
                    "帧",
                    1.0,
                    500.0,
                    Some(100.0),
                    true,
                ),
            ));
        }
        _ => {}
    }

    if let Some(default_dur) = case.duration_s {
        let cid_get = case.id.clone();
        let cid_set = case.id.clone();
        fields.push(threshold_field(
            "持续时间",
            threshold_slider(
                state,
                move |d| d.duration_for(&cid_get, default_dur),
                move |d, v| {
                    d.case_durations_s
                        .insert(cid_set.clone(), v.clamp(0.1, 3600.0));
                },
                "s",
                0.1,
                3600.0,
                Some(5.0),
                false,
            ),
        ));
    }

    let fixed_note = default_manual_criteria(case, code);
    let cid_mod = case.id.clone();
    let dur_mod = case.duration_s;
    let base_mod = base.clone();

    let mut body = view().flex().flex_col().w_full().p_4().gap_3();
    for f in fields {
        body = body.child(f);
    }
    body = body.child(
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1p5()
            .child(
                text("注释")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                view()
                    .w_full()
                    .px_3()
                    .py_2p5()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(fixed_note)
                            .w_full()
                            .text_xs()
                            .line_height(px(19.0))
                            .text_color(pal::TEXT_SECONDARY),
                    ),
            ),
    );

    view()
        .flex()
        .flex_col()
        .flex_shrink_0()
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
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .w_full()
                .min_h(px(44.0))
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text("通过标准")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(dynamic(move || {
                    let cur = state.thresholds.get();
                    if !thresholds_modified_for_case(&cid_mod, dur_mod, &cur, &base_mod) {
                        return view().into_element();
                    }
                    action_btn(
                        "恢复默认",
                        Some("refresh"),
                        BtnTone::Ghost,
                        false,
                        move || state.reset_thresholds(),
                    )
                })),
        )
        .child(scroll().w_full().max_h(px(360.0)).child(body))
        .into_element()
}

fn render_execution_card(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
) -> AnyElement {
    let mut card = view()
        .flex()
        .flex_col()
        .flex_shrink_0()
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
                .px_4()
                .py_3()
                .gap_3()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .min_w(px(0.0))
                        .flex_1()
                        .child(
                            text(case.title.clone())
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .when(case.optional, |v| v.child(optional_tag())),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .when(rec.seconds > 0.0, |v| {
                            v.child(
                                text(format!("{:.2}s", rec.seconds))
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED),
                            )
                        })
                        .when(rec.overridden, |v| {
                            v.child(status_badge("人工覆写", "warning"))
                        })
                        .child(case_status_badge(rec.status)),
                ),
        );

    if let Some(strip) = case
        .assist
        .as_deref()
        .and_then(|assist| render_assist_strip(ctx, state, assist))
    {
        card = card.child(strip);
    }

    card.into_element()
}

fn case_status_badge(status: CaseStatus) -> AnyElement {
    if status == CaseStatus::Pass {
        return view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .py_0p5()
            .rounded_full()
            .bg(pal::brand_soft())
            .border_1()
            .border_color(pal::brand_border())
            .child(view().size(px(5.5)).rounded_full().bg(pal::brand_ink()))
            .child(
                text(status.label())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::brand_ink()),
            )
            .into_element();
    }
    status_badge(status.label(), status.tone())
}

struct VerdictPalette {
    icon_fg: pal::AdaptiveColorAlias,
    selected_fg: pal::AdaptiveColorAlias,
    selected_bg: pal::AdaptiveColorAlias,
    selected_border: pal::AdaptiveColorAlias,
    hover_bg: pal::AdaptiveColorAlias,
}

fn verdict_segment_btn(
    label: &'static str,
    icon: &'static str,
    selected: bool,
    disabled: bool,
    palette: VerdictPalette,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let bg = if selected {
        palette.selected_bg
    } else {
        pal::HOVER_CLEAR
    };
    let bd = if selected {
        palette.selected_border
    } else {
        pal::HOVER_CLEAR
    };
    let fg = if selected {
        palette.selected_fg
    } else {
        pal::TEXT_SECONDARY
    };
    let ic = if selected {
        palette.selected_fg
    } else {
        palette.icon_fg
    };
    let hover_bg = palette.hover_bg;

    button()
        .disabled(disabled)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .h_full()
        .px_2p5()
        .gap_1p5()
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(bd)
        .when(selected, |b| b.app_class("shadow-2xs"))
        .app_class("transition duration-150 ease-out active:scale-[0.97]")
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer).hover(move |h| {
                if selected {
                    h.opacity(0.94)
                } else {
                    h.bg(hover_bg)
                }
            })
        })
        .when(disabled, |b| b.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(icon_svg(icon, 13.0).text_color(ic))
        .child(
            text(label)
                .text_xs()
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(fg),
        )
        .into_element()
}

fn step_nav_btn(
    label: &'static str,
    icon: &'static str,
    icon_after: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let icon_el = icon_svg(icon, 13.5).text_color(pal::TEXT_SECONDARY);
    let label_el = text(label)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(pal::TEXT_PRIMARY);
    let content = if icon_after {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(label_el)
            .child(icon_el)
    } else {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(icon_el)
            .child(label_el)
    };
    button()
        .disabled(disabled)
        .app_class("transition duration-150 ease-out active:scale-[0.97] shadow-2xs")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(30.0))
        .px_2p5()
        .rounded(px(7.0))
        .bg(pal::RAISED_BG)
        .border_1()
        .border_color(pal::control_border())
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer)
                .hover(|h| h.bg(pal::HOVER_SURFACE))
        })
        .when(disabled, |b| b.opacity(0.42))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(content)
        .into_element()
}

fn effective_selected_transport(
    ctx: &StudioCtx,
    state: HardwareTestState,
    rec: &CaseRecord,
) -> String {
    let explicit = state.comm_transport.get();
    if COMM_TRANSPORTS.iter().any(|&(k, _)| k == explicit) {
        return explicit;
    }
    let live = ctx.link_fast.get_untracked()["transport"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    if COMM_TRANSPORTS.iter().any(|&(k, _)| k == live) {
        return live;
    }
    for &(k, _) in COMM_TRANSPORTS {
        if rec.transport_results.contains_key(k) {
            return k.to_owned();
        }
    }
    "jlink".into()
}

fn transport_card_summary(case_id: &str, tr: Option<&super::runner::TransportResult>) -> String {
    let Some(res) = tr else {
        return "待测".into();
    };
    match res.status {
        CaseStatus::Running => "正在检测...".into(),
        CaseStatus::Pass => {
            if case_id == "comm_pdo_test" {
                let hz = res.metrics["sampleHz"]
                    .as_f64()
                    .map(|v| format!("{v:.0} Hz"))
                    .unwrap_or_default();
                let ch = res.metrics["txpdoChannels"]
                    .as_u64()
                    .map(|n| format!("{n} 通道"))
                    .unwrap_or_default();
                match (hz.is_empty(), ch.is_empty()) {
                    (false, false) => format!("{hz} · {ch}"),
                    (false, true) => hz,
                    _ => "通过".into(),
                }
            } else {
                let n = res.metrics["entryCount"]
                    .as_u64()
                    .map(|v| format!("{v} 项"))
                    .unwrap_or_default();
                let k = res.metrics["key"]
                    .as_str()
                    .map(|s| {
                        s.strip_prefix("param.")
                            .map_or_else(|| s.to_owned(), |h| format!("0x{h}"))
                    })
                    .unwrap_or_default();
                match (n.is_empty(), k.is_empty()) {
                    (false, false) => format!("{n} · {k}"),
                    (false, true) => n,
                    _ => "回读一致".into(),
                }
            }
        }
        CaseStatus::Fail => "点击查看失败原因".into(),
        other => other.label().into(),
    }
}

fn render_comm_transports_strip(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
    any_running: bool,
    live_transport: Memo<(bool, String)>,
) -> AnyElement {
    let selected = effective_selected_transport(ctx, state, rec);
    let (live_connected, live_tr) = live_transport.get();
    let running_tr = state.running_transport.get();

    let mut row = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .w_full()
        .gap_2();

    for &(tid, label) in COMM_TRANSPORTS {
        let tr_res = rec.transport_results.get(tid);
        let status = tr_res.map(|r| r.status).unwrap_or(CaseStatus::Pending);
        let is_selected = selected == tid;
        let is_live = live_connected && live_tr == tid;
        let this_tr_running = any_running && running_tr.as_deref() == Some(tid);
        let summary = transport_card_summary(&case.id, tr_res);

        let tid_sel_hdr = tid.to_owned();
        let tid_sel_sum = tid.to_owned();
        let tid_run = tid.to_owned();
        let cid_run = case.id.clone();
        let c_run = ctx.clone();

        let btn_label = if this_tr_running {
            "停止"
        } else if matches!(status, CaseStatus::Pass | CaseStatus::Fail) {
            "重测"
        } else {
            "测试"
        };
        let btn_tone = if this_tr_running {
            BtnTone::Danger
        } else if is_selected {
            BtnTone::Primary
        } else {
            BtnTone::Outline
        };

        let card = view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(164.0))
            .p_3()
            .gap_2()
            .rounded(px(10.0))
            .bg(if is_selected {
                pal::card_bg()
            } else {
                pal::card_subtle()
            })
            .border_1()
            .border_color(if is_selected {
                pal::brand_border()
            } else {
                pal::BORDER
            })
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap_1p5()
                    .cursor(Cursor::Pointer)
                    .on_press(move || {
                        state.comm_transport.set(tid_sel_hdr.clone());
                    })
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .min_w(px(0.0))
                            .child(
                                text(label)
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .when(is_live, |v| {
                                v.child(view().size(px(6.0)).rounded_full().bg(pal::brand_ink()))
                            }),
                    )
                    .child(case_status_badge(status)),
            )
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
                            .items_center()
                            .flex_1()
                            .min_w(px(0.0))
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                state.comm_transport.set(tid_sel_sum.clone());
                            })
                            .child(
                                text(summary)
                                    .w_full()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(if status == CaseStatus::Fail {
                                        pal::DANGER
                                    } else {
                                        pal::TEXT_MUTED
                                    }),
                            ),
                    )
                    .child(action_btn(
                        btn_label,
                        None,
                        btn_tone,
                        any_running && !this_tr_running,
                        move || {
                            if this_tr_running {
                                state.stop_active(&c_run);
                            } else {
                                state.start_comm_transport(&c_run, &cid_run, &tid_run);
                            }
                        },
                    )),
            );
        row = row.child(card);
    }

    row.into_element()
}

fn calibrated_badge() -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(pal::brand_soft())
        .border_1()
        .border_color(pal::brand_border())
        .child(view().size(px(5.5)).rounded_full().bg(pal::brand_ink()))
        .child(
            text("已标定")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::brand_ink()),
        )
        .into_element()
}

fn render_encoder_variants_strip(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let link_fast = ctx.link_fast;
    let wf_memo = computed(move || {
        link_fast.with(|fast| {
            let wf = fast["workflows"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["id"] == "encoder_joint"));
            let Some(w) = wf else {
                return (String::from("idle"), String::new(), 0u32, [false; 3]);
            };
            let phase = w["phase"].as_str().unwrap_or("idle").to_owned();
            let active_var = w["activeVariant"].as_str().unwrap_or("").to_owned();
            let pct = w["progressPct"]
                .as_f64()
                .or_else(|| w["progress"].as_f64())
                .unwrap_or(0.0)
                .clamp(0.0, 100.0)
                .round() as u32;
            let wf_cal = w["calibrated"] == true;
            let variant_cal = |id: &str| {
                w["variants"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|v| v["id"] == id))
                    .and_then(|v| v["calibrated"].as_bool())
                    .unwrap_or(false)
            };
            let cal_flags = [
                wf_cal || variant_cal("all"),
                variant_cal("motor"),
                variant_cal("output"),
            ];
            (phase, active_var, pct, cal_flags)
        })
    });
    let c_strip = ctx.clone();

    dynamic(move || {
        let (phase, active_var, pct, cal_flags) = wf_memo.get();
        let selected = state.encoder_variant.get();
        let effective_selected = if ENCODER_VARIANTS.iter().any(|&(k, _)| k == selected) {
            selected
        } else {
            "all".into()
        };
        let wf_running = matches!(phase.as_str(), "running" | "pending_confirm");

        let mut row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_shrink_0()
            .w_full()
            .gap_2();

        for (idx, &(vid, label)) in ENCODER_VARIANTS.iter().enumerate() {
            let is_selected = effective_selected == vid;
            let this_running =
                wf_running && (active_var == vid || (active_var.is_empty() && vid == "all"));
            let is_cal = cal_flags[idx];
            let summary = if this_running {
                if phase == "pending_confirm" {
                    "等待确认...".into()
                } else if pct > 0 {
                    format!("标定中 {pct}%...")
                } else {
                    "正在标定...".into()
                }
            } else if is_cal {
                "已标定".into()
            } else {
                "待测".into()
            };
            let badge = if this_running {
                case_status_badge(CaseStatus::Running)
            } else if is_cal {
                calibrated_badge()
            } else {
                case_status_badge(CaseStatus::Pending)
            };
            let btn_label = if this_running {
                "停止"
            } else if is_cal {
                "重测"
            } else {
                "测试"
            };
            let btn_tone = if this_running {
                BtnTone::Danger
            } else if is_selected {
                BtnTone::Primary
            } else {
                BtnTone::Outline
            };
            let vid_hdr = vid.to_owned();
            let vid_sum = vid.to_owned();
            let vid_run = vid.to_owned();
            let c_act = c_strip.clone();

            let card = view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(164.0))
                .p_3()
                .gap_2()
                .rounded(px(10.0))
                .bg(if is_selected {
                    pal::card_bg()
                } else {
                    pal::card_subtle()
                })
                .border_1()
                .border_color(if is_selected {
                    pal::brand_border()
                } else {
                    pal::BORDER
                })
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .gap_1p5()
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            state.encoder_variant.set(vid_hdr.clone());
                        })
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .min_w(px(0.0))
                                .child(
                                    text(label)
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .when(is_cal, |v| {
                                    v.child(
                                        view().size(px(6.0)).rounded_full().bg(pal::brand_ink()),
                                    )
                                }),
                        )
                        .child(badge),
                )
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
                                .items_center()
                                .flex_1()
                                .min_w(px(0.0))
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    state.encoder_variant.set(vid_sum.clone());
                                })
                                .child(
                                    text(summary)
                                        .w_full()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .app_class("tabular-nums")
                                        .text_xs()
                                        .font_family(pal::FONT_MONO)
                                        .text_color(pal::TEXT_MUTED),
                                ),
                        )
                        .child(action_btn(
                            btn_label,
                            None,
                            btn_tone,
                            wf_running && !this_running,
                            move || {
                                if this_running {
                                    state.assist_action(&c_act, "cal_enc_discard");
                                } else {
                                    state.start_encoder_variant(&c_act, &vid_run);
                                }
                            },
                        )),
                );
            row = row.child(card);
        }

        row.into_element()
    })
    .into_element()
}

fn record_entry_style(
    status: CaseStatus,
) -> (
    pal::AdaptiveColorAlias,
    pal::AdaptiveColorAlias,
    pal::AdaptiveColorAlias,
    &'static str,
    &'static str,
) {
    match status {
        CaseStatus::Pass => (
            pal::brand_ink(),
            pal::brand_soft(),
            pal::brand_border(),
            "circle-check",
            "通过",
        ),
        CaseStatus::Fail => (
            pal::DANGER,
            pal::DANGER_SOFT,
            pal::DANGER_BORDER,
            "circle-x",
            "失败",
        ),
        CaseStatus::Running => (
            pal::ACCENT_BLUE,
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            "loader-circle",
            "测试中",
        ),
        CaseStatus::WaitingJudge => (
            pal::WARNING,
            pal::WARNING_SOFT,
            pal::WARNING_BORDER,
            "info",
            "提示",
        ),
        CaseStatus::Skip => (
            pal::TEXT_MUTED,
            pal::card_subtle(),
            pal::BORDER,
            "info",
            "跳过",
        ),
        CaseStatus::Pending => (
            pal::TEXT_SECONDARY,
            pal::card_subtle(),
            pal::BORDER,
            "info",
            "待测",
        ),
    }
}

fn record_metric_tile(
    label: impl Into<String>,
    value: impl Into<String>,
    unit: impl Into<String>,
) -> AnyElement {
    let u = unit.into();
    view()
        .flex()
        .flex_col()
        .justify_between()
        .flex_1()
        .min_w(px(116.0))
        .px_2p5()
        .py_2()
        .rounded(px(8.0))
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .gap_0p5()
        .child(
            text(label.into())
                .min_w(px(0.0))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .min_w(px(0.0))
                .w_full()
                .gap_1()
                .child(
                    text(value.into())
                        .min_w(px(0.0))
                        .app_class("tabular-nums")
                        .text_sm()
                        .line_height(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!u.is_empty(), |s| {
                    s.child(
                        text(u)
                            .text_xs()
                            .line_height(px(18.0))
                            .text_color(pal::TEXT_FAINT),
                    )
                }),
        )
        .into_element()
}

fn render_records_card(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
) -> AnyElement {
    let active_metrics = if is_comm_case(&case.id) && !rec.transport_results.is_empty() {
        let sel_tr = effective_selected_transport(ctx, state, rec);
        rec.transport_results
            .get(&sel_tr)
            .map_or(&rec.metrics, |tr_res| &tr_res.metrics)
    } else {
        &rec.metrics
    };

    let tiles = extract_metric_tiles(&case.id, active_metrics);
    let has_history = !rec.history.is_empty();
    let has_any = !tiles.is_empty() || has_history;
    let cid_clear = case.id.clone();

    let mut body = view().flex().flex_col().w_full().p_3p5().gap_3();

    if !has_any {
        body = body.child(
            view()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .py_6()
                .px_2()
                .child(
                    text("暂无测试记录, 执行检测后将在此显示通过, 提示与失败记录.")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                ),
        );
    } else {
        if !tiles.is_empty() {
            let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for (label, value, unit) in tiles {
                grid = grid.child(record_metric_tile(label, value, unit));
            }
            body = body.child(grid);
        }

        if has_history {
            let mut list = view().flex().flex_col().w_full().gap_2();
            for entry in &rec.history {
                let (fg, bg, bd, icon, label) = record_entry_style(entry.status);
                let dur = if entry.seconds > 0.0 {
                    format!("{:.2}s", entry.seconds)
                } else {
                    String::new()
                };
                list = list.child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .px_3()
                        .py_2()
                        .gap_1()
                        .rounded(px(8.0))
                        .bg(bg)
                        .border_1()
                        .border_color(bd)
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w(px(0.0))
                                        .child(icon_svg(icon, 13.0).text_color(fg).flex_shrink_0())
                                        .child(
                                            text(label)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(fg),
                                        )
                                        .when_some(entry.transport.as_ref(), |v, tr| {
                                            v.child(
                                                text(tr.clone())
                                                    .px_1p5()
                                                    .py_0p5()
                                                    .rounded(px(4.0))
                                                    .bg(pal::card_bg())
                                                    .text_size(px(10.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(pal::TEXT_SECONDARY),
                                            )
                                        }),
                                )
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .flex_shrink_0()
                                        .when(!dur.is_empty(), |v| {
                                            v.child(
                                                text(dur)
                                                    .app_class("tabular-nums")
                                                    .text_size(px(10.5))
                                                    .font_family(pal::FONT_MONO)
                                                    .text_color(pal::TEXT_MUTED),
                                            )
                                        })
                                        .child(
                                            text(entry.timestamp.clone())
                                                .app_class("tabular-nums")
                                                .text_size(px(10.5))
                                                .font_family(pal::FONT_MONO)
                                                .text_color(pal::TEXT_FAINT),
                                        ),
                                ),
                        )
                        .child(
                            text(entry.detail.clone())
                                .w_full()
                                .min_w(px(0.0))
                                .text_xs()
                                .line_height(px(18.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(if entry.status == CaseStatus::Fail {
                                    fg
                                } else {
                                    pal::TEXT_PRIMARY
                                }),
                        ),
                );
            }
            body = body.child(list);
        }
    }

    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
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
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .w_full()
                .min_h(px(44.0))
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            text("测试记录")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .when(has_history, |v| {
                            v.child(
                                text(format!("{} 条", rec.history.len()))
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                        }),
                )
                .when(has_history, |v| {
                    v.child(compact_icon_btn("trash", "清空", false, move || {
                        state.clear_history(&cid_clear);
                    }))
                }),
        )
        .child(scroll().flex_1().w_full().min_h(px(0.0)).child(body))
        .into_element()
}

fn extract_metric_tiles(case_id: &str, m: &Value) -> Vec<(&'static str, String, &'static str)> {
    if !m.is_object() {
        return Vec::new();
    }
    let mut out = Vec::new();
    match case_id {
        "board_power_thermal" => {
            if let Some(iq) = m["idleCurrentRms"].as_f64() {
                out.push(("静止电流 RMS", format!("{iq:.3}"), "A"));
            }
            if let Some(v) = m["busVoltageV"].as_f64() {
                out.push(("母线电压", format!("{v:.2}"), "V"));
            }
            if let Some(t) = m["motorTempC"].as_f64() {
                out.push(("电机温度", format!("{t:.1}"), "°C"));
            }
            if let Some(t) = m["inverterTempC"].as_f64() {
                out.push(("驱动板温度", format!("{t:.1}"), "°C"));
            }
        }
        "sensor_static" => {
            if let Some(j) = m["outputPosJitterRad"].as_f64() {
                out.push(("输出轴抖动", format!("{j:.5}"), "rad"));
            }
            if let Some(j) = m["motorPosJitterRad"].as_f64() {
                out.push(("电机轴抖动", format!("{j:.5}"), "rad"));
            }
        }
        "torque_sensor_static" => {
            if let Some(v) = m["loadTorqueMeanNm"].as_f64() {
                out.push(("静止均值", format!("{v:+.4}"), "N·m"));
            }
            if let Some(j) = m["loadTorqueJitterNm"].as_f64() {
                out.push(("静止抖动", format!("{j:.4}"), "N·m"));
            }
        }
        "comm_pdo_test" => {
            if let Some(tr) = m["transport"].as_str() {
                out.push(("传输通道", transport_label(tr).to_owned(), ""));
            }
            if let Some(hz) = m["sampleHz"].as_f64() {
                out.push(("采样率", format!("{hz:.0}"), "Hz"));
            }
            if let Some(ch) = m["txpdoChannels"].as_u64() {
                out.push(("TxPDO 通道", format!("{ch}"), ""));
            }
            if let Some(arr) = m["checked"].as_array()
                && !arr.is_empty()
            {
                out.push(("RxPDO 核验", format!("{}", arr.len()), "项通过"));
            }
        }
        "comm_sdo_test" => {
            if let Some(tr) = m["transport"].as_str() {
                out.push(("传输通道", transport_label(tr).to_owned(), ""));
            }
            if let Some(n) = m["entryCount"].as_u64() {
                out.push(("SDO 参数数", format!("{n}"), ""));
            }
            if let Some(k) = m["key"].as_str() {
                let idx = k
                    .strip_prefix("param.")
                    .map(|h| format!("0x{h}"))
                    .unwrap_or_else(|| k.to_owned());
                out.push(("测试参数", idx, ""));
            }
            if let Some(v) = m["readback"].as_f64() {
                out.push(("写入回读", format!("{v:.4}"), ""));
            }
        }
        "ctrl_mode_pp" | "ctrl_mode_csp" | "ctrl_mode_pd" => {
            if let Some(v) = m["commandDeltaRad"].as_f64() {
                out.push(("指令位移", format!("{v:+.3}"), "rad"));
            }
            if let Some(v) = m["measuredDeltaRad"].as_f64() {
                out.push(("实测位移", format!("{v:+.3}"), "rad"));
            }
            if let Some(v) = m["peakCurrentA"].as_f64() {
                out.push(("峰值电流", format!("{v:.2}"), "A"));
            }
        }
        "ctrl_mode_pv" => {
            if let Some(v) = m["commandRadS"].as_f64() {
                out.push(("指令速度", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["meanSpeedRadS"].as_f64() {
                out.push(("实测均速", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["peakCurrentA"].as_f64() {
                out.push(("峰值电流", format!("{v:.2}"), "A"));
            }
        }
        "ctrl_mode_pt" | "ctrl_mode_cst" => {
            if let Some(v) = m["commandTorque"].as_f64() {
                out.push(("指令目标", format!("{v:.2}"), ""));
            }
            if let Some(v) = m["meanCurrentA"].as_f64() {
                out.push(("均值 Iq", format!("{v:+.3}"), "A"));
            }
            if let Some(v) = m["peakCurrentA"].as_f64() {
                out.push(("峰值电流", format!("{v:.2}"), "A"));
            }
        }
        "ctrl_mode_csv" => {
            if let Some(v) = m["zeroSpeedRms"].as_f64() {
                out.push(("零速速度 RMS", format!("{v:.4}"), "rad/s"));
            }
            if let Some(v) = m["zeroCurrentRms"].as_f64() {
                out.push(("零速电流 RMS", format!("{v:.3}"), "A"));
            }
            if let Some(v) = m["forwardMeanRadS"].as_f64() {
                out.push(("正转均速", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["reverseMeanRadS"].as_f64() {
                out.push(("反转均速", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["peakCurrentA"].as_f64() {
                out.push(("峰值电流", format!("{v:.2}"), "A"));
            }
        }
        "safety_state_guard" => {
            if let Some(sw) = m["statuswordIdle"].as_u64() {
                out.push(("就绪状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(sw) = m["statuswordEnabled"].as_u64() {
                out.push(("使能状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(iq) = m["disabledCurrentRms"].as_f64() {
                out.push(("失能 Iq RMS", format!("{iq:.3}"), "A"));
            }
            if let Some(fb) = m["faultBits"].as_u64() {
                let txt = if fb == 0 {
                    "无故障".into()
                } else {
                    format!("0x{fb:08X}")
                };
                out.push(("故障状态", txt, ""));
            }
        }
        "sdo_flash_reboot" => {
            if let Some(k) = m["key"].as_str() {
                out.push(("验证参数", k.to_owned(), ""));
            }
            if let Some(v) = m["original"].as_f64() {
                out.push(("原始值", format!("{v:.4}"), ""));
            }
            if let Some(v) = m["readback"].as_f64() {
                out.push(("重启回读", format!("{v:.4}"), ""));
            }
        }
        "scope_live_stream" => {
            if let Some(n) = m["deltaSamples"].as_u64() {
                out.push(("新增采样", format!("+{n}"), "帧"));
            }
            if let Some(n) = m["bufferedRows"].as_u64() {
                out.push(("缓存行数", format!("{n}"), ""));
            }
            if let Some(n) = m["channelCount"].as_u64() {
                out.push(("有效通道", format!("{n}"), ""));
            }
            if let Some(ch) = m["triggerChannel"].as_str() {
                out.push(("触发通道", ch.to_owned(), ""));
            }
        }
        _ => {}
    }
    out
}

fn render_assist_strip(
    ctx: &StudioCtx,
    state: HardwareTestState,
    assist: &str,
) -> Option<AnyElement> {
    let live = render_assist_live(ctx, state, assist);
    let mut btns: Vec<AnyElement> = Vec::new();

    let btn =
        |label: &'static str, icon: Option<&'static str>, tone: BtnTone, action: &'static str| {
            let c = ctx.clone();
            action_btn(label, icon, tone, false, move || {
                state.assist_action(&c, action)
            })
        };

    match assist {
        "ctrl_mode_hm" => {
            btns.push(btn(
                "使能回零",
                Some("play"),
                BtnTone::Outline,
                "mode_hm_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "ctrl_mode_asc" => {
            btns.push(btn(
                "使能制动 (ASC)",
                Some("shield"),
                BtnTone::Outline,
                "mode_asc_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "ctrl_mode_if" => {
            btns.push(btn(
                "低速试转 (IF)",
                Some("play"),
                BtnTone::Outline,
                "mode_if_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "ctrl_mode_vf" => {
            btns.push(btn(
                "低速试转 (VF)",
                Some("play"),
                BtnTone::Outline,
                "mode_vf_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "perf_rated" | "perf_peak" | "perf_dynamic" => {
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "cal_electrical_zero" => {
            btns.push(btn(
                "启动寻零",
                Some("target"),
                BtnTone::Outline,
                "cal_ez_start",
            ));
            btns.push(btn(
                "确认写入",
                Some("check"),
                BtnTone::Primary,
                "cal_ez_confirm",
            ));
            btns.push(btn("放弃", Some("x"), BtnTone::Danger, "cal_ez_discard"));
        }
        "cal_friction_id" => {
            btns.push(btn(
                "启动辨识",
                Some("target"),
                BtnTone::Outline,
                "cal_fric_start",
            ));
            btns.push(btn(
                "确认写入",
                Some("check"),
                BtnTone::Primary,
                "cal_fric_confirm",
            ));
            btns.push(btn("放弃", Some("x"), BtnTone::Danger, "cal_fric_discard"));
        }
        "cal_torque_ripple" => {
            btns.push(btn(
                "启动辨识",
                Some("target"),
                BtnTone::Outline,
                "cal_rip_start",
            ));
            btns.push(btn(
                "确认写入",
                Some("check"),
                BtnTone::Primary,
                "cal_rip_confirm",
            ));
            btns.push(btn("放弃", Some("x"), BtnTone::Danger, "cal_rip_discard"));
        }
        "cal_torque_zero" => {
            btns.push(btn(
                "启动标零",
                Some("target"),
                BtnTone::Outline,
                "cal_trq_start",
            ));
            btns.push(btn(
                "确认零点",
                Some("check"),
                BtnTone::Primary,
                "cal_trq_confirm",
            ));
            btns.push(btn("放弃", Some("x"), BtnTone::Danger, "cal_trq_discard"));
        }
        "power_cycle_sdo" => {
            btns.push(btn(
                "重连并核验回读",
                Some("refresh"),
                BtnTone::Primary,
                "power_cycle_verify",
            ));
        }
        "fault_safety" => {
            btns.push(btn(
                "使能",
                Some("power-off"),
                BtnTone::Outline,
                "fault_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
            btns.push(btn(
                "清除故障",
                Some("shield"),
                BtnTone::Primary,
                "fault_clear",
            ));
        }
        "midi_demo" => {
            btns.push(btn("示例曲", Some("music"), BtnTone::Outline, "midi_demo"));
            btns.push(btn(
                "播放 / 暂停",
                Some("play"),
                BtnTone::Outline,
                "midi_toggle",
            ));
            btns.push(btn("停止", Some("stop"), BtnTone::Danger, "midi_stop"));
        }
        "gravity_panel" => {
            btns.push(btn(
                "采集基准",
                Some("target"),
                BtnTone::Outline,
                "gravity_capture",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        _ => {}
    }

    if btns.is_empty() && live.is_none() {
        return None;
    }

    let mut actions = view().flex().flex_row().flex_wrap().items_center().gap_2();
    for el in btns {
        actions = actions.child(el);
    }

    Some(
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .w_full()
            .px_4()
            .py_2p5()
            .gap_2()
            .bg(pal::card_subtle())
            .border_t_1()
            .border_color(pal::BORDER)
            .child(actions)
            .when_some(live, |v, el| v.child(el))
            .into_element(),
    )
}

fn workflow_live_text(fast: &Value, wf_id: &str) -> String {
    let wf = fast["workflows"]
        .as_array()
        .and_then(|arr| arr.iter().find(|w| w["id"] == wf_id));
    match wf {
        Some(w) => {
            let phase = w["phase"].as_str().unwrap_or("idle");
            if let Some(pct) = w["progressPct"].as_f64().or_else(|| w["progress"].as_f64())
                && pct > 0.0
            {
                format!("{phase} · {pct:.0}%")
            } else {
                phase.to_owned()
            }
        }
        None => "未就绪".into(),
    }
}

fn render_assist_live(
    ctx: &StudioCtx,
    state: HardwareTestState,
    assist: &str,
) -> Option<AnyElement> {
    let c_live = ctx.clone();
    match assist {
        "ctrl_mode_if" | "ctrl_mode_vf" => Some(
            dynamic(move || {
                let tx = &c_live.link_fast.get()["txpdoValues"];
                let spd = fmt_opt(tx["output_speed_rad_s"].as_f64(), 3, "rad/s");
                let iq = fmt_opt(tx["iq_a"].as_f64(), 2, "A");
                text(format!("转速 {spd} · Iq {iq}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "ctrl_mode_hm" | "ctrl_mode_asc" => Some(
            dynamic(move || {
                let tx = &c_live.link_fast.get()["txpdoValues"];
                let pos = fmt_opt(tx["output_position_rad"].as_f64(), 3, "rad");
                let spd = fmt_opt(tx["output_speed_rad_s"].as_f64(), 3, "rad/s");
                text(format!("位置 {pos} · 转速 {spd}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "perf_rated" | "perf_peak" | "perf_dynamic" => Some(
            dynamic(move || {
                let tx = &c_live.link_fast.get()["txpdoValues"];
                let spd = fmt_opt(tx["output_speed_rad_s"].as_f64(), 2, "rad/s");
                let iq = fmt_opt(tx["iq_a"].as_f64(), 2, "A");
                let trq = fmt_opt(tx["load_torque_nm"].as_f64(), 2, "N·m");
                let mt = fmt_opt(tx["motor_temp_c"].as_f64(), 1, "°C");
                text(format!("转速 {spd} · Iq {iq} · 力矩 {trq} · 电机 {mt}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "cal_electrical_zero" => Some(
            dynamic(move || {
                let fast = c_live.link_fast.get();
                let wf = fast["workflows"]
                    .as_array()
                    .and_then(|arr| arr.iter().find(|w| w["id"] == "electrical_zero"));
                let info = match wf {
                    Some(w) => format!(
                        "{} · 散点 {}",
                        w["phase"].as_str().unwrap_or("idle"),
                        w["scatterCount"].as_u64().unwrap_or(0)
                    ),
                    None => "未就绪".into(),
                };
                text(info)
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "cal_friction_id" => Some(
            dynamic(move || {
                let fast = c_live.link_fast.get();
                text(workflow_live_text(&fast, "friction_id"))
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "cal_torque_ripple" => Some(
            dynamic(move || {
                let fast = c_live.link_fast.get();
                let trq = fmt_opt(fast["txpdoValues"]["load_torque_nm"].as_f64(), 3, "N·m");
                let wf = workflow_live_text(&fast, "torque_ripple");
                text(format!("{wf} · 力矩 {trq}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "cal_torque_zero" => Some(
            dynamic(move || {
                let fast = c_live.link_fast.get();
                let trq = fmt_opt(fast["txpdoValues"]["load_torque_nm"].as_f64(), 3, "N·m");
                let wf = workflow_live_text(&fast, "load_torque_zero");
                text(format!("{wf} · 负载力矩 {trq}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "power_cycle_sdo" => Some(
            dynamic(move || {
                let staged = state.power_cycle.get();
                let note = match staged {
                    Some(s) => format!("{} = {:.4}", s.key, s.target_val),
                    None => String::new(),
                };
                if note.is_empty() {
                    return view().into_element();
                }
                text(note)
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_MUTED)
                    .into_element()
            })
            .into_element(),
        ),
        "fault_safety" => Some(
            dynamic(move || {
                let fast = c_live.link_fast.get();
                let en = fast["enabled"] == true;
                let sw = fast["txpdoValues"]["statusword"].as_f64().unwrap_or(0.0) as u64;
                let fb = fast["txpdoValues"]["fault_bits"].as_f64().unwrap_or(0.0) as u64;
                let ec = fast["txpdoValues"]["error_code"].as_f64().unwrap_or(0.0) as u64;
                text(format!(
                    "{} · SW 0x{sw:04X} · Fault 0x{fb:08X} · Err 0x{ec:04X}",
                    if en { "ON" } else { "OFF" }
                ))
                .app_class("tabular-nums")
                .text_xs()
                .font_family(pal::FONT_MONO)
                .text_color(if fb != 0 {
                    pal::DANGER
                } else {
                    pal::TEXT_SECONDARY
                })
                .into_element()
            })
            .into_element(),
        ),
        "midi_demo" => Some(
            dynamic(move || {
                let m = &c_live.link_fast.get()["midi"];
                let status = if m["playing"] == true && m["paused"] != true {
                    "播放中"
                } else if m["paused"] == true {
                    "已暂停"
                } else {
                    "已停止"
                };
                text(status)
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        _ => None,
    }
}

fn render_note_card(
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
    stacked: bool,
) -> AnyElement {
    let draft = signal(rec.note.clone());
    let committed = Rc::new(RefCell::new(rec.note.clone()));
    let id_blur = case.id.clone();
    let id_tab = case.id.clone();
    let c_blur = Rc::clone(&committed);
    let c_tab = Rc::clone(&committed);

    view()
        .flex()
        .flex_col()
        .w_full()
        .when(!stacked, |v| v.flex_1().min_h(px(0.0)))
        .when(stacked, |v| v.flex_shrink_0().h(px(340.0)))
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
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .w_full()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text("备注")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(choice_bar_reactive(
                    move || {
                        if state.note_preview.get() {
                            "preview".into()
                        } else {
                            "edit".into()
                        }
                    },
                    &[("edit", "编辑"), ("preview", "预览")],
                    true,
                    false,
                    move |v| {
                        let next = draft.get_untracked();
                        if *c_tab.borrow() != next {
                            *c_tab.borrow_mut() = next.clone();
                            state.set_note(&id_tab, next);
                        }
                        state.note_preview.set(v == "preview");
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let preview = state.note_preview.get();
                    if preview {
                        let content = draft.get();
                        if content.trim().is_empty() {
                            return view()
                                .flex()
                                .flex_1()
                                .size_full()
                                .min_h(px(0.0))
                                .items_center()
                                .justify_center()
                                .p_5()
                                .child(text("暂无内容").text_sm().text_color(pal::TEXT_FAINT))
                                .into_element();
                        }
                        let md = content.clone();
                        return scroll()
                            .flex_1()
                            .size_full()
                            .min_h(px(0.0))
                            .child(
                                view().flex().flex_col().w_full().p_5().child(
                                    text_view()
                                        .options(MarkdownOptions {
                                            streaming: false,
                                            math: true,
                                            html: false,
                                            images: false,
                                            preserve_line_breaks: true,
                                            ..Default::default()
                                        })
                                        .markdown(move || Some(SharedString::from(md.clone()))),
                                ),
                            )
                            .into_element();
                    }

                    let id_b = id_blur.clone();
                    let cb = Rc::clone(&c_blur);
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .size_full()
                        .min_h(px(0.0))
                        .bg(pal::field_bg())
                        .overflow_hidden()
                        .child(
                            editable_input(draft, element_ref())
                                .multiline(true)
                                .flex_1()
                                .size_full()
                                .min_h(px(0.0))
                                .p_3()
                                .text_sm()
                                .line_height(px(22.0))
                                .text_color(pal::TEXT_PRIMARY)
                                .bg(AdaptiveColor::TRANSPARENT)
                                .on_blur(move || {
                                    let next = draft.get_untracked();
                                    if *cb.borrow() != next {
                                        *cb.borrow_mut() = next.clone();
                                        state.set_note(&id_b, next);
                                    }
                                }),
                        )
                        .into_element()
                })),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn render_detail_bottom_bar(
    ctx: &StudioCtx,
    pad_ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
    cur_idx: usize,
    total_visible: usize,
    this_running: bool,
) -> AnyElement {
    let has_prev = cur_idx > 0;
    let has_next = cur_idx + 1 < total_visible;
    let c_prev = ctx.clone();
    let c_next = ctx.clone();
    let c_pass = ctx.clone();
    let c_fail = ctx.clone();
    let c_skip = ctx.clone();
    let c_pad = pad_ctx.clone();
    let id_pass = case.id.clone();
    let id_fail = case.id.clone();
    let id_skip = case.id.clone();

    view()
        .flex()
        .flex_col()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .px(move || px(c_pad.responsive().page_padding))
        .py_2p5()
        .bg(pal::card_bg())
        .border_t_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .max_w(px(1680.0))
                .gap_3()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(step_nav_btn(
                            "上一项",
                            "guide-left",
                            false,
                            !has_prev,
                            move || state.step_case(&c_prev, -1),
                        ))
                        .child(
                            text(format!("{} / {}", cur_idx + 1, total_visible))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED)
                                .min_w(px(48.0))
                                .text_center(),
                        )
                        .child(step_nav_btn(
                            "下一项",
                            "arrow-right",
                            true,
                            !has_next,
                            move || state.step_case(&c_next, 1),
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .h(px(30.0))
                        .p(px(2.0))
                        .gap(px(2.0))
                        .rounded(px(8.0))
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .child(verdict_segment_btn(
                            "通过",
                            "check",
                            rec.status == CaseStatus::Pass,
                            this_running,
                            VerdictPalette {
                                icon_fg: pal::brand_ink(),
                                selected_fg: pal::brand_ink(),
                                selected_bg: pal::brand_soft(),
                                selected_border: pal::brand_border(),
                                hover_bg: pal::brand_soft(),
                            },
                            move || state.judge(&c_pass, &id_pass, CaseStatus::Pass),
                        ))
                        .child(verdict_segment_btn(
                            "失败",
                            "x",
                            rec.status == CaseStatus::Fail,
                            this_running,
                            VerdictPalette {
                                icon_fg: pal::DANGER,
                                selected_fg: pal::DANGER,
                                selected_bg: pal::DANGER_SOFT,
                                selected_border: pal::DANGER_BORDER,
                                hover_bg: pal::DANGER_SOFT,
                            },
                            move || state.judge(&c_fail, &id_fail, CaseStatus::Fail),
                        ))
                        .child(verdict_segment_btn(
                            "跳过",
                            "minus",
                            rec.status == CaseStatus::Skip,
                            this_running,
                            VerdictPalette {
                                icon_fg: pal::TEXT_MUTED,
                                selected_fg: pal::TEXT_PRIMARY,
                                selected_bg: pal::card_bg(),
                                selected_border: pal::control_border(),
                                hover_bg: pal::HOVER_SURFACE,
                            },
                            move || state.judge(&c_skip, &id_skip, CaseStatus::Skip),
                        )),
                ),
        )
        .into_element()
}

fn fmt_opt(val: Option<f64>, decimals: usize, unit: &str) -> String {
    match val {
        Some(v) if v.is_finite() => format!("{v:.decimals$} {unit}"),
        _ => "—".into(),
    }
}
