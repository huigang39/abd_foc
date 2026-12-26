use super::*;

pub(super) fn pendulum_view(
    ctx: &StudioCtx,
    frame: Memo<Pendulum>,
    connected: bool,
    compensating: bool,
) -> AnyElement {
    let size = signal((360.0_f32, 360.0_f32));
    let paints = ctx.paint_counter("pendulum");
    let fast = ctx.link_fast;
    let caption = computed(move || {
        let f = frame.get();
        if !connected {
            "未连接".to_owned()
        } else if f.angle_rad.is_none() {
            "等待位置反馈".to_owned()
        } else {
            f.axis.to_owned()
        }
    });
    let metric = |name: &'static str, value: String| {
        view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap_1()
            .child(text(name).text_xs().text_color(pal::TEXT_MUTED))
            .child(
                text(value)
                    .app_class("tabular-nums")
                    .font_family(pal::FONT_MONO)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_PRIMARY),
            )
    };
    view()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .px_3p5()
                .py_2()
                .gap_1()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text("单摆姿态")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(dynamic(move || {
                    text(caption.get())
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                })),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .on_layout(
                    move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let next = (bounds.size.width.0.round(), bounds.size.height.0.round());
                        if size.get_untracked() != next {
                            size.set(next);
                        }
                    },
                )
                .child(
                    canvas(move || {
                        let (w, h) = size.get();
                        paints.set(paints.get().wrapping_add(1));
                        paint_pendulum(w, h, frame.get().angle_rad, dark())
                    })
                    .size_full(),
                ),
        )
        .child(dynamic(move || {
            let f = frame.get();
            let angle = f
                .angle_rad
                .map(|x| format!("{:.1} deg", (x.to_degrees() * 10.).round() / 10. + 0.))
                .unwrap_or_else(|| "-".into());
            let velocity = f
                .velocity_rad_s
                .map(|x| format!("{:.3} rad/s", (x * 1000.).round() / 1000. + 0.))
                .unwrap_or_else(|| "-".into());
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .px_3p5()
                .py_2p5()
                .bg(pal::card_subtle())
                .border_t_1()
                .border_color(pal::BORDER)
                .child(metric("摆角", angle))
                .child(metric("角速度", velocity))
                .into_element()
        }))
        .child(dynamic(move || {
            let active = compensating && connected;
            let reading = if active {
                let link = fast.get();
                let g = &link["gravity"];
                g["currentEffort"]
                    .as_f64()
                    .map(|v| format!("{v:+.3} {}", g["effortUnit"].as_str().unwrap_or("")))
                    .unwrap_or_else(|| "-".into())
            } else {
                "-".into()
            };
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(32.0))
                .px_3p5()
                .border_t_1()
                .border_color(pal::BORDER)
                .bg(if active {
                    pal::SUCCESS_SOFT
                } else {
                    pal::card_subtle()
                })
                .child(text("实时补偿输出").text_xs().text_color(if active {
                    pal::SUCCESS
                } else {
                    pal::TEXT_FAINT
                }))
                .child(
                    text(reading)
                        .app_class("tabular-nums")
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active {
                            pal::SUCCESS
                        } else {
                            pal::TEXT_FAINT
                        }),
                )
                .into_element()
        }))
        .into_element()
}
