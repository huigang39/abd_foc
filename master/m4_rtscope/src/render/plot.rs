use super::LinePattern;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlotColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl PlotColor {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn alpha(self, factor: f32) -> Self {
        let scaled = (f32::from(self.a) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a: scaled, ..self }
    }
}

pub const DARK_PALETTE: [[u8; 3]; 9] = [
    [111, 219, 166],
    [117, 185, 247],
    [235, 193, 109],
    [214, 134, 224],
    [237, 137, 108],
    [74, 190, 192],
    [166, 152, 237],
    [205, 162, 107],
    [213, 118, 162],
];

pub const LIGHT_PALETTE: [[u8; 3]; 9] = [
    [35, 132, 96],
    [50, 102, 181],
    [154, 108, 24],
    [147, 77, 165],
    [183, 83, 52],
    [30, 128, 136],
    [107, 90, 174],
    [139, 102, 62],
    [170, 74, 111],
];

pub fn palette_rgb(dark: bool, index: usize) -> [u8; 3] {
    if dark {
        DARK_PALETTE[index % DARK_PALETTE.len()]
    } else {
        LIGHT_PALETTE[index % LIGHT_PALETTE.len()]
    }
}

pub fn palette_color(dark: bool, index: usize) -> PlotColor {
    let [r, g, b] = palette_rgb(dark, index);
    PlotColor::rgb(r, g, b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotRect {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl PlotRect {
    pub fn from_min_max(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    pub fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            min_x: x,
            min_y: y,
            max_x: x + width,
            max_y: y + height,
        }
    }

    pub fn width(self) -> f32 {
        (self.max_x - self.min_x).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.max_y - self.min_y).max(0.0)
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotFont {
    pub size: f32,
    pub mono: bool,
    pub bold: bool,
}

impl PlotFont {
    pub const fn mono(size: f32) -> Self {
        Self {
            size,
            mono: true,
            bold: false,
        }
    }

    pub const fn ui(size: f32) -> Self {
        Self {
            size,
            mono: false,
            bold: false,
        }
    }

    pub const fn ui_bold(size: f32) -> Self {
        Self {
            size,
            mono: false,
            bold: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PlotTheme {
    pub dark: bool,
    pub background: PlotColor,
    pub surface: PlotColor,
    pub foreground: PlotColor,
    pub muted_foreground: PlotColor,
    pub border: PlotColor,
    pub accent: PlotColor,
}

impl PlotTheme {
    pub const fn dark() -> Self {
        Self {
            dark: true,
            background: PlotColor::rgb(15, 18, 24),
            surface: PlotColor::rgb(22, 27, 36),
            foreground: PlotColor::rgb(232, 237, 245),
            muted_foreground: PlotColor::rgb(142, 154, 173),
            border: PlotColor::rgb(46, 56, 74),
            accent: PlotColor::rgb(96, 165, 250),
        }
    }

    pub const fn light() -> Self {
        Self {
            dark: false,
            background: PlotColor::rgb(245, 247, 250),
            surface: PlotColor::rgb(255, 255, 255),
            foreground: PlotColor::rgb(24, 31, 44),
            muted_foreground: PlotColor::rgb(100, 113, 132),
            border: PlotColor::rgb(216, 223, 233),
            accent: PlotColor::rgb(37, 99, 235),
        }
    }
}

pub struct PlotCurve<'a> {
    pub label: &'a str,
    pub points: &'a [[f64; 2]],
    pub overview: &'a [[f64; 2]],
    pub color: PlotColor,
    pub width: f32,
    pub pattern: LinePattern,
    pub point_size: Option<f32>,
    pub spectrum: bool,
}

pub struct PlotPanelSpec<'a> {
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),
    pub curves: &'a [PlotCurve<'a>],
    pub unit: &'a str,
    pub y_unit: &'a str,
    pub cursor: Option<f64>,
    pub grid: bool,
    pub minimap: bool,
    pub top_padding: f32,
    pub x_ticks: usize,
    pub x_label_formatter: Option<&'a dyn Fn(f64, f64) -> Vec<String>>,
}

pub trait PlotSurface {
    fn size(&self) -> (f32, f32);
    fn theme(&self) -> PlotTheme;
    fn measure_text(&self, font: PlotFont, text: &str) -> f32;
    fn fill_rect(&mut self, rect: PlotRect, radius: f32, color: PlotColor);
    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: PlotColor);
    fn dashed_line(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        dash: (f32, f32),
        color: PlotColor,
    ) {
        let length = (to.0 - from.0).hypot(to.1 - from.1);
        if length < 0.001 || dash.0 <= 0.0 {
            return;
        }
        let step = (dash.0 + dash.1).max(dash.0);
        let inv_len = 1.0 / length;
        let mut at = 0.0;
        while at < length {
            let end = (at + dash.0).min(length);
            self.line(
                (
                    from.0 + (to.0 - from.0) * at * inv_len,
                    from.1 + (to.1 - from.1) * at * inv_len,
                ),
                (
                    from.0 + (to.0 - from.0) * end * inv_len,
                    from.1 + (to.1 - from.1) * end * inv_len,
                ),
                width,
                color,
            );
            at += step;
        }
    }
    fn polyline_path(
        &mut self,
        points: &[(f32, f32)],
        width: f32,
        pattern: LinePattern,
        color: PlotColor,
    ) {
        let mut phase = 0.0f32;
        for sub in points.split(|p| !p.0.is_finite() || !p.1.is_finite()) {
            for pair in sub.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                if pattern == LinePattern::Solid {
                    self.line(from, to, width, color);
                    continue;
                }
                let length = (to.0 - from.0).hypot(to.1 - from.1);
                if length < 0.001 {
                    continue;
                }
                let inv_len = 1.0 / length;
                let (on, period) = if pattern == LinePattern::Dashed {
                    (8.0, 13.0)
                } else {
                    (1.0, 5.0)
                };
                let mut at = 0.0;
                while at < length {
                    let offset = (phase + at) % period;
                    let drawn = offset < on;
                    let next = (at + if drawn { on - offset } else { period - offset }).min(length);
                    if drawn {
                        self.line(
                            (
                                from.0 + (to.0 - from.0) * at * inv_len,
                                from.1 + (to.1 - from.1) * at * inv_len,
                            ),
                            (
                                from.0 + (to.0 - from.0) * next * inv_len,
                                from.1 + (to.1 - from.1) * next * inv_len,
                            ),
                            width,
                            color,
                        );
                    }
                    if next <= at {
                        break;
                    }
                    at = next;
                }
                phase = (phase + length) % period;
            }
        }
    }
    fn text(&mut self, font: PlotFont, position: (f32, f32), text: &str, color: PlotColor);
    fn mark_opaque(&mut self) {}
}

