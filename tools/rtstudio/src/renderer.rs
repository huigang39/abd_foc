use crate::{
    canvas_plot::{
        MIDI_PIANO_KEY_W, PwmTimingLabels, PwmTimingViewport, WavePreviewCurve,
        paint_midi_piano_roll_canvas, paint_multi_waveform_preview_canvas,
        paint_oscilloscope_canvas, paint_pdo_sparkline_canvas, paint_pwm_timing_canvas,
        paint_waveform_preview_canvas, pdo_tile_tinted_rgb, pwm_timing_plot_x_bounds,
        scope_plot_x_bounds,
    },
    data_bind::{DataContext, value_to_plain_str},
    format::{format_enum_or_value, format_range_bounds, format_smart_num},
    state::{ScopeSampleBuffer, StudioCtx, persist_dock_layouts},
    theme::{animated_tab_icon, dark, icon_svg, pal},
    widgets::{
        BtnTone, CommandSearchEntry, PageTocRegistry, action_btn, action_btn_flex,
        command_search_box, compact_btn, dropdown_select, enable_select, field_cell, kpi_tile,
        multi_chip_selector, num_input_box, render_page_toc_rail, render_proportion_bar,
        section_card, section_card_stateful, status_badge, tabs_bar_reactive, text_input_box,
        underline_tabs_bar_reactive, value_slider_box_opts, value_slider_box_with_default_max,
    },
};
use nsh_base::{
    CommandEntry, CommandGroup, CommandItem, PopoverEvent, button, command,
    dock::{
        DockAreaApi, DockAreaLayout, DockDropIndicator, DockPanel, DockPanelOptions,
        DockPlacement, DockTab, dock_area,
    },
    popover, tab, tabs,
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
        || path.starts_with("$link/enabled")
        || path.starts_with("$link/actualSampleHz")
        || path.starts_with("$link/transport")
        || path.starts_with("$link/statusSummary")
        || path.starts_with("$link/diagnostics")
        || path.starts_with("$link/txpdoValues")
        || path.starts_with("$link/rxpdoActualValues")
        || path.starts_with("$link/hostCommandValues")
        || path.starts_with("$link/rxpdoValues")
        || path.starts_with("$link/effectiveMode")
        || path.starts_with("$link/modeHasVelFf")
        || path.starts_with("$link/modeHasTrqFf")
        || path.starts_with("$link/waveforms")
        || path.starts_with("$link/gravity")
        || path.starts_with("$link/midi")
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
        .unwrap_or("")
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
                            let toc = PageTocRegistry::new();
                            let mut col = view().flex().flex_col().w_full().gap_3p5();
                            for (b_idx, b) in blocks.iter().enumerate() {
                                provide_context(toc.for_block(b_idx as u32));
                                col = col.child(render_block(&c_page, b));
                            }

                            view()
                                .flex()
                                .flex_row()
                                .w_full()
                                .h_full()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .bg(pal::APP_BG)
                                .child(
                                    scroll()
                                        .flex_1()
                                        .h_full()
                                        .min_w(px(0.0))
                                        .bg(pal::APP_BG)
                                        .child(
                                            view()
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .w_full()
                                                .child(
                                                    view()
                                                        .flex()
                                                        .flex_col()
                                                        .w_full()
                                                        .max_w(px(max_w))
                                                        .p_4()
                                                        .child(col),
                                                ),
                                        ),
                                )
                                .child(render_page_toc_rail(toc))
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn resolve_dock_panel_spec(panels: &[Value], pid: &str) -> Option<Value> {
    if let Some(found) = panels.iter().find(|p| p["id"].as_str() == Some(pid)) {
        return Some(found.clone());
    }
    if let Some(num_str) = pid.strip_prefix("op::scope:")
        && let Some(base) = panels.iter().find(|p| p["id"].as_str() == Some("op::scope"))
    {
        let mut cloned = base.clone();
        if let Some(obj) = cloned.as_object_mut() {
            obj.insert("id".into(), json!(pid));
            obj.insert("title".into(), json!(format!("示波器 {num_str}")));
            obj.insert("closable".into(), json!(true));
        }
        return Some(cloned);
    }
    None
}

fn render_dock_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("operate").to_owned();
    let panels = ws_spec["panels"].as_array().cloned().unwrap_or_default();

    let mut panel_opts: Vec<DockPanelOptions> = panels
        .iter()
        .filter_map(|p| {
            let pid = p["id"].as_str()?;
            let mut opt = DockPanelOptions::new(pid.to_owned());
            opt.closable = Some(p["closable"].as_bool().unwrap_or(true));
            opt.zoomable = Some(p["zoomable"].as_bool().unwrap_or(true));
            Some(opt)
        })
        .collect();

    if panels.iter().any(|p| p["id"].as_str() == Some("op::scope")) {
        for n in 2..=32 {
            let mut opt = DockPanelOptions::new(format!("op::scope:{n}"));
            opt.closable = Some(true);
            opt.zoomable = Some(true);
            panel_opts.push(opt);
        }
    }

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
            let p_spec = resolve_dock_panel_spec(&panels_for_tab, pid_str);
            let title = p_spec
                .as_ref()
                .and_then(|p| p["title"].as_str())
                .unwrap_or(pid_str)
                .to_owned();
            let icon = p_spec
                .as_ref()
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview")
                .to_owned();
            let has_osc = p_spec
                .as_ref()
                .and_then(|p| p["blocks"].as_array())
                .is_some_and(|bs| bs.iter().any(|b| b["kind"].as_str() == Some("oscilloscope")));

            let is_active = tab.active;
            let closable = tab.closable;
            let pid_close = tab.panel.clone();
            let area_close = ref_for_tab.clone();

            let is_live = has_osc && c_tab.link_fast.get()["connected"].as_bool() == Some(true);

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
            let tbar_actions = resolve_dock_panel_spec(&panels_for_tbar, pid_str)
                .and_then(|p| p["toolbarActions"].as_array().cloned())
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
            let p_spec = resolve_dock_panel_spec(&panels_for_drag, pid_str);
            let title = p_spec
                .as_ref()
                .and_then(|p| p["title"].as_str())
                .unwrap_or(pid_str)
                .to_owned();
            let icon = p_spec
                .as_ref()
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview")
                .to_owned();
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
            let Some(p_spec) = resolve_dock_panel_spec(&panels_for_render, pid) else {
                return view().into_element();
            };
            render_dock_panel_body(&c_panel, &p_spec)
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
        let saved_toc = use_context::<PageTocRegistry>();
        return dynamic(move || {
            if is_visible.get() {
                if let Some(ref t) = saved_toc {
                    provide_context(t.clone());
                }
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
        "param_table" => render_param_table_block(ctx, block),
        "dynamic_fields" => render_dynamic_fields_block(ctx, block),
        "dynamic_cards" => render_dynamic_cards_block(ctx, block),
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
        "motion_command_panel" => render_motion_command_panel_block(ctx),
        "gravity_panel" => render_gravity_panel_block(ctx),
        "midi_panel" => render_midi_panel_block(ctx),
        "pwm_timing_diagram" => render_pwm_timing_diagram_block(ctx, block),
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
        let c_memo = ctx.clone();
        let tv_memo = true_val.clone();
        let state_memo = computed(move || {
            with_tracked_data(&c_memo, needs_fast, false, |dc| {
                let cv = dc.resolve(&val_path);
                let is_on = cv == tv_memo || cv.as_bool() == Some(true);
                let t = if raw_title.contains("{{") {
                    dc.interpolate(&raw_title)
                } else {
                    raw_title.clone()
                };
                (is_on, t)
            })
        });
        let c = ctx.clone();

        return dynamic(move || {
            let (is_on, title) = state_memo.get();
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

    let raw_right = block["rightText"].as_str().unwrap_or("").to_owned();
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
    } else if !raw_right.is_empty() {
        let c_rt = ctx.clone();
        Some(
            dynamic(move || {
                let txt = with_tracked_data(&c_rt, false, false, |dc| dc.interpolate(&raw_right));
                text(txt)
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_MUTED)
                    .into_element()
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
    render_button_spec_opts(ctx, spec, false, false)
}

fn render_button_spec_opts(
    ctx: &StudioCtx,
    spec: &Value,
    flex_fill: bool,
    compact_pad: bool,
) -> AnyElement {
    let raw_lbl = spec["label"].as_str().unwrap_or("").to_owned();
    let icon = spec["icon"].as_str();
    let base_tone = parse_btn_tone(spec["tone"].as_str());
    let tone_path = spec["tonePath"].as_str().map(str::to_owned);
    let active_when_path = spec["activeWhenPath"].as_str().map(str::to_owned);
    let active_lbl = spec["activeLabel"].as_str().map(str::to_owned);
    let active_icon = spec["activeIcon"].as_str().map(str::to_owned);
    let active_tone = spec["activeTone"].as_str().map(|s| parse_btn_tone(Some(s)));
    let on_click = spec["onClick"].clone();
    let err_disable_path = spec["disableWhenErrorsPath"].as_str().map(str::to_owned);
    let dis_when = spec
        .get("disabledWhen")
        .filter(|v| !v.is_null())
        .cloned();

    if err_disable_path.is_some()
        || dis_when.is_some()
        || tone_path.is_some()
        || active_when_path.is_some()
    {
        let c_memo = ctx.clone();
        let track_fast = tone_path.as_deref().is_some_and(path_needs_fast_link)
            || active_when_path.as_deref().is_some_and(path_needs_fast_link)
            || dis_when
                .as_ref()
                .and_then(|d| d["path"].as_str())
                .is_some_and(path_needs_fast_link);
        // Memoize `(disabled, dyn_tone, is_active)` so 30 Hz `link_fast` ticks NEVER unmount/recreate
        // the button element mid-click unless its boolean state or tone actually changed!
        let btn_state_memo = computed(move || {
            with_tracked_data(&c_memo, track_fast, false, |dc| {
                let err_dis = err_disable_path
                    .as_deref()
                    .is_some_and(|ep| dc.resolve(ep).as_u64().unwrap_or(0) > 0);
                let cond_dis = dis_when
                    .as_ref()
                    .is_some_and(|cond| dc.eval_when(cond));
                let disabled = err_dis || cond_dis;
                let dt = tone_path
                    .as_deref()
                    .and_then(|tp| dc.resolve(tp).as_str().map(str::to_owned))
                    .map(|s| parse_btn_tone(Some(&s)))
                    .unwrap_or(base_tone);
                let act = active_when_path
                    .as_deref()
                    .is_some_and(|ap| dc.resolve(ap).as_bool() == Some(true));
                (disabled, dt, act)
            })
        });
        let c = ctx.clone();
        let ic = icon.map(str::to_owned);
        return dynamic(move || {
            let (is_disabled, dyn_tone, is_active) = btn_state_memo.get();
            let eff_lbl = if is_active {
                active_lbl.clone().unwrap_or_else(|| raw_lbl.clone())
            } else {
                raw_lbl.clone()
            };
            let eff_ic = if is_active {
                active_icon.as_deref().or(ic.as_deref())
            } else {
                ic.as_deref()
            };
            let eff_tone = if is_active {
                active_tone.unwrap_or(dyn_tone)
            } else {
                dyn_tone
            };
            let c_act = c.clone();
            let act_cp = on_click.clone();
            action_btn_flex(
                eff_lbl,
                eff_ic,
                eff_tone,
                is_disabled,
                flex_fill,
                compact_pad,
                move || c_act.execute_action(&act_cp, Value::Null, None),
            )
        })
        .into_element();
    }

    let c = ctx.clone();
    action_btn_flex(raw_lbl, icon, base_tone, false, flex_fill, compact_pad, move || {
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
    let title = block["title"].as_str().unwrap_or("").trim().to_owned();
    let lbl_path = block["badgeLabelPath"].as_str().unwrap_or("").to_owned();
    let tone_path = block["badgeTonePath"].as_str().unwrap_or("").to_owned();
    let btns = block["buttons"].as_array().cloned().unwrap_or_default();

    let mut btn_row = view().flex().flex_row().items_center().w_full().gap_1p5();
    for b in &btns {
        btn_row = btn_row.child(render_button_spec_opts(ctx, b, true, true));
    }

    let mut card = view()
        .flex()
        .flex_col()
        .w_full()
        .p_2p5()
        .gap_2()
        .rounded_lg()
        .bg(pal::CARD_SUBTLE)
        .border_1()
        .border_color(pal::BORDER);

    if !title.is_empty() {
        let c = ctx.clone();
        card = card.child(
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
                .when(!lbl_path.is_empty(), |hdr| {
                    hdr.child(dynamic(move || {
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
                    }))
                }),
        );
    }

    card.child(btn_row).into_element()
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
                let prefix = it["prefix"].as_str().unwrap_or("");
                let sub_prefix = it["subPrefix"].as_str().unwrap_or("");
                let dec_opt = it["decimals"].as_u64().map(|d| d as usize);

                let eval_item_val = |formula_opt: Option<&str>,
                                     vp_opt: Option<&str>,
                                     tpl_opt: Option<&str>|
                 -> String {
                    if !connected {
                        "-".into()
                    } else if let Some(formula) = formula_opt {
                        let dec = dec_opt.unwrap_or(2);
                        dc.eval_formula(formula)
                            .map(|v| format!("{v:.dec$}"))
                            .unwrap_or_else(|| "-".into())
                    } else if let Some(vp) = vp_opt {
                        let raw = dc.resolve(vp);
                        if let Some(d) = dec_opt {
                            raw.as_f64()
                                .map(|v| format!("{v:.d$}"))
                                .unwrap_or_else(|| "0".into())
                        } else {
                            value_to_plain_str(&raw)
                        }
                    } else if let Some(tpl) = tpl_opt {
                        dc.interpolate(tpl)
                    } else {
                        "-".into()
                    }
                };

                let val_str = eval_item_val(
                    it["formula"].as_str(),
                    it["valuePath"].as_str(),
                    it["value"].as_str(),
                );
                let has_sub = it.get("subFormula").is_some_and(|v| !v.is_null())
                    || it.get("subValuePath").is_some_and(|v| !v.is_null())
                    || it.get("subValue").is_some_and(|v| !v.is_null());

                if has_sub {
                    let sub_val_str = eval_item_val(
                        it["subFormula"].as_str(),
                        it["subValuePath"].as_str(),
                        it["subValue"].as_str(),
                    );
                    let mk_line = |tag: &str, v_txt: String| {
                        view()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(
                                text(tag.to_owned())
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED),
                            )
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(v_txt)
                                            .app_class("tabular-nums")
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
                            )
                    };
                    row = row.child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w.max(150.0)))
                            .px_3()
                            .py_2()
                            .gap_1()
                            .rounded_md()
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(
                                text(lbl.to_owned())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(mk_line(prefix, val_str))
                            .child(mk_line(sub_prefix, sub_val_str)),
                    );
                } else if (min_w - 128.0).abs() > 1.0 {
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
    let fill = block["fill"].as_bool().unwrap_or(true);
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
    let max_w = block["maxWidth"].as_f64().unwrap_or(0.0) as f32;
    let readonly = block["readonly"].as_bool().unwrap_or(false);
    let dis_when = block
        .get("disabledWhen")
        .filter(|v| !v.is_null())
        .cloned();
    let placeholder = block["placeholder"].as_str().unwrap_or("-").to_owned();
    let on_change = block["onChange"].clone();
    let on_click = block["onClick"].clone();
    let btn_lbl_tpl = block["buttonLabel"].as_str().unwrap_or("").to_owned();
    let btn_icon = block["icon"]
        .as_str()
        .or_else(|| block["buttonIcon"].as_str())
        .map(str::to_owned);
    let btn_tone = parse_btn_tone(block["tone"].as_str());
    let trailing = block["trailingAction"].clone();
    let span_path = block["spanPath"].as_str().map(str::to_owned);
    let def_span = block["defaultSpan"].as_f64().unwrap_or(20.0);
    let bare_control = block["bareControl"].as_bool() == Some(true);

    // Combined drag-slider + click-to-edit ValueSlider (`baa1227:app/src/toolkit/render.rs:756`)
    if control_kind == "slider_number" {
        let clamp_init = move |mut v: f64| -> f64 {
            if let Some(lo) = min {
                v = v.max(lo);
            }
            if let Some(hi) = max {
                v = v.min(hi);
            }
            v
        };
        let init_v = clamp_init(
            ctx.with_data_untracked(|dc| dc.resolve(&val_path).as_f64().unwrap_or(0.0)),
        );
        let val_sig = signal(init_v);
        let interacting_sig = signal(false);
        let in_flight = Rc::new(std::cell::Cell::new(false));
        let pending_val = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_sent = Rc::new(std::cell::Cell::new(None::<f64>));
        let last_commit_ts = Rc::new(RefCell::new(None::<Instant>));

        // Keep `val_sig` synchronized when external commands update `val_path`,
        // while suppressing stale background-poll or in-flight RPC echo snap-backs during/after user scrubbing!
        {
            let c_sync = ctx.clone();
            let vp_sync = val_path.clone();
            let last_ext = Rc::new(RefCell::new(init_v));
            let inf_sync = Rc::clone(&in_flight);
            let sent_sync = Rc::clone(&last_sent);
            let ts_sync = Rc::clone(&last_commit_ts);
            effect(move || {
                let raw_ext = with_tracked_data(&c_sync, true, false, |dc| {
                    dc.resolve(&vp_sync).as_f64().unwrap_or(0.0)
                });
                let ext_v = clamp_init(raw_ext);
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
                dc.resolve("$link/targetUnit")
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            })
        });

        let c_act = ctx.clone();
        let act = on_change;

        let default_max = block["defaultMax"].as_f64();
        let slider_h = if min.is_some() && (max.is_some() || default_max.is_some()) {
            30.0
        } else {
            36.0
        };
        let dis_slider_memo = {
            let c_dis = ctx.clone();
            let dw = dis_when.clone();
            let tf = dw
                .as_ref()
                .and_then(|d| d["path"].as_str())
                .is_some_and(path_needs_fast_link);
            computed(move || {
                readonly
                    || dw
                        .as_ref()
                        .is_some_and(|cond| with_tracked_data(&c_dis, tf, false, |dc| dc.eval_when(cond)))
            })
        };

        let trailing_obj = block
            .get("trailingAction")
            .filter(|v| v.is_object())
            .cloned();
        let c_trail = ctx.clone();
        let slider_row = dynamic(move || {
            let is_dis = dis_slider_memo.get();
            let c_act_in = c_act.clone();
            let act_in = act.clone();
            let inf_in = Rc::clone(&in_flight);
            let pend_in = Rc::clone(&pending_val);
            let sent_in = Rc::clone(&last_sent);
            let ts_in = Rc::clone(&last_commit_ts);
            let slider_ctrl = value_slider_box_opts(
                val_sig,
                interacting_sig,
                span_memo,
                min,
                max,
                default_max,
                slider_h,
                is_dis,
                unit_memo,
                move |v| {
                    *ts_in.borrow_mut() = Some(Instant::now());
                    sent_in.set(Some(v));
                    if act_in["action"].as_str() == Some("rpc")
                        && act_in["service"].as_str() == Some("rtlink")
                    {
                        pend_in.set(Some(v));
                        if inf_in.get() {
                            return;
                        }
                        inf_in.set(true);
                        let c_pump = c_act_in.clone();
                        let act_pump = act_in.clone();
                        let inf_pump = Rc::clone(&inf_in);
                        let pend_pump = Rc::clone(&pend_in);
                        let sent_pump = Rc::clone(&sent_in);
                        let ts_pump = Rc::clone(&ts_in);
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
                                        std::thread::sleep(Duration::from_millis(13));
                                    }
                                    out
                                })
                                .await;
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
                        c_act_in.execute_action(&act_in, json!(v), None);
                    }
                },
            );
            if let Some(ref tr_spec) = trailing_obj {
                let mut tr_eff = tr_spec.clone();
                if is_dis && tr_eff.get("disabledWhen").is_none() {
                    if let Some(ref dw_c) = dis_when {
                        tr_eff["disabledWhen"] = dw_c.clone();
                    }
                }
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .child(view().flex_1().min_w(px(0.0)).child(slider_ctrl))
                    .child(render_button_spec_opts(&c_trail, &tr_eff, false, false))
                    .into_element()
            } else {
                slider_ctrl
            }
        })
        .into_element();
        if raw_lbl.is_empty() {
            return slider_row;
        }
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
            .child(slider_row)
            .into_element();
    }

    let track_dis_fast = dis_when
        .as_ref()
        .and_then(|d| d["path"].as_str())
        .is_some_and(path_needs_fast_link);
    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, track_dis_fast, false, |dc| {
            let eff_readonly =
                readonly || dis_when.as_ref().is_some_and(|cond| dc.eval_when(cond));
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
                    let picked_name = cur_val
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .and_then(|s| std::path::Path::new(s).file_name())
                        .and_then(|n| n.to_str())
                        .map(str::to_owned);
                    let b_txt = picked_name.unwrap_or_else(|| dc.interpolate(&btn_lbl_tpl));
                    action_btn(b_txt, btn_icon.as_deref(), btn_tone, eff_readonly, move || {
                        c_act.execute_action(&act_clk, Value::Null, None);
                    })
                }
                "switch" | "boolean" => enable_select(
                    cur_val.as_bool().unwrap_or(false),
                    if max_w > 0.0 { max_w.min(120.0) } else { 120.0 },
                    eff_readonly,
                    move |b| {
                        if !eff_readonly {
                            c_act.execute_action(&act_chg, json!(b), None);
                        }
                    },
                ),
                "select" => {
                    if eff_readonly {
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
                            .justify_between()
                            .w_full()
                            .when(max_w > 0.0, |s| s.max_w(px(max_w)))
                            .h(px(30.0))
                            .px_2p5()
                            .rounded(px(7.5))
                            .bg(pal::MUTED_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                            .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_FAINT))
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
                    eff_readonly,
                    move |n| {
                        c_act.execute_action(&act_chg, json!(n), None);
                    },
                ),
                _ => text_input_box(
                    &value_to_plain_str(&cur_val),
                    "",
                    eff_readonly,
                    move |s| {
                        if !eff_readonly {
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

            if raw_lbl.is_empty() && bare_control {
                return inner_ctrl;
            }
            field_cell(lbl, "", None, inner_ctrl)
        })
    })
    .into_element()
}

fn build_param_table_shell(rows: Vec<(String, AnyElement, String, bool)>) -> AnyElement {
    if rows.is_empty() {
        return view().into_element();
    }
    let show_range = rows
        .iter()
        .any(|(_, _, r, _)| !r.trim().is_empty() && r.trim() != "-");

    let hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::CARD_SUBTLE)
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            text("名称")
                .w(px(236.0))
                .flex_shrink_0()
                .pr_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            text("数值")
                .flex_1()
                .min_w(px(200.0))
                .pr_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .when(show_range, |h| {
            h.child(
                text("范围")
                    .w(px(148.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
        });

    let total = rows.len();
    let mut body = view().flex().flex_col().w_full();
    for (idx, (lbl, ctrl, range_txt, is_disabled)) in rows.into_iter().enumerate() {
        body = body.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3p5()
                .py_1p5()
                .when(idx + 1 < total, |v| v.border_b_1().border_color(pal::BORDER))
                .when(is_disabled, |v| v.opacity(0.48))
                .child(
                    text(lbl)
                        .w(px(236.0))
                        .flex_shrink_0()
                        .pr_3()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_disabled {
                            pal::TEXT_FAINT
                        } else {
                            pal::TEXT_PRIMARY
                        }),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(200.0))
                        .pr_3()
                        .child(view().w_full().max_w(px(360.0)).child(ctrl)),
                )
                .when(show_range, |r_view| {
                    r_view.child(
                        text(range_txt)
                            .w(px(148.0))
                            .flex_shrink_0()
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_FAINT),
                    )
                }),
        );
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
        .child(body)
        .into_element()
}

