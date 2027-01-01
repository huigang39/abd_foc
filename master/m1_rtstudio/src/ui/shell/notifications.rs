use super::*;
use std::time::Instant;

pub fn notification_copy_text(item: &ToastItem) -> String {
    let trimmed = item.detail.trim();
    if trimmed.is_empty() {
        item.title.clone()
    } else {
        format!("{}\n{trimmed}", item.title)
    }
}

pub(super) fn copy_notification_item(item: &ToastItem, copied_id: Signal<Option<u64>>) {
    let id = item.id;
    let data = notification_copy_text(item);
    if data.trim().is_empty() {
        return;
    }
    spawn(async move {
        use nsh_core::element::ClipboardWrite;
        for attempt in 0..3 {
            if attempt != 0 {
                nsh_core::element::timer(Duration::from_millis(60)).await;
            }
            if !matches!(
                set_clipboard_text(data.clone()).await,
                ClipboardWrite::Failed
            ) {
                let _ = copied_id.try_set(Some(id));
                nsh_core::element::timer(Duration::from_millis(1400)).await;
                if copied_id.get_untracked() == Some(id) {
                    let _ = copied_id.try_set(None);
                }
                return;
            }
        }
    });
}

pub(super) fn render_toast_overlay(ctx: &StudioCtx) -> AnyElement {
    let visible_sig = ctx.visible_toasts;
    let contents_sig = ctx.toast_contents;
    let stack_state = ctx.toast_stack_state;
    let copied_id: Signal<Option<u64>> = signal(None);
    let last_click: Rc<RefCell<Option<(u64, Instant)>>> = Rc::new(RefCell::new(None));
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
                        let click_track = Rc::clone(&last_click);

                        toast()
                            .transition_status(move || entry_sig.get().1)
                            .accessibility_label(move || {
                                let id = entry_sig.get().0;
                                contents_sig.get().get(&id).map(|it| {
                                    if it.detail.is_empty() {
                                        SharedString::from(it.title.clone())
                                    } else {
                                        let head = it.title.trim_end_matches('.');
                                        SharedString::from(format!("{head}. {}", it.summary()))
                                    }
                                })
                            })
                            .swipe_direction(Some(SwipeDirection::Right))
                            .app_class("transition-all ease-spring-[500,34] shadow-xl")
                            .starting_class("opacity-0 translate-y-4 scale-95")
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
                                let is_copied = copied_id.get() == Some(id);
                                let c_close = c_x.clone();
                                let it_copy = it.clone();
                                let click_ref = Rc::clone(&click_track);

                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .gap_2p5()
                                    .when(!is_loading, |v| {
                                        v.cursor(Cursor::Pointer).on_press(move |e: &PressEvent| {
                                            let now = Instant::now();
                                            let double = {
                                                let prev = click_ref.borrow();
                                                let same = prev.as_ref().is_none_or(|(i, _)| *i == id);
                                                (e.clicks >= 2 && same)
                                                    || prev.as_ref().is_some_and(|(i, at)| {
                                                        *i == id
                                                            && now.duration_since(*at)
                                                                <= Duration::from_millis(400)
                                                    })
                                            };
                                            if double {
                                                *click_ref.borrow_mut() = None;
                                                copy_notification_item(&it_copy, copied_id);
                                            } else {
                                                *click_ref.borrow_mut() = Some((id, now));
                                            }
                                        })
                                    })
                                    .child(
                                        view()
                                            .w(px(3.0))
                                            .self_stretch()
                                            .min_h(px(20.0))
                                            .rounded_full()
                                            .flex_shrink_0()
                                            .bg(ic_col.opacity(0.75)),
                                    )
                                    .child(
                                        view()
                                            .size(px(18.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(
                                                is_loading && !nsh_core::element::reduce_motion(),
                                                |v| v.app_class("animate-spin"),
                                            )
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
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .w_full()
                                                    .child(
                                                        text(it.title.clone())
                                                            .flex_1()
                                                            .min_w(px(0.0))
                                                            .when(
                                                                it.key.as_deref()
                                                                    != Some(
                                                                        crate::ui::state::REBUILD_NOTICE_KEY,
                                                                    ),
                                                                |t| t.truncate(),
                                                            )
                                                            .text_size(px(13.5))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(pal::TEXT_PRIMARY),
                                                    )
                                                    .when(is_copied, |hdr| {
                                                        hdr.child(
                                                            text("已复制")
                                                                .text_size(px(11.0))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .flex_shrink_0()
                                                                .text_color(pal::SUCCESS),
                                                        )
                                                    }),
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
                                            .child(render_capture_or_detail_actions(
                                                &c_x, &it, None,
                                            ))
                                            .when(it.progress.is_some(), |v| {
                                                let pct =
                                                    it.progress.unwrap_or(0.0).clamp(0.0, 1.0)
                                                        * 100.0;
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
                                                                .app_class(
                                                                    "transition-all duration-200 ease-out",
                                                                )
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

pub(super) fn render_capture_or_detail_actions(
    ctx: &StudioCtx,
    item: &ToastItem,
    menu: Option<Signal<bool>>,
) -> AnyElement {
    let capture_id = capture::capture_id_from_key(item.key.as_deref());
    let file_path = existing_file_path(&item.detail);
    let show_detail = item.has_details();

    if let Some(cid) = capture_id {
        let c_act = ctx.clone();
        let detail_item = item.clone();
        return dynamic(move || {
            let Some(pending) = capture::pending_capture(&c_act, cid) else {
                let mut row = view().flex().flex_row().items_center().gap_2p5();
                if let Some(path) = file_path.clone() {
                    row = row.child(reveal_file_button(path));
                }
                if show_detail {
                    row = row.child(detail_button(
                        c_act.notification_detail,
                        detail_item.clone(),
                        menu,
                    ));
                }
                return row.into_element();
            };

            let mut row = view().flex().flex_row().items_center().gap_2().mt_1();
            if let Some(archived) = pending.archived_path.clone() {
                row = row.child(reveal_file_button(archived.clone()));
                let open_label = if pending.is_video { "播放" } else { "查看" };
                row = row.child(open_file_button(open_label, archived));
            } else {
                if pending.target.is_some() {
                    let c_confirm = c_act.clone();
                    row = row.child(
                        button()
                            .app_class("transition duration-150 ease-out active:scale-95")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .h(px(22.0))
                            .px_2()
                            .rounded(px(5.5))
                            .bg(pal::primary())
                            .border_1()
                            .border_color(pal::primary_border())
                            .cursor(Cursor::Pointer)
                            .hover(|h| h.bg(pal::primary_hover()))
                            .on_press(move || capture::confirm_archive(&c_confirm, cid))
                            .child(
                                text("存入数据库")
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::primary_fg()),
                            ),
                    );
                }
                let open_label = if pending.is_video { "播放" } else { "查看" };
                row = row.child(open_file_button(open_label, pending.staged_path.clone()));
            }
            row.into_element()
        })
        .into_element();
    }

    if !show_detail && file_path.is_none() {
        return view().into_element();
    }

    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .when_some(file_path, |r, path| r.child(reveal_file_button(path)))
        .when(show_detail, |r| {
            r.child(detail_button(ctx.notification_detail, item.clone(), menu))
        })
        .into_element()
}

fn open_file_button(label: &'static str, path: PathBuf) -> AnyElement {
    button()
        .flex()
        .flex_row()
        .items_center()
        .self_start()
        .h(px(22.))
        .cursor(Cursor::Pointer)
        .on_press(move || capture::open_file(&path))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

fn existing_file_path(detail: &str) -> Option<PathBuf> {
    let trimmed = detail.trim();
    if trimmed.is_empty() || trimmed.contains(['\n', '\r']) {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_file().then_some(path)
}

fn reveal_file_button(path: PathBuf) -> AnyElement {
    button()
        .flex()
        .flex_row()
        .items_center()
        .self_start()
        .h(px(22.))
        .cursor(Cursor::Pointer)
        .on_press(move || capture::reveal_file(&path))
        .child(
            text("打开目录")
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
        let copy_btn_w =
            estimate_action_btn_width(&["复制全文", "已复制", "复制失败"], true, false);
        let copy = dynamic(move || {
            let data = Rc::clone(&payload);
            action_btn_fixed(
                copy_btn_w,
                copy_label.get(),
                Some("copy"),
                BtnTone::Outline,
                false,
                move || {
                    let data = Rc::clone(&data);
                    spawn(async move {
                        let outcome = set_clipboard_text(data.as_ref().clone()).await;
                        copy_label.set(match outcome {
                            nsh_core::element::ClipboardWrite::Failed => "复制失败",
                            _ => "已复制",
                        });
                    });
                },
            )
        });
        let reveal_path = existing_file_path(&item.detail);
        overlay()
            .app_class(crate::ui::theme::MODAL_BACKDROP_CLASS)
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
                    .app_class(crate::ui::theme::MODAL_CARD_CLASS)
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
                            .when_some(reveal_path, |r, path| {
                                r.child(action_btn(
                                    "打开目录",
                                    Some("folder"),
                                    BtnTone::Outline,
                                    false,
                                    move || capture::reveal_file(&path),
                                ))
                            })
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
