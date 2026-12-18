use super::*;
mod code;
use nsh_base::text_view::{
    CodeBlock, Image, MarkdownOptions, TextView, TextViewCodeAction, TextViewImageContext,
    TextViewLinkPressEvent, TextViewMenuItem, TextViewPart as Part, TextViewParts, text_view,
};
use nsh_core::element::{InContext, ScrollEvent, element_ref, scroll};
use rtstudio_ui::{
    theme::{icon_svg, pal},
    widgets::compact_btn,
};

pub(super) const WIDTH: f32 = 1040.;

fn markdown_options(streaming: bool) -> MarkdownOptions {
    MarkdownOptions {
        streaming,
        math: true,
        // The transcript may contain source or arbitrary model output.
        // Images always use the restricted renderer below.
        html: false,
        images: true,
        preserve_line_breaks: true,
        ..Default::default()
    }
}

fn rich_text(source: impl Fn() -> String + 'static, streaming: bool) -> AnyElement {
    let options = markdown_options(streaming);
    let renderer = text_view()
        .options(options.clone())
        .render_image(
            |InContext(pic, _): &InContext<Image, TextViewImageContext>| {
                media::picture(&pic.src, &pic.alt)
            },
        )
        .on_image_press(|pic: &Image| media::open(&pic.src))
        .selectable(true)
        .code_block_actions(vec![TextViewCodeAction::new("copy").with_label("复制代码")])
        .context_menu(vec![
            TextViewMenuItem::new(TextViewMenuItem::COPY).with_label("复制"),
            TextViewMenuItem::new(TextViewMenuItem::COPY_LINK).with_label("复制链接"),
        ])
        .on_link_press(|e: &TextViewLinkPressEvent| {
            let url = e.url.to_string();
            if url.starts_with("https://") || url.starts_with("http://") {
                spawn(async move {
                    let _ = open_url(url).await;
                });
            }
        });
    if streaming {
        renderer
            .markdown(move || Some(SharedString::from(source())))
            .into_element()
    } else {
        let mut doc = TextView::parse(source(), Some(options), None);
        let group = code::index(&mut doc);
        renderer
            .document(doc)
            .render_code_block(move |block: &CodeBlock| code::render(group.clone(), block))
            .into_element()
    }
}

fn message(who: &str, body: AnyElement, copy: AnyElement, wide: bool) -> AnyElement {
    let mine = who == "我";
    let warning = who == "提示";
    let (bg, border) = if mine {
        (pal::brand_soft(), pal::brand_border())
    } else if warning {
        (pal::DANGER_SOFT, pal::DANGER_BORDER)
    } else {
        (pal::card_bg(), pal::BORDER)
    };
    let bubble = view()
        .flex()
        .flex_col()
        .gap_1p5()
        .min_w(px(0.))
        .max_w(relative(if mine { 0.8 } else { 0.94 }))
        .when(wide, |v| v.w_full())
        .rounded(px(14.))
        .when(mine, |v| v.rounded_tr(px(4.)))
        .when(!mine, |v| v.rounded_tl(px(4.)))
        .px_4()
        .py_3()
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!mine, |v| {
            v.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .when(who == "Codex", |v| {
                        v.child(icon_svg("sparkles", 15.).text_color(pal::brand_ink()))
                    })
                    .child(
                        text(who.to_owned())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if warning {
                                pal::DANGER
                            } else {
                                pal::brand_ink()
                            }),
                    ),
            )
        })
        .child(body);
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_start()
        .gap_1p5()
        .when(mine, |v| v.flex_row_reverse())
        .child(bubble)
        .child(view().pt_1().flex_shrink_0().child(copy))
        .into_element()
}

pub(super) fn recorded(msg: Message, images: Vec<Arc<Attachment>>) -> AnyElement {
    let Message { who, body, task } = msg;
    let who = who.as_str();
    if who == "源码" || who == "图片" {
        let content = if who == "源码" {
            code::snapshot(&body)
        } else {
            view()
                .w_full()
                .cursor(Cursor::Pointer)
                .child(media::picture(&body, "图片"))
                .on_press(move |_: &PressEvent| media::open(&body))
                .into_element()
        };
        return message(who, content, view().into_element(), true);
    }
    let wide = body.contains("```") || body.contains("~~~") || body.contains("![");
    let copy = super::view::copy(body.clone());
    let content = match who {
        "Codex" | "我" => rich_text(move || body.clone(), false),
        _ => text(body)
            .text_sm()
            .text_color(pal::TEXT_PRIMARY)
            .selectable(true)
            .into_element(),
    };
    let content = if images.is_empty() && task.is_none() {
        content
    } else {
        view()
            .flex()
            .flex_col()
            .gap_2()
            .min_w(px(0.))
            .when_some(task, |v, label| {
                v.child(
                    view().flex().flex_row().child(
                        text(label)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::primary_fg())
                            .px_2()
                            .py(px(2.))
                            .rounded(px(5.))
                            .bg(pal::primary()),
                    ),
                )
            })
            .when(!images.is_empty(), |v| {
                v.child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .children(images.into_iter().map(|f| super::view::thumbnail(f, true))),
                )
            })
            .child(content)
            .into_element()
    };
    message(who, content, copy, wide)
}

