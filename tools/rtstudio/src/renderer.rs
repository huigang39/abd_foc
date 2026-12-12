use crate::{
    canvas_plot::{
        FocTimingViewport, foc_timing_plot_x_bounds, paint_foc_timing_canvas, paint_lcd_pdo_row,
        paint_oscilloscope_canvas, paint_waveform_preview_canvas, scope_plot_x_bounds,
    },
    data_bind::{DataContext, value_to_plain_str},
    format::{format_enum_or_value, format_range_bounds, format_si_scaled, format_smart_num},
    state::{StudioCtx, persist_dock_layouts},
    svg_canvas::ChartHoverReadout,
    theme::{animated_tab_icon, dark, icon_svg, pal},
    widgets::{
        BtnTone, action_btn, compact_btn, dropdown_select, enable_select, field_cell, kpi_tile,
        live_search_box, multi_chip_selector, num_input_box, parse_hex_rgb, render_proportion_bar,
        section_card, section_card_stateful, status_badge, tabs_bar_reactive, text_input_box,
        underline_tabs_bar_reactive, value_slider_box,
    },
};
use nsh_base::{
    button,
    dock::{
        DockAreaApi, DockAreaLayout, DockDropIndicator, DockPanel, DockPanelOptions,
        DockPlacement, DockTab, dock_area,
    },
    tab, tabs,
};
use nsh_core::{
    element::{ClaimRequest, ResponderEvent, TouchClaim, canvas, scroll},
    geometry::Axis,
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

fn parse_btn_tone(s: Option<&str>) -> BtnTone {
    match s.unwrap_or("outline") {
        "primary" => BtnTone::Primary,
        "danger" => BtnTone::Danger,
        "subtle" => BtnTone::Subtle,
        "ghost" => BtnTone::Ghost,
        _ => BtnTone::Outline,
    }
}

/// Evaluates `f(&DataContext)` while subscribing ONLY to the reactive signals touched by `paths_hint`
/// (or to `code_state` + `ui_state` + `link_full` for structural blocks so 16 Hz telemetry doesn't rebuild inputs!).
fn with_tracked_data<R>(
    ctx: &StudioCtx,
    track_fast_link: bool,
    track_scope: bool,
    f: impl FnOnce(&DataContext<'_>) -> R,
) -> R {
    let wb = ctx.workbench.get();
    let code = ctx.code_state.get();
    let lf = ctx.link_full.get();
    let lfast = if track_fast_link {
        ctx.link_fast.get()
    } else {
        ctx.link_fast.get_untracked()
    };
    let sc = if track_scope {
        ctx.scope_frame.get()
    } else {
        ctx.scope_frame.get_untracked()
    };
    let ui = ctx.ui_state.get();
    let dc = DataContext {
        code: &code,
        link_full: &lf,
        link_fast: &lfast,
        scope: &sc,
        ui: &ui,
        aliases: &wb["aliases"],
    };
    f(&dc)
}

fn path_needs_fast_link(path: &str) -> bool {
    path.starts_with("$link/connected")
        || path.starts_with("$link/transport")
        || path.starts_with("$link/statusSummary")
        || path.starts_with("$link/txpdoValues")
        || path.starts_with("$link/rxpdoValues")
        || path.starts_with("$link/effectiveMode")
        || path.starts_with("$link/workflows")
        || path.starts_with("$link/logs")
}

// ===========================================================================
// Workspace Dispatch (`sidebar_pages` vs `dock_area`)
// ===========================================================================
pub fn render_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    match ws_spec["kind"].as_str().unwrap_or("sidebar_pages") {
        "dock_area" => render_dock_workspace(ctx, ws_spec),
        _ => render_sidebar_pages_workspace(ctx, ws_spec),
    }
}

fn render_sidebar_pages_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("configure").to_owned();
    let sidebar_w = ws_spec["sidebarWidth"].as_f64().unwrap_or(188.0) as f32;
    let sidebar_title = ws_spec["sidebarTitle"]
        .as_str()
        .unwrap_or("配置目录")
        .to_owned();
    let groups = ws_spec["groups"].as_array().cloned().unwrap_or_default();
    let pages = ws_spec["pages"].as_array().cloned().unwrap_or_default();

    let c_hdr = ctx.clone();
    let ws_hdr = ws_id.clone();
    let pages_hdr = pages.clone();
    let groups_hdr = groups.clone();
    let c_nav = ctx.clone();
    let ws_nav = ws_id.clone();
    let c_page = ctx.clone();
    let ws_page = ws_id;

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .rounded_lg()
        .bg(pal::APP_BG)
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        // Top 40px Page Header Bar (matching original `abd_foc` configuration_panel header)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(40.0))
                .px_3p5()
                .flex_shrink_0()
                .bg(pal::CARD_BG)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(dynamic(move || {
                    let active_map = c_hdr.active_pages.get();
                    let cur_id = active_map
                        .get(&ws_hdr)
                        .map(String::as_str)
                        .unwrap_or("overview");
                    let page_spec = pages_hdr
                        .iter()
                        .find(|p| p["id"].as_str() == Some(cur_id))
                        .or_else(|| pages_hdr.first());
                    let nav_item = groups_hdr
                        .iter()
                        .filter_map(|g| g["items"].as_array())
                        .flatten()
                        .find(|it| it["id"].as_str() == Some(cur_id));
                    let p_title = page_spec
                        .and_then(|p| p["title"].as_str())
                        .or_else(|| nav_item.and_then(|it| it["title"].as_str()))
                        .unwrap_or(cur_id)
                        .to_owned();
                    let p_icon = page_spec
                        .and_then(|p| p["icon"].as_str())
                        .or_else(|| nav_item.and_then(|it| it["icon"].as_str()))
                        .unwrap_or(cur_id);
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(icon_svg(p_icon, 15.0).text_color(pal::TEXT_PRIMARY))
                        .child(
                            text(p_title)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .into_element()
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(
                    view()
                        .w(px(sidebar_w))
                        .h_full()
                        .flex_shrink_0()
                        .border_r_1()
                        .border_color(pal::SIDEBAR_BORDER)
                        .child({
                            let mut nav_tabs = tabs()
                                .orientation(Some(Axis::Vertical))
                                .relative()
                                .flex()
                                .flex_col()
                                .w_full()
                                .p_2p5()
                                .gap_0p5()
                                .indicator_class("inset-x-[10px] rounded-[7px] shadow-2xs")
                                .indicator_style(|s| {
                                    s.bg(pal::SIDEBAR_ACTIVE)
                                        .border_1()
                                        .border_color(pal::BORDER)
                                });

                            if !sidebar_title.is_empty() {
                                nav_tabs = nav_tabs.child(
                                    view().px_2().pt_0p5().pb_2().child(
                                        text(sidebar_title.clone())
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                                );
                            }

                            for grp in &groups {
                                let g_title = grp["title"].as_str().unwrap_or("");
                                let is_grouped = !g_title.is_empty();
                                if is_grouped {
                                    nav_tabs = nav_tabs.child(
                                        view().px_2().pt_3().pb_1().child(
                                            text(g_title.to_owned())
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(pal::TEXT_SECONDARY),
                                        ),
                                    );
                                }
                                if let Some(items) = grp["items"].as_array() {
                                    for it in items {
                                        let pid = it["id"].as_str().unwrap_or("").to_owned();
                                        let title =
                                            it["title"].as_str().unwrap_or(&pid).to_owned();
                                        let icon = it["icon"].as_str().unwrap_or(&pid).to_owned();
                                        let err_path = it["errorPath"].as_str().map(str::to_owned);

                                        let pages_sig = c_nav.active_pages;
                                        let ws_sel = ws_nav.clone();
                                        let p_sel = pid.clone();
                                        let is_selected = move || {
                                            pages_sig
                                                .get()
                                                .get(&ws_sel)
                                                .map(String::as_str)
                                                .unwrap_or("overview")
                                                == p_sel
                                        };
                                        let is_sel_hov = is_selected.clone();
                                        let is_sel_ico = is_selected.clone();
                                        let is_sel_txt = is_selected.clone();

                                        let c_click = c_nav.clone();
                                        let ws_c = ws_nav.clone();
                                        let p_c = pid;
                                        let c_err = c_nav.clone();

                                        nav_tabs = nav_tabs.child(
                                            tab()
                                                .selected(is_selected)
                                                .app_class(
                                                    "transition-transform duration-150 ease-out active:scale-[0.98]",
                                                )
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .w_full()
                                                .when(is_grouped, |b| b.pl_3p5().pr_2p5())
                                                .when(!is_grouped, |b| b.px_2p5())
                                                .py_1p5()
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
                                                .on_press(move || {
                                                    c_click.navigate_page(Some(&ws_c), &p_c);
                                                })
                                                .child(
                                                    view()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(animated_tab_icon(
                                                            &icon,
                                                            13.5,
                                                            is_sel_ico,
                                                        ))
                                                        .child(
                                                            text(title)
                                                                .app_class(
                                                                    "transition-colors duration-200 ease-out",
                                                                )
                                                                .text_xs()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(move || {
                                                                    if is_sel_txt() {
                                                                        pal::TEXT_PRIMARY
                                                                    } else {
                                                                        pal::TEXT_SECONDARY
                                                                    }
                                                                }),
                                                        ),
                                                )
                                                .when(err_path.is_some(), |r| {
                                                    let ep = err_path.unwrap_or_default();
                                                    r.child(dynamic(move || {
                                                        let err_cnt = with_tracked_data(
                                                            &c_err,
                                                            false,
                                                            false,
                                                            |dc| {
                                                                dc.resolve(&ep)
                                                                    .as_u64()
                                                                    .unwrap_or(0)
                                                            },
                                                        );
                                                        if err_cnt > 0 {
                                                            view()
                                                                .px_1p5()
                                                                .rounded_full()
                                                                .bg(pal::DANGER_SOFT)
                                                                .border_1()
                                                                .border_color(pal::DANGER_BORDER)
                                                                .child(
                                                                    text(err_cnt.to_string())
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        )
                                                                        .text_color(pal::DANGER),
                                                                )
                                                                .into_element()
                                                        } else {
                                                            view().into_element()
                                                        }
                                                    }))
                                                }),
                                        );
                                    }
                                }
                            }

                            scroll()
                                .w_full()
                                .h_full()
                                .bg(pal::SIDEBAR_BG)
                                .child(nav_tabs)
                                .into_element()
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .h_full()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(dynamic(move || {
                            let active_map = c_page.active_pages.get();
                            let cur_id = active_map
                                .get(&ws_page)
                                .cloned()
                                .unwrap_or_else(|| "overview".into());
                            let Some(page_spec) = pages
                                .iter()
                                .find(|p| p["id"].as_str() == Some(&cur_id))
                                .or_else(|| pages.first())
                            else {
                                return view().into_element();
                            };

                            let max_w = page_spec["maxWidth"].as_f64().unwrap_or(1080.0) as f32;
                            let blocks =
                                page_spec["blocks"].as_array().cloned().unwrap_or_default();
                            let mut col = view().flex().flex_col().w_full().gap_3p5();
                            for b in &blocks {
                                col = col.child(render_block(&c_page, b));
                            }

                            scroll()
                                .w_full()
                                .h_full()
                                .bg(pal::APP_BG)
                                .child(
                                    view()
                                        .flex()
                                        .flex_col()
                                        .w_full()
                                        .max_w(px(max_w))
                                        .p_4()
                                        .child(col),
                                )
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn render_dock_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("operate").to_owned();
    let panels = ws_spec["panels"].as_array().cloned().unwrap_or_default();

    let panel_opts: Vec<DockPanelOptions> = panels
        .iter()
        .filter_map(|p| {
            let pid = p["id"].as_str()?;
            let mut opt = DockPanelOptions::new(pid.to_owned());
            opt.closable = Some(p["closable"].as_bool().unwrap_or(true));
            opt.zoomable = Some(p["zoomable"].as_bool().unwrap_or(true));
            Some(opt)
        })
        .collect();

    let layouts_sig = ctx.dock_layouts;
    let ws_for_layout = ws_id.clone();
    let area_ref = ctx.dock_ref.clone();

    let panels_for_tab = panels.clone();
    let panels_for_tbar = panels.clone();
    let c_tab = ctx.clone();
    let c_tbar = ctx.clone();
    let ref_for_tab = area_ref.clone();
    let ref_for_tbar = area_ref.clone();
    let panels_for_drag = panels.clone();
    let panels_for_render = panels;
    let c_panel = ctx.clone();
    let ws_for_change = ws_id;

    let area = dock_area()
        .layout(move || {
            layouts_sig
                .get()
                .get(&ws_for_layout)
                .cloned()
                .unwrap_or_default()
        })
        .panels(panel_opts)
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
            let p_spec = panels_for_tab
                .iter()
                .find(|p| p["id"].as_str() == Some(pid_str));
            let title = p_spec
                .and_then(|p| p["title"].as_str())
                .unwrap_or(pid_str)
                .to_owned();
            let icon = p_spec
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview")
                .to_owned();
            let has_osc = p_spec
                .and_then(|p| p["blocks"].as_array())
                .is_some_and(|bs| bs.iter().any(|b| b["kind"].as_str() == Some("oscilloscope")));

            let is_active = tab.active;
            let closable = tab.closable;
            let pid_close = tab.panel.clone();
            let area_close = ref_for_tab.clone();

            let is_live = has_osc
                && c_tab.scope_frame.get()["paused"].as_bool() == Some(false)
                && c_tab.scope_frame.get()["sampleCount"].as_u64().unwrap_or(0) > 0;

            view()
                .flex()
                .flex_row()
                .items_center()
                .h(px(25.0))
                .px_2p5()
                .gap_1p5()
                .rounded(px(6.0))
                .bg(if is_active {
                    pal::CARD_BG
                } else {
                    pal::HOVER_CLEAR
                })
                .when(is_active, |s| {
                    s.border_1()
                        .border_color(pal::CONTROL_BORDER)
                        .app_class("shadow-2xs")
                })
                .hover(|h| {
                    if !is_active {
                        h.bg(pal::HOVER_WHISPER)
                    } else {
                        h
                    }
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
                .when(is_live, |r| {
                    r.child(view().size(px(6.0)).rounded_full().bg(pal::SUCCESS))
                })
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
                                    api.close_panel(pid_close.clone());
                                }
                            })
                            .child(icon_svg("close", 10.0).text_color(pal::TEXT_FAINT)),
                    )
                })
        })
        .render_toolbar(move |tab: &DockTab| {
            let pid_str = tab.panel.as_str();
            let group_id = tab.group;
            let zoomed = tab.zoomed;
            let area_z = ref_for_tbar.clone();
            let tbar_actions = panels_for_tbar
                .iter()
                .find(|p| p["id"].as_str() == Some(pid_str))
                .and_then(|p| p["toolbarActions"].as_array())
                .cloned()
                .unwrap_or_default();

            let mut bar = view()
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .gap_1()
                .pr_1();

            for act in tbar_actions {
                let lbl = act["label"].as_str().unwrap_or("").to_owned();
                let ico = act["icon"].as_str().map(str::to_owned);
                let on_click = act["onClick"].clone();
                let c_act = c_tbar.clone();
                bar = bar.child(
                    button()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .h(px(22.0))
                        .px_1p5()
                        .gap_1()
                        .rounded(px(4.0))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .on_press(move || {
                            c_act.execute_action(&on_click, Value::Null, None);
                        })
                        .when_some(ico, |b, ic| {
                            b.child(icon_svg(&ic, 11.0).text_color(pal::TEXT_MUTED))
                        })
                        .when(!lbl.is_empty(), |b| {
                            b.child(text(lbl).text_xs().text_color(pal::TEXT_MUTED))
                        }),
                );
            }

            bar.child(
                button()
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
                        icon_svg(if zoomed { "minimize" } else { "maximize" }, 11.5)
                            .text_color(pal::TEXT_FAINT),
                    ),
            )
        })
        .render_drag_preview(move |tab: &DockTab| {
            let pid_str = tab.panel.as_str();
            let p_spec = panels_for_drag
                .iter()
                .find(|p| p["id"].as_str() == Some(pid_str));
            let title = p_spec
                .and_then(|p| p["title"].as_str())
                .unwrap_or(pid_str)
                .to_owned();
            let icon = p_spec
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview");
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
                .child(icon_svg(icon, 13.0).text_color(pal::TEXT_PRIMARY))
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
        .render_empty(|_: &DockPlacement| {
            view()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .bg(pal::APP_BG)
                .child(
                    text("可从顶部「窗口」菜单打开需要显示的面板")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                )
        })
        .render_panel(move |panel: &DockPanel| {
            let pid = panel.id.as_str();
            let Some(p_spec) = panels_for_render
                .iter()
                .find(|p| p["id"].as_str() == Some(pid))
            else {
                return view().into_element();
            };
            render_dock_panel_body(&c_panel, p_spec)
        })
        .on_layout_change(move |next: &DockAreaLayout| {
            let mut map = layouts_sig.get_untracked();
            map.insert(ws_for_change.clone(), next.clone());
            persist_dock_layouts(&map);
            layouts_sig.set(map);
        })
        .component_ref(&area_ref)
        .flex_1()
        .size_full();

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .rounded_lg()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(area)
        .into_element()
}

fn render_dock_panel_body(ctx: &StudioCtx, p_spec: &Value) -> AnyElement {
    let layout_mode = p_spec["layout"].as_str().unwrap_or("scroll");
    let blocks = p_spec["blocks"].as_array().cloned().unwrap_or_default();

    if layout_mode == "fill" && blocks.len() == 1 {
        return render_block(ctx, &blocks[0]);
    }

    let mut stack = view().flex().flex_col().w_full().p_2p5().gap_2p5();
    for b in &blocks {
        stack = stack.child(render_block(ctx, b));
    }

    scroll()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(stack)
        .into_element()
}

// ===========================================================================
// Generic Declarative Block Renderer
// ===========================================================================
pub fn render_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    if !block["when"].is_null() {
        let cond = block["when"].clone();
        let mut stripped = block.clone();
        if let Some(obj) = stripped.as_object_mut() {
            obj.remove("when");
        }
        let needs_fast = cond["path"]
            .as_str()
            .is_some_and(path_needs_fast_link);
        let c_vis = ctx.clone();
        let is_visible = computed(move || {
            with_tracked_data(&c_vis, needs_fast, false, |dc| dc.eval_when(&cond))
        });
        let c = ctx.clone();
        return dynamic(move || {
            if is_visible.get() {
                render_block_unconditional(&c, &stripped)
            } else {
                view().into_element()
            }
        })
        .into_element();
    }
    render_block_unconditional(ctx, block)
}

fn render_block_unconditional(ctx: &StudioCtx, block: &Value) -> AnyElement {
    match block["kind"].as_str().unwrap_or("stack") {
        "card" => render_card_block(ctx, block),
        "grid" => render_grid_block(ctx, block),
        "row" => render_row_block(ctx, block),
        "stack" => render_stack_block(ctx, block),
        "kpi_grid" => render_kpi_grid_block(ctx, block),
        "env_checks_grid" => render_env_checks_grid_block(ctx, block),
        "segmented_tabs" => render_segmented_tabs_block(ctx, block),
        "field" => render_field_block(ctx, block),
        "dynamic_fields" => render_dynamic_fields_block(ctx, block),
        "catalog_module" => render_catalog_module_block(ctx, block),
        "nav_matrix" => render_nav_matrix_block(ctx, block),
        "validation_list" => render_validation_list_block(ctx, block),
        "proportion_bar" => render_proportion_bar_block(ctx, block),
        "status_banner" => render_status_banner_block(ctx, block),
        "action_row" => render_action_row_block(ctx, block),
        "status_control_box" => render_status_control_box_block(ctx, block),
        "data_table" => render_data_table_block(ctx, block),
        "searchable_table" => render_searchable_table_block(ctx, block),
        "pdo_table" => render_pdo_table_block(ctx, block),
        "sdo_table" => render_sdo_table_block(ctx, block),
        "workflow_list" => render_workflow_list_block(ctx, block),
        "log_table" => render_log_table_block(ctx, block),
        "stats_table" => render_stats_table_block(ctx, block),
        "waveform_preview" => render_waveform_preview_block(ctx, block),
        "foc_timing_diagram" => render_foc_timing_diagram_block(ctx, block),
        "oscilloscope" => render_oscilloscope_block(ctx),
        _ => view().into_element(),
    }
}

fn render_card_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let raw_title = block["title"].as_str().unwrap_or("").to_owned();
    let actions = block["headerActions"].as_array().cloned().unwrap_or_default();
    let badge_spec = block["headerBadge"].clone();
    let toggle_spec = block["enableToggle"].clone();
    let children = block["children"].as_array().cloned().unwrap_or_default();

    if toggle_spec.is_object() {
        let val_path = toggle_spec["valuePath"].as_str().unwrap_or("").to_owned();
        let true_val = if toggle_spec.get("trueValue").is_some() {
            toggle_spec["trueValue"].clone()
        } else {
            json!(true)
        };
        let false_val = if toggle_spec.get("falseValue").is_some() {
            toggle_spec["falseValue"].clone()
        } else {
            json!(false)
        };
        let on_chg = toggle_spec["onChange"].clone();
        let needs_fast = path_needs_fast_link(&val_path);
        let c = ctx.clone();

        return dynamic(move || {
            let (cur_val, title) = with_tracked_data(&c, needs_fast, false, |dc| {
                let cv = dc.resolve(&val_path);
                let t = if raw_title.contains("{{") {
                    dc.interpolate(&raw_title)
                } else {
                    raw_title.clone()
                };
                (cv, t)
            });
            let is_on = cur_val == true_val || cur_val.as_bool() == Some(true);
            let c_tog = c.clone();
            let act_cp = on_chg.clone();
            let tv = true_val.clone();
            let fv = false_val.clone();
            let hdr_right = Some(enable_select(is_on, 92.0, false, move |next| {
                let out_v = if next { tv.clone() } else { fv.clone() };
                c_tog.execute_action(&act_cp, out_v, None);
            }));

            let mut body = view().flex().flex_col().w_full().gap_3();
            for ch in &children {
                if is_on {
                    body = body.child(render_block(&c, ch));
                } else {
                    let locked_ch = mark_block_readonly(ch);
                    body = body.child(render_block(&c, &locked_ch));
                }
            }
            section_card_stateful(title, "", hdr_right, body.into_element(), is_on)
        })
        .into_element();
    }

    let header_right = if !actions.is_empty() {
        let mut r = view().flex().flex_row().items_center().gap_1p5();
        for a in actions {
            r = r.child(render_button_spec(ctx, &a));
        }
        Some(r.into_element())
    } else if badge_spec.is_object() {
        let c_b = ctx.clone();
        Some(
            dynamic(move || {
                with_tracked_data(&c_b, false, false, |dc| {
                    let cnt = badge_spec["countPath"]
                        .as_str()
                        .and_then(|p| dc.resolve(p).as_u64())
                        .unwrap_or(0);
                    if cnt == 0 {
                        let lbl = badge_spec["zeroLabel"].as_str().unwrap_or("0");
                        status_badge(lbl, "success")
                    } else {
                        let tpl = badge_spec["nonZeroTemplate"].as_str().unwrap_or("!");
                        status_badge(dc.interpolate(tpl), "danger")
                    }
                })
            })
            .into_element(),
        )
    } else {
        None
    };

    let mut body = view().flex().flex_col().w_full().gap_3();
    for ch in &children {
        body = body.child(render_block(ctx, ch));
    }

    let title = if raw_title.contains("{{") {
        ctx.with_data_untracked(|dc| dc.interpolate(&raw_title))
    } else {
        raw_title
    };

    section_card(title, "", header_right, body.into_element())
}

fn render_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut g = view().flex().flex_row().flex_wrap().w_full().gap_3();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            g = g.child(render_block(ctx, ch));
        }
    }
    g.into_element()
}

