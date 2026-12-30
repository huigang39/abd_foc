use super::*;

pub(super) fn render_nav_matrix_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();

    for col_spec in &cols {
        let col_title = col_spec["title"].as_str().unwrap_or("").to_owned();
        let mut col = view()
            .app_class(crate::ui::theme::CARD_HOVER_CLASS)
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(200.0))
            .p_3()
            .gap_1p5()
            .rounded_lg()
            .bg(pal::card_subtle())
            .border_1()
            .border_color(pal::BORDER)
            .hover(|h| h.border_color(pal::brand_border()))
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
                        .app_class(crate::ui::theme::BTN_HOVER_CLASS)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .cursor(Cursor::Pointer)
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::BORDER)
                        .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::brand_border()))
                        .on_press(move || {
                            c_nav.navigate_page(ws_opt.as_deref(), &page);
                        })
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    icon_svg(icon, 13.0)
                                        .app_class("transition-transform ease-spring-[540,30] group-hover:scale-110")
                                        .text_color(pal::TEXT_MUTED),
                                )
                                .child(text(title).text_xs().text_color(pal::TEXT_PRIMARY)),
                        )
                        .child(
                            icon_svg("chevron-right", 12.0)
                                .app_class("transition-transform ease-spring-[520,32] group-hover:translate-x-[2px]")
                                .text_color(pal::TEXT_FAINT),
                        ),
                );
            }
        }
        grid = grid.child(col);
    }
    grid.into_element()
}

pub(super) fn render_validation_list_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let issues_path = block["issuesPath"].as_str().unwrap_or("").to_owned();
    let passed_txt = block["passedText"]
        .as_str()
        .unwrap_or("检查通过")
        .to_owned();
    let c = ctx.clone();

    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            validation_issues(&c, dc.rows(&issues_path), &passed_txt)
        })
    })
    .into_element()
}

fn validation_issues(ctx: &StudioCtx, issues: &[Value], passed_txt: &str) -> AnyElement {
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
                text(passed_txt.to_owned())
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
        let c_go = ctx.clone();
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
                .child(text(msg).flex_1().text_xs().text_color(if sev == "error" {
                    pal::DANGER
                } else {
                    pal::WARNING
                }))
                .child(action_btn(
                    "前往",
                    None,
                    BtnTone::Outline,
                    false,
                    move || {
                        c_go.navigate_page(None, &page);
                    },
                )),
        );
    }
    col.into_element()
}

pub(super) fn render_usage_meters_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let path = block["itemsPath"].as_str().unwrap_or_default().to_owned();
    let empty = block["emptyText"].as_str().unwrap_or("暂无数据").to_owned();
    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            render_usage_meters(dc.resolve_ref(&path), &empty)
        })
    })
    .into_element()
}

pub(super) fn render_proportion_bar_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let plan_path = block["planPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            render_proportion_bar(dc.resolve_ref(&plan_path))
        })
    })
    .into_element()
}