fn welcome(chat: Chat) -> AnyElement {
    let dev = chat.dev.get();
    let intent = chat.intent.get();
    let (tip, examples) = if dev {
        (
            "可操作上位机，也可附上手册适配源码。消息和按需读取的资料会发送给云端 Codex。",
            [
                (
                    "适配驱动",
                    "根据附件手册适配传感器驱动，同步更新选型和配置界面。",
                ),
                (
                    "新增平台",
                    "分析移植到新 MCU 所需的启动文件、外设和构建配置。",
                ),
                (
                    "新增算法",
                    "帮我新增一个控制算法，并将它的可调项放入配置页面。",
                ),
            ],
        )
    } else {
        (
            "可以直接操作上位机。消息和按需读取的数据会发送给云端 Codex，设备操作逐次确认。",
            [
                ("打开示波器", "帮我打开示波器，显示最近 5 秒并开启频谱。"),
                ("历史录波", "查看历史录波"),
                (
                    "排查故障",
                    "请查看最近的设备日志，找出第一条异常并给出排查步骤。",
                ),
            ],
        )
    };
    view()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .w_full()
        .gap_3()
        .px_4()
        .child(
            view()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded(px(15.))
                .bg(pal::brand_soft())
                .child(icon_svg("sparkles", 26.).text_color(pal::brand_ink())),
        )
        .child(
            text(if let Some(item) = intent {
                item.name()
            } else if dev {
                "想为工程添加什么功能？"
            } else {
                "有什么想一起分析的？"
            })
            .text_size(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_PRIMARY),
        )
        .child(text(tip).text_sm().text_color(pal::TEXT_SECONDARY))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap_2()
                .pt_2()
                .children(examples.into_iter().filter(move |_| intent.is_none()).map(
                    move |(label, question)| {
                        compact_btn(label, false, move || {
                            chat.draft.update(|s| {
                                if !s.is_empty() {
                                    s.push('\n');
                                }
                                s.push_str(question);
                            });
                        })
                    },
                )),
        )
        .into_element()
}

pub(super) fn install_message_styles() {
    provide_context(
        TextViewParts::new()
            .part(Part::Root, |s| {
                s.min_w(px(0.))
                    .text_size(px(14.))
                    .line_height(px(23.))
                    .text_color(pal::TEXT_PRIMARY)
                    .gap(px(9.))
            })
            .part(Part::Heading, |s| {
                s.text_size(px(16.)).line_height(px(24.)).mt(px(4.))
            })
            .part(Part::Heading1, |s| {
                s.text_size(px(20.)).line_height(px(30.))
            })
            .part(Part::Heading2, |s| {
                s.text_size(px(18.)).line_height(px(26.))
            })
            .part(Part::TableHead, |s| s.bg(pal::card_subtle()))
            .part(Part::CodeBlock, |s| {
                s.rounded(px(8.)).bg(pal::card_subtle())
            })
            .part(Part::Link, |s| s.text_color(pal::ACCENT_BLUE)),
    );
}