fn render_row_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut r = view().flex().flex_row().items_center().w_full().gap_2();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            r = r.child(render_block(ctx, ch));
        }
    }
    r.into_element()
}

fn render_stack_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut s = view().flex().flex_col().w_full().gap_3();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            s = s.child(render_block(ctx, ch));
        }
    }
    s.into_element()
}

fn render_button_spec(ctx: &StudioCtx, spec: &Value) -> AnyElement {
    let raw_lbl = spec["label"].as_str().unwrap_or("").to_owned();
    let icon = spec["icon"].as_str();
    let tone = parse_btn_tone(spec["tone"].as_str());
    let on_click = spec["onClick"].clone();
    let err_disable_path = spec["disableWhenErrorsPath"].as_str().map(str::to_owned);

    if let Some(ep) = err_disable_path {
        let c = ctx.clone();
        let ic = icon.map(str::to_owned);
        return dynamic(move || {
            let errs = with_tracked_data(&c, false, false, |dc| {
                dc.resolve(&ep).as_u64().unwrap_or(0)
            });
            let c_act = c.clone();
            let act_cp = on_click.clone();
            action_btn(
                raw_lbl.clone(),
                ic.as_deref(),
                tone,
                errs > 0,
                move || c_act.execute_action(&act_cp, Value::Null, None),
            )
        })
        .into_element();
    }

    let c = ctx.clone();
    action_btn(raw_lbl, icon, tone, false, move || {
        c.execute_action(&on_click, Value::Null, None);
    })
}

fn render_action_row_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut row = view().flex().flex_row().flex_wrap().items_center().gap_2();
    if let Some(btns) = block["buttons"].as_array() {
        for b in btns {
            row = row.child(render_button_spec(ctx, b));
        }
    }
    row.into_element()
}

fn render_env_checks_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items_path = block["itemsPath"]
        .as_str()
        .unwrap_or("$code/buildEnv/envChecks")
        .to_owned();
    let c = ctx.clone();

    dynamic(move || {
        let items = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&items_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
        for item in items {
            let name = item["name"].as_str().unwrap_or("").to_owned();
            let status = item["status"].as_str().unwrap_or("").to_owned();
            let ready = item["ready"].as_bool().unwrap_or(true);
            row = row.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .min_w(px(140.0))
                    .px_3()
                    .py_2p5()
                    .rounded_md()
                    .bg(pal::CARD_SUBTLE)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(name)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        text(status)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if ready { pal::SUCCESS } else { pal::WARNING }),
                    ),
            );
        }
        row.into_element()
    })
    .into_element()
}

fn render_status_banner_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let path = block["textPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    dynamic(move || {
        let txt = with_tracked_data(&c, false, false, |dc| {
            value_to_plain_str(&dc.resolve(&path))
        });
        if txt.is_empty() {
            return view().into_element();
        }
        view()
            .p_2p5()
            .rounded_md()
            .bg(pal::CARD_SUBTLE)
            .border_1()
            .border_color(pal::BORDER)
            .child(text(txt).text_xs().text_color(pal::TEXT_PRIMARY))
            .into_element()
    })
    .into_element()
}

fn render_status_control_box_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let title = block["title"].as_str().unwrap_or("").to_owned();
    let lbl_path = block["badgeLabelPath"].as_str().unwrap_or("").to_owned();
    let tone_path = block["badgeTonePath"].as_str().unwrap_or("").to_owned();
    let btns = block["buttons"].as_array().cloned().unwrap_or_default();

    let mut btn_row = view().flex().flex_row().items_center().gap_1p5();
    for b in &btns {
        btn_row = btn_row.child(render_button_spec(ctx, b));
    }

    let c = ctx.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .p_2p5()
        .gap_2()
        .rounded_lg()
        .bg(pal::CARD_SUBTLE)
        .border_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(dynamic(move || {
                    with_tracked_data(&c, true, false, |dc| {
                        let l = dc
                            .resolve(&lbl_path)
                            .as_str()
                            .unwrap_or("-")
                            .to_owned();
                        let t = dc
                            .resolve(&tone_path)
                            .as_str()
                            .unwrap_or("neutral")
                            .to_owned();
                        status_badge(l, &t)
                    })
                })),
        )
        .child(btn_row)
        .into_element()
}

fn render_kpi_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["items"].as_array().cloned().unwrap_or_default();
    let min_w = block["minItemWidth"].as_f64().unwrap_or(128.0) as f32;
    let conn_path = block["connectedPath"].as_str().map(str::to_owned);
    let track_fast = conn_path.is_some()
        || items.iter().any(|it| {
            it["valuePath"]
                .as_str()
                .is_some_and(path_needs_fast_link)
        });

    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, track_fast, false, |dc| {
            let connected = conn_path
                .as_ref()
                .map(|cp| dc.resolve(cp).as_bool() == Some(true))
                .unwrap_or(true);

            let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for it in &items {
                let lbl = it["label"].as_str().unwrap_or("");
                let unit = it["unit"].as_str().unwrap_or("");
                let val_str = if !connected {
                    "-".into()
                } else if let Some(formula) = it["formula"].as_str() {
                    let dec = it["decimals"].as_u64().unwrap_or(2) as usize;
                    dc.eval_formula(formula)
                        .map(|v| format!("{v:.dec$}"))
                        .unwrap_or_else(|| "-".into())
                } else if let Some(vp) = it["valuePath"].as_str() {
                    let raw = dc.resolve(vp);
                    if let Some(dec) = it["decimals"].as_u64() {
                        let d = dec as usize;
                        raw.as_f64()
                            .map(|v| format!("{v:.d$}"))
                            .unwrap_or_else(|| "0".into())
                    } else {
                        value_to_plain_str(&raw)
                    }
                } else if let Some(tpl) = it["value"].as_str() {
                    dc.interpolate(tpl)
                } else {
                    "-".into()
                };

                if (min_w - 128.0).abs() > 1.0 {
                    row = row.child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w))
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(text(lbl.to_owned()).text_xs().text_color(pal::TEXT_FAINT))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(val_str)
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(!unit.is_empty(), |s| {
                                        s.child(
                                            text(unit.to_owned())
                                                .text_xs()
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            ),
                    );
                } else {
                    row = row.child(kpi_tile(lbl, val_str, unit, None));
                }
            }
            row.into_element()
        })
    })
    .into_element()
}

fn render_segmented_tabs_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let val_path = block["valuePath"].as_str().unwrap_or("").to_owned();
    let variant = block["variant"].as_str().unwrap_or("tabs");
    let fill = block["fill"].as_bool().unwrap_or(false);
    let compact = block["compact"].as_bool().unwrap_or(false);
    let opts = block["options"].as_array().cloned().unwrap_or_default();
    let on_change = block["onChange"].clone();
    let needs_fast = path_needs_fast_link(&val_path);

    let pairs: Vec<(&str, &str)> = opts
        .iter()
        .filter_map(|o| Some((o["value"].as_str()?, o["label"].as_str()?)))
        .collect();

    let c_cur = ctx.clone();
    let cur_memo = computed(move || {
        with_tracked_data(&c_cur, needs_fast, false, |dc| {
            value_to_plain_str(&dc.resolve(&val_path))
        })
    });
    let c_act = ctx.clone();
    let on_sel = move |next: String| {
        c_act.execute_action(&on_change, json!(next), None);
    };

    if variant == "underline" || variant == "underlined" {
        underline_tabs_bar_reactive(move || cur_memo.get(), &pairs, fill, on_sel)
    } else {
        tabs_bar_reactive(move || cur_memo.get(), &pairs, compact, fill, on_sel)
    }
}