pub fn plot_rect_with_top(width: f32, height: f32, top_padding: f32) -> PlotRect {
    let top = top_padding.max(12.0);
    PlotRect::from_min_max(
        70.0,
        top,
        (width - 12.0).max(71.0),
        (height - 30.0).max(top + 1.0),
    )
}

pub fn plot_rect(width: f32, height: f32) -> PlotRect {
    plot_rect_with_top(width, height, 12.0)
}

pub fn mini_rect(plot: PlotRect) -> PlotRect {
    PlotRect::from_min_max(
        plot.max_x - 154.0,
        plot.max_y - 64.0,
        plot.max_x - 10.0,
        plot.max_y - 10.0,
    )
}

pub fn format_tick_label(value: f64, step: f64) -> String {
    if value != 0.0 && (value.abs() >= 1e7 || value.abs() < 1e-5) {
        format!("{value:.2e}")
    } else {
        let digits = (1.0 - step.abs().max(1e-12).log10().floor()).clamp(0.0, 9.0) as usize;
        format!("{value:.digits$}")
    }
}

pub fn clip_segment(
    mut from: (f32, f32),
    mut to: (f32, f32),
    bounds: PlotRect,
) -> Option<((f32, f32), (f32, f32))> {
    if ![from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-dx, from.0 - bounds.min_x),
        (dx, bounds.max_x - from.0),
        (-dy, from.1 - bounds.min_y),
        (dy, bounds.max_y - from.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let ratio = q / p;
            if p < 0.0 {
                low = low.max(ratio);
            } else {
                high = high.min(ratio);
            }
            if low > high {
                return None;
            }
        }
    }
    to = (from.0 + high * dx, from.1 + high * dy);
    from = (from.0 + low * dx, from.1 + low * dy);
    Some((from, to))
}

