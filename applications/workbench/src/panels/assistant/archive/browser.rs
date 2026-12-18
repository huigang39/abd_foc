use super::*;
use nsh_base::button;
use nsh_core::element::{element_ref, scroll, timer};
use rtstudio_ui::{
    theme::{icon_svg, pal},
    widgets::{BtnTone, action_btn, compact_btn, editable_input},
};

fn placeholder(info: &'static str) -> AnyElement {
    view()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(text(info).text_sm().text_color(pal::TEXT_MUTED))
        .into_element()
}

fn preview(chat: Chat, project: String, entry: Entry, messages: Rc<Vec<Message>>) -> AnyElement {
    let id = entry.id;
    let count = messages.len();
    let items = messages.clone();
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .bg(pal::card_bg())
                .child(
                    text(entry.title)
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text(format!("{} 条消息", count))
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                )
                .child(dynamic(move || {
                    if chat
                        .archive
                        .cursor
                        .get()
                        .is_some_and(|(active, _)| active == id)
                    {
                        return compact_btn("当前对话", false, move || chat.tab.set(Tab::Chat));
                    }
                    let waiting = chat.busy.get()
                        || chat.review.get().is_some()
                        || !chat.files.with(Vec::is_empty);
                    if waiting {
                        return text("当前对话有未完成的操作或附件")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED)
                            .into_element();
                    }
                    let source = messages.clone();
                    let project = project.clone();
                    let caption = if chat.dev.get() == entry.dev {
                        "继续对话"
                    } else if entry.dev {
                        "以用户模式继续"
                    } else {
                        "以开发者模式继续"
                    };
                    action_btn(caption, None, BtnTone::Primary, false, move || {
                        if chat.busy.get_untracked()
                            || chat.review.get_untracked().is_some()
                            || !chat.files.with_untracked(Vec::is_empty)
                            || chat.archive.project.get_untracked() != project
                        {
                            return;
                        }
                        // Do not transfer the previous model worker, access mode or pending actions.
                        // A mode change creates a separate branch on the first new message.
                        chat.reset();
                        chat.history.set(source.as_ref().clone());
                        chat.archive.cursor.set(Some((id, count)));
                        chat.archive.resuming.set(true);
                    })
                })),
        )
        .child(
            scroll().w_full().flex_1().min_h(px(0.)).child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .items_center()
                    .px_5()
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .max_w(px(conversation::WIDTH))
                            .py_4()
                            .gap_4()
                            .children(
                                items
                                    .iter()
                                    .map(|m| conversation::recorded(m.clone(), vec![])),
                            ),
                    ),
            ),
        )
        .into_element()
}

