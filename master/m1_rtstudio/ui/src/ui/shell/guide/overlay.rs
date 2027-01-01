use super::*;

const CARD_WIDTH: f32 = 322.;
const MARGIN: f32 = 16.;
const GAP: f32 = 36.;

impl Rect {
    pub(super) fn inside(self, width: f32, height: f32) -> bool {
        self.x >= 0.
            && self.y >= 0.
            && self.w > 1.
            && self.h > 1.
            && self.x + self.w <= width
            && self.y + self.h <= height
    }

    fn shade(self, w: f32, h: f32) -> [Rect; 4] {
        let right = self.x + self.w;
        let bottom = self.y + self.h;
        [
            Rect {
                x: 0.,
                y: 0.,
                w,
                h: self.y,
            },
            Rect {
                x: 0.,
                y: bottom,
                w,
                h: h - bottom,
            },
            Rect {
                x: 0.,
                y: self.y,
                w: self.x,
                h: self.h,
            },
            Rect {
                x: right,
                y: self.y,
                w: w - right,
                h: self.h,
            },
        ]
    }

    fn card(self, width: f32, height: f32, card_height: f32) -> Rect {
        let right = self.x + self.w + GAP;
        let left = self.x - GAP - CARD_WIDTH;
        let x = if right + CARD_WIDTH <= width - MARGIN {
            right
        } else {
            left
        };
        let y = self.y + self.h / 2. - card_height / 2.;
        Rect {
            x: x.clamp(MARGIN, (width - CARD_WIDTH - MARGIN).max(MARGIN)),
            y: y.clamp(MARGIN, (height - card_height - MARGIN).max(MARGIN)),
            w: CARD_WIDTH,
            h: card_height,
        }
    }
}

fn shade(bounds: Rect) -> AnyElement {
    view()
        .absolute()
        .left(px(bounds.x))
        .top(px(bounds.y))
        .w(px(bounds.w))
        .h(px(bounds.h))
        .bg(AdaptiveColor::rgb(0x0D1521, 0x030609).opacity(0.48))
        .on_press(|| {})
        .into_element()
}

fn spotlight(target: Rect, card: Rect) -> AnyElement {
    let right = card.x > target.x;
    let x = if right { target.w + 4. } else { -32. };
    view()
        .absolute()
        .left(px(target.x))
        .top(px(target.y))
        .w(px(target.w))
        .h(px(target.h))
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .inset(px(-6.))
                .rounded(px(11.))
                .border_2()
                .border_color(pal::primary().opacity(0.6))
                .animate_pulse(),
        )
        .child(
            view()
                .absolute()
                .inset(px(-2.))
                .rounded(px(8.))
                .border_2()
                .border_color(pal::primary()),
        )
        .child(
            view()
                .absolute()
                .left(px(x))
                .top(px((target.h - 26.) / 2.))
                .size(px(26.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(pal::primary())
                .app_class("shadow-lg")
                .child(
                    icon_svg(if right { "guide-left" } else { "guide-right" }, 16.)
                        .text_color(pal::primary_fg()),
                ),
        )
        .into_element()
}

fn instructions(ctx: &StudioCtx, index: usize, steps: &[Value], missing: bool) -> AnyElement {
    let complete = index >= steps.len();
    let step = steps.get(index).unwrap_or(&Value::Null);
    let title = step["title"].as_str().unwrap_or("已完成新手指引");
    let default_hint = if ctx.developer_mode.get() {
        "你已经走过工程, 构建和运行面板. 以后可以从\"帮助 → 新手指引\"再走一遍."
    } else {
        "你已经熟悉了连接设置和常用运行面板. 以后可以从\"帮助 → 新手指引\"再走一遍."
    };
    let hint = step["hint"].as_str().unwrap_or(default_hint);
    let icon = step["icon"].as_str().unwrap_or("circle-check");
    let action = |label: &'static str, op: &'static str, tone| {
        let owner = ctx.clone();
        action_btn(label, None, tone, false, move || owner.guide_action(op))
    };
    let mut track = view().flex().flex_row().w_full().gap(px(3.));
    for i in 0..steps.len() {
        track = track.child(view().flex_1().h(px(4.)).rounded_full().bg(if i < index {
            pal::brand_ink()
        } else if i == index {
            pal::primary()
        } else {
            pal::TRACK_BG
        }));
    }
    let header = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .size(px(30.))
                .rounded(px(8.))
                .bg(pal::brand_soft())
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg(icon, 17.).text_color(pal::brand_ink())),
        )
        .child(
            text("新手指引")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_SECONDARY),
        )
        .child(view().flex_1())
        .child(
            text(format!(
                "{:02} / {:02}",
                (index + 1).min(steps.len()),
                steps.len()
            ))
            .text_xs()
            .font_family(pal::FONT_MONO)
            .text_color(pal::TEXT_MUTED),
        );
    let buttons = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .w_full()
        .when(!complete, |v| {
            v.child(action("跳过指引", "skip", BtnTone::Ghost))
        })
        .child(view().flex_1())
        .when(index > 0, |v| {
            v.child(action("上一步", "back", BtnTone::Ghost))
        })
        .when(missing && !complete, |v| {
            v.child(action(
                if step["panel"].is_string() {
                    "打开面板"
                } else {
                    "跳过此步"
                },
                "next",
                BtnTone::Primary,
            ))
        })
        .when(complete, |v| {
            v.child(action("完成", "finish", BtnTone::Primary))
        });
    view()
        .w_full()
        .flex()
        .flex_col()
        .gap_2p5()
        .p_3p5()
        .rounded(px(12.))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .app_class("shadow-lg")
        .child(header)
        .child(track)
        .child(
            text(title.to_owned())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        )
        .child(
            text(hint.to_owned())
                .w_full()
                .text_xs()
                .text_color(pal::TEXT_SECONDARY),
        )
        .when(!complete, |v| {
            v.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(icon_svg("guide-click", 17.).text_color(pal::brand_ink()))
                    .child(
                        text(
                            if missing && step["panel"].is_string() {
                                "点击下方按钮打开面板"
                            } else if missing {
                                "可以跳过这一步, 继续体验"
                            } else {
                                step["action"].as_str().unwrap_or("点击高亮区域")
                            }
                            .to_owned(),
                        )
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                    ),
            )
        })
        .child(buttons)
        .into_element()
}

