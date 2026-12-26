use super::*;

pub(super) fn render_activity_rail(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();

    view()
        .flex()
        .flex_col()
        .items_center()
        .justify_start()
        .w(px(48.0))
        .h_full()
        .p(px(4.0))
        .flex_shrink_0()
        .rounded(px(11.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .app_class("shadow-2xs")
        .child(
            view()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .gap(px(4.0))
                .child(dynamic(move || {
                    let wb = c.workbench.get();
                    let dev_mode = c.developer_mode.get();
                    let workspaces: Vec<Value> = wb["workspaces"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|ws| dev_mode || ws["developerOnly"] != true)
                        .cloned()
                        .collect();
                    let aliases = wb["aliases"].clone();

                    let mut palette_tabs = tabs()
                        .orientation(Some(Axis::Vertical))
                        .relative()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w_full()
                        .gap(px(4.0))
                        .indicator_class("inset-x-0 rounded-[8px] shadow-xs transition-all ease-spring-[560,36]")
                        .indicator_style(|s| {
                            s.bg(pal::brand_soft())
                                .border_1()
                                .border_color(pal::brand_border())
                        });

                    for ws in workspaces {
                        let ws_id = ws["id"].as_str().unwrap_or("").to_owned();
                        let ws_title = ws["title"].as_str().unwrap_or(&ws_id).to_owned();
                        let ws_icon = ws["icon"].as_str().unwrap_or(&ws_id).to_owned();
                        let err_path = ws["errorCountPath"].as_str().map(str::to_owned);
                        let act_path = ws["activeDotPath"].as_str().map(str::to_owned);

                        let id_sel = ws_id.clone();
                        let id_hov = ws_id.clone();
                        let id_ico = ws_id.clone();
                        let target = format!("workspace:{ws_id}");
                        let id_sw = ws_id;
                        let ws_sig_sel = c.active_workspace;
                        let ws_sig_hov = c.active_workspace;
                        let ws_sig_ico = c.active_workspace;
                        let c_sw = c.clone();
                        let c_dot = c.clone();
                        let al_dot = aliases.clone();

                        palette_tabs = palette_tabs.child(
                            tab()
                                .selected(move || ws_sig_sel.get() == id_sel)
                                .app_class("transition-transform duration-150 ease-out active:scale-[0.90]")
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(38.0))
                                .rounded(px(8.0))
                                .cursor(Cursor::Pointer)
                                .hover(|h| {
                                    h.bg(move || {
                                        if ws_sig_hov.get() == id_hov {
                                            pal::HOVER_CLEAR
                                        } else {
                                            pal::HOVER_WHISPER
                                        }
                                    })
                                })
                                .tooltip(
                                    view()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(5.0))
                                        .bg(pal::POPOVER_BG)
                                        .border_1()
                                        .border_color(pal::BORDER_STRONG)
                                        .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                        .child(
                                            text(ws_title)
                                                .text_xs()
                                                .text_color(pal::TEXT_PRIMARY),
                                        ),
                                )
                                .when_some(c.guide.marker(&target), |t, marker| t.child(marker))
                                .on_press(move || {
                                    c_sw.active_workspace.set(id_sw.clone());
                                    c_sw.guide.hit(&target);
                                })
                                .child(animated_tab_icon(&ws_icon, 19.0, move || {
                                    ws_sig_ico.get() == id_ico
                                }))
                                .when(err_path.is_some() || act_path.is_some(), |t| {
                                    t.child(dynamic(move || {
                                        let err_dot = err_path.as_deref().is_some_and(|p| {
                                            let code = c_dot.code_state.get();
                                            let fast = c_dot.link_fast.get_untracked();
                                            let lf = c_dot.link_full.get_untracked();
                                            let sc = c_dot.scope_frame.get_untracked();
                                            let ui = c_dot.ui_state.get_untracked();
                                            let dc = DataContext {
                                                code: &code,
                                                link_full: &lf,
                                                link_fast: &fast,
                                                scope: &sc,
                                                ui: &ui,
                                                aliases: &al_dot,
                                            };
                                            dc.resolve(p).as_u64().unwrap_or(0) > 0
                                        });
                                        let act_dot = act_path.as_deref().is_some_and(|p| {
                                            let fast = c_dot.link_fast.get();
                                            let code = c_dot.code_state.get_untracked();
                                            let lf = c_dot.link_full.get_untracked();
                                            let sc = c_dot.scope_frame.get_untracked();
                                            let ui = c_dot.ui_state.get_untracked();
                                            let dc = DataContext {
                                                code: &code,
                                                link_full: &lf,
                                                link_fast: &fast,
                                                scope: &sc,
                                                ui: &ui,
                                                aliases: &al_dot,
                                            };
                                            dc.resolve(p).as_bool() == Some(true)
                                        });
                                        if err_dot || act_dot {
                                            let dot_col =
                                                if err_dot { pal::DANGER } else { pal::SUCCESS };
                                            view()
                                                .pointer_events(PointerEvents::None)
                                                .absolute()
                                                .top(px(4.5))
                                                .right(px(4.5))
                                                .size(px(6.0))
                                                .child(
                                                    view()
                                                        .when(
                                                            err_dot
                                                                && !nsh_core::element::reduce_motion(),
                                                            |v| v.app_class("animate-pulse"),
                                                        )
                                                        .absolute()
                                                        .inset(px(-2.0))
                                                        .rounded_full()
                                                        .bg(dot_col.opacity(0.28)),
                                                )
                                                .child(
                                                    view().size(px(6.0)).rounded_full().bg(dot_col),
                                                )
                                                .into_element()
                                        } else {
                                            view().into_element()
                                        }
                                    }))
                                }),
                        );
                    }

                    palette_tabs.into_element()
                })),
        )
        .into_element()
}