fn row(item: Entry, selected: Signal<Option<Entry>>) -> AnyElement {
    let id = item.id;
    let mode = if item.dev {
        "开发者模式"
    } else {
        "用户模式"
    };
    let label = format!("{}   ·   {mode}", item.updated);
    let active = move || selected.with(|v| v.as_ref().is_some_and(|v| v.id == id));
    button()
        .flex()
        .flex_col()
        .items_start()
        .gap_1()
        .w_full()
        .px_3()
        .py_2()
        .rounded(px(8.))
        .bg(move || {
            if active() {
                pal::brand_soft()
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .border_1()
        .border_color(move || {
            if active() {
                pal::brand_border()
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|s| s.bg(pal::HOVER_SURFACE))
        .cursor(Cursor::Pointer)
        .child(
            text(item.title.clone())
                .w_full()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        )
        .child(text(label).text_xs().text_color(pal::TEXT_SECONDARY))
        .on_press(move || selected.set(Some(item.clone())))
        .into_element()
}

pub(crate) fn render(chat: Chat) -> AnyElement {
    conversation::install_message_styles();
    let project = chat.archive.project;
    let term = signal(String::new());
    let page = signal(0usize);
    let selected = signal(None::<Entry>);
    let more = signal(false);
    let results = signal(None::<Result<Vec<Entry>, ()>>);
    let transcript = signal(None::<Result<Rc<Vec<Message>>, ()>>);
    effect(move || {
        term.get();
        page.set(0);
    });
    effect(move || {
        let _ = chat.archive.cursor.get();
        let name = project.get();
        let query = term.get();
        let offset = page.get();
        let developer = chat.dev.get();
        spawn(async move {
            if !query.is_empty() {
                timer(Duration::from_millis(150)).await;
            }
            let found =
                blocking(move || search(&database()?, &name, &query, offset, developer)).await;
            match found {
                Ok(Ok(mut rows)) => {
                    more.set(rows.len() > PAGE);
                    rows.truncate(PAGE);
                    let id = selected.get_untracked().map(|row| row.id);
                    let current = rows
                        .iter()
                        .find(|r| Some(r.id) == id)
                        .or_else(|| rows.first())
                        .cloned();
                    selected.set(current);
                    results.set(Some(Ok(rows)));
                }
                _ => {
                    selected.set(None);
                    results.set(Some(Err(())));
                    more.set(false);
                }
            }
        });
    });
    effect(move || {
        let name = project.get();
        let current = selected.get();
        transcript.set(None);
        if let Some(current) = current {
            spawn(async move {
                let data = blocking(move || read(&database()?, &name, current.id)).await;
                transcript.set(Some(match data {
                    Ok(Ok(rows)) if !rows.is_empty() => Ok(Rc::new(rows)),
                    _ => Err(()),
                }));
            });
        }
    });
    let list = view()
        .flex()
        .flex_col()
        .w(px(278.))
        .flex_shrink_0()
        .min_h(px(0.))
        .h_full()
        .gap_2()
        .p_2()
        .border_r_1()
        .border_color(pal::BORDER)
        .bg(pal::card_bg())
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .child(icon_svg("clock", 15.).text_color(pal::brand_ink()))
                .child(text("历史对话").text_sm().font_weight(FontWeight::SEMIBOLD))
                .child(view().flex_1())
                .child(
                    text("当前工程 · 本机")
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .h(px(31.))
                .px_2()
                .rounded(px(7.))
                .border_1()
                .border_color(pal::control_border())
                .child(icon_svg("search", 14.).text_color(pal::TEXT_MUTED))
                .child(
                    editable_input(term, element_ref())
                        .flex_1()
                        .min_w(px(0.))
                        .text_sm()
                        .text_color(pal::TEXT_PRIMARY)
                        .bg(AdaptiveColor::TRANSPARENT)
                        .placeholder("搜索问题或回复"),
                ),
        )
        .child(dynamic(move || match results.get() {
            None => placeholder("正在读取"),
            Some(Err(())) => placeholder("无法读取本机对话记录"),
            Some(Ok(rows)) if rows.is_empty() => placeholder(if term.get().is_empty() {
                "还没有历史对话"
            } else {
                "未找到匹配的对话"
            }),
            Some(Ok(rows)) => scroll()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1()
                        .children(rows.into_iter().map(|e| row(e, selected))),
                )
                .into_element(),
        }))
        .child(dynamic(move || {
            let index = page.get();
            if index == 0 && !more.get() {
                return view().into_element();
            }
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(action_btn(
                    "上一页",
                    None,
                    BtnTone::Outline,
                    index == 0,
                    move || page.update(|p| *p = p.saturating_sub(1)),
                ))
                .child(text(format!("第 {} 页", index + 1)).text_xs())
                .child(action_btn(
                    "下一页",
                    None,
                    BtnTone::Outline,
                    !more.get(),
                    move || {
                        if more.get_untracked() {
                            page.update(|p| *p += 1)
                        }
                    },
                ))
                .into_element()
        }));
    view()
        .flex()
        .flex_row()
        .w_full()
        .flex_1()
        .min_h(px(0.))
        .min_w(px(0.))
        .text_color(pal::TEXT_PRIMARY)
        .child(list)
        .child(dynamic(move || {
            let Some(item) = selected.get() else {
                return placeholder("在左侧选择对话。历史记录保存在本机，仅包含文字和附件名。");
            };
            match transcript.get() {
                Some(Ok(messages)) => preview(chat, project.get(), item, messages),
                Some(Err(())) => placeholder("无法读取这段对话"),
                None => placeholder("正在读取对话"),
            }
        }))
        .into_element()
}