fn render_param_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["children"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();

    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            let mut rows = Vec::new();
            for item in &items {
                if item.get("when").is_some_and(|w| !w.is_null()) && !dc.eval_when(&item["when"]) {
                    continue;
                }
                let raw_lbl = item["label"].as_str().unwrap_or("");
                let lbl = dc.interpolate(raw_lbl);
                let is_disabled = item["readonly"].as_bool() == Some(true)
                    || (item.get("disabledWhen").is_some_and(|dw| !dw.is_null())
                        && dc.eval_when(&item["disabledWhen"]));
                let control_kind = item["control"].as_str().unwrap_or("text");
                let range_txt = if matches!(control_kind, "number" | "integer" | "slider_number") {
                    format_range_bounds(
                        item["min"].as_f64(),
                        item["exclusiveMin"].as_bool().unwrap_or(false),
                        item["max"].as_f64(),
                    )
                } else {
                    "-".into()
                };
                let mut bare = item.clone();
                bare["label"] = json!("");
                bare["bareControl"] = json!(true);
                bare["maxWidth"] = json!(360.0);
                if is_disabled {
                    bare["readonly"] = json!(true);
                }
                let ctrl = render_field_block(&c, &bare);
                rows.push((lbl, ctrl, range_txt, is_disabled));
            }
            build_param_table_shell(rows)
        })
    })
    .into_element()
}

fn build_schema_param_table(ctx: &StudioCtx, fields: &[Value], readonly: bool) -> AnyElement {
    let mut rows = Vec::with_capacity(fields.len());
    for f in fields {
        let lbl = f["label"].as_str().unwrap_or("").to_owned();
        let ty = f["type"].as_str().unwrap_or("number");
        let f_disabled = f["disabled"].as_bool() == Some(true);
        let eff_readonly = readonly || f_disabled;
        let range_txt = if matches!(ty, "number" | "integer") {
            format_range_bounds(
                f["min"].as_f64(),
                f["exclusiveMin"].as_bool().unwrap_or(false),
                f["max"].as_f64(),
            )
        } else {
            "-".into()
        };
        let ctrl = render_schema_descriptor_control(ctx, f, eff_readonly);
        rows.push((lbl, ctrl, range_txt, eff_readonly));
    }
    build_param_table_shell(rows)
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
        build_schema_param_table(&c, &fields, false)
    })
    .into_element()
}

fn render_dynamic_cards_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let cards_path = block["cardsPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        let cards = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&cards_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        if cards.is_empty() {
            return view().into_element();
        }
        let mut stack = view().flex().flex_col().w_full().gap_3p5();
        for card in &cards {
            let title = card["title"].as_str().unwrap_or("").to_owned();
            let fields = card["fields"].as_array().cloned().unwrap_or_default();
            if fields.is_empty() {
                continue;
            }
            stack = stack.child(section_card(
                title,
                "",
                None,
                build_schema_param_table(&c, &fields, false),
            ));
        }
        stack.into_element()
    })
    .into_element()
}