fn simplify_polyline_into(
    points: &[(f32, f32)],
    tolerance: f32,
    keep: &mut Vec<bool>,
    pending: &mut Vec<(usize, usize)>,
    out: &mut Vec<(f32, f32)>,
) {
    out.clear();
    if points.len() < 3 {
        out.extend_from_slice(points);
        return;
    }
    keep.clear();
    keep.resize(points.len(), false);
    keep[0] = true;
    keep[points.len() - 1] = true;
    pending.clear();
    pending.reserve(points.len().div_ceil(64) + 64);
    for start in (0..points.len() - 1).step_by(64) {
        let end = (start + 64).min(points.len() - 1);
        keep[end] = true;
        pending.push((start, end));
    }
    let limit = tolerance * tolerance;
    while let Some((first, last)) = pending.pop() {
        let a = points[first];
        let b = points[last];
        let delta = (b.0 - a.0, b.1 - a.1);
        let len_sq = delta.0 * delta.0 + delta.1 * delta.1;
        let inv_len_sq = if len_sq > 0.0 { 1.0 / len_sq } else { 0.0 };
        let mut furthest = first;
        let mut distance = limit;
        for (index, point) in points.iter().enumerate().take(last).skip(first + 1) {
            let rel_x = point.0 - a.0;
            let rel_y = point.1 - a.1;
            let ratio = ((rel_x * delta.0 + rel_y * delta.1) * inv_len_sq).clamp(0.0, 1.0);
            let dx = rel_x - ratio * delta.0;
            let dy = rel_y - ratio * delta.1;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq > distance {
                distance = dist_sq;
                furthest = index;
            }
        }
        if furthest != first {
            keep[furthest] = true;
            if furthest > first + 1 {
                pending.push((first, furthest));
            }
            if last > furthest + 1 {
                pending.push((furthest, last));
            }
        }
    }
    out.reserve(points.len().min(512));
    for (&point, &retained) in points.iter().zip(keep.iter()) {
        if retained {
            out.push(point);
        }
    }
}

pub fn simplify_polyline(points: &[(f32, f32)], tolerance: f32) -> Vec<(f32, f32)> {
    let mut keep = Vec::new();
    let mut pending = Vec::new();
    let mut out = Vec::new();
    simplify_polyline_into(points, tolerance, &mut keep, &mut pending, &mut out);
    out
}

