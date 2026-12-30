use super::*;
use crate::ui::state::Band;

pub(super) use crate::ui::spectrum_math::FFT_SIZES;

#[allow(clippy::too_many_arguments)]
pub(super) fn build_fft_plot(
    buf: &ScopeSampleBuffer,
    visible: &[String],
    styles: &std::collections::BTreeMap<String, ScopeChannelStyle>,
    is_dark: bool,
    scale_mode: &str,
    samples: std::ops::Range<usize>,
    n_fft: usize,
    view: PositionView,
    units: DisplayUnits,
) -> ScopePlot {
    let range = samples.start..samples.end.min(buf.len());
    let Some(mut fft) =
        crate::ui::spectrum_math::WindowFft::new(range.clone(), n_fft, |i| buf.time_at(i))
    else {
        return ScopePlot {
            axes: json!({"compact":true, "xMin": 0.0, "xMax": 500.0, "binHz": 0.0, "emptyHint": "样本不足, 等待更多采样数据以计算频谱"}),
            curves: Vec::new(),
        };
    };
    let axes = Axes::new(buf, visible, scale_mode);
    let use_dual = scale_mode == "dual";
    let mut series_arr = Vec::new();
    let mut means = serde_json::Map::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = c_idx + 1;
        let ch_def = buf.channel_defs.get(c_idx);
        let native_unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let ch_style = styles.get(ch_id);
        let right_axis = axes.right(ch_id, ch_def, ch_style);

        let display = DisplayColumn::with_units(col, ch_id, native_unit, &view, units);
        let stats = buf.ring.column_stats(c_idx, range.clone(), display.single);
        let Some(raw_mean) = stats.mean() else {
            continue;
        };
        let mean = if display.scale == 1.0 {
            raw_mean
        } else {
            raw_mean * display.scale
        };
        let pts = fft.spectrum_precomputed(mean, |offset, dst| {
            buf.ring
                .fill_display_slice(c_idx, display.single, display.scale, offset, mean, dst);
        });
        means.insert(col.to_string(), json!(mean));
        let mut curve = make_curve(buf, c_idx, ch_style, is_dark, right_axis, units);
        curve.points = pts;
        series_arr.push(curve);
    }

    let mut axes_doc = json!({
        "compact": true,
        "binHz": fft.bin_hz(),
        "means": means,
        "xMin": 0.0,
        "xMax": fft.nyquist(),
        "scaleMode": if use_dual { "dual" } else { "single" },
    });
    if series_arr.is_empty() {
        axes_doc["emptyHint"] = "暂无频谱数据".into();
    }
    ScopePlot {
        axes: axes_doc,
        curves: series_arr,
    }
}