pub(super) fn conversation(chat: Chat) -> AnyElement {
    install_message_styles();
    let empty = computed(move || chat.history.with(Vec::is_empty));
    dynamic(move || {
        if empty.get() {
            return welcome(chat);
        }
        let anchor = element_ref();
        let end = anchor.clone();
        let latest = anchor.clone();
        let follow = signal(true);
        let has_stream = computed(move || chat.stream.with(|s| !s.is_empty()));
        effect(move || {
            let sent = chat
                .history
                .with(|h| h.last().is_some_and(|m| m.who == "我"));
            if sent {
                follow.set(true);
            }
        });
        effect(move || {
            chat.history.with(|_| ());
            chat.stream.with(|_| ());
            if follow.get_untracked() {
                let end = end.clone();
                let _ = set_timeout(Duration::from_millis(20), move || {
                    if follow.get_untracked() {
                        end.scroll_to_end(false);
                    }
                });
            }
        });
        let messages = view()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(WIDTH))
            .gap_4()
            .py_4()
            .child(dynamic(move || {
                let sent = chat.sent_images.get();
                view().flex().flex_col().w_full().gap_4().children(
                    chat.history.get().into_iter().enumerate().map(|(i, msg)| {
                        let images = sent
                            .iter()
                            .filter(|(row, _)| *row == i)
                            .map(|(_, file)| file.clone())
                            .collect();
                        recorded(msg, images)
                    }),
                )
            }))
            .child(dynamic(move || {
                if !has_stream.get() {
                    return view().into_element();
                }
                // Keep one TextView mounted so its incremental parser can reuse settled blocks.
                message(
                    "Codex",
                    rich_text(move || chat.stream.get(), true),
                    super::view::copy_with(move || chat.stream.get_untracked()),
                    true,
                )
            }));
        view()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .child(
                scroll()
                    .element_ref(&anchor)
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .on_scroll(move |e: &ScrollEvent| {
                        follow.set(e.content_size.height <= e.offset.y + e.size.height + px(36.));
                    })
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .w_full()
                            .px_5()
                            .child(messages),
                    ),
            )
            .child(dynamic(move || {
                if follow.get() {
                    return view().into_element();
                }
                let latest = latest.clone();
                view()
                    .absolute()
                    .right(px(20.))
                    .bottom(px(10.))
                    .child(compact_btn("回到最新", false, move || {
                        follow.set(true);
                        latest.scroll_to_end(false);
                    }))
                    .into_element()
            }))
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_base::text_view::{Block, Inline, TextView};
    use nsh_core::{ApproxTextEngine, Core, MountItem, ViewKind, element::Root};

    const SAMPLE: &str = r#"### 连接设置

使用 **J-Link**，检查 $I_q$ 与 \(\omega_m\)。

- 目标芯片
- 时钟

| 设置项 | 操作 |
| --- | --- |
| 调试器 | J-Link |

$$
T_e = \frac{3}{2}p\psi_f I_q
$$

\[
\omega = \frac{2\pi n}{60}
\]

~~~c
float iq = 0;
~~~
"#;

    #[test]
    fn markdown_and_tex_are_structured_during_and_after_streaming() {
        for streaming in [true, false] {
            let doc = TextView::parse(SAMPLE.into(), Some(markdown_options(streaming)), None);
            assert!(matches!(doc.blocks[0], Block::Heading { level: 3, .. }));
            let Block::Paragraph { content, .. } = &doc.blocks[1] else {
                panic!()
            };
            assert!(content.iter().any(|i| matches!(i, Inline::Strong { .. })));
            assert_eq!(
                content
                    .iter()
                    .filter(|i| matches!(i, Inline::Math { .. }))
                    .count(),
                2
            );
            assert!(doc.blocks.iter().any(|b| matches!(b, Block::List { .. })));
            assert!(doc.blocks.iter().any(|b| matches!(b, Block::Table(_))));
            assert!(doc.blocks.iter().any(|b| matches!(b, Block::CodeBlock(_))));
            assert_eq!(
                doc.blocks
                    .iter()
                    .filter(|b| matches!(b, Block::Math { .. }))
                    .count(),
                2
            );
        }
    }

    #[test]
    fn code_tabs_use_nearby_file_headings_and_keep_the_original_text() {
        let mut doc = TextView::parse(
            "### 1. 坤维 `kw.c`\n\n~~~c\n  int a;\n~~~\n\n~~~c title=\"ld.c\"\nint b;\n~~~".into(),
            Some(markdown_options(false)),
            None,
        );
        let files = code::index(&mut doc);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].meta.as_deref(), Some("kw.c"));
        assert_eq!(files[0].code, "  int a;");
        assert_eq!(files[1].id.as_deref(), Some("1"));
        assert_eq!(files[1].meta.as_deref(), Some("title=\"ld.c\""));
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ChatSampleProps {}
    #[component]
    fn ChatSample(_props: ChatSampleProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .flex()
            .flex_col()
            .w_full()
            .child(recorded(Message::new("我", "怎么连接关节？"), vec![]))
            .child(recorded(Message::new("Codex", SAMPLE), vec![]))
    }

    #[test]
    fn formulas_mount_as_graphics_in_chat_bubbles() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(940.), px(1100.)));
        let root = Root::new::<ChatSample>(ChatSampleProps::default);
        core.mount_root(&root);
        let frame = core.commit().unwrap();
        let canvases = frame
            .items
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    MountItem::Create {
                        kind: ViewKind::Canvas,
                        ..
                    }
                )
            })
            .count();
        assert!(canvases >= 4, "{canvases} math canvases");
        assert!(frame.items.iter().any(|item| matches!(item,
            MountItem::Text { text, .. } if text.text.as_str().contains("连接设置"))));
        assert!(!frame.items.iter().any(|item| matches!(item,
            MountItem::Text { text, .. } if text.text.as_str().contains(r"\frac"))));
    }
}