fn render_field_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let raw_lbl = block["label"].as_str().unwrap_or("").to_owned();
    let control_kind = block["control"].as_str().unwrap_or("text").to_owned();
    let val_path = block["valuePath"].as_str().unwrap_or("").to_owned();
    let opts_path = block["optionsPath"].as_str().map(str::to_owned);
    let inline_opts = block["options"].as_array().cloned();
    let unit = block["unit"].as_str().unwrap_or("").to_owned();
    let min = block["min"].as_f64();
    let excl = block["exclusiveMin"].as_bool().unwrap_or(false);
    let max = block["max"].as_f64();
    let max_w = block["maxWidth"].as_f64().unwrap_or(260.0) as f32;
    let readonly = block["readonly"].as_bool().unwrap_or(false);
    let placeholder = block["placeholder"].as_str().unwrap_or("-").to_owned();
    let on_change = block["onChange"].clone();
    let on_click = block["onClick"].clone();
    let btn_lbl_tpl = block["buttonLabel"].as_str().unwrap_or("").to_owned();
    let btn_icon = block["icon"].as_str().map(str::to_owned);
    let btn_tone = parse_btn_tone(block["tone"].as_str());
    let trailing = block["trailingAction"].clone();
    let span_path = block["spanPath"].as_str().map(str::to_owned);
    let def_span = block["defaultSpan"].as_f64().unwrap_or(20.0);

    // Combined bipolar drag-slider + click-to-edit ValueSlider (`baa1227:app/src/toolkit/render.rs:756`)
    if control_kind == "slider_number" {
        let init_v = ctx.with_data_untracked(|dc| dc.resolve(&val_path).as_f64().unwrap_or(0.0));
        let val_sig = signal(init_v);
        let interacting_sig = signal(false);
        let in_flight = Rc::new(std::cell::Cell::new(false));
        let pending_val = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_sent = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_commit_ts = Rc::new(RefCell::new(None::<Instant>));

        // Keep `val_sig` synchronized when external commands (e.g. "归零") update `$link/rxpdoValues/target`,
        // while suppressing stale background-poll or in-flight RPC echo snap-backs during/after user scrubbing!
        {
            let c_sync = ctx.clone();
            let vp_sync = val_path.clone();
            let last_ext = Rc::new(RefCell::new(init_v));
            let inf_sync = Rc::clone(&in_flight);
            let sent_sync = Rc::clone(&last_sent);
            let ts_sync = Rc::clone(&last_commit_ts);
            effect(move || {
                let ext_v = with_tracked_data(&c_sync, true, false, |dc| {
                    dc.resolve(&vp_sync).as_f64().unwrap_or(0.0)
                });
                let mut prev = last_ext.borrow_mut();
                if (ext_v - *prev).abs() > 1e-9 {
                    *prev = ext_v;
                    if interacting_sig.get_untracked() || inf_sync.get() {
                        return;
                    }
                    let within_cooldown = ts_sync
                        .borrow()
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(380));
                    let is_own_echo = sent_sync
                        .get()
                        .is_some_and(|s| (s - ext_v).abs() < 1e-6);
                    if is_own_echo {
                        return;
                    }
                    // Allow immediate external zero-reset ("归零") even right after releasing the slider
                    let is_external_zero_reset = ext_v.abs() < 1e-9
                        && sent_sync.get().is_some_and(|s| s.abs() > 1e-6);
                    if within_cooldown && !is_external_zero_reset {
                        return;
                    }
                    if (val_sig.get_untracked() - ext_v).abs() > 1e-9 {
                        sent_sync.set(None);
                        val_sig.set(ext_v);
                    }
                }
            });
        }

        let c_span = ctx.clone();
        let sp_opt = span_path;
        let span_memo = computed(move || {
            with_tracked_data(&c_span, false, false, |dc| {
                sp_opt
                    .as_ref()
                    .and_then(|sp| dc.resolve(sp).as_f64())
                    .unwrap_or(def_span)
                    .abs()
                    .max(1.0)
            })
        });

        let c_unit = ctx.clone();
        let explicit_unit = unit;
        let unit_memo = computed(move || {
            if !explicit_unit.is_empty() {
                return explicit_unit.clone();
            }
            with_tracked_data(&c_unit, true, false, |dc| {
                match dc.resolve("$link/effectiveMode").as_i64() {
                    Some(8 | 1) => "rad".into(),
                    Some(9 | 3) => "rad/s".into(),
                    Some(10 | 4) => "A".into(),
                    _ => String::new(),
                }
            })
        });

        let c_act = ctx.clone();
        let act = on_change;

        return view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text(raw_lbl)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(value_slider_box(
                val_sig,
                interacting_sig,
                span_memo,
                unit_memo,
                move |v| {
                    *last_commit_ts.borrow_mut() = Some(Instant::now());
                    last_sent.set(Some(v));
                    if act["action"].as_str() == Some("rpc")
                        && act["service"].as_str() == Some("rtlink")
                    {
                        pending_val.set(Some(v));
                        if in_flight.get() {
                            return;
                        }
                        in_flight.set(true);
                        let c_pump = c_act.clone();
                        let act_pump = act.clone();
                        let inf_pump = Rc::clone(&in_flight);
                        let pend_pump = Rc::clone(&pending_val);
                        let sent_pump = Rc::clone(&last_sent);
                        let ts_pump = Rc::clone(&last_commit_ts);
                        nsh_core::prelude::spawn(async move {
                            while let Some(next_v) = pend_pump.take() {
                                sent_pump.set(Some(next_v));
                                *ts_pump.borrow_mut() = Some(Instant::now());
                                let method = act_pump["method"]
                                    .as_str()
                                    .unwrap_or("control.write")
                                    .to_owned();
                                let params = c_pump.with_data_untracked(|dc| {
                                    dc.materialize_params(&act_pump["params"], &json!(next_v), None)
                                });
                                let still_scrubbing = interacting_sig.get_untracked();
                                let orch = std::sync::Arc::clone(&c_pump.orch);
                                let res = nsh_core::element::blocking(move || {
                                    let out = orch.call("rtlink", &method, params);
                                    if still_scrubbing {
                                        // Coalesce high-rate mouse/trackpad moves to ~75 Hz on the worker thread
                                        // so the main UI thread runs at 120fps with zero RPC/signal congestion!
                                        std::thread::sleep(Duration::from_millis(13));
                                    }
                                    out
                                })
                                .await;
                                // Skip main-thread signal churn while actively scrubbing (`val_sig` already tracks 120fps);
                                // apply final state once released!
                                if !interacting_sig.get_untracked()
                                    && pend_pump.get().is_none()
                                    && let Ok(Ok(payload)) = res
                                {
                                    c_pump.apply_rtlink_payload(payload, None);
                                }
                            }
                            inf_pump.set(false);
                        });
                    } else {
                        c_act.execute_action(&act, json!(v), None);
                    }
                },
            ))
            .into_element();
    }

    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            let lbl = dc.interpolate(&raw_lbl);
            let cur_val = if val_path.is_empty() {
                Value::Null
            } else {
                dc.resolve(&val_path)
            };
            let opts: Vec<Value> = if let Some(ref op) = opts_path {
                dc.resolve(op).as_array().cloned().unwrap_or_default()
            } else {
                inline_opts.clone().unwrap_or_default()
            };

            let c_act = c.clone();
            let act_chg = on_change.clone();
            let act_clk = on_click.clone();

            let mut inner_ctrl = match control_kind.as_str() {
                "button" => {
                    let b_txt = dc.interpolate(&btn_lbl_tpl);
                    action_btn(b_txt, btn_icon.as_deref(), btn_tone, false, move || {
                        c_act.execute_action(&act_clk, Value::Null, None);
                    })
                }
                "switch" | "boolean" => enable_select(
                    cur_val.as_bool().unwrap_or(false),
                    max_w.min(120.0),
                    readonly,
                    move |b| {
                        if !readonly {
                            c_act.execute_action(&act_chg, json!(b), None);
                        }
                    },
                ),
                "select" => {
                    if readonly {
                        let cur_str = value_to_plain_str(&cur_val);
                        let disp = opts
                            .iter()
                            .find(|o| value_to_plain_str(&o["value"]) == cur_str)
                            .and_then(|o| o["label"].as_str())
                            .unwrap_or(if cur_str.is_empty() {
                                &placeholder
                            } else {
                                &cur_str
                            })
                            .to_owned();
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .max_w(px(max_w))
                            .h(px(30.0))
                            .px_2p5()
                            .rounded_md()
                            .bg(pal::MUTED_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                            .into_element()
                    } else {
                        dropdown_select(&cur_val, &opts, &placeholder, max_w, move |v| {
                            c_act.execute_action(&act_chg, v, None);
                        })
                    }
                }
                "multiselect" => {
                    let arr = cur_val.as_array().cloned().unwrap_or_default();
                    multi_chip_selector(&arr, &opts, move |next| {
                        c_act.execute_action(&act_chg, Value::Array(next), None);
                    })
                }
                "number" | "integer" => num_input_box(
                    cur_val.as_f64(),
                    &unit,
                    min,
                    excl,
                    max,
                    readonly,
                    move |n| {
                        c_act.execute_action(&act_chg, json!(n), None);
                    },
                ),
                _ => text_input_box(
                    &value_to_plain_str(&cur_val),
                    "",
                    readonly,
                    move |s| {
                        if !readonly {
                            c_act.execute_action(&act_chg, json!(s), None);
                        }
                    },
                ),
            };

            if trailing.is_object() {
                inner_ctrl = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .child(view().flex_1().child(inner_ctrl))
                    .child(render_button_spec(&c, &trailing))
                    .into_element();
            }

            field_cell(lbl, "", None, inner_ctrl)
        })
    })
    .into_element()
}

fn render_dynamic_fields_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let fields_path = block["fieldsPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();

    dynamic(move || {
        let fields = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&fields_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
        for f in &fields {
            grid = grid.child(render_schema_descriptor_cell(&c, f, false));
        }
        grid.into_element()
    })
    .into_element()
}

fn render_schema_descriptor_cell(ctx: &StudioCtx, f: &Value, readonly: bool) -> AnyElement {
    let lbl = f["label"].as_str().unwrap_or("");
    let ty = f["type"].as_str().unwrap_or("number");
    let unit = f["unit"].as_str().unwrap_or("");
    let min = f["min"].as_f64();
    let excl = f["exclusiveMin"].as_bool().unwrap_or(false);
    let max = f["max"].as_f64();
    let val = &f["value"];
    let op = f["op"].as_str().unwrap_or("set_pointer").to_owned();
    let ptr = f["pointer"].as_str().unwrap_or("").to_owned();
    let region = f["region"].as_str().unwrap_or("").to_owned();

    let c = ctx.clone();
    let commit = move |new_val: Value| {
        if readonly {
            return;
        }
        if op.starts_with("set_flash_") {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "region": region, "sector": new_val }),
                None,
            );
        } else {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": "set_pointer", "pointer": ptr, "value": new_val }),
                None,
            );
        }
    };

    let ctrl = match ty {
        "boolean" => {
            let cb = commit.clone();
            enable_select(val.as_bool().unwrap_or(false), 112.0, readonly, move |b| {
                cb(json!(b))
            })
        }
        "select" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            if readonly {
                let cur_str = value_to_plain_str(val);
                let disp = opts
                    .iter()
                    .find(|o| value_to_plain_str(&o["value"]) == cur_str)
                    .and_then(|o| o["label"].as_str())
                    .unwrap_or(&cur_str)
                    .to_owned();
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .max_w(px(260.0))
                    .h(px(30.0))
                    .px_2p5()
                    .rounded_md()
                    .bg(pal::MUTED_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                    .into_element()
            } else {
                let cb = commit.clone();
                dropdown_select(val, &opts, "-", 260.0, move |v| cb(v))
            }
        }
        "multiselect" | "array" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            let cur = val.as_array().cloned().unwrap_or_default();
            let cb = commit.clone();
            multi_chip_selector(&cur, &opts, move |next| cb(Value::Array(next)))
        }
        "string" | "text" => {
            let cb = commit.clone();
            text_input_box(val.as_str().unwrap_or(""), "", readonly, move |s| {
                cb(json!(s))
            })
        }
        _ => {
            let cb = commit;
            num_input_box(val.as_f64(), unit, min, excl, max, readonly, move |n| {
                cb(json!(n))
            })
        }
    };

    field_cell(lbl, "", None, ctrl)
}

fn render_catalog_module_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mod_id = block["moduleId"].as_str().unwrap_or("").to_owned();
    let hide_toggle = block["hideToggle"].as_bool().unwrap_or(false);
    let only_grouped = block["onlyGrouped"].as_bool().unwrap_or(false);
    let groups = block["groups"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();

    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            let Some(mod_doc) = dc.code["moduleCatalog"]
                .as_array()
                .and_then(|arr| arr.iter().find(|m| m["id"].as_str() == Some(&mod_id)))
                .cloned()
            else {
                return view().into_element();
            };

            let title = mod_doc["title"].as_str().unwrap_or(&mod_id);
            let required = mod_doc["required"].as_bool().unwrap_or(false);
            let enabled = mod_doc["enabled"].as_bool().unwrap_or(true);
            let mod_readonly = !enabled;
            let params = mod_doc["params"].as_array().cloned().unwrap_or_default();
            let children = mod_doc["children"].as_array().cloned().unwrap_or_default();

            let mut hdr_right = (!required && !hide_toggle).then(|| {
                let c_tog = c.clone();
                let m_owned = mod_id.clone();
                enable_select(enabled, 92.0, false, move |next| {
                    c_tog.call_rtcode(
                        "project.mutate",
                        json!({"op": "toggle_module", "moduleId": m_owned, "enabled": next}),
                        None,
                    );
                })
            });

            let mut stack = view().flex().flex_col().w_full().gap_3p5();

            if !groups.is_empty() && !params.is_empty() {
                let mut claimed = std::collections::HashSet::new();
                // Pre-claim all keys/prefixes owned by groups (even hidden `when == false` groups!)
                // so disabled sub-groups don't leak into an ungrouped fallback card.
                for g in &groups {
                    let g_keys: Vec<&str> = g["keys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_prefixes: Vec<&str> = g["prefixes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    for p in &params {
                        let k = p["key"].as_str().unwrap_or("");
                        if g_keys.contains(&k) || g_prefixes.iter().any(|pre| k.starts_with(pre)) {
                            claimed.insert(k.to_owned());
                        }
                    }
                }

                let mut used = std::collections::HashSet::new();
                for g in &groups {
                    if !dc.eval_when(&g["when"]) {
                        continue;
                    }
                    let g_title = dc.interpolate(g["title"].as_str().unwrap_or(title));
                    let g_keys: Vec<&str> = g["keys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_prefixes: Vec<&str> = g["prefixes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_excludes: Vec<&str> = g["excludeKeys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();

                    let mut matched = Vec::new();
                    for p in &params {
                        let k = p["key"].as_str().unwrap_or("");
                        if used.contains(k) || g_excludes.contains(&k) {
                            continue;
                        }
                        if g_keys.contains(&k) || g_prefixes.iter().any(|pre| k.starts_with(pre)) {
                            used.insert(k.to_owned());
                            matched.push(p);
                        }
                    }
                    if matched.is_empty() {
                        continue;
                    }
                    let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
                    for p in matched {
                        grid = grid.child(render_schema_descriptor_cell(&c, p, mod_readonly));
                    }
                    stack = stack.child(section_card_stateful(
                        g_title,
                        "",
                        hdr_right.take(),
                        grid.into_element(),
                        enabled,
                    ));
                }

                if !only_grouped {
                    let unclaimed: Vec<&Value> = params
                        .iter()
                        .filter(|p| {
                            let k = p["key"].as_str().unwrap_or("");
                            !k.is_empty() && !claimed.contains(k)
                        })
                        .collect();
                    if !unclaimed.is_empty() {
                        let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
                        for p in unclaimed {
                            grid = grid.child(render_schema_descriptor_cell(&c, p, mod_readonly));
                        }
                        stack = stack.child(section_card_stateful(
                            title,
                            "",
                            hdr_right.take(),
                            grid.into_element(),
                            enabled,
                        ));
                    }
                }
            } else if !params.is_empty() || children.is_empty() {
                let body = if params.is_empty() {
                    text("无可调参数")
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                } else {
                    let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
                    for p in &params {
                        grid = grid.child(render_schema_descriptor_cell(&c, p, mod_readonly));
                    }
                    grid.into_element()
                };
                stack = stack.child(section_card_stateful(
                    title,
                    "",
                    hdr_right.take(),
                    body,
                    enabled,
                ));
            }

            for ch in &children {
                let c_idx = ch["index"].as_u64().unwrap_or(0);
                let c_title = ch["title"].as_str().unwrap_or("子模块");
                let c_enabled = ch["enabled"].as_bool().unwrap_or(true);
                let eff_enabled = enabled && c_enabled;
                let c_fields = ch["fields"].as_array().cloned().unwrap_or_default();
                let c_tog = c.clone();
                let m_owned = mod_id.clone();

                let right = enable_select(c_enabled, 92.0, !enabled, move |next| {
                    c_tog.call_rtcode(
                        "project.mutate",
                        json!({
                            "op": "toggle_child",
                            "moduleId": m_owned,
                            "index": c_idx,
                            "enabled": next
                        }),
                        None,
                    );
                });

                let body = if c_fields.is_empty() {
                    text("-").text_xs().text_color(pal::TEXT_FAINT).into_element()
                } else {
                    let mut g = view().flex().flex_row().flex_wrap().w_full().gap_3();
                    for f in &c_fields {
                        g = g.child(render_schema_descriptor_cell(&c, f, !eff_enabled));
                    }
                    g.into_element()
                };
                stack = stack.child(section_card_stateful(
                    c_title,
                    "",
                    Some(right),
                    body,
                    eff_enabled,
                ));
            }

            stack.into_element()
        })
    })
    .into_element()
}