fn render_schema_descriptor_control(ctx: &StudioCtx, f: &Value, readonly: bool) -> AnyElement {
    let ty = f["type"].as_str().unwrap_or("number");
    let unit = f["unit"].as_str().unwrap_or("");
    let min = f["min"].as_f64();
    let excl = f["exclusiveMin"].as_bool().unwrap_or(false);
    let max = f["max"].as_f64();
    let val = &f["value"];
    let key = f["key"].as_str().unwrap_or("").to_owned();
    let op = f["op"].as_str().unwrap_or("set_pointer").to_owned();
    let ptr = f["pointer"].as_str().unwrap_or("").to_owned();
    let region = f["region"].as_str().unwrap_or("").to_owned();
    let task_id = f["taskId"].as_str().unwrap_or("").to_owned();
    let fault_id = f["faultId"].as_str().unwrap_or("").to_owned();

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
        } else if op == "set_schedule_task_freq" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "taskId": task_id, "frequencyHz": new_val }),
                None,
            );
        } else if op == "set_angle_delay" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "delayCycles": new_val }),
                None,
            );
        } else if op == "set_sensorless_param" || op == "set_sensorless_child_param" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "key": key, "value": new_val }),
                None,
            );
        } else if op == "set_fault_detection" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "faultId": fault_id, "key": key, "value": new_val }),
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

    match ty {
        "boolean" => {
            let cb = commit.clone();
            enable_select(val.as_bool().unwrap_or(false), 360.0, readonly, move |b| {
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
                    .max_w(px(360.0))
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
                dropdown_select(val, &opts, "-", 360.0, move |v| cb(v))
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
    }
}

fn render_catalog_module_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mod_id = block["moduleId"].as_str().unwrap_or("").to_owned();
    let only_grouped = block["onlyGrouped"].as_bool().unwrap_or(false);
    let groups = block["groups"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        with_tracked_data(&c, false, false, |dc| {
            let Some(mod_doc) = dc.code["moduleCatalog"]
                .as_array()
                .and_then(|arr| arr.iter().find(|m| m["id"].as_str() == Some(&mod_id)))
                .cloned()
            else {
                return view().into_element();
            };

            let title = mod_doc["title"].as_str().unwrap_or(&mod_id);
            let all_params = mod_doc["params"].as_array().cloned().unwrap_or_default();
            let children = mod_doc["children"].as_array().cloned().unwrap_or_default();

            // Promote any `multiselect` / `array` schema parameters to dedicated full-width
            // selection cards so pill chips flow horizontally across the full card width
            // rather than squeezing into the 268px table cell column.
            let mut multiselect_params = Vec::new();
            let mut params = Vec::new();
            for p in all_params {
                if matches!(p["type"].as_str(), Some("multiselect" | "array")) {
                    multiselect_params.push(p);
                } else {
                    params.push(p);
                }
            }

            let mut stack = view().flex().flex_col().w_full().gap_3p5();

            if !only_grouped {
                for mp in &multiselect_params {
                    let mp_title = mp["label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(title);
                    stack = stack.child(section_card(
                        mp_title,
                        "",
                        None,
                        render_schema_descriptor_control(&c, mp, false),
                    ));
                }
            }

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
                    let g_right = g["rightText"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(|rt| {
                            text(dc.interpolate(rt))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        });
                    let matched_vals: Vec<Value> = matched.into_iter().cloned().collect();
                    stack = stack.child(section_card(
                        g_title,
                        "",
                        g_right,
                        build_schema_param_table(&c, &matched_vals, false),
                    ));
                }

                if !only_grouped {
                    let unclaimed: Vec<Value> = params
                        .iter()
                        .filter(|p| {
                            let k = p["key"].as_str().unwrap_or("");
                            !k.is_empty() && !claimed.contains(k)
                        })
                        .cloned()
                        .collect();
                    if !unclaimed.is_empty() {
                        stack = stack.child(section_card(
                            title,
                            "",
                            None,
                            build_schema_param_table(&c, &unclaimed, false),
                        ));
                    }
                }
            } else if !only_grouped
                && (!params.is_empty() || (children.is_empty() && multiselect_params.is_empty()))
            {
                let body = if params.is_empty() {
                    text("无可调参数")
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                } else {
                    build_schema_param_table(&c, &params, false)
                };
                stack = stack.child(section_card(title, "", None, body));
            }

            for ch in &children {
                let c_title = ch["title"].as_str().unwrap_or("子模块");
                let c_fields = ch["fields"].as_array().cloned().unwrap_or_default();
                let body = if c_fields.is_empty() {
                    text("-").text_xs().text_color(pal::TEXT_FAINT).into_element()
                } else {
                    build_schema_param_table(&c, &c_fields, false)
                };
                stack = stack.child(section_card(c_title, "", None, body));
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
        build_table_view(&c, &cols, &rows)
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

    let c_cmd = ctx.clone();
    let rp_cmd = rows_path.clone();
    let cols_cmd = cols.clone();
    let search_bar_el = command_search_box(
        search_sig,
        ph,
        248.0,
        None,
        None,
        move || {
            let rows = with_tracked_data(&c_cmd, false, false, |dc| {
                dc.resolve(&rp_cmd)
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            });
            let k0 = cols_cmd
                .first()
                .and_then(|c| c["key"].as_str())
                .unwrap_or("name");
            let k1 = cols_cmd
                .get(1)
                .and_then(|c| c["key"].as_str())
                .unwrap_or("type");
            let k2 = cols_cmd
                .get(2)
                .and_then(|c| c["key"].as_str())
                .unwrap_or("address");
            rows.into_iter()
                .take(250)
                .filter_map(|r| {
                    let lbl = r[k0].as_str()?.to_owned();
                    let grp = r[k1].as_str().unwrap_or("对象").to_owned();
                    let hint = r[k2].as_str().unwrap_or("").to_owned();
                    Some(CommandSearchEntry {
                        id: lbl.clone(),
                        label: lbl,
                        group: grp,
                        icon: Some("variables"),
                        hint: hint.clone(),
                        keywords: vec![hint],
                        disabled: false,
                        checked: false,
                    })
                })
                .collect()
        },
        move |picked| {
            search_sig.set(picked);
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
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(search_bar_el),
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
                    build_flat_rows_view(&c, &cols, &filtered)
                })),
        )
        .into_element()
}

fn substitute_row_placeholders(template: &Value, row: &Value) -> Value {
    match template {
        Value::String(s) => {
            if let Some(rk) = s
                .strip_prefix("{{$row/")
                .and_then(|t| t.strip_suffix("}}"))
                .or_else(|| s.strip_prefix("$row/"))
            {
                row.get(rk).cloned().unwrap_or(Value::Null)
            } else {
                Value::String(s.clone())
            }
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| substitute_row_placeholders(v, row))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), substitute_row_placeholders(v, row));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn build_table_view(ctx: &StudioCtx, cols: &[Value], rows: &[Value]) -> AnyElement {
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
        .child(build_flat_rows_view(ctx, cols, rows))
        .into_element()
}

fn build_flat_rows_view(ctx: &StudioCtx, cols: &[Value], rows: &[Value]) -> AnyElement {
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
            let control = col["control"].as_str().unwrap_or("");
            let row_readonly = col["readonlyKey"]
                .as_str()
                .and_then(|rk| r[rk].as_bool())
                .unwrap_or(false);
            let fg = match tone {
                "accent" => pal::ACCENT_BLUE,
                "muted" => pal::TEXT_MUTED,
                _ => pal::TEXT_PRIMARY,
            };

            let cell_el: AnyElement = if !control.is_empty() && !row_readonly {
                let row_act = substitute_row_placeholders(&col["onChange"], r);
                let c_act = ctx.clone();
                let ctrl_w = (w - 10.0).max(72.0);
                match control {
                    "select" => {
                        let opts = col["rowOptionsKey"]
                            .as_str()
                            .and_then(|ok| r[ok].as_array().cloned())
                            .or_else(|| col["options"].as_array().cloned())
                            .or_else(|| {
                                col["optionsPath"].as_str().and_then(|op| {
                                    ctx.with_data_untracked(|dc| {
                                        dc.resolve(op).as_array().cloned()
                                    })
                                })
                            })
                            .unwrap_or_default();
                        dropdown_select(&r[key], &opts, "-", ctrl_w, move |v| {
                            c_act.execute_action(&row_act, v, None);
                        })
                    }
                    "number" | "integer" => {
                        let unit = col["unit"].as_str().unwrap_or("");
                        let min = col["minKey"]
                            .as_str()
                            .and_then(|mk| r[mk].as_f64())
                            .or_else(|| col["min"].as_f64());
                        let max = col["maxKey"]
                            .as_str()
                            .and_then(|mk| r[mk].as_f64())
                            .or_else(|| col["max"].as_f64());
                        let excl = col["exclusiveMin"].as_bool().unwrap_or(false);
                        view()
                            .w(px(ctrl_w))
                            .child(num_input_box(
                                r[key].as_f64(),
                                unit,
                                min,
                                excl,
                                max,
                                false,
                                move |n| {
                                    c_act.execute_action(&row_act, json!(n), None);
                                },
                            ))
                            .into_element()
                    }
                    "text" => {
                        let val_txt = value_to_plain_str(&r[key]);
                        view()
                            .w(px(ctrl_w))
                            .child(text_input_box(&val_txt, "", false, move |s| {
                                c_act.execute_action(&row_act, json!(s), None);
                            }))
                            .into_element()
                    }
                    _ => {
                        let val_txt = value_to_plain_str(&r[key]);
                        text(if val_txt.is_empty() { "-".into() } else { val_txt })
                            .text_xs()
                            .text_color(fg)
                            .into_element()
                    }
                }
            } else {
                let val_txt = col["readonlyTextKey"]
                    .as_str()
                    .and_then(|tk| r[tk].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| value_to_plain_str(&r[key]));
                text(if val_txt.is_empty() { "-".into() } else { val_txt })
                    .text_xs()
                    .font_weight(if tone == "primary" {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(fg)
                    .into_element()
            };

            row_v = row_v.child(if is_flex {
                view().flex_1().min_w(px(0.0)).pr_2().child(cell_el)
            } else {
                view().w(px(w)).flex_shrink_0().pr_2().child(cell_el)
            });
        }
        body = body.child(row_v);
    }
    body.into_element()
}

// ===========================================================================
// High-Frequency Runtime Instrument Blocks (PDO / SDO / Workflows / Logs / Stats / Scope)
// ===========================================================================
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
        true,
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

            let mut owned_pairs: Vec<(String, String)> =
                Vec::with_capacity(1 + group_names.len());
            owned_pairs.push(("全部".into(), "全部".into()));
            for g in &group_names {
                owned_pairs.push((g.clone(), g.clone()));
            }
            let pair_refs: Vec<(&str, &str)> = owned_pairs
                .iter()
                .map(|(v, l)| (v.as_str(), l.as_str()))
                .collect();
            let grp_sig = c_bar.pdo_group;
            let grps_for_cur = group_names;
            let bar = tabs_bar_reactive(
                move || {
                    let cur = grp_sig.get();
                    if cur == "全部" || grps_for_cur.iter().any(|g| g == &cur) {
                        cur
                    } else {
                        "全部".into()
                    }
                },
                &pair_refs,
                true,
                true,
                move |next| grp_sig.set(next),
            );

            view()
                .w_full()
                .px_2()
                .py_1p5()
                .bg(pal::CARD_BG)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(bar)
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

                    let mut list = view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_2()
                        .gap_1p5();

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
                        let fmt_hint = entry["format"].as_str().unwrap_or("").to_owned();
                        let entry_ty = entry["type"].as_str().unwrap_or("f32").to_owned();
                        let enum_opts = entry.get("options").cloned().unwrap_or(Value::Null);

                        let c_card = c_tbl.clone();
                        let c_val = c_tbl.clone();
                        let vp_cp = values_path.clone();
                        let key_val = key.clone();
                        let key_spark = key.clone();
                        let key_press = key.clone();
                        let key_dot = key.clone();
                        let key_tile = key;
                        let unit_paint = unit.clone();
                        let active_chs_sig = c_tbl.active_scope_channels;
                        let scope_gen_sig = c_tbl.scope_gen;
                        let scope_buf_val = Rc::clone(&c_tbl.scope_buf);
                        let scope_buf_spark = Rc::clone(&c_tbl.scope_buf);

                        let [l_tile, l_ch] = {
                            let (tb, cr) = pdo_tile_tinted_rgb(idx, None, false);
                            [
                                ((tb[0] as u32) << 16) | ((tb[1] as u32) << 8) | (tb[2] as u32),
                                ((cr[0] as u32) << 16) | ((cr[1] as u32) << 8) | (cr[2] as u32),
                            ]
                        };
                        let [d_tile, d_ch] = {
                            let (tb, cr) = pdo_tile_tinted_rgb(idx, None, true);
                            [
                                ((tb[0] as u32) << 16) | ((tb[1] as u32) << 8) | (tb[2] as u32),
                                ((cr[0] as u32) << 16) | ((cr[1] as u32) << 8) | (cr[2] as u32),
                            ]
                        };
                        let tile_bg_col = AdaptiveColor::rgb(l_tile, d_tile);
                        let ch_col = AdaptiveColor::rgb(l_ch, d_ch);

                        // 60 FPS live value memo (reads directly from `scope_buf` @ 60 Hz + `link_fast` fallback!)
                        let val_memo = computed(move || {
                            let _ = scope_gen_sig.get();
                            let latest_buf = scope_buf_val
                                .borrow()
                                .latest_and_sparkline(&key_val, 0.25, 8)
                                .map(|(v, _)| v)
                                .filter(|v| v.is_finite());
                            with_tracked_data(&c_val, true, false, |dc| {
                                let conn = dc.resolve("$link/connected").as_bool() == Some(true);
                                if req_conn && !conn {
                                    return ("---".to_owned(), true);
                                }
                                let raw_v = dc.resolve(&format!("{vp_cp}/{key_val}"));
                                let num_v = if conn {
                                    latest_buf.or_else(|| raw_v.as_f64())
                                } else {
                                    raw_v.as_f64()
                                };
                                if fmt_hint == "hex" || key_val.contains("controlword") || key_val == "statusword" {
                                    if let Some(f) = num_v {
                                        let u = f.round().max(0.0) as u64;
                                        return if entry_ty == "u32" {
                                            (format!("0x{u:08X}"), true)
                                        } else {
                                            (format!("0x{u:04X}"), true)
                                        };
                                    }
                                }
                                if let Some(map) = enum_opts.as_object()
                                    && !map.is_empty()
                                    && let Some(f) = num_v
                                {
                                    let k_int = (f.round() as i64).to_string();
                                    if let Some(lbl_s) = map.get(&k_int).and_then(Value::as_str) {
                                        let is_ascii = lbl_s.is_ascii();
                                        return (lbl_s.to_owned(), is_ascii);
                                    }
                                }
                                if let Some(f) = num_v {
                                    if matches!(entry_ty.as_str(), "u8" | "i8" | "u16" | "i16" | "u32" | "i32") {
                                        (format!("{:.0}", f.round()), true)
                                    } else {
                                        (format!("{f:.3}"), true)
                                    }
                                } else {
                                    let s = format_enum_or_value(&raw_v, None);
                                    let out = if s == "-" { "---".into() } else { s };
                                    let is_ascii = out.is_ascii();
                                    (out, is_ascii)
                                }
                            })
                        });

                        let spark_w = signal(132.0_f32);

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
                                        let seq = c_card
                                            .scope_toggle_req
                                            .get_untracked()
                                            .map_or(1, |(n, _)| n.wrapping_add(1));
                                        c_card.scope_toggle_req.set(Some((seq, key_press.clone())));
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
                                                let vis = scope_tog
                                                    && active_chs_sig
                                                        .get()
                                                        .iter()
                                                        .any(|x| x == &key_dot);
                                                view()
                                                    .size(px(if vis { 7.0 } else { 5.5 }))
                                                    .rounded_full()
                                                    .bg(ch_col)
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
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .h(px(40.0))
                                    .gap(px(6.0))
                                    // 1. Authentic `Digital-7 Mono` TrueType LCD readout tile!
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_end()
                                            .w(px(122.0))
                                            .h_full()
                                            .px_2p5()
                                            .rounded(px(5.0))
                                            .bg(tile_bg_col)
                                            .border_1()
                                            .border_color(move || {
                                                let vis = scope_tog
                                                    && active_chs_sig
                                                        .get()
                                                        .iter()
                                                        .any(|x| x == &key_tile);
                                                if vis {
                                                    ch_col.opacity(0.60)
                                                } else {
                                                    AdaptiveColor::TRANSPARENT
                                                }
                                            })
                                            .child(dynamic(move || {
                                                let (txt, use_lcd) = val_memo.get();
                                                if use_lcd {
                                                    let char_len = txt.chars().count();
                                                    let font_sz = if char_len >= 9 {
                                                        21.5
                                                    } else if char_len >= 7 {
                                                        23.5
                                                    } else {
                                                        26.0
                                                    };
                                                    text(txt)
                                                        .font_family(pal::FONT_LCD)
                                                        .text_size(px(font_sz))
                                                        .letter_spacing(px(0.5))
                                                        .whitespace_nowrap()
                                                        .text_color(pal::TEXT_PRIMARY)
                                                        .into_element()
                                                } else {
                                                    text(txt)
                                                        .font_family(pal::FONT_UI)
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .whitespace_nowrap()
                                                        .text_color(pal::TEXT_PRIMARY)
                                                        .into_element()
                                                }
                                            })),
                                    )
                                    // 2. 60 FPS live mini-waveform sparkline!
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(24.0))
                                            .h_full()
                                            .on_layout(
                                                move |b: &nsh_core::geometry::Bounds<
                                                    nsh_core::geometry::Points,
                                                >| {
                                                    let w = b.size.width.0.max(24.0);
                                                    if (w - spark_w.get_untracked()).abs() >= 1.5 {
                                                        spark_w.set(w);
                                                    }
                                                },
                                            )
                                            .child(
                                                canvas(move || {
                                                    let _ = scope_gen_sig.get();
                                                    let pts = scope_buf_spark
                                                        .borrow()
                                                        .latest_and_sparkline(&key_spark, 2.5, 64)
                                                        .map(|(_, p)| p)
                                                        .unwrap_or_default();
                                                    paint_pdo_sparkline_canvas(
                                                        spark_w.get(),
                                                        40.0,
                                                        &unit_paint,
                                                        &pts,
                                                        idx,
                                                        None,
                                                        dark(),
                                                    )
                                                })
                                                .w_full()
                                                .h_full(),
                                            ),
                                    ),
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
    let raw_grp = entry["group"].as_str().unwrap_or("其他").trim();
    let raw_sec = entry["section"].as_str().unwrap_or("").trim();
    let explicit_layer = match entry["layer"].as_str().unwrap_or("") {
        "硬件" => "硬件",
        "算法" => "算法",
        _ => "应用",
    };
    (explicit_layer, raw_grp.to_owned(), raw_sec.to_owned())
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
                        .child({
                            let c_sdo_cmd = c_hdr.clone();
                            let ep_sdo_cmd = entries_path.clone();
                            let c_sdo_pick = c_hdr.clone();
                            command_search_box(
                                c_hdr.sdo_search,
                                search_ph.clone(),
                                228.0,
                                None,
                                None,
                                move || {
                                    let arr = with_tracked_data(&c_sdo_cmd, false, false, |dc| {
                                        dc.resolve(&ep_sdo_cmd)
                                            .as_array()
                                            .cloned()
                                            .unwrap_or_default()
                                    });
                                    arr.into_iter()
                                        .map(|e| {
                                            let id = e["id"].as_str().unwrap_or("").to_owned();
                                            let lbl = e["label"].as_str().unwrap_or(&id).to_owned();
                                            let grp = e["group"].as_str().unwrap_or("其他").to_owned();
                                            let sec = e["section"].as_str().unwrap_or("").to_owned();
                                            let idx_s = e["index"].as_str().unwrap_or("").to_owned();
                                            let heading = if sec.is_empty() {
                                                grp.clone()
                                            } else {
                                                format!("{grp} · {sec}")
                                            };
                                            CommandSearchEntry {
                                                id: format!("{grp}||{lbl}"),
                                                label: lbl,
                                                group: heading,
                                                icon: Some("sdo"),
                                                hint: idx_s.clone(),
                                                keywords: vec![id, grp, sec, idx_s],
                                                disabled: false,
                                                checked: false,
                                            }
                                        })
                                        .collect()
                                },
                                move |picked| {
                                    if let Some((grp, lbl)) = picked.split_once("||") {
                                        c_sdo_pick.sdo_layer.set("全部".into());
                                        c_sdo_pick.sdo_group.set(grp.to_owned());
                                        c_sdo_pick.sdo_search.set(lbl.to_owned());
                                    }
                                },
                            )
                        })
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
                .child({
                    let c_sdo_conn = c_hdr.clone();
                    let sdo_conn_memo = computed(move || {
                        c_sdo_conn.link_fast.get()["connected"].as_bool() == Some(true)
                    });
                    dynamic(move || {
                        let is_conn = sdo_conn_memo.get();
                        let cr = c_ref.clone();
                        let cs = c_sav.clone();
                        let ct = c_rst.clone();
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(action_btn(
                                "读取",
                                Some("upload"),
                                BtnTone::Outline,
                                !is_conn,
                                move || {
                                    cr.call_rtlink("sdo.refresh", json!({}), Some("已读取设备参数"))
                                },
                            ))
                            .child(action_btn(
                                "写入",
                                Some("download"),
                                BtnTone::Primary,
                                !is_conn,
                                move || {
                                    cs.call_rtlink(
                                        "sdo.save_flash",
                                        json!({}),
                                        Some("参数已写入 Flash"),
                                    )
                                },
                            ))
                            .child(action_btn(
                                "重置",
                                Some("rotate-ccw"),
                                BtnTone::Outline,
                                !is_conn,
                                move || {
                                    ct.call_rtlink(
                                        "sdo.restore_defaults",
                                        json!({}),
                                        Some("已恢复默认参数"),
                                    )
                                },
                            ))
                            .into_element()
                    })
                })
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
                // Right Configuration-Style SDO Parameter Cards (`名称 | 数值 | 范围`) + Quick-Jump Outline
                .child({
                    let sdo_toc = PageTocRegistry::new();
                    let sdo_toc_rail = sdo_toc.clone();
                    view()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .h_full()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .bg(pal::APP_BG)
                        .child(
                            scroll()
                                .flex_1()
                                .h_full()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .bg(pal::APP_BG)
                                .child(dynamic(move || {
                                    let layer_filter = c_tbl.sdo_layer.get();
                                    let grp_filter = c_tbl.sdo_group.get();
                                    let q = c_tbl.sdo_search.get().trim().to_ascii_lowercase();
                                    let writable_only = c_tbl.sdo_writable_only.get();
                                    let (is_connected, entries) =
                                        with_tracked_data(&c_tbl, false, false, |dc| {
                                            (
                                                dc.resolve("$link/connected").as_bool() == Some(true),
                                                dc.resolve(&entries_path)
                                                    .as_array()
                                                    .cloned()
                                                    .unwrap_or_default(),
                                            )
                                        });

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
                                let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
                                let idx_str = entry["index"].as_str().unwrap_or("-").to_owned();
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
                                if let Some(b) = buckets.iter_mut().find(|(id, ..)| *id == bucket_id)
                                {
                                    b.3.push(entry);
                                } else {
                                    buckets.push((bucket_id, ly, heading, vec![entry]));
                                }
                            }

                            if shown == 0 {
                                return view().into_element();
                            }

                            buckets.sort_by_key(|(_, ly, ..)| match *ly {
                                "硬件" => 0,
                                "算法" => 1,
                                _ => 2,
                            });

                            let mut cards_col = view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .max_w(px(1080.0))
                                .p_4()
                                .gap_3p5();

                            for (b_ord, (_bucket_id, _ly, heading, items)) in
                                buckets.into_iter().enumerate()
                            {
                                provide_context(sdo_toc.for_block(b_ord as u32));
                                let mut card_rows: Vec<(String, AnyElement, String, bool)> =
                                    Vec::with_capacity(items.len());
                                for entry in items {
                                    let writable = entry["writable"].as_bool() == Some(true);
                                    let key = entry["id"].as_str().unwrap_or("").to_owned();
                                    let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
                                    let unit = entry["unit"].as_str().unwrap_or("").to_owned();
                                    let min = entry["min"].as_f64();
                                    let excl = entry["exclusiveMin"].as_bool().unwrap_or(false);
                                    let max = entry["max"].as_f64();
                                    let opts_obj = entry["options"].as_object();
                                    let has_enum = opts_obj.is_some_and(|m| !m.is_empty());
                                    let range_txt = if has_enum {
                                        "-".into()
                                    } else {
                                        format_range_bounds(min, excl, max)
                                    };
                                    let cur_val = &entry["value"];
                                    let editable = writable && is_connected;

                                    let val_cell = if editable {
                                        if let Some(map) = opts_obj.filter(|m| !m.is_empty()) {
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
                                                360.0,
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
                                            num_input_box(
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
                                            )
                                        }
                                    } else if !has_enum
                                        && let Some(num_v) = cur_val.as_f64()
                                    {
                                        num_input_box(
                                            Some(num_v),
                                            &unit,
                                            min,
                                            excl,
                                            max,
                                            true,
                                            |_| {},
                                        )
                                    } else {
                                        let clean_disp =
                                            format_enum_or_value(cur_val, Some(&entry["options"]));
                                        view()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .w_full()
                                            .max_w(px(360.0))
                                            .h(px(30.0))
                                            .px_2p5()
                                            .rounded(px(7.0))
                                            .bg(pal::MUTED_BG)
                                            .border_1()
                                            .border_color(pal::BORDER)
                                            .child(
                                                text(clean_disp)
                                                    .text_xs()
                                                    .text_color(pal::TEXT_SECONDARY),
                                            )
                                            .into_element()
                                    };

                                    card_rows.push((lbl, val_cell, range_txt, !writable));
                                }

                                cards_col = cards_col.child(section_card(
                                    heading,
                                    "",
                                    None,
                                    build_param_table_shell(card_rows),
                                ));
                            }

                            view()
                                .flex()
                                .flex_col()
                                .items_center()
                                .w_full()
                                .child(cards_col)
                                .into_element()
                        })),
                        )
                        .child(render_page_toc_rail(sdo_toc_rail))
                }),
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
            let connected = dc.resolve("$link/connected").as_bool() == Some(true);
            let list = dc
                .resolve(&wf_path)
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    json!({
                        "step": w["step"],
                        "id": w["id"],
                        "title": w["title"],
                        "actionLabel": w["actionLabel"],
                        "reActionLabel": w["reActionLabel"],
                        "completedLabel": w["completedLabel"],
                        "phase": w["phase"],
                        "calibrated": w["calibrated"],
                        "variants": w["variants"],
                        "activeVariantLabel": w["activeVariantLabel"],
                        "confirmLabel": w["confirmLabel"],
                        "discardLabel": w["discardLabel"]
                    })
                })
                .collect::<Vec<Value>>();
            (connected, list)
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let (is_connected, items) = skeleton.get();
        if items.is_empty() {
            return view().into_element();
        }

        let mut stack = view().flex().flex_col().w_full().gap_2();
        for (idx, wf) in items.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("").to_owned();
            let step = wf["step"].as_u64().unwrap_or((idx + 1) as u64);
            let title = wf["title"].as_str().unwrap_or("").to_owned();
            let default_verb = if title.contains("辨识") {
                "辨识"
            } else if title.contains("标零") {
                "标零"
            } else if title.contains("标定") {
                "标定"
            } else {
                "校准"
            };
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(default_verb)
                .to_owned();
            let re_action_lbl = wf["reActionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("重新{action_lbl}"));
            let completed_lbl = wf["completedLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("已{action_lbl}"));
            let phase = wf["phase"].as_str().unwrap_or("idle").to_owned();
            let is_calibrated =
                wf["calibrated"].as_bool().unwrap_or(false) || phase == "committed";
            let variants = wf["variants"].as_array().cloned().unwrap_or_default();
            let has_variants = !variants.is_empty();
            let active_var_lbl = wf["activeVariantLabel"].as_str().unwrap_or("").to_owned();
            let display_title = if (phase == "running" || phase == "pending_confirm")
                && !active_var_lbl.is_empty()
            {
                format!("{title} · {active_var_lbl}")
            } else {
                title
            };
            let confirm_lbl = wf["confirmLabel"].as_str().unwrap_or("写入").to_owned();
            let discard_lbl = wf["discardLabel"].as_str().unwrap_or("放弃").to_owned();

            let c1 = c.clone();
            let c2 = c.clone();
            let id1 = wf_id.clone();
            let id2 = wf_id.clone();
            let fp_cp = focus_panel.clone();

            let actions = match phase.as_str() {
                "running" => action_btn("中止", None, BtnTone::Danger, !is_connected, move || {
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
                        !is_connected,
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
                        !is_connected,
                        move || {
                            c2.call_rtlink("workflow.discard", json!({"id": id2}), None);
                        },
                    ))
                    .into_element(),
                _ if has_variants => view().into_element(),
                _ => {
                    let lbl = if is_calibrated {
                        re_action_lbl
                    } else {
                        action_lbl
                    };
                    action_btn(lbl, None, BtnTone::Outline, !is_connected, move || {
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
                                            .bg(if is_calibrated {
                                                pal::SUCCESS_SOFT
                                            } else {
                                                pal::MUTED_BG
                                            })
                                            .child(
                                                text(step.to_string())
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if is_calibrated {
                                                        pal::SUCCESS
                                                    } else {
                                                        pal::TEXT_SECONDARY
                                                    }),
                                            ),
                                    )
                                    .child(
                                        text(display_title)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(is_calibrated, |row| {
                                        row.child(
                                            view()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.0))
                                                .bg(pal::SUCCESS_SOFT)
                                                .child(
                                                    text(completed_lbl)
                                                        .text_size(px(10.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(pal::SUCCESS),
                                                ),
                                        )
                                    }),
                            )
                            .child(actions),
                    )
                    .when(
                        has_variants && phase != "running" && phase != "pending_confirm",
                        |card| {
                            let mut row = view().flex().flex_row().w_full().gap_1p5();
                            for var in &variants {
                                let vid = var["id"].as_str().unwrap_or("").to_owned();
                                let vlbl = var["label"].as_str().unwrap_or("").to_owned();
                                let v_done = var["calibrated"].as_bool().unwrap_or(false);
                                let cv = c.clone();
                                let wfid = wf_id.clone();
                                let fp_v = focus_panel.clone();
                                row = row.child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .child(action_btn(
                                            vlbl,
                                            v_done.then_some("check"),
                                            BtnTone::Outline,
                                            !is_connected,
                                            move || {
                                                if let Some(ref panel) = fp_v {
                                                    cv.focus_or_open_dock_panel(None, panel);
                                                }
                                                cv.call_rtlink(
                                                    "workflow.start",
                                                    json!({"id": wfid, "variant": vid}),
                                                    None,
                                                );
                                            },
                                        )),
                                );
                            }
                            card.child(row)
                        },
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
                    let mut last_date = String::new();
                    for entry in logs {
                        let date_s = entry["date"].as_str().unwrap_or("").trim();
                        if !date_s.is_empty() && date_s != last_date {
                            last_date = date_s.to_owned();
                            list = list.child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .px_3()
                                    .py_1()
                                    .bg(pal::CARD_SUBTLE)
                                    .border_b_1()
                                    .border_color(pal::BORDER)
                                    .child(
                                        text(last_date.clone())
                                            .text_size(px(11.0))
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_FAINT),
                                    )
                                    .child(view().flex_1().h(px(1.0)).bg(pal::BORDER)),
                            );
                        }
                        let ts_txt = entry["timestamp"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                let t = entry["timeS"].as_f64().unwrap_or(0.0);
                                format!("{t:6.2}s")
                            });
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
                                .gap_2p5()
                                .px_3()
                                .py_1()
                                .border_b_1()
                                .border_color(pal::BORDER)
                                .child(
                                    text(ts_txt)
                                        .w(px(86.0))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .font_family(pal::FONT_MONO)
                                        .text_color(pal::TEXT_FAINT),
                                )
                                .child(
                                    text(src.to_owned())
                                        .w(px(72.0))
                                        .flex_shrink_0()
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
                        return view().into_element();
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

fn render_pwm_timing_diagram_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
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
                let short = item["short"].as_str().filter(|s| !s.is_empty()).unwrap_or(full);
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
    let anim_sig = signal((0.18_f64, 0.35_f64)); // (anim_frac, mod_phase)

    // Leak-free ~35 fps animation ticker (stops automatically when block unmounts via `on_cleanup`)
    {
        let alive = Rc::new(std::cell::Cell::new(true));
        let alive_clean = Rc::clone(&alive);
        cleanup(move || {
            alive_clean.set(false);
        });

        fn schedule_pwm_tick(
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
                schedule_pwm_tick(alive, playing, dragging, anim);
            });
        }

        schedule_pwm_tick(alive, playing_sig, dragging_sig, anim_sig);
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

fn fft_radix2_in_place(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n <= 1 || !n.is_power_of_two() || im.len() != n {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -std::f64::consts::TAU / (len as f64);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0_f64;
            let mut w_im = 0.0_f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

fn is_right_axis_channel(buf: &ScopeSampleBuffer, ch_id: &str, ch_def: Option<&Value>) -> bool {
    if let Some(arr) = buf.axis_groups["right"].as_array()
        && arr.iter().any(|v| v.as_str() == Some(ch_id))
    {
        return true;
    }
    if let Some(arr) = buf.axis_groups["left"].as_array()
        && arr.iter().any(|v| v.as_str() == Some(ch_id))
    {
        return false;
    }
    let unit = ch_def
        .and_then(|d| d["unit"].as_str())
        .unwrap_or("");
    matches!(unit, "A" | "N·m" | "Nm")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ScopeViewMode {
    Follow,
    All,
    Manual { x_min: f64, x_max: f64 },
}

struct LocalScopeViewParams<'a> {
    visible: &'a [String],
    win_s: f64,
    view_mode: ScopeViewMode,
    scale_mode: &'a str,
    trig_mode: &'a str,
    trig_ch: &'a str,
    trig_edge: &'a str,
    trig_lvl: f64,
    frozen_t: Option<f64>,
    min_t_cut: Option<f64>,
    cursor_a: Option<f64>,
    cursor_b: Option<f64>,
    px_cols: usize,
}

fn find_local_trigger_t(
    buf: &ScopeSampleBuffer,
    end_idx: usize,
    min_t: f64,
    win_s: f64,
    trig_ch: &str,
    rising: bool,
    level: f64,
) -> Option<f64> {
    if end_idx < 4 {
        return None;
    }
    let col = buf.channels.iter().position(|c| c == trig_ch)? + 1;
    let latest_t = buf.rows.get(end_idx - 1)?.first().copied()?;
    let search_lo_t = (latest_t - win_s * 2.2).max(min_t);
    let lo_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < search_lo_t)
        .min(end_idx.saturating_sub(1));
    let target_latest = latest_t - win_s * 0.45;
    let mut best: Option<f64> = None;
    for idx in (lo_idx + 1)..end_idx {
        let r0 = &buf.rows[idx - 1];
        let r1 = &buf.rows[idx];
        let v0 = r0.get(col).copied().unwrap_or(f64::NAN);
        let v1 = r1.get(col).copied().unwrap_or(f64::NAN);
        if !v0.is_finite() || !v1.is_finite() {
            continue;
        }
        let crossed = if rising {
            v0 < level && v1 >= level
        } else {
            v0 > level && v1 <= level
        };
        if crossed {
            let t0 = r0[0];
            let t1 = r1[0];
            let dv = (v1 - v0).abs().max(1e-12);
            let frac = ((level - v0).abs() / dv).clamp(0.0, 1.0);
            let tc = t0 + frac * (t1 - t0);
            best = Some(tc);
            if tc >= target_latest {
                // Keep scanning up to `target_latest`, stop once we have a crisp crossing near middle-right
                if tc <= latest_t - win_s * 0.25 {
                    best = Some(tc);
                }
            }
        }
    }
    best
}

fn decimate_column_envelope(
    buf: &ScopeSampleBuffer,
    start_idx: usize,
    end_idx: usize,
    col: usize,
    x_min: f64,
    x_span: f64,
    buckets: usize,
) -> Vec<[f64; 2]> {
    let count = end_idx.saturating_sub(start_idx);
    if count == 0 {
        return Vec::new();
    }
    let max_raw = buckets.saturating_mul(2).max(256);
    if count <= max_raw {
        let mut out = Vec::with_capacity(count);
        for idx in start_idx..end_idx {
            let row = &buf.rows[idx];
            let t = row[0];
            let y = row.get(col).copied().unwrap_or(f64::NAN);
            if t.is_finite() && y.is_finite() {
                out.push([t, y]);
            }
        }
        return out;
    }

    let nb = buckets.max(128);
    let inv_span = (nb as f64) / x_span.max(1e-9);
    let mut out = Vec::with_capacity(nb * 2 + 4);
    let mut cur_b: Option<usize> = None;
    let mut first_pt = [0.0, 0.0];
    let mut last_pt = [0.0, 0.0];
    let mut min_pt = [0.0, f64::INFINITY];
    let mut max_pt = [0.0, f64::NEG_INFINITY];
    let mut min_ord = 0usize;
    let mut max_ord = 0usize;
    let mut ord = 0usize;

    let flush_bucket = |out: &mut Vec<[f64; 2]>,
                        first_pt: [f64; 2],
                        last_pt: [f64; 2],
                        min_pt: [f64; 2],
                        max_pt: [f64; 2],
                        min_ord: usize,
                        max_ord: usize| {
        out.push(first_pt);
        if min_ord <= max_ord {
            if (min_pt[0] - first_pt[0]).abs() > 1e-12 || (min_pt[1] - first_pt[1]).abs() > 1e-12 {
                out.push(min_pt);
            }
            if (max_pt[0] - min_pt[0]).abs() > 1e-12 || (max_pt[1] - min_pt[1]).abs() > 1e-12 {
                out.push(max_pt);
            }
        } else {
            if (max_pt[0] - first_pt[0]).abs() > 1e-12 || (max_pt[1] - first_pt[1]).abs() > 1e-12 {
                out.push(max_pt);
            }
            if (min_pt[0] - max_pt[0]).abs() > 1e-12 || (min_pt[1] - max_pt[1]).abs() > 1e-12 {
                out.push(min_pt);
            }
        }
        if let Some(&prev) = out.last()
            && ((last_pt[0] - prev[0]).abs() > 1e-12 || (last_pt[1] - prev[1]).abs() > 1e-12)
        {
            out.push(last_pt);
        }
    };

    for idx in start_idx..end_idx {
        let row = &buf.rows[idx];
        let t = row[0];
        let y = row.get(col).copied().unwrap_or(f64::NAN);
        if !t.is_finite() || !y.is_finite() {
            continue;
        }
        let b = (((t - x_min) * inv_span).floor().max(0.0) as usize).min(nb - 1);
        if cur_b != Some(b) {
            if cur_b.is_some() {
                flush_bucket(
                    &mut out, first_pt, last_pt, min_pt, max_pt, min_ord, max_ord,
                );
            }
            cur_b = Some(b);
            first_pt = [t, y];
            last_pt = [t, y];
            min_pt = [t, y];
            max_pt = [t, y];
            min_ord = 0;
            max_ord = 0;
            ord = 1;
        } else {
            last_pt = [t, y];
            if y < min_pt[1] {
                min_pt = [t, y];
                min_ord = ord;
            }
            if y > max_pt[1] {
                max_pt = [t, y];
                max_ord = ord;
            }
            ord += 1;
        }
    }
    if cur_b.is_some() {
        flush_bucket(
            &mut out, first_pt, last_pt, min_pt, max_pt, min_ord, max_ord,
        );
    }
    out
}

fn build_local_time_plot_doc(buf: &ScopeSampleBuffer, p: &LocalScopeViewParams<'_>) -> (Value, Option<Value>) {
    let win_s = p.win_s.max(0.02);
    let min_cut = p.min_t_cut.unwrap_or(f64::NEG_INFINITY);
    let first_valid_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < min_cut);
    let end_idx = if let Some(ft) = p.frozen_t {
        buf.rows
            .partition_point(|r| r.first().copied().unwrap_or(0.0) <= ft)
            .max(first_valid_idx)
    } else {
        buf.rows.len()
    };

    if end_idx <= first_valid_idx || buf.channels.is_empty() {
        return (
            json!({
                "xLabel": "",
                "xMin": 0.0,
                "xMax": win_s,
                "scaleMode": p.scale_mode,
                "series": []
            }),
            None,
        );
    }

    let first_t = buf.rows[first_valid_idx][0];
    let latest_t = buf.rows[end_idx - 1][0];

    let mut trig_t: Option<f64> = None;
    if p.trig_mode != "auto" && !p.trig_ch.is_empty() {
        trig_t = find_local_trigger_t(
            buf,
            end_idx,
            first_t,
            win_s,
            p.trig_ch,
            p.trig_edge != "falling",
            p.trig_lvl,
        );
    }

    let (x_min, x_max) = match p.view_mode {
        ScopeViewMode::Manual { x_min, x_max } if x_max > x_min + 1e-6 => (x_min, x_max),
        ScopeViewMode::All => {
            let span = (latest_t - first_t).max(0.05);
            (first_t, first_t + span)
        }
        _ => {
            if let Some(tt) = trig_t {
                let lo = (tt - win_s * 0.5).max(first_t);
                (lo, lo + win_s)
            } else if latest_t - first_t <= win_s {
                (first_t, first_t + win_s)
            } else {
                (latest_t - win_s, latest_t)
            }
        }
    };

    let win_start_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < x_min)
        .max(first_valid_idx);
    let win_end_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) <= x_max)
        .min(end_idx)
        .max(win_start_idx);

    let use_dual = p.scale_mode == "dual";
    let normalized = p.scale_mode == "normalized";
    let ov_total = end_idx.saturating_sub(first_valid_idx);

    let mut series_arr = Vec::new();
    let mut cursor_details = Vec::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !p.visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = c_idx + 1;
        let ch_def = buf.channel_defs.get(c_idx);
        let label = ch_def
            .and_then(|d| d["label"].as_str())
            .unwrap_or(ch_id.as_str());
        let unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let color_idx = ch_def
            .and_then(|d| d["colorIndex"].as_u64())
            .unwrap_or(c_idx as u64);
        let color_opt = ch_def.and_then(|d| d["color"].as_str());
        let right_axis = use_dual && !normalized && is_right_axis_channel(buf, ch_id, ch_def);

        let mut pts = decimate_column_envelope(
            buf,
            win_start_idx,
            win_end_idx,
            col,
            x_min,
            (x_max - x_min).max(1e-6),
            p.px_cols,
        );

        if normalized && pts.len() >= 2 {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for &[_, y] in &pts {
                lo = lo.min(y);
                hi = hi.max(y);
            }
            let mid = (hi + lo) * 0.5;
            let half = ((hi - lo) * 0.5).max(1e-6);
            for pt in &mut pts {
                pt[1] = ((pt[1] - mid) / half) * 90.0;
            }
        }

        if let (Some(ca), Some(cb)) = (p.cursor_a, p.cursor_b)
            && !pts.is_empty()
        {
            let sample_at = |tx: f64| -> f64 {
                pts.iter()
                    .min_by(|a, b| (a[0] - tx).abs().total_cmp(&(b[0] - tx).abs()))
                    .map(|pt| pt[1])
                    .unwrap_or(0.0)
            };
            let ya = sample_at(ca);
            let yb = sample_at(cb);
            let dy = yb - ya;
            if unit.is_empty() {
                cursor_details.push(format!("{label}: Δ={}", format_smart_num(dy)));
            } else {
                cursor_details.push(format!("{label}: Δ={} {unit}", format_smart_num(dy)));
            }
        }

        let mut ov_pts = Vec::new();
        if ov_total >= 4 && latest_t - first_t > win_s * 1.05 {
            let env = decimate_column_envelope(
                buf,
                first_valid_idx,
                end_idx,
                col,
                first_t,
                (latest_t - first_t).max(1e-6),
                144,
            );
            ov_pts = env.into_iter().map(|[x, y]| json!([x, y])).collect();
        }

        let pts_json: Vec<Value> = pts.into_iter().map(|[x, y]| json!([x, y])).collect();
        let mut s_obj = json!({
            "id": ch_id,
            "label": label,
            "shortLabel": label,
            "unit": if normalized { "%" } else { unit },
            "colorIndex": color_idx,
            "yAxis": if right_axis { "right" } else { "left" },
            "points": pts_json,
            "overview": ov_pts,
        });
        if let Some(hex) = color_opt {
            s_obj["color"] = json!(hex);
        }
        series_arr.push(s_obj);
    }

    let mut plot_doc = json!({
        "xLabel": "",
        "xMin": x_min,
        "xMax": x_max,
        "fullXMin": first_t,
        "fullXMax": latest_t.max(x_max),
        "scaleMode": p.scale_mode,
        "series": series_arr,
    });

    if p.trig_mode != "auto" {
        plot_doc["triggerMarker"] = json!({
            "level": p.trig_lvl,
            "locked": trig_t.is_some(),
            "t": trig_t,
        });
    }
    if let Some(ca) = p.cursor_a {
        plot_doc["cursorA"] = json!(ca);
    }
    if let Some(cb) = p.cursor_b {
        plot_doc["cursorB"] = json!(cb);
    }

    let cursor_summary = match (p.cursor_a, p.cursor_b) {
        (Some(ca), Some(cb)) => {
            let dt = (cb - ca).abs();
            let freq_str = if dt > 1e-9 {
                format!(" ({:.2} Hz)", 1.0 / dt)
            } else {
                String::new()
            };
            Some(json!({
                "headline": format!(
                    "A = {:.4} s   B = {:.4} s   |Δt| = {:.4} s{}",
                    ca, cb, dt, freq_str
                ),
                "details": cursor_details.join("   ")
            }))
        }
        (Some(ca), None) => Some(json!({
            "headline": format!("A = {:.4} s (点击波形放置游标 B)", ca),
            "details": ""
        })),
        _ => None,
    };

    (plot_doc, cursor_summary)
}

