use super::*;

fn active_page_spec<'a>(pages: &'a [Value], cur_id: &str) -> Option<&'a Value> {
    pages
        .iter()
        .find(|p| p["id"].as_str() == Some(cur_id))
        .or_else(|| pages.first())
}

pub(super) fn render_sidebar_pages_workspace(
    ctx: &StudioCtx,
    ws_spec: &Value,
    framed: bool,
) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("configure").to_owned();
    let ws_title = ws_spec["title"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&ws_id)
        .to_owned();
    let ws_icon = ws_spec["icon"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&ws_id)
        .to_owned();
    let sidebar_title = ws_spec["sidebarTitle"].as_str().unwrap_or("").to_owned();
    let groups = ws_spec["groups"].as_array().cloned().unwrap_or_default();
    let pages = Rc::new(ws_spec["pages"].as_array().cloned().unwrap_or_default());
    let ws_header_actions = Rc::new(
        ws_spec["headerActions"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
    );

    let c_hdr_act = ctx.clone();
    let ws_hdr_act = ws_id.clone();
    let pages_hdr_act = pages.clone();
    let c_nav = ctx.clone();
    let ws_nav = ws_id.clone();
    let ws_hdr_for_nav = ws_id.clone();
    let startup = ctx.startup;
    let loading = computed(move || startup.get() != crate::ui::cli_client::StartupStage::Ready);
    let c_page = ctx.clone();
    let ws_sidebar = ws_id.clone();
    let ws_toggle = ws_id.clone();
    let ws_page = ws_id;

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .when(framed, |v| {
            v.rounded_lg().border_1().border_color(pal::BORDER)
        })
        .overflow_hidden()
        .child(
            page_header_bar()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(sidebar_toggle_btn(ctx, ws_toggle, "导航栏"))
                        .child(page_header_title(&ws_icon, ws_title)),
                )
                .child(dynamic(move || {
                    if loading.get() {
                        return view().into_element();
                    }
                    let active_map = c_hdr_act.active_pages.get();
                    let cur_id = active_map
                        .get(&ws_hdr_act)
                        .map(String::as_str)
                        .unwrap_or("overview");
                    let page_actions = active_page_spec(&pages_hdr_act, cur_id)
                        .and_then(|p| p["headerActions"].as_array())
                        .filter(|actions| !actions.is_empty())
                        .map(Vec::as_slice);
                    let actions = page_actions.unwrap_or(ws_header_actions.as_slice());
                    if actions.is_empty() {
                        return view().into_element();
                    }
                    let mut row = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .flex_shrink_0();
                    for action in actions {
                        row = row.child(render_button_spec(&c_hdr_act, action));
                    }
                    row.into_element()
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
                .child(collapsible_sidebar_shell(
                    ctx,
                    ws_sidebar,
                    |c| c.responsive().sidebar_width,
                    move |visually_collapsed| {
                        let pages_sig = c_nav.active_pages;
                        let selected = computed(move || {
                            pages_sig
                                .get()
                                .get(&ws_nav)
                                .cloned()
                                .unwrap_or_else(|| "overview".into())
                        });
                        view().child(dynamic(move || {
                            let collapsed = visually_collapsed.get();
                            let target = c_nav.clone();
                            let name = ws_hdr_for_nav.clone();
                            settings_navigation(
                                &c_nav,
                                &sidebar_title,
                                "page",
                                &groups,
                                selected,
                                collapsed,
                                move |page| target.navigate_page(Some(&name), &page),
                            )
                        }))
                    },
                ))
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
                            if loading.get() {
                                return page_loader();
                            }
                            let active_map = c_page.active_pages.get();
                            let cur_id = active_map
                                .get(&ws_page)
                                .cloned()
                                .unwrap_or_else(|| "overview".into());
                            let Some(page_spec) = active_page_spec(&pages, &cur_id) else {
                                return empty_state("overview", "当前工作区暂无可显示页面");
                            };

                            view()
                                .key(cur_id)
                                .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
                                .flex()
                                .flex_col()
                                .flex_1()
                                .size_full()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .child(render_page_contents(&c_page, page_spec))
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn page_loader() -> AnyElement {
    let spin = !nsh_core::element::reduce_motion();
    view()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Progressbar)
        .label("正在加载")
        .child(
            view()
                .relative()
                .size(px(64.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    view()
                        .pointer_events(PointerEvents::None)
                        .absolute()
                        .inset(px(6.0))
                        .rounded_full()
                        .border_1()
                        .border_color(pal::brand_border().opacity(0.35)),
                )
                .child(
                    icon_svg("loader-circle", 64.0)
                        .text_color(pal::primary_border())
                        .when(spin, |s| s.animate_spin()),
                )
                .child(
                    view()
                        .when(spin, |v| v.app_class("animate-pulse"))
                        .size(px(10.0))
                        .rounded_full()
                        .bg(pal::brand_ink().opacity(0.65)),
                ),
        )
        .into_element()
}

fn configuration_columns(
    mut cards: Vec<AnyElement>,
    split: usize,
    page: Option<&StudioCtx>,
) -> AnyElement {
    let style = crate::ui::theme::live::current();
    let gap = px(f32::from(style.layout.gap));
    if split == 0 || split > cards.len() {
        return view()
            .flex()
            .flex_col()
            .w_full()
            .gap(gap)
            .children(cards)
            .into_element();
    }
    let right = cards.split_off(split);
    let column = |items: Vec<AnyElement>| {
        view()
            .flex()
            .flex_col()
            .w(px(f32::from(style.layout.column_min_width)))
            .min_w(px(0.))
            .flex_grow(1.)
            .flex_shrink(1.)
            .gap(gap)
            .children(items)
    };
    let mut first = column(cards);
    let mut row = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .w_full()
        .gap(gap);
    if let Some(ctx) = page {
        let widths = ctx.page_columns.clone();
        first = first.on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                widths.set((widths.get().0, b.size.width.0));
            },
        );
        let widths = ctx.page_columns.clone();
        row = row.on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                widths.set((b.size.width.0, widths.get().1));
            },
        );
    }
    row.child(first).child(column(right)).into_element()
}