pub(in crate::ui::shell) fn render(ctx: &StudioCtx) -> AnyElement {
    let ctx = ctx.clone();
    ctx.guide.track();
    let size = ctx.guide.viewport;
    let card_height = signal(222_f32);
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let next = (b.size.width.0, b.size.height.0);
                if size.get_untracked() != next {
                    size.set(next);
                }
            },
        )
        .child(dynamic(move || {
            let Some(i) = ctx.guide.step.get() else {
                return view().into_element();
            };
            let doc = ctx.workbench.get();
            let steps = active_steps(&doc, ctx.developer_mode.get());
            if steps.is_empty() {
                return view().into_element();
            }
            let (width, height) = size.get();
            if width <= 0.
                || height <= 0.
                || ctx.show_components.get()
                || ctx.show_updates.get()
                || ctx.pending_unsaved_action.get().is_some()
                || ctx.show_developer_prompt.get()
                || ctx.connection_prompt.get().is_some()
            {
                return view().into_element();
            }
            let h = card_height.get();
            let target = ctx
                .guide
                .focus
                .get()
                .filter(|(idx, _)| *idx == i)
                .map(|(_, b)| b);
            let missing =
                ctx.guide.missing.get() || target.is_some_and(|b| !b.inside(width, height));
            let target = target.filter(|b| b.inside(width, height));
            let mut layer = view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone);
            let card = if let Some(b) = target {
                let card = b.card(width, height, h);
                for pane in b.shade(width, height) {
                    layer = layer.child(shade(pane));
                }
                if steps
                    .get(i)
                    .and_then(|s| s["target"].as_str())
                    .is_some_and(|s| s.starts_with("tab:"))
                {
                    let owner = ctx.clone();
                    layer = layer.child(
                        view()
                            .absolute()
                            .left(px(b.x))
                            .top(px(b.y))
                            .w(px(b.w))
                            .h(px(b.h))
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                if owner.guide.step.get_untracked() == Some(i) {
                                    owner.guide_action("next");
                                }
                            }),
                    );
                }
                layer = layer.child(spotlight(b, card));
                card
            } else {
                layer = layer.child(shade(Rect {
                    x: 0.,
                    y: 0.,
                    w: width,
                    h: height,
                }));
                if !missing && i < steps.len() {
                    return layer.into_element();
                }
                Rect {
                    x: (width - CARD_WIDTH) * 0.5,
                    y: ((height - h) * 0.5).max(MARGIN),
                    w: CARD_WIDTH,
                    h,
                }
            };
            layer
                .child(
                    view()
                        .absolute()
                        .left(px(card.x))
                        .top(px(card.y))
                        .w(px(card.w))
                        .on_layout(
                            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                                if (card_height.get_untracked() - b.size.height.0).abs() > 0.5 {
                                    card_height.set(b.size.height.0);
                                }
                            },
                        )
                        .child(instructions(&ctx, i, &steps, missing)),
                )
                .into_element()
        }))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measured_tab_beyond_the_window_is_not_a_visible_target() {
        let tab = Rect {
            x: 1473.,
            y: 66.,
            w: 88.,
            h: 25.,
        };
        assert!(!tab.inside(1163., 860.));
        assert!(!Rect { x: 1100., ..tab }.inside(1163., 860.));
        assert!(
            Rect {
                x: 760.,
                y: 114.,
                ..tab
            }
            .inside(1163., 860.)
        );
    }

    #[test]
    fn cutout_leaves_exactly_the_target_exposed_and_card_clear_of_it() {
        for (width, height) in [(1020., 660.), (1380., 860.), (1850., 1000.)] {
            for (x, y, w, h) in [
                (12., 66., 30., 30.),
                (68., 126., 168., 29.),
                (width - 173., height - 57., 132., 26.),
                (width / 2., 16., 96., 28.),
            ] {
                let target = Rect { x, y, w, h };
                let size = target
                    .shade(width, height)
                    .iter()
                    .map(|b| b.w * b.h)
                    .sum::<f32>();
                assert_eq!(size, width * height - w * h);
                let card = target.card(width, height, 236.);
                assert!(card.inside(width, height), "{card:?}");
                assert!(card.x >= x + w + GAP || card.x + card.w + GAP <= x);
            }
        }
    }
}
