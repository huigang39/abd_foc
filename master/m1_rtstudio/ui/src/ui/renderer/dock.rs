use super::*;
use crate::ui::workbench::panels::{Activity, playback, resolve as resolve_dock_panel_spec};
use nsh_core::{TouchEvent, TouchPhase, element::desktop, geometry::Bounds};

fn outside_release(
    start: Point<Points>,
    end: Point<Points>,
    content: Bounds<Points>,
) -> Option<Point<Points>> {
    let delta = end - start;
    if delta.x.0.hypot(delta.y.0) < 6.
        || (end.x >= px(0.)
            && end.y >= px(0.)
            && end.x < content.size.width
            && end.y < content.size.height)
    {
        return None;
    }
    Some(content.origin + end)
}

fn detachable(tab: View, ctx: &StudioCtx, id: &str) -> View {
    let window = desktop::current_window();
    let start = std::cell::Cell::new(None);
    let owner = ctx.clone();
    let panel = id.to_owned();
    let menu = ctx.clone();
    let menu_panel = id.to_owned();
    tab.on_touch(move |event: &TouchEvent| {
        if event.points.len() != 1 || event.phase == TouchPhase::Cancel {
            start.set(None);
            return;
        }
        let p = &event.points[0];
        match event.phase {
            TouchPhase::Start => start.set(Some((p.id, p.page))),
            TouchPhase::End => {
                if let Some((pointer, from)) = start.take()
                    && pointer == p.id
                    && let Some(state) = window.state()
                    && let Some(at) = outside_release(from, p.page, state.content_bounds)
                {
                    crate::ui::shell::detach_panel(&owner, &panel, Some(at));
                }
            }
            _ => {}
        }
    })
    .on_context_menu(move |_: &ContextMenuEvent| {
        crate::ui::shell::detach_panel(&menu, &menu_panel, None)
    })
}

pub(super) fn render_dock_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    render_dock_area_shell(ctx, ws_spec, || {
        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::app_bg())
            .child(empty_state_with_hint(
                "layout",
                "当前无已打开面板",
                "可从顶部菜单恢复默认布局或重新打开面板",
            ))
            .into_element()
    })
}

pub(super) fn render_hosted_dock_workspace(
    ctx: &StudioCtx,
    ws_spec: &Value,
    render_main: impl Fn() -> AnyElement + 'static,
) -> AnyElement {
    render_dock_area_shell(ctx, ws_spec, render_main)
}