pub(super) fn grouped_configuration_cards(cards: Vec<(usize, AnyElement)>) -> AnyElement {
    if cards.is_empty() {
        return view().into_element();
    }
    let mut left = Vec::with_capacity(cards.len().div_ceil(2));
    let mut right = Vec::with_capacity(cards.len() / 2);
    for (idx, (_, card)) in cards.into_iter().enumerate() {
        if idx % 2 == 0 {
            left.push(card);
        } else {
            right.push(card);
        }
    }
    let split = left.len();
    left.extend(right);
    configuration_columns(left, split, None)
}

pub fn render_page_contents(ctx: &StudioCtx, page_spec: &Value) -> AnyElement {
    let max_w = page_spec["maxWidth"].as_f64().unwrap_or(1080.0) as f32;
    let blocks = page_spec["blocks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let toc = PageTocRegistry::new();
    let style = crate::ui::theme::live::current();
    let (blocks, split, wide) = style.page(page_spec["id"].as_str().unwrap_or_default(), blocks);
    let max_w = style
        .layout
        .column_max_width
        .map(f32::from)
        .unwrap_or(max_w)
        * if wide { 2. } else { 1. };
    let mut cards = Vec::with_capacity(blocks.len());
    for (b_idx, b) in blocks.iter().enumerate() {
        provide_context(toc.for_block(b_idx as u32));
        cards.push(render_block(ctx, b));
    }
    ctx.page_columns.set((0., 0.));
    let c_pad = ctx.clone();
    let c_gap = ctx.clone();
    let mut col = view()
        .flex()
        .flex_col()
        .w_full()
        .gap(move || px(c_gap.responsive().gap))
        .child(configuration_columns(cards, split, Some(ctx)));
    if let Some(page) = page_spec["id"].as_str() {
        provide_context(toc.for_block(blocks.len() as u32));
        col = col.child(render_dynamic_cards_block(
            ctx,
            &json!({
                "cardsPath":format!("$code/extensionCards/{page}")
            }),
        ));
    }

    view()
        .flex()
        .flex_row()
        .w_full()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .child(
            scroll()
                .flex_1()
                .h_full()
                .min_w(px(0.0))
                .bg(pal::app_bg())
                .child(
                    view().flex().flex_col().items_center().w_full().child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .max_w(px(max_w))
                            .p(move || px(c_pad.responsive().page_padding))
                            .child(col),
                    ),
                ),
        )
        .child(render_page_toc_rail_responsive(
            toc,
            Some(ctx.viewport_width),
            Some(ctx.guide.clone()),
            Some(ctx.nav_collapsed),
        ))
        .into_element()
}

