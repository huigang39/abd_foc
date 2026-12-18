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
    // Keep the AC scale when a zoomed band first reaches the DC bin.
    // The full view and a signal with only DC still include its true peak.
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
        let spacing = f64::from(width) * bin / (high - low);
        let group = if spacing > 0. {
            ((3. * count.min(3) as f64) / spacing).ceil().max(1.) as usize
        } else {
            1
        };
        Self {
            low,
            high,
            bin,
            group,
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
        let step =
            ((right - left) as f64 * self.bin * self.group as f64 / (self.high - self.low)) as f32;
        let channels = curves.len().max(1) as f32;
        let slot = (step * 0.82).min(48. * channels) / channels;
        let width = (slot * 0.91).max(0.8);
        let mut label_x = left;
        for (i, c) in curves.iter().enumerate() {
            painter = painter.fill_style(rgba_c(c.rgb[0], c.rgb[1], c.rgb[2], 0.9));
            for chunk in self.visible(c).chunks(self.group) {
                let amp = chunk.iter().map(|p| p[1]).fold(0., f64::max);
                if amp <= 1e-12 {
                    continue;
                }
                let center = 0.5 * (chunk[0][0] + chunk.last().unwrap()[0]);
                let x =
                    left + ((center - self.low) / (self.high - self.low)) as f32 * (right - left);
                let margin = (slot * channels * 0.5).min((right - left) * 0.5);
                let center = x.clamp(left + margin, right - margin)
                    + (i as f32 + 0.5 - 0.5 * channels) * slot;
                let raw_y = map_y(c.right_axis, amp);
                let y = raw_y.clamp(top, bottom);
                if raw_y < top && chunk[0][0] == 0. {
                    // Mark overflow explicitly. Hover still reports the original magnitude.
                    let label = format!("↑ 0 Hz  {}", units(chunk[0][1], &c.unit));
                    let advance = label.chars().count() as f32 * 6.5 + 14.;
                    painter = painter
                        .begin_path()
                        .move_to(center - 3., top + 3.)
                        .line_to(center, top - 1.)
                        .line_to(center + 3., top + 3.)
                        .fill();
                    if label_x + advance <= right {
                        painter = painter
                            .font("600 10px 'Microsoft YaHei', sans-serif")
                            .text_align(CanvasTextAlign::Left)
                            .text_baseline(CanvasTextBaseline::Middle)
                            .fill_text(&label, label_x + 4., top - 7.);
                        label_x += advance;
                    }
                }
                if bottom - y >= 0.25 {
                    painter = painter.fill_rect(center - width * 0.5, y, width, bottom - y);
                }
            }
        }
        painter
    }

    pub fn snap(self, x: f64, curves: &[ScopeCurve], scales: [f64; 2]) -> f64 {
        if self.bin <= 0. {
            return x;
        }
        let mut best = None;
        for c in curves {
            let points = self.visible(c);
            let Some(first) = points.first() else {
                continue;
            };
            let nearest = (((x - first[0]) / self.bin).round() as usize).min(points.len() - 1);
            let low = nearest / self.group * self.group;
            for &[frequency, magnitude] in &points[low..(low + self.group).min(points.len())] {
                let score = magnitude / scales[usize::from(c.right_axis)];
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