pub fn overview_bounds(curves: &[PlotCurve<'_>]) -> Option<((f64, f64), (f64, f64))> {
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = x;
    for point in curves
        .iter()
        .flat_map(|curve| curve.overview.iter())
        .filter(|point| point[0].is_finite() && point[1].is_finite())
    {
        x.0 = x.0.min(point[0]);
        x.1 = x.1.max(point[0]);
        y.0 = y.0.min(point[1]);
        y.1 = y.1.max(point[1]);
    }
    if x.1 <= x.0 {
        return None;
    }
    if y.1 <= y.0 {
        y.0 -= 0.5;
        y.1 += 0.5;
    } else {
        let margin = (y.1 - y.0) * 0.08;
        y.0 -= margin;
        y.1 += margin;
    }
    Some((x, y))
}

pub fn auto_bounds(
    points_iter: impl Iterator<Item = [f64; 2]>,
    nonnegative_y: bool,
) -> ((f64, f64), (f64, f64)) {
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = (f64::INFINITY, f64::NEG_INFINITY);
    for point in points_iter {
        if point[0].is_finite() {
            x.0 = x.0.min(point[0]);
            x.1 = x.1.max(point[0]);
        }
        if point[1].is_finite() {
            y.0 = y.0.min(point[1]);
            y.1 = y.1.max(point[1]);
        }
    }
    if !x.0.is_finite() || !x.1.is_finite() {
        x = (0.0, 1.0);
    } else if (x.1 - x.0).abs() < 1e-9 {
        x = (x.0 - 0.5, x.1 + 0.5);
    }
    if !y.0.is_finite() || !y.1.is_finite() {
        y = if nonnegative_y {
            (0.0, 1.0)
        } else {
            (-1.0, 1.0)
        };
    } else if (y.1 - y.0).abs() < 1e-9 {
        let pad = (y.0.abs() * 0.1).max(0.5);
        y = (if nonnegative_y { 0.0 } else { y.0 - pad }, y.1 + pad);
    } else {
        let margin = (y.1 - y.0) * 0.08;
        y = (if nonnegative_y { 0.0 } else { y.0 - margin }, y.1 + margin);
    }
    (x, y)
}

fn stroke_grid_dash(
    surface: &mut dyn PlotSurface,
    from: (f32, f32),
    to: (f32, f32),
    color: PlotColor,
) {
    surface.dashed_line(from, to, 0.6, (3.0, 4.0), color);
}

#[inline]
fn is_monotonic_x(points: &[[f64; 2]]) -> bool {
    points
        .windows(2)
        .all(|w| w[0][0].is_finite() && w[1][0].is_finite() && w[0][0] <= w[1][0])
}

#[inline]
fn visible_x_slice(points: &[[f64; 2]], x_range: (f64, f64)) -> (&[[f64; 2]], bool) {
    if points.len() < 4 || !is_monotonic_x(points) {
        return (points, points.len() < 4 && is_monotonic_x(points));
    }
    let i0 = points
        .partition_point(|pt| pt[0] < x_range.0)
        .saturating_sub(1);
    let i1 = (points.partition_point(|pt| pt[0] <= x_range.1) + 1).min(points.len());
    if i0 >= i1 {
        (&[], true)
    } else {
        (&points[i0..i1], true)
    }
}

fn nearest_finite_at_cursor(points: &[[f64; 2]], sorted_x: bool, cursor: f64) -> Option<[f64; 2]> {
    if points.is_empty() {
        return None;
    }
    if sorted_x {
        let idx = points.partition_point(|pt| pt[0] < cursor);
        let mut left = None;
        if idx > 0 {
            for i in (0..idx).rev() {
                if points[i][1].is_finite() {
                    left = Some(points[i]);
                    break;
                }
            }
        }
        let mut right = None;
        for pt in &points[idx..] {
            if pt[1].is_finite() {
                right = Some(*pt);
                break;
            }
        }
        return match (left, right) {
            (Some(l), Some(r)) => {
                if (l[0] - cursor).abs() <= (r[0] - cursor).abs() {
                    Some(l)
                } else {
                    Some(r)
                }
            }
            (Some(l), None) => Some(l),
            (None, Some(r)) => Some(r),
            (None, None) => None,
        };
    }
    points
        .iter()
        .copied()
        .filter(|pt| pt[1].is_finite())
        .min_by(|a, b| (a[0] - cursor).abs().total_cmp(&(b[0] - cursor).abs()))
}

fn build_clipped_path_runs(
    decimated: &[(f32, f32)],
    bounds: PlotRect,
    path_buf: &mut Vec<(f32, f32)>,
) {
    path_buf.clear();
    let mut last_end: Option<(f32, f32)> = None;
    for pair in decimated.windows(2) {
        if let Some((from, to)) = clip_segment(pair[0], pair[1], bounds) {
            let contiguous = last_end.is_some_and(|prev| {
                (prev.0 - from.0).abs() <= 0.05 && (prev.1 - from.1).abs() <= 0.05
            });
            if !contiguous {
                if !path_buf.is_empty() {
                    path_buf.push((f32::NAN, f32::NAN));
                }
                path_buf.push(from);
            }
            path_buf.push(to);
            last_end = Some(to);
        } else {
            last_end = None;
        }
    }
}

pub fn paint_panel(surface: &mut dyn PlotSurface, spec: &PlotPanelSpec<'_>) {
    let (width, height) = surface.size();
    let theme = surface.theme();
    let bounds = plot_rect_with_top(width, height, spec.top_padding);
    let font = PlotFont::mono(11.0);
    surface.fill_rect(
        PlotRect::from_xywh(0.0, 0.0, width, height),
        6.0,
        theme.surface,
    );
    surface.mark_opaque();

    let x_span = (spec.x_range.1 - spec.x_range.0).max(1e-12);
    let y_span = (spec.y_range.1 - spec.y_range.0).max(1e-12);
    let inv_x_span = 1.0 / x_span;
    let inv_y_span = 1.0 / y_span;

    for index in 0..=5 {
        let fraction = index as f64 / 5.0;
        let x = bounds.min_x + bounds.width() * fraction as f32;
        let y = bounds.max_y - bounds.height() * fraction as f32;
        if spec.grid {
            stroke_grid_dash(
                surface,
                (x, bounds.min_y),
                (x, bounds.max_y),
                theme.border.alpha(0.7),
            );
            stroke_grid_dash(
                surface,
                (bounds.min_x, y),
                (bounds.max_x, y),
                theme.border.alpha(0.7),
            );
        }
        let value = format_tick_label(spec.y_range.0 + y_span * fraction, y_span / 5.0);
        let text_width = surface.measure_text(font, &value);
        let y_offset = if index == 0 {
            9.0
        } else if index == 5 {
            3.0
        } else {
            6.0
        };
        surface.text(
            font,
            ((bounds.min_x - text_width - 8.0).max(0.0), y - y_offset),
            &value,
            theme.muted_foreground,
        );
    }

    let ticks = spec.x_ticks.max(1);
    for index in 0..=ticks {
        let fraction = index as f64 / ticks as f64;
        let x = bounds.min_x + bounds.width() * fraction as f32;
        let x_val = spec.x_range.0 + x_span * fraction;
        let step = x_span / ticks as f64;
        let rows = match spec.x_label_formatter {
            Some(formatter) => formatter(x_val, step),
            None => vec![format_tick_label(x_val, step)],
        };
        for (row, label_text) in rows.iter().enumerate() {
            let label_width = surface.measure_text(font, label_text);
            let label_x = if index == 0 {
                bounds.min_x
            } else if index == ticks {
                (bounds.max_x - label_width).max(bounds.min_x)
            } else {
                (x - label_width * 0.5).clamp(bounds.min_x, (width - label_width).max(bounds.min_x))
            };
            surface.text(
                font,
                (label_x, bounds.max_y + 6.0 + row as f32 * 12.0),
                label_text,
                theme.muted_foreground,
            );
        }
    }

    if !spec.unit.is_empty() {
        let unit_font = PlotFont::ui(10.0);
        let unit_w = surface.measure_text(unit_font, spec.unit);
        surface.text(
            unit_font,
            (
                (bounds.max_x - unit_w).max(bounds.min_x),
                bounds.min_y - 12.0,
            ),
            spec.unit,
            theme.muted_foreground,
        );
    }
    if !spec.y_unit.is_empty() {
        surface.text(
            PlotFont::ui(10.0),
            (8.0, (bounds.min_y - 12.0).max(0.0)),
            spec.y_unit,
            theme.muted_foreground,
        );
    }

    let bw = bounds.width();
    let bh = bounds.height();
    let project = |sample: [f64; 2]| {
        (
            bounds.min_x + ((sample[0] - spec.x_range.0) * inv_x_span) as f32 * bw,
            bounds.max_y - ((sample[1] - spec.y_range.0) * inv_y_span) as f32 * bh,
        )
    };

    let mut projected = Vec::new();
    let mut keep_buf = Vec::new();
    let mut pending_buf = Vec::new();
    let mut simplified = Vec::new();
    let mut path_buf = Vec::new();
    let mut sorted_flags = Vec::with_capacity(spec.curves.len());

    for curve in spec.curves {
        let (vis_pts, sorted_x) = visible_x_slice(curve.points, spec.x_range);
        sorted_flags.push(sorted_x);

        projected.clear();
        projected.reserve(vis_pts.len());
        for &pt in vis_pts {
            projected.push(project(pt));
        }
        let decimated: &[(f32, f32)] = if curve.spectrum {
            &projected
        } else {
            simplify_polyline_into(
                &projected,
                0.3,
                &mut keep_buf,
                &mut pending_buf,
                &mut simplified,
            );
            &simplified
        };
        build_clipped_path_runs(decimated, bounds, &mut path_buf);
        if !path_buf.is_empty() {
            surface.polyline_path(&path_buf, curve.width, curve.pattern, curve.color);
        }

        if let Some(size) = curve.point_size {
            let radius = size * 0.5;
            let mut previous: Option<(f32, f32)> = None;
            for &sample in vis_pts {
                if !sample.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let (x, y) = project(sample);
                if !bounds.contains(x, y) || previous.is_some_and(|prev| (x - prev.0).abs() < size)
                {
                    continue;
                }
                surface.fill_rect(
                    PlotRect::from_xywh(x - radius, y - radius, size, size),
                    radius,
                    curve.color,
                );
                previous = Some((x, y));
            }
        }
    }

    if let Some(cursor) = spec
        .cursor
        .filter(|x| *x >= spec.x_range.0 && *x <= spec.x_range.1)
    {
        let x = project([cursor, 0.0]).0;
        surface.line(
            (x, bounds.min_y),
            (x, bounds.max_y),
            1.0,
            theme.muted_foreground.alpha(0.7),
        );
        for (idx, curve) in spec.curves.iter().enumerate() {
            let sorted_x = sorted_flags.get(idx).copied().unwrap_or(false);
            if let Some(nearest) = nearest_finite_at_cursor(curve.points, sorted_x, cursor) {
                let (cx, cy) = project(nearest);
                if bounds.contains(cx, cy) {
                    surface.fill_rect(
                        PlotRect::from_xywh(cx - 4.0, cy - 4.0, 8.0, 8.0),
                        4.0,
                        theme.surface,
                    );
                    surface.fill_rect(
                        PlotRect::from_xywh(cx - 2.5, cy - 2.5, 5.0, 5.0),
                        2.5,
                        curve.color,
                    );
                }
            }
        }
    }

    if spec.minimap && width > 360.0 && height > 160.0 {
        let map = mini_rect(bounds);
        if let Some((ox, oy)) = overview_bounds(spec.curves) {
            surface.fill_rect(
                PlotRect::from_xywh(
                    map.min_x - 1.0,
                    map.min_y - 1.0,
                    map.width() + 2.0,
                    map.height() + 2.0,
                ),
                4.0,
                theme.border,
            );
            surface.fill_rect(
                PlotRect::from_xywh(map.min_x, map.min_y, map.width(), map.height()),
                3.0,
                theme.surface.alpha(0.94),
            );
            let inv_ox_span = 1.0 / (ox.1 - ox.0).max(1e-12);
            let inv_oy_span = 1.0 / (oy.1 - oy.0).max(1e-12);
            let mw = map.width();
            let mh = map.height();
            let map_project = |sample: [f64; 2]| {
                (
                    map.min_x + ((sample[0] - ox.0) * inv_ox_span) as f32 * mw,
                    map.max_y - ((sample[1] - oy.0) * inv_oy_span) as f32 * mh,
                )
            };
            for curve in spec.curves {
                projected.clear();
                projected.reserve(curve.overview.len());
                for &pt in curve.overview {
                    projected.push(map_project(pt));
                }
                simplify_polyline_into(
                    &projected,
                    0.3,
                    &mut keep_buf,
                    &mut pending_buf,
                    &mut simplified,
                );
                build_clipped_path_runs(&simplified, map, &mut path_buf);
                if !path_buf.is_empty() {
                    surface.polyline_path(
                        &path_buf,
                        0.8,
                        LinePattern::Solid,
                        curve.color.alpha(0.8),
                    );
                }
            }
            let left = map_project([spec.x_range.0, oy.0])
                .0
                .clamp(map.min_x, map.max_x);
            let right = map_project([spec.x_range.1, oy.0])
                .0
                .clamp(map.min_x, map.max_x);
            surface.fill_rect(
                PlotRect::from_xywh(left, map.min_y, (right - left).max(2.0), map.height()),
                0.0,
                theme.accent.alpha(0.14),
            );
            surface.line((left, map.min_y), (left, map.max_y), 1.0, theme.accent);
            surface.line((right, map.min_y), (right, map.max_y), 1.0, theme.accent);
        }
    }
}