fn render_nav_matrix_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();

    for col_spec in &cols {
        let col_title = col_spec["title"].as_str().unwrap_or("").to_owned();
        let mut col = view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(200.0))
            .p_3()
            .gap_1p5()
            .rounded_lg()
            .bg(pal::CARD_SUBTLE)
            .border_1()
            .border_color(pal::BORDER)
            .child(
                text(col_title)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            );
        if let Some(items) = col_spec["items"].as_array() {
            for it in items {
                let title = it["title"].as_str().unwrap_or("").to_owned();
                let icon = it["icon"].as_str().unwrap_or("overview");
                let page = it["page"].as_str().unwrap_or("overview").to_owned();
                let ws_opt = it["workspace"].as_str().map(str::to_owned);
                let c_nav = ctx.clone();

                col = col.child(
                    button()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .cursor(Cursor::Pointer)
                        .bg(pal::CARD_BG)
                        .border_1()
                        .border_color(pal::BORDER)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .on_press(move || {
                            c_nav.navigate_page(ws_opt.as_deref(), &page);
                        })
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(icon_svg(icon, 13.0).text_color(pal::TEXT_MUTED))
                                .child(text(title).text_xs().text_color(pal::TEXT_PRIMARY)),
                        )
                        .child(icon_svg("chevron-right", 12.0).text_color(pal::TEXT_FAINT)),
                );
            }
        }
        grid = grid.child(col);
    }
    grid.into_element()
}

fn render_validation_list_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let issues_path = block["issuesPath"].as_str().unwrap_or("").to_owned();
    let passed_txt = block["passedText"]
        .as_str()
        .unwrap_or("检查通过")
        .to_owned();
    let c = ctx.clone();

    dynamic(move || {
        let issues = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&issues_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        if issues.is_empty() {
            return view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .p_2p5()
                .rounded_md()
                .bg(pal::SUCCESS_SOFT)
                .border_1()
                .border_color(pal::SUCCESS_BORDER)
                .child(icon_svg("check", 14.0).text_color(pal::SUCCESS))
                .child(
                    text(passed_txt.clone())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::SUCCESS),
                )
                .into_element();
        }

        let mut col = view().flex().flex_col().w_full().gap_2();
        for iss in issues.iter().take(15) {
            let sev = iss["severity"].as_str().unwrap_or("error");
            let msg = iss["message"].as_str().unwrap_or("").to_owned();
            let page = iss["page"].as_str().unwrap_or("overview").to_owned();
            let c_go = c.clone();
            col = col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .bg(if sev == "error" {
                        pal::DANGER_SOFT
                    } else {
                        pal::WARNING_SOFT
                    })
                    .border_1()
                    .border_color(if sev == "error" {
                        pal::DANGER_BORDER
                    } else {
                        pal::WARNING_BORDER
                    })
                    .child(
                        text(msg).flex_1().text_xs().text_color(if sev == "error" {
                            pal::DANGER
                        } else {
                            pal::WARNING
                        }),
                    )
                    .child(action_btn("前往", None, BtnTone::Outline, false, move || {
                        c_go.navigate_page(None, &page);
                    })),
            );
        }
        col.into_element()
    })
    .into_element()
}

fn render_proportion_bar_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let plan_path = block["planPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    dynamic(move || {
        let plan = with_tracked_data(&c, false, false, |dc| dc.resolve(&plan_path));
        render_proportion_bar(&plan)
    })
    .into_element()
}

fn render_data_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"].as_str().unwrap_or("").to_owned();
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();

    dynamic(move || {
        let rows = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&rows_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        build_table_view(&cols, &rows)
    })
    .into_element()
}

fn render_searchable_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"].as_str().unwrap_or("").to_owned();
    let ph = block["searchPlaceholder"]
        .as_str()
        .unwrap_or("搜索…")
        .to_owned();
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let search_sig = ctx.table_search;
    let c = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(live_search_box(search_sig, ph, 240.0)),
        )
        .child(
            scroll()
                .flex_1()
                .w_full()
                .child(dynamic(move || {
                    let q = search_sig.get().trim().to_ascii_lowercase();
                    let all_rows = with_tracked_data(&c, false, false, |dc| {
                        dc.resolve(&rows_path)
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                    });
                    let filtered: Vec<Value> = if q.is_empty() {
                        all_rows
                    } else {
                        all_rows
                            .into_iter()
                            .filter(|r| {
                                cols.iter().any(|col| {
                                    col["key"]
                                        .as_str()
                                        .and_then(|k| r[k].as_str())
                                        .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
                                })
                            })
                            .collect()
                    };
                    build_flat_rows_view(&cols, &filtered)
                })),
        )
        .into_element()
}

fn build_table_view(cols: &[Value], rows: &[Value]) -> AnyElement {
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3()
        .py_2()
        .bg(pal::CARD_SUBTLE)
        .border_b_1()
        .border_color(pal::BORDER);

    for col in cols {
        let title = col["title"].as_str().unwrap_or("").to_owned();
        let is_flex = col["flex"].as_bool().unwrap_or(false);
        let w = col["width"].as_f64().unwrap_or(120.0) as f32;
        let t = text(title)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED);
        hdr = hdr.child(if is_flex {
            t.flex_1()
        } else {
            t.w(px(w)).flex_shrink_0()
        });
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(build_flat_rows_view(cols, rows))
        .into_element()
}

fn build_flat_rows_view(cols: &[Value], rows: &[Value]) -> AnyElement {
    let mut body = view().flex().flex_col().w_full();
    for (idx, r) in rows.iter().enumerate() {
        let mut row_v = view()
            .flex()
            .flex_row()
            .items_center()
            .px_3()
            .py_1p5()
            .when(idx + 1 < rows.len(), |v| {
                v.border_b_1().border_color(pal::BORDER)
            });
        for col in cols {
            let key = col["key"].as_str().unwrap_or("");
            let is_flex = col["flex"].as_bool().unwrap_or(false);
            let w = col["width"].as_f64().unwrap_or(120.0) as f32;
            let tone = col["tone"].as_str().unwrap_or("primary");
            let val_txt = value_to_plain_str(&r[key]);
            let fg = match tone {
                "accent" => pal::ACCENT_BLUE,
                "muted" => pal::TEXT_MUTED,
                _ => pal::TEXT_PRIMARY,
            };
            let t = text(if val_txt.is_empty() { "-".into() } else { val_txt })
                .text_xs()
                .font_weight(if tone == "primary" {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(fg);
            row_v = row_v.child(if is_flex {
                t.flex_1()
            } else {
                t.w(px(w)).flex_shrink_0()
            });
        }
        body = body.child(row_v);
    }
    body.into_element()
}

// ===========================================================================
// High-Frequency Runtime Instrument Blocks (PDO / SDO / Workflows / Logs / Stats / Scope)
// ===========================================================================
fn short_pdo_group_pill(group: &str) -> String {
    match group {
        "运动状态" => "运动".into(),
        "电流与磁场" => "电流".into(),
        "力矩与功率" => "力矩".into(),
        "电源与温度" => "电源".into(),
        "状态机与故障" => "状态".into(),
        "运行指令" => "指令".into(),
        "辨识与校准" => "校准".into(),
        other => {
            let chars: Vec<char> = other.chars().collect();
            if chars.len() > 3 {
                chars[..2].iter().collect()
            } else {
                other.to_owned()
            }
        }
    }
}

fn render_pdo_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let tab_key = block["tabStateKey"]
        .as_str()
        .unwrap_or("pdo_tab")
        .to_owned();
    let tabs = block["tabs"].as_array().cloned().unwrap_or_default();

    let c_bar = ctx.clone();
    let tk_bar = tab_key.clone();
    let tabs_bar = tabs.clone();
    let c_tbl = ctx.clone();

    let tab_pairs: Vec<(&str, &str)> = tabs
        .iter()
        .filter_map(|t| Some((t["id"].as_str()?, t["label"].as_str()?)))
        .collect();
    let ui_sig = ctx.ui_state;
    let tk_cur = tab_key.clone();
    let c_sw = ctx.clone();
    let tk_sw = tab_key.clone();
    let pdo_tabs_strip = underline_tabs_bar_reactive(
        move || {
            ui_sig
                .get()
                .get(&tk_cur)
                .and_then(Value::as_str)
                .unwrap_or("txpdo")
                .to_owned()
        },
        &tab_pairs,
        false,
        move |tid| {
            c_sw.pdo_group.set("全部".into());
            c_sw.execute_action(
                &json!({"action": "set_ui", "key": tk_sw, "value": "$value"}),
                json!(tid),
                None,
            );
        },
    );

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(
            view()
                .w_full()
                .px_2p5()
                .pt_1()
                .bg(pal::CARD_BG)
                .child(pdo_tabs_strip),
        )
        .child(dynamic(move || {
            let sel_grp = c_bar.pdo_group.get();
            let group_names = with_tracked_data(&c_bar, false, false, |dc| {
                let cur = dc
                    .ui
                    .get(&tk_bar)
                    .and_then(Value::as_str)
                    .unwrap_or("txpdo")
                    .to_owned();
                let t_spec = tabs_bar
                    .iter()
                    .find(|t| t["id"].as_str() == Some(cur.as_str()))
                    .or_else(|| tabs_bar.first());
                let ep = t_spec
                    .and_then(|t| t["entriesPath"].as_str())
                    .unwrap_or("");
                let arr = dc.resolve(ep).as_array().cloned().unwrap_or_default();
                let mut grps: Vec<String> = Vec::new();
                for e in &arr {
                    let g = e["group"].as_str().unwrap_or("常规").trim();
                    if !g.is_empty() && !grps.iter().any(|x| x == g) {
                        grps.push(g.to_owned());
                    }
                }
                grps
            });

            if group_names.len() <= 1 {
                return view().into_element();
            }

            let eff_grp = if sel_grp == "全部" || group_names.iter().any(|g| g == &sel_grp) {
                sel_grp
            } else {
                "全部".into()
            };
            let mut pills = view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .w_full()
                .gap_1();

            let mut all_opts = vec![("全部".to_owned(), "全部".to_owned())];
            for g in &group_names {
                all_opts.push((g.clone(), short_pdo_group_pill(g)));
            }

            for (g_full, g_short) in all_opts {
                let is_sel = eff_grp == g_full;
                let grp_sig = c_bar.pdo_group;
                pills = pills.child(
                    button()
                        .selected(is_sel)
                        .flex_1()
                        .min_w(px(36.0))
                        .h(px(21.0))
                        .px_1p5()
                        .rounded(px(4.5))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Pointer)
                        .app_class("transition duration-150 ease-out active:scale-[0.96]")
                        .bg(if is_sel { pal::PRIMARY } else { pal::RAISED_BG })
                        .border_1()
                        .border_color(if is_sel {
                            pal::PRIMARY_BORDER
                        } else {
                            pal::CONTROL_BORDER
                        })
                        .hover(|h| {
                            if !is_sel {
                                h.bg(pal::HOVER_SURFACE)
                            } else {
                                h
                            }
                        })
                        .on_press(move || grp_sig.set(g_full.clone()))
                        .child(
                            text(g_short)
                                .text_xs()
                                .font_weight(if is_sel {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_sel {
                                    pal::PRIMARY_FG
                                } else {
                                    pal::TEXT_SECONDARY
                                }),
                        ),
                );
            }

            view()
                .w_full()
                .px_2()
                .py_1p5()
                .bg(pal::CARD_BG)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(pills)
                .into_element()
        }))
        .child(
            scroll()
                .flex_1()
                .w_full()
                .child(dynamic(move || {
                    let sel_grp = c_tbl.pdo_group.get();
                    let collapsed_set = c_tbl.pdo_collapsed.get();
                    let (entries, values_path, req_conn, scope_tog) =
                        with_tracked_data(&c_tbl, false, false, |dc| {
                            let cur = dc
                                .ui
                                .get(&tab_key)
                                .and_then(Value::as_str)
                                .unwrap_or("txpdo");
                            let t_spec = tabs
                                .iter()
                                .find(|t| t["id"].as_str() == Some(cur))
                                .or_else(|| tabs.first());
                            let ep = t_spec
                                .and_then(|t| t["entriesPath"].as_str())
                                .unwrap_or("");
                            let vp = t_spec
                                .and_then(|t| t["valuesPath"].as_str())
                                .unwrap_or("")
                                .to_owned();
                            let rc = t_spec
                                .and_then(|t| t["requireConnected"].as_bool())
                                .unwrap_or(false);
                            let st = t_spec
                                .and_then(|t| t["scopeToggle"].as_bool())
                                .unwrap_or(false);
                            let arr = dc.resolve(ep).as_array().cloned().unwrap_or_default();
                            (arr, vp, rc, st)
                        });

                    // Group entries by `entry["group"]` while keeping original global `idx` for channel palette consistency
                    let mut grouped: Vec<(String, Vec<(usize, Value)>)> = Vec::new();
                    for (idx, entry) in entries.into_iter().enumerate() {
                        let g = entry["group"].as_str().unwrap_or("常规").trim().to_owned();
                        if let Some((_, bucket)) = grouped.iter_mut().find(|(name, _)| name == &g) {
                            bucket.push((idx, entry));
                        } else {
                            grouped.push((g, vec![(idx, entry)]));
                        }
                    }

                    let eff_filter = if sel_grp == "全部"
                        || grouped.iter().any(|(name, _)| name == &sel_grp)
                    {
                        sel_grp
                    } else {
                        "全部".into()
                    };
                    let show_section_headers = eff_filter == "全部" && grouped.len() > 1;

                    let row_w = signal(252.0_f32);
                    let mut list = view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_2()
                        .gap_1p5()
                        .on_layout(
                            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                                let inner_w = (b.size.width.0 - 28.0).max(160.0);
                                if (inner_w - row_w.get_untracked()).abs() >= 2.0 {
                                    row_w.set(inner_w);
                                }
                            },
                        );

                    for (g_idx, (grp_name, items)) in grouped.into_iter().enumerate() {
                        if eff_filter != "全部" && grp_name != eff_filter {
                            continue;
                        }
                        let is_collapsed =
                            show_section_headers && collapsed_set.contains(&grp_name);

                        if show_section_headers {
                            let col_sig = c_tbl.pdo_collapsed;
                            let g_toggle = grp_name.clone();
                            let item_cnt = items.len();
                            list = list.child(
                                button()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .when(g_idx > 0, |v| v.mt_1())
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.0))
                                    .cursor(Cursor::Pointer)
                                    .bg(pal::MUTED_BG)
                                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                                    .on_press(move || {
                                        let mut set = col_sig.get_untracked();
                                        if !set.remove(&g_toggle) {
                                            set.insert(g_toggle.clone());
                                        }
                                        col_sig.set(set);
                                    })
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
                                                    11.5,
                                                )
                                                .text_color(pal::TEXT_MUTED),
                                            )
                                            .child(
                                                text(grp_name)
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_SECONDARY),
                                            ),
                                    )
                                    .child(
                                        text(item_cnt.to_string())
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_FAINT),
                                    ),
                            );
                        }

                        if is_collapsed {
                            continue;
                        }

                        for (idx, entry) in items {
                        let key = entry["id"].as_str().unwrap_or("").to_owned();
                        let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
                        let unit = entry["unit"].as_str().unwrap_or("").to_owned();

                        let c_card = c_tbl.clone();
                        let c_paint = c_tbl.clone();
                        let vp_cp = values_path.clone();
                        let key_paint = key.clone();
                        let key_press = key.clone();
                        let key_dot = key;
                        let unit_paint = unit.clone();
                        let scope_sig = c_tbl.scope_frame;

                        let card_inner = view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .p(px(6.0))
                            .gap_1()
                            .rounded(px(7.0))
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .when(scope_tog, |v| {
                                v.cursor(Cursor::Pointer)
                                    .hover(|h| h.border_color(pal::BORDER_STRONG))
                                    .on_press(move || {
                                        c_card.call_rtscope(json!({
                                            "action": "toggle_channel",
                                            "channel": key_press
                                        }));
                                    })
                            })
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .min_w(px(0.0))
                                            .child(dynamic(move || {
                                                let sc = scope_sig.get();
                                                let vis = sc["visibleChannels"]
                                                    .as_array()
                                                    .is_some_and(|a| {
                                                        a.iter()
                                                            .any(|x| x.as_str() == Some(&key_dot))
                                                    });
                                                let c_idx = sc["sparklines"][&key_dot]["colorIndex"]
                                                    .as_u64()
                                                    .map(|v| v as usize)
                                                    .unwrap_or(idx);
                                                let [lr, lg, lb] = pal::scope_rgb(false, c_idx);
                                                let [dr, dg, db] = pal::scope_rgb(true, c_idx);
                                                let lc = ((lr as u32) << 16)
                                                    | ((lg as u32) << 8)
                                                    | (lb as u32);
                                                let dc_u = ((dr as u32) << 16)
                                                    | ((dg as u32) << 8)
                                                    | (db as u32);
                                                view()
                                                    .size(px(if vis { 7.0 } else { 5.5 }))
                                                    .rounded_full()
                                                    .bg(AdaptiveColor::rgb(lc, dc_u))
                                                    .opacity(if vis || !scope_tog { 1.0 } else { 0.45 })
                                            }))
                                            .child(
                                                text(lbl)
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(pal::TEXT_PRIMARY),
                                            ),
                                    )
                                    .when(!unit.is_empty(), |r| {
                                        r.child(
                                            text(unit)
                                                .text_xs()
                                                .font_family(pal::FONT_MONO)
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            )
                            .child(
                                canvas(move || {
                                    let is_dark = dark();
                                    let sc = c_paint.scope_frame.get();
                                    let vis = scope_tog
                                        && sc["visibleChannels"].as_array().is_some_and(|a| {
                                            a.iter().any(|x| x.as_str() == Some(&key_paint))
                                        });
                                    let spark = &sc["sparklines"][&key_paint];
                                    let c_idx = spark["colorIndex"]
                                        .as_u64()
                                        .map(|v| v as usize)
                                        .unwrap_or(idx);
                                    let color_hex = spark["color"].as_str();

                                    let mut pts = Vec::new();
                                    if let Some(arr) = spark["points"].as_array() {
                                        for pt in arr {
                                            if let (Some(tx), Some(ty)) = (
                                                pt.get(0).and_then(Value::as_f64),
                                                pt.get(1).and_then(Value::as_f64),
                                            ) {
                                                pts.push([tx, ty]);
                                            }
                                        }
                                    }

                                    let val_str = with_tracked_data(&c_paint, true, false, |dc| {
                                        let conn =
                                            dc.resolve("$link/connected").as_bool() == Some(true);
                                        if req_conn && !conn {
                                            return "---".into();
                                        }
                                        let raw_v = dc.resolve(&format!("{vp_cp}/{key_paint}"));
                                        if key_paint == "controlword" {
                                            if let Some(u) = raw_v.as_u64() {
                                                return format!("0X{u:04X}");
                                            }
                                            if let Some(f) = raw_v.as_f64() {
                                                return format!("0X{:04X}", f as u16);
                                            }
                                        }
                                        if let Some(mean_v) =
                                            spark["mean"].as_f64().filter(|v| conn && v.is_finite())
                                        {
                                            return format!("{mean_v:.3}");
                                        }
                                        if let Some(f) = raw_v.as_f64() {
                                            if f.fract().abs() < 1e-9 && key_paint.contains("mode") {
                                                format!("{f:.0}")
                                            } else {
                                                format!("{f:.3}")
                                            }
                                        } else {
                                            let s = format_enum_or_value(&raw_v, None);
                                            if s == "-" { "---".into() } else { s }
                                        }
                                    });

                                    paint_lcd_pdo_row(
                                        row_w.get(),
                                        36.0,
                                        &val_str,
                                        &unit_paint,
                                        &pts,
                                        c_idx,
                                        color_hex,
                                        vis,
                                        is_dark,
                                    )
                                })
                                .w_full()
                                .h(px(36.0)),
                            );

                        list = list.child(card_inner);
                        }
                    }
                    list.into_element()
                })),
        )
        .into_element()
}