fn render_nav_tab(
    c_nav: &StudioCtx,
    guide_area: &str,
    is_grouped: bool,
    it: &Value,
    selected: Memo<String>,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let pid = it["id"].as_str().unwrap_or("").to_owned();
    let title = it["title"].as_str().unwrap_or(&pid).to_owned();
    let icon = it["icon"].as_str().unwrap_or(&pid).to_owned();
    let err_path = it["errorPath"].as_str().map(str::to_owned);

    let p_sel = pid.clone();
    let is_selected = move || selected.get() == p_sel;
    let is_sel_hov = is_selected.clone();
    let is_sel_ico = is_selected.clone();
    let is_sel_txt = is_selected.clone();

    let select = on_select;
    let target = format!("{guide_area}:{pid}");
    let guide = c_nav.guide.clone();
    let p_c = pid;
    let c_err = c_nav.clone();
    let c_rh = c_nav.clone();
    let c_rf = c_nav.clone();

    tab()
        .selected(is_selected)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.98]")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .h(move || px(c_rh.responsive().nav_row_height))
        .when(is_grouped, |b| b.pl_4().pr_2p5())
        .when(!is_grouped, |b| b.px_2p5())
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
        .relative()
        .when_some(guide.marker(&target), |tab, marker| tab.child(marker))
        .on_press(move || {
            select(p_c.clone());
            guide.hit(&target);
        })
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(animated_tab_icon(&icon, 15.0, is_sel_ico))
                .child(
                    text(title)
                        .app_class("transition-colors duration-200 ease-out")
                        .text_size(move || px(c_rf.responsive().nav_font_size))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if is_sel_txt() {
                                pal::brand_ink()
                            } else {
                                pal::TEXT_SECONDARY
                            }
                        }),
                ),
        )
        .when_some(it["count"].as_u64(), |r, count| {
            r.child(
                text(count.to_string())
                    .text_xs()
                    .text_color(pal::TEXT_MUTED)
                    .app_class("tabular-nums"),
            )
        })
        .when(err_path.is_some(), |r| {
            let ep = err_path.unwrap_or_default();
            r.child(dynamic(move || {
                let err_cnt = with_tracked_data(&c_err, false, false, |dc| {
                    dc.resolve(&ep).as_u64().unwrap_or(0)
                });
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
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::DANGER),
                        )
                        .into_element()
                } else {
                    view().into_element()
                }
            }))
        })
        .into_element()
}

fn render_nav_rail_tab(
    c_nav: &StudioCtx,
    guide_area: &str,
    group_title: &str,
    it: &Value,
    selected: Memo<String>,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let pid = it["id"].as_str().unwrap_or("").to_owned();
    let title = it["title"].as_str().unwrap_or(&pid).to_owned();
    let icon = it["icon"].as_str().unwrap_or(&pid).to_owned();
    let err_path = it["errorPath"].as_str().map(str::to_owned);

    let p_sel = pid.clone();
    let is_selected = move || selected.get() == p_sel;
    let is_sel_hov = is_selected.clone();
    let is_sel_ico = is_selected.clone();

    let tip_title = match it["count"].as_u64() {
        Some(count) => format!("{title} ({count})"),
        None => title,
    };
    let tip_sub = (!group_title.is_empty()).then(|| group_title.to_owned());

    let select = on_select;
    let target = format!("{guide_area}:{pid}");
    let guide = c_nav.guide.clone();
    let p_c = pid;
    let c_err = c_nav.clone();

    tab()
        .selected(is_selected)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.92]")
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(36.0))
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
        .when_some(guide.marker(&target), |t, marker| t.child(marker))
        .on_press(move || {
            select(p_c.clone());
            guide.hit(&target);
        })
        .child(animated_tab_icon(&icon, 16.0, is_sel_ico))
        .when_some(err_path, |r, ep| {
            r.child(dynamic(move || {
                let err_cnt = with_tracked_data(&c_err, false, false, |dc| {
                    dc.resolve(&ep).as_u64().unwrap_or(0)
                });
                if err_cnt > 0 {
                    view()
                        .pointer_events(PointerEvents::None)
                        .absolute()
                        .top(px(4.5))
                        .right(px(5.5))
                        .size(px(6.0))
                        .rounded_full()
                        .bg(pal::DANGER)
                        .into_element()
                } else {
                    view().into_element()
                }
            }))
        })
        .into_element()
}

