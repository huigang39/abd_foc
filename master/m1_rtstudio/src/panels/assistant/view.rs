use super::conversation::{WIDTH, conversation};
use super::*;
use crate::ui::{
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, compact_btn, compact_icon_btn, editable_input, empty_state,
        page_header_bar, page_header_title, sidebar_toggle_btn,
    },
};
use nsh_core::{
    ResizeMode,
    element::{element_ref, image, scroll, set_clipboard_text},
};

pub(super) fn copy(data: String) -> AnyElement {
    copy_with(move || data.clone())
}

pub(super) fn copy_with(source: impl Fn() -> String + 'static) -> AnyElement {
    let source = Rc::new(source);
    let copied = signal(false);
    dynamic(move || {
        let done = copied.get();
        let source = Rc::clone(&source);
        compact_icon_btn(
            if done { "check" } else { "copy" },
            if done { "已复制" } else { "复制" },
            done,
            move || {
                let text = source();
                spawn(async move {
                    if !matches!(
                        set_clipboard_text(text).await,
                        nsh_core::element::ClipboardWrite::Failed
                    ) {
                        copied.set(true);
                        nsh_core::element::timer(std::time::Duration::from_millis(1500)).await;
                        copied.set(false);
                    }
                });
            },
        )
    })
    .into_element()
}
pub(super) fn thumbnail(file: Arc<Attachment>, large: bool) -> AnyElement {
    view()
        .w(px(if large { 156. } else { 76. }))
        .h(px(if large { 96. } else { 56. }))
        .border_1()
        .border_color(pal::BORDER)
        .bg(pal::card_subtle())
        .rounded_md()
        .overflow_hidden()
        .cursor(Cursor::Pointer)
        .child(
            image(file.body.clone())
                .size_full()
                .object_fit(ResizeMode::Contain),
        )
        .on_press(move |_: &PressEvent| media::open(&file.body))
        .into_element()
}

fn pending_images(chat: Chat) -> AnyElement {
    dynamic(move || {
        let files = chat.files.get();
        if !files.iter().any(|f| f.image) || chat.running.get() == Some(Task::Ask) {
            return view().into_element();
        }
        let mut row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full();
        for (i, f) in files.into_iter().enumerate().filter(|(_, f)| f.image) {
            row = row.child(
                view()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap_1()
                    .child(thumbnail(f, false))
                    .child(compact_icon_btn(
                        "close",
                        "移除图片",
                        false,
                        move || chat.remove_file(i),
                    )),
            );
        }
        row.into_element()
    })
    .into_element()
}

fn files(chat: Chat) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .gap_2()
                .child(compact_btn("返回对话", false, move || {
                    chat.tab.set(Tab::Chat)
                })),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .overflow_hidden()
                .child(dynamic(move || {
                    let attached = chat.files.get();
                    if attached.is_empty() {
                        return empty_state("paperclip", "暂无已添加的附件");
                    }
                    let mut list = view().flex().flex_col().w_full();
                    for (i, file) in attached.iter().enumerate() {
                        let name = if file.image {
                            file.name.clone()
                        } else {
                            format!("{} · {} 行", file.name, file.body.lines().count())
                        };
                        list = list.child(
                            view()
                                .flex()
                                .flex_row()
                                .px_3()
                                .py_1()
                                .items_center()
                                .child(
                                    text(name)
                                        .flex_1()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(compact_icon_btn(
                                    "trash",
                                    "移除附件",
                                    false,
                                    move || chat.remove_file(i),
                                )),
                        );
                        if file.image {
                            list = list.child(view().px_3().child(thumbnail(file.clone(), true)));
                        } else {
                            let snippet = file.body.chars().take(18000).collect::<String>();
                            let truncated = snippet.len() != file.body.len();
                            list = list.child(
                                text(snippet)
                                    .px_3()
                                    .w_full()
                                    .text_xs()
                                    .text_color(pal::TEXT_SECONDARY),
                            );
                            if truncated {
                                list = list.child(
                                    text("预览已截断")
                                        .text_xs()
                                        .px_3()
                                        .text_color(pal::TEXT_MUTED),
                                );
                            }
                        }
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.))
                        .child(list)
                        .into_element()
                })),
        )
        .into_element()
}