fn build_local_fft_plot_doc(
    buf: &ScopeSampleBuffer,
    visible: &[String],
    scale_mode: &str,
    frozen_t: Option<f64>,
    min_t_cut: Option<f64>,
) -> Value {
    let min_cut = min_t_cut.unwrap_or(f64::NEG_INFINITY);
    let first_valid_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < min_cut);
    let end_idx = if let Some(ft) = frozen_t {
        buf.rows
            .partition_point(|r| r.first().copied().unwrap_or(0.0) <= ft)
            .max(first_valid_idx)
    } else {
        buf.rows.len()
    };

    let avail = end_idx.saturating_sub(first_valid_idx);
    if avail < 16 || buf.channels.is_empty() {
        return json!({
            "xLabel": "频率 (Hz)",
            "xMin": 0.0,
            "xMax": 500.0,
            "scaleMode": "single",
            "series": []
        });
    }

    // Choose largest power-of-two window in `[16 ..= 2048]`
    let mut n_fft = 2048usize.min(avail);
    n_fft = 1usize << (usize::BITS - 1 - n_fft.leading_zeros());
    if n_fft < 16 {
        return json!({
            "xLabel": "频率 (Hz)",
            "xMin": 0.0,
            "xMax": 500.0,
            "scaleMode": "single",
            "series": []
        });
    }

    let start_idx = end_idx - n_fft;
    let t0 = buf.rows[start_idx][0];
    let t1 = buf.rows[end_idx - 1][0];
    let dt = ((t1 - t0) / ((n_fft - 1) as f64)).max(1e-6);
    let fs = (1.0 / dt).clamp(1.0, 100_000.0);
    let nyquist = fs * 0.5;
    let half_bins = n_fft / 2;
    let df = fs / (n_fft as f64);

    let use_dual = scale_mode == "dual";
    let mut series_arr = Vec::new();
    let mut re = vec![0.0_f64; n_fft];
    let mut im = vec![0.0_f64; n_fft];

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = c_idx + 1;
        let ch_def = buf.channel_defs.get(c_idx);
        let label = ch_def
            .and_then(|d| d["label"].as_str())
            .unwrap_or(ch_id.as_str());
        let unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let color_idx = ch_def
            .and_then(|d| d["colorIndex"].as_u64())
            .unwrap_or(c_idx as u64);
        let color_opt = ch_def.and_then(|d| d["color"].as_str());
        let right_axis = use_dual && is_right_axis_channel(buf, ch_id, ch_def);

        // Compute DC mean & apply coherent-gain Hann window (`2.0` Hann amplitude correction)
        let mut sum = 0.0_f64;
        let mut valid_n = 0usize;
        for k in 0..n_fft {
            let v = buf.rows[start_idx + k]
                .get(col)
                .copied()
                .unwrap_or(0.0);
            if v.is_finite() {
                sum += v;
                valid_n += 1;
            }
        }
        let mean = if valid_n > 0 {
            sum / (valid_n as f64)
        } else {
            0.0
        };

        let denom = (n_fft - 1).max(1) as f64;
        for k in 0..n_fft {
            let v = buf.rows[start_idx + k]
                .get(col)
                .copied()
                .filter(|x| x.is_finite())
                .unwrap_or(mean);
            let hann = 0.5 * (1.0 - (std::f64::consts::TAU * (k as f64) / denom).cos());
            re[k] = (v - mean) * hann;
            im[k] = 0.0;
        }

        fft_radix2_in_place(&mut re, &mut im);

        // Single-sided amplitude spectrum (`2 / (N * 0.5) = 4 / N` with Hann coherent gain 0.5)
        let amp_scale = 4.0 / (n_fft as f64);
        let mut pts = Vec::with_capacity(half_bins);
        for bin in 1..=half_bins {
            let freq = (bin as f64) * df;
            let mag = (re[bin].hypot(im[bin])) * amp_scale;
            pts.push(json!([freq, mag]));
        }

        let mut s_obj = json!({
            "id": ch_id,
            "label": label,
            "shortLabel": label,
            "unit": unit,
            "colorIndex": color_idx,
            "yAxis": if right_axis { "right" } else { "left" },
            "points": pts,
            "overview": [],
        });
        if let Some(hex) = color_opt {
            s_obj["color"] = json!(hex);
        }
        series_arr.push(s_obj);
    }

    json!({
        "xLabel": "",
        "xMin": 0.0,
        "xMax": nyquist.max(10.0),
        "scaleMode": if use_dual { "dual" } else { "single" },
        "series": series_arr,
    })
}

