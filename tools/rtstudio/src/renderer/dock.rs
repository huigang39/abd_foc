use super::*;
use crate::state::{CALIBRATION_SCOPES, FRICTION_RESULT, scope_title};

fn resolve_dock_panel_spec(panels: &[Value], pid: &str) -> Option<Value> {
    if let Some(found) = panels.iter().find(|p| p["id"].as_str() == Some(pid)) {
        return Some(found.clone());
    }
    if pid == FRICTION_RESULT {
        return Some(json!({"id":pid,"title":"摩擦特性","icon":"scope","closable":true}));
    }
    if let Some(num_str) = pid.strip_prefix("op::scope:")
        && let Some(base) = panels
            .iter()
            .find(|p| p["id"].as_str() == Some("op::scope"))
    {
        let mut cloned = base.clone();
        if let Some(obj) = cloned.as_object_mut() {
            obj.insert("id".into(), json!(pid));
            obj.insert("title".into(), json!(scope_title(num_str)));
            obj.insert("closable".into(), json!(true));
        }
        return Some(cloned);
    }
    None
}

pub(super) fn render_dock_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("operate").to_owned();
    let panels = Rc::new(ws_spec["panels"].as_array().cloned().unwrap_or_default());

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
        let extra = (2..=32)
            .map(|n| format!("op::scope:{n}"))
            .chain(
                CALIBRATION_SCOPES
                    .iter()
                    .map(|item| format!("op::scope:{}", item.0)),
            )
            .chain(std::iter::once(FRICTION_RESULT.to_owned()));
        for id in extra {
            let mut opt = DockPanelOptions::new(id);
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
    let link = ctx.link_fast;
    let activity = computed(move || panel_activity(&link.get()));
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

            let is_live = match pid_str {
                "op::midi" => activity.get().1,
                "op::gravity" => activity.get().2,
                "op::control" => activity.get().3,
                _ => has_osc && activity.get().0,
            };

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
            let body = render_dock_panel_body(&c_panel, &p_spec);
            if pid == "op::midi" || pid.starts_with("op::scope") {
                let media = c_panel.media_panel;
                let name = pid.to_owned();
                view().size_full().min_h(px(0.)).min_w(px(0.))
                    .on_mouse_enter(move |_: &MouseEvent| {
                        if media.get_untracked() != name {media.set(name.clone());}
                    })
                    .child(body).into_element()
            } else { body }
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
    if p_spec["id"] == FRICTION_RESULT {
        return super::scope::friction::render_result(ctx);
    }
    let layout_mode = p_spec["layout"].as_str().unwrap_or("scroll");
    let mut blocks = p_spec["blocks"].as_array().cloned().unwrap_or_default();
    for block in &mut blocks {
        if block["kind"] == "oscilloscope" {
            block["panelId"] = p_spec["id"].clone();
        }
    }

    if layout_mode == "fill" && blocks.len() == 1 {
        return render_block(ctx, &blocks[0]);
    }

    let header = blocks
        .first()
        .filter(|block| block["kind"] == "status_control_box");
    let mut stack = view().flex().flex_col().w_full().p_2p5().gap_2p5();
    for block in blocks.iter().skip(usize::from(header.is_some())) {
        stack = stack.child(render_block(ctx, block));
    }
    let content = scroll().w_full().min_h(px(0.)).bg(pal::APP_BG).child(stack);
    if let Some(header) = header {
        view()
            .size_full()
            .flex()
            .flex_col()
            .min_h(px(0.))
            .bg(pal::APP_BG)
            .child(
                view()
                    .w_full()
                    .flex_shrink_0()
                    .px_2p5()
                    .pt_2p5()
                    .child(render_block(ctx, header)),
            )
            .child(content.flex_1())
            .into_element()
    } else {
        content.h_full().into_element()
    }
}

fn panel_activity(state: &Value) -> (bool, bool, bool, bool) {
    if state["connected"] != true {
        return (false, false, false, false);
    }
    let midi = state["midi"]["playing"] == true && state["midi"]["paused"] != true;
    let gravity = matches!(
        state["gravity"]["phase"].as_str(),
        Some("identifying" | "compensating")
    );
    let control = state["enabled"] == true
        || state["waveforms"]["running"] == true
        || state["workflows"]
            .as_array()
            .is_some_and(|items| items.iter().any(|wf| wf["phase"] == "running"));
    (true, midi, gravity, control)
}

#[cfg(test)]
mod activity_tests {
    use super::*;
    #[test]
    fn live_dots_need_an_active_connected_panel() {
        let mut status = json!({"connected":true,"enabled":false,"midi":{"playing":true,"paused":false},
            "gravity":{"phase":"identifying"},"workflows":[{"phase":"running"}]});
        assert_eq!(panel_activity(&status), (true, true, true, true));
        status["midi"]["paused"] = json!(true);
        status["gravity"]["phase"] = json!("idle");
        status["workflows"][0]["phase"] = json!("committed");
        assert_eq!(panel_activity(&status), (true, false, false, false));
        status["enabled"] = json!(true);
        status["connected"] = json!(false);
        assert_eq!(panel_activity(&status), (false, false, false, false));
    }
}