fn changes(chat: Chat, ctx: StudioCtx, r: Rc<Review>) -> AnyElement {
    let count = r.diff.len();
    let patches = r.clone();
    let blocked = r.problem.is_some() || chat.busy.get();
    let preview_button = if let Ok(Some(style)) = r.edits.design() {
        let on = chat.preview.get().is_some();
        let style = Rc::new(style);
        action_btn(
            if on { "还原预览" } else { "预览界面" },
            None,
            BtnTone::Outline,
            blocked,
            move || {
                chat.preview.set((!on).then(|| style.clone()));
            },
        )
    } else {
        view().into_element()
    };
    let mut box_ = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3p5()
                .py_2()
                .flex_wrap()
                .child(page_header_title("split", "暂存变更"))
                .child(
                    text(format!("{count} 个文件"))
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(review::counts(
                    r.diff.iter().map(|f| f.added).sum(),
                    r.diff.iter().map(|f| f.deleted).sum(),
                ))
                .child(view().flex_1())
                .child({
                    let patch_copied = signal(false);
                    let copy_btn_w = crate::ui::widgets::estimate_compact_btn_width(
                        &["复制补丁", "已复制"],
                        true,
                    );
                    dynamic(move || {
                        let done = patch_copied.get();
                        let patches = patches.clone();
                        crate::ui::widgets::compact_btn_with_icon_fixed(
                            copy_btn_w,
                            if done { "已复制" } else { "复制补丁" },
                            Some(if done { "check" } else { "copy" }),
                            done,
                            move || {
                                let patch = patches
                                    .diff
                                    .iter()
                                    .map(|f| f.patch.as_str())
                                    .collect::<String>();
                                spawn(async move {
                                    if !matches!(
                                        set_clipboard_text(patch).await,
                                        nsh_core::element::ClipboardWrite::Failed
                                    ) {
                                        patch_copied.set(true);
                                        nsh_core::element::timer(std::time::Duration::from_millis(
                                            1500,
                                        ))
                                        .await;
                                        patch_copied.set(false);
                                    }
                                });
                            },
                        )
                    })
                })
                .child(preview_button)
                .child(action_btn(
                    "放弃全部",
                    None,
                    BtnTone::Danger,
                    chat.busy.get(),
                    move || {
                        chat.worker.get_untracked().borrow_mut().sessions = [None, None];
                        chat.preview.set(None);
                        chat.review.set(None);
                        chat.tab.set(Tab::Chat);
                        chat.history.update(|h| {
                            h.push(Message::new(
                                "ABD-FOC",
                                "已放弃暂存修改, 下一次发送将新建会话",
                            ))
                        });
                        chat.archive.save(chat);
                    },
                ))
                .child(action_btn(
                    "应用全部",
                    Some("check"),
                    BtnTone::Primary,
                    blocked,
                    move || chat.apply(&ctx),
                )),
        );
    if let Some(e) = r.problem.as_ref() {
        box_ = box_.child(
            view()
                .mx_2()
                .px_3()
                .py_1p5()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(pal::DANGER_BORDER)
                .bg(pal::DANGER_SOFT)
                .child(icon_svg("triangle-alert", 14.).text_color(pal::DANGER))
                .child(
                    text("检查未通过")
                        .text_xs()
                        .text_color(pal::DANGER)
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text(e.clone())
                        .text_xs()
                        .flex_1()
                        .text_color(pal::TEXT_PRIMARY)
                        .selectable(true),
                ),
        );
    }
    box_.child(review::render(r)).into_element()
}

