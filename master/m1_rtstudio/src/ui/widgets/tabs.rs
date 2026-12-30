use super::*;

#[derive(Clone)]
pub(crate) struct Segment {
    value: String,
    label: String,
    icon: Option<String>,
    disabled: bool,
    dot: Option<Rc<dyn Fn() -> bool>>,
}

impl Segment {
    pub(crate) fn new(value: &str, label: &str, icon: Option<&str>, disabled: bool) -> Self {
        Self {
            value: value.to_owned(),
            label: label.to_owned(),
            icon: icon.map(str::to_owned),
            disabled,
            dot: None,
        }
    }

    pub(crate) fn with_dot(mut self, dot: impl Fn() -> bool + 'static) -> Self {
        self.dot = Some(Rc::new(dot));
        self
    }

    fn text_width(&self) -> f32 {
        self.label
            .chars()
            .map(|c| if c.is_ascii() { 7.5 } else { 12.0 })
            .sum::<f32>()
            .ceil()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Icons,
    Text,
    Scroll,
}

#[derive(Clone, Copy)]
struct TabWidths {
    text: f32,
    icons: f32,
}

impl TabWidths {
    fn measure(items: &[Segment]) -> Self {
        let mut text = 6.0 + items.len().saturating_sub(1) as f32;
        let mut extra = 0.0;
        for item in items {
            text += item.text_width() + 8.0;
            if item.dot.is_some() {
                text += 10.0;
            }
            if item.icon.is_some() {
                extra += if items.len() >= 5 { 16.0 } else { 17.0 };
            }
        }
        Self {
            text,
            icons: text + extra,
        }
    }

    fn fit(self, available: f32) -> Fit {
        if available >= self.icons {
            Fit::Icons
        } else if available >= self.text {
            Fit::Text
        } else {
            Fit::Scroll
        }
    }
}

pub fn tabs_bar_reactive(
    current: impl Fn() -> String + Clone + 'static,
    options: &[(&str, &str)],
    compact: bool,
    fill: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let items = options
        .iter()
        .map(|(value, label)| Segment::new(value, label, crate::ui::theme::tab_icon(value), false))
        .collect();
    segment_tabs(current, items, compact, fill, false, on_select)
}

pub fn choice_bar_reactive(
    current: impl Fn() -> String + Clone + 'static,
    options: &[(&str, &str)],
    compact: bool,
    fill: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let items = options
        .iter()
        .map(|(value, label)| Segment::new(value, label, None, false))
        .collect();
    segment_tabs(current, items, compact, fill, true, on_select)
}

pub(crate) fn segment_tabs(
    current: impl Fn() -> String + Clone + 'static,
    mut items: Vec<Segment>,
    compact: bool,
    fill: bool,
    choice: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    if choice {
        for item in &mut items {
            item.icon = None;
        }
    }
    let track_radius = if choice { 8.0 } else { 99.0 };
    let thumb_radius = if choice { 6.0 } else { 99.0 };
    let height = if compact && !fill { 26.0 } else { 30.0 };
    let widths = TabWidths::measure(&items);
    let render = move |fit: Fit| {
        let dense = items.len() >= 5;
        let pad = if fill {
            4.0
        } else if compact {
            9.0
        } else {
            10.0
        };
        let mut strip = tabs()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .h(px(height))
            .flex_shrink_0()
            .p(px(3.0))
            .gap(px(1.0))
            .rounded(px(track_radius))
            .bg(pal::tab_track())
            .when(fill && fit != Fit::Scroll, |s| s.w_full())
            .indicator_class(crate::ui::theme::TAB_PILL_INDICATOR_CLASS)
            .indicator_style(move |s| {
                s.bg(pal::brand_soft())
                    .border_1()
                    .border_color(pal::brand_border())
                    .rounded(px(thumb_radius))
            });
        for item in &items {
            let cur = current.clone();
            let value = item.value.clone();
            let selected = move || cur() == value;
            let check = selected.clone();
            let hover = selected.clone();
            let color = move || {
                if check() {
                    pal::brand_ink()
                } else {
                    pal::TEXT_SECONDARY
                }
            };
            let cb = on_select.clone();
            let pick = item.value.clone();
            let mut button = tab()
                .relative()
                .selected(selected)
                .disabled(item.disabled)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .h_full()
                .gap(px(if dense { 3.0 } else { 4.0 }))
                .px(px(pad))
                .rounded(px(thumb_radius))
                .flex_shrink_0()
                .when(fill, |s| s.flex_grow(1.0))
                .when(item.disabled, |s| s.opacity(0.5))
                .when(!item.disabled, |s| {
                    s.app_class(crate::ui::theme::TAB_ITEM_CLASS)
                        .cursor(Cursor::Pointer)
                        .hover(|h| {
                            h.bg(move || {
                                if hover() {
                                    pal::HOVER_CLEAR
                                } else {
                                    pal::HOVER_WHISPER
                                }
                            })
                        })
                        .active(|a| a.opacity(0.84))
                })
                .on_press(move || cb(pick.clone()));
            if fit == Fit::Icons
                && let Some(icon) = &item.icon
            {
                button = button.child(
                    icon_svg(icon, 13.0)
                        .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                        .text_color(color.clone())
                        .flex_shrink_0(),
                );
            }
            button = button.child(
                text(item.label.clone())
                    .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                    .text_size(px(12.0))
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color.clone()),
            );
            if let Some(dot) = &item.dot {
                let dot_show = Rc::clone(dot);
                let dot_color = color;
                let dot_right = if choice { 5.0 } else { 7.5 };
                let dot_top = if choice { 4.0 } else { 5.5 };
                button = button.child(
                    view()
                        .pointer_events(PointerEvents::None)
                        .app_class("transition-opacity duration-150 ease-out")
                        .absolute()
                        .top(px(dot_top))
                        .right(px(dot_right))
                        .size(px(5.5))
                        .rounded_full()
                        .bg(dot_color)
                        .opacity(move || if dot_show() { 1.0_f32 } else { 0.0_f32 }),
                );
            }
            strip = strip.child(button);
        }
        if fit == Fit::Scroll {
            scroll()
                .horizontal()
                .w_full()
                .h(px(height))
                .child(strip)
                .into_element()
        } else {
            strip.into_element()
        }
    };
    if !fill {
        return render(Fit::Icons);
    }
    let fit = signal(Fit::Icons);
    view()
        .w_full()
        .min_w(px(0.0))
        .h(px(height))
        .flex_shrink_0()
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let next = widths.fit(bounds.size.width.0);
                if fit.get_untracked() != next {
                    fit.set(next);
                }
            },
        )
        .child(dynamic(move || render(fit.get())))
        .into_element()
}

