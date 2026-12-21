use super::*;

pub fn page_header_bar() -> View {
    view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .content_center()
        .justify_between()
        .w_full()
        .min_h(px(40.0))
        .px_3p5()
        .py_1()
        .gap_2()
        .flex_shrink_0()
        .bg(pal::card_bg())
        .border_b_1()
        .border_color(pal::BORDER)
}

pub fn page_header_title(icon: &str, title: impl Into<String>) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .child(icon_svg(icon, 15.0).text_color(pal::TEXT_PRIMARY))
        .child(
            text(title.into())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

pub fn kpi_tile(
    label: impl Into<String>,
    value: impl Into<String>,
    unit: impl Into<String>,
    sub: Option<String>,
) -> AnyElement {
    let lbl = label.into();
    let val = value.into();
    let u = unit.into();
    let sub = sub.filter(|s| !s.is_empty());
    view()
        .flex()
        .flex_col()
        .justify_between()
        .flex_1()
        .min_w(px(140.0))
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .gap_1()
        .child(
            text(lbl)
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
                .items_baseline()
                .min_w(px(0.0))
                .w_full()
                .gap_1()
                .child(
                    text(val)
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
        .when_some(sub, |card, note| {
            card.child(
                text(note)
                    .min_w(px(0.0))
                    .text_xs()
                    .line_height(px(16.0))
                    .text_color(pal::TEXT_MUTED),
            )
        })
        .into_element()
}

pub fn section_card(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
) -> AnyElement {
    section_card_stateful(title, subtitle, header_right, body, true)
}

pub fn section_card_stateful(
    title: impl Into<String>,
    _subtitle: impl Into<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
    card_enabled: bool,
) -> AnyElement {
    let t = title.into();
    let background = if card_enabled {
        pal::card_bg()
    } else {
        pal::MUTED_BG
    };
    let border = if card_enabled {
        pal::control_border()
    } else {
        pal::BORDER
    };
    let mut highlight = None;

    let mut card = view()
        .app_class("shadow-2xs transition duration-150 ease-out")
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(12.0))
        .bg(background)
        .border_1()
        .overflow_hidden();

    if !t.trim().is_empty()
        && let Some(reg) = use_context::<PageTocRegistry>()
    {
        let entry_id = reg.alloc_id();
        highlight = Some(reg.highlight(entry_id));
        let blk_ord = reg.block_order;
        let card_ref = element_ref();
        let toc_title = t.clone();
        let reg_layout = reg.clone();
        let reg_clean = reg;
        cleanup(move || {
            reg_clean.unregister(entry_id);
        });
        card = card.element_ref(&card_ref).on_layout(
            move |_: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                reg_layout.register_mounted(entry_id, blk_ord, toc_title.clone(), card_ref);
            },
        );
    }

    card = card.border_color(move || {
        highlight.map_or(border, |h| h.tint(border, pal::primary_border(), 1.))
    });

    if !t.is_empty() || header_right.is_some() {
        let mut hdr = view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3p5()
            .py_2()
            .bg(move || highlight.map_or(background, |h| h.tint(background, pal::primary(), 0.42)))
            .border_b_1()
            .border_color(pal::BORDER);
        if !t.is_empty() {
            hdr = hdr.child(
                text(t)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if card_enabled {
                        pal::TEXT_PRIMARY
                    } else {
                        pal::TEXT_MUTED
                    }),
            );
        } else {
            hdr = hdr.child(view());
        }
        if let Some(r) = header_right {
            hdr = hdr.child(r);
        }
        card = card.child(hdr);
    }

    let mut body_wrap = view()
        .app_class("transition-opacity duration-150 ease-out")
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .child(body);
    if !card_enabled {
        body_wrap = body_wrap
            .opacity(0.46_f32)
            .pointer_events(PointerEvents::None);
    }

    card.child(body_wrap).into_element()
}

pub fn field_cell(
    label: impl Into<String>,
    _hint: impl Into<String>,
    error: Option<String>,
    control: AnyElement,
) -> AnyElement {
    let lbl = label.into();

    let mut col = view().flex().flex_col().gap_1().min_w(px(170.0)).flex_1();
    if !lbl.is_empty() {
        col = col.child(
            text(lbl)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        );
    }
    col = col.child(control);
    if let Some(err) = error.filter(|s| !s.is_empty()) {
        col = col.child(text(err).text_xs().text_color(pal::DANGER));
    }
    col.into_element()
}