pub(crate) fn render(ctx: &StudioCtx, _: &Value) -> AnyElement {
    let chat = ctx
        .app_owner
        .run(use_context::<Chat>)
        .expect("assistant bound at startup");
    chat.ensure_preloaded();
    let current = ctx.clone();
    let input_ctx = ctx.clone();
    let drop_ctx = ctx.clone();
    let reviewing =
        computed(move || chat.tab.get() == Tab::Changes && chat.review.with(Option::is_some));
    let show_input = computed(move || !reviewing.get());
    let path_ctx = ctx.clone();
    let stop_ctx = ctx.clone();
    let fast = ctx.link_fast;
    let can_stop = computed(move || {
        fast.with(|s| {
            s["disableAvailable"] == true
                || s["jogActive"] == true
                || (s["connected"] == true && s["rxpdoValues"]["controlword"].as_f64() == Some(15.))
        })
    });
    let bar = page_header_bar()
        .child(sidebar_toggle_btn(ctx, "assistant", "历史对话栏"))
        .child(page_header_title("sparkles", "AI 助手"))
        .child(dynamic(move || {
            let show_dev = chat.dev.get();
            let review = chat.review.get();
            if !show_dev && review.is_none() {
                return view().into_element();
            }
            let c = path_ctx.clone();
            let mut row = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().w(px(1.0)).h(px(14.0)).bg(pal::BORDER));
            if show_dev {
                let path = chat
                    .root
                    .get()
                    .as_deref()
                    .map(display_path)
                    .unwrap_or_else(|| "选择源码库".into());
                row = row.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(compact_icon_btn(
                            "folder",
                            "选择源码库",
                            false,
                            move || chat.pick_root(&c),
                        ))
                        .child(text(path).text_xs().text_color(pal::TEXT_SECONDARY)),
                );
            }
            if let Some(r) = review {
                let change_lbl = format!("查看变更 ({})", r.diff.len());
                let toggle_w = crate::ui::widgets::estimate_compact_btn_width(
                    &["返回对话", &change_lbl],
                    true,
                );
                let btn = if reviewing.get() {
                    crate::ui::widgets::compact_btn_with_icon_fixed(
                        toggle_w,
                        "返回对话",
                        Some("guide-left"),
                        false,
                        move || chat.tab.set(Tab::Chat),
                    )
                } else {
                    crate::ui::widgets::compact_btn_fixed(toggle_w, change_lbl, true, move || {
                        chat.tab.set(Tab::Changes)
                    })
                };
                row = row.child(btn);
            }
            row.into_element()
        }))
        .child(view().flex_1())
        .child(dynamic(move || {
            if !can_stop.get() {
                return view().into_element();
            }
            let c = stop_ctx.clone();
            action_btn(
                "失能",
                Some("power-off"),
                BtnTone::Danger,
                false,
                move || {
                    chat.cancel();
                    c.call_rtlink("device.disable", json!({}), None);
                },
            )
        }))
        .child(dynamic(move || {
            let probing = chat.is_probing() && chat.models.get().is_empty();
            let s = chat.status.get();
            let label = if s.is_empty() && probing {
                "正在检查登录...".to_owned()
            } else {
                s
            };
            let color = if !label.is_empty() && !chat.busy.get() && !probing {
                pal::DANGER
            } else {
                pal::TEXT_MUTED
            };
            text(label)
                .max_w(relative(0.32))
                .truncate()
                .text_color(color)
                .text_xs()
        }))
        .child({
            let auth_btn_w =
                crate::ui::widgets::estimate_compact_btn_width(&["登录", "取消登录"], false);
            dynamic(move || {
                let probing = matches!(chat.running.get(), Some(Task::Probe)) || chat.is_probing();
                if matches!(chat.running.get(), Some(Task::Login)) {
                    return crate::ui::widgets::compact_btn_fixed(
                        auth_btn_w,
                        "取消登录",
                        false,
                        move || chat.cancel(),
                    );
                }
                if chat.models.get().is_empty() {
                    crate::ui::widgets::compact_btn_stateful(
                        Some(auth_btn_w),
                        "登录",
                        None,
                        false,
                        probing,
                        move || chat.launch(Task::Login),
                    )
                } else {
                    crate::ui::widgets::compact_icon_btn_stateful(
                        "refresh",
                        "刷新模型和额度",
                        false,
                        probing,
                        move || chat.launch(Task::Probe),
                    )
                }
            })
        });

    view()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.))
        .min_w(px(0.))
        .overflow_hidden()
        .bg(pal::app_bg())
        .on_file_drop(move |e: &nsh_core::element::FileDropEvent| {
            if show_input.get_untracked() {
                chat.drop_files(&drop_ctx, e);
            }
        })
        .child(bar)
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .min_w(px(0.))
                .overflow_hidden()
                .child(archive::sidebar(ctx, chat))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .h_full()
                        .min_h(px(0.))
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(dynamic(move || {
                            if !chat.archive.problem.get() {
                                return view().into_element();
                            }
                            text("对话未能保存, 请检查本机存储空间和权限")
                                .text_xs()
                                .px_4()
                                .py_1()
                                .text_color(pal::TEXT_SECONDARY)
                                .into_element()
                        }))
                        .child(dynamic(move || match chat.tab.get() {
                            Tab::Chat | Tab::History => conversation(chat),
                            Tab::Files => files(chat),
                            Tab::Changes => {
                                if let Some(r) = chat.review.get() {
                                    changes(chat, current.clone(), r)
                                } else {
                                    conversation(chat)
                                }
                            }
                        }))
                        .child(dynamic(move || {
                            if !show_input.get() {
                                view().into_element()
                            } else {
                                composer(&input_ctx, chat)
                            }
                        })),
                ),
        )
        .into_element()
}