fn normalize_sdo_hierarchy(entry: &Value) -> (&'static str, String, String) {
    let raw_id = entry["id"].as_str().unwrap_or("");
    let raw_grp = entry["group"].as_str().unwrap_or("其他");
    let raw_sec = entry["section"].as_str().unwrap_or("");
    let explicit_layer = entry["layer"].as_str().unwrap_or("");

    let (mod_prefix, key_part) = raw_id.split_once('.').unwrap_or(("", raw_id));

    let (inferred_layer, canon_grp, inferred_sec): (&'static str, &str, &str) = match mod_prefix {
        "actuator" => {
            if key_part.starts_with("reducer.") {
                ("硬件", "执行器", "减速器参数")
            } else {
                ("硬件", "执行器", "电机参数")
            }
        }
        "board" => ("硬件", "驱动板", "功率与采样"),
        "hw-drivers" => {
            if key_part.starts_with("gateDriver") {
                ("硬件", "驱动板", "栅极驱动器")
            } else if key_part.starts_with("torque") {
                ("硬件", "执行器", "力矩传感器")
            } else {
                ("硬件", "执行器", "编码器")
            }
        }
        "hw-platform" => ("硬件", "驱动板", "时钟与内核"),
        "hw-peripherals" => ("硬件", "驱动板", "采样与外设"),
        "algo-current" => ("算法", "电流环", ""),
        "algo-modulation" => ("算法", "调制器", ""),
        "algo-observer" => ("算法", "观测器", ""),
        "algo-filter" => ("算法", "滤波器", ""),
        "algo-compensator" => ("算法", "补偿器", ""),
        "app-scheduler" => ("应用", "调度器", ""),
        "app-state" => ("应用", "状态机", ""),
        "app-control" => {
            let s = if key_part.starts_with("position") {
                "位置环"
            } else if key_part.starts_with("speed") {
                "速度环"
            } else if key_part.starts_with("torque") {
                "力矩环"
            } else if key_part.starts_with("pd") {
                "PD 阻抗"
            } else {
                "反馈与开环"
            };
            ("应用", "控制环", s)
        }
        "app-communication" => ("应用", "通信", ""),
        "app-calibration" | "cal" => {
            let s = if key_part.contains("electrical_zero") || key_part.starts_with("electricalZero")
                || key_part.contains("zero")
            {
                "电角度零位"
            } else if key_part.contains("friction") {
                "摩擦辨识"
            } else if key_part.contains("ripple") {
                "纹波辨识"
            } else if key_part.contains("ecc")
                || key_part.contains("harm")
                || key_part.starts_with("nonlinear")
            {
                "非线性标定"
            } else {
                ""
            };
            ("应用", "校准", s)
        }
        "app-fault" => ("应用", "故障", ""),
        "app-params" => ("应用", "参数存储", ""),
        _ => {
            let ly = match raw_grp {
                "执行器" | "电机" | "驱动板" | "驱动" | "编码器" | "输出轴编码器"
                | "力矩传感器" | "外设" | "启动服务" => "硬件",
                "电流环" | "调制器" | "观测器" | "滤波器" | "补偿器" => "算法",
                _ => "应用",
            };
            (ly, raw_grp, "")
        }
    };

    let final_layer = match explicit_layer {
        "硬件" => "硬件",
        "算法" => "算法",
        "应用" => "应用",
        _ => inferred_layer,
    };
    let final_grp = if matches!(raw_grp, "驱动" | "外设" | "启动服务" | "校准与辨识参数" | "备份")
    {
        canon_grp.to_owned()
    } else {
        raw_grp.to_owned()
    };
    let final_sec = if !raw_sec.is_empty() {
        raw_sec.to_owned()
    } else {
        inferred_sec.to_owned()
    };
    (final_layer, final_grp, final_sec)
}

fn sdo_group_order_key(group: &str) -> usize {
    [
        "执行器",
        "驱动板",
        "电流环",
        "调制器",
        "观测器",
        "滤波器",
        "补偿器",
        "调度器",
        "状态机",
        "控制环",
        "通信",
        "校准",
        "故障",
        "参数存储",
    ]
    .iter()
    .position(|g| *g == group)
    .unwrap_or(30)
}

fn sdo_section_order_key(section: &str) -> usize {
    [
        "电机参数",
        "减速器参数",
        "编码器",
        "力矩传感器",
        "功率与采样",
        "时钟与内核",
        "采样与外设",
        "栅极驱动器",
        "反馈与开环",
        "力矩环",
        "速度环",
        "位置环",
        "PD 阻抗",
        "电角度零位",
        "编码器非线性标定",
        "非线性标定",
        "摩擦辨识",
        "纹波辨识",
    ]
    .iter()
    .position(|s| *s == section)
    .unwrap_or(30)
}