fn render_oscilloscope_block(ctx: &StudioCtx) -> AnyElement {
    let time_chart_size = signal((820.0_f64, 420.0_f64));
    let fft_chart_size = signal((820.0_f64, 240.0_f64));
    let time_hover_x = signal(None::<f64>);
    let fft_hover_x = signal(None::<f64>);
    let last_wheel = Rc::new(RefCell::new(Instant::now() - Duration::from_secs(1)));

    let link_full_sig = ctx.link_full;
    let scope_gen_sig = ctx.scope_gen;
    let scope_buf_rc = Rc::clone(&ctx.scope_buf);

    // Per-dock-instance independent oscilloscope state (each multi-dock scope panel has its own!)
    let init_vis = {
        let b = scope_buf_rc.borrow();
        if !b.default_visible.is_empty() {
            b.default_visible.clone()
        } else {
            ctx.scope_frame.get_untracked()["channelChips"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["active"].as_bool() == Some(true))
                .filter_map(|c| c["id"].as_str().map(str::to_owned))
                .collect()
        }
    };
    let visible_channels = signal(init_vis);
    let hidden_channels = signal(std::collections::BTreeSet::<String>::new());
    let add_ch_pop_open = signal(false);
    let add_ch_query = signal(String::new());
    let user_customized = signal(false);
    let win_s_sig = signal(2.0_f64);
    let win_interacting = signal(false);
    let view_mode_sig = signal(ScopeViewMode::Follow);
    let drag_last_x = Rc::new(RefCell::new(None::<f64>));
    let scale_mode_sig = signal("dual".to_owned());
    let trig_mode_sig = signal("auto".to_owned());
    let trig_ch_sig = signal(String::new());
    let trig_edge_sig = signal("rising".to_owned());
    let trig_lvl_sig = signal(0.0_f64);
    let show_fft_sig = signal(false);
    let paused_sig = signal(false);
    let frozen_t_sig = signal(None::<f64>);
    let local_min_t_sig = signal(None::<f64>);
    let show_cursors_sig = signal(false);
    let cursor_a_sig = signal(None::<f64>);
    let cursor_b_sig = signal(None::<f64>);
    let next_cursor_b = signal(false);

    // Sync active plotted channels with `ctx.active_scope_channels` & respond to PDO card clicks!
    {
        let act_sig = ctx.active_scope_channels;
        effect(move || {
            let added = visible_channels.get();
            let hid = hidden_channels.get();
            let plotted: Vec<String> = added
                .into_iter()
                .filter(|c| !hid.contains(c))
                .collect();
            if act_sig.get_untracked() != plotted {
                act_sig.set(plotted);
            }
        });
    }
    {
        let tog_req_sig = ctx.scope_toggle_req;
        let last_handled = Rc::new(RefCell::new(0u64));
        effect(move || {
            if let Some((seq, ch_id)) = tog_req_sig.get()
                && seq != *last_handled.borrow()
            {
                *last_handled.borrow_mut() = seq;
                let mut next = visible_channels.get_untracked();
                let mut hid = hidden_channels.get_untracked();
                if let Some(pos) = next.iter().position(|x| x == &ch_id) {
                    if hid.remove(&ch_id) {
                        hidden_channels.set(hid);
                    } else {
                        next.remove(pos);
                        visible_channels.set(next);
                    }
                } else {
                    hid.remove(&ch_id);
                    hidden_channels.set(hid);
                    next.push(ch_id);
                    visible_channels.set(next);
                }
                user_customized.set(true);
            }
        });
    }

    // Seed default visible channels & default trigger channel once `scope_buf` receives profile metadata
    {
        let buf_seed = Rc::clone(&scope_buf_rc);
        effect(move || {
            let _ = scope_gen_sig.get();
            let b = buf_seed.borrow();
            if !user_customized.get_untracked()
                && visible_channels.get_untracked().is_empty()
                && !b.default_visible.is_empty()
            {
                visible_channels.set(b.default_visible.clone());
            }
            if trig_ch_sig.get_untracked().is_empty() {
                let pick = visible_channels
                    .get_untracked()
                    .first()
                    .cloned()
                    .or_else(|| b.channels.first().cloned())
                    .unwrap_or_default();
                if !pick.is_empty() {
                    trig_ch_sig.set(pick);
                }
            }
        });
    }

    let sample_hz_sig = signal(
        ctx.link_full.get_untracked()["connection"]["sampleHz"]
            .as_f64()
            .unwrap_or(1000.0)
            .clamp(10.0, 50_000.0),
    );
    let sample_interacting = signal(false);
    {
        let lf_hz = link_full_sig;
        effect(move || {
            let ext = lf_hz.get()["connection"]["sampleHz"]
                .as_f64()
                .unwrap_or(1000.0)
                .clamp(10.0, 50_000.0);
            if !sample_interacting.get_untracked()
                && (sample_hz_sig.get_untracked() - ext).abs() > 1e-6
            {
                sample_hz_sig.set(ext);
            }
        });
    }
    let sample_span_memo = computed(move || 5000.0_f64);
    let sample_unit_memo = computed(move || "Hz".to_owned());
    let win_span_memo = computed(move || 60.0_f64);
    let win_unit_memo = computed(move || "s".to_owned());

    // Structural channel metadata memo (recomputes ONLY when channel list changes, NOT at 60 FPS!)
    let buf_meta = Rc::clone(&scope_buf_rc);
    let sc_fallback = ctx.scope_frame;
    let channel_defs_memo = computed(move || {
        let _ = scope_gen_sig.get();
        let b = buf_meta.borrow();
        if !b.channel_defs.is_empty() {
            b.channel_defs.clone()
        } else {
            sc_fallback.get()["channelChips"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        }
    });

    let plotted_channels_memo = computed(move || {
        let hid = hidden_channels.get();
        visible_channels
            .get()
            .into_iter()
            .filter(|c| !hid.contains(c))
            .collect::<Vec<_>>()
    });

    let buf_time = Rc::clone(&scope_buf_rc);
    let time_plot_memo = computed(move || {
        let _ = scope_gen_sig.get();
        let vis = plotted_channels_memo.get();
        let win_s = win_s_sig.get();
        let vm = view_mode_sig.get();
        let scale_m = scale_mode_sig.get();
        let tm = trig_mode_sig.get();
        let tc = trig_ch_sig.get();
        let te = trig_edge_sig.get();
        let tl = trig_lvl_sig.get();
        let paused = paused_sig.get();
        let ft = if paused { frozen_t_sig.get() } else { None };
        let min_cut = local_min_t_sig.get();
        let show_cur = show_cursors_sig.get();
        let ca = if show_cur { cursor_a_sig.get() } else { None };
        let cb = if show_cur { cursor_b_sig.get() } else { None };
        let (w, _) = time_chart_size.get();
        let px_cols = (w.round() as usize).clamp(240, 2400);
        let b = buf_time.borrow();
        build_local_time_plot_doc(
            &b,
            &LocalScopeViewParams {
                visible: &vis,
                win_s,
                view_mode: vm,
                scale_mode: &scale_m,
                trig_mode: &tm,
                trig_ch: &tc,
                trig_edge: &te,
                trig_lvl: tl,
                frozen_t: ft,
                min_t_cut: min_cut,
                cursor_a: ca,
                cursor_b: cb,
                px_cols,
            },
        )
    });

    let time_drawing = computed(move || {
        let (plot_doc, _) = time_plot_memo.get();
        let (w, h) = time_chart_size.get();
        let (painter, _) = paint_oscilloscope_canvas(&plot_doc, w, h, dark(), time_hover_x.get());
        painter.finish()
    });
    let cursor_summary_memo = computed(move || time_plot_memo.get().1);

    let buf_fft = Rc::clone(&scope_buf_rc);
    let fft_drawing = computed(move || {
        if !show_fft_sig.get() {
            return Painter::new().finish();
        }
        let _ = scope_gen_sig.get();
        let vis = plotted_channels_memo.get();
        let scale_m = scale_mode_sig.get();
        let ft = if paused_sig.get() {
            frozen_t_sig.get()
        } else {
            None
        };
        let min_cut = local_min_t_sig.get();
        let (w, h) = fft_chart_size.get();
        let b = buf_fft.borrow();
        let fft_doc = build_local_fft_plot_doc(&b, &vis, &scale_m, ft, min_cut);
        let (painter, _) = paint_oscilloscope_canvas(&fft_doc, w, h, dark(), fft_hover_x.get());
        painter.finish()
    });

    let c_hz = ctx.clone();
    let c_csv = ctx.clone();
    let buf_for_50 = Rc::clone(&scope_buf_rc);
    let buf_for_pause = Rc::clone(&scope_buf_rc);
    let buf_for_clear = Rc::clone(&scope_buf_rc);
    let buf_for_cur = Rc::clone(&scope_buf_rc);

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        // Two-Row Oscilloscope Header:
        // Row 1: Controls (Sample Rate, Time Window, Scale, Trigger, FFT Spectrum, Freeze, Cursors, Clear, CSV)
        // Row 2: Channel Selector Pills (colored dot + label ONLY, no live numeric values)
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_3()
                .py_1p5()
                .gap_1p5()
                .bg(pal::CARD_BG)
                .border_b_1()
                .border_color(pal::BORDER)
                .child({
                    let c_hz_cb = c_hz.clone();
                    let c_csv_cb = c_csv.clone();
                    let b50 = Rc::clone(&buf_for_50);
                    let bpause = Rc::clone(&buf_for_pause);
                    let bclr = Rc::clone(&buf_for_clear);
                    let bcur = Rc::clone(&buf_for_cur);

                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(
                            view().w(px(104.0)).child(value_slider_box_with_default_max(
                                sample_hz_sig,
                                sample_interacting,
                                sample_span_memo,
                                Some(10.0),
                                Some(50_000.0),
                                Some(5000.0),
                                26.0,
                                sample_unit_memo,
                                move |v| {
                                    c_hz_cb.call_rtlink(
                                        "conn.set",
                                        json!({"sampleHz": v.round().max(10.0)}),
                                        None,
                                    );
                                },
                            )),
                        )
                        .child(
                            view().w(px(100.0)).child(value_slider_box_with_default_max(
                                win_s_sig,
                                win_interacting,
                                win_span_memo,
                                Some(0.05),
                                None,
                                Some(60.0),
                                26.0,
                                win_unit_memo,
                                move |v| {
                                    win_s_sig.set(v.max(0.05));
                                },
                            )),
                        )
                        .child(tabs_bar_reactive(
                            move || scale_mode_sig.get(),
                            &[
                                ("dual", "双轴"),
                                ("normalized", "归一化"),
                                ("single", "单轴"),
                            ],
                            true,
                            false,
                            move |m| scale_mode_sig.set(m),
                        ))
                        .child(tabs_bar_reactive(
                            move || trig_mode_sig.get(),
                            &[("auto", "自动"), ("normal", "边沿"), ("single", "单次")],
                            true,
                            false,
                            move |m| {
                                if m != "single" && paused_sig.get_untracked() {
                                    paused_sig.set(false);
                                    frozen_t_sig.set(None);
                                }
                                trig_mode_sig.set(m);
                            },
                        ))
                        .child(dynamic(move || {
                            let defs = channel_defs_memo.get();
                            let cur_ch = trig_ch_sig.get();
                            let opts: Vec<Value> = defs
                                .iter()
                                .filter(|d| d["hidden"].as_bool() != Some(true))
                                .filter_map(|d| {
                                    let id = d["id"].as_str()?;
                                    let lbl = d["label"].as_str().unwrap_or(id);
                                    Some(json!({"value": id, "label": lbl}))
                                })
                                .collect();
                            dropdown_select(&json!(cur_ch), &opts, "触发源", 96.0, move |v| {
                                if let Some(ch) = v.as_str() {
                                    trig_ch_sig.set(ch.to_owned());
                                }
                            })
                        }))
                        .child(tabs_bar_reactive(
                            move || trig_edge_sig.get(),
                            &[("rising", "↑"), ("falling", "↓")],
                            true,
                            false,
                            move |e| trig_edge_sig.set(e),
                        ))
                        .child(dynamic(move || {
                            let lvl = trig_lvl_sig.get();
                            view()
                                .w(px(46.0))
                                .child(num_input_box(
                                    Some(lvl),
                                    "",
                                    None,
                                    false,
                                    None,
                                    false,
                                    move |n| trig_lvl_sig.set(n),
                                ))
                                .into_element()
                        }))
                        .child(compact_btn("50%", false, move || {
                            let b = b50.borrow();
                            let tc = trig_ch_sig.get_untracked();
                            if let Some(pos) = b.channels.iter().position(|c| c == &tc) {
                                let col = pos + 1;
                                let take_n = b.rows.len().min(512);
                                let mut lo = f64::INFINITY;
                                let mut hi = f64::NEG_INFINITY;
                                for r in b.rows.iter().rev().take(take_n) {
                                    if let Some(&v) = r.get(col)
                                        && v.is_finite()
                                    {
                                        lo = lo.min(v);
                                        hi = hi.max(v);
                                    }
                                }
                                if lo.is_finite() && hi.is_finite() {
                                    trig_lvl_sig.set(((lo + hi) * 0.5 * 1000.0).round() / 1000.0);
                                }
                            }
                        }))
                        .child(dynamic(move || {
                            let fft_on = show_fft_sig.get();
                            compact_btn("频谱", fft_on, move || {
                                show_fft_sig.set(!fft_on);
                            })
                        }))
                        .child(dynamic(move || {
                            let is_paused = paused_sig.get();
                            let bp = Rc::clone(&bpause);
                            compact_btn(
                                if is_paused { "恢复" } else { "冻结" },
                                is_paused,
                                move || {
                                    if is_paused {
                                        paused_sig.set(false);
                                        frozen_t_sig.set(None);
                                    } else {
                                        let last_t = bp
                                            .borrow()
                                            .rows
                                            .back()
                                            .and_then(|r| r.first().copied());
                                        frozen_t_sig.set(last_t);
                                        paused_sig.set(true);
                                    }
                                },
                            )
                        }))
                        .child(dynamic(move || {
                            let cur_on = show_cursors_sig.get();
                            let bc = Rc::clone(&bcur);
                            compact_btn("A/B 游标", cur_on, move || {
                                if cur_on {
                                    show_cursors_sig.set(false);
                                    cursor_a_sig.set(None);
                                    cursor_b_sig.set(None);
                                } else {
                                    let latest = bc
                                        .borrow()
                                        .rows
                                        .back()
                                        .and_then(|r| r.first().copied())
                                        .unwrap_or(2.0);
                                    let w = win_s_sig.get_untracked().max(0.1);
                                    let lo = (latest - w).max(0.0);
                                    cursor_a_sig.set(Some(lo + w * 0.30));
                                    cursor_b_sig.set(Some(lo + w * 0.70));
                                    next_cursor_b.set(false);
                                    show_cursors_sig.set(true);
                                }
                            })
                        }))
                        .child(compact_btn("清空", false, move || {
                            let last_t = bclr
                                .borrow()
                                .rows
                                .back()
                                .and_then(|r| r.first().copied());
                            if let Some(t) = last_t {
                                local_min_t_sig.set(Some(t + 1e-6));
                            }
                            frozen_t_sig.set(None);
                            paused_sig.set(false);
                        }))
                        .child(compact_btn("导出 CSV", false, move || {
                            c_csv_cb.call_rtscope(json!({"action": "export_csv"}));
                        }))
                })
                // Row 2: Added Channel Pills `[ ● 通道名 | × ]` + `+ 通道` Command Picker (NO `默认通道` button!)
                .child(dynamic(move || {
                    let defs = channel_defs_memo.get();
                    let vis = visible_channels.get();
                    let hid = hidden_channels.get();
                    let mut chip_row = view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5();

                    for cid in &vis {
                        let Some((c_idx, ch)) = defs
                            .iter()
                            .enumerate()
                            .find(|(_, d)| d["id"].as_str() == Some(cid.as_str()))
                        else {
                            continue;
                        };
                        if ch["hidden"].as_bool() == Some(true) {
                            continue;
                        }
                        let clbl = ch["label"].as_str().unwrap_or(cid).to_owned();
                        let is_hidden = hid.contains(cid);
                        let pal_idx = ch["colorIndex"]
                            .as_u64()
                            .map(|v| v as usize)
                            .unwrap_or(c_idx);
                        let [lr, lg, lb] = pal::scope_rgb(false, pal_idx);
                        let [dr, dg, db] = pal::scope_rgb(true, pal_idx);
                        let lc = ((lr as u32) << 16) | ((lg as u32) << 8) | (lb as u32);
                        let dc_u = ((dr as u32) << 16) | ((dg as u32) << 8) | (db as u32);
                        let ch_col = AdaptiveColor::rgb(lc, dc_u);
                        let cid_hide = cid.clone();
                        let cid_del = cid.clone();

                        chip_row = chip_row.child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .h(px(23.0))
                                .pl_2p5()
                                .pr_1()
                                .gap_1()
                                .rounded_full()
                                .bg(if is_hidden { pal::MUTED_BG } else { pal::CARD_BG })
                                .border_1()
                                .border_color(if is_hidden { pal::BORDER } else { ch_col })
                                .opacity(if is_hidden { 0.52 } else { 1.0 })
                                .child(
                                    button()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_1p5()
                                        .h_full()
                                        .cursor(Cursor::Pointer)
                                        .on_press(move || {
                                            let mut set = hidden_channels.get_untracked();
                                            if !set.remove(&cid_hide) {
                                                set.insert(cid_hide.clone());
                                            }
                                            hidden_channels.set(set);
                                        })
                                        .child(view().size(px(7.0)).rounded_full().bg(ch_col))
                                        .child(
                                            text(clbl)
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(pal::TEXT_PRIMARY),
                                        ),
                                )
                                .child(
                                    button()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(16.0))
                                        .rounded_full()
                                        .cursor(Cursor::Pointer)
                                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                                        .on_press(move || {
                                            let mut next = visible_channels.get_untracked();
                                            next.retain(|x| x != &cid_del);
                                            let mut set = hidden_channels.get_untracked();
                                            set.remove(&cid_del);
                                            hidden_channels.set(set);
                                            user_customized.set(true);
                                            visible_channels.set(next);
                                        })
                                        .child(icon_svg("x", 10.5).text_color(pal::TEXT_MUTED)),
                                ),
                        );
                    }

                    // `+ 通道` popover powered by `nsh_base::command`!
                    let cmd_items: Vec<CommandItem> = defs
                        .iter()
                        .filter(|d| d["hidden"].as_bool() != Some(true))
                        .filter_map(|d| {
                            let id = d["id"].as_str()?;
                            if id.is_empty() {
                                return None;
                            }
                            let lbl = d["label"].as_str().unwrap_or(id);
                            let unit = d["unit"].as_str().unwrap_or("");
                            let grp = d["group"].as_str().unwrap_or("通道");
                            let is_added = vis.iter().any(|v| v == id);
                            let mut it = CommandItem::new(id.to_owned(), lbl.to_owned())
                                .group(grp.to_owned())
                                .checked(is_added);
                            if !unit.is_empty() {
                                it = it.keywords([id.to_owned(), unit.to_owned(), grp.to_owned()]);
                            } else {
                                it = it.keywords([id.to_owned(), grp.to_owned()]);
                            }
                            Some(it)
                        })
                        .collect();
                    let defs_for_item = defs.clone();

                    chip_row = chip_row.child(
                        popover()
                            .open(move || add_ch_pop_open.get())
                            .placement(Placement::Bottom)
                            .align(Align::Start)
                            .offset(px(5.0))
                            .on_open_change(move |ev: &PopoverEvent| {
                                if let PopoverEvent::OpenChange(next, _) = ev {
                                    if *next {
                                        add_ch_query.set(String::new());
                                    }
                                    add_ch_pop_open.set(*next);
                                }
                            })
                            .trigger(
                                view()
                                    .focusable(true)
                                    .role(AccessibilityRole::Button)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .h(px(23.0))
                                    .px_2p5()
                                    .rounded_full()
                                    .cursor(Cursor::Pointer)
                                    .bg(pal::RAISED_BG)
                                    .border_1()
                                    .border_color(pal::CONTROL_BORDER)
                                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                                    .child(icon_svg("plus", 11.0).text_color(pal::TEXT_SECONDARY))
                                    .child(
                                        text("通道")
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::TEXT_SECONDARY),
                                    ),
                            )
                            .child(
                                view()
                                    .app_class("shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95")
                                    .flex()
                                    .flex_col()
                                    .w(px(276.0))
                                    .p(px(6.0))
                                    .rounded(px(10.0))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::CONTROL_BORDER)
                                    .overflow_hidden()
                                    .child(
                                        command()
                                            .items(cmd_items)
                                            .query(move || Some(SharedString::from(add_ch_query.get())))
                                            .placeholder("搜索并添加/移除通道…")
                                            .auto_focus(true)
                                            .separator(true)
                                            .search_bar_style(|s| {
                                                s.flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .h(px(30.0))
                                                    .px(px(8.0))
                                                    .mb(px(4.0))
                                                    .gap(px(6.0))
                                                    .rounded(px(7.0))
                                                    .bg(pal::FIELD_BG)
                                                    .border(px(1.5))
                                                    .border_color(pal::BRAND_INK)
                                            })
                                            .search_style(|s| {
                                                s.flex_1()
                                                    .min_w(px(0.0))
                                                    .text_xs()
                                                    .text_color(pal::TEXT_PRIMARY)
                                                    .bg(AdaptiveColor::TRANSPARENT)
                                            })
                                            .search_prefix(
                                                icon_svg("search", 12.5).text_color(pal::TEXT_FAINT),
                                            )
                                            .list_style(|s| s.max_h(px(260.0)))
                                            .group_style(|s| {
                                                s.px(px(8.0))
                                                    .pt(px(5.0))
                                                    .pb(px(2.5))
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_MUTED)
                                            })
                                            .separator_style(|s| {
                                                s.h(px(1.0)).my(px(3.5)).bg(pal::BORDER)
                                            })
                                            .item_class(
                                                "group transition-colors duration-100 ease-out focus:bg-[#E4F2C3] dark:focus:bg-[#27321E]",
                                            )
                                            .item_style(|s| {
                                                s.flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .w_full()
                                                    .px(px(8.0))
                                                    .py(px(5.5))
                                                    .gap(px(8.0))
                                                    .rounded(px(6.0))
                                                    .cursor(Cursor::Pointer)
                                                    .text_xs()
                                                    .text_color(pal::TEXT_PRIMARY)
                                            })
                                            .render_group(|g: &CommandGroup| {
                                                text(g.heading.clone())
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_MUTED)
                                            })
                                            .render_item(move |entry: &CommandEntry| {
                                                let (pal_idx, unit) = defs_for_item
                                                    .iter()
                                                    .enumerate()
                                                    .find(|(_, d)| {
                                                        d["id"].as_str() == Some(entry.id.as_str())
                                                    })
                                                    .map(|(i, d)| {
                                                        (
                                                            d["colorIndex"]
                                                                .as_u64()
                                                                .map(|v| v as usize)
                                                                .unwrap_or(i),
                                                            d["unit"]
                                                                .as_str()
                                                                .unwrap_or("")
                                                                .to_owned(),
                                                        )
                                                    })
                                                    .unwrap_or((0, String::new()));
                                                let [lr, lg, lb] = pal::scope_rgb(false, pal_idx);
                                                let [dr, dg, db] = pal::scope_rgb(true, pal_idx);
                                                let lc = ((lr as u32) << 16)
                                                    | ((lg as u32) << 8)
                                                    | (lb as u32);
                                                let dc_u = ((dr as u32) << 16)
                                                    | ((dg as u32) << 8)
                                                    | (db as u32);
                                                let dot_c = AdaptiveColor::rgb(lc, dc_u);

                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .w_full()
                                                    .min_w(px(0.0))
                                                    .gap_2()
                                                    .child(
                                                        view()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .flex_1()
                                                            .min_w(px(0.0))
                                                            .gap_2()
                                                            .child(
                                                                view()
                                                                    .size(px(7.5))
                                                                    .rounded_full()
                                                                    .bg(dot_c),
                                                            )
                                                            .child(
                                                                text(entry.label.clone())
                                                                    .flex_1()
                                                                    .min_w(px(0.0))
                                                                    .truncate()
                                                                    .text_xs()
                                                                    .text_color(pal::TEXT_PRIMARY),
                                                            ),
                                                    )
                                                    .child(
                                                        view()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .when(!unit.is_empty(), |r| {
                                                                r.child(
                                                                    text(unit)
                                                                        .text_size(px(11.0))
                                                                        .font_family(pal::FONT_MONO)
                                                                        .text_color(pal::TEXT_FAINT),
                                                                )
                                                            })
                                                            .child(
                                                                view()
                                                                    .w(px(15.0))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .when(entry.checked, |ck| {
                                                                        ck.child(
                                                                            icon_svg("check", 12.5)
                                                                                .text_color(pal::BRAND_INK),
                                                                        )
                                                                    }),
                                                            ),
                                                    )
                                            })
                                            .on_query_change(move |q: &SharedString| {
                                                add_ch_query.set(q.to_string());
                                            })
                                            .on_select(move |chosen: &SharedString| {
                                                let cid = chosen.to_string();
                                                let mut next = visible_channels.get_untracked();
                                                if let Some(pos) =
                                                    next.iter().position(|x| x == &cid)
                                                {
                                                    next.remove(pos);
                                                } else {
                                                    next.push(cid.clone());
                                                }
                                                let mut set = hidden_channels.get_untracked();
                                                set.remove(&cid);
                                                hidden_channels.set(set);
                                                user_customized.set(true);
                                                visible_channels.set(next);
                                            })
                                            .on_cancel(move || {
                                                add_ch_pop_open.set(false);
                                            }),
                                    ),
                            ),
                    );
                    chip_row.into_element()
                })),
        )
        // Optional A/B Cursor Measurement Strip
        .child(dynamic(move || {
            let Some(cs) = cursor_summary_memo.get() else {
                return view().into_element();
            };
            let head = cs["headline"].as_str().unwrap_or("").to_owned();
            let det = cs["details"].as_str().unwrap_or("").to_owned();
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
                    show_cursors_sig.set(false);
                    cursor_a_sig.set(None);
                    cursor_b_sig.set(None);
                }))
                .into_element()
        }))
        // Plot Area: Time-Domain on top + optional FFT Spectrum stacked vertically underneath (`上下放置`)
        .child({
            let lw_wheel = Rc::clone(&last_wheel);
            let last_press_track: Rc<RefCell<Option<(Instant, f64, f64)>>> =
                Rc::new(RefCell::new(None));
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(180.0))
                .p_2()
                .gap_2()
                .child(
                    view()
                        .relative()
                        .flex_1()
                        .w_full()
                        .min_h(px(120.0))
                        .rounded_lg()
                        .overflow_hidden()
                        .cursor(Cursor::Crosshair)
                        .on_layout(
                            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                                let w = f64::from(b.size.width.0.round()).max(260.0);
                                let h = f64::from(b.size.height.0.round()).max(120.0);
                                let (ow, oh) = time_chart_size.get_untracked();
                                if (w - ow).abs() >= 2.0 || (h - oh).abs() >= 2.0 {
                                    time_chart_size.set((w, h));
                                }
                            },
                        )
                        .on_mouse_move({
                            let dlx = Rc::clone(&drag_last_x);
                            move |e: &MouseEvent| {
                                let px_x = f64::from(e.position.x.0);
                                time_hover_x.set(Some(px_x));
                                if e.pressed_button == Some(MouseButton::Left) {
                                    let prev_opt = *dlx.borrow();
                                    if let Some(prev_x) = prev_opt {
                                        let dx = px_x - prev_x;
                                        if dx.abs() >= 1.5 {
                                            let (plot_doc, _) = time_plot_memo.get_untracked();
                                            let (w, _) = time_chart_size.get_untracked();
                                            let (_, plot_w, x_min, x_max) =
                                                scope_plot_x_bounds(&plot_doc, w);
                                            if plot_w > 10.0 {
                                                let dt = -dx * (x_max - x_min) / plot_w;
                                                view_mode_sig.set(ScopeViewMode::Manual {
                                                    x_min: x_min + dt,
                                                    x_max: x_max + dt,
                                                });
                                            }
                                            *dlx.borrow_mut() = Some(px_x);
                                        }
                                    } else {
                                        *dlx.borrow_mut() = Some(px_x);
                                    }
                                } else if dlx.borrow().is_some() {
                                    *dlx.borrow_mut() = None;
                                }
                            }
                        })
                        .on_mouse_leave({
                            let dlx = Rc::clone(&drag_last_x);
                            move |_: &MouseEvent| {
                                time_hover_x.set(None);
                                *dlx.borrow_mut() = None;
                            }
                        })
                        .on_press({
                            let lpt = Rc::clone(&last_press_track);
                            move |e: &PressEvent| {
                                let px_x = f64::from(e.position.x.0);
                                let px_y = f64::from(e.position.y.0);
                                let now = Instant::now();
                                let mut is_dbl = e.clicks >= 2;
                                if !is_dbl {
                                    if let Some((prev_t, ox, oy)) = *lpt.borrow()
                                        && now.duration_since(prev_t) <= Duration::from_millis(380)
                                        && (px_x - ox).hypot(px_y - oy) <= 10.0
                                    {
                                        is_dbl = true;
                                    }
                                }
                                if is_dbl {
                                    *lpt.borrow_mut() = None;
                                    // Authentic `abd_foc` double-click cycle:
                                    // Manual / All -> Follow (`跟随`), Follow -> All (`全览`)!
                                    let next_mode = match view_mode_sig.get_untracked() {
                                        ScopeViewMode::Follow => ScopeViewMode::All,
                                        ScopeViewMode::All | ScopeViewMode::Manual { .. } => {
                                            ScopeViewMode::Follow
                                        }
                                    };
                                    view_mode_sig.set(next_mode);
                                    return;
                                }
                                *lpt.borrow_mut() = Some((now, px_x, px_y));
                                if !show_cursors_sig.get_untracked() {
                                    return;
                                }
                                let (plot_doc, _) = time_plot_memo.get_untracked();
                                let (w, _) = time_chart_size.get_untracked();
                                let (pad_l, plot_w, x_min, x_max) =
                                    scope_plot_x_bounds(&plot_doc, w);
                                if px_x >= pad_l && px_x <= pad_l + plot_w {
                                    let norm = ((px_x - pad_l) / plot_w).clamp(0.0, 1.0);
                                    let x_val = x_min + norm * (x_max - x_min);
                                    if !next_cursor_b.get_untracked() {
                                        cursor_a_sig.set(Some(x_val));
                                        next_cursor_b.set(true);
                                    } else {
                                        cursor_b_sig.set(Some(x_val));
                                        next_cursor_b.set(false);
                                    }
                                }
                            }
                        })
                        .on_wheel(move |e: &WheelEvent| {
                            let (_, dy) = e.delta.xy();
                            if dy.abs() < 0.15 {
                                return;
                            }
                            let now = Instant::now();
                            if now.duration_since(*lw_wheel.borrow()) < Duration::from_millis(12) {
                                return;
                            }
                            *lw_wheel.borrow_mut() = now;
                            // Windows `nsh-platform-windows` `WM_MOUSEWHEEL` maps wheel-up (+120) to `dy < 0.0` (zoom in)
                            // and wheel-down (-120) to `dy > 0.0` (zoom out)!
                            let zoom_in = dy < 0.0;
                            let factor = if zoom_in { 1.18 } else { 1.0 / 1.18 };
                            match view_mode_sig.get_untracked() {
                                ScopeViewMode::Manual { x_min, x_max } => {
                                    let (plot_doc, _) = time_plot_memo.get_untracked();
                                    let (w, _) = time_chart_size.get_untracked();
                                    let (pad_l, plot_w, _, _) = scope_plot_x_bounds(&plot_doc, w);
                                    let px_x = f64::from(e.position.x.0);
                                    let norm = if plot_w > 10.0 {
                                        ((px_x - pad_l) / plot_w).clamp(0.0, 1.0)
                                    } else {
                                        0.5
                                    };
                                    let center = x_min + norm * (x_max - x_min);
                                    let n_min = center + (x_min - center) / factor;
                                    let n_max = center + (x_max - center) / factor;
                                    if (n_max - n_min) >= 0.005 {
                                        view_mode_sig.set(ScopeViewMode::Manual {
                                            x_min: n_min,
                                            x_max: n_max,
                                        });
                                    }
                                }
                                ScopeViewMode::Follow | ScopeViewMode::All => {
                                    let cur_w = win_s_sig.get_untracked();
                                    win_s_sig.set((cur_w / factor).max(0.02));
                                    view_mode_sig.set(ScopeViewMode::Follow);
                                }
                            }
                        })
                        .child(
                            canvas(move || Painter::from(time_drawing.get()))
                                .w_full()
                                .h_full(),
                        ),
                )
                .child(dynamic(move || {
                    if !show_fft_sig.get() {
                        return view().into_element();
                    }
                    view()
                        .relative()
                        .flex_1()
                        .w_full()
                        .min_h(px(120.0))
                        .rounded_lg()
                        .overflow_hidden()
                        .cursor(Cursor::Crosshair)
                        .on_layout(
                            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                                let w = f64::from(b.size.width.0.round()).max(260.0);
                                let h = f64::from(b.size.height.0.round()).max(120.0);
                                let (ow, oh) = fft_chart_size.get_untracked();
                                if (w - ow).abs() >= 2.0 || (h - oh).abs() >= 2.0 {
                                    fft_chart_size.set((w, h));
                                }
                            },
                        )
                        .on_mouse_move(move |e: &MouseEvent| {
                            fft_hover_x.set(Some(f64::from(e.position.x.0)));
                        })
                        .on_mouse_leave(move |_: &MouseEvent| {
                            fft_hover_x.set(None);
                        })
                        .child(
                            canvas(move || Painter::from(fft_drawing.get()))
                                .w_full()
                                .h_full(),
                        )
                        .into_element()
                }))
        })
        .into_element()
}