fn composer(ctx: &StudioCtx, chat: Chat) -> AnyElement {
    let files_ctx = ctx.clone();
    let paste_ctx = ctx.clone();
    let field = element_ref();
    let commands = slash::Menu::new(chat, field);
    let submit_ctx = ctx.clone();
    let send_ctx = ctx.clone();
    let input = view()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(WIDTH))
        .rounded(px(14.))
        .border_1()
        .border_color(pal::control_border())
        .bg(pal::card_bg())
        .app_class("shadow-2xs")
        .p_3()
        .gap_2()
        .child(commands.render(ctx.clone()))
        .child(pending_images(chat))
        .child(
            editable_input(chat.draft, field)
                .multiline(true)
                .paste_max_size(data::MAX_PASTE)
                .on_paste(move |e: &nsh_core::PasteEvent| chat.paste(&paste_ctx, e))
                .on_focus(move || commands.focused.set(true))
                .on_blur(move || commands.focused.set(false))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .w_full()
                .h(px(52.))
                .text_sm()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(move || {
                    if let Some(item) = chat.intent.get() {
                        item.placeholder().to_owned()
                    } else if chat.dev.get() {
                        "描述开发需求, 输入 / 选择任务".to_owned()
                    } else {
                        "输入问题, / 选择任务".to_owned()
                    }
                })
                .on_submit(move |s: &str| commands.submit(&submit_ctx, s)),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .w_full()
                .gap_2()
                .child(compact_icon_btn(
                    "paperclip",
                    "添加手册或图片",
                    false,
                    move || chat.pick(&files_ctx),
                ))
                .child(models::picker(chat))
                .child(dynamic(move || {
                    if chat.importing.get() {
                        return text("正在添加附件...")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED)
                            .into_element();
                    }
                    let count = chat.files.get().len();
                    if count == 0 {
                        view().into_element()
                    } else {
                        compact_btn(format!("附件 {count}"), true, move || {
                            chat.tab.set(Tab::Files)
                        })
                    }
                }))
                .child(view().flex_1())
                .child({
                    let send_btn_w = crate::ui::widgets::estimate_action_btn_width(
                        &["发送", "停止回答"],
                        true,
                        false,
                    );
                    dynamic(move || {
                        if chat.asking.get() {
                            crate::ui::widgets::action_btn_fixed(
                                send_btn_w,
                                "停止回答",
                                Some("stop"),
                                BtnTone::Danger,
                                false,
                                move || chat.cancel(),
                            )
                        } else {
                            let send = send_ctx.clone();
                            crate::ui::widgets::action_btn_fixed(
                                send_btn_w,
                                "发送",
                                Some("send"),
                                BtnTone::Primary,
                                chat.busy.get()
                                    || chat.importing.get()
                                    || !chat.draft.with(|s| {
                                        chat.files.with(|files| data::can_send(s, files))
                                    }),
                                move || commands.submit(&send, &chat.draft.get_untracked()),
                            )
                        }
                    })
                }),
        );
    view()
        .flex()
        .flex_col()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .px_3p5()
        .pb_2p5()
        .pt_1()
        .child(input)
        .into_element()
}