pub(super) fn panel(
    data: Memo<Option<crate::ui::canvas_plot::SharedScopePlot>>,
    window: Signal<Band>,
    fft_points: Signal<usize>,
    split_ratio: Signal<f32>,
) -> AnyElement {
    let size = signal((820., 240.));
    let hover = signal(None::<f64>);
    let dimensions = computed(move || {
        let doc = data.get()?;
        let (_, limit) = doc.x_range();
        let bin = doc.axes["binHz"].as_f64()?;
        if bin <= 0. {
            return None;
        }
        let band = window.get().bounded(limit, bin);
        let (left, width, _, _) =
            doc.x_bounds(size.get(), Some((band.start, band.start + band.span)));
        Some((left, width, limit, bin, band))
    });
    let base_layer = computed(move || {
        let Some(plot) = data.get() else {
            return (Painter::new().finish(), None);
        };
        let (w, h) = size.get();
        let range = dimensions
            .get()
            .map(|(_, _, _, _, band)| (band.start, band.start + band.span));
        let (painter, layout) =
            crate::ui::canvas_plot::paint_scope_base(&plot, w, h, dark(), range);
        (painter.finish(), Some((plot, Rc::new(layout))))
    });
    let hover_drawing = computed(move || {
        let Some(hx) = hover.get() else {
            return Painter::new().finish();
        };
        let (_, Some((plot, layout))) = base_layer.get() else {
            return Painter::new().finish();
        };
        crate::ui::canvas_plot::paint_scope_hover(
            Painter::new(),
            &plot,
            dark(),
            Some(hx),
            None,
            &layout,
        )
        .0
        .finish()
    });
    let plot = pannable_plot(
        hover,
        0.,
        move |dx| {
            if let Some((_, width, limit, bin, band)) = dimensions.get_untracked()
                && band.span < limit
            {
                window.set(band.pan(dx / width, limit, bin));
            }
        },
        move |e: &PressEvent| {
            if e.clicks == 2 {
                window.set(Band::default());
            }
        },
    )
    .test_id("scope-spectrum")
    .on_layout(
        move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
            let next = (
                f64::from(bounds.size.width.0.round()).max(260.),
                f64::from(bounds.size.height.0.round()).max(100.),
            );
            if size.get_untracked() != next {
                size.set(next);
            }
        },
    )
    .on_wheel(move |e: &WheelEvent| {
        let (_, dy) = e.delta.xy();
        if dy.abs() < 0.15 {
            return;
        }
        if let Some((left, width, limit, bin, band)) = dimensions.get_untracked() {
            let focus = (f64::from(e.position.x.0) - left) / width;
            let factor = if dy < 0. { 1.22 } else { 1. / 1.22 };
            let next = band.zoom(focus, factor, limit, bin);
            window.set(if next.span >= limit {
                Band::default()
            } else {
                next
            });
        }
    })
    .child(canvas(move || Painter::from(base_layer.get().0)).size_full())
    .child(
        view()
            .pointer_events(PointerEvents::None)
            .absolute()
            .inset(px(0.0))
            .child(canvas(move || Painter::from(hover_drawing.get())).size_full()),
    )
    .child(dynamic(move || {
        let Some(doc) = data.get() else {
            return view().into_element();
        };
        let Some(hint) = doc.axes["emptyHint"].as_str().filter(|s| !s.is_empty()) else {
            return view().into_element();
        };
        empty_state_overlay("spectrum", hint)
    }));

    let sizes: Vec<Value> = FFT_SIZES
        .iter()
        .map(|n| json!({"label": format!("{n} 点"), "value": n}))
        .collect();
    view()
        .relative()
        .flex()
        .flex_1()
        .flex_grow(move || (1.0 - split_ratio.get()).clamp(0.15, 0.85))
        .w_full()
        .min_h(px(0.0))
        .child(plot)
        .child(
            view()
                .absolute()
                .top(px(6.0))
                .right(px(8.0))
                .w(px(98.0))
                .child(dynamic(move || {
                    dropdown_select_plain(
                        &json!(fft_points.get()),
                        &sizes,
                        "FFT 点数",
                        98.0,
                        move |value| {
                            if let Some(n) = value.as_u64() {
                                fft_points.set(n as usize);
                            }
                        },
                    )
                })),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spectrum(n: usize, f: impl Fn(usize) -> f64) -> ScopePlot {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("temp".into());
        buf.channel_defs
            .push(json!({"label":"驱动板温度","unit":"°C"}));
        for k in 0..n {
            buf.push_row(&[k as f64 / 1024., f(k)]);
        }
        build_fft_plot(
            &buf,
            &buf.channels,
            &Default::default(),
            false,
            "single",
            0..n,
            n,
            PositionView::default(),
            DisplayUnits::default(),
        )
    }

    #[test]
    fn spectrum_includes_dc_and_correct_one_sided_amplitudes() {
        for n in FFT_SIZES {
            let plot = spectrum(n, |k| {
                26.9 + 0.3 * (std::f64::consts::TAU * 8. * k as f64 / n as f64).sin()
                    + if k % 2 == 0 { 0.1 } else { -0.1 }
            });
            let points = &plot.curves[0].points;
            assert!(plot.axes["compact"] == true && plot.axes.get("xLabel").is_none());
            assert_eq!(points.len(), n / 2 + 1);
            assert!((points[0][1] - 26.9).abs() < 1e-9);
            assert!((points[8][1] - 0.3).abs() < 1e-9);
            assert!((points[n / 2][1] - 0.1).abs() < 1e-9);
            assert!(points.iter().all(|p| p[0] >= 0. && p[1] >= 0.));
        }
    }

    #[test]
    fn only_the_visible_time_range_contributes_to_the_spectrum() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("iq_a".into());
        for i in 0..512 {
            let val = match i {
                128..256 => 4. + (std::f64::consts::TAU * 8. * i as f64 / 128.).sin(),
                256..384 => 4.,
                _ => 900.,
            };
            buf.push_row(&[i as f64 / 1024., val]);
        }
        let fft = |range, n| {
            build_fft_plot(
                &buf,
                &buf.channels,
                &Default::default(),
                false,
                "single",
                range,
                n,
                PositionView::default(),
                DisplayUnits::default(),
            )
        };
        let padded = fft(256..384, 512);
        assert_eq!(padded.curves[0].points[0][1], 4.);
        assert!(padded.curves[0].points[1..].iter().all(|p| p[1] == 0.));
        let full = fft(128..384, 128);
        assert!((full.curves[0].points[0][1] - 4.).abs() < 1e-9);
        assert!((full.curves[0].points[8][1] - 0.5_f64.sqrt()).abs() < 1e-9);
        assert!(fft(128..132, 128).curves.is_empty());
    }
}
