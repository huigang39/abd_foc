use super::*;

pub(super) fn render_sidebar_pages_workspace(ctx: &StudioCtx, ws_spec: &Value) -> AnyElement {
    let ws_id = ws_spec["id"].as_str().unwrap_or("configure").to_owned();
    let sidebar_w = crate::theme::live::current().layout.sidebar_width.map(f32::from)
        .unwrap_or_else(|| ws_spec["sidebarWidth"].as_f64().unwrap_or(188.0) as f32);
    let sidebar_title = ws_spec["sidebarTitle"].as_str().unwrap_or("").to_owned();
    let groups = ws_spec["groups"].as_array().cloned().unwrap_or_default();
    let pages = Rc::new(ws_spec["pages"].as_array().cloned().unwrap_or_default());

    let c_hdr = ctx.clone();
    let ws_hdr = ws_id.clone();
    let pages_hdr = pages.clone();
    let groups_hdr = groups.clone();
    let c_nav = ctx.clone();
    let ws_nav = ws_id.clone();
    let ws_hdr_for_nav = ws_id.clone();
    let startup = ctx.startup;
    let loading = computed(move || startup.get() != crate::cli_client::StartupStage::Ready);
    let c_page = ctx.clone();
    let ws_page = ws_id;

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
                .bg(pal::card_bg())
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
                        .border_color(pal::sidebar_border())
                        .child({
                            let pages_sig = c_nav.active_pages;
                            let selected = computed(move || {
                                pages_sig
                                    .get()
                                    .get(&ws_nav)
                                    .cloned()
                                    .unwrap_or_else(|| "overview".into())
                            });
                            let target = c_nav.clone();
                            let name = ws_hdr_for_nav.clone();
                            settings_navigation(
                                &c_nav,
                                &sidebar_title,
                                "page",
                                &groups,
                                selected,
                                move |page| target.navigate_page(Some(&name), &page),
                            )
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
                            if loading.get() {
                                return page_loader(&c_page);
                            }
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

                            render_page_contents(&c_page, page_spec)
                        })),
                ),
        )
        .into_element()
}

fn page_loader(ctx: &StudioCtx) -> AnyElement {
    let progress_sig = ctx.startup_progress;
    let stage_ctx = ctx.clone();
    view()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .p_6()
        .role(AccessibilityRole::Progressbar)
        .label("正在加载")
        .child(dynamic(move || {
            let sp = progress_sig.get();
            let title = stage_ctx.startup_label().unwrap_or("正在初始化");
            let pct = sp.percent.min(100);
            let bar_w = 380.0_f32;
            let fill_w = (bar_w * (f32::from(pct) / 100.0)).clamp(6.0, bar_w);

            let mut card = view()
                .flex()
                .flex_col()
                .w(px(428.0))
                .p_5()
                .gap_3()
                .rounded_lg()
                .bg(pal::card_bg())
                .border_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    icon_svg("loader-circle", 18.0)
                                        .text_color(pal::primary_border())
                                        .animate_spin(),
                                )
                                .child(
                                    text(title)
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(
                            text(format!("{pct}%"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .w(px(bar_w))
                        .h(px(7.0))
                        .rounded_full()
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .overflow_hidden()
                        .child(
                            view()
                                .w(px(fill_w))
                                .h_full()
                                .rounded_full()
                                .bg(pal::primary_border()),
                        ),
                )
                .child(
                    text(sp.detail.clone())
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                );

            if !sp.recent_lines.is_empty() {
                let mut log_box = view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1()
                    .rounded_md()
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER);
                for line in &sp.recent_lines {
                    log_box = log_box.child(
                        text(line.clone())
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    );
                }
                card = card.child(log_box);
            }

            card.into_element()
        }))
        .into_element()
}

fn configuration_columns(mut cards: Vec<AnyElement>, split: usize, page: Option<&StudioCtx>) -> AnyElement {
    let style = crate::theme::live::current();
    let gap = px(f32::from(style.layout.gap));
    if split == 0 || split >= cards.len() {
        return view().flex().flex_col().w_full().gap(gap).children(cards).into_element();
    }
    let right = cards.split_off(split);
    let column = |items: Vec<AnyElement>| view()
        .flex().flex_col().w(px(f32::from(style.layout.column_min_width))).min_w(px(0.)).flex_grow(1.).flex_shrink(1.)
        .gap(gap).children(items);
    let mut first = column(cards);
    let mut row = view().flex().flex_row().flex_wrap().items_start().w_full().gap(gap);
    if let Some(ctx) = page {
        let widths = ctx.page_columns.clone();
        first = first.on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            widths.set((widths.get().0, b.size.width.0));
        });
        let widths = ctx.page_columns.clone();
        row = row.on_layout(move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            widths.set((b.size.width.0, widths.get().1));
        });
    }
    row.child(first).child(column(right)).into_element()
}