fn render_dock_area_shell(
    ctx: &StudioCtx,
    ws_spec: &Value,
    render_empty: impl Fn() -> AnyElement + 'static,
) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("operate").to_owned();
    let doc = ctx.workbench.get_untracked();
    let panels = Rc::new(crate::ui::workbench::panels::dock_panels(&doc, ws_spec));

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

    let metadata = ctx.scope_metadata;
    let history_rev = ctx.history_scopes_rev;
    let history_ctx = ctx.clone();
    let snapshot = ctx.link_fast;
    let scope = Rc::clone(&ctx.scope_buf);
    let tab_title = move |pid: &str, spec: Option<&Value>| {
        let _ = history_rev.get();
        if let Some(title) = history_ctx.history_scope_title(pid) {
            return title;
        }
        if let Some(suffix) = spec.and_then(|s| s["scopeTab"].as_str()) {
            let _ = metadata.get();
            return scope
                .borrow()
                .scope_title(suffix, &snapshot.get_untracked());
        }
        spec.and_then(|v| v["title"].as_str())
            .unwrap_or(pid)
            .to_owned()
    };
    let drag_title = tab_title.clone();

    let layouts_sig = ctx.dock_layouts;
    let ws_for_layout = ws_id.clone();
    let area_ref = ctx.dock_ref;
    let dock_zoomed = ctx.dock_zoomed;
    dock_zoomed.set(None);

    let guide = ctx.guide.clone();
    let pdo_drag = ctx.pdo_drag.clone();
    let panels_for_tab = panels.clone();
    let panels_for_tbar = panels.clone();
    let link = ctx.link_fast;
    let activity = computed(move || Activity::from_link(&link.get()));
    let c_tbar = ctx.clone();
    let ref_for_tab = area_ref;
    let ref_for_tbar = area_ref;
    let panels_for_drag = panels.clone();
    let panels_for_render = panels;
    let c_panel = ctx.clone();
    let c_tab = ctx.clone();
    let c_change = ctx.clone();
    let floating = ctx.floating_panels;
    let ws_for_change = ws_id;

    let area = dock_area()
        .layout(move || {
            layouts_sig
                .get()
                .get(&ws_for_layout)
                .cloned()
                .unwrap_or_default()
        })
        .panels(move || {
            let mut opts = panel_opts.clone();
            floating.with(|open| {
                for id in open.keys() {
                    if let Some(opt) = opts.iter_mut().find(|p| p.id.as_str() == id) {
                        opt.visible = Some(false);
                    } else {
                        let mut opt = DockPanelOptions::new(id.clone());
                        opt.visible = Some(false);
                        opts.push(opt);
                    }
                }
            });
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
            let p_spec = resolve_dock_panel_spec(&panels_for_tab, pid_str);
            let title = tab_title(pid_str, p_spec.as_deref());
            let icon = p_spec
                .as_ref()
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview")
                .to_owned();
            let anchor = guide.anchor(&format!("tab:{pid_str}"));
            let anchor = if p_spec.as_deref().and_then(playback)
                == Some(crate::ui::workbench::panels::Playback::Scope) {
                Some(pdo_drag.tab(pid_str, anchor))
            } else {
                anchor
            };
            let is_active = tab.active;
            let closable = p_spec.as_deref().is_none_or(|p| p["closable"] != false);
            let pid_close = tab.panel.clone();
            let area_close = ref_for_tab;

            let is_live=p_spec.as_deref().is_some_and(|panel|activity.get().is_live(panel));

            detachable(view(), &c_tab, pid_str)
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
                .when_some(anchor, |v, anchor| v.element_ref(&anchor))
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
                .child(
                    view()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg(&icon, 12.5).text_color(if is_active {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_FAINT
                        }))
                        .when(is_live, |r| {
                            r.child(
                                view()
                                    .pointer_events(PointerEvents::None)
                                    .absolute()
                                    .top(px(-2.0))
                                    .right(px(-2.5))
                                    .size(px(5.5))
                                    .child(
                                        view()
                                            .when(!nsh_core::element::reduce_motion(), |v| {
                                                v.app_class("animate-pulse")
                                            })
                                            .absolute()
                                            .inset(px(-1.5))
                                            .rounded_full()
                                            .bg(pal::SUCCESS.opacity(0.28)),
                                    )
                                    .child(
                                        view().size(px(5.5)).rounded_full().bg(pal::SUCCESS),
                                    ),
                            )
                        }),
                )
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
            let pid_str = tab.panel.as_str();
            let group_id = tab.group;
            let zoomed = tab.zoomed;
            let area_z = ref_for_tbar;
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
                        .app_class("transition-all duration-150 ease-out active:scale-95")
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

            let zoom_label = if zoomed { "还原面板" } else { "最大化面板" };
            bar.child(
                button()
                    .accessibility_label(zoom_label)
                    .app_class("transition-all duration-150 ease-out active:scale-90")
                    .tooltip(
                        view()
                            .app_class(crate::ui::theme::TOOLTIP_CLASS)
                            .px_2()
                            .py_1()
                            .rounded(px(5.))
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
            let pid_str = tab.panel.as_str();
            let p_spec = resolve_dock_panel_spec(&panels_for_drag, pid_str);
            let title = drag_title(pid_str, p_spec.as_deref());
            let icon = p_spec
                .as_ref()
                .and_then(|p| p["icon"].as_str())
                .unwrap_or("overview")
                .to_owned();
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
        .render_empty(move |_: &DockPlacement| render_empty())
        .render_panel(move |panel: &DockPanel| {
            let pid = panel.id.as_str();
            let Some(p_spec) = resolve_dock_panel_spec(&panels_for_render, pid) else {
                return empty_state("layout", "未找到对应面板");
            };
            let docked_id = pid.to_owned();
            let detached = computed(move || floating.with(|open|open.contains_key(&docked_id)));
            let c = c_panel.clone();
            let spec = p_spec.clone().into_owned();
            let body = dynamic(move || {
                if detached.get() { return view().into_element(); }
                nsh_core::element::untracked(|| render_dock_panel_body(&c, &spec))
            }).into_element();
            if playback(&p_spec).is_some() {
                let media = c_panel.media_panel;
                let name = pid.to_owned();
                view().size_full().min_h(px(0.)).min_w(px(0.))
                    .on_mouse_enter(move |_: &MouseEvent| {
                        if media.get_untracked() != name {media.set(name.clone());}
                    })
                    .child(body).into_element()
            } else { body }
        })
        .on_zoom_change(move |panel: &Option<PanelId>| {
            dock_zoomed.set(panel.as_ref().map(|p| p.as_str().to_owned()));
        })
        .on_layout_change(move |next: &DockAreaLayout| {
            let mut map = layouts_sig.get_untracked();
            let prev = map.get(&ws_for_change).cloned();
            map.insert(ws_for_change.clone(), next.clone());
            c_change.persist_workspace_dock_layouts(&map);
            layouts_sig.set(map);
            c_change.reconcile_closed_history_scopes(&ws_for_change, prev.as_ref(), next);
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
        .child(ctx.pdo_drag.indicator())
        .into_element()
}

pub fn render_dock_panel_body(ctx: &StudioCtx, p_spec: &Value) -> AnyElement {
    let layout_mode = p_spec["layout"].as_str().unwrap_or("scroll");
    let mut blocks = p_spec["blocks"].as_array().cloned().unwrap_or_default();
    for block in &mut blocks {
        if block["kind"] == "oscilloscope" {
            block["panelId"] = p_spec["id"].clone();
            if let Some(tab) = p_spec.get("scopeTab") {
                block["scopeTab"] = tab.clone();
            }
        }
    }

    if layout_mode == "fill" && blocks.len() == 1 {
        return render_block(ctx, &blocks[0]);
    }

    let header = blocks
        .first()
        .filter(|block| block["kind"] == "status_control_box");
    let body_blocks: Vec<Value> = blocks
        .iter()
        .skip(usize::from(header.is_some()))
        .cloned()
        .collect();
    let stack = render_panel_blocks(ctx, &body_blocks);
    let content = scroll()
        .w_full()
        .min_h(px(0.))
        .bg(pal::app_bg())
        .child(stack);
    if let Some(header) = header {
        view()
            .size_full()
            .flex()
            .flex_col()
            .min_h(px(0.))
            .bg(pal::app_bg())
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

fn render_panel_blocks(ctx: &StudioCtx, blocks: &[Value]) -> AnyElement {
    if use_context::<PageParamColumns>().is_none() {
        provide_context(PageParamColumns::new());
    }
    let mut stack = view().flex().flex_col().w_full().p_2p5();
    let mut has_prev = false;
    let mut idx = 0;
    while idx < blocks.len() {
        if blocks[idx]["kind"] == "segmented_tabs" || blocks[idx]["when"].is_null() {
            let mut item = view().w_full().child(render_block(ctx, &blocks[idx]));
            if has_prev {
                item = item.pt_2p5();
            }
            stack = stack.child(item);
            has_prev = true;
            idx += 1;
            continue;
        }
        let start = idx;
        while idx < blocks.len()
            && blocks[idx]["kind"] != "segmented_tabs"
            && !blocks[idx]["when"].is_null()
        {
            idx += 1;
        }
        let batch_el = render_conditional_batch(ctx, &blocks[start..idx], has_prev);
        stack = stack.child(batch_el);
        has_prev = true;
    }
    stack.into_element()
}

fn render_conditional_batch(ctx: &StudioCtx, batch: &[Value], add_top_gap: bool) -> AnyElement {
    let entries: Vec<(Value, Value)> = batch
        .iter()
        .map(|block| {
            let cond = block["when"].clone();
            let mut stripped = block.clone();
            if let Some(obj) = stripped.as_object_mut() {
                obj.remove("when");
            }
            (cond, stripped)
        })
        .collect();
    let needs_fast = entries
        .iter()
        .any(|(cond, _)| cond["path"].as_str().is_some_and(path_needs_fast_link));
    let conds: Rc<Vec<Value>> = Rc::new(entries.iter().map(|(c, _)| c.clone()).collect());
    let c_vis = ctx.clone();
    let visible = computed(move || {
        with_tracked_data(&c_vis, needs_fast, false, |dc| {
            conds
                .iter()
                .enumerate()
                .filter_map(|(i, c)| dc.eval_when(c).then_some(i))
                .collect::<Vec<_>>()
        })
    });
    let stripped: Rc<Vec<Value>> = Rc::new(entries.into_iter().map(|(_, b)| b).collect());
    let c_tail = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();
    let saved_cols = use_context::<PageParamColumns>();
    dynamic(move || {
        let active = visible.get();
        if active.is_empty() {
            return view().into_element();
        }
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        if let Some(ref cols) = saved_cols {
            provide_context(cols.clone());
        }
        let batch_key = active
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let mut col = view()
            .key(batch_key)
            .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5();
        if add_top_gap {
            col = col.pt_2p5();
        }
        for i in active {
            col = col.child(render_block_unconditional(&c_tail, &stripped[i]));
        }
        col.into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_must_end_outside_the_window_not_just_the_panel() {
        let pt = |x, y| Point::new(px(x), px(y));
        let area = Bounds {
            origin: pt(-900., 100.),
            size: Size::new(px(880.), px(640.)),
        };
        assert_eq!(outside_release(pt(320., 25.), pt(0., 639.), area), None);
        assert_eq!(outside_release(pt(878., 25.), pt(880., 25.), area), None);
        assert_eq!(
            outside_release(pt(320., 25.), pt(940., 60.), area),
            Some(pt(40., 160.))
        );
        assert_eq!(
            outside_release(pt(320., 25.), pt(300., -40.), area),
            Some(pt(-600., 60.))
        );
    }
}