pub fn underline_tabs_bar_reactive(
    current: impl Fn() -> String + Clone + 'static,
    options: &[(&str, &str)],
    fill: bool,
    on_select: impl Fn(String) + Clone + 'static,
) -> AnyElement {
    let mut strip = tabs()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .pt(px(2.0))
        .when(fill, |s| s.w_full())
        .indicator_class(crate::ui::theme::TAB_UNDERLINE_INDICATOR_CLASS)
        .indicator_style(|s| s.bg(pal::brand_ink()));

    for (val, lbl) in options {
        let v_sel = (*val).to_owned();
        let v_hov = v_sel.clone();
        let v_txt = v_sel.clone();
        let v_press = v_sel.clone();
        let cur_sel = current.clone();
        let cur_hov = current.clone();
        let cur_txt = current.clone();
        let cb = on_select.clone();

        strip = strip.child(
            tab()
                .selected(move || cur_sel() == v_sel)
                .app_class(crate::ui::theme::TAB_ITEM_CLASS)
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .when(fill, |s| s.flex_1().min_w(px(0.0)).overflow_hidden())
                .h(px(28.0))
                .px(px(10.0))
                .mb(px(4.0))
                .rounded(px(7.0))
                .cursor(Cursor::Pointer)
                .hover(|h| {
                    h.bg(move || {
                        if cur_hov() == v_hov {
                            pal::HOVER_CLEAR
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .active(|a| a.opacity(0.70))
                .on_press(move || cb(v_press.clone()))
                .child(
                    text((*lbl).to_owned())
                        .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                        .text_xs()
                        .whitespace_nowrap()
                        .when(fill, |t| t.min_w(px(0.0)).truncate())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if cur_txt() == v_txt {
                                pal::TEXT_PRIMARY
                            } else {
                                pal::TEXT_MUTED
                            }
                        }),
                ),
        );
    }

    view()
        .relative()
        .when(fill, |v| v.w_full())
        .when(!fill, |v| v.flex_shrink_0())
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(1.0))
                .bg(pal::BORDER),
        )
        .child(strip)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_keep_full_labels_in_narrow_panels() {
        let items = [
            ("all", "全部"),
            ("manual", "手动值"),
            ("waveform", "波形图"),
            ("follow", "跟随显示"),
            ("micro", "细节"),
            ("std", "标准"),
        ]
        .map(|(id, label)| Segment::new(id, label, crate::ui::theme::tab_icon(id), false));
        assert!(items.iter().all(|v| v.icon.is_some()));
        let widths = TabWidths::measure(&items);
        assert!(widths.fit(355.0) == Fit::Icons);
        assert!(widths.fit(290.0) == Fit::Text);
        assert!(widths.fit(192.0) == Fit::Scroll);
    }
}
