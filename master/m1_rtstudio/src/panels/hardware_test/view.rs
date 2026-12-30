use super::characteristic_view::{
    render_characteristic_sidebar_body, render_characteristic_workspace,
};
use super::runner::{
    COMM_TRANSPORTS, CaseRecord, CaseStatus, NoteAttachment, NoteAttachmentKind, transport_label,
};
use super::spec::{ConfigGap, SuiteDefaults, TestCaseSpec, TestSuiteKind};
use super::{
    ENCODER_VARIANTS, FRICTION_VARIANTS, HardwareTestState, TEST_DETAIL_PANEL, TEST_WORKSPACE_ID,
    ZHIFANG_BENCH_DOCK_ID, default_test_dock_layout, is_calibration_case, is_comm_case, *,
};
use crate::ui::{
    renderer::render_dock_panel_body,
    shell::{capture, detach_panel},
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_fixed, choice_bar_reactive, collapsible_sidebar_shell,
        compact_btn_with_icon, compact_icon_btn, editable_input, empty_state, empty_state_compact,
        estimate_action_btn_width, page_header_bar, page_header_title, sidebar_rail_divider,
        sidebar_rail_tooltip, sidebar_toggle_btn, status_badge, underline_tabs_bar_reactive,
        value_slider_box_opts,
    },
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
    ContextMenuEvent, MouseEvent, PasteEvent, ResizeMode,
    element::{FileDropEvent, element_ref, image, scroll},
    geometry::Axis,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub(super) fn render(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    install_markdown_styles();
    let c_body = ctx.clone();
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
                .child(render_test_dock_area(&c_body, state)),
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
    let c_rst = ctx.clone();
    let c_db = ctx.clone();
    let c_exp = ctx.clone();
    let c_batch = ctx.clone();
    let c_bench = ctx.clone();

    page_header_bar()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(sidebar_toggle_btn(ctx, "test", "测试项栏"))
                .child(page_header_title("clipboard-check", "测试")),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(dynamic(move || {
                    let busy = state.batch_running.get() || state.running_id.get().is_some();
                    let kind = state.suite_kind.get();
                    let c_run = c_batch.clone();
                    if busy {
                        return action_btn(
                            "停止",
                            Some("stop"),
                            BtnTone::Danger,
                            false,
                            move || state.stop_active(&c_run),
                        );
                    }
                    if kind == TestSuiteKind::Characteristic {
                        let sel_id = state.selected_char_id.get();
                        let suite = state.suite.get();
                        let sel_stage = suite
                            .characteristic_cases
                            .iter()
                            .find(|c| c.id == sel_id)
                            .map(|c| c.stage.as_str())
                            .unwrap_or("no_load");
                        let (btn_lbl, st_arg) = match sel_stage {
                            "bench" => ("一键台架测试", "bench"),
                            "pendulum" => ("一键单摆测试", "pendulum"),
                            _ => ("一键空载测试", "no_load"),
                        };
                        return action_btn(
                            btn_lbl,
                            Some("play"),
                            BtnTone::Primary,
                            false,
                            move || state.run_characteristics_stage(&c_run, Some(st_arg)),
                        );
                    }
                    action_btn(
                        "一键自动测试",
                        Some("play"),
                        BtnTone::Primary,
                        false,
                        move || state.run_all_auto(&c_run),
                    )
                }))
                .child({
                    let c_open_chk = c_bench.clone();
                    let dock_open_memo = computed(move || {
                        c_open_chk.is_panel_floating(ZHIFANG_BENCH_DOCK_ID)
                            || c_open_chk
                                .dock_layouts
                                .get()
                                .get(TEST_WORKSPACE_ID)
                                .is_some_and(|l| {
                                    crate::ui::state::layout_has_panel(l, ZHIFANG_BENCH_DOCK_ID)
                                })
                    });
                    button()
                        .selected(move || dock_open_memo.get())
                        .app_class(
                            "group shadow-2xs transition-all duration-180 ease-out active:scale-[0.96]",
                        )
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .h(px(28.0))
                        .px_3()
                        .gap_1p5()
                        .rounded(px(7.0))
                        .cursor(Cursor::Pointer)
                        .bg(move || {
                            if dock_open_memo.get() {
                                pal::brand_soft()
                            } else {
                                pal::RAISED_BG
                            }
                        })
                        .border_1()
                        .border_color(move || {
                            if dock_open_memo.get() {
                                pal::brand_border()
                            } else {
                                pal::control_border()
                            }
                        })
                        .hover(move |h| {
                            h.bg(move || {
                                if dock_open_memo.get() {
                                    pal::brand_soft()
                                } else {
                                    pal::HOVER_SURFACE
                                }
                            })
                            .border_color(pal::brand_border())
                        })
                        .on_press(move || state.toggle_dock(&c_bench, ZHIFANG_BENCH_DOCK_ID))
                        .child(
                            icon_svg("gauge", 13.5)
                                .app_class("transition-colors duration-150 ease-out")
                                .text_color(move || {
                                    if dock_open_memo.get() {
                                        pal::brand_ink()
                                    } else {
                                        pal::TEXT_PRIMARY
                                    }
                                }),
                        )
                        .child(
                            text("志方台架")
                                .app_class("transition-colors duration-150 ease-out")
                                .text_xs()
                                .whitespace_nowrap()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    if dock_open_memo.get() {
                                        pal::brand_ink()
                                    } else {
                                        pal::TEXT_PRIMARY
                                    }
                                }),
                        )
                })
                .child(action_btn(
                    "存入数据库",
                    Some("database"),
                    BtnTone::Subtle,
                    false,
                    move || state.save_report_to_database(&c_db),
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
                    Some("rotate-ccw"),
                    BtnTone::Outline,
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
        .map(|ws| crate::ui::workbench::panels::dock_panels(&doc, ws))
        .unwrap_or_else(|| crate::ui::workbench::panels::shared_dock_panels(&doc).to_vec());
    if let Some(spec) = crate::ui::workbench::panels::resolve(&panels, panel_id) {
        if spec["scopeTab"].is_string() {
            let _ = ctx.scope_metadata.get();
            let title = crate::ui::workbench::panels::dynamic_title(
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
    let wb = ctx.workbench.get_untracked();
    if let Some(ws) = wb["workspaces"]
        .as_array()
        .and_then(|arr| arr.iter().find(|w| w["id"] == TEST_WORKSPACE_ID))
    {
        for p in crate::ui::workbench::panels::dock_panels(&wb, ws) {
            if let Some(pid) = p["id"].as_str() {
                let mut opt = DockPanelOptions::new(pid.to_owned());
                opt.closable = Some(p["closable"].as_bool().unwrap_or(true));
                opt.zoomable = Some(p["zoomable"].as_bool().unwrap_or(true));
                panel_opts.push(opt);
            }
        }
    }

    let layouts_sig = ctx.dock_layouts;
    let dock_ref = ctx.dock_ref;
    let dock_zoomed = ctx.dock_zoomed;
    dock_zoomed.set(None);
    let ref_for_tab = dock_ref;
    let ref_for_tbar = dock_ref;
    let c_tab = ctx.clone();
    let c_drag = ctx.clone();
    let c_empty = ctx.clone();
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
            "bg-[#E4E4E7] dark:bg-[#2D3036] group-hover:bg-[#00B424] dark:group-hover:bg-[#00DC30] group-active:bg-[#009E20] dark:group-active:bg-[#22EB4E] transition-colors duration-150 ease-out",
        )
        .handle_thumb_class(
            "h-7 w-[4px] rounded-full bg-[#CACBCD] dark:bg-[#393C42] opacity-70 scale-y-75 group-hover:opacity-100 group-hover:scale-y-110 group-hover:w-[5px] group-hover:bg-[#009E20] dark:group-hover:bg-[#1EE64A] group-active:opacity-100 group-active:scale-y-125 group-active:bg-[#009E20] dark:group-active:bg-[#22EB4E] transition-all ease-spring-[620,36]",
        )
        .drop_indicator_class(
            "rounded-lg border-2 border-[#009E20] dark:border-[#00DC30] bg-[#00B424]/15",
        )
        .render_tab(move |tab: &DockTab| {
            let pid_str = tab.panel.as_str();
            let (title, icon) = test_dock_tab_meta(&c_tab, pid_str);
            let is_active = tab.active;
            let closable = pid_str != TEST_DETAIL_PANEL;
            let pid_close = tab.panel.clone();
            let area_close = ref_for_tab;
            let can_float = pid_str.starts_with("op::");
            let c_float = c_tab.clone();
            let float_id = pid_str.to_owned();

            view()
                .relative()
                .overflow_hidden()
                .app_class(if is_active {
                    "shadow-2xs transition-all duration-150 ease-out"
                } else {
                    "transition-all duration-150 ease-out"
                })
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
                .border_1()
                .border_color(if is_active {
                    pal::control_border()
                } else {
                    pal::HOVER_CLEAR
                })
                .hover(|h| {
                    if !is_active {
                        h.bg(pal::HOVER_WHISPER)
                    } else {
                        h
                    }
                })
                .when(is_active, |s| {
                    s.child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .absolute()
                            .top_0()
                            .left(px(5.0))
                            .right(px(5.0))
                            .h(px(1.5))
                            .rounded_full()
                            .bg(pal::brand_ink().opacity(0.8)),
                    )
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
            let area_z = ref_for_tbar;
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
                        .app_class("transition-all duration-150 ease-out active:scale-90")
                        .tooltip(
                            view()
                                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                .px_2()
                                .py_1()
                                .rounded(px(5.0))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .child(text(zoom_label).text_xs().text_color(pal::TEXT_PRIMARY)),
                        )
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
                .app_class("shadow-xl")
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
        .render_empty(move |_: &DockPlacement| {
            let c_in = c_empty.clone();
            dynamic(move || {
                if state.suite_kind.get() == TestSuiteKind::Characteristic {
                    render_characteristic_workspace(&c_in, state)
                } else {
                    render_detail_pane(&c_in, state)
                }
            })
            .into_element()
        })
        .render_panel(move |panel: &DockPanel| {
            let pid = panel.id.as_str();
            if pid == TEST_DETAIL_PANEL {
                let c_in = c_panel.clone();
                return dynamic(move || {
                    if state.suite_kind.get() == TestSuiteKind::Characteristic {
                        render_characteristic_workspace(&c_in, state)
                    } else {
                        render_detail_pane(&c_in, state)
                    }
                })
                .into_element();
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
                match crate::ui::workbench::panels::resolve(specs, &pid_lookup) {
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
        .on_zoom_change(move |panel: &Option<PanelId>| {
            dock_zoomed.set(panel.as_ref().map(|p| p.as_str().to_owned()));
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

fn render_master_rail_row(
    state: HardwareTestState,
    group_title: &str,
    case: &TestCaseSpec,
    selected_id: Memo<Option<String>>,
) -> AnyElement {
    let cid_press = case.id.clone();
    let cid_sel = case.id.clone();
    let cid_hov = case.id.clone();
    let cid_ico = case.id.clone();
    let tip_title = if case.optional {
        format!("{} (选测)", case.title)
    } else {
        case.title.clone()
    };
    let tip_sub = Some(group_title.to_owned());

    let is_selected = move || selected_id.get().as_deref() == Some(cid_sel.as_str());
    let is_sel_hov = move || selected_id.get().as_deref() == Some(cid_hov.as_str());

    tab()
        .selected(is_selected)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.92]")
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(34.0))
        .rounded(px(8.0))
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
        .tooltip(sidebar_rail_tooltip(tip_title, tip_sub))
        .on_press(move || state.select_case(cid_press.clone()))
        .child(dynamic(move || {
            let status = state
                .current_records()
                .get(&cid_ico)
                .map(|r| r.status)
                .unwrap_or(CaseStatus::Pending);
            status_dot_icon(status)
        }))
        .into_element()
}

fn render_master_list(ctx: &StudioCtx, state: HardwareTestState) -> AnyElement {
    let c_row = ctx.clone();
    let c_list = ctx.clone();
    let c_sel = ctx.clone();
    let empty_recs = std::collections::BTreeMap::<String, CaseRecord>::new();

    let sections = computed(move || {
        let suite = state.suite.get();
        let kind = state.suite_kind.get();
        let code = c_list.code_state.get();
        let active_group = state.active_group.get();
        let collapsed_groups = state.collapsed_groups.get();
        let filter = state.filter.get();
        let applicable = HardwareTestState::applicable_cases(&suite, kind, &code);
        let visible = if filter == "failed" {
            let recs = state.current_records();
            HardwareTestState::visible_cases(&suite, kind, &code, &recs, &active_group, &filter)
        } else {
            HardwareTestState::visible_cases(
                &suite,
                kind,
                &code,
                &empty_recs,
                &active_group,
                &filter,
            )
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
        let kind = state.suite_kind.get();
        let code = c_sel.code_state.get();
        let recs = state.current_records();
        let active_group = state.active_group.get();
        let filter = state.filter.get();
        let visible =
            HardwareTestState::visible_cases(&suite, kind, &code, &recs, &active_group, &filter);
        resolve_selected_id(&visible, state.expanded_id.get())
    });

    let c_char = ctx.clone();
    collapsible_sidebar_shell(
        ctx,
        "test",
        |c| c.responsive().sidebar_width,
        move |visually_collapsed| {
            view()
                .flex()
                .flex_col()
                .child(dynamic(move || {
                    if visually_collapsed.get() {
                        return view().into_element();
                    }
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .px_2()
                        .pt_1()
                        .bg(pal::card_bg())
                        .child(underline_tabs_bar_reactive(
                            move || state.suite_kind.get().as_str().to_owned(),
                            &[
                                ("release", "发版测试"),
                                ("characteristic", "特性测试"),
                                ("factory", "出厂测试"),
                            ],
                            true,
                            move |v| state.set_suite_kind(TestSuiteKind::parse(&v)),
                        ))
                        .into_element()
                }))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .bg(pal::sidebar_bg())
                        .overflow_hidden()
                        .child(dynamic(move || {
                            let collapsed = visually_collapsed.get();
                            if state.suite_kind.get() == TestSuiteKind::Characteristic {
                                return render_characteristic_sidebar_body(
                                    &c_char, state, collapsed,
                                );
                            }
                            let groups = sections.get();
                            if groups.is_empty() {
                                if collapsed {
                                    return view()
                                        .flex()
                                        .flex_1()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            icon_svg("clipboard-check", 16.0)
                                                .text_color(pal::TEXT_FAINT),
                                        )
                                        .into_element();
                                }
                                return empty_state("clipboard-check", "当前筛选条件下没有测试项");
                            }

                            if collapsed {
                                let mut rail_list = view().flex().flex_col().w_full().gap_1();
                                for (idx, group) in groups.into_iter().enumerate() {
                                    if idx > 0 {
                                        rail_list = rail_list.child(sidebar_rail_divider());
                                    }
                                    for case in group.visible_cases {
                                        rail_list = rail_list.child(render_master_rail_row(
                                            state,
                                            &group.title,
                                            &case,
                                            selected_id,
                                        ));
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
                                            .indicator_class(
                                                crate::ui::theme::SIDEBAR_RAIL_INDICATOR_CLASS,
                                            )
                                            .indicator_style(|s| {
                                                s.bg(pal::brand_soft())
                                                    .border_1()
                                                    .border_color(pal::brand_border())
                                            })
                                            .child(rail_list),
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
                                                    icon_svg("chevron-down", 14.0)
                                                        .text_color(pal::TEXT_MUTED),
                                                ),
                                        )
                                        .child(
                                            text(group.title)
                                                .text_size(move || {
                                                    px(c_gf.responsive().nav_font_size + 2.0)
                                                })
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(pal::TEXT_PRIMARY),
                                        ),
                                )
                                .child(dynamic(move || {
                                    let recs = state.current_records();
                                    let g_total = app_ids.len();
                                    let g_pass = app_ids
                                        .iter()
                                        .filter(|id| {
                                            recs.get(id.as_str())
                                                .is_some_and(|r| r.status == CaseStatus::Pass)
                                        })
                                        .count();
                                    let g_fail = app_ids
                                        .iter()
                                        .filter(|id| {
                                            recs.get(id.as_str())
                                                .is_some_and(|r| r.status == CaseStatus::Fail)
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
                                        .indicator_class(
                                            crate::ui::theme::SIDEBAR_NAV_INDICATOR_CLASS,
                                        )
                                        .indicator_style(|s| {
                                            s.bg(pal::brand_soft())
                                                .border_1()
                                                .border_color(pal::brand_border())
                                        })
                                        .child(list),
                                )
                                .into_element()
                        })),
                )
        },
    )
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

fn unconfigured_tag() -> AnyElement {
    view()
        .flex()
        .items_center()
        .justify_center()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.0))
        .bg(pal::WARNING_SOFT)
        .border_1()
        .border_color(pal::WARNING_BORDER)
        .flex_shrink_0()
        .child(
            text("未启用")
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::WARNING),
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
    let has_gap = case.config_gap(&ctx.code_state.get_untracked()).is_some();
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
                                .current_records()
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
                                        .current_records()
                                        .get(&cid_skip)
                                        .is_some_and(|r| r.status == CaseStatus::Skip);
                                    if skipped || has_gap {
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
                        .when(has_gap, |v| v.child(unconfigured_tag()))
                        .when(!has_gap && case.optional, |v| v.child(optional_tag()))
                        .child(dynamic(move || {
                            let recs = state.current_records();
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
                                        format!("{:.1} s", rec.seconds),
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
        CaseStatus::WaitingJudge => slot
            .child(
                view()
                    .when(spin, |v| v.app_class("animate-pulse"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_svg("clock", 15.0).text_color(pal::WARNING)),
            )
            .into_element(),
        CaseStatus::Pass => slot
            .child(
                view()
                    .app_class(
                        "transition-transform ease-spring-[560,32] starting:scale-75 flex items-center justify-center",
                    )
                    .child(icon_svg("circle-check", 15.0).text_color(pal::brand_ink())),
            )
            .into_element(),
        CaseStatus::Fail => slot
            .child(
                view()
                    .app_class(
                        "transition-transform ease-spring-[560,32] starting:scale-75 flex items-center justify-center",
                    )
                    .child(icon_svg("circle-x", 15.0).text_color(pal::DANGER)),
            )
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
                    let c_sel = c_body.clone();
                    let active_case_memo = computed(move || {
                        let suite = state.suite.get();
                        let kind = state.suite_kind.get();
                        let code = c_sel.code_state.get();
                        let recs = state.current_records();
                        let active_group = state.active_group.get();
                        let filter = state.filter.get();
                        let visible = HardwareTestState::visible_cases(
                            &suite,
                            kind,
                            &code,
                            &recs,
                            &active_group,
                            &filter,
                        );
                        let sel_id = resolve_selected_id(&visible, state.expanded_id.get())?;
                        let case = visible.into_iter().find(|it| it.id == sel_id)?;
                        Some((case, suite.defaults.clone(), code))
                    });
                    dynamic(move || {
                        let Some((case, defaults, code)) = active_case_memo.get() else {
                            return render_empty_detail();
                        };
                        let c_pad_inner = c_pad.clone();
                        let detail = render_case_detail(
                            &c_inner,
                            state,
                            &case,
                            &defaults,
                            &code,
                            viewport_w,
                            stacked,
                            live_transport,
                        );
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
                                        .p(move || px(c_pad_inner.responsive().page_padding))
                                        .child(
                                            view()
                                                .flex()
                                                .flex_col()
                                                .w_full()
                                                .max_w(px(1680.0))
                                                .child(detail),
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
                                .p(move || px(c_pad_inner.responsive().page_padding))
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
                                        .child(detail),
                                )
                                .into_element()
                        }
                    })
                    .into_element()
                })),
        )
        .child(dynamic(move || {
            let suite = state.suite.get();
            let kind = state.suite_kind.get();
            let code = c_foot.code_state.get();
            let recs = state.current_records();
            let active_group = state.active_group.get();
            let filter = state.filter.get();
            let running_id = state.running_id.get();
            let visible = HardwareTestState::visible_cases(
                &suite,
                kind,
                &code,
                &recs,
                &active_group,
                &filter,
            );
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
    empty_state("clipboard-check", "当前筛选条件下没有可显示的测试项")
}

#[allow(clippy::too_many_arguments)]
fn render_case_detail(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    base_defaults: &SuiteDefaults,
    code: &Value,
    pane_w: Signal<f32>,
    stacked: bool,
    live_transport: Memo<(bool, String)>,
) -> AnyElement {
    let c_gap1 = ctx.clone();
    let c_gap2 = ctx.clone();
    let c_gap3 = ctx.clone();
    let case_id = case.id.clone();
    let rec_memo = computed(move || {
        state
            .current_records()
            .get(&case_id)
            .cloned()
            .unwrap_or_default()
    });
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

    let c_exec = ctx.clone();
    let case_exec = case.clone();
    let gap_opt = case.config_gap(code);
    main_col = main_col.child(dynamic(move || {
        let rec = rec_memo.get();
        render_execution_card(&c_exec, state, &case_exec, &rec, gap_opt.clone())
    }));

    if is_comm_case(&case.id) {
        let c_comm = ctx.clone();
        let case_comm = case.clone();
        main_col = main_col.child(dynamic(move || {
            let rec = rec_memo.get();
            let any_running = state.running_id.get().is_some();
            render_comm_transports_strip(
                &c_comm,
                state,
                &case_comm,
                &rec,
                any_running,
                live_transport,
            )
        }));
    } else if is_calibration_case(&case.id) {
        main_col = main_col.child(render_calibration_strip(ctx, state, &case.id));
    }

    main_col = main_col.child(render_note_card(ctx, state, case, stacked));

    let side_card = render_criteria_card(state, case, base_defaults);
    let c_recs = ctx.clone();
    let case_recs = case.clone();
    let records_card = dynamic(move || {
        let rec = rec_memo.get();
        render_records_card(&c_recs, state, &case_recs, &rec)
    });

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
        .when_some(side_card, |v, card| v.child(card))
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

fn threshold_field(label: &str, editor: AnyElement) -> AnyElement {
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
        .child(editor)
        .into_element()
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
        "board_mcu_clock" => (t.max_clock_drift_pct - base.max_clock_drift_pct).abs() > 1e-6,
        "board_current_sampling" => {
            (t.max_current_offset_a - base.max_current_offset_a).abs() > 1e-6
                || (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6
                || (t.max_current_pp_a - base.max_current_pp_a).abs() > 1e-6
        }
        "board_voltage_sampling" => {
            (t.min_bus_v - base.min_bus_v).abs() > 1e-6
                || (t.max_bus_v - base.max_bus_v).abs() > 1e-6
                || (t.max_bus_ripple_v - base.max_bus_ripple_v).abs() > 1e-6
        }
        "board_temp_sampling" | "act_motor_ntc" | "flt_temp_lowpass" => {
            (t.min_temp_c - base.min_temp_c).abs() > 1e-6
                || (t.max_temp_c - base.max_temp_c).abs() > 1e-6
                || (t.max_temp_ripple_c - base.max_temp_ripple_c).abs() > 1e-6
        }
        "board_pwm_gate" | "state_cia402_fsm" => {
            (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6
        }
        "act_motor_encoder" => {
            (t.max_encoder_jitter_rad - base.max_encoder_jitter_rad).abs() > 1e-6
        }
        "act_output_encoder" => {
            (t.max_output_encoder_jitter_rad - base.max_output_encoder_jitter_rad).abs() > 1e-6
        }
        "act_reducer_kinematics" => {
            (t.max_reducer_ratio_err_pct - base.max_reducer_ratio_err_pct).abs() > 1e-6
        }
        "act_torque_sensor" | "flt_torque_lowpass" => {
            (t.max_torque_jitter_nm - base.max_torque_jitter_nm).abs() > 1e-6
                || (t.max_torque_static_abs_nm - base.max_torque_static_abs_nm).abs() > 1e-6
        }
        "cur_id_tracking" | "cur_iq_tracking" => {
            (t.max_zero_current_rms - base.max_zero_current_rms).abs() > 1e-6
                || (t.max_low_velocity_current_a - base.max_low_velocity_current_a).abs() > 1e-6
        }
        "cur_dq_decoupling" => (t.max_hold_current_rms - base.max_hold_current_rms).abs() > 1e-6,
        "ctrl_velocity_source" => {
            (t.max_zero_velocity_rms - base.max_zero_velocity_rms).abs() > 1e-6
        }
        "ctrl_velocity_loop" | "state_mode_csv" => {
            (t.low_velocity_rad_s - base.low_velocity_rad_s).abs() > 1e-6
                || (t.max_zero_velocity_rms - base.max_zero_velocity_rms).abs() > 1e-6
                || (t.max_hold_current_rms - base.max_hold_current_rms).abs() > 1e-6
                || (t.max_low_velocity_current_a - base.max_low_velocity_current_a).abs() > 1e-6
        }
        "state_mode_pv" => {
            (t.low_velocity_rad_s - base.low_velocity_rad_s).abs() > 1e-6
                || (t.max_low_velocity_current_a - base.max_low_velocity_current_a).abs() > 1e-6
        }
        "ctrl_position_loop" | "ctrl_pd_loop" | "ctrl_torque_loop" | "mod_svpwm_sectors"
        | "state_mode_pp" | "state_mode_pt" | "state_mode_csp" | "state_mode_cst"
        | "state_mode_pd" => {
            (t.max_low_velocity_current_a - base.max_low_velocity_current_a).abs() > 1e-6
        }
        "state_mode_switch_guard" => {
            (t.max_mode_switch_jump_rad - base.max_mode_switch_jump_rad).abs() > 1e-6
        }
        "sched_foc_isr_timing" => (t.max_isr_budget_pct - base.max_isr_budget_pct).abs() > 1e-6,
        "comm_pdo_link" => (t.min_sample_hz - base.min_sample_hz).abs() > 1e-6,
        "comm_scope_stream" => t.min_scope_frames != base.min_scope_frames,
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
) -> Option<AnyElement> {
    let is_factory = state.suite_kind.get_untracked() == TestSuiteKind::Factory;
    let mut fields: Vec<AnyElement> = Vec::new();

    if !is_factory {
        match case.id.as_str() {
            "board_mcu_clock" => {
                fields.push(threshold_field(
                    "时钟偏差上限",
                    threshold_slider(
                        state,
                        |d| d.max_clock_drift_pct,
                        |d, v| d.max_clock_drift_pct = v,
                        "%",
                        0.5,
                        30.0,
                        Some(15.0),
                        false,
                    ),
                ));
            }
            "board_current_sampling" => {
                fields.push(threshold_field(
                    "电流零偏上限",
                    threshold_slider(
                        state,
                        |d| d.max_current_offset_a,
                        |d, v| d.max_current_offset_a = v,
                        "A",
                        0.01,
                        10.0,
                        Some(1.0),
                        false,
                    ),
                ));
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
                    "电流底噪 Vpp 上限",
                    threshold_slider(
                        state,
                        |d| d.max_current_pp_a,
                        |d, v| d.max_current_pp_a = v,
                        "A",
                        0.05,
                        50.0,
                        Some(5.0),
                        false,
                    ),
                ));
            }
            "board_voltage_sampling" => {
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
                    "母线纹波上限",
                    threshold_slider(
                        state,
                        |d| d.max_bus_ripple_v,
                        |d, v| d.max_bus_ripple_v = v,
                        "V",
                        0.05,
                        20.0,
                        Some(5.0),
                        false,
                    ),
                ));
            }
            "board_temp_sampling" | "act_motor_ntc" | "flt_temp_lowpass" => {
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
                fields.push(threshold_field(
                    "温度波动上限",
                    threshold_slider(
                        state,
                        |d| d.max_temp_ripple_c,
                        |d, v| d.max_temp_ripple_c = v,
                        "°C",
                        0.1,
                        20.0,
                        Some(5.0),
                        false,
                    ),
                ));
            }
            "board_pwm_gate" | "state_cia402_fsm" => {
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
            "act_motor_encoder" => {
                fields.push(threshold_field(
                    "电机轴抖动上限",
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
            "act_output_encoder" => {
                fields.push(threshold_field(
                    "输出轴抖动上限",
                    threshold_slider(
                        state,
                        |d| d.max_output_encoder_jitter_rad,
                        |d, v| d.max_output_encoder_jitter_rad = v,
                        "rad",
                        0.0001,
                        1.0,
                        Some(0.1),
                        false,
                    ),
                ));
            }
            "act_reducer_kinematics" => {
                fields.push(threshold_field(
                    "传动比误差上限",
                    threshold_slider(
                        state,
                        |d| d.max_reducer_ratio_err_pct,
                        |d, v| d.max_reducer_ratio_err_pct = v,
                        "%",
                        0.5,
                        50.0,
                        Some(20.0),
                        false,
                    ),
                ));
            }
            "act_torque_sensor" | "flt_torque_lowpass" => {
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
            "cur_id_tracking" | "cur_iq_tracking" => {
                fields.push(threshold_field(
                    "失能归零电流上限",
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
                    "测试限流",
                    threshold_slider(
                        state,
                        |d| d.max_low_velocity_current_a,
                        |d, v| d.max_low_velocity_current_a = v,
                        "A",
                        0.2,
                        100.0,
                        Some(30.0),
                        false,
                    ),
                ));
            }
            "cur_dq_decoupling" => {
                fields.push(threshold_field(
                    "保持电流基准",
                    threshold_slider(
                        state,
                        |d| d.max_hold_current_rms,
                        |d, v| d.max_hold_current_rms = v,
                        "A",
                        0.1,
                        50.0,
                        Some(10.0),
                        false,
                    ),
                ));
            }
            "ctrl_velocity_source" => {
                fields.push(threshold_field(
                    "静止速度 RMS 上限",
                    threshold_slider(
                        state,
                        |d| d.max_zero_velocity_rms,
                        |d, v| d.max_zero_velocity_rms = v,
                        "rad/s",
                        0.001,
                        5.0,
                        Some(1.0),
                        false,
                    ),
                ));
            }
            "ctrl_velocity_loop" | "state_mode_csv" => {
                fields.push(threshold_field(
                    "测试速度",
                    threshold_slider(
                        state,
                        |d| d.low_velocity_rad_s,
                        |d, v| d.low_velocity_rad_s = v,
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
                        |d| d.max_zero_velocity_rms,
                        |d, v| d.max_zero_velocity_rms = v,
                        "rad/s",
                        0.001,
                        5.0,
                        Some(1.0),
                        false,
                    ),
                ));
                fields.push(threshold_field(
                    "零速保持电流 RMS",
                    threshold_slider(
                        state,
                        |d| d.max_hold_current_rms,
                        |d, v| d.max_hold_current_rms = v,
                        "A",
                        0.1,
                        50.0,
                        Some(10.0),
                        false,
                    ),
                ));
                fields.push(threshold_field(
                    "峰值电流限幅",
                    threshold_slider(
                        state,
                        |d| d.max_low_velocity_current_a,
                        |d, v| d.max_low_velocity_current_a = v,
                        "A",
                        0.2,
                        100.0,
                        Some(30.0),
                        false,
                    ),
                ));
            }
            "state_mode_pv" => {
                fields.push(threshold_field(
                    "基准速度",
                    threshold_slider(
                        state,
                        |d| d.low_velocity_rad_s,
                        |d, v| d.low_velocity_rad_s = v,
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
                        |d| d.max_low_velocity_current_a,
                        |d, v| d.max_low_velocity_current_a = v,
                        "A",
                        0.2,
                        100.0,
                        Some(30.0),
                        false,
                    ),
                ));
            }
            "ctrl_position_loop" | "ctrl_pd_loop" | "ctrl_torque_loop" | "mod_svpwm_sectors"
            | "state_mode_pp" | "state_mode_pt" | "state_mode_csp" | "state_mode_cst"
            | "state_mode_pd" => {
                fields.push(threshold_field(
                    "峰值电流限幅",
                    threshold_slider(
                        state,
                        |d| d.max_low_velocity_current_a,
                        |d, v| d.max_low_velocity_current_a = v,
                        "A",
                        0.2,
                        100.0,
                        Some(30.0),
                        false,
                    ),
                ));
            }
            "state_mode_switch_guard" => {
                fields.push(threshold_field(
                    "模式热切跳变上限",
                    threshold_slider(
                        state,
                        |d| d.max_mode_switch_jump_rad,
                        |d, v| d.max_mode_switch_jump_rad = v,
                        "rad",
                        0.001,
                        1.0,
                        Some(0.2),
                        false,
                    ),
                ));
            }
            "sched_foc_isr_timing" => {
                fields.push(threshold_field(
                    "FOC 中断耗时预算上限",
                    threshold_slider(
                        state,
                        |d| d.max_isr_budget_pct,
                        |d, v| d.max_isr_budget_pct = v,
                        "%",
                        10.0,
                        100.0,
                        Some(95.0),
                        false,
                    ),
                ));
            }
            "comm_pdo_link" => {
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
            "comm_scope_stream" => {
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
    }

    if fields.is_empty() {
        return None;
    }

    let cid_mod = case.id.clone();
    let dur_mod = case.duration_s;
    let base_mod = base.clone();

    let mut body = view().flex().flex_col().w_full().p_3p5().gap_3();
    for f in fields {
        body = body.child(f);
    }

    Some(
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
            .into_element(),
    )
}

fn render_execution_card(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    rec: &CaseRecord,
    gap_opt: Option<ConfigGap>,
) -> AnyElement {
    let c_start = ctx.clone();
    let case_id_btn = case.id.clone();
    let case_status = rec.status;
    let blocked_by_gap = gap_opt.is_some();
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
                        .items_center()
                        .gap_2()
                        .min_w(px(0.0))
                        .flex_1()
                        .overflow_hidden()
                        .child(
                            text(case.title.clone())
                                .min_w(px(0.0))
                                .truncate()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(case_status_badge(rec.status))
                        .when(rec.overridden, |v| {
                            v.child(status_badge("人工覆写", "warning"))
                        })
                        .when(blocked_by_gap, |v| v.child(unconfigured_tag()))
                        .when(case.optional, |v| v.child(optional_tag())),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            view().min_w(px(46.0)).flex().justify_end().child(
                                text(if rec.seconds > 0.0 {
                                    format!("{:.2} s", rec.seconds)
                                } else {
                                    String::new()
                                })
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                            ),
                        )
                        .child({
                            let exec_btn_w =
                                estimate_action_btn_width(&["开始", "停止", "重测"], true, false);
                            dynamic(move || {
                                let running_id = state.running_id.get();
                                let batch = state.batch_running.get();
                                let any_running = running_id.is_some() || batch;
                                let c_act = c_start.clone();
                                if any_running {
                                    return action_btn_fixed(
                                        exec_btn_w,
                                        "停止",
                                        Some("stop"),
                                        BtnTone::Danger,
                                        false,
                                        move || state.stop_active(&c_act),
                                    );
                                }
                                let (label, icon, tone) = if matches!(
                                    case_status,
                                    CaseStatus::Pass | CaseStatus::Fail | CaseStatus::Skip
                                ) {
                                    ("重测", "refresh", BtnTone::Outline)
                                } else {
                                    ("开始", "play", BtnTone::Primary)
                                };
                                let cid = case_id_btn.clone();
                                action_btn_fixed(
                                    exec_btn_w,
                                    label,
                                    Some(icon),
                                    tone,
                                    blocked_by_gap,
                                    move || {
                                        state.start_case(&c_act, &cid);
                                    },
                                )
                            })
                        }),
                ),
        );

    if let Some(gap) = gap_opt {
        let c_jump = ctx.clone();
        let page_id = gap.page_id;
        card = card.child(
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
                .bg(pal::WARNING_SOFT)
                .border_t_1()
                .border_color(pal::WARNING_BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .min_w(px(0.0))
                        .child(
                            icon_svg("alert-triangle", 14.0)
                                .text_color(pal::WARNING)
                                .flex_shrink_0(),
                        )
                        .child(
                            text(format!("当前工程配置未启用: {}", gap.reason))
                                .min_w(px(0.0))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(action_btn(
                    "前往配置",
                    Some("arrow-right"),
                    BtnTone::Outline,
                    false,
                    move || state.jump_to_configure_page(&c_jump, &page_id),
                )),
        );
    } else {
        let assist_key = case.assist.as_deref().unwrap_or(case.id.as_str());
        if let Some(strip) = render_assist_strip(ctx, state, assist_key) {
            card = card.child(strip);
        }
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
        .w(px(68.0))
        .flex_shrink_0()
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
                .font_weight(FontWeight::MEDIUM)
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
    "debugger".into()
}

fn transport_card_summary(case_id: &str, tr: Option<&super::runner::TransportResult>) -> String {
    let Some(res) = tr else {
        return "待测".into();
    };
    match res.status {
        CaseStatus::Running => "正在检测...".into(),
        CaseStatus::Pass => {
            if case_id == "comm_pdo_link" {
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
                let n = res.metrics["testedCount"]
                    .as_u64()
                    .map(|v| format!("{v} 项可写"))
                    .or_else(|| {
                        res.metrics["entryCount"]
                            .as_u64()
                            .map(|v| format!("{v} 项"))
                    })
                    .unwrap_or_default();
                let k = res.metrics["probedKey"]
                    .as_str()
                    .or_else(|| res.metrics["key"].as_str())
                    .map(|s| {
                        s.strip_prefix("sdo.")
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
                    .child(action_btn_fixed(
                        estimate_action_btn_width(&["测试", "停止", "重测"], false, false),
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

fn workflow_done_badge(label: &str) -> AnyElement {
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
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::brand_ink()),
        )
        .into_element()
}

struct CalibrationWorkflowMeta {
    wf_id: &'static str,
    single_title: &'static str,
    done_label: &'static str,
    running_verb: &'static str,
    default_requires_confirm: bool,
    result_panel: Option<&'static str>,
}

fn calibration_workflow_meta(case_id: &str) -> Option<CalibrationWorkflowMeta> {
    match case_id {
        "cal_encoder" => Some(CalibrationWorkflowMeta {
            wf_id: "encoder_joint",
            single_title: "编码器校准",
            done_label: "已校准",
            running_verb: "校准中",
            default_requires_confirm: false,
            result_panel: None,
        }),
        "cal_electrical_zero" => Some(CalibrationWorkflowMeta {
            wf_id: "electrical_zero",
            single_title: "零位校准",
            done_label: "已校准",
            running_verb: "校准中",
            default_requires_confirm: true,
            result_panel: None,
        }),
        "cal_friction_id" => Some(CalibrationWorkflowMeta {
            wf_id: "friction_id",
            single_title: "摩擦与齿槽辨识",
            done_label: "已辨识",
            running_verb: "辨识中",
            default_requires_confirm: true,
            result_panel: Some("op::friction_result"),
        }),
        "cal_harmonic_reducer_torque_ripple" => Some(CalibrationWorkflowMeta {
            wf_id: "harmonic_reducer_torque_ripple",
            single_title: "谐波减速机力矩倍频辨识",
            done_label: "已辨识",
            running_verb: "辨识中",
            default_requires_confirm: true,
            result_panel: Some("op::harmonic_reducer_torque_ripple_result"),
        }),
        "cal_torque_zero" => Some(CalibrationWorkflowMeta {
            wf_id: "load_torque_zero",
            single_title: "零位校准",
            done_label: "已校准",
            running_verb: "校准中",
            default_requires_confirm: true,
            result_panel: Some("op::zero_result"),
        }),
        _ => None,
    }
}

#[derive(Clone, PartialEq)]
struct CalibrationStripSnapshot {
    connected: bool,
    phase: String,
    active_var: String,
    pct: u32,
    has_result: bool,
    requires_confirm: bool,
    variants: Vec<(String, String, bool)>,
    live_metric: Option<String>,
    committed_metric: Option<String>,
}

fn render_calibration_strip(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case_id: &str,
) -> AnyElement {
    let Some(meta) = calibration_workflow_meta(case_id) else {
        return view().into_element();
    };
    let case_id_owned = case_id.to_owned();
    let wf_id = meta.wf_id;
    let single_title = meta.single_title;
    let done_label = meta.done_label;
    let running_verb = meta.running_verb;
    let default_confirm = meta.default_requires_confirm;
    let result_panel = meta.result_panel;

    let link_fast = ctx.link_fast;
    let link_full = ctx.link_full;
    let cid_memo = case_id_owned.clone();
    let wf_memo = computed(move || {
        let zero_rad = if wf_id == "electrical_zero" {
            link_full.with(|full| {
                full["electricalZeroRad"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .map(|v| format!("{v:.5} rad"))
            })
        } else {
            None
        };
        link_fast.with(|fast| {
            let connected = fast["connected"] == true;
            let wf = fast["workflows"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["id"] == wf_id));

            let fallback_variants = |wf_cal: bool| -> Vec<(String, String, bool)> {
                match cid_memo.as_str() {
                    "cal_encoder" => ENCODER_VARIANTS
                        .iter()
                        .map(|&(id, lbl)| (id.to_owned(), lbl.to_owned(), wf_cal && id == "all"))
                        .collect(),
                    "cal_friction_id" => FRICTION_VARIANTS
                        .iter()
                        .map(|&(id, lbl)| (id.to_owned(), lbl.to_owned(), wf_cal && id == "all"))
                        .collect(),
                    _ => vec![(String::new(), single_title.to_owned(), wf_cal)],
                }
            };

            let Some(w) = wf else {
                return CalibrationStripSnapshot {
                    connected,
                    phase: String::from("idle"),
                    active_var: String::new(),
                    pct: 0,
                    has_result: false,
                    requires_confirm: default_confirm,
                    variants: fallback_variants(false),
                    live_metric: None,
                    committed_metric: None,
                };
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
            let has_result = wf_cal || w["hasResult"] == true;
            let requires_confirm = w["requiresConfirm"].as_bool().unwrap_or(default_confirm);

            let live_variants: Vec<(String, String, bool)> = w["variants"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            let id = v["id"].as_str()?.to_owned();
                            let lbl = v["label"].as_str().unwrap_or(&id).to_owned();
                            let cal = v["calibrated"].as_bool().unwrap_or(false)
                                || (wf_cal && id == "all");
                            Some((id, lbl, cal))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let variants = if !live_variants.is_empty() {
                live_variants
            } else if cid_memo == "cal_encoder" {
                fallback_variants(wf_cal)
            } else {
                vec![(String::new(), single_title.to_owned(), wf_cal)]
            };

            let live_metric = match wf_id {
                "electrical_zero" => w["scatterCount"]
                    .as_u64()
                    .filter(|&n| n > 0)
                    .map(|n| format!("散点 {n}")),
                "harmonic_reducer_torque_ripple" => fast["txpdoValues"]["load_torque_nm"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .map(|v| format!("力矩 {v:.3} N·m")),
                "load_torque_zero" => fast["txpdoValues"]["load_torque_nm"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .map(|v| format!("负载力矩 {v:.3} N·m")),
                _ => None,
            };

            CalibrationStripSnapshot {
                connected,
                phase,
                active_var,
                pct,
                has_result,
                requires_confirm,
                variants,
                live_metric,
                committed_metric: zero_rad,
            }
        })
    });

    let c_strip = ctx.clone();
    dynamic(move || {
        let snap = wf_memo.get();
        let multi = snap.variants.len() > 1;
        let selected_var = match case_id_owned.as_str() {
            "cal_encoder" => state.encoder_variant.get(),
            "cal_friction_id" => state.friction_variant.get(),
            _ => String::new(),
        };
        let effective_selected = if !multi {
            snap.variants
                .first()
                .map(|(id, _, _)| id.clone())
                .unwrap_or_default()
        } else if snap.variants.iter().any(|(id, _, _)| id == &selected_var) {
            selected_var
        } else {
            snap.variants
                .first()
                .map(|(id, _, _)| id.clone())
                .unwrap_or_default()
        };

        let wf_running = snap.phase == "running";
        let wf_pending = snap.phase == "pending_confirm";
        let wf_busy = wf_running || wf_pending;
        let min_card_w = if snap.variants.len() > 3 {
            px(136.0)
        } else {
            px(164.0)
        };

        let mut row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_shrink_0()
            .w_full()
            .gap_2();

        for (vid, label, is_cal) in &snap.variants {
            let is_selected = !multi || effective_selected == *vid;
            let matches_active =
                !multi || snap.active_var == *vid || (snap.active_var.is_empty() && vid == "all");
            let this_running = wf_running && matches_active;
            let this_pending = wf_pending && matches_active;

            let summary = if this_pending {
                match snap.live_metric.as_deref() {
                    Some(m) => format!("等待确认 · {m}"),
                    None => "等待确认...".into(),
                }
            } else if this_running {
                let base = if snap.pct > 0 {
                    format!("{running_verb} {}%...", snap.pct)
                } else {
                    format!("正在{running_verb}...")
                };
                match snap.live_metric.as_deref() {
                    Some(m) => format!("{base} · {m}"),
                    None => base,
                }
            } else if *is_cal {
                match snap.committed_metric.as_deref() {
                    Some(m) if !multi => format!("{done_label} · {m}"),
                    _ => done_label.into(),
                }
            } else {
                match snap.live_metric.as_deref() {
                    Some(m) if !multi && snap.connected => format!("待测 · {m}"),
                    _ => "待测".into(),
                }
            };

            let badge = if this_pending {
                status_badge("待确认", "warning")
            } else if this_running {
                case_status_badge(CaseStatus::Running)
            } else if *is_cal {
                workflow_done_badge(done_label)
            } else {
                case_status_badge(CaseStatus::Pending)
            };

            let show_result_btn = result_panel.is_some()
                && snap.connected
                && (this_pending || (!wf_busy && (*is_cal || (!multi && snap.has_result))));

            let mut actions = view()
                .flex()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap_1p5();

            if show_result_btn && let Some(panel_id) = result_panel {
                let c_view = c_strip.clone();
                actions = actions.child(action_btn(
                    "查看",
                    None,
                    BtnTone::Outline,
                    false,
                    move || {
                        state.open_dock(&c_view, panel_id);
                    },
                ));
            }

            if this_pending && snap.requires_confirm {
                let c_ok = c_strip.clone();
                let c_no = c_strip.clone();
                let cid_ok = case_id_owned.clone();
                let cid_no = case_id_owned.clone();
                actions = actions
                    .child(action_btn(
                        "确认写入",
                        Some("check"),
                        BtnTone::Primary,
                        !snap.connected,
                        move || state.confirm_calibration_workflow(&c_ok, &cid_ok, wf_id),
                    ))
                    .child(action_btn(
                        "放弃",
                        Some("x"),
                        BtnTone::Danger,
                        !snap.connected,
                        move || state.discard_calibration_workflow(&c_no, &cid_no, wf_id),
                    ));
            } else if this_running || this_pending {
                let c_stop = c_strip.clone();
                let cid_stop = case_id_owned.clone();
                actions = actions.child(action_btn(
                    "停止",
                    None,
                    BtnTone::Danger,
                    false,
                    move || {
                        state.discard_calibration_workflow(&c_stop, &cid_stop, wf_id);
                    },
                ));
            } else {
                let btn_label = if *is_cal { "重测" } else { "测试" };
                let btn_tone = if is_selected {
                    BtnTone::Primary
                } else {
                    BtnTone::Outline
                };
                let c_run = c_strip.clone();
                let cid_run = case_id_owned.clone();
                let vid_run = vid.clone();
                actions = actions.child(action_btn_fixed(
                    estimate_action_btn_width(&["测试", "停止", "重测"], false, false),
                    btn_label,
                    None,
                    btn_tone,
                    wf_busy,
                    move || {
                        let v_arg = (!vid_run.is_empty()).then_some(vid_run.as_str());
                        state.start_calibration_workflow(&c_run, &cid_run, v_arg);
                    },
                ));
            }

            let cid_sel_hdr = case_id_owned.clone();
            let cid_sel_sum = case_id_owned.clone();
            let vid_hdr = vid.clone();
            let vid_sum = vid.clone();
            let select_variant = move |cid: &str, vid: &str| match cid {
                "cal_encoder" => state.encoder_variant.set(vid.to_owned()),
                "cal_friction_id" => state.friction_variant.set(vid.to_owned()),
                _ => {}
            };

            let card = view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(min_card_w)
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
                        .when(multi, |v| {
                            v.cursor(Cursor::Pointer).on_press(move || {
                                select_variant(&cid_sel_hdr, &vid_hdr);
                            })
                        })
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .min_w(px(0.0))
                                .child(
                                    text(label.clone())
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .when(*is_cal, |v| {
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
                                .when(multi, |v| {
                                    v.cursor(Cursor::Pointer).on_press(move || {
                                        select_variant(&cid_sel_sum, &vid_sum);
                                    })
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
                        .child(actions),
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
        body = body.child(empty_state_compact("clipboard-check", "暂无测试记录"));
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
                    format!("{:.2} s", entry.seconds)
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
        "board_mcu_clock" => {
            if let Some(uid) = m["mcuUid"].as_str().filter(|s| !s.is_empty()) {
                out.push(("芯片 UID", uid.to_owned(), ""));
            } else if let Some(sn) = m["deviceSn"].as_str().filter(|s| !s.is_empty()) {
                out.push(("设备 SN", sn.to_owned(), ""));
            }
            if let Some(d) = m["clockDriftPct"].as_f64() {
                out.push(("时钟偏差", format!("{d:.2}"), "%"));
            }
            if let Some(seq) = m["sequenceDelta"].as_u64() {
                out.push(("刷新帧数", format!("+{seq}"), "帧"));
            }
        }
        "board_current_sampling" => {
            if let Some(v) = m["iqMeanA"].as_f64() {
                out.push(("Iq 零偏", format!("{v:+.4}"), "A"));
            }
            if let Some(v) = m["iqRmsA"].as_f64() {
                out.push(("Iq RMS", format!("{v:.4}"), "A"));
            }
            if let Some(v) = m["iqPpA"].as_f64() {
                out.push(("Iq 峰峰值", format!("{v:.3}"), "A"));
            }
            if let Some(v) = m["idRmsA"].as_f64().filter(|x| *x > 0.0) {
                out.push(("Id RMS", format!("{v:.4}"), "A"));
            }
        }
        "board_voltage_sampling" => {
            if let Some(v) = m["busVoltageMeanV"].as_f64() {
                out.push(("母线均值", format!("{v:.2}"), "V"));
            }
            if let Some(v) = m["busVoltageRippleV"].as_f64() {
                out.push(("母线纹波 Vpp", format!("{v:.3}"), "V"));
            }
        }
        "board_temp_sampling" => {
            if let Some(t) = m["inverterTempMeanC"].as_f64() {
                out.push(("驱动板温度", format!("{t:.1}"), "°C"));
            }
            if let Some(s) = m["inverterTempSpanC"].as_f64() {
                out.push(("温度波动", format!("{s:.2}"), "°C"));
            }
        }
        "board_pwm_gate" => {
            if let Some(sw) = m["statuswordEnabled"].as_u64() {
                out.push(("解锁状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(sw) = m["statuswordDisabled"].as_u64() {
                out.push(("封锁状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(iq) = m["disabledCurrentRmsA"].as_f64() {
                out.push(("关断 Iq RMS", format!("{iq:.3}"), "A"));
            }
        }
        "act_motor_ntc" => {
            if let Some(t) = m["motorTempMeanC"].as_f64() {
                out.push(("电机温度", format!("{t:.1}"), "°C"));
            }
            if let Some(s) = m["motorTempSpanC"].as_f64() {
                out.push(("温度波动", format!("{s:.2}"), "°C"));
            }
        }
        "act_motor_encoder" => {
            if let Some(j) = m["motorPosJitterRad"].as_f64() {
                out.push(("电机轴抖动", format!("{j:.5}"), "rad"));
            }
        }
        "act_output_encoder" => {
            if let Some(j) = m["outputPosJitterRad"].as_f64() {
                out.push(("输出轴抖动", format!("{j:.5}"), "rad"));
            }
        }
        "act_reducer_kinematics" => {
            if let Some(r) = m["measuredRatio"].as_f64() {
                out.push(("实测传动比", format!("{r:.2}"), ""));
            }
            if let Some(r) = m["expectedRatio"].as_f64() {
                out.push(("工程传动比", format!("{r:.2}"), ""));
            }
            if let Some(d) = m["deltaOutputRad"].as_f64() {
                out.push(("输出位移", format!("{d:+.3}"), "rad"));
            }
        }
        "act_torque_sensor" => {
            if let Some(v) = m["loadTorqueMeanNm"].as_f64() {
                out.push(("静止均值", format!("{v:+.4}"), "N·m"));
            }
            if let Some(j) = m["loadTorqueJitterNm"].as_f64() {
                out.push(("静止抖动", format!("{j:.4}"), "N·m"));
            }
        }
        "cur_id_tracking" => {
            if let Some(v) = m["positiveMeanIdA"].as_f64() {
                out.push(("正向 Id", format!("{v:+.3}"), "A"));
            }
            if let Some(v) = m["negativeMeanIdA"].as_f64() {
                out.push(("反向 Id", format!("{v:+.3}"), "A"));
            }
            if let Some(v) = m["disabledIdRmsA"].as_f64() {
                out.push(("失能 Id RMS", format!("{v:.3}"), "A"));
            }
        }
        "cur_iq_tracking" => {
            if let Some(v) = m["positiveMeanIqA"].as_f64() {
                out.push(("正向 Iq", format!("{v:+.3}"), "A"));
            }
            if let Some(v) = m["negativeMeanIqA"].as_f64() {
                out.push(("反向 Iq", format!("{v:+.3}"), "A"));
            }
            if let Some(v) = m["peakIqA"].as_f64() {
                out.push(("峰值 Iq", format!("{v:.2}"), "A"));
            }
        }
        "cur_dq_decoupling" => {
            if let Some(v) = m["idCrosstalkRmsA"].as_f64() {
                out.push(("正交 Id 串扰", format!("{v:.4}"), "A"));
            }
            if let Some(v) = m["iqExcitationRmsA"].as_f64() {
                out.push(("激励 Iq RMS", format!("{v:.3}"), "A"));
            }
        }
        "ctrl_velocity_source" => {
            if let Some(v) = m["velocityRmsRadS"].as_f64() {
                out.push(("静止速度 RMS", format!("{v:.4}"), "rad/s"));
            }
            if let Some(v) = m["velocityPeakRadS"].as_f64() {
                out.push(("峰值底噪", format!("{v:.4}"), "rad/s"));
            }
        }
        "ctrl_position_loop" | "ctrl_pd_loop" | "state_mode_pp" | "state_mode_csp"
        | "state_mode_pd" => {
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
        "ctrl_torque_loop" => {
            if let Some(v) = m["commandTorqueNm"].as_f64() {
                out.push(("指令力矩", format!("{v:.2}"), "N·m"));
            }
            if let Some(v) = m["measuredTorqueMeanNm"].as_f64() {
                out.push(("反馈力矩", format!("{v:+.3}"), "N·m"));
            }
            if let Some(v) = m["meanIqA"].as_f64() {
                out.push(("平均 Iq", format!("{v:+.3}"), "A"));
            }
        }
        "mod_svpwm_sectors" => {
            if let Some(v) = m["electricalRadians"].as_f64() {
                out.push(("扫掠电角", format!("{v:.1}"), "rad"));
            }
            if let Some(n) = m["sectorsTraversed"].as_u64() {
                out.push(("跨越扇区", format!("{n}"), "步"));
            }
            if let Some(v) = m["steadyIqPpA"].as_f64() {
                out.push(("Iq 峰峰值", format!("{v:.3}"), "A"));
            }
        }
        "flt_temp_lowpass" => {
            if let Some(v) = m["inverterSpanC"].as_f64() {
                out.push(("板温波动", format!("{v:.2}"), "°C"));
            }
            if let Some(v) = m["motorSpanC"].as_f64() {
                out.push(("机温波动", format!("{v:.2}"), "°C"));
            }
        }
        "flt_torque_lowpass" => {
            if let Some(v) = m["meanNm"].as_f64() {
                out.push(("滤波均值", format!("{v:+.4}"), "N·m"));
            }
            if let Some(v) = m["spanNm"].as_f64() {
                out.push(("滤波峰峰值", format!("{v:.4}"), "N·m"));
            }
        }
        "sched_foc_isr_timing" => {
            if let Some(v) = m["peakBudgetPct"].as_f64().filter(|x| *x > 0.0) {
                out.push(("峰值预算占比", format!("{v:.1}"), "%"));
            }
            if let Some(n) = m["overruns"].as_u64() {
                out.push(("超时次数", format!("{n}"), ""));
            }
            if let Some(n) = m["calls"].as_u64().filter(|x| *x > 0) {
                out.push(("统计周期", format!("{n}"), "拍"));
            }
        }
        "sched_periodic_tasks" => {
            if let Some(v) = m["backgroundBusyPct"].as_f64() {
                out.push(("后台负载", format!("{v:.1}"), "%"));
            }
            if let Some(n) = m["activeBackgroundTasks"].as_u64().filter(|x| *x > 0) {
                out.push(("周期任务", format!("{n}"), "项"));
            }
            if let Some(n) = m["backgroundSkippedDelta"].as_u64() {
                out.push(("调度跳帧", format!("{n}"), ""));
            }
        }
        "state_cia402_fsm" => {
            if let Some(sw) = m["statuswordIdle"].as_u64() {
                out.push(("就绪状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(sw) = m["statuswordEnabled"].as_u64() {
                out.push(("使能状态字", format!("0x{sw:04X}"), ""));
            }
            if let Some(iq) = m["disabledCurrentRms"].as_f64() {
                out.push(("失能 Iq RMS", format!("{iq:.3}"), "A"));
            }
        }
        "state_mode_switch_guard" => {
            if let Some(v) = m["latchedPosRad"].as_f64() {
                out.push(("热切锁存点", format!("{v:+.3}"), "rad"));
            }
            if let Some(v) = m["maxSwitchJumpRad"].as_f64() {
                out.push(("最大跳变", format!("{v:.5}"), "rad"));
            }
        }
        "state_mode_pv" => {
            if let Some(v) = m["commandRadS"].as_f64() {
                out.push(("指令速度", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["meanVelocityRadS"].as_f64() {
                out.push(("实测均速", format!("{v:+.3}"), "rad/s"));
            }
            if let Some(v) = m["peakCurrentA"].as_f64() {
                out.push(("峰值电流", format!("{v:.2}"), "A"));
            }
        }
        "state_mode_pt" | "state_mode_cst" => {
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
        "ctrl_velocity_loop" | "state_mode_csv" => {
            if let Some(v) = m["zeroVelocityRms"].as_f64() {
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
        "comm_pdo_link" => {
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
        "comm_sdo_fast" | "comm_sdo_defense" => {
            if let Some(tr) = m["transport"].as_str() {
                out.push(("传输通道", transport_label(tr).to_owned(), ""));
            }
            if let Some(n) = m["entryCount"].as_u64() {
                out.push(("SDO 参数数", format!("{n}"), ""));
            }
            if let (Some(tested), Some(writable)) =
                (m["testedCount"].as_u64(), m["writableCount"].as_u64())
            {
                out.push(("可写通过", format!("{tested}/{writable}"), "项"));
            } else if let Some(k) = m["probedKey"].as_str().or_else(|| m["key"].as_str()) {
                let idx = k
                    .strip_prefix("sdo.")
                    .map(|h| format!("0x{h}"))
                    .unwrap_or_else(|| k.to_owned());
                out.push(("抽检参数", idx, ""));
            }
            if m["outOfBoundsRejected"] == true {
                out.push(("越界拦截", "100%".into(), ""));
            } else if let Some(ro) = m["readonlyCount"].as_u64() {
                out.push(("只读核验", format!("{ro}"), "项"));
            }
        }
        "comm_watchdog_timeout" => {
            if let Some(v) = m["autoDisableLatencyMs"].as_f64() {
                out.push(("自动失能耗时", format!("{v:.0}"), "ms"));
            }
            if let Some(v) = m["pauseMs"].as_u64() {
                out.push(("断租窗口", format!("{v}"), "ms"));
            }
        }
        "comm_scope_stream" => {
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
        "fault_words_thresholds" => {
            if let Some(n) = m["faultWordsChecked"].as_u64() {
                out.push(("故障字核验", format!("{n}"), "组清零"));
            }
            if let Some(n) = m["protectionThresholdsChecked"].as_u64() {
                out.push(("保护阈值", format!("{n}"), "项合法"));
            }
        }
        "build_factory_audit" => {
            if let Some(n) = m["writableChecked"].as_u64() {
                out.push(("已固化参数", format!("{n}"), "项"));
            }
            if let Some(n) = m["dirtyCount"].as_u64() {
                out.push(("未保存脏项", format!("{n}"), ""));
            }
        }
        "build_flash_reboot" => {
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
        "build_partitions_crc" => {
            if let Some(arr) = m["checkedRegions"].as_array() {
                out.push(("记录链分区", format!("{}", arr.len()), "区健康"));
            }
            if let Some(n) = m["totalCapacitySlots"].as_u64().filter(|x| *x > 0) {
                out.push(("总槽位容量", format!("{n}"), "槽"));
            }
            if let Some(n) = m["invalidSlots"].as_u64() {
                out.push(("CRC 损坏槽", format!("{n}"), ""));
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
        "direction_jog" => {
            btns.push(btn(
                "正转试转",
                Some("play"),
                BtnTone::Outline,
                "jog_forward",
            ));
            btns.push(btn(
                "反转试转",
                Some("play"),
                BtnTone::Outline,
                "jog_reverse",
            ));
            btns.push(btn(
                "停止失能",
                Some("power-off"),
                BtnTone::Danger,
                "disable",
            ));
        }
        "cal_cogging" => {
            btns.push(btn(
                "启动齿槽扫描",
                Some("play"),
                BtnTone::Outline,
                "cal_cogging_start",
            ));
            btns.push(btn(
                "确认写入",
                Some("check"),
                BtnTone::Primary,
                "cal_cogging_confirm",
            ));
            btns.push(btn(
                "放弃",
                Some("x"),
                BtnTone::Danger,
                "cal_cogging_discard",
            ));
        }
        "cal_output_zero" => {
            btns.push(btn(
                "执行输出轴标零",
                Some("target"),
                BtnTone::Primary,
                "cal_output_zero_exec",
            ));
        }
        "sysid" => {
            btns.push(btn(
                "打开系统辨识",
                Some("activity"),
                BtnTone::Outline,
                "open_sysid",
            ));
            btns.push(btn(
                "打开示波器",
                Some("activity"),
                BtnTone::Outline,
                "open_scope",
            ));
        }
        "state_mode_hm" => {
            btns.push(btn(
                "使能回零",
                Some("play"),
                BtnTone::Outline,
                "mode_hm_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "state_mode_asc" => {
            btns.push(btn(
                "使能制动 (ASC)",
                Some("shield"),
                BtnTone::Outline,
                "mode_asc_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
        }
        "power_cycle" => {
            btns.push(btn(
                "重连并核验回读",
                Some("refresh"),
                BtnTone::Primary,
                "power_cycle_verify",
            ));
        }
        "fault_board_protection" | "fault_actuator_protection" | "fault_control_protection" => {
            btns.push(btn(
                "使能",
                Some("power-off"),
                BtnTone::Primary,
                "fault_enable",
            ));
            btns.push(btn("失能", Some("power-off"), BtnTone::Danger, "disable"));
            btns.push(btn(
                "清除故障",
                Some("refresh"),
                BtnTone::Outline,
                "fault_clear",
            ));
        }
        "sound" => {
            btns.push(btn("示例曲", Some("music"), BtnTone::Outline, "midi_demo"));
            btns.push(btn(
                "播放 / 暂停",
                Some("play"),
                BtnTone::Outline,
                "midi_toggle",
            ));
            btns.push(btn("停止", Some("stop"), BtnTone::Danger, "midi_stop"));
        }
        "gravity" => {
            btns.push(btn(
                "采集基准",
                Some("target"),
                BtnTone::Outline,
                "gravity_capture",
            ));
            btns.push(btn(
                "重力面板",
                Some("sliders"),
                BtnTone::Outline,
                "open_gravity",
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

fn render_assist_live(
    ctx: &StudioCtx,
    state: HardwareTestState,
    assist: &str,
) -> Option<AnyElement> {
    let c_live = ctx.clone();
    match assist {
        "direction_jog" | "state_mode_hm" | "state_mode_asc" | "cal_output_zero" => Some(
            dynamic(move || {
                let tx = &c_live.link_fast.get()["txpdoValues"];
                let pos = fmt_opt(tx["output_position_rad"].as_f64(), 3, "rad");
                let vel = fmt_opt(tx["output_velocity_rad_s"].as_f64(), 3, "rad/s");
                let iq = fmt_opt(tx["iq_a"].as_f64(), 2, "A");
                text(format!("位置 {pos} · 转速 {vel} · Iq {iq}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "cal_cogging" => Some(
            dynamic(move || {
                let tx = &c_live.link_fast.get()["txpdoValues"];
                let mask = tx["completed_calibrations"].as_f64().unwrap_or(0.0) as u32;
                let vel = fmt_opt(tx["output_velocity_rad_s"].as_f64(), 2, "rad/s");
                text(format!("校准标志 0x{mask:02X} · 转速 {vel}"))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY)
                    .into_element()
            })
            .into_element(),
        ),
        "power_cycle" => Some(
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
        "fault_board_protection" | "fault_actuator_protection" | "fault_control_protection" => {
            Some(
                dynamic(move || {
                    let fast = c_live.link_fast.get();
                    let en = fast["enabled"] == true;
                    let sw = fast["txpdoValues"]["statusword"].as_f64().unwrap_or(0.0) as u64;
                    let fb = fast["txpdoValues"]["fault_bits"].as_f64().unwrap_or(0.0) as u64;
                    let ec = fast["txpdoValues"]["error_code"].as_f64().unwrap_or(0.0) as u64;
                    text(format!(
                        "{} · SW 0x{sw:04X} · Fault 0x{fb:08X} · Err 0x{ec:04X}",
                        if en { "ON " } else { "OFF" }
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
            )
        }
        "sound" => Some(
            dynamic(move || {
                let m = &c_live.link_fast.get()["sound"];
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

fn format_attachment_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn render_note_attachment_chip(
    state: HardwareTestState,
    case_id: &str,
    idx: usize,
    att: &NoteAttachment,
    editable: bool,
) -> AnyElement {
    let att_open = att.clone();
    let path_reveal = PathBuf::from(&att.path);
    let cid_del = case_id.to_owned();
    let size_txt = format_attachment_size(att.bytes);
    let thumb: AnyElement = match att.kind {
        NoteAttachmentKind::Image => {
            let src: SharedString = att.path.clone().into();
            view()
                .size(px(44.0))
                .flex_shrink_0()
                .rounded(px(6.0))
                .overflow_hidden()
                .bg(pal::MUTED_BG)
                .border_1()
                .border_color(pal::BORDER)
                .child(image(src).size_full().object_fit(ResizeMode::Cover))
                .into_element()
        }
        NoteAttachmentKind::Video => view()
            .size(px(44.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .bg(pal::ACCENT_BLUE_SOFT)
            .border_1()
            .border_color(pal::BORDER)
            .child(icon_svg("video", 18.0).text_color(pal::ACCENT_BLUE))
            .into_element(),
        NoteAttachmentKind::File => view()
            .size(px(44.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .child(icon_svg("file-text", 18.0).text_color(pal::TEXT_SECONDARY))
            .into_element(),
    };

    view()
        .flex()
        .flex_row()
        .items_center()
        .w(px(236.0))
        .flex_shrink_0()
        .p_1p5()
        .gap_2()
        .rounded(px(8.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::BORDER)
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(
            button()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .cursor(Cursor::Pointer)
                .on_press(move || state.open_note_attachment(&att_open))
                .child(thumb)
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_0p5()
                        .child(
                            text(att.file_name.clone())
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!("{} · {size_txt}", att.kind.label()))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_FAINT),
                        ),
                ),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap_0p5()
                .child(compact_icon_btn(
                    "folder",
                    "在文件夹中显示",
                    false,
                    move || {
                        capture::reveal_file(&path_reveal);
                    },
                ))
                .when(editable, |col| {
                    col.child(compact_icon_btn("x", "移除附件", false, move || {
                        state.remove_note_attachment(&cid_del, idx);
                    }))
                }),
        )
        .into_element()
}

fn render_note_attachment_preview(state: HardwareTestState, att: &NoteAttachment) -> AnyElement {
    let att_open = att.clone();
    let path_reveal = PathBuf::from(&att.path);
    let size_txt = format_attachment_size(att.bytes);
    match att.kind {
        NoteAttachmentKind::Image => {
            let src: SharedString = att.path.clone().into();
            view()
                .flex()
                .flex_col()
                .w(px(232.0))
                .flex_shrink_0()
                .rounded(px(9.0))
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .overflow_hidden()
                .child(
                    button()
                        .w_full()
                        .h(px(142.0))
                        .bg(pal::MUTED_BG)
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.open_note_attachment(&att_open))
                        .child(image(src).size_full().object_fit(ResizeMode::Contain)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1p5()
                        .gap_1p5()
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    text(att.file_name.clone())
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(
                                    text(size_txt)
                                        .app_class("tabular-nums")
                                        .text_size(px(11.0))
                                        .text_color(pal::TEXT_FAINT),
                                ),
                        )
                        .child(compact_icon_btn(
                            "folder",
                            "在文件夹中显示",
                            false,
                            move || capture::reveal_file(&path_reveal),
                        )),
                )
                .into_element()
        }
        NoteAttachmentKind::Video | NoteAttachmentKind::File => {
            let is_video = att.kind == NoteAttachmentKind::Video;
            view()
                .flex()
                .flex_row()
                .items_center()
                .w(px(232.0))
                .flex_shrink_0()
                .p_2()
                .gap_2()
                .rounded(px(9.0))
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .hover(|h| h.border_color(pal::BORDER_STRONG))
                .child(
                    button()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_2()
                        .cursor(Cursor::Pointer)
                        .on_press(move || state.open_note_attachment(&att_open))
                        .child(
                            view()
                                .size(px(40.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(if is_video {
                                    pal::ACCENT_BLUE_SOFT
                                } else {
                                    pal::MUTED_BG
                                })
                                .child(
                                    icon_svg(if is_video { "video" } else { "file-text" }, 18.0)
                                        .text_color(if is_video {
                                            pal::ACCENT_BLUE
                                        } else {
                                            pal::TEXT_SECONDARY
                                        }),
                                ),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap_0p5()
                                .child(
                                    text(att.file_name.clone())
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(
                                    text(format!(
                                        "{} · {size_txt}",
                                        if is_video {
                                            "点击播放视频"
                                        } else {
                                            "点击打开文件"
                                        }
                                    ))
                                    .app_class("tabular-nums")
                                    .text_size(px(11.0))
                                    .text_color(pal::TEXT_FAINT),
                                ),
                        ),
                )
                .child(compact_icon_btn(
                    "folder",
                    "在文件夹中显示",
                    false,
                    move || {
                        capture::reveal_file(&path_reveal);
                    },
                ))
                .into_element()
        }
    }
}

fn render_note_card(
    ctx: &StudioCtx,
    state: HardwareTestState,
    case: &TestCaseSpec,
    stacked: bool,
) -> AnyElement {
    let initial_note = state
        .current_records_untracked()
        .get(&case.id)
        .map(|r| r.note.clone())
        .unwrap_or_default();
    let draft = signal(initial_note.clone());
    let committed = Rc::new(RefCell::new(initial_note));
    let dragging = signal(false);
    let case_id = case.id.clone();
    let cid_att = case_id.clone();
    let attachments_memo = computed(move || {
        state
            .current_records()
            .get(&cid_att)
            .map(|r| r.attachments.clone())
            .unwrap_or_default()
    });
    let id_blur = case_id.clone();
    let id_tab = case_id.clone();
    let id_pick = case_id.clone();
    let id_drop = case_id.clone();
    let id_paste_input = case_id.clone();
    let id_edit_strip = case_id;
    let c_blur = Rc::clone(&committed);
    let c_tab = Rc::clone(&committed);
    let c_pick = ctx.clone();
    let c_drop = ctx.clone();
    let c_paste_input = ctx.clone();

    view()
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .when(!stacked, |v| v.flex_1().min_h(px(0.0)))
        .when(stacked, |v| v.flex_shrink_0().h(px(360.0)))
        .rounded(px(12.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(move || {
            if dragging.get() {
                pal::brand_ink()
            } else {
                pal::control_border()
            }
        })
        .app_class("shadow-2xs")
        .overflow_hidden()
        .on_file_drag_enter(move || dragging.set(true))
        .on_file_drag_leave(move || dragging.set(false))
        .on_file_drop(move |ev: &FileDropEvent| {
            dragging.set(false);
            state.drop_note_attachments(&c_drop, id_drop.clone(), ev);
        })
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
                .gap_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            text("备注")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(dynamic(move || {
                            let n = attachments_memo.get().len();
                            if n == 0 {
                                return view().into_element();
                            }
                            text(format!("· {n} 个附件"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(compact_btn_with_icon(
                            "添加附件",
                            Some("paperclip"),
                            false,
                            move || state.pick_note_attachments(&c_pick, id_pick.clone()),
                        ))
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
                ),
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
                        let atts = attachments_memo.get();
                        if content.trim().is_empty() && atts.is_empty() {
                            return empty_state("file-text", "暂无内容");
                        }
                        let mut preview_col = view().flex().flex_col().w_full().p_5().gap_4();
                        if !content.trim().is_empty() {
                            let md = content.clone();
                            preview_col = preview_col.child(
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
                            );
                        }
                        if !atts.is_empty() {
                            let mut gallery =
                                view().flex().flex_row().flex_wrap().w_full().gap_2p5();
                            for att in &atts {
                                gallery = gallery.child(render_note_attachment_preview(state, att));
                            }
                            preview_col = preview_col.child(gallery);
                        }
                        return scroll()
                            .flex_1()
                            .size_full()
                            .min_h(px(0.0))
                            .child(preview_col)
                            .into_element();
                    }

                    let id_b = id_blur.clone();
                    let cb = Rc::clone(&c_blur);
                    let id_p = id_paste_input.clone();
                    let c_p = c_paste_input.clone();
                    let id_strip = id_edit_strip.clone();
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
                                .w_full()
                                .min_h(px(0.0))
                                .p_3()
                                .text_sm()
                                .line_height(px(22.0))
                                .text_color(pal::TEXT_PRIMARY)
                                .bg(AdaptiveColor::TRANSPARENT)
                                .placeholder("输入备注, 支持粘贴或拖拽附件")
                                .on_paste(move |ev: &PasteEvent| {
                                    state.paste_note_attachments(&c_p, id_p.clone(), ev);
                                })
                                .on_blur(move || {
                                    let next = draft.get_untracked();
                                    if *cb.borrow() != next {
                                        *cb.borrow_mut() = next.clone();
                                        state.set_note(&id_b, next);
                                    }
                                }),
                        )
                        .child(dynamic(move || {
                            let atts = attachments_memo.get();
                            if atts.is_empty() {
                                return view().into_element();
                            }
                            let mut row = view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_2();
                            for (idx, att) in atts.iter().enumerate() {
                                row = row.child(render_note_attachment_chip(
                                    state, &id_strip, idx, att, true,
                                ));
                            }
                            view()
                                .w_full()
                                .flex_shrink_0()
                                .bg(pal::card_subtle())
                                .border_t_1()
                                .border_color(pal::BORDER)
                                .child(scroll().horizontal().w_full().child(row))
                                .into_element()
                        }))
                        .into_element()
                })),
        )
        .child(dynamic(move || {
            if !dragging.get() {
                return view().into_element();
            }
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(pal::brand_soft().opacity(0.88))
                .child(
                    view()
                        .px_4()
                        .py_2()
                        .rounded(px(8.0))
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::brand_border())
                        .child(
                            text("松开鼠标添加到备注附件 (支持图片 / 视频 / 文件)")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::brand_ink()),
                        ),
                )
                .into_element()
        }))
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