fn make_synced_slider(
    init_v: f64,
    ext_memo: Memo<f64>,
    span_memo: Memo<f64>,
    min: Option<f64>,
    max: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
    unit_memo: Memo<String>,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> (Signal<f64>, AnyElement) {
    let val_sig = signal(init_v);
    let inter_sig = signal(false);
    let last_ts = Rc::new(RefCell::new(None::<Instant>));
    {
        let ts_sync = Rc::clone(&last_ts);
        effect(move || {
            let ext = ext_memo.get();
            if inter_sig.get_untracked() {
                return;
            }
            if ts_sync
                .borrow()
                .is_some_and(|t| t.elapsed() < Duration::from_millis(350))
            {
                return;
            }
            if (val_sig.get_untracked() - ext).abs() > 1e-6 {
                val_sig.set(ext);
            }
        });
    }
    let ts_chg = last_ts;
    let el = value_slider_box_opts(
        val_sig,
        inter_sig,
        span_memo,
        min,
        max,
        default_max,
        height_px,
        disabled,
        unit_memo,
        move |v| {
            *ts_chg.borrow_mut() = Some(Instant::now());
            on_commit(v);
        },
    );
    (val_sig, el)
}

fn render_motion_command_panel_block(ctx: &StudioCtx) -> AnyElement {
    let input_mode = signal("manual".to_owned());
    let wave_ch = signal("target".to_owned());
    let target_draft = signal(0.0_f64);
    let target_inter = signal(false);
    let vel_ff_draft = signal(0.0_f64);
    let vel_ff_inter = signal(false);
    let trq_ff_draft = signal(0.0_f64);
    let trq_ff_inter = signal(false);
    let preview_w = signal(240.0_f32);

    let c_conn = ctx.clone();
    let conn_memo = computed(move || {
        c_conn.link_fast.get()["connected"].as_bool() == Some(true)
    });

    let c_meta = ctx.clone();
    let meta_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let is_conn = conn_memo.get();
        let eff_mode = lf
            .get("effectiveMode")
            .cloned()
            .unwrap_or_else(|| json!(9));
        let mode_opts = lf["modeOptions"].as_array().cloned().unwrap_or_default();
        let target_unit = lf["targetUnit"].as_str().unwrap_or("").to_owned();
        let target_max = lf["targetMax"].as_f64().unwrap_or(10.0).max(0.1);
        let has_vel_ff = lf["modeHasVelFf"].as_bool().unwrap_or(false);
        let has_trq_ff = lf["modeHasTrqFf"].as_bool().unwrap_or(false);
        let effort_unit = lf["effortUnit"].as_str().unwrap_or("A").to_owned();
        let effort_ff_lbl = lf["effortFfLabel"]
            .as_str()
            .unwrap_or("电流前馈")
            .to_owned();
        let vel_span = lf["velSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let effort_span = lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let waveforms = lf
            .get("waveforms")
            .cloned()
            .unwrap_or_else(|| json!({"running": false}));
        (
            is_conn,
            eff_mode,
            mode_opts,
            target_unit,
            target_max,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            vel_span,
            effort_span,
            waveforms,
        )
    });

    let target_span_memo = computed(move || meta_memo.get().4);
    let target_unit_memo = computed(move || meta_memo.get().3);
    let vel_span_memo = computed(move || meta_memo.get().9);
    let vel_unit_memo = computed(|| "rad/s".to_owned());
    let trq_span_memo = computed(move || meta_memo.get().10);
    let trq_unit_memo = computed(move || meta_memo.get().7);

    let c = ctx.clone();
    dynamic(move || {
        let (
            is_conn,
            eff_mode,
            mode_opts,
            target_unit,
            _target_max,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            _vel_span,
            _effort_span,
            waveforms,
        ) = meta_memo.get();
        let cur_in_mode = input_mode.get();
        let wave_running = waveforms["running"].as_bool() == Some(true);

        let c_zero = c.clone();
        let hdr_right = Some(action_btn(
            "归零",
            None,
            BtnTone::Outline,
            !is_conn,
            move || {
                target_draft.set(0.0);
                vel_ff_draft.set(0.0);
                trq_ff_draft.set(0.0);
                if wave_running {
                    c_zero.call_rtlink("waveform.toggle", json!({"running": false}), None);
                }
                c_zero.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        },
                        "log": "目标与前馈给定已归零"
                    }),
                    None,
                );
            },
        ));

        // 1. Full-width Control Mode Dropdown (`max_width = 0.0` -> unconstrained `w_full()`)
        let mode_ctrl = if !is_conn {
            let cur_str = value_to_plain_str(&eff_mode);
            let disp = mode_opts
                .iter()
                .find(|o| value_to_plain_str(&o["value"]) == cur_str)
                .and_then(|o| o["label"].as_str())
                .unwrap_or("CSV")
                .to_owned();
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(30.0))
                .px_2p5()
                .rounded(px(7.5))
                .bg(pal::MUTED_BG)
                .border_1()
                .border_color(pal::BORDER)
                .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_FAINT))
                .into_element()
        } else {
            let c_mode = c.clone();
            dropdown_select(&eff_mode, &mode_opts, "选择控制模式", 0.0, move |v| {
                target_draft.set(0.0);
                vel_ff_draft.set(0.0);
                trq_ff_draft.set(0.0);
                c_mode.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.mode": v,
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        }
                    }),
                    None,
                );
            })
        };

        let mode_field = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text("控制模式")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(mode_ctrl);

        let mode_tabs = underline_tabs_bar_reactive(
            move || input_mode.get(),
            &[("manual", "手动"), ("waveform", "波形")],
            true,
            move |m| input_mode.set(m),
        );

        let sub_body = if cur_in_mode != "waveform" {
            let t_slider = value_slider_box_opts(
                target_draft,
                target_inter,
                target_span_memo,
                None,
                None,
                None,
                34.0,
                !is_conn,
                target_unit_memo,
                move |v| target_draft.set(v),
            );
            let mut manual_col = view()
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
                            text("目标给定")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(t_slider),
                );

            if has_vel_ff {
                let v_slider = value_slider_box_opts(
                    vel_ff_draft,
                    vel_ff_inter,
                    vel_span_memo,
                    None,
                    None,
                    None,
                    32.0,
                    !is_conn,
                    vel_unit_memo,
                    move |v| vel_ff_draft.set(v),
                );
                manual_col = manual_col.child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1()
                        .child(
                            text("速度前馈")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(v_slider),
                );
            }

            if has_trq_ff {
                let q_slider = value_slider_box_opts(
                    trq_ff_draft,
                    trq_ff_inter,
                    trq_span_memo,
                    None,
                    None,
                    None,
                    32.0,
                    !is_conn,
                    trq_unit_memo,
                    move |v| trq_ff_draft.set(v),
                );
                manual_col = manual_col.child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1()
                        .child(
                            text(effort_ff_lbl.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(q_slider),
                );
            }

            let c_send = c.clone();
            manual_col = manual_col.child(action_btn_flex(
                "下发",
                Some("check"),
                BtnTone::Primary,
                !is_conn,
                true,
                false,
                move || {
                    let t = target_draft.get_untracked();
                    let vf = if has_vel_ff {
                        vel_ff_draft.get_untracked()
                    } else {
                        0.0
                    };
                    let qf = if has_trq_ff {
                        trq_ff_draft.get_untracked()
                    } else {
                        0.0
                    };
                    c_send.call_rtlink(
                        "control.write",
                        json!({
                            "writes": {
                                "rxpdo.target": t,
                                "rxpdo.velocity_ff": vf,
                                "rxpdo.torque_ff": qf
                            },
                            "log": "下发目标与前馈给定"
                        }),
                        None,
                    );
                },
            ));
            manual_col.into_element()
        } else {
            let mut sel_ch = wave_ch.get();
            if (sel_ch == "velocityFf" && !has_vel_ff) || (sel_ch == "torqueFf" && !has_trq_ff) {
                sel_ch = "target".to_owned();
            }

            let mk_curve = |key: &str, lbl: &str, idx: usize| -> WavePreviewCurve {
                let wj = &waveforms[key];
                WavePreviewCurve {
                    label: lbl.to_owned(),
                    shape: wj["shape"].as_str().unwrap_or("none").to_owned(),
                    amplitude: wj["amplitude"].as_f64().unwrap_or(1.0),
                    offset: wj["offset"].as_f64().unwrap_or(0.0),
                    freq_hz: wj["frequencyHz"].as_f64().unwrap_or(1.0),
                    end_freq_hz: wj["endFrequencyHz"].as_f64().unwrap_or(5.0),
                    sweep_s: wj["sweepSeconds"].as_f64().unwrap_or(0.0),
                    duty_pct: wj["dutyPct"].as_f64().unwrap_or(50.0),
                    phase_deg: wj["phaseDeg"].as_f64().unwrap_or(0.0),
                    rgb: pal::scope_rgb(dark(), idx),
                }
            };
            let mut curves = vec![mk_curve("target", "目标", 0)];
            if has_vel_ff {
                curves.push(mk_curve("velocityFf", "速度前馈", 1));
            }
            if has_trq_ff {
                curves.push(mk_curve("torqueFf", &effort_ff_lbl, 3));
            }
            let any_wave_on = curves.iter().any(|cv| cv.shape != "none");

            let preview_el = view()
                .w_full()
                .h(px(110.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(pal::BORDER)
                .overflow_hidden()
                .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    let w = b.size.width.0.max(160.0);
                    if (w - preview_w.get_untracked()).abs() >= 2.0 {
                        preview_w.set(w);
                    }
                })
                .child(
                    canvas(move || {
                        paint_multi_waveform_preview_canvas(
                            preview_w.get(),
                            110.0,
                            &curves,
                            dark(),
                        )
                    })
                    .size_full(),
                );

            let mut wave_col = view().flex().flex_col().w_full().gap_2p5().child(preview_el);

            if has_vel_ff || has_trq_ff {
                let t_lbl = if waveforms["target"]["shape"].as_str().unwrap_or("none") != "none" {
                    "目标 ●"
                } else {
                    "目标"
                };
                let v_lbl =
                    if waveforms["velocityFf"]["shape"].as_str().unwrap_or("none") != "none" {
                        "速度前馈 ●"
                    } else {
                        "速度前馈"
                    };
                let q_lbl_owned =
                    if waveforms["torqueFf"]["shape"].as_str().unwrap_or("none") != "none" {
                        format!("{effort_ff_lbl} ●")
                    } else {
                        effort_ff_lbl.clone()
                    };
                let mut ch_opts: Vec<(&str, &str)> = vec![("target", t_lbl)];
                if has_vel_ff {
                    ch_opts.push(("velocityFf", v_lbl));
                }
                if has_trq_ff {
                    ch_opts.push(("torqueFf", q_lbl_owned.as_str()));
                }
                let sel_ch_cur = sel_ch.clone();
                wave_col = wave_col.child(tabs_bar_reactive(
                    move || {
                        let cur = wave_ch.get();
                        if (cur == "velocityFf" && !has_vel_ff)
                            || (cur == "torqueFf" && !has_trq_ff)
                        {
                            "target".into()
                        } else {
                            cur
                        }
                    },
                    &ch_opts,
                    true,
                    true,
                    move |next| {
                        let _ = &sel_ch_cur;
                        wave_ch.set(next);
                    },
                ));
            }

            let w_cfg = &waveforms[&sel_ch];
            let cur_shape = w_cfg["shape"].as_str().unwrap_or("none").to_owned();
            let ch_unit = match sel_ch.as_str() {
                "velocityFf" => "rad/s".to_owned(),
                "torqueFf" => effort_unit.clone(),
                _ => target_unit.clone(),
            };
            let shape_opts = vec![
                json!({"value": "none", "label": "关闭"}),
                json!({"value": "sine", "label": "正弦波", "note": "定频 / 动态扫频"}),
                json!({"value": "square", "label": "方波", "note": "可调占空比"}),
                json!({"value": "triangle", "label": "三角波", "note": "对称 / 锯齿波"}),
            ];
            let c_sh = c.clone();
            let ch_sh = sel_ch.clone();
            let shape_dd = dropdown_select(&json!(cur_shape), &shape_opts, "选择波形", 0.0, move |v| {
                c_sh.call_rtlink(
                    "waveform.set",
                    json!({"channel": ch_sh, "patch": {"shape": v}}),
                    None,
                );
            });
            wave_col = wave_col.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("波形类型")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(shape_dd),
            );

            if cur_shape != "none" {
                let mk_wave_num = |lbl: &str,
                                   field_key: &'static str,
                                   val: f64,
                                   u: &str,
                                   lo: Option<f64>,
                                   hi: Option<f64>|
                 -> AnyElement {
                    let c_w = c.clone();
                    let ch_w = sel_ch.clone();
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(104.0))
                        .gap_1()
                        .child(
                            text(lbl.to_owned())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(num_input_box(Some(val), u, lo, false, hi, false, move |n| {
                            let mut patch = serde_json::Map::new();
                            patch.insert(field_key.into(), json!(n));
                            c_w.call_rtlink(
                                "waveform.set",
                                json!({"channel": ch_w, "patch": patch}),
                                None,
                            );
                        }))
                        .into_element()
                };

                let amp_v = w_cfg["amplitude"].as_f64().unwrap_or(1.0);
                let off_v = w_cfg["offset"].as_f64().unwrap_or(0.0);
                let freq_v = w_cfg["frequencyHz"].as_f64().unwrap_or(1.0);
                let end_f_v = w_cfg["endFrequencyHz"].as_f64().unwrap_or(5.0);
                let sweep_v = w_cfg["sweepSeconds"].as_f64().unwrap_or(0.0);
                let duty_v = w_cfg["dutyPct"].as_f64().unwrap_or(50.0);
                let phase_v = w_cfg["phaseDeg"].as_f64().unwrap_or(0.0);

                wave_col = wave_col.child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(mk_wave_num("幅值", "amplitude", amp_v, &ch_unit, Some(0.0), None))
                        .child(mk_wave_num("偏置", "offset", off_v, &ch_unit, None, None)),
                );

                match cur_shape.as_str() {
                    "sine" => {
                        let f_lbl = if sweep_v > 0.05 { "起始频率" } else { "频率" };
                        wave_col = wave_col
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .w_full()
                                    .gap_2()
                                    .child(mk_wave_num(
                                        f_lbl,
                                        "frequencyHz",
                                        freq_v,
                                        "Hz",
                                        Some(0.01),
                                        Some(500.0),
                                    ))
                                    .child(mk_wave_num(
                                        "初相",
                                        "phaseDeg",
                                        phase_v,
                                        "°",
                                        Some(-360.0),
                                        Some(360.0),
                                    )),
                            )
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .w_full()
                                    .gap_2()
                                    .child(mk_wave_num(
                                        "终止频率",
                                        "endFrequencyHz",
                                        end_f_v,
                                        "Hz",
                                        Some(0.01),
                                        Some(500.0),
                                    ))
                                    .child(mk_wave_num(
                                        "扫频周期 (0=定频)",
                                        "sweepSeconds",
                                        sweep_v,
                                        "s",
                                        Some(0.0),
                                        Some(600.0),
                                    )),
                            );
                    }
                    "square" => {
                        wave_col = wave_col
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .w_full()
                                    .gap_2()
                                    .child(mk_wave_num(
                                        "频率",
                                        "frequencyHz",
                                        freq_v,
                                        "Hz",
                                        Some(0.01),
                                        Some(500.0),
                                    ))
                                    .child(mk_wave_num(
                                        "占空比",
                                        "dutyPct",
                                        duty_v,
                                        "%",
                                        Some(1.0),
                                        Some(99.0),
                                    )),
                            )
                            .child(mk_wave_num(
                                "初相",
                                "phaseDeg",
                                phase_v,
                                "°",
                                Some(-360.0),
                                Some(360.0),
                            ));
                    }
                    "triangle" => {
                        wave_col = wave_col
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .w_full()
                                    .gap_2()
                                    .child(mk_wave_num(
                                        "频率",
                                        "frequencyHz",
                                        freq_v,
                                        "Hz",
                                        Some(0.01),
                                        Some(500.0),
                                    ))
                                    .child(mk_wave_num(
                                        "上升占比 (100%=锯齿)",
                                        "dutyPct",
                                        duty_v,
                                        "%",
                                        Some(0.0),
                                        Some(100.0),
                                    )),
                            )
                            .child(mk_wave_num(
                                "初相",
                                "phaseDeg",
                                phase_v,
                                "°",
                                Some(-360.0),
                                Some(360.0),
                            ));
                    }
                    _ => {}
                }
            }

            let c_run = c.clone();
            let run_disabled = !is_conn || (!wave_running && !any_wave_on);
            wave_col = wave_col.child(action_btn_flex(
                if wave_running { "停止波形" } else { "启动波形" },
                Some(if wave_running { "stop" } else { "play" }),
                if wave_running {
                    BtnTone::Danger
                } else {
                    BtnTone::Primary
                },
                run_disabled,
                true,
                false,
                move || {
                    c_run.call_rtlink(
                        "waveform.toggle",
                        json!({"running": !wave_running}),
                        None,
                    );
                },
            ));
            wave_col.into_element()
        };

        let body = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(mode_field)
            .child(mode_tabs)
            .child(sub_body)
            .into_element();

        section_card("指令", "", hdr_right, body)
    })
    .into_element()
}