fn render_sdo_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let entries_path = block["entriesPath"]
        .as_str()
        .unwrap_or("$link/sdoEntries")
        .to_owned();
    let search_ph = block["searchPlaceholder"]
        .as_str()
        .unwrap_or("搜索参数 / 索引…")
        .to_owned();
    let wr_lbl = block["writableLabel"]
        .as_str()
        .unwrap_or("仅可调参数")
        .to_owned();
    let all_obj_lbl = block["allObjectsLabel"]
        .as_str()
        .unwrap_or("全部对象")
        .to_owned();
    let ref_lbl = block["refreshLabel"]
        .as_str()
        .unwrap_or("读取设备")
        .to_owned();
    let sav_lbl = block["saveLabel"]
        .as_str()
        .unwrap_or("保存到 Flash")
        .to_owned();

    let c_hdr = ctx.clone();
    let c_nav = ctx.clone();
    let ep_nav = entries_path.clone();
    let c_tbl = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        // Top Toolbar: Persistent NSH Gallery `Tabs` (spring-traveling capsule thumbs!) + Search + Device actions
        .child({
            let layer_sig = c_hdr.sdo_layer;
            let wr_sig = c_hdr.sdo_writable_only;
            let c_l = c_hdr.clone();
            let c_w = c_hdr.clone();
            let c_rst = c_hdr.clone();
            let c_ref = c_hdr.clone();
            let c_sav = c_hdr.clone();

            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(tabs_bar_reactive(
                            move || layer_sig.get(),
                            &[
                                ("全部", "全部"),
                                ("硬件", "硬件"),
                                ("算法", "算法"),
                                ("应用", "应用"),
                            ],
                            false,
                            false,
                            move |ly| {
                                c_l.sdo_layer.set(ly);
                                c_l.sdo_group.set("全部".into());
                            },
                        ))
                        .child(live_search_box(
                            c_hdr.sdo_search,
                            search_ph.clone(),
                            218.0,
                        ))
                        .child(tabs_bar_reactive(
                            move || {
                                if wr_sig.get() {
                                    "writable".into()
                                } else {
                                    "all".into()
                                }
                            },
                            &[("writable", &wr_lbl), ("all", &all_obj_lbl)],
                            false,
                            false,
                            move |m| c_w.sdo_writable_only.set(m == "writable"),
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(action_btn(
                            "恢复默认",
                            None,
                            BtnTone::Ghost,
                            false,
                            move || {
                                c_rst.call_rtlink(
                                    "sdo.restore_defaults",
                                    json!({}),
                                    Some("已恢复默认参数"),
                                )
                            },
                        ))
                        .child(action_btn(
                            ref_lbl.clone(),
                            Some("refresh"),
                            BtnTone::Outline,
                            false,
                            move || {
                                c_ref.call_rtlink(
                                    "sdo.refresh",
                                    json!({}),
                                    Some("已读取设备参数"),
                                )
                            },
                        ))
                        .child(action_btn(
                            sav_lbl.clone(),
                            Some("database"),
                            BtnTone::Primary,
                            false,
                            move || {
                                c_sav.call_rtlink(
                                    "sdo.save_flash",
                                    json!({}),
                                    Some("参数已写入 Flash"),
                                )
                            },
                        )),
                )
        })
        // Master-detail body: Left category tree rail + Right grouped collapsible SDO table
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                // Left Category Navigation Rail
                .child(
                    scroll()
                        .w(px(142.0))
                        .h_full()
                        .flex_shrink_0()
                        .bg(pal::CARD_BG)
                        .border_r_1()
                        .border_color(pal::BORDER)
                        .child(dynamic(move || {
                            let cur_layer = c_nav.sdo_layer.get();
                            let cur_grp = c_nav.sdo_group.get();
                            let writable_only = c_nav.sdo_writable_only.get();
                            let q = c_nav.sdo_search.get().trim().to_ascii_lowercase();
                            let entries = with_tracked_data(&c_nav, false, false, |dc| {
                                dc.resolve(&ep_nav)
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default()
                            });

                            let mut layer_groups: [Vec<(String, usize)>; 3] =
                                [Vec::new(), Vec::new(), Vec::new()];
                            let mut total_matching = 0usize;

                            for e in &entries {
                                let writable = e["writable"].as_bool() == Some(true);
                                if writable_only && !writable {
                                    continue;
                                }
                                let (ly, grp, sec) = normalize_sdo_hierarchy(e);
                                if cur_layer != "全部" && ly != cur_layer {
                                    continue;
                                }
                                let key = e["id"].as_str().unwrap_or("");
                                let lbl = e["label"].as_str().unwrap_or(key);
                                let idx_str = e["index"].as_str().unwrap_or("-");
                                if !q.is_empty()
                                    && !lbl.to_ascii_lowercase().contains(&q)
                                    && !grp.to_ascii_lowercase().contains(&q)
                                    && !sec.to_ascii_lowercase().contains(&q)
                                    && !key.to_ascii_lowercase().contains(&q)
                                    && !idx_str.to_ascii_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                total_matching += 1;
                                let li = match ly {
                                    "硬件" => 0,
                                    "算法" => 1,
                                    _ => 2,
                                };
                                if let Some(found) =
                                    layer_groups[li].iter_mut().find(|(g, _)| *g == grp)
                                {
                                    found.1 += 1;
                                } else {
                                    layer_groups[li].push((grp, 1));
                                }
                            }
                            for bucket in &mut layer_groups {
                                bucket.sort_by_key(|(g, _)| sdo_group_order_key(g));
                            }

                            let mut nav_col =
                                view().flex().flex_col().w_full().p_1p5().gap_0p5();

                            let is_all = cur_grp == "全部";
                            let c_all = c_nav.clone();
                            nav_col = nav_col.child(
                                button()
                                    .selected(is_all)
                                    .relative()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .h(px(27.0))
                                    .px_2p5()
                                    .rounded(px(5.0))
                                    .cursor(Cursor::Pointer)
                                    .bg(if is_all {
                                        pal::SIDEBAR_ACTIVE
                                    } else {
                                        AdaptiveColor::TRANSPARENT
                                    })
                                    .hover(|h| {
                                        if !is_all {
                                            h.bg(pal::SIDEBAR_HOVER)
                                        } else {
                                            h
                                        }
                                    })
                                    .on_press(move || c_all.sdo_group.set("全部".into()))
                                    .child(
                                        text("全部参数")
                                            .text_xs()
                                            .font_weight(if is_all {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if is_all {
                                                pal::BRAND_INK
                                            } else {
                                                pal::TEXT_SECONDARY
                                            }),
                                    )
                                    .child(
                                        text(format!("{total_matching}"))
                                            .app_class("tabular-nums")
                                            .text_xs()
                                            .text_color(if is_all {
                                                pal::BRAND_INK
                                            } else {
                                                pal::TEXT_FAINT
                                            }),
                                    ),
                            );

                            for (li, ly_title) in ["硬件", "算法", "应用"].into_iter().enumerate()
                            {
                                if layer_groups[li].is_empty() {
                                    continue;
                                }
                                nav_col = nav_col.child(
                                    view()
                                        .pt_2()
                                        .pb_0p5()
                                        .px_2()
                                        .child(
                                            text(ly_title)
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(pal::TEXT_FAINT),
                                        ),
                                );
                                for (grp_name, cnt) in &layer_groups[li] {
                                    let is_sel = cur_grp == *grp_name;
                                    let g_click = grp_name.clone();
                                    let c_g = c_nav.clone();
                                    nav_col = nav_col.child(
                                        button()
                                            .selected(is_sel)
                                            .relative()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .w_full()
                                            .h(px(26.0))
                                            .px_2p5()
                                            .rounded(px(5.0))
                                            .cursor(Cursor::Pointer)
                                            .bg(if is_sel {
                                                pal::SIDEBAR_ACTIVE
                                            } else {
                                                AdaptiveColor::TRANSPARENT
                                            })
                                            .hover(|h| {
                                                if !is_sel {
                                                    h.bg(pal::SIDEBAR_HOVER)
                                                } else {
                                                    h
                                                }
                                            })
                                            .on_press(move || c_g.sdo_group.set(g_click.clone()))
                                            .when(is_sel, |b| {
                                                b.child(
                                                    view()
                                                        .absolute()
                                                        .left(px(1.5))
                                                        .top(px(6.0))
                                                        .bottom(px(6.0))
                                                        .w(px(2.5))
                                                        .rounded_full()
                                                        .bg(pal::BRAND_INK),
                                                )
                                            })
                                            .child(
                                                text(grp_name.clone())
                                                    .text_xs()
                                                    .font_weight(if is_sel {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(if is_sel {
                                                        pal::TEXT_PRIMARY
                                                    } else {
                                                        pal::TEXT_SECONDARY
                                                    }),
                                            )
                                            .child(
                                                text(format!("{cnt}"))
                                                    .app_class("tabular-nums")
                                                    .text_xs()
                                                    .text_color(if is_sel {
                                                        pal::BRAND_INK
                                                    } else {
                                                        pal::TEXT_FAINT
                                                    }),
                                            ),
                                    );
                                }
                            }

                            nav_col.into_element()
                        })),
                )
                // Right Grouped & Collapsible SDO Table
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .h_full()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .px_3()
                                .py_1p5()
                                .bg(pal::MUTED_BG)
                                .border_b_1()
                                .border_color(pal::BORDER)
                                .child(
                                    text("参数名称")
                                        .flex_1()
                                        .min_w(px(110.0))
                                        .pr_2()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_MUTED),
                                )
                                .child(
                                    text("当前值")
                                        .w(px(176.0))
                                        .flex_shrink_0()
                                        .pr_2()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_MUTED),
                                )
                                .child(
                                    text("允许范围")
                                        .w(px(92.0))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_MUTED),
                                )
                                .child(
                                    text("索引")
                                        .w(px(96.0))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_MUTED),
                                ),
                        )
                        .child(
                            scroll()
                                .flex_1()
                                .w_full()
                                .child(dynamic(move || {
                                    let layer_filter = c_tbl.sdo_layer.get();
                                    let grp_filter = c_tbl.sdo_group.get();
                                    let collapsed_set = c_tbl.sdo_collapsed.get();
                                    let q = c_tbl.sdo_search.get().trim().to_ascii_lowercase();
                                    let writable_only = c_tbl.sdo_writable_only.get();
                                    let entries = with_tracked_data(&c_tbl, false, false, |dc| {
                                        dc.resolve(&entries_path)
                                            .as_array()
                                            .cloned()
                                            .unwrap_or_default()
                                    });

                                    // Partition matching entries into ordered `(section_key, layer, heading, Vec<Value>)` buckets
                                    let mut buckets: Vec<(String, &'static str, String, Vec<Value>)> =
                                        Vec::new();
                                    let mut shown = 0usize;

                                    for entry in entries {
                                        let writable = entry["writable"].as_bool() == Some(true);
                                        if writable_only && !writable {
                                            continue;
                                        }
                                        let (ly, grp, sec) = normalize_sdo_hierarchy(&entry);
                                        if layer_filter != "全部" && ly != layer_filter {
                                            continue;
                                        }
                                        if grp_filter != "全部" && grp != grp_filter {
                                            continue;
                                        }
                                        let key = entry["id"].as_str().unwrap_or("").to_owned();
                                        let lbl =
                                            entry["label"].as_str().unwrap_or(&key).to_owned();
                                        let idx_str =
                                            entry["index"].as_str().unwrap_or("-").to_owned();
                                        if !q.is_empty()
                                            && !lbl.to_ascii_lowercase().contains(&q)
                                            && !grp.to_ascii_lowercase().contains(&q)
                                            && !sec.to_ascii_lowercase().contains(&q)
                                            && !key.to_ascii_lowercase().contains(&q)
                                            && !idx_str.to_ascii_lowercase().contains(&q)
                                        {
                                            continue;
                                        }

                                        shown += 1;
                                        let heading = if sec.is_empty() {
                                            grp.clone()
                                        } else if grp_filter != "全部" {
                                            sec.clone()
                                        } else {
                                            format!("{grp} · {sec}")
                                        };
                                        let bucket_id = format!("{ly}::{grp}::{sec}");
                                        if let Some(b) =
                                            buckets.iter_mut().find(|(id, ..)| *id == bucket_id)
                                        {
                                            b.3.push(entry);
                                        } else {
                                            buckets.push((bucket_id, ly, heading, vec![entry]));
                                        }
                                    }

                                    if shown == 0 {
                                        return view()
                                            .p_6()
                                            .child(
                                                text("没有匹配的参数项")
                                                    .text_xs()
                                                    .text_color(pal::TEXT_MUTED),
                                            )
                                            .into_element();
                                    }

                                    buckets.sort_by_key(|(id, ly, ..)| {
                                        let l_ord = match *ly {
                                            "硬件" => 0,
                                            "算法" => 1,
                                            _ => 2,
                                        };
                                        let grp_part =
                                            id.split("::").nth(1).unwrap_or("");
                                        let sec_part =
                                            id.split("::").nth(2).unwrap_or("");
                                        (
                                            l_ord,
                                            sdo_group_order_key(grp_part),
                                            sdo_section_order_key(sec_part),
                                        )
                                    });

                                    let mut rows = view().flex().flex_col().w_full();

                                    for (bucket_id, ly, heading, items) in buckets {
                                        let is_collapsed =
                                            q.is_empty() && collapsed_set.contains(&bucket_id);
                                        let bid_toggle = bucket_id.clone();
                                        let col_sig = c_tbl.sdo_collapsed;
                                        let cnt = items.len();

                                        rows = rows.child(
                                            view()
                                                .focusable(true)
                                                .role(AccessibilityRole::Button)
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .px_3()
                                                .py_1p5()
                                                .bg(pal::CARD_SUBTLE)
                                                .border_b_1()
                                                .border_color(pal::BORDER)
                                                .cursor(Cursor::Pointer)
                                                .hover(|h| h.bg(pal::HOVER_SURFACE))
                                                .on_press(move || {
                                                    let mut next = col_sig.get_untracked();
                                                    if !next.remove(&bid_toggle) {
                                                        next.insert(bid_toggle.clone());
                                                    }
                                                    col_sig.set(next);
                                                })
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
                                                                12.0,
                                                            )
                                                            .text_color(pal::TEXT_MUTED),
                                                        )
                                                        .when(grp_filter == "全部", |r| {
                                                            r.child(
                                                                view()
                                                                    .px_1p5()
                                                                    .py_0p5()
                                                                    .rounded(px(4.0))
                                                                    .bg(pal::MUTED_BG)
                                                                    .child(
                                                                        text(ly)
                                                                            .text_xs()
                                                                            .text_color(
                                                                                pal::TEXT_MUTED,
                                                                            ),
                                                                    ),
                                                            )
                                                        })
                                                        .child(
                                                            text(heading)
                                                                .text_xs()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(pal::TEXT_PRIMARY),
                                                        ),
                                                )
                                                .child(
                                                    text(format!("{cnt}"))
                                                        .text_xs()
                                                        .font_family(pal::FONT_MONO)
                                                        .text_color(pal::TEXT_FAINT),
                                                ),
                                        );

                                        if is_collapsed {
                                            continue;
                                        }

                                        for entry in items {
                                            let writable =
                                                entry["writable"].as_bool() == Some(true);
                                            let key =
                                                entry["id"].as_str().unwrap_or("").to_owned();
                                            let lbl = entry["label"]
                                                .as_str()
                                                .unwrap_or(&key)
                                                .to_owned();
                                            let idx_str = entry["index"]
                                                .as_str()
                                                .unwrap_or("-")
                                                .to_owned();
                                            let unit =
                                                entry["unit"].as_str().unwrap_or("").to_owned();
                                            let min = entry["min"].as_f64();
                                            let excl =
                                                entry["exclusiveMin"].as_bool().unwrap_or(false);
                                            let max = entry["max"].as_f64();
                                            let range_txt = format_range_bounds(min, excl, max);
                                            let cur_val = &entry["value"];
                                            let opts_obj = entry["options"].as_object();

                                            let val_cell = if writable {
                                                if let Some(map) =
                                                    opts_obj.filter(|m| !m.is_empty())
                                                {
                                                    let dd_opts: Vec<Value> = map
                                                        .iter()
                                                        .map(|(k, v)| {
                                                            let val_v = k
                                                                .parse::<i64>()
                                                                .map(|i| json!(i))
                                                                .unwrap_or_else(|_| json!(k));
                                                            json!({
                                                                "value": val_v,
                                                                "label": v.as_str().unwrap_or(k)
                                                            })
                                                        })
                                                        .collect();
                                                    let c_wr = c_tbl.clone();
                                                    let k_wr = key.clone();
                                                    dropdown_select(
                                                        cur_val,
                                                        &dd_opts,
                                                        "-",
                                                        166.0,
                                                        move |v| {
                                                            c_wr.call_rtlink(
                                                                "sdo.write",
                                                                json!({"key": k_wr, "value": v}),
                                                                None,
                                                            );
                                                        },
                                                    )
                                                } else {
                                                    let c_wr = c_tbl.clone();
                                                    let k_wr = key.clone();
                                                    let num_v = cur_val.as_f64().or_else(|| {
                                                        cur_val
                                                            .as_bool()
                                                            .map(|b| if b { 1.0 } else { 0.0 })
                                                    });
                                                    view()
                                                        .w_full()
                                                        .child(num_input_box(
                                                            num_v,
                                                            &unit,
                                                            min,
                                                            excl,
                                                            max,
                                                            false,
                                                            move |n| {
                                                                c_wr.call_rtlink(
                                                                    "sdo.write",
                                                                    json!({"key": k_wr, "value": n}),
                                                                    None,
                                                                );
                                                            },
                                                        ))
                                                        .into_element()
                                                }
                                            } else if opts_obj.is_none_or(|m| m.is_empty())
                                                && let Some(num_v) = cur_val.as_f64()
                                            {
                                                let (disp_n, disp_u, _) =
                                                    format_si_scaled(Some(num_v), &unit);
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .px_2p5()
                                                    .h(px(28.0))
                                                    .rounded(px(5.0))
                                                    .bg(pal::MUTED_BG)
                                                    .child(
                                                        text(disp_n)
                                                            .text_xs()
                                                            .font_family(pal::FONT_MONO)
                                                            .text_color(pal::TEXT_SECONDARY),
                                                    )
                                                    .when(!disp_u.is_empty(), |r| {
                                                        r.child(
                                                            text(disp_u)
                                                                .text_xs()
                                                                .font_family(pal::FONT_MONO)
                                                                .text_color(pal::TEXT_FAINT),
                                                        )
                                                    })
                                                    .into_element()
                                            } else {
                                                let clean_disp = format_enum_or_value(
                                                    cur_val,
                                                    Some(&entry["options"]),
                                                );
                                                view()
                                                    .px_2p5()
                                                    .py_1()
                                                    .rounded(px(5.0))
                                                    .bg(pal::MUTED_BG)
                                                    .child(
                                                        text(clean_disp)
                                                            .text_xs()
                                                            .text_color(pal::TEXT_SECONDARY),
                                                    )
                                                    .into_element()
                                            };

                                            rows = rows.child(
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .px_3()
                                                    .py_1p5()
                                                    .border_b_1()
                                                    .border_color(pal::BORDER)
                                                    .hover(|h| h.bg(pal::CARD_SUBTLE))
                                                    .child(
                                                        text(lbl)
                                                            .flex_1()
                                                            .min_w(px(110.0))
                                                            .pr_2()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(pal::TEXT_PRIMARY),
                                                    )
                                                    .child(
                                                        view()
                                                            .w(px(176.0))
                                                            .flex_shrink_0()
                                                            .pr_2()
                                                            .child(val_cell),
                                                    )
                                                    .child(
                                                        text(range_txt)
                                                            .w(px(92.0))
                                                            .flex_shrink_0()
                                                            .text_xs()
                                                            .font_family(pal::FONT_MONO)
                                                            .text_color(pal::TEXT_FAINT),
                                                    )
                                                    .child(
                                                        text(idx_str)
                                                            .w(px(96.0))
                                                            .flex_shrink_0()
                                                            .text_xs()
                                                            .font_family(pal::FONT_MONO)
                                                            .text_color(pal::TEXT_FAINT),
                                                    ),
                                            );
                                        }
                                    }

                                    rows.into_element()
                                })),
                        ),
                ),
        )
        .into_element()
}

