use super::*;

fn visible_points(curve: &ScopeCurve, low: f64, high: f64) -> &[[f64; 2]] {
    let start = curve.points.partition_point(|p| p[0] < low);
    let end = curve.points.partition_point(|p| p[0] <= high);
    &curve.points[start..end]
}

pub(super) fn peak_range(
    curves: &[ScopeCurve],
    right: bool,
    low: f64,
    high: f64,
    zoomed_to_dc: bool,
) -> (f64, f64) {
    let (mut dc, mut ac) = (0_f64, 0_f64);
    for curve in curves.iter().filter(|c| c.right_axis == right) {
        for &[f, a] in visible_points(curve, low, high) {
            if f == 0. {
                dc = dc.max(a)
            } else {
                ac = ac.max(a)
            }
        }
    }
    let peak = if zoomed_to_dc && ac > 1e-12 {
        ac
    } else {
        ac.max(dc)
    };
    (0., if peak > 1e-12 { peak * 1.08 } else { 1. })
}

#[derive(Clone, Copy)]
pub(super) struct Columns {
    pub low: f64,
    pub high: f64,
    pub bin: f64,
    pub group: usize,
}

impl Columns {
    pub fn new(low: f64, high: f64, bin: f64, width: f32, count: usize) -> Self {
        let span = (high - low).max(1e-12);
        let spacing = if bin.is_finite() && bin > 0. {
            f64::from(width) * bin / span
        } else {
            0.
        };
        let group = if spacing.is_finite() && spacing > 0. {
            ((3. * count.min(3) as f64) / spacing).ceil().max(1.) as usize
        } else {
            1
        };
        Self {
            low,
            high: low + span,
            bin,
            group: group.max(1),
        }
    }

    pub fn visible(self, curve: &ScopeCurve) -> &[[f64; 2]] {
        visible_points(curve, self.low, self.high)
    }

    pub fn draw(
        self,
        mut painter: Painter,
        curves: &[ScopeCurve],
        bounds: [f32; 4],
        map_y: impl Fn(bool, f64) -> f32,
    ) -> Painter {
        let [left, top, right, bottom] = bounds;
        let span = (self.high - self.low).max(1e-12);
        let group = self.group.max(1);
        let step = ((right - left) as f64 * self.bin * group as f64 / span) as f32;
        let channels = curves.len().max(1) as f32;
        let slot = (step * 0.82).min(48. * channels) / channels;
        let width = (slot * 0.91).max(0.8);
        let mut label_x = left;
        for (i, c) in curves.iter().enumerate() {
            let body_fill = rgba_c(c.rgb[0], c.rgb[1], c.rgb[2], 0.72);
            let cap_fill = rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]);
            let glow_fill = rgba_c(c.rgb[0], c.rgb[1], c.rgb[2], 0.16);
            for chunk in self.visible(c).chunks(group) {
                let amp = chunk.iter().map(|p| p[1]).fold(0., f64::max);
                if amp <= 1e-12 {
                    continue;
                }
                let center = 0.5 * (chunk[0][0] + chunk.last().unwrap()[0]);
                let x = left + ((center - self.low) / span) as f32 * (right - left);
                let margin = (slot * channels * 0.5).min((right - left) * 0.5);
                let center = x.clamp(left + margin, right - margin)
                    + (i as f32 + 0.5 - 0.5 * channels) * slot;
                let raw_y = map_y(c.right_axis, amp);
                let y = raw_y.clamp(top, bottom);
                if raw_y < top && chunk[0][0] == 0. {
                    let label = format!("↑ 0 Hz  {}", units(chunk[0][1], &c.unit));
                    let advance = label.chars().count() as f32 * 6.5 + 14.;
                    painter = painter
                        .fill_style(cap_fill)
                        .begin_path()
                        .move_to(center - 3., top + 3.)
                        .line_to(center, top - 1.)
                        .line_to(center + 3., top + 3.)
                        .fill();
                    if label_x + advance <= right {
                        painter = painter
                            .font(&pal::canvas_font_ui(600, 10.0))
                            .text_align(CanvasTextAlign::Left)
                            .text_baseline(CanvasTextBaseline::Middle)
                            .fill_text(&label, label_x + 4., top - 7.);
                        label_x += advance;
                    }
                }
                let bh = bottom - y;
                if bh >= 0.25 {
                    let x0 = center - width * 0.5;
                    if width >= 2.4 && bh >= 3.0 {
                        let r = (width * 0.28).min(2.5);
                        if bh >= 10.0 {
                            painter = painter
                                .fill_style(glow_fill)
                                .begin_path()
                                .round_rect(
                                    rect_bounds(
                                        x0 - 1.0,
                                        (y - 1.0).max(top),
                                        width + 2.0,
                                        bh + 1.0,
                                    ),
                                    px(r + 0.8),
                                )
                                .fill();
                        }
                        painter = painter
                            .fill_style(body_fill)
                            .begin_path()
                            .round_rect(rect_bounds(x0, y, width, bh), px(r))
                            .fill()
                            .fill_style(cap_fill)
                            .fill_rect(x0, y, width, 2.0_f32.min(bh));
                    } else {
                        painter = painter.fill_style(cap_fill).fill_rect(x0, y, width, bh);
                    }
                }
            }
        }
        painter
    }

    pub fn snap(self, x: f64, curves: &[ScopeCurve], scales: [f64; 2]) -> f64 {
        let group = self.group.max(1);
        if !self.bin.is_finite() || self.bin <= 0. || !x.is_finite() {
            return x;
        }
        let mut best = None;
        for c in curves {
            let scale = scales[usize::from(c.right_axis)];
            if !scale.is_finite() || scale <= 0. {
                continue;
            }
            let points = self.visible(c);
            let Some(first) = points.first() else {
                continue;
            };
            let idx_f = ((x - first[0]) / self.bin).round();
            if !idx_f.is_finite() {
                continue;
            }
            let nearest = (idx_f.max(0.) as usize).min(points.len() - 1);
            let low = nearest / group * group;
            for &[frequency, magnitude] in &points[low..(low + group).min(points.len())] {
                let score = magnitude / scale;
                if best.is_none_or(|(s, f): (f64, f64)| {
                    score > s || score == s && (frequency - x).abs() < (f - x).abs()
                }) {
                    best = Some((score, frequency));
                }
            }
        }
        best.map_or(x, |(_, frequency)| frequency)
    }
}

pub(super) fn units(value: f64, unit: &str) -> String {
    let text = if value.abs() < 1e-12 {
        "0".to_owned()
    } else if value.abs() < 0.001 || value.abs() > 1e6 {
        format!("{value:.3e}")
    } else {
        format!("{value:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    if unit.is_empty() {
        text
    } else {
        format!("{text} {unit}")
    }
}