#[derive(Clone, PartialEq)]
struct GravityViewMeta {
    is_conn: bool,
    phase: String,
    ref_txt: String,
    swing_deg: f64,
    has_model: bool,
    sin_c: f64,
    cos_c: f64,
    damping: f64,
    damping_u: String,
    max_eff: f64,
    eff_u: String,
    summary_txt: String,
    eff_span: f64,
}

fn render_gravity_panel_block(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let c_meta = ctx.clone();
    let grav_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let fast = c_meta.link_fast.get();
        let is_conn = fast["connected"].as_bool() == Some(true);
        let g = if fast.get("gravity").is_some_and(Value::is_object) {
            fast["gravity"].clone()
        } else {
            lf["gravity"].clone()
        };
        GravityViewMeta {
            is_conn,
            phase: g["phase"].as_str().unwrap_or("idle").to_owned(),
            ref_txt: g["referenceText"].as_str().unwrap_or("未采集").to_owned(),
            swing_deg: g["swingDeg"].as_f64().unwrap_or(45.0),
            has_model: g["hasModel"].as_bool().unwrap_or(false),
            sin_c: g["sinCoeff"].as_f64().unwrap_or(0.0),
            cos_c: g["cosCoeff"].as_f64().unwrap_or(0.0),
            damping: g["damping"].as_f64().unwrap_or(0.15),
            damping_u: g["dampingUnit"].as_str().unwrap_or("A·s/rad").to_owned(),
            max_eff: g["maxEffort"].as_f64().unwrap_or(10.0),
            eff_u: g["effortUnit"].as_str().unwrap_or("A").to_owned(),
            summary_txt: g["summaryText"].as_str().unwrap_or("").to_owned(),
            eff_span: lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.5),
        }
    });

    let swing_ext = computed(move || grav_memo.get().swing_deg);
    let swing_span = computed(|| 150.0_f64);
    let deg_unit = computed(|| "°".to_owned());
    let damp_ext = computed(move || grav_memo.get().damping);
    let damp_span = computed(|| 2.0_f64);
    let damp_unit = computed(move || grav_memo.get().damping_u);
    let max_eff_ext = computed(move || grav_memo.get().max_eff);
    let max_eff_span = computed(move || grav_memo.get().eff_span);
    let eff_unit_memo = computed(move || grav_memo.get().eff_u);

    let c = ctx.clone();
    dynamic(move || {
        let GravityViewMeta {
            is_conn,
            phase,
            ref_txt,
            swing_deg,
            has_model,
            sin_c,
            cos_c,
            damping,
            damping_u: _,
            max_eff,
            eff_u,
            summary_txt,
            eff_span,
        } = grav_memo.get();
        let is_idle = phase == "idle";
        let is_comp = phase == "compensating";

        // Card 1: 基准位置
        let c_cap = c.clone();
        let fast_pos = fast_sig;
        let step1_hdr = Some(action_btn(
            "采集位置",
            Some("target"),
            BtnTone::Outline,
            !is_conn || !is_idle,
            move || {
                c_cap.call_rtlink("gravity.capture_ref", json!({}), Some("已采集基准位置"));
            },
        ));
        let step1_body = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text("当前出轴位置").text_xs().text_color(pal::TEXT_MUTED))
                    .child(dynamic(move || {
                        let st = fast_pos.get();
                        let pos_txt = if st["connected"].as_bool() == Some(true) {
                            st["txpdoValues"]["output_position_rad"]
                                .as_f64()
                                .or_else(|| st["txpdoValues"]["motor_position_rad"].as_f64())
                                .map(|r| format!("{:.1}° ({r:.3} rad)", r.to_degrees()))
                                .unwrap_or_else(|| "-".into())
                        } else {
                            "-".into()
                        };
                        text(pos_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_PRIMARY)
                            .into_element()
                    })),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text("已存基准位置").text_xs().text_color(pal::TEXT_MUTED))
                    .child(
                        text(ref_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .into_element();

        // Card 2: 重力辨识
        let c_sw = c.clone();
        let (_, swing_slider) = make_synced_slider(
            swing_deg,
            swing_ext,
            swing_span,
            Some(10.0),
            Some(150.0),
            None,
            30.0,
            !is_conn || !is_idle,
            deg_unit,
            move |v| {
                c_sw.call_rtlink("gravity.set_params", json!({"swingDeg": v}), None);
            },
        );
        let c_id1 = c.clone();
        let c_id2 = c.clone();
        let fast_prog = fast_sig;
        let id_action_el = match phase.as_str() {
            "identifying" => view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2()
                .child(dynamic(move || {
                    let g = &fast_prog.get()["gravity"];
                    let pct = g["progressPct"].as_u64().unwrap_or(0).min(100) as f32;
                    let wp = g["waypoint"].as_u64().unwrap_or(0);
                    let tot = g["totalWaypoints"].as_u64().unwrap_or(13);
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
                            text(format!("{pct:.0}% · 驻留点 {wp}/{tot}"))
                                .text_xs()
                                .text_color(pal::TEXT_FAINT),
                        )
                        .into_element()
                }))
                .child(action_btn_flex(
                    "中止辨识",
                    None,
                    BtnTone::Danger,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id1.call_rtlink("gravity.stop", json!({}), None);
                    },
                ))
                .into_element(),
            "pending_confirm" => view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(action_btn_flex(
                    "写入",
                    Some("check"),
                    BtnTone::Primary,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id1.call_rtlink(
                            "gravity.confirm",
                            json!({}),
                            Some("已应用重力辨识模型"),
                        );
                    },
                ))
                .child(action_btn_flex(
                    "放弃",
                    None,
                    BtnTone::Danger,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id2.call_rtlink("gravity.discard", json!({}), None);
                    },
                ))
                .into_element(),
            _ => action_btn_flex(
                if has_model { "重新辨识" } else { "辨识" },
                None,
                BtnTone::Outline,
                !is_conn || is_comp,
                true,
                false,
                move || {
                    c_id1.call_rtlink("gravity.start_id", json!({}), None);
                },
            ),
        };

        let mut step2_col = view()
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
                        text("辨识摆角 (±)")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(swing_slider),
            );
        if !summary_txt.is_empty() {
            step2_col = step2_col.child(
                view()
                    .p_2()
                    .rounded(px(6.5))
                    .bg(pal::CARD_SUBTLE)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(text(summary_txt).text_xs().text_color(pal::TEXT_SECONDARY)),
            );
        }
        step2_col = step2_col.child(id_action_el);
        let step2_hdr = has_model.then(|| status_badge("已辨识", "success"));

        // Card 3: 重力补偿
        let c_dp = c.clone();
        let (_, damp_slider) = make_synced_slider(
            damping,
            damp_ext,
            damp_span,
            Some(0.0),
            Some(10.0),
            Some(1.0),
            30.0,
            !is_conn,
            damp_unit,
            move |v| {
                c_dp.call_rtlink("gravity.set_params", json!({"damping": v}), None);
            },
        );
        let c_lim = c.clone();
        let (_, lim_slider) = make_synced_slider(
            max_eff,
            max_eff_ext,
            max_eff_span,
            Some(0.1),
            Some(300.0),
            Some(eff_span),
            30.0,
            !is_conn,
            eff_unit_memo,
            move |v| {
                c_lim.call_rtlink("gravity.set_params", json!({"maxEffort": v}), None);
            },
        );
        let c_sin = c.clone();
        let c_cos = c.clone();
        let coeff_row = view()
            .flex()
            .flex_row()
            .w_full()
            .gap_2()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(96.0))
                    .gap_1()
                    .child(
                        text("sin 系数")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(num_input_box(
                        Some(sin_c),
                        &eff_u,
                        None,
                        false,
                        None,
                        !is_conn,
                        move |v| {
                            c_sin.call_rtlink("gravity.set_params", json!({"sinCoeff": v}), None);
                        },
                    )),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(96.0))
                    .gap_1()
                    .child(
                        text("cos 系数")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(num_input_box(
                        Some(cos_c),
                        &eff_u,
                        None,
                        false,
                        None,
                        !is_conn,
                        move |v| {
                            c_cos.call_rtlink("gravity.set_params", json!({"cosCoeff": v}), None);
                        },
                    )),
            );

        let c_comp = c.clone();
        let fast_eff = fast_sig;
        let eff_u_live = eff_u.clone();
        let mut step3_col = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(coeff_row)
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("速度阻尼")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(damp_slider),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("输出限幅")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(lim_slider),
            );
        if is_comp {
            step3_col = step3_col.child(dynamic(move || {
                let cur_e = fast_eff.get()["gravity"]["currentEffort"]
                    .as_f64()
                    .unwrap_or(0.0);
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.5))
                    .bg(pal::SUCCESS_SOFT)
                    .border_1()
                    .border_color(pal::SUCCESS_BORDER)
                    .child(
                        text("实时补偿输出")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::SUCCESS),
                    )
                    .child(
                        text(format!("{cur_e:+.3} {eff_u_live}"))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::SUCCESS),
                    )
                    .into_element()
            }));
        }
        step3_col = step3_col.child(action_btn_flex(
            if is_comp {
                "停止重力补偿"
            } else {
                "开启重力补偿"
            },
            Some(if is_comp { "stop" } else { "play" }),
            if is_comp {
                BtnTone::Danger
            } else {
                BtnTone::Primary
            },
            !is_conn || (!is_comp && (!has_model || phase == "identifying")),
            true,
            false,
            move || {
                c_comp.call_rtlink("gravity.toggle_comp", json!({}), None);
            },
        ));

        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(section_card("基准位置", "", step1_hdr, step1_body))
            .child(section_card("重力辨识", "", step2_hdr, step2_col.into_element()))
            .child(section_card(
                "重力补偿",
                "",
                is_comp.then(|| status_badge("补偿中", "success")),
                step3_col.into_element(),
            ))
            .into_element()
    })
    .into_element()
}

