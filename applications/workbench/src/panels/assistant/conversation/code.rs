//! The same read-only editor for fenced Markdown and local source snapshots.
use super::*;
use nsh_base::{
    EditorSearch, editor,
    text_view::{Block, CodeBlock, Document},
};
use nsh_core::{desktop::WindowPosition, element::desktop};
use rtstudio_ui::widgets::editable_input;

type Files = Rc<Vec<CodeBlock>>;

fn title(block: &CodeBlock, i: usize) -> String {
    if let Some(meta) = block.meta.as_deref().filter(|s| !s.trim().is_empty()) {
        let label = meta
            .strip_prefix("title=")
            .unwrap_or(meta)
            .trim_matches(['"', '\'']);
        return label.chars().take(320).collect();
    }
    format!(
        "{} · {}",
        block.language.as_deref().unwrap_or("代码"),
        i + 1
    )
}

pub(super) fn index(doc: &mut Document) -> Files {
    let mut files = Vec::new();
    let mut heading = None;
    for block in &mut doc.blocks {
        match block {
            Block::Heading { .. } => heading = Some(block.plain_text()),
            Block::CodeBlock(code) => {
                code.id = Some(files.len().to_string());
                if code.meta.is_none()
                    && let Some(name) = heading.take()
                    && let Some(path) = name.split_whitespace().last()
                    && path.rsplit_once('.').is_some_and(|(stem, ext)| {
                        !stem.is_empty() && !ext.is_empty() && ext.len() <= 8
                    })
                {
                    code.meta = Some(path.to_owned());
                }
                files.push(code.clone());
            }
            _ => heading = None,
        }
    }
    Rc::new(files)
}

fn body(block: &CodeBlock, wrap: Signal<bool>, query: Signal<String>, large: bool) -> AnyElement {
    editor()
        .default_value(SharedString::from(block.code.clone()))
        .language(SharedString::from(
            block.language.clone().unwrap_or_default(),
        ))
        .line_numbers(true)
        .read_only(true)
        .soft_wrap(move || wrap.get())
        .search(move || Some(EditorSearch::new(query.get())))
        .font_size(px(if large { 14. } else { 13. }))
        .line_height(px(21.))
        .size_full()
        .into_element()
}

fn open(files: Files, i: usize) {
    let _ = desktop::open_window(
        desktop::window()
            .title("代码查看 · ABD-FOC")
            .default_size(Size::new(px(1050.), px(760.)))
            .default_position(WindowPosition::Center)
            .restore_bounds(false)
            .content(move || panel(files.clone(), i, true)),
    );
}

fn panel(files: Files, index: usize, large: bool) -> AnyElement {
    let selected = signal(index);
    let folded = signal(false);
    let wrap = signal(false);
    let query = signal(String::new());
    let mut outer = view()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .font_family(pal::FONT_UI)
        .text_color(pal::TEXT_PRIMARY)
        .bg(pal::card_bg())
        .when(large, |v| v.h_full())
        .when(!large, |v| {
            v.border_1()
                .border_color(pal::BORDER)
                .rounded_lg()
                .overflow_hidden()
        });
    if files.len() > 1 && (large || files[index].id.is_none()) {
        let mut tabs = view()
            .flex()
            .flex_row()
            .w_full()
            .flex_wrap()
            .gap_1()
            .p_1p5();
        for (i, file) in files.iter().enumerate() {
            let path = title(file, i);
            let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
            tabs = tabs.child(dynamic(move || {
                compact_btn(&name, selected.get() == i, move || {
                    selected.set(i);
                    folded.set(false);
                })
            }));
        }
        outer = outer.child(tabs);
    }
    outer
        .child(dynamic(move || {
            let i = selected.get();
            let block = &files[i];
            let lines = block.code.lines().count().max(1);
            let all = files.clone();
            let mut bar = view()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_1p5()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(title(block, i))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .min_w(px(0.))
                        .flex_1()
                        .truncate(),
                )
                .child(
                    text(format!("{lines} 行"))
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                );
            if large {
                bar = bar.child(
                    view()
                        .w(px(246.))
                        .h(px(28.))
                        .px_2()
                        .rounded_md()
                        .border_1()
                        .border_color(pal::control_border())
                        .bg(pal::card_bg())
                        .child(
                            editable_input(query, element_ref())
                                .w_full()
                                .text_xs()
                                .placeholder("查找内容 · 在代码中按 F3 跳到下一处"),
                        ),
                );
            } else {
                bar = bar
                    .child(dynamic(move || {
                        compact_btn(
                            if folded.get() { "展开" } else { "收起" },
                            false,
                            move || folded.update(|v| *v = !*v),
                        )
                    }))
                    .child(compact_btn("放大", false, move || open(all.clone(), i)));
            }
            bar = bar
                .child(dynamic(move || {
                    compact_btn("换行", wrap.get(), move || wrap.update(|v| *v = !*v))
                }))
                .child(super::super::view::copy(block.code.clone()));
            let active = files.clone();
            view()
                .flex()
                .flex_col()
                .min_h(px(0.))
                .w_full()
                .when(large, |v| v.flex_1())
                .child(bar)
                .child(dynamic(move || {
                    if folded.get() {
                        return view().into_element();
                    }
                    view()
                        .w_full()
                        .min_h(px(0.))
                        .when(large, |v| v.flex_1())
                        .when(!large, |v| v.h(px(12. + 21. * lines.min(15) as f32)))
                        .child(body(&active[i], wrap, query, large))
                        .into_element()
                }))
        }))
        .into_element()
}

pub(super) fn render(files: Files, block: &CodeBlock) -> AnyElement {
    if let Some(i) = block
        .id
        .as_ref()
        .and_then(|id| id.parse::<usize>().ok())
        .filter(|&i| i < files.len())
    {
        panel(files, i, false)
    } else {
        panel(Rc::new(vec![block.clone()]), 0, false)
    }
}

pub(super) fn snapshot(raw: &str) -> AnyElement {
    let blocks = serde_json::from_str::<Vec<CodeBlock>>(raw).unwrap_or_default();
    if blocks.is_empty() {
        return text("无法读取源码快照").into_element();
    }
    panel(Rc::new(blocks), 0, false)
}
