use super::*;

pub(super) fn render_toast_overlay(ctx: &StudioCtx) -> AnyElement {
    let visible_sig = ctx.visible_toasts;
    let contents_sig = ctx.toast_contents;
    let stack_state = ctx.toast_stack_state;
    let c_cancel = ctx.clone();
    let c_each = ctx.clone();

    overlay()
        .pointer_events(PointerEvents::BoxNone)
        .left_0()
        .right_0()
        .bottom_0()
        .px_4()
        .pt_4()
        .pb(px(38.0))
        .flex()
        .flex_col()
        .items_end()
        .child(
            toast_stack()
                .placement(Anchor::BottomRight)
                .state(stack_state)
                .w(px(340.0))
                .on_cancel(move || c_cancel.dismiss_newest_toast())
                .child(each(
                    visible_sig,
                    |(id, _)| *id,
                    move |entry_sig, _| {
                        let c_swipe = c_each.clone();
                        let c_x = c_each.clone();

                        toast()
                            .transition_status(move || entry_sig.get().1)
                            .accessibility_label(move || {
                                let id = entry_sig.get().0;
                                contents_sig.get().get(&id).map(|it| {
                                    if it.detail.is_empty() {
                                        SharedString::from(it.title.clone())
                                    } else {
                                        SharedString::from(format!(
                                            "{}. {}",
                                            it.title,
                                            it.summary()
                                        ))
                                    }
                                })
                            })
                            .swipe_direction(Some(SwipeDirection::Right))
                            .app_class("transition-all duration-200 ease-out shadow-lg")
                            .starting_class("opacity-0 translate-y-4")
                            .ending_class("opacity-0 scale-95")
                            .swiping_class("transition-none")
                            .on_dismiss_request(move || {
                                c_swipe.dismiss_toast(entry_sig.get_untracked().0);
                            })
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .py_3()
                            .px_3p5()
                            .rounded(px(10.0))
                            .bg(pal::RAISED_BG)
                            .border_1()
                            .border_color(pal::control_border())
                            .child(dynamic(move || {
                                let id = entry_sig.get().0;
                                let Some(it) = contents_sig.get().get(&id).cloned() else {
                                    return view().into_element();
                                };
                                let (ic_name, ic_col) = toast_kind_icon_and_color(&it.tone);
                                let is_loading = it.tone == "loading";
                                let c_close = c_x.clone();

                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .gap_3()
                                    .child(
                                        view()
                                            .size(px(18.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(is_loading, |v| v.app_class("animate-spin"))
                                            .child(icon_svg(ic_name, 18.0).text_color(ic_col)),
                                    )
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                text(it.title.clone())
                                                    .w_full()
                                                    .when(it.key.as_deref() != Some(crate::state::REBUILD_NOTICE_KEY), |t| t.truncate())
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_PRIMARY),
                                            )
                                            .when(!it.detail.is_empty(), |v| {
                                                v.child(
                                                    text(it.summary())
                                                        .w_full()
                                                        .truncate()
                                                        .app_class("tabular-nums")
                                                        .text_size(px(12.5))
                                                        .text_color(pal::TEXT_MUTED),
                                                )
                                            })
                                            .when(it.has_details(), |v| {
                                                v.child(detail_button(
                                                    c_x.notification_detail,
                                                    it.clone(),
                                                    None,
                                                ))
                                            })
                                            .when(it.progress.is_some(), |v| {
                                                let pct =
                                                    (it.progress.unwrap_or(0.0).clamp(0.0, 1.0)
                                                        * 100.0)
                                                        as f32;
                                                v.child(
                                                    view()
                                                        .h(px(4.0))
                                                        .mt_1p5()
                                                        .w_full()
                                                        .rounded(px(2.0))
                                                        .overflow_hidden()
                                                        .bg(pal::TRACK_BG)
                                                        .child(
                                                            view()
                                                                .h(px(4.0))
                                                                .w(relative(pct / 100.0))
                                                                .rounded(px(2.0))
                                                                .bg(if it.tone == "success" {
                                                                    pal::SUCCESS
                                                                } else {
                                                                    pal::primary()
                                                                }),
                                                        ),
                                                )
                                            }),
                                    )
                                    .child(
                                        button()
                                            .app_class(
                                                "transition duration-150 ease-out active:scale-90",
                                            )
                                            .size(px(24.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .cursor(Cursor::Pointer)
                                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                                            .on_press(move || c_close.dismiss_toast(id))
                                            .child(
                                                icon_svg("close", 13.5).text_color(pal::TEXT_MUTED),
                                            ),
                                    )
                                    .into_element()
                            }))
                    },
                )),
        )
        .into_element()
}

pub(super) fn detail_button(
    selected: Signal<Option<ToastItem>>,
    item: ToastItem,
    menu: Option<Signal<bool>>,
) -> AnyElement {
    button()
        .flex()
        .flex_row()
        .items_center()
        .self_start()
        .h(px(22.))
        .cursor(Cursor::Pointer)
        .on_press(move || {
            if let Some(open) = menu {
                open.set(false);
            }
            selected.set(Some(item.clone()));
        })
        .child(
            text("查看详情")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::ACCENT_BLUE),
        )
        .into_element()
}

pub(super) fn render_notification_detail(ctx: &StudioCtx) -> AnyElement {
    let selected = ctx.notification_detail;
    dynamic(move || {
        let Some(item) = selected.get() else {
            return view().into_element();
        };
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| selected.set(None),
        );
        let (icon, color) = toast_kind_icon_and_color(&item.tone);
        let payload = Rc::new(format!("{}\n{}", item.title, item.detail));
        let copy_label = signal("复制全文");
        let copy = dynamic(move || {
            let data = Rc::clone(&payload);
            action_btn(
                copy_label.get(),
                Some("copy"),
                BtnTone::Outline,
                false,
                move || {
                    let data = Rc::clone(&data);
                    spawn(async move {
                        let outcome = set_clipboard_text(data.as_ref().clone()).await;
                        copy_label.set(match outcome {
                            nsh_core::element::ClipboardWrite::Failed => "复制失败，重试",
                            _ => "已复制",
                        });
                    });
                },
            )
        });
        overlay()
            .left_0()
            .right_0()
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.4))
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(relative(0.85))
                    .max_w(px(810.))
                    .h(relative(0.72))
                    .max_h(px(590.))
                    .min_h(px(0.))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(icon_svg(icon, 18.).text_color(color))
                            .child(
                                text(item.title)
                                    .flex_1()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(copy)
                            .child(action_btn(
                                "关闭",
                                Some("close"),
                                BtnTone::Outline,
                                false,
                                move || selected.set(None),
                            )),
                    )
                    .child(
                        scroll()
                            .flex_1()
                            .w_full()
                            .min_h(px(0.))
                            .rounded_md()
                            .bg(pal::card_subtle())
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(
                                view().p_3().w_full().child(
                                    text(item.detail)
                                        .w_full()
                                        .font_family(pal::FONT_MONO)
                                        .text_size(px(13.))
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                            ),
                    ),
            )
            .into_element()
    })
    .into_element()
}