fn render_workflow_list_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let wf_path = block["workflowsPath"]
        .as_str()
        .unwrap_or("$link/workflows")
        .to_owned();
    let focus_panel = block["focusPanelOnStart"].as_str().map(str::to_owned);
    let fast_sig = ctx.link_fast;

    let c_memo = ctx.clone();
    let skeleton = computed(move || {
        with_tracked_data(&c_memo, true, false, |dc| {
            dc.resolve(&wf_path)
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    json!({
                        "step": w["step"],
                        "id": w["id"],
                        "title": w["title"],
                        "phase": w["phase"],
                        "confirmLabel": w["confirmLabel"],
                        "discardLabel": w["discardLabel"]
                    })
                })
                .collect::<Vec<Value>>()
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let items = skeleton.get();
        if items.is_empty() {
            return text("未配置工作流")
                .text_xs()
                .text_color(pal::TEXT_MUTED)
                .into_element();
        }

        let mut stack = view().flex().flex_col().w_full().gap_2();
        for (idx, wf) in items.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("").to_owned();
            let step = wf["step"].as_u64().unwrap_or((idx + 1) as u64);
            let title = wf["title"].as_str().unwrap_or("").to_owned();
            let phase = wf["phase"].as_str().unwrap_or("idle").to_owned();
            let confirm_lbl = wf["confirmLabel"].as_str().unwrap_or("确认").to_owned();
            let discard_lbl = wf["discardLabel"].as_str().unwrap_or("取消").to_owned();

            let c1 = c.clone();
            let c2 = c.clone();
            let id1 = wf_id.clone();
            let id2 = wf_id;
            let fp_cp = focus_panel.clone();

            let actions = match phase.as_str() {
                "running" => action_btn("中止", None, BtnTone::Danger, false, move || {
                    c1.call_rtlink("workflow.discard", json!({"id": id1}), None);
                }),
                "pending_confirm" => view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(action_btn(
                        confirm_lbl,
                        Some("check"),
                        BtnTone::Primary,
                        false,
                        move || {
                            c1.call_rtlink(
                                "workflow.confirm",
                                json!({"id": id1}),
                                Some("结果已保存"),
                            );
                        },
                    ))
                    .child(action_btn(
                        discard_lbl,
                        None,
                        BtnTone::Danger,
                        false,
                        move || {
                            c2.call_rtlink("workflow.discard", json!({"id": id2}), None);
                        },
                    ))
                    .into_element(),
                _ => {
                    let lbl = if phase == "committed" { "重新执行" } else { "执行" };
                    action_btn(lbl, None, BtnTone::Outline, false, move || {
                        if let Some(ref panel) = fp_cp {
                            c1.focus_or_open_dock_panel(None, panel);
                        }
                        c1.call_rtlink("workflow.start", json!({"id": id1}), None);
                    })
                }
            };

            stack = stack.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(pal::CARD_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .size(px(20.0))
                                            .rounded_full()
                                            .bg(if phase == "committed" {
                                                pal::SUCCESS_SOFT
                                            } else {
                                                pal::MUTED_BG
                                            })
                                            .child(
                                                text(step.to_string())
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if phase == "committed" {
                                                        pal::SUCCESS
                                                    } else {
                                                        pal::TEXT_SECONDARY
                                                    }),
                                            ),
                                    )
                                    .child(
                                        text(title)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                            )
                            .child(actions),
                    )
                    .when(phase == "running" || phase == "pending_confirm", |card| {
                        card.child(dynamic(move || {
                            let cur = &fast_sig.get()["workflows"][idx];
                            let pct = cur["progressPct"].as_u64().unwrap_or(0).min(100) as f32;
                            let pts = cur["scatterCount"].as_u64().unwrap_or(0);
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .gap_1()
                                .child(
                                    view()
                                        .w_full()
                                        .h(px(5.0))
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
                                    text(format!("{pct:.0}% · {pts}"))
                                        .text_xs()
                                        .text_color(pal::TEXT_FAINT),
                                )
                                .into_element()
                        }))
                    }),
            );
        }
        stack.into_element()
    })
    .into_element()
}

fn render_log_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"]
        .as_str()
        .unwrap_or("$link/logs")
        .to_owned();
    let c_rows = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(
            scroll()
                .flex_1()
                .w_full()
                .child(dynamic(move || {
                    let logs = with_tracked_data(&c_rows, true, false, |dc| {
                        dc.resolve(&rows_path)
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                    });
                    let mut list = view().flex().flex_col().w_full();
                    for entry in logs {
                        let t = entry["timeS"].as_f64().unwrap_or(0.0);
                        let lvl = entry["level"].as_str().unwrap_or("info");
                        let src = entry["source"].as_str().unwrap_or("-");
                        let msg = entry["message"].as_str().unwrap_or("");
                        let lvl_c = match lvl {
                            "warn" => pal::WARNING,
                            "error" | "danger" => pal::DANGER,
                            _ => pal::TEXT_FAINT,
                        };
                        list = list.child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_1()
                                .border_b_1()
                                .border_color(pal::BORDER)
                                .child(
                                    text(format!("{t:6.2}s"))
                                        .w(px(54.0))
                                        .text_xs()
                                        .text_color(pal::TEXT_FAINT),
                                )
                                .child(
                                    text(src.to_owned())
                                        .w(px(70.0))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(lvl_c),
                                )
                                .child(
                                    text(msg.to_owned())
                                        .flex_1()
                                        .text_xs()
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        );
                    }
                    list.into_element()
                })),
        )
        .into_element()
}

fn render_stats_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"]
        .as_str()
        .unwrap_or("$scope/statsRows")
        .to_owned();
    let headers: Vec<String> = block["headers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let col_count = headers.len().max(1);
    let first_hdr = headers.first().cloned().unwrap_or_default();
    let rest_hdrs: Vec<String> = headers.into_iter().skip(1).collect();

    let c_rows = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_1p5()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(first_hdr)
                        .w(px(124.0))
                        .flex_shrink_0()
                        .pr_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED),
                )
                .children(rest_hdrs.into_iter().map(|h| {
                    text(h)
                        .flex_1()
                        .min_w(px(52.0))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED)
                })),
        )
        .child(
            scroll()
                .flex_1()
                .w_full()
                .child(dynamic(move || {
                    let rows = with_tracked_data(&c_rows, false, true, |dc| {
                        dc.resolve(&rows_path)
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                    });
                    if rows.is_empty() {
                        return view()
                            .p_4()
                            .child(
                                text("暂无波形统计数据")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                            .into_element();
                    }
                    let mut list = view().flex().flex_col().w_full();
                    for r in rows {
                        let cells = r["cells"].as_array().cloned().unwrap_or_default();
                        let mut row_v = view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px_3()
                            .py_1p5()
                            .border_b_1()
                            .border_color(pal::BORDER);
                        for i in 0..col_count {
                            let txt = cells
                                .get(i)
                                .and_then(Value::as_str)
                                .unwrap_or("-")
                                .to_owned();
                            if i == 0 {
                                row_v = row_v.child(
                                    text(txt)
                                        .w(px(124.0))
                                        .flex_shrink_0()
                                        .pr_1p5()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                );
                            } else {
                                row_v = row_v.child(
                                    text(txt)
                                        .flex_1()
                                        .min_w(px(52.0))
                                        .text_xs()
                                        .text_color(pal::TEXT_SECONDARY),
                                );
                            }
                        }
                        list = list.child(row_v);
                    }
                    list.into_element()
                })),
        )
        .into_element()
}

fn render_waveform_preview_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let shape_path = block["shapePath"]
        .as_str()
        .unwrap_or("$link/excitation/shape")
        .to_owned();
    let amp_path = block["amplitudePath"]
        .as_str()
        .unwrap_or("$link/excitation/amplitude")
        .to_owned();
    let off_path = block["offsetPath"]
        .as_str()
        .unwrap_or("$link/excitation/offset")
        .to_owned();
    let freq_path = block["freqPath"]
        .as_str()
        .unwrap_or("$link/excitation/frequencyHz")
        .to_owned();
    let h_px = block["height"].as_f64().unwrap_or(112.0) as f32;
    let box_w = signal(240.0_f32);
    let c = ctx.clone();

    view()
        .w_full()
        .h(px(h_px))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            let w = b.size.width.0.max(180.0);
            if (w - box_w.get_untracked()).abs() >= 2.0 {
                box_w.set(w);
            }
        })
        .child(
            canvas(move || {
                let (shape, amp, off, freq) = with_tracked_data(&c, false, false, |dc| {
                    let s = dc
                        .resolve(&shape_path)
                        .as_str()
                        .unwrap_or("sine")
                        .to_owned();
                    let a = dc.resolve(&amp_path).as_f64().unwrap_or(2.0);
                    let o = dc.resolve(&off_path).as_f64().unwrap_or(0.0);
                    let f = dc.resolve(&freq_path).as_f64().unwrap_or(1.0);
                    (s, a, o, f)
                });
                paint_waveform_preview_canvas(box_w.get(), h_px, &shape, amp, off, freq, dark())
            })
            .w_full()
            .h_full(),
        )
        .into_element()
}

fn render_foc_timing_diagram_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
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
    let anim_sig = signal((0.18_f64, 0.35_f64)); // (anim_frac, mod_phase)

    // Leak-free ~35 fps animation ticker (stops automatically when block unmounts via `on_cleanup`)
    {
        let alive = Rc::new(std::cell::Cell::new(true));
        let alive_clean = Rc::clone(&alive);
        cleanup(move || {
            alive_clean.set(false);
        });

        fn schedule_foc_tick(
            alive: Rc<std::cell::Cell<bool>>,
            playing: Signal<bool>,
            dragging: Signal<bool>,
            anim: Signal<(f64, f64)>,
        ) {
            if !alive.get() {
                return;
            }
            let _ = set_timeout(Duration::from_millis(30), move || {
                if !alive.get() {
                    return;
                }
                if playing.get_untracked() && !dragging.get_untracked() {
                    let (af, mp) = anim.get_untracked();
                    anim.set(((af + 0.0085).rem_euclid(1.0), (mp + 0.032) % std::f64::consts::TAU));
                }
                schedule_foc_tick(alive, playing, dragging, anim);
            });
        }

        schedule_foc_tick(alive, playing_sig, dragging_sig, anim_sig);
    }

    let drag_anchor = Rc::new(std::cell::Cell::new((0.0_f32, default_start)));
    let da_grant = Rc::clone(&drag_anchor);
    let da_move = Rc::clone(&drag_anchor);
    let c = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        // Compact NSH Gallery interactive control bar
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
                        .child(tabs_bar_reactive(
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
                            &[
                                ("micro", "微观时序"),
                                ("std", "标准"),
                                ("env", "基波包络"),
                            ],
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
        // Interactive zoomable & draggable dynamic waveform canvas
        .child(
            view()
                .w_full()
                .h(px(h_px))
                .rounded(px(8.0))
                .overflow_hidden()
                .cursor(Cursor::EwResize)
                .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    let w = b.size.width.0.max(360.0);
                    if (w - box_w.get_untracked()).abs() >= 2.0 {
                        box_w.set(w);
                    }
                })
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
                    let (_, plot_w) = foc_timing_plot_x_bounds(box_w.get_untracked());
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
                    let (pad_l, plot_w) = foc_timing_plot_x_bounds(box_w.get_untracked());
                    let (mut u0, mut sp) = vp_sig.get_untracked();
                    if dx.abs() > 0.1 {
                        u0 += (f64::from(dx) / f64::from(plot_w.max(80.0))) * sp * 0.85;
                    }
                    if dy.abs() > 0.1 {
                        let mx = hover_x_sig
                            .get_untracked()
                            .unwrap_or(pad_l + plot_w * 0.5);
                        let frac = f64::from(((mx - pad_l) / plot_w.max(80.0)).clamp(0.0, 1.0));
                        let anchor_u = u0 + frac * sp;
                        let factor = (1.0 + f64::from(dy).clamp(-40.0, 40.0) * 0.014).clamp(0.65, 1.55);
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
                        let vp = FocTimingViewport {
                            u_start,
                            u_span,
                            anim_frac,
                            mod_phase,
                            playing: playing_sig.get(),
                            hover_x: hover_x_sig.get(),
                        };
                        paint_foc_timing_canvas(box_w.get(), h_px, pwm_hz, div, dt_ns, vp, dark())
                    })
                    .w_full()
                    .h_full(),
                ),
        )
        .into_element()
}

