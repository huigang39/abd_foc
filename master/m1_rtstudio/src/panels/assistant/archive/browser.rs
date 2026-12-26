use super::*;
use crate::ui::{
    state::SIDEBAR_RAIL_WIDTH,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, editable_input, page_header_title, sidebar_rail_divider,
        sidebar_rail_tooltip,
    },
};
use nsh_base::{tab, tabs};
use nsh_core::{
    element::{element_ref, scroll, timer},
    geometry::Axis,
};

fn placeholder(info: &'static str) -> AnyElement {
    view()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .min_w(px(0.))
        .min_h(px(0.))
        .px_3()
        .child(text(info).text_xs().text_color(pal::TEXT_MUTED))
        .into_element()
}

fn switch_to(ctx: &StudioCtx, chat: Chat, project: String, item: Entry, switching: Signal<u64>) {
    if chat
        .archive
        .cursor
        .get_untracked()
        .is_some_and(|(active, _)| active == item.id)
    {
        chat.pending_task.set(None);
        chat.tab.set(Tab::Chat);
        return;
    }
    if chat.busy.get_untracked()
        || chat.review.get_untracked().is_some()
        || !chat.files.with_untracked(Vec::is_empty)
    {
        ctx.push_toast(
            "warning",
            "当前对话有未完成的操作或附件",
            "请先处理或清空后再切换历史对话",
        );
        return;
    }
    let seq = switching.get_untracked().wrapping_add(1);
    switching.set(seq);
    let owner = ctx.clone();
    let id = item.id;
    spawn(async move {
        let project_read = project.clone();
        let data = blocking(move || read(&database()?, &project_read, id)).await;
        if switching.get_untracked() != seq {
            return;
        }
        if chat.busy.get_untracked()
            || chat.review.get_untracked().is_some()
            || !chat.files.with_untracked(Vec::is_empty)
            || chat.archive.project.get_untracked() != project
        {
            return;
        }
        match data {
            Ok(Ok(messages)) if !messages.is_empty() => {
                let count = messages.len();
                chat.reset();
                chat.history.set(messages);
                chat.archive.cursor.set(Some((id, count)));
                chat.archive.resuming.set(true);
                chat.pending_task.set(None);
                chat.tab.set(Tab::Chat);
            }
            _ => {
                owner.push_toast("danger", "无法读取该历史对话", "");
            }
        }
    });
}

