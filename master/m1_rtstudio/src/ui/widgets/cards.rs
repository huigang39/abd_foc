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
        .relative()
        .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(140.0))
        .px_3()
        .py_2()
        .rounded(px(10.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::BORDER)
        .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
        .overflow_hidden()
        .gap_1()
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .app_class(
                    "transition-opacity duration-200 ease-out opacity-50 group-hover:opacity-100",
                )
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(2.0))
                .bg(pal::brand_ink()),
        )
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
    section_card_reactive(move || t.clone(), header_right, body, move || card_enabled)
}

pub fn section_card_reactive(
    title: impl Fn() -> String + Clone + 'static,
    header_right: Option<AnyElement>,
    body: AnyElement,
    card_enabled: impl Fn() -> bool + Clone + 'static,
) -> AnyElement {
    section_card_with_toc(title, None, None, header_right, body, card_enabled)
}

pub fn section_card_with_toc(
    title: impl Fn() -> String + Clone + 'static,
    toc_group: Option<String>,
    toc_title_override: Option<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
    card_enabled: impl Fn() -> bool + Clone + 'static,
) -> AnyElement {
    let initial_title = title();
    let mut highlight = None;

    let en_bg = card_enabled.clone();
    let en_bd = card_enabled.clone();
    let en_hov_bd = card_enabled.clone();
    let en_hov_bg = card_enabled.clone();
    let en_hdr_bg = card_enabled.clone();
    let en_txt = card_enabled.clone();
    let en_body_op = card_enabled.clone();
    let en_body_pe = card_enabled;

    let mut card = view()
        .relative()
        .app_class(crate::ui::theme::CARD_HOVER_CLASS)
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(12.0))
        .bg(move || {
            if en_bg() {
                pal::card_bg()
            } else {
                pal::MUTED_BG
            }
        })
        .border_1()
        .overflow_hidden()
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .app_class(
                    "opacity-0 group-hover:opacity-100 transition-opacity duration-200 ease-out",
                )
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(2.0))
                .bg(pal::brand_ink()),
        );

    let toc_group = toc_group.filter(|s| !s.trim().is_empty());
    let toc_title_override = toc_title_override.filter(|s| !s.trim().is_empty());
    if (!initial_title.trim().is_empty() || toc_title_override.is_some())
        && let Some(reg) = use_context::<PageTocRegistry>()
    {
        let entry_id = reg.alloc_id();
        highlight = Some(reg.highlight(entry_id));
        let blk_ord = reg.block_order;
        let depth = if toc_group.is_some() { 1 } else { 0 };
        let card_ref = element_ref();
        let toc_title = title.clone();
        let reg_layout = reg.clone();
        let reg_clean = reg;
        cleanup(move || {
            reg_clean.unregister(entry_id);
        });
        card = card.element_ref(&card_ref).on_layout(
            move |_: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let label = toc_title_override.clone().unwrap_or_else(&toc_title);
                reg_layout.register_entry(
                    entry_id,
                    blk_ord,
                    0,
                    depth,
                    toc_group.clone(),
                    label,
                    card_ref,
                );
            },
        );
    }

    card = card
        .border_color(move || {
            let border = if en_bd() {
                pal::control_border()
            } else {
                pal::BORDER
            };
            highlight.map_or(border, |h| h.tint(border, pal::primary_border(), 1.))
        })
        .hover(move |h| {
            h.border_color(move || {
                if en_hov_bd() {
                    pal::brand_border()
                } else {
                    pal::BORDER_STRONG
                }
            })
            .bg(move || {
                if en_hov_bg() {
                    pal::CARD_HOVER_BG
                } else {
                    pal::MUTED_BG
                }
            })
        });

    if !initial_title.is_empty() || header_right.is_some() {
        let mut hdr = view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .when(header_right.is_some(), |h| h.min_h(px(44.0)))
            .gap_3()
            .px_3p5()
            .py_2()
            .bg(move || {
                let background = if en_hdr_bg() {
                    pal::card_bg()
                } else {
                    pal::MUTED_BG
                };
                highlight.map_or(background, |h| h.tint(background, pal::primary(), 0.42))
            })
            .border_b_1()
            .border_color(pal::BORDER);
        if !initial_title.is_empty() {
            hdr = hdr.child(
                text(title)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || {
                        if en_txt() {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_MUTED
                        }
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

    let body_wrap = view()
        .app_class("transition-opacity duration-150 ease-out")
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .opacity(move || if en_body_op() { 1.0_f32 } else { 0.46_f32 })
        .pointer_events(move || {
            if en_body_pe() {
                PointerEvents::Auto
            } else {
                PointerEvents::None
            }
        })
        .child(body);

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

fn empty_state_badge(icon: &str, badge_px: f32, icon_px: f32, warning: bool) -> AnyElement {
    let spin = icon == "loader-circle" && !nsh_core::element::reduce_motion();
    let (bg, border, fg) = if warning {
        (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING)
    } else if icon == "loader-circle" {
        (pal::card_subtle(), pal::BORDER, pal::TEXT_MUTED)
    } else {
        (pal::card_subtle(), pal::BORDER, pal::TEXT_FAINT)
    };
    view()
        .size(px(badge_px))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .child(
            icon_svg(icon, icon_px)
                .when(spin, |svg| svg.animate_spin())
                .text_color(fg),
        )
        .into_element()
}

pub fn empty_state(icon: &str, title: impl Into<String>) -> AnyElement {
    empty_state_inner(icon, title.into(), None, false, None)
}

pub fn empty_state_warning(icon: &str, title: impl Into<String>) -> AnyElement {
    empty_state_inner(icon, title.into(), None, true, None)
}

pub fn empty_state_with_hint(
    icon: &str,
    title: impl Into<String>,
    hint: impl Into<String>,
) -> AnyElement {
    empty_state_inner(icon, title.into(), Some(hint.into()), false, None)
}

pub fn empty_state_with_action(
    icon: &str,
    title: impl Into<String>,
    hint: Option<&str>,
    warning: bool,
    action: AnyElement,
) -> AnyElement {
    empty_state_inner(
        icon,
        title.into(),
        hint.map(str::to_owned),
        warning,
        Some(action),
    )
}

pub fn empty_state_compact(icon: &str, title: impl Into<String>) -> AnyElement {
    empty_state_compact_inner(icon, title.into(), false)
}

pub fn empty_state_compact_warning(icon: &str, title: impl Into<String>) -> AnyElement {
    empty_state_compact_inner(icon, title.into(), true)
}

fn empty_state_compact_inner(icon: &str, title: String, warning: bool) -> AnyElement {
    view()
        .app_class("transition duration-200 ease-out starting:opacity-0")
        .flex()
        .flex_col()
        .w_full()
        .items_center()
        .justify_center()
        .px_3()
        .py_4()
        .gap_1p5()
        .child(empty_state_badge(icon, 30.0, 15.0, warning))
        .child(text(title).text_xs().text_color(pal::TEXT_MUTED))
        .into_element()
}

pub fn empty_state_overlay(icon: &str, title: impl Into<String>) -> AnyElement {
    view()
        .pointer_events(PointerEvents::None)
        .app_class("transition duration-200 ease-out starting:opacity-0 starting:scale-95")
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px_4()
        .gap_2()
        .child(empty_state_badge(icon, 40.0, 20.0, false))
        .child(
            text(title.into())
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

fn empty_state_inner(
    icon: &str,
    title: String,
    hint: Option<String>,
    warning: bool,
    action: Option<AnyElement>,
) -> AnyElement {
    let hint = hint.filter(|s| !s.trim().is_empty());
    view()
        .app_class("transition duration-200 ease-out starting:opacity-0 starting:scale-95")
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .px_4()
        .py_8()
        .gap_2()
        .child(empty_state_badge(icon, 40.0, 20.0, warning))
        .child(
            text(title)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .when_some(hint, |v, note| {
            v.child(text(note).text_xs().text_color(pal::TEXT_MUTED))
        })
        .when_some(action, |v, act| v.child(act))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct EmptyStateDemoProps {}

    #[test]
    fn empty_state_centers_horizontally_and_vertically_inside_dynamic_pane() {
        #[component]
        fn EmptyStateDemo(_props: EmptyStateDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            view()
                .flex()
                .flex_col()
                .flex_1()
                .size_full()
                .child(dynamic(move || {
                    empty_state("layers", "当前工作区未发现设备型号")
                }))
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1000.0), px(600.0)));
        core.mount_root(&Root::new::<EmptyStateDemo>(EmptyStateDemoProps::default));
        let commit = core.commit().unwrap();
        let mut measured = Vec::new();
        for item in &commit.items {
            if let MountItem::Create { id, .. } = item
                && let Some(bounds) = core.measure(*id)
            {
                measured.push((
                    *id,
                    bounds.page.x.0,
                    bounds.page.y.0,
                    bounds.frame.size.width.0,
                    bounds.frame.size.height.0,
                ));
            }
        }
        let leaf_centers: Vec<(f32, f32)> = measured
            .iter()
            .filter(|(_, _, _, w, h)| *w > 1.0 && *w < 900.0 && *h > 1.0 && *h < 500.0)
            .map(|(_, x, y, w, h)| (x + w * 0.5, y + h * 0.5))
            .collect();
        assert!(!leaf_centers.is_empty(), "measured: {measured:?}");
        for (cx, cy) in &leaf_centers {
            assert!(
                (*cx - 500.0).abs() < 4.0,
                "expected horizontal center ~500, got {cx}; measured={measured:?}"
            );
            assert!(
                (*cy - 300.0).abs() < 40.0,
                "expected vertical center ~300, got {cy}; measured={measured:?}"
            );
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct KpiRowDemoProps {}

    #[test]
    fn kpi_tile_aligns_values_when_sibling_lacks_subtitle() {
        #[component]
        fn KpiRowDemo(_props: KpiRowDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2p5()
                .child(kpi_tile(
                    "执行器",
                    "NEO_75H",
                    "",
                    Some("减速比 101:1 · 额定/峰值 40 / 120 N·m".into()),
                ))
                .child(kpi_tile(
                    "编码器",
                    "弓望",
                    "",
                    Some("电机轴 17 bit · 输出轴 19 bit".into()),
                ))
                .child(kpi_tile("力矩传感器", "无", "", None))
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(720.0), px(200.0)));
        core.mount_root(&Root::new::<KpiRowDemo>(KpiRowDemoProps::default));
        let commit = core.commit().unwrap();
        let text_y = |needle: &str| {
            commit
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text.as_str() == needle => {
                        core.measure(*id).map(|b| b.page.y.0)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text node {needle:?}"))
        };

        let actuator_val_y = text_y("NEO_75H");
        let encoder_val_y = text_y("弓望");
        let torque_val_y = text_y("无");
        assert!(
            (encoder_val_y - torque_val_y).abs() < 0.5,
            "expected '无' ({torque_val_y}) to align vertically with '弓望' ({encoder_val_y})"
        );
        assert!(
            (actuator_val_y - encoder_val_y).abs() < 0.5,
            "expected '弓望' ({encoder_val_y}) to align vertically with 'NEO_75H' ({actuator_val_y})"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct EmptyStateVariantsProps {}

    #[test]
    fn empty_state_variants_share_badge_geometry_and_alignment() {
        #[component]
        fn EmptyStateVariantsDemo(
            _props: EmptyStateVariantsProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            view()
                .flex()
                .flex_row()
                .size_full()
                .child(
                    view()
                        .flex()
                        .flex_1()
                        .h_full()
                        .child(empty_state("database", "当前连接不支持设备备份")),
                )
                .child(
                    view()
                        .flex()
                        .flex_1()
                        .h_full()
                        .child(empty_state("sdo", "当前连接不支持在线调参")),
                )
                .child(
                    view()
                        .flex()
                        .flex_1()
                        .h_full()
                        .child(empty_state_warning("triangle-alert", "读取 SDO 失败")),
                )
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(400.0)));
        core.mount_root(&Root::new::<EmptyStateVariantsDemo>(
            EmptyStateVariantsProps::default,
        ));
        let commit = core.commit().unwrap();
        let badges: Vec<(f32, f32)> = commit
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create { id, .. } => core.measure(*id).and_then(|b| {
                    let s = b.frame.size;
                    ((s.width.0 - 40.0).abs() < 0.5 && (s.height.0 - 40.0).abs() < 0.5)
                        .then_some((b.page.x.0 + s.width.0 * 0.5, b.page.y.0))
                }),
                _ => None,
            })
            .collect();
        assert_eq!(
            badges.len(),
            3,
            "expected three 40px badges, got {badges:?}"
        );
        assert!((badges[0].0 - 200.0).abs() < 2.0);
        assert!((badges[1].0 - 600.0).abs() < 2.0);
        assert!((badges[2].0 - 1000.0).abs() < 2.0);
        assert!((badges[0].1 - badges[1].1).abs() < 0.5);
        assert!((badges[1].1 - badges[2].1).abs() < 0.5);
    }
}