pub(super) fn settings_navigation(
    c_nav: &StudioCtx,
    sidebar_title: &str,
    guide_area: &str,
    groups: &[Value],
    selected: Memo<String>,
    collapsed: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    if collapsed {
        let mut rail_tabs = tabs()
            .orientation(Some(Axis::Vertical))
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .p_1p5()
            .gap_1()
            .indicator_class(crate::ui::theme::SIDEBAR_RAIL_INDICATOR_CLASS)
            .indicator_style(|s| {
                s.bg(pal::brand_soft())
                    .border_1()
                    .border_color(pal::brand_border())
            });
        let mut has_prev = false;
        for grp in groups {
            let g_title = grp["title"].as_str().unwrap_or("");
            let items = grp["items"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            if items.is_empty() {
                continue;
            }
            if has_prev {
                rail_tabs = rail_tabs.child(sidebar_rail_divider());
            }
            has_prev = true;
            for it in items {
                rail_tabs = rail_tabs.child(render_nav_rail_tab(
                    c_nav,
                    guide_area,
                    g_title,
                    it,
                    selected,
                    on_select.clone(),
                ));
            }
        }
        return scroll()
            .w_full()
            .h_full()
            .bg(pal::sidebar_bg())
            .child(rail_tabs)
            .into_element();
    }

    let mut nav_tabs = tabs()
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
        });

    if !sidebar_title.is_empty() {
        nav_tabs = nav_tabs.child(
            view().px_2().pt_0p5().pb_2().child(
                text(sidebar_title.to_owned())
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_PRIMARY),
            ),
        );
    }

    for (g_idx, grp) in groups.iter().enumerate() {
        let g_title = grp["title"].as_str().unwrap_or("");
        let is_grouped = !g_title.is_empty();
        let items = grp["items"].as_array().cloned().unwrap_or_default();
        if !is_grouped {
            for it in &items {
                nav_tabs = nav_tabs.child(render_nav_tab(
                    c_nav,
                    guide_area,
                    false,
                    it,
                    selected,
                    on_select.clone(),
                ));
            }
            continue;
        }

        let group_key = format!("{guide_area}:{g_title}");
        let key_press = group_key.clone();
        let key_chev = group_key.clone();
        let key_err = group_key.clone();
        let key_body = group_key;
        let nav_sig_press = c_nav.nav_collapsed;
        let nav_sig_chev = c_nav.nav_collapsed;
        let nav_sig_err = c_nav.nav_collapsed;
        let err_paths: Vec<String> = items
            .iter()
            .filter_map(|it| it["errorPath"].as_str().map(str::to_owned))
            .collect();
        let item_count = items.len();
        let c_gerr = c_nav.clone();
        let c_gf = c_nav.clone();

        nav_tabs = nav_tabs.child(
            button()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(32.0))
                .when(g_idx > 0, |b| b.mt_2p5())
                .px_2()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .bg(pal::HOVER_CLEAR)
                .hover(|h| h.bg(pal::HOVER_WHISPER))
                .on_press(move || {
                    let mut next = nav_sig_press.get_untracked();
                    if !next.remove(&key_press) {
                        next.insert(key_press.clone());
                    }
                    nav_sig_press.set(next);
                })
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1p5()
                        .child(
                            view()
                                .app_class("transition-transform ease-spring-[520,34]")
                                .rotate(move || {
                                    if nav_sig_chev.get().contains(&key_chev) {
                                        deg(-90.0)
                                    } else {
                                        deg(0.0)
                                    }
                                })
                                .flex_shrink_0()
                                .child(icon_svg("chevron-down", 14.0).text_color(pal::TEXT_MUTED)),
                        )
                        .child(
                            text(g_title.to_owned())
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(move || px(c_gf.responsive().nav_font_size + 2.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1p5()
                        .child(dynamic(move || {
                            if err_paths.is_empty() || !nav_sig_err.get().contains(&key_err) {
                                return view().into_element();
                            }
                            let total_err: u64 = with_tracked_data(&c_gerr, false, false, |dc| {
                                err_paths
                                    .iter()
                                    .map(|ep| dc.resolve(ep).as_u64().unwrap_or(0))
                                    .sum()
                            });
                            if total_err > 0 {
                                view()
                                    .px_1p5()
                                    .rounded_full()
                                    .bg(pal::DANGER_SOFT)
                                    .border_1()
                                    .border_color(pal::DANGER_BORDER)
                                    .child(
                                        text(total_err.to_string())
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::DANGER),
                                    )
                                    .into_element()
                            } else {
                                view().into_element()
                            }
                        }))
                        .child(
                            text(item_count.to_string())
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_FAINT),
                        ),
                ),
        );

        let c_body = c_nav.clone();
        let area_body = guide_area.to_owned();
        let sel_body = on_select.clone();
        nav_tabs = nav_tabs.child(dynamic(move || {
            if c_body.nav_collapsed.get().contains(&key_body) {
                return view().into_element();
            }
            let mut group_col = view().flex().flex_col().w_full().gap_1();
            for it in &items {
                group_col = group_col.child(render_nav_tab(
                    &c_body,
                    &area_body,
                    true,
                    it,
                    selected,
                    sel_body.clone(),
                ));
            }
            group_col.into_element()
        }));
    }

    scroll()
        .w_full()
        .h_full()
        .bg(pal::sidebar_bg())
        .child(nav_tabs)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct GroupedCardsProps {
        two_cards: bool,
    }

    #[component]
    fn GroupedCardsFixture(props: GroupedCardsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let mut cards = vec![(
            2,
            view()
                .test_id("card-left")
                .w_full()
                .h(px(80.0))
                .child(text("速度源"))
                .into_element(),
        )];
        if props.two_cards {
            cards.push((
                3,
                view()
                    .test_id("card-right")
                    .w_full()
                    .h(px(100.0))
                    .child(text("PD 环"))
                    .into_element(),
            ));
        }
        view().w_full().child(grouped_configuration_cards(cards))
    }

    fn measure_left_card(viewport_w: f32, two_cards: bool) -> (f32, f32) {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(viewport_w), px(240.0)));
        core.mount_root(&Root::new::<GroupedCardsFixture>(move || {
            GroupedCardsProps { two_cards }
        }));
        let mount = core.commit().unwrap();
        let id = mount
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("card-left") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("card-left");
        let b = core.measure(id).unwrap();
        (b.page.x.0, b.frame.size.width.0)
    }

    #[test]
    fn single_grouped_card_keeps_same_left_column_slot_as_two_cards() {
        let (two_x, two_w) = measure_left_card(1400.0, true);
        let (one_x, one_w) = measure_left_card(1400.0, false);
        assert!(
            (two_x - one_x).abs() < 0.5 && (two_w - one_w).abs() < 0.5,
            "single card ({one_x}, {one_w}) should keep exact left-column slot of two cards ({two_x}, {two_w})"
        );
        assert!(
            one_w < 720.0,
            "single card on wide viewport should occupy left half-column, got {one_w}"
        );

        let (narrow_x, narrow_w) = measure_left_card(700.0, false);
        assert!(
            narrow_x.abs() < 0.5 && (narrow_w - 700.0).abs() < 0.5,
            "single card on narrow viewport should fill full width, got ({narrow_x}, {narrow_w})"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ThreeCardsProps {}

    #[component]
    fn ThreeCardsFixture(_props: ThreeCardsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let cards = vec![
            (
                4,
                view()
                    .test_id("card-0x71")
                    .w_full()
                    .h(px(120.0))
                    .into_element(),
            ),
            (
                2,
                view()
                    .test_id("card-0x72")
                    .w_full()
                    .h(px(80.0))
                    .into_element(),
            ),
            (
                6,
                view()
                    .test_id("card-0x74")
                    .w_full()
                    .h(px(200.0))
                    .into_element(),
            ),
        ];
        view().w_full().child(grouped_configuration_cards(cards))
    }

    #[test]
    fn grouped_cards_flow_left_to_right_then_top_to_bottom() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1400.0), px(600.0)));
        core.mount_root(&Root::new::<ThreeCardsFixture>(|| ThreeCardsProps {}));
        let mount = core.commit().unwrap();
        let pos = |tid: &str| {
            let id = mount
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::ViewProps { id, props } if props.test_id.as_deref() == Some(tid) => {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap();
            let b = core.measure(id).unwrap();
            (b.page.x.0, b.page.y.0)
        };
        let (x71, y71) = pos("card-0x71");
        let (x72, y72) = pos("card-0x72");
        let (x74, y74) = pos("card-0x74");
        assert!(
            (y71 - y72).abs() < 0.5 && x71 < x72,
            "0x71 ({x71},{y71}) should be top-left and 0x72 ({x72},{y72}) top-right"
        );
        assert!(
            (x71 - x74).abs() < 0.5 && y74 > y71,
            "0x74 ({x74},{y74}) should sit below 0x71 ({x71},{y71}) in the left column"
        );
    }
}
