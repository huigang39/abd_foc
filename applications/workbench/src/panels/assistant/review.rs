//! Read-only review of staged snapshots. File navigation never changes the apply set.
use super::*;
use nsh_base::{DiffLayout, DiffView, DiffViewApi, button, diff_view};
use nsh_core::{element::scroll, prelude::component_ref};
use rtstudio_ui::{
    theme::{icon_svg, pal},
    widgets::{choice_bar_reactive, compact_btn, dropdown_select},
};

pub(super) fn counts(added: usize, deleted: usize) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .when(added > 0, |v| {
            v.child(
                text(format!("+{added}"))
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::SUCCESS),
            )
        })
        .when(deleted > 0, |v| {
            v.child(
                text(format!("−{deleted}"))
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::DANGER),
            )
        })
        .into_element()
}

fn file_list(files: &[source::FileDiff], selected: Signal<usize>) -> AnyElement {
    let mut items = view().flex().flex_col().w_full().p_1p5().gap_1();
    let mut previous = "";
    for (index, file) in files.iter().enumerate() {
        let (dir, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        if previous != dir {
            previous = dir;
            let mut label = dir.strip_prefix("codebase/firmware/").unwrap_or(dir);
            while label.chars().count() > 30 {
                let Some((_, tail)) = label.split_once('/') else {
                    break;
                };
                label = tail;
            }
            items = items.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .w_full()
                    .child(icon_svg("folder", 13.).text_color(pal::TEXT_MUTED))
                    .child(
                        text(label.to_owned())
                            .text_xs()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_MUTED),
                    ),
            );
        }
        items = items.child(
            button()
                .flex()
                .flex_col()
                .items_start()
                .gap_1()
                .w_full()
                .px_2()
                .py_2()
                .rounded_md()
                .cursor(Cursor::Pointer)
                .border_1()
                .border_color(move || {
                    if selected.get() == index {
                        pal::brand_border()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .bg(move || {
                    if selected.get() == index {
                        pal::brand_soft()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .hover(|s| s.bg(pal::HOVER_SURFACE))
                .on_press(move || selected.set(index))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .items_center()
                        .gap_1p5()
                        .child(
                            icon_svg(if file.created { "plus" } else { "code" }, 14.).text_color(
                                if file.created {
                                    pal::SUCCESS
                                } else {
                                    pal::TEXT_SECONDARY
                                },
                            ),
                        )
                        .child(
                            text(name.to_owned())
                                .min_w(px(0.))
                                .flex_1()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(counts(file.added, file.deleted)),
                ),
        );
    }
    view()
        .flex()
        .flex_col()
        .w(px(254.))
        .flex_shrink_0()
        .h_full()
        .border_1()
        .border_color(pal::BORDER)
        .rounded_lg()
        .overflow_hidden()
        .bg(pal::card_bg())
        .child(
            view()
                .h(px(41.))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(icon_svg("code", 15.).text_color(pal::TEXT_SECONDARY))
                .child(
                    text("变更文件")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(files.len().to_string())
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                ),
        )
        .child(scroll().flex_1().min_h(px(0.)).w_full().child(items))
        .into_element()
}

fn side_title(label: &'static str, sign: char, count: usize, color: AdaptiveColor) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .flex_1()
        .gap_2()
        .items_center()
        .px_3()
        .h_full()
        .child(view().w(px(3.)).h(px(12.)).rounded(px(1.5)).bg(color))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .when(count > 0, |v| {
            v.child(
                text(format!("{sign}{count}"))
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(color),
            )
        })
        .into_element()
}

#[derive(Clone, Copy)]
struct Options {
    index: Signal<usize>,
    wrap: Signal<bool>,
    split: Signal<Option<bool>>,
    width: Signal<f32>,
}

fn comparison(review: &Review, options: Options) -> AnyElement {
    let file = &review.diff[options.index.get()];
    let Some((before, after)) = review.edits.sides(&file.path) else {
        return text("无法读取暂存的文件")
            .text_color(pal::DANGER)
            .into_element();
    };
    let diff = component_ref::<DiffView>();
    let Options {
        wrap, split, width, ..
    } = options;
    let new_file = file.created;
    let paired = computed(move || !new_file && split.get().unwrap_or_else(|| width.get() >= 1100.));
    let mut bar = view()
        .flex()
        .flex_row()
        .items_center()
        .flex_wrap()
        .gap_2()
        .w_full()
        .min_h(px(41.))
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(pal::BORDER)
        .child(icon_svg("code", 15.).text_color(pal::TEXT_SECONDARY))
        .child(
            text(file.path.clone())
                .text_xs()
                .font_family(pal::FONT_MONO)
                .text_color(pal::TEXT_PRIMARY)
                .flex_1()
                .min_w(px(0.))
                .truncate(),
        );
    if new_file {
        bar = bar.child(text("新增文件").text_xs().text_color(pal::SUCCESS));
    } else {
        bar = bar
            .child(compact_btn("上一处", false, move || {
                if let Some(api) = diff.api::<DiffViewApi>() {
                    api.previous_hunk();
                }
            }))
            .child(compact_btn("下一处", false, move || {
                if let Some(api) = diff.api::<DiffViewApi>() {
                    api.next_hunk();
                }
            }))
            .child(choice_bar_reactive(
                move || if paired.get() { "split" } else { "single" }.into(),
                &[("split", "并排"), ("single", "单栏")],
                true,
                false,
                move |value| split.set(Some(value == "split")),
            ));
    }
    let (added, deleted) = (file.added, file.deleted);
    bar = bar.child(dynamic(move || {
        compact_btn("换行", wrap.get(), move || wrap.update(|v| *v = !*v))
    }));
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .h_full()
        .border_1()
        .border_color(pal::BORDER)
        .rounded_lg()
        .overflow_hidden()
        .bg(pal::card_bg())
        .child(bar)
        .child(dynamic(move || {
            if !paired.get() {
                return view().into_element();
            }
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(28.))
                .items_center()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(side_title("修改前", '−', deleted, pal::DANGER))
                .child(view().h_full().w(px(1.)).bg(pal::BORDER))
                .child(side_title("修改后", '+', added, pal::SUCCESS))
                .into_element()
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .child(
                    diff_view()
                        .old_value(SharedString::from(before.to_owned()))
                        .new_value(SharedString::from(after.to_owned()))
                        .language(SharedString::from(file.path.clone()))
                        .layout(move || {
                            if paired.get() {
                                DiffLayout::Split
                            } else {
                                DiffLayout::Unified
                            }
                        })
                        .soft_wrap(move || wrap.get())
                        .line_numbers(true)
                        .context_lines(4u32)
                        .font_size(px(13.))
                        .line_height(px(21.))
                        .component_ref(&diff)
                        .size_full(),
                ),
        )
        .into_element()
}

pub(super) fn render(review: Rc<Review>) -> AnyElement {
    if review.diff.is_empty() {
        return text("暂无变更").text_xs().into_element();
    }
    let index = signal(0usize);
    let width = signal(1200f32);
    let options = Options {
        index,
        width,
        wrap: signal(true),
        split: signal(None),
    };
    let narrow = computed(move || width.get() < 850.);
    view().flex().flex_1().w_full().min_h(px(0.)).p_2().gap_2()
        .on_layout(move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            if bounds.size.width.0 > 0. { width.set(bounds.size.width.0); }
        })
        .child(dynamic(move || {
            let mut body = view().flex().size_full().min_w(px(0.)).min_h(px(0.)).gap_2();
            if narrow.get() {
                let names = review.diff.iter().enumerate().map(|(i,f)| json!({
                    "value":i.to_string(), "label":format!("{}   +{}  −{}", f.path, f.added, f.deleted)
                })).collect::<Vec<_>>();
                let count = names.len();
                body = body.flex_col().child(dynamic(move || dropdown_select(
                    &json!(index.get().to_string()),&names,"变更文件",380.,
                    move |v| {
                        if let Some(i) = v.as_str().and_then(|s|s.parse::<usize>().ok()).filter(|i|*i<count) {index.set(i);}
                    }
                )));
            } else {
                body = body.flex_row().child(file_list(&review.diff, index));
            }
            let r = review.clone();
            body.child(dynamic(move || comparison(&r,options)))
        })).into_element()
}