fn row(
    ctx: StudioCtx,
    chat: Chat,
    project: String,
    item: Entry,
    switching: Signal<u64>,
) -> AnyElement {
    let id = item.id;
    let mode = if item.dev { "开发者" } else { "用户" };
    let label = format!("{} · {mode} · {} 条", item.updated, item.count);
    let active = move || {
        chat.archive
            .cursor
            .get()
            .is_some_and(|(active_id, _)| active_id == id)
    };
    let active_hov = active;
    let active_txt = active;
    tab()
        .selected(active)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.98]")
        .flex()
        .flex_col()
        .items_start()
        .gap_0p5()
        .w_full()
        .px_2p5()
        .py_2()
        .rounded(px(7.))
        .hover(move |s| {
            s.bg(move || {
                if active_hov() {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .cursor(Cursor::Pointer)
        .child(
            text(item.title.clone())
                .app_class("transition-colors duration-200 ease-out")
                .w_full()
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active_txt() {
                        pal::brand_ink()
                    } else {
                        pal::TEXT_PRIMARY
                    }
                }),
        )
        .child(
            text(label)
                .app_class("tabular-nums")
                .text_size(px(11.))
                .text_color(pal::TEXT_FAINT),
        )
        .on_press(move || switch_to(&ctx, chat, project.clone(), item.clone(), switching))
        .into_element()
}

fn rail_row(
    ctx: StudioCtx,
    chat: Chat,
    project: String,
    item: Entry,
    switching: Signal<u64>,
) -> AnyElement {
    let id = item.id;
    let mode = if item.dev { "开发者" } else { "用户" };
    let label = format!("{} · {mode} · {} 条", item.updated, item.count);
    let active = move || {
        chat.archive
            .cursor
            .get()
            .is_some_and(|(active_id, _)| active_id == id)
    };
    let active_hov = active;
    let active_ico = active;
    tab()
        .selected(active)
        .app_class("transition-transform duration-150 ease-out active:scale-[0.92]")
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(36.))
        .rounded(px(8.))
        .hover(move |s| {
            s.bg(move || {
                if active_hov() {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .cursor(Cursor::Pointer)
        .tooltip(sidebar_rail_tooltip(item.title.clone(), Some(label)))
        .on_press(move || switch_to(&ctx, chat, project.clone(), item.clone(), switching))
        .child(icon_svg("file-text", 15.0).text_color(move || {
            if active_ico() {
                pal::brand_ink()
            } else {
                pal::TEXT_SECONDARY
            }
        }))
        .into_element()
}

pub(crate) fn sidebar(ctx: &StudioCtx, chat: Chat) -> AnyElement {
    let c_sw = ctx.clone();
    let c_pad = ctx.clone();
    let c_hdr = ctx.clone();
    let c_srch = ctx.clone();
    let c_list = ctx.clone();
    let c_foot = ctx.clone();
    let c_row = ctx.clone();
    let project = chat.archive.project;
    let term = signal(String::new());
    let page = signal(0usize);
    let more = signal(false);
    let switching = signal(0u64);
    let generation = signal(0u64);
    let results = signal(None::<Result<Vec<Entry>, ()>>);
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
        let seq = generation.get_untracked().wrapping_add(1);
        generation.set(seq);
        spawn(async move {
            if !query.is_empty() {
                timer(Duration::from_millis(150)).await;
                if generation.get_untracked() != seq {
                    return;
                }
            }
            let found =
                blocking(move || search(&database()?, &name, &query, offset, developer)).await;
            if generation.get_untracked() != seq {
                return;
            }
            match found {
                Ok(Ok(mut rows)) => {
                    more.set(rows.len() > PAGE);
                    rows.truncate(PAGE);
                    results.set(Some(Ok(rows)));
                }
                _ => {
                    results.set(Some(Err(())));
                    more.set(false);
                }
            }
        });
    });

    view()
        .flex()
        .flex_col()
        .w(move || {
            if c_sw.is_sidebar_collapsed("assistant") {
                px(SIDEBAR_RAIL_WIDTH)
            } else {
                px(c_sw.responsive().sidebar_width)
            }
        })
        .flex_shrink_0()
        .min_h(px(0.))
        .h_full()
        .gap_2()
        .p(move || {
            px(if c_pad.is_sidebar_collapsed("assistant") {
                6.0
            } else {
                10.0
            })
        })
        .border_r_1()
        .border_color(pal::sidebar_border())
        .bg(pal::sidebar_bg())
        .child(dynamic(move || {
            let collapsed = c_hdr.is_sidebar_collapsed("assistant");
            let new_btn = crate::ui::widgets::compact_icon_btn_stateful(
                "plus",
                "新对话",
                false,
                chat.busy.get(),
                move || chat.new_conversation(),
            );
            if collapsed {
                return view()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .pt_0p5()
                    .gap_1()
                    .child(new_btn)
                    .child(sidebar_rail_divider())
                    .into_element();
            }
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(26.0))
                .px_1()
                .child(page_header_title("clock", "历史对话"))
                .child(new_btn)
                .into_element()
        }))
        .child(dynamic(move || {
            if c_srch.is_sidebar_collapsed("assistant") {
                return view().into_element();
            }
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .h(px(28.))
                .px_2()
                .rounded(px(7.))
                .bg(pal::field_bg())
                .border_1()
                .border_color(pal::FIELD_BORDER)
                .child(icon_svg("search", 12.5).text_color(pal::TEXT_FAINT))
                .child(
                    editable_input(term, element_ref())
                        .flex_1()
                        .min_w(px(0.))
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .bg(AdaptiveColor::TRANSPARENT)
                        .placeholder("搜索问题或回复"),
                )
                .into_element()
        }))
        .child(dynamic(move || {
            let collapsed = c_list.is_sidebar_collapsed("assistant");
            match results.get() {
                None => {
                    if collapsed {
                        view()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .child(
                                icon_svg("loader-circle", 16.0)
                                    .text_color(pal::TEXT_MUTED)
                                    .animate_spin(),
                            )
                            .into_element()
                    } else {
                        placeholder("正在读取...")
                    }
                }
                Some(Err(())) => {
                    if collapsed {
                        view()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .child(icon_svg("triangle-alert", 15.0).text_color(pal::TEXT_FAINT))
                            .into_element()
                    } else {
                        placeholder("无法读取本机对话记录")
                    }
                }
                Some(Ok(rows)) if rows.is_empty() => {
                    if collapsed {
                        view()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .child(icon_svg("clock", 15.0).text_color(pal::TEXT_FAINT))
                            .into_element()
                    } else {
                        placeholder(if term.get().is_empty() {
                            "还没有历史对话"
                        } else {
                            "未找到匹配的对话"
                        })
                    }
                }
                Some(Ok(rows)) => {
                    let proj = project.get_untracked();
                    scroll()
                        .flex_1()
                        .min_h(px(0.))
                        .w_full()
                        .child(
                            tabs()
                                .orientation(Some(Axis::Vertical))
                                .relative()
                                .flex()
                                .flex_col()
                                .w_full()
                                .gap_1()
                                .indicator_class(if collapsed {
                                    "inset-x-0 rounded-[8px] shadow-2xs"
                                } else {
                                    "inset-x-0 rounded-[7px] shadow-2xs"
                                })
                                .indicator_style(|s| {
                                    s.bg(pal::brand_soft())
                                        .border_1()
                                        .border_color(pal::brand_border())
                                })
                                .children(rows.into_iter().map(|e| {
                                    if collapsed {
                                        rail_row(c_row.clone(), chat, proj.clone(), e, switching)
                                    } else {
                                        row(c_row.clone(), chat, proj.clone(), e, switching)
                                    }
                                })),
                        )
                        .into_element()
                }
            }
        }))
        .child(dynamic(move || {
            let index = page.get();
            if (index == 0 && !more.get()) || c_foot.is_sidebar_collapsed("assistant") {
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
                .child(
                    text(format!("第 {} 页", index + 1))
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                )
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
        }))
        .into_element()
}
