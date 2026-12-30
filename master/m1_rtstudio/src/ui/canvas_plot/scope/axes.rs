use super::*;

pub(super) fn fitted_bounds(lo: f64, hi: f64) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return (-1., 1.);
    }
    let span = hi - lo;
    let magnitude = lo.abs().max(hi.abs());
    if span <= (magnitude * f64::EPSILON * 64.).max(f64::MIN_POSITIVE) {
        let margin = (magnitude * 0.01).max(1e-6);
        return (lo - margin, hi + margin);
    }
    let margin = span * 0.07;
    let step = 10_f64.powf(span.log10().floor()) * 0.05;
    let lower = ((lo - margin) / step).floor() * step;
    let upper = ((hi + margin) / step).ceil() * step;
    if lower.is_finite() && upper.is_finite() && lower < upper {
        (lower, upper)
    } else {
        (lo, hi)
    }
}

pub(super) fn time_axis_bounds(
    curves: &[ScopeCurve],
    right: bool,
    start: f64,
    end: f64,
) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for curve in curves.iter().filter(|c| c.right_axis == right) {
        for &[x, y] in &curve.points {
            if x >= start && x <= end && y.is_finite() {
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
    }
    fitted_bounds(lo, hi)
}

pub(super) fn format_tick_label(value: f64, step: f64) -> String {
    if !value.is_finite() {
        return "-".into();
    }
    if value.abs() < step.abs() * 1e-6 {
        return "0".into();
    }
    if value != 0.0 && (value.abs() >= 1e7 || value.abs() < 1e-5) {
        format!("{value:.2e}")
    } else {
        let digits = (1.0 - step.abs().max(1e-12).log10().floor()).clamp(0.0, 6.0) as usize;
        let fixed = format!("{value:.digits$}");
        if fixed.len() > 9 {
            format!("{value:.3e}")
        } else {
            fixed
        }
    }
}

pub(super) const TICK_GAP: f32 = 7.;
const MIN_PLOT: f64 = 60.;

fn tick_width(text: &str) -> f64 {
    text.bytes()
        .map(|c| match c {
            b'.' => 3.5,
            b'-' => 4.8,
            b'+' => 8.,
            _ => 6.7,
        })
        .sum::<f64>()
}

#[derive(Clone, PartialEq)]
pub struct VerticalAxis {
    pub min: f64,
    pub span: f64,
    pub labels: Vec<String>,
}

impl VerticalAxis {
    pub(super) fn new((min, max): (f64, f64), ticks: usize) -> Self {
        let span = (max - min).max(f64::MIN_POSITIVE);
        let labels = (0..=ticks)
            .map(|i| {
                let value = min + i as f64 / ticks as f64 * span;
                format_tick_label(value, span / ticks as f64)
            })
            .collect();
        Self { min, span, labels }
    }

    pub(super) fn width(&self) -> f64 {
        let widest = self
            .labels
            .iter()
            .map(|text| tick_width(text))
            .fold(0., f64::max);
        widest.ceil() + f64::from(TICK_GAP) + 8.
    }
}

#[derive(Clone, PartialEq)]
pub struct PlotLayout {
    pub left: VerticalAxis,
    pub right: Option<VerticalAxis>,
    pub top: f32,
    pub height: f32,
    pub gutter: f64,
    pub x_bounds: (f64, f64, f64, f64),
}

impl ScopePlot {
    pub fn layout(&self, size: (f64, f64), range: Option<(f64, f64)>) -> PlotLayout {
        let width = size.0.max(260.);
        let compact = self.axes["compact"] == true;
        let (top, bottom) = if compact { (14., 24.) } else { (30., 35.) };
        let height = ((size.1 as f32).max(100.) - top - bottom).max(50.);
        let ticks = ((height / 42.).floor() as usize).clamp(2, 8);
        let (start, end) = range.unwrap_or_else(|| self.x_range());
        let axis = |right: bool| {
            let explicit = if right {
                self.axes["y2Min"].as_f64().zip(self.axes["y2Max"].as_f64())
            } else {
                self.axes["yMin"].as_f64().zip(self.axes["yMax"].as_f64())
            };
            let limits = if let Some((lo, hi)) =
                explicit.filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && *hi > *lo)
            {
                (lo, hi)
            } else if !right && self.axes["scaleMode"] == "normalized" {
                (-105., 105.)
            } else if self.axes["binHz"].is_number() {
                let zoomed_to_dc = start == 0. && end < self.x_range().1;
                bars::peak_range(&self.curves, right, start, end, zoomed_to_dc)
            } else {
                time_axis_bounds(&self.curves, right, start, end)
            };
            VerticalAxis::new(limits, ticks)
        };
        let mut left = axis(false);
        let right = self.curves.iter().any(|c| c.right_axis).then(|| axis(true));
        if right.is_none() && self.axes["bitfield"] == true && self.axes["yMin"].is_null() {
            let mut values = self
                .curves
                .iter()
                .flat_map(|c| c.points.iter())
                .filter(|[x, y]| *x >= start && *x <= end && y.is_finite())
                .map(|p| p[1]);
            if let Some(v) = values.next() {
                let (lo, hi) = values.fold((v, v), |(lo, hi), y| (lo.min(y), hi.max(y)));
                let code = |v: f64| format!("0x{:04X}", v as u32);
                left = if hi > lo {
                    let span = hi - lo;
                    VerticalAxis {
                        min: lo - span * 0.25,
                        span: span * 1.5,
                        labels: vec![
                            String::new(),
                            code(lo),
                            String::new(),
                            String::new(),
                            String::new(),
                            code(hi),
                            String::new(),
                        ],
                    }
                } else {
                    VerticalAxis {
                        min: v - 1.,
                        span: 2.,
                        labels: vec![String::new(), code(v), String::new()],
                    }
                };
            }
        }
        let pad_l = if self.axes["alignTimeAxis"] == true {
            84.
        } else {
            left.width()
        };
        let pad_r = right
            .as_ref()
            .map_or(if compact { 9. } else { 14. }, VerticalAxis::width);
        let available = width - pad_l - pad_r - MIN_PLOT;
        let gutter = if available >= 58. && self.curves.iter().any(|c| c.latest.is_some()) {
            (width * 0.22).clamp(58., 102.).min(available)
        } else {
            0.
        };
        let span = (width - pad_l - pad_r - gutter).max(MIN_PLOT);
        PlotLayout {
            left,
            right,
            top,
            height,
            gutter,
            x_bounds: (pad_l, span, start, end),
        }
    }

    pub fn x_bounds(&self, size: (f64, f64), range: Option<(f64, f64)>) -> (f64, f64, f64, f64) {
        self.layout(size, range).x_bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_ticks_reclaim_space_and_long_ticks_keep_both_margins() {
        for axes in [
            serde_json::json!({"compact":true, "xMin":0., "xMax":2.}),
            serde_json::json!({"compact":true, "xMin":0., "xMax":2., "binHz":0.5}),
        ] {
            let mut right = curve(true, vec![[0., 7.5e-7], [1., 0.000145]]);
            right.latest = Some("0.2 A".into());
            let mut plot = ScopePlot {
                axes,
                curves: vec![right],
            };
            for width in [260., 430., 1040.] {
                let layout = plot.layout((width, 620.), None);
                let (left, span, _, _) = layout.x_bounds;
                let right = width - left - span - layout.gutter;
                assert!((36.0..=45.).contains(&left), "{left}");
                assert!(right > left && span >= 60.);
                for label in &layout.right.as_ref().unwrap().labels {
                    assert!(right >= tick_width(label) + 15., "{label}");
                }
            }
            plot.curves
                .push(curve(false, vec![[0., -0.000145], [1., 0.000075]]));
            let layout = plot.layout((960., 440.), None);
            assert!(layout.x_bounds.0 > 55.);
            for label in &layout.left.labels {
                assert!(layout.x_bounds.0 >= tick_width(label) + 15., "{label}");
            }
        }
    }

    #[test]
    fn history_axes_share_time_positions_and_label_only_measured_codes() {
        let mut plot = ScopePlot {
            axes: serde_json::json!({"compact":true,"xMin":0.,"xMax":1.,"alignTimeAxis":true}),
            curves: vec![curve(false, vec![[0., -0.0001], [1., 0.01]])],
        };
        let normal = plot.x_bounds((900., 160.), None);
        plot.axes["bitfield"] = true.into();
        plot.curves = vec![curve(false, vec![[0., 0.], [1., 8.]])];
        let bits = plot.layout((900., 160.), None);
        assert_eq!(normal, bits.x_bounds);
        let labels = bits
            .left
            .labels
            .iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["0x0000", "0x0008"]);
    }

    #[test]
    fn spectrum_layout_uses_the_visible_frequency_band() {
        let plot = ScopePlot {
            axes: serde_json::json!({"compact":true,"binHz":1.,"xMin":0.,"xMax":12.}),
            curves: vec![curve(false, vec![[0., 1.], [10., 1.9e-7]])],
        };
        let size = (840., 240.);
        let full = plot.x_bounds(size, None);
        let zoom = plot.x_bounds(size, Some((9., 11.)));
        assert!(zoom.0 > full.0 && zoom.1 < full.1);
        assert_eq!((zoom.2, zoom.3), (9., 11.));
    }

    #[test]
    fn zoomed_spectrum_keeps_ac_scale_at_zero_without_losing_dc() {
        let mut plot = ScopePlot {
            axes: serde_json::json!({"compact":true,"binHz":1.,"xMin":0.,"xMax":500.}),
            curves: vec![
                curve(
                    false,
                    vec![[0., 0.12], [1., 0.002], [2., 0.004], [70., 0.1]],
                ),
                curve(true, vec![[0., 2.], [1., 0.]]),
            ],
        };
        let size = (840., 240.);
        let before = plot.layout(size, Some((0.01, 50.01)));
        let edge = plot.layout(size, Some((0., 50.)));
        assert_eq!((edge.x_bounds.2, edge.x_bounds.3), (0., 50.));
        assert_eq!(edge.left.span, before.left.span);
        assert_eq!(edge.left.span, 0.004 * 1.08);
        assert_eq!(edge.right.unwrap().span, 2. * 1.08);
        assert_eq!(plot.layout(size, Some((0., 500.))).left.span, 0.12 * 1.08);
        assert_eq!(plot.curves[0].points[0], [0., 0.12]);
        plot.curves[0].points[0][1] = 0.;
        assert_eq!(plot.layout(size, Some((0., 50.))).left.span, edge.left.span);
    }

    fn curve(right_axis: bool, points: Vec<[f64; 2]>) -> ScopeCurve {
        ScopeCurve {
            right_axis,
            points,
            unit: "rad".into(),
            label: String::new(),
            rgb: [0; 3],
            source_col: 0,
            pattern: CurvePattern::Solid,
            line_width: 1.,
            point_size: 0.,
            overview: vec![[0., -100.], [1., 100.]],
            normalization: None,
            latest: None,
        }
    }

    #[test]
    fn axis_fits_the_visible_encoder_signal_without_the_other_axis_or_history() {
        let curves = [
            curve(false, vec![[0., -3.], [1., 0.2188], [2., 0.2201], [3., 3.]]),
            curve(true, vec![[1., 48.], [2., 48.002]]),
            curve(false, vec![[1., f64::NAN], [2., f64::INFINITY]]),
        ];
        let (lo, hi) = time_axis_bounds(&curves, false, 1., 2.);
        assert!(lo < 0.2188 && hi > 0.2201);
        assert!((0.8..0.9).contains(&(0.0013 / (hi - lo))));
        let (low, high) = time_axis_bounds(&curves, true, 1., 2.);
        assert!(low < 48. && high > 48.002 && high - low < 0.0025);
        let (low, high) = time_axis_bounds(&curves, false, 0., 3.);
        assert!(low < -3. && high > 3.);
    }

    #[test]
    fn auto_range_handles_empty_flat_and_small_signals() {
        assert_eq!(time_axis_bounds(&[], false, 0., 1.), (-1., 1.));
        for value in [0., -3., 1e6] {
            let (lo, hi) = fitted_bounds(value, value);
            assert!(lo.is_finite() && lo < value && value < hi && hi.is_finite());
        }
        let (lo, hi) = fitted_bounds(-1e-8, 1e-8);
        assert!(lo < -1e-8 && hi > 1e-8 && hi - lo < 2.5e-8);
    }
}