pub(super) fn grouped_configuration_cards(cards: Vec<(usize, AnyElement)>) -> AnyElement {
    let total: usize = cards.iter().map(|(n, _)| n + 2).sum();
    let mut left = 0;
    let split = (1..cards.len()).min_by_key(|&i| {
        left += cards[i - 1].0 + 2;
        total.abs_diff(left * 2)
    }).unwrap_or_default();
    configuration_columns(cards.into_iter().map(|(_, card)| card).collect(), split, None)
}

fn render_page_contents(ctx: &StudioCtx, page_spec: &Value) -> AnyElement {
    let max_w = page_spec["maxWidth"].as_f64().unwrap_or(1080.0) as f32;
    let blocks = page_spec["blocks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let toc = PageTocRegistry::new();
    let style = crate::theme::live::current();
    let (blocks,split,wide) = style.page(page_spec["id"].as_str().unwrap_or_default(),blocks);
    let max_w = style.layout.column_max_width.map(f32::from).unwrap_or(max_w) * if wide {2.} else {1.};
    let mut cards = Vec::with_capacity(blocks.len());
    for (b_idx, b) in blocks.iter().enumerate() {
        provide_context(toc.for_block(b_idx as u32));
        cards.push(render_block(ctx, b));
    }
    ctx.page_columns.set((0.,0.));
    let mut col = view().flex().flex_col().w_full().gap(px(f32::from(style.layout.gap))).child(configuration_columns(cards, split,Some(ctx)));
    if let Some(page) = page_spec["id"].as_str() {
        provide_context(toc.for_block(blocks.len() as u32));
        col = col.child(render_dynamic_cards_block(ctx, &json!({
            "cardsPath":format!("$code/extensionCards/{page}")
        })));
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
                            .p(px(f32::from(style.layout.page_padding)))
                            .child(col),
                    ),
                ),
        )
        .child(render_page_toc_rail_guided(toc, Some(ctx.guide.clone())))
        .into_element()
}

pub(super) fn settings_navigation(
    c_nav: &StudioCtx,
    sidebar_title: &str,
    guide_area: &str,
    groups: &[Value],
    selected: Memo<String>,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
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
            s.bg(pal::sidebar_active())
                .border_1()
                .border_color(pal::BORDER)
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

    for grp in groups {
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
                let title = it["title"].as_str().unwrap_or(&pid).to_owned();
                let icon = it["icon"].as_str().unwrap_or(&pid).to_owned();
                let err_path = it["errorPath"].as_str().map(str::to_owned);

                let p_sel = pid.clone();
                let is_selected = move || selected.get() == p_sel;
                let is_sel_hov = is_selected.clone();
                let is_sel_ico = is_selected.clone();
                let is_sel_txt = is_selected.clone();

                let select = on_select.clone();
                let target = format!("{guide_area}:{pid}");
                let guide = c_nav.guide.clone();
                let p_c = pid;
                let c_err = c_nav.clone();

                nav_tabs = nav_tabs.child(
                    tab()
                        .selected(is_selected)
                        .app_class("transition-transform duration-150 ease-out active:scale-[0.98]")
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
                                .child(animated_tab_icon(&icon, 13.5, is_sel_ico))
                                .child(
                                    text(title)
                                        .app_class("transition-colors duration-200 ease-out")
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
                        }),
                );
            }
        }
    }

    scroll()
        .w_full()
        .h_full()
        .bg(pal::sidebar_bg())
        .child(nav_tabs)
        .into_element()
}