fn render_oscilloscope_block(ctx: &StudioCtx) -> AnyElement {
    let chart_size = signal((820.0_f64, 420.0_f64));
    let hover_x = signal(None::<f64>);
    let last_reported_px = Rc::new(RefCell::new(0u32));
    let last_wheel = Rc::new(RefCell::new(Instant::now() - Duration::from_secs(1)));

    let scope_sig = ctx.scope_frame;
    let link_fast_sig = ctx.link_fast;
    let link_full_sig = ctx.link_full;

    let active_tab_memo = computed(move || {
        scope_sig.get()["activeTab"]
            .as_str()
            .unwrap_or("main")
            .to_owned()
    });
    let win_key_memo = computed(move || {
        let win_s = scope_sig.get()["windowS"].as_f64().unwrap_or(2.0);
        if (win_s - 0.5).abs() < 0.05 {
            "0.5".to_owned()
        } else if (win_s - 2.0).abs() < 0.05 {
            "2".to_owned()
        } else if (win_s - 5.0).abs() < 0.05 {
            "5".to_owned()
        } else if (win_s - 10.0).abs() < 0.05 {
            "10".to_owned()
        } else {
            String::new()
        }
    });
    let scale_mode_memo = computed(move || {
        scope_sig.get()["scaleMode"]
            .as_str()
            .unwrap_or("dual")
            .to_owned()
    });
    let trig_mode_memo = computed(move || {
        scope_sig.get()["trigger"]["mode"]
            .as_str()
            .unwrap_or("auto")
            .to_owned()
    });
    let trig_edge_memo = computed(move || {
        scope_sig.get()["trigger"]["edge"]
            .as_str()
            .unwrap_or("rising")
            .to_owned()
    });

    let toolbar_memo = computed(move || {
        let fr = scope_sig.get();
        let conn = link_fast_sig.get()["connected"].as_bool() == Some(true);
        let sample_hz = link_full_sig.get()["connection"]["sampleHz"]
            .as_f64()
            .unwrap_or(1000.0);
        let active_id = fr["activeTab"].as_str().unwrap_or("main");
        let active_kind = fr["tabs"]
            .as_array()
            .and_then(|arr| arr.iter().find(|t| t["id"].as_str() == Some(active_id)))
            .and_then(|t| t["kind"].as_str())
            .unwrap_or("time");
        json!({
            "online": conn && fr["paused"].as_bool() != Some(true),
            "sampleHz": sample_hz,
            "paused": fr["paused"],
            "singleArmed": fr["singleArmed"],
            "activeKind": active_kind,
            "tabs": fr["tabs"],
            "trigLevel": fr["trigger"]["level"],
            "hasCursors": fr["hasCursors"],
            "userCustomizedChannels": fr["userCustomizedChannels"],
            "chipSkeleton": fr["channelChips"].as_array().into_iter().flatten().map(|ch| {
                json!({
                    "id": ch["id"],
                    "label": ch["label"],
                    "unit": ch["unit"],
                    "colorIndex": ch["colorIndex"],
                    "active": ch["active"]
                })
            }).collect::<Vec<_>>()
        })
    });

    let trig_dd_memo = computed(move || {
        let fr = scope_sig.get();
        json!({
            "channel": fr["trigger"]["channel"],
            "options": fr["trigger"]["options"]
        })
    });

    let rendered_drawing = computed(move || {
        let plot_doc = scope_sig.get()["plot"].clone();
        let (w, h) = chart_size.get();
        let (painter, readout) = paint_oscilloscope_canvas(&plot_doc, w, h, dark(), hover_x.get());
        (painter.finish(), readout)
    });
    let readout_sig = computed(move || rendered_drawing.get().1);

    let c_top = ctx.clone();
    let c_layout = ctx.clone();
    let c_click = ctx.clone();
    let c_wheel = ctx.clone();
    let c_cur = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(dynamic(move || {
            let meta = toolbar_memo.get();
            let online = meta["online"].as_bool() == Some(true);
            let sample_hz = meta["sampleHz"].as_f64().unwrap_or(1000.0);
            let paused = meta["paused"].as_bool() == Some(true);
            let single_armed = meta["singleArmed"].as_bool() == Some(true);
            let tabs_arr = meta["tabs"].as_array().cloned().unwrap_or_default();
            let has_cursors = meta["hasCursors"].as_bool() == Some(true);
            let active_kind = meta["activeKind"].as_str().unwrap_or("time");
            let has_closable = tabs_arr
                .iter()
                .any(|t| t["closable"].as_bool() == Some(true));

            let tab_strip = if !has_closable && !tabs_arr.is_empty() {
                let pairs: Vec<(&str, &str)> = tabs_arr
                    .iter()
                    .filter_map(|t| {
                        let id = t["id"].as_str()?;
                        let lbl = t["title"].as_str().unwrap_or(id);
                        Some((id, lbl))
                    })
                    .collect();
                let c_sel = c_top.clone();
                view()
                    .child(underline_tabs_bar_reactive(
                        move || active_tab_memo.get(),
                        &pairs,
                        false,
                        move |tid_sel| {
                            c_sel.call_rtscope(json!({"action": "select_tab", "tabId": tid_sel}));
                        },
                    ))
                    .into_element()
            } else {
                let mut strip = view().flex().flex_row().flex_wrap().items_center().gap_1();
                let cur_act = active_tab_memo.get();
                for t in &tabs_arr {
                    let tid = t["id"].as_str().unwrap_or("").to_owned();
                    let tlbl = t["title"].as_str().unwrap_or(&tid).to_owned();
                    let closable = t["closable"].as_bool() == Some(true);
                    let is_act = tid == cur_act;
                    let c_sel = c_top.clone();
                    let c_cls = c_top.clone();
                    let tid_sel = tid.clone();
                    let tid_cls = tid;

                    let mut pill = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .rounded_full()
                        .bg(if is_act { pal::THUMB_BG } else { pal::TRACK_BG })
                        .border_1()
                        .border_color(if is_act {
                            pal::CONTROL_BORDER
                        } else {
                            AdaptiveColor::TRANSPARENT
                        })
                        .child(
                            button()
                                .px_2p5()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    c_sel.call_rtscope(
                                        json!({"action": "select_tab", "tabId": tid_sel}),
                                    );
                                })
                                .child(
                                    text(tlbl)
                                        .text_xs()
                                        .font_weight(if is_act {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if is_act {
                                            pal::TEXT_PRIMARY
                                        } else {
                                            pal::TEXT_MUTED
                                        }),
                                ),
                        );
                    if closable {
                        pill = pill.child(
                            button()
                                .pr_2()
                                .h(px(24.0))
                                .flex()
                                .items_center()
                                .cursor(Cursor::Pointer)
                                .on_press(move || {
                                    c_cls.call_rtscope(
                                        json!({"action": "close_tab", "tabId": tid_cls}),
                                    );
                                })
                                .child(text("×").text_xs().text_color(pal::TEXT_FAINT)),
                        );
                    }
                    strip = strip.child(pill);
                }
                strip.into_element()
            };

            let c_hz = c_top.clone();
            let c_pause = c_top.clone();
            let c_sng = c_top.clone();
            let c_cur_t = c_top.clone();
            let c_clr = c_top.clone();
            let c_csv = c_top.clone();
            let c_win = c_top.clone();
            let c_scl = c_top.clone();

            let row1 = view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_1p5()
                .bg(pal::CARD_BG)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(tab_strip)
                        .child(view().w(px(98.0)).child(num_input_box(
                            Some(sample_hz),
                            "Hz",
                            Some(10.0),
                            false,
                            Some(50_000.0),
                            false,
                            move |n| {
                                c_hz.call_rtlink("conn.set", json!({"sampleHz": n}), None);
                            },
                        ))),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .when(active_kind == "time", |r| {
                            r.child(tabs_bar_reactive(
                                move || win_key_memo.get(),
                                &[("0.5", "0.5s"), ("2", "2s"), ("5", "5s"), ("10", "10s")],
                                true,
                                false,
                                move |w| {
                                    if let Ok(v) = w.parse::<f64>() {
                                        c_win.call_rtscope(
                                            json!({"action": "set_window_s", "windowS": v}),
                                        );
                                    }
                                },
                            ))
                            .child(tabs_bar_reactive(
                                move || scale_mode_memo.get(),
                                &[
                                    ("dual", "双轴"),
                                    ("normalized", "归一化"),
                                    ("single", "单轴"),
                                ],
                                true,
                                false,
                                move |m| {
                                    c_scl.call_rtscope(
                                        json!({"action": "set_scale_mode", "scaleMode": m}),
                                    );
                                },
                            ))
                        })
                        .child(compact_btn(
                            if paused { "恢复" } else { "冻结" },
                            paused,
                            move || c_pause.call_rtscope(json!({"action": "toggle_pause"})),
                        ))
                        .child(compact_btn(
                            if single_armed { "触发中…" } else { "单次" },
                            single_armed,
                            move || c_sng.call_rtscope(json!({"action": "arm_single"})),
                        ))
                        .child(compact_btn("A/B 游标", has_cursors, move || {
                            c_cur_t.call_rtscope(json!({"action": "toggle_cursors"}))
                        }))
                        .child(compact_btn("清空", false, move || {
                            c_clr.call_rtscope(json!({"action": "clear"}))
                        }))
                        .child(compact_btn("导出 CSV", false, move || {
                            c_csv.call_rtscope(json!({"action": "export_csv"}))
                        }))
                        .child(status_badge(
                            if online { "在线" } else { "离线" },
                            if online { "success" } else { "neutral" },
                        )),
                );

            let mut header_col = view().flex().flex_col().w_full().child(row1);

            if active_kind != "model" {
                let t_lvl = meta["trigLevel"].as_f64().unwrap_or(0.0);

                let c_tm = c_top.clone();
                let c_tc = c_top.clone();
                let c_te = c_top.clone();
                let c_tl = c_top.clone();
                let c_ta = c_top.clone();

                let chips = meta["chipSkeleton"].as_array().cloned().unwrap_or_default();
                let mut chip_row = view().flex().flex_row().flex_wrap().items_center().gap_1p5();
                for (c_idx, ch) in chips.iter().enumerate() {
                    let cid = ch["id"].as_str().unwrap_or("").to_owned();
                    let clbl = ch["label"].as_str().unwrap_or(&cid).to_owned();
                    let cunit = ch["unit"].as_str().unwrap_or("").to_owned();
                    let active = ch["active"].as_bool() == Some(true);
                    let pal_idx = ch["colorIndex"]
                        .as_u64()
                        .map(|v| v as usize)
                        .unwrap_or(c_idx);
                    let [lr, lg, lb] = pal::scope_rgb(false, pal_idx);
                    let [dr, dg, db] = pal::scope_rgb(true, pal_idx);
                    let lc = ((lr as u32) << 16) | ((lg as u32) << 8) | (lb as u32);
                    let dc_u = ((dr as u32) << 16) | ((dg as u32) << 8) | (db as u32);
                    let ch_col = AdaptiveColor::rgb(lc, dc_u);

                    let c_tog = c_top.clone();
                    let cid_press = cid;

                    chip_row = chip_row.child(
                        button()
                            .selected(active)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .h(px(23.0))
                            .px_2()
                            .rounded_full()
                            .cursor(Cursor::Pointer)
                            .bg(if active { pal::CARD_BG } else { pal::MUTED_BG })
                            .border_1()
                            .border_color(if active { ch_col } else { pal::BORDER })
                            .opacity(if active { 1.0 } else { 0.6 })
                            .on_press(move || {
                                c_tog.call_rtscope(json!({
                                    "action": "toggle_channel",
                                    "channel": cid_press
                                }));
                            })
                            .child(view().size(px(7.0)).rounded_full().bg(ch_col))
                            .child(
                                text(clbl)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .when(active, |b| {
                                let sc_live = scope_sig;
                                let u_cp = cunit;
                                b.child(dynamic(move || {
                                    let v_txt = sc_live.get()["channelChips"][c_idx]["valueText"]
                                        .as_str()
                                        .unwrap_or("")
                                        .to_owned();
                                    if v_txt.is_empty() {
                                        view().into_element()
                                    } else {
                                        text(if u_cp.is_empty() {
                                            v_txt
                                        } else {
                                            format!("{v_txt} {u_cp}")
                                        })
                                        .text_xs()
                                        .font_family(pal::FONT_MONO)
                                        .text_color(pal::TEXT_MUTED)
                                        .into_element()
                                    }
                                }))
                            }),
                    );
                }

                if meta["userCustomizedChannels"].as_bool() == Some(true) {
                    let c_rst = c_top.clone();
                    chip_row = chip_row.child(compact_btn("默认通道", false, move || {
                        c_rst.call_rtscope(json!({"action": "reset_channels"}))
                    }));
                }

                let trig_dd_memo_cp = trig_dd_memo;
                header_col = header_col.child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_1p5()
                        .bg(pal::CARD_SUBTLE)
                        .border_b_1()
                        .border_color(pal::BORDER)
                        .child(chip_row)
                        .when(active_kind == "time", |r| {
                            r.child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(tabs_bar_reactive(
                                        move || trig_mode_memo.get(),
                                        &[("auto", "自动"), ("normal", "边沿"), ("single", "单次")],
                                        true,
                                        false,
                                        move |m| {
                                            c_tm.call_rtscope(
                                                json!({"action": "set_trigger_mode", "mode": m}),
                                            );
                                        },
                                    ))
                                    .child(dynamic(move || {
                                        let td = trig_dd_memo_cp.get();
                                        let t_ch = td["channel"].as_str().unwrap_or("");
                                        let t_opts = td["options"]
                                            .as_array()
                                            .cloned()
                                            .unwrap_or_default();
                                        let c_tc2 = c_tc.clone();
                                        dropdown_select(
                                            &json!(t_ch),
                                            &t_opts,
                                            "触发源",
                                            138.0,
                                            move |v| {
                                                if let Some(ch) = v.as_str() {
                                                    c_tc2.call_rtscope(json!({
                                                        "action": "set_trigger_channel",
                                                        "channel": ch
                                                    }));
                                                }
                                            },
                                        )
                                    }))
                                    .child(tabs_bar_reactive(
                                        move || trig_edge_memo.get(),
                                        &[("rising", "↑"), ("falling", "↓")],
                                        true,
                                        false,
                                        move |e| {
                                            c_te.call_rtscope(
                                                json!({"action": "set_trigger_edge", "edge": e}),
                                            );
                                        },
                                    ))
                                    .child(view().w(px(74.0)).child(num_input_box(
                                        Some(t_lvl),
                                        "",
                                        None,
                                        false,
                                        None,
                                        false,
                                        move |n| {
                                            c_tl.call_rtscope(json!({
                                                "action": "set_trigger_level",
                                                "level": n
                                            }));
                                        },
                                    )))
                                    .child(compact_btn("50%", false, move || {
                                        c_ta.call_rtscope(json!({"action": "trigger_auto_level"}))
                                    })),
                            )
                        }),
                );
            }
            header_col.into_element()
        }))
        .child(dynamic(move || {
            let cs = scope_sig.get()["cursorSummary"].clone();
            if cs.is_null() {
                return view().into_element();
            }
            let head = cs["headline"].as_str().unwrap_or("").to_owned();
            let det = cs["details"].as_str().unwrap_or("").to_owned();
            let c_clr = c_cur.clone();
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_1()
                .bg(pal::ACCENT_BLUE_SOFT)
                .border_b_1()
                .border_color(pal::ACCENT_BLUE_BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            text(head)
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::ACCENT_BLUE),
                        )
                        .child(
                            text(det)
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(compact_btn("清除游标", false, move || {
                    c_clr.call_rtscope(json!({"action": "clear_cursors"}))
                }))
                .into_element()
        }))
        .child(
            view()
                .flex_1()
                .w_full()
                .min_h(px(190.0))
                .p_2()
                .child(
                    view()
                        .relative()
                        .w_full()
                        .h_full()
                        .rounded_lg()
                        .overflow_hidden()
                        .cursor(Cursor::Crosshair)
                        .on_layout(
                            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                                let w = f64::from(b.size.width.0.round()).max(260.0);
                                let h = f64::from(b.size.height.0.round()).max(160.0);
                                let (ow, oh) = chart_size.get_untracked();
                                if (w - ow).abs() >= 2.0 || (h - oh).abs() >= 2.0 {
                                    chart_size.set((w, h));
                                }
                                let px_u32 = w as u32;
                                let prev = *last_reported_px.borrow();
                                if px_u32.abs_diff(prev) >= 32 {
                                    *last_reported_px.borrow_mut() = px_u32;
                                    c_layout.call_rtscope(
                                        json!({"action": "viewport_px", "px": px_u32}),
                                    );
                                }
                            },
                        )
                        .on_mouse_move(move |e: &MouseEvent| {
                            hover_x.set(Some(f64::from(e.position.x.0)));
                        })
                        .on_mouse_leave(move |_: &MouseEvent| {
                            hover_x.set(None);
                        })
                        .on_press(move |e: &PressEvent| {
                            let fr = scope_sig.get_untracked();
                            let has_cur = fr["hasCursors"].as_bool() == Some(true);
                            if !has_cur && e.clicks < 2 {
                                return;
                            }
                            let (w, _) = chart_size.get_untracked();
                            let (pad_l, plot_w, x_min, x_max) =
                                scope_plot_x_bounds(&fr["plot"], w);
                            let px_x = f64::from(e.position.x.0);
                            if px_x >= pad_l && px_x <= pad_l + plot_w {
                                let norm = ((px_x - pad_l) / plot_w).clamp(0.0, 1.0);
                                let x_val = x_min + norm * (x_max - x_min);
                                c_click.call_rtscope(
                                    json!({"action": "place_cursor", "x": x_val}),
                                );
                            }
                        })
                        .on_wheel(move |e: &WheelEvent| {
                            let (_, dy) = e.delta.xy();
                            if dy.abs() < 0.15 {
                                return;
                            }
                            let now = Instant::now();
                            if now.duration_since(*last_wheel.borrow()) < Duration::from_millis(45)
                            {
                                return;
                            }
                            *last_wheel.borrow_mut() = now;
                            c_wheel.call_rtscope(
                                json!({"action": "wheel_zoom", "dy": f64::from(dy)}),
                            );
                        })
                        .child(
                            canvas(move || Painter::from(rendered_drawing.get().0))
                                .w_full()
                                .h_full(),
                        ),
                ),
        )
        .child(dynamic(move || {
            let Some(ChartHoverReadout { x_text, items }) = readout_sig.get() else {
                return view().into_element();
            };
            let mut bar = view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .h(px(24.0))
                .gap_3()
                .bg(pal::CARD_BG)
                .border_t_1()
                .border_color(pal::BORDER)
                .child(
                    text(x_text)
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                );
            for it in items {
                let hc = parse_hex_rgb(&it.color);
                bar = bar.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            view()
                                .size(px(6.5))
                                .rounded_full()
                                .bg(AdaptiveColor::rgb(hc, hc)),
                        )
                        .child(
                            text(format!("{}: {}", it.label, it.value_text))
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                );
            }
            bar.into_element()
        }))
        .into_element()
}

// suppress unused warning if format_smart_num isn't directly called here
const _: fn(f64) -> String = format_smart_num;

fn mark_block_readonly(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut next = map.clone();
            if next.get("kind").and_then(Value::as_str) == Some("field") {
                next.insert("readonly".into(), Value::Bool(true));
            }
            if let Some(Value::Array(arr)) = next.get("children") {
                let locked: Vec<Value> = arr.iter().map(mark_block_readonly).collect();
                next.insert("children".into(), Value::Array(locked));
            }
            Value::Object(next)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(mark_block_readonly).collect()),
        other => other.clone(),
    }
}
