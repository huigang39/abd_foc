use super::*;

pub(super) fn render_waveform_preview_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let shape_path = block["shapePath"]
        .as_str()
        .unwrap_or("$link/excitation/shape")
        .to_owned();
    let amp_path = block["amplitudePath"]
        .as_str()
        .unwrap_or("$link/excitation/amplitude")
        .to_owned();
    let off_path = block["offsetPath"]
        .as_str()
        .unwrap_or("$link/excitation/offset")
        .to_owned();
    let freq_path = block["freqPath"]
        .as_str()
        .unwrap_or("$link/excitation/frequencyHz")
        .to_owned();
    let h_px = block["height"].as_f64().unwrap_or(112.0) as f32;
    let box_w = signal(240.0_f32);
    let c = ctx.clone();

    view()
        .w_full()
        .h(px(h_px))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0.max(180.0);
                if (w - box_w.get_untracked()).abs() >= 2.0 {
                    box_w.set(w);
                }
            },
        )
        .child(
            canvas(move || {
                let (shape, amp, off, freq) = with_tracked_data(&c, false, false, |dc| {
                    let s = dc
                        .resolve(&shape_path)
                        .as_str()
                        .unwrap_or("sine")
                        .to_owned();
                    let a = dc.resolve(&amp_path).as_f64().unwrap_or(2.0);
                    let o = dc.resolve(&off_path).as_f64().unwrap_or(0.0);
                    let f = dc.resolve(&freq_path).as_f64().unwrap_or(1.0);
                    (s, a, o, f)
                });
                paint_waveform_preview_canvas(box_w.get(), h_px, &shape, amp, off, freq, dark())
            })
            .w_full()
            .h_full(),
        )
        .into_element()
}
