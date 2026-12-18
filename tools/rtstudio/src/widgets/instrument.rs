use super::*;

pub fn instrument_panel(
    render: impl Fn() -> (AnyElement, AnyElement) + 'static,
) -> AnyElement {
    const MIN_WIDTH: f32 = 620.;
    let narrow = signal(false);
    view()
        .size_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .bg(pal::app_bg())
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let next = b.size.width.0 < MIN_WIDTH;
                if narrow.get_untracked() != next {
                    narrow.set(next);
                }
            },
        )
        .child(dynamic(move || {
            let (visual, controls) = render();
            let row = view()
                .flex()
                .flex_row()
                .h_full()
                .gap_2p5()
                .p_2p5()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .rounded_lg()
                        .border_1()
                        .border_color(pal::BORDER)
                        .bg(pal::card_bg())
                        .overflow_hidden()
                        .child(visual),
                )
                .child(
                    scroll()
                        .h_full()
                        .w(relative(0.34))
                        .min_w(px(308.))
                        .max_w(px(386.))
                        .flex_shrink_0()
                        .child(controls),
                );
            if narrow.get() {
                scroll()
                    .horizontal()
                    .size_full()
                    .child(row.w(px(MIN_WIDTH)))
                    .into_element()
            } else {
                row.w_full().into_element()
            }
        }))
        .into_element()
}