#[derive(Clone, PartialEq)]
struct MidiViewMeta {
    is_conn: bool,
    song_name: String,
    track_idx: u64,
    track_opts: Vec<Value>,
    dur_s: f64,
    min_p: u8,
    max_p: u8,
    notes_rc: Rc<Vec<(u8, f64, f64, u8)>>,
    torque_axis: String,
    harmonics: String,
    polyphony: u64,
    attack_ms: f64,
    decay_ms: f64,
    sustain: f64,
    release_ms: f64,
    amp_a: f64,
    rate: f64,
    vol_pct: f64,
    transpose: f64,
}

fn render_midi_panel_block(ctx: &StudioCtx) -> AnyElement {
    let roll_size = signal((640.0_f32, 260.0_f32));
    let view_window = signal((0.0_f64, 12.0_f64));
    let scrubbing = Rc::new(std::cell::Cell::new(false));
    let fast_sig = ctx.link_fast;

    let c_meta = ctx.clone();
    let midi_full_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let is_conn = c_meta.link_fast.get()["connected"].as_bool() == Some(true);
        let m = &lf["midi"];
        let notes_rc: Rc<Vec<(u8, f64, f64, u8)>> = Rc::new(
            m["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|arr| {
                    let a = arr.as_array()?;
                    Some((
                        a.first()?.as_u64()? as u8,
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                        a.get(3)?.as_u64().unwrap_or(100) as u8,
                    ))
                })
                .collect(),
        );
        MidiViewMeta {
            is_conn,
            song_name: m["songName"].as_str().unwrap_or("Nokia Tune").to_owned(),
            track_idx: m["trackIndex"].as_u64().unwrap_or(0),
            track_opts: m["trackOptions"].as_array().cloned().unwrap_or_default(),
            dur_s: m["durationS"].as_f64().unwrap_or(10.0).max(0.1),
            min_p: m["minPitch"].as_u64().unwrap_or(48) as u8,
            max_p: m["maxPitch"].as_u64().unwrap_or(76) as u8,
            notes_rc,
            torque_axis: m["torqueAxis"].as_str().unwrap_or("d").to_owned(),
            harmonics: m["harmonics"].as_str().unwrap_or("sine").to_owned(),
            polyphony: m["polyphony"].as_u64().unwrap_or(4),
            attack_ms: m["attackMs"].as_f64().unwrap_or(8.0),
            decay_ms: m["decayMs"].as_f64().unwrap_or(50.0),
            sustain: m["sustain"].as_f64().unwrap_or(0.8),
            release_ms: m["releaseMs"].as_f64().unwrap_or(60.0),
            amp_a: m["amplitudeA"].as_f64().unwrap_or(0.8),
            rate: m["rate"].as_f64().unwrap_or(1.0),
            vol_pct: m["volumePct"].as_f64().unwrap_or(100.0),
            transpose: m["transpose"].as_f64().unwrap_or(0.0),
        }
    });

    let amp_ext = computed(move || midi_full_memo.get().amp_a);
    let vol_ext = computed(move || midi_full_memo.get().vol_pct);
    let rate_ext = computed(move || midi_full_memo.get().rate);
    let tr_ext = computed(move || midi_full_memo.get().transpose);
    let atk_ext = computed(move || midi_full_memo.get().attack_ms);
    let dec_ext = computed(move || midi_full_memo.get().decay_ms);
    let sus_ext = computed(move || midi_full_memo.get().sustain);
    let rel_ext = computed(move || midi_full_memo.get().release_ms);

    let c = ctx.clone();
    dynamic(move || {
        let MidiViewMeta {
            is_conn,
            song_name,
            track_idx,
            track_opts,
            dur_s,
            min_p,
            max_p,
            notes_rc,
            torque_axis,
            harmonics,
            polyphony,
            attack_ms,
            decay_ms,
            sustain,
            release_ms,
            amp_a,
            rate,
            vol_pct,
            transpose,
        } = midi_full_memo.get();

        let c_demo = c.clone();
        let c_pick = c.clone();
        let c_trk = c.clone();
        let c_play = c.clone();
        let c_stop = c.clone();
        let fast_tbar = fast_sig;

        // 1. Top Transport & File Bar
        let top_bar = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .w_full()
            .px_3()
            .py_2()
            .gap_2()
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
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .px_2p5()
                            .h(px(28.0))
                            .rounded(px(7.0))
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(icon_svg("music", 13.0).text_color(pal::BRAND_INK))
                            .child(
                                text(song_name)
                                    .max_w(px(180.0))
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    )
                    .child(action_btn(
                        "示例",
                        None,
                        BtnTone::Outline,
                        false,
                        move || {
                            view_window.set((0.0, 12.0));
                            c_demo.call_rtlink("midi.demo", json!({}), None);
                        },
                    ))
                    .child(action_btn(
                        "打开 MIDI…",
                        Some("folder"),
                        BtnTone::Outline,
                        false,
                        move || {
                            view_window.set((0.0, 12.0));
                            c_pick.execute_action(
                                &json!({
                                    "action": "pick_path",
                                    "kind": "file",
                                    "title": "选择 MIDI 音乐文件",
                                    "extensions": ["mid", "midi"],
                                    "then": {
                                        "action": "rpc",
                                        "service": "rtlink",
                                        "method": "midi.load",
                                        "params": { "path": "$picked" }
                                    }
                                }),
                                Value::Null,
                                None,
                            );
                        },
                    ))
                    .when(track_opts.len() > 1, |r| {
                        r.child(dropdown_select(
                            &json!(track_idx),
                            &track_opts,
                            "选择轨道",
                            210.0,
                            move |v| {
                                c_trk.call_rtlink("midi.set", json!({"trackIndex": v}), None);
                            },
                        ))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(dynamic(move || {
                        let mf = &fast_tbar.get()["midi"];
                        let pos = mf["positionS"].as_f64().unwrap_or(0.0);
                        let dur = mf["durationS"].as_f64().unwrap_or(dur_s);
                        let hz = mf["activeHz"].as_f64().unwrap_or(0.0);
                        let txt = if hz >= 20.0 {
                            format!("{pos:05.2}s / {dur:05.2}s · {hz:.0} Hz")
                        } else {
                            format!("{pos:05.2}s / {dur:05.2}s")
                        };
                        text(txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                    }))
                    .child({
                        let fast_btn = fast_sig;
                        let play_state_memo = computed(move || {
                            let mf = &fast_btn.get()["midi"];
                            let pl = mf["playing"].as_bool() == Some(true);
                            let pa = mf["paused"].as_bool() == Some(true);
                            (pl, pa)
                        });
                        dynamic(move || {
                            let (playing, paused) = play_state_memo.get();
                            let active_play = playing && !paused;
                            let cp = c_play.clone();
                            let cs = c_stop.clone();
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(action_btn(
                                    if active_play { "暂停" } else { "播放" },
                                    Some(if active_play { "pause" } else { "play" }),
                                    BtnTone::Primary,
                                    !is_conn,
                                    move || {
                                        cp.call_rtlink("midi.toggle_play", json!({}), None);
                                    },
                                ))
                                .child(action_btn(
                                    "停止",
                                    Some("stop"),
                                    BtnTone::Outline,
                                    !is_conn && !playing,
                                    move || {
                                        cs.call_rtlink("midi.stop", json!({}), None);
                                    },
                                ))
                                .into_element()
                        })
                    }),
            );

        // 2. Center Interactive GPU Piano Roll Canvas
        let notes_paint = Rc::clone(&notes_rc);
        let fast_roll = fast_sig;
        let scrub_grant = Rc::clone(&scrubbing);
        let scrub_move = Rc::clone(&scrubbing);
        let scrub_rel = Rc::clone(&scrubbing);
        let c_seek1 = c.clone();
        let c_seek2 = c.clone();
        let seek_at_x = move |x_px: f32, ctx_s: &StudioCtx| {
            let (w, _) = roll_size.get_untracked();
            let grid_w = (w - MIDI_PIANO_KEY_W).max(40.0);
            let frac = ((x_px - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0);
            let (vs, vsp) = view_window.get_untracked();
            let eff_span = vsp.min(dur_s.max(2.0));
            let target_s = (vs + f64::from(frac) * eff_span).clamp(0.0, dur_s);
            ctx_s.call_rtlink("midi.seek", json!({"positionS": target_s}), None);
        };
        let seek_g = seek_at_x;
        let seek_m = seek_at_x;

        let roll_canvas = view()
            .flex_1()
            .w_full()
            .min_h(px(160.0))
            .cursor(Cursor::Pointer)
            .on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let nw = b.size.width.0.max(200.0);
                let nh = b.size.height.0.max(120.0);
                let (ow, oh) = roll_size.get_untracked();
                if (nw - ow).abs() >= 2.0 || (nh - oh).abs() >= 2.0 {
                    roll_size.set((nw, nh));
                }
            })
            .on_wheel(move |e: &WheelEvent| {
                let (_, dy) = e.delta.xy();
                if dy.abs() < 0.05 {
                    return;
                }
                let (vs, vsp) = view_window.get_untracked();
                let max_sp = dur_s.max(4.0).min(120.0);
                let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                let next_sp = (vsp * factor).clamp(2.0, max_sp);
                let next_st = vs.clamp(0.0, (dur_s - next_sp).max(0.0));
                view_window.set((next_st, next_sp));
            })
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                req.claim();
            }))
            .on_responder_grant(move |e: &ResponderEvent| {
                if e.gesture.position.x.0 >= MIDI_PIANO_KEY_W {
                    scrub_grant.set(true);
                    seek_g(e.gesture.position.x.0, &c_seek1);
                }
            })
            .on_responder_move(move |e: &ResponderEvent| {
                if scrub_move.get() {
                    seek_m(e.gesture.position.x.0, &c_seek2);
                }
            })
            .on_responder_release(move |_: &ResponderEvent| {
                scrub_rel.set(false);
            })
            .child(
                canvas(move || {
                    let (w, h) = roll_size.get();
                    let mf = &fast_roll.get()["midi"];
                    let cur_s = mf["positionS"].as_f64().unwrap_or(0.0);
                    let playing =
                        mf["playing"].as_bool() == Some(true) && mf["paused"].as_bool() != Some(true);
                    let (mut vs, vsp) = view_window.get();
                    let eff_sp = vsp.min(dur_s.max(2.5));
                    if playing && (cur_s < vs || cur_s > vs + eff_sp * 0.88) {
                        vs = (cur_s - eff_sp * 0.12).clamp(0.0, (dur_s - eff_sp).max(0.0));
                    }
                    paint_midi_piano_roll_canvas(
                        w,
                        h,
                        &notes_paint,
                        min_p,
                        max_p,
                        dur_s,
                        cur_s,
                        vs,
                        eff_sp,
                        playing,
                        dark(),
                    )
                })
                .size_full(),
            );

        // 3. Bottom Synth & ADSR Controls
        let c_ax = c.clone();
        let c_hm = c.clone();
        let c_po = c.clone();
        let ax_cur = torque_axis.clone();
        let hm_cur = harmonics.clone();
        let po_cur = polyphony.to_string();

        let mk_mini_slider = |lbl: &str,
                              init: f64,
                              ext: Memo<f64>,
                              span: f64,
                              lo: f64,
                              hi: f64,
                              def_hi: Option<f64>,
                              u: &'static str,
                              key: &'static str|
         -> AnyElement {
            let c_s = c.clone();
            let sp_m = computed(move || span);
            let u_m = computed(move || u.to_owned());
            let (_, sl) = make_synced_slider(
                init,
                ext,
                sp_m,
                Some(lo),
                Some(hi),
                def_hi,
                28.0,
                false,
                u_m,
                move |v| {
                    let mut m = serde_json::Map::new();
                    m.insert(key.into(), json!(v));
                    c_s.call_rtlink("midi.set", Value::Object(m), None);
                },
            );
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(116.0))
                .gap_0p5()
                .child(
                    text(lbl.to_owned())
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(sl)
                .into_element()
        };

        let bottom_panel = view()
            .flex()
            .flex_col()
            .w_full()
            .px_3()
            .py_2p5()
            .gap_2()
            .bg(pal::CARD_BG)
            .border_t_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("注入").text_xs().text_color(pal::TEXT_MUTED))
                            .child(tabs_bar_reactive(
                                move || ax_cur.clone(),
                                &[("d", "d 轴 (不转)"), ("q", "q 轴")],
                                true,
                                false,
                                move |v| c_ax.call_rtlink("midi.set", json!({"torqueAxis": v}), None),
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("音色").text_xs().text_color(pal::TEXT_MUTED))
                            .child(tabs_bar_reactive(
                                move || hm_cur.clone(),
                                &[("sine", "正弦"), ("harmonic", "谐波")],
                                true,
                                false,
                                move |v| c_hm.call_rtlink("midi.set", json!({"harmonics": v}), None),
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("声部").text_xs().text_color(pal::TEXT_MUTED))
                            .child(tabs_bar_reactive(
                                move || po_cur.clone(),
                                &[("1", "单音"), ("2", "双音"), ("4", "四音")],
                                true,
                                false,
                                move |v| {
                                    let n = v.parse::<u8>().unwrap_or(4);
                                    c_po.call_rtlink("midi.set", json!({"polyphony": n}), None);
                                },
                            )),
                    ),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap_2p5()
                    .child(mk_mini_slider(
                        "电流幅值",
                        amp_a,
                        amp_ext,
                        3.0,
                        0.05,
                        15.0,
                        Some(3.0),
                        "A",
                        "amplitudeA",
                    ))
                    .child(mk_mini_slider(
                        "音量",
                        vol_pct,
                        vol_ext,
                        100.0,
                        0.0,
                        100.0,
                        None,
                        "%",
                        "volumePct",
                    ))
                    .child(mk_mini_slider(
                        "倍速",
                        rate,
                        rate_ext,
                        2.0,
                        0.25,
                        4.0,
                        None,
                        "x",
                        "rate",
                    ))
                    .child(mk_mini_slider(
                        "移调",
                        transpose,
                        tr_ext,
                        24.0,
                        -24.0,
                        24.0,
                        None,
                        "st",
                        "transpose",
                    )),
            )
            .when(polyphony > 1, |col| {
                col.child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .w_full()
                        .gap_2p5()
                        .child(mk_mini_slider(
                            "起音 (Attack)",
                            attack_ms,
                            atk_ext,
                            100.0,
                            2.0,
                            250.0,
                            None,
                            "ms",
                            "attackMs",
                        ))
                        .child(mk_mini_slider(
                            "衰减 (Decay)",
                            decay_ms,
                            dec_ext,
                            100.0,
                            2.0,
                            250.0,
                            None,
                            "ms",
                            "decayMs",
                        ))
                        .child(mk_mini_slider(
                            "保持 (Sustain)",
                            sustain,
                            sus_ext,
                            1.0,
                            0.0,
                            1.0,
                            None,
                            "",
                            "sustain",
                        ))
                        .child(mk_mini_slider(
                            "释音 (Release)",
                            release_ms,
                            rel_ext,
                            120.0,
                            4.0,
                            250.0,
                            None,
                            "ms",
                            "releaseMs",
                        )),
                )
            });

        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::APP_BG)
            .overflow_hidden()
            .child(top_bar)
            .child(roll_canvas)
            .child(bottom_panel)
            .into_element()
    })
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
