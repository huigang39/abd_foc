use super::*;

pub(super) use crate::spectrum_math::FFT_SIZES;

pub(super) fn build_fft_plot(
    buf: &ScopeSampleBuffer,
    visible: &[String],
    styles: &std::collections::BTreeMap<String, ScopeChannelStyle>,
    is_dark: bool,
    scale_mode: &str,
    samples: std::ops::Range<usize>,
    n_fft: usize,
) -> ScopePlot {
    let range = samples.start..samples.end.min(buf.rows.len());
    let Some(mut fft) = crate::spectrum_math::WindowFft::new(range, n_fft, |i| buf.rows[i][0]) else {
        return ScopePlot {
            axes: json!({"compact":true, "xMin": 0.0, "xMax": 500.0, "binHz": 0.0}),
            curves: Vec::new(),
        };
    };
    let use_dual = scale_mode == "dual";
    let mut series_arr = Vec::new();
    let mut means = serde_json::Map::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = c_idx + 1;
        let ch_def = buf.channel_defs.get(c_idx);
        let ch_style = styles.get(ch_id);
        let right_axis = use_dual
            && match ch_style.map(|st| st.y_axis.as_str()) {
                Some("right") => true,
                Some("left") => false,
                _ => is_right_axis_channel(buf, ch_id, ch_def),
            };

        let Some((mean, pts)) = fft.spectrum(|i| buf.rows[i].get(col).copied()) else {
            continue;
        };
        means.insert(col.to_string(), json!(mean));
        let mut curve = make_curve(buf, c_idx, ch_style, is_dark, right_axis);
        curve.points = pts;
        series_arr.push(curve);
    }

    ScopePlot {
        axes: json!({
            "compact": true,
            "binHz": fft.bin_hz(),
            "means": means,
            "xMin": 0.0,
            "xMax": fft.nyquist(),
            "scaleMode": if use_dual { "dual" } else { "single" },
        }),
        curves: series_arr,
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Band {
    start: f64,
    span: f64,
}

impl Band {
    fn bounded(self, limit: f64, bin: f64) -> Self {
        let span = if self.span <= 0. {
            limit
        } else {
            self.span.max(4. * bin).min(limit)
        };
        Self {
            start: self.start.clamp(0., (limit - span).max(0.)),
            span,
        }
    }

    fn zoom(self, anchor: f64, factor: f64, limit: f64, bin: f64) -> Self {
        let span = (self.span / factor).max(4. * bin).min(limit);
        Self {
            start: self.start + anchor.clamp(0., 1.) * (self.span - span),
            span,
        }
        .bounded(limit, bin)
    }

    fn pan(self, fraction: f64, limit: f64, bin: f64) -> Self {
        Self {
            start: self.start - self.span * fraction,
            ..self
        }
        .bounded(limit, bin)
    }
}

pub(super) fn panel(data: Memo<Option<Rc<ScopePlot>>>) -> AnyElement {
    let size = signal((820., 240.));
    let hover = signal(None::<f64>);
    let window = signal(Band::default());
    let last = Rc::new(std::cell::Cell::new(None::<f64>));
    let dimensions = computed(move || {
        let doc = data.get()?;
        let (left, width, _, limit) = doc.x_bounds(size.get().0);
        let bin = doc.axes["binHz"].as_f64()?;
        (bin > 0.).then_some((left, width, limit, bin, window.get().bounded(limit, bin)))
    });
    let drawing = computed(move || {
        let Some(plot) = data.get() else {
            return Painter::new().finish();
        };
        let (w, h) = size.get();
        let range = dimensions
            .get()
            .map(|(_, _, _, _, band)| (band.start, band.start + band.span));
        crate::canvas_plot::paint_spectrum(&plot, w, h, dark(), hover.get(), range).finish()
    });
    let moving = Rc::clone(&last);
    view()
        .relative()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .rounded_lg()
        .overflow_hidden()
        .test_id("scope-spectrum")
        .cursor(Cursor::Crosshair)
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
        .on_mouse_move(move |e: &MouseEvent| {
            let x = f64::from(e.position.x.0);
            if hover.get_untracked() != Some(x) {
                hover.set(Some(x));
            }
            let pressed = e.pressed_button == Some(MouseButton::Left);
            if let Some(previous) = moving.replace(pressed.then_some(x))
                && pressed
                && let Some((_, width, limit, bin, band)) = dimensions.get_untracked()
                && band.span < limit
            {
                window.set(band.pan((x - previous) / width, limit, bin));
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            hover.set(None);
            last.set(None);
        })
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                window.set(Band::default());
            }
        })
        .child(canvas(move || Painter::from(drawing.get())).size_full())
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
            buf.rows.push_back(Rc::from([k as f64 / 1024., f(k)]));
        }
        build_fft_plot(
            &buf,
            &buf.channels,
            &Default::default(),
            false,
            "single",
            0..n,
            n,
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
            buf.rows.push_back(Rc::from([i as f64 / 1024., val]));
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

    #[test]
    fn frequency_zoom_preserves_focus_and_bounds() {
        let all = Band::default().bounded(500., 1.);
        let zoom = all.zoom(0.7, 2., 500., 1.);
        assert_eq!(zoom.start + 0.7 * zoom.span, 350.);
        assert_eq!(zoom.pan(2., 500., 1.).start, 0.);
        assert_eq!(zoom.pan(-2., 500., 1.).start, 250.);
        assert_eq!(zoom.zoom(0.3, 0.1, 500., 1.), all);
        assert_eq!(zoom.zoom(0.1, 10000., 500., 1.).span, 4.);
    }
}
