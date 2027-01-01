use super::*;
use std::cell::RefCell;

thread_local! {
    static SCRATCH_PROJECTION: RefCell<Projection> = RefCell::new(Projection::default());
}

pub(super) fn with_scratch_projection<R>(f: impl FnOnce(&mut Projection) -> R) -> R {
    SCRATCH_PROJECTION.with(|slot| f(&mut slot.borrow_mut()))
}

#[derive(Clone, Copy)]
struct ColumnSpan {
    x_mid: f32,
    y_top: f32,
    y_bot: f32,
}

impl ColumnSpan {
    const EMPTY: Self = Self {
        x_mid: 0.0,
        y_top: f32::INFINITY,
        y_bot: f32::NEG_INFINITY,
    };

    #[inline]
    fn is_valid(self) -> bool {
        self.y_top <= self.y_bot
    }
}

const RIBBON_TILE_COLS: usize = 16;

struct RibbonBatch {
    painter: Painter,
    open: bool,
    cols_in_batch: usize,
}

impl RibbonBatch {
    fn new(painter: Painter) -> Self {
        Self {
            painter,
            open: false,
            cols_in_batch: 0,
        }
    }

    fn prepare(&mut self, add_cols: usize) {
        if self.open && self.cols_in_batch + add_cols > RIBBON_TILE_COLS {
            self.painter = std::mem::take(&mut self.painter).fill();
            self.open = false;
            self.cols_in_batch = 0;
        }
        if !self.open {
            self.painter = std::mem::take(&mut self.painter).begin_path();
            self.open = true;
        }
        self.cols_in_batch += add_cols;
    }

    fn finish(mut self) -> Painter {
        if self.open {
            self.painter = self.painter.fill();
        }
        self.painter
    }
}

fn append_tiled_ribbon_run(
    batch: &mut RibbonBatch,
    columns: &[ColumnSpan],
    half_pad: f32,
    [min_x, min_y, max_x, max_y]: [f32; 4],
) {
    let n = columns.len();
    if n == 0 {
        return;
    }
    let x_run_left = (columns[0].x_mid - 0.55).max(min_x);
    let x_run_right = (columns[n - 1].x_mid + 0.55).min(max_x);
    let top_at = |idx: usize| (columns[idx].y_top - half_pad).clamp(min_y, max_y);
    let bot_at = |idx: usize| {
        let yt = top_at(idx);
        (columns[idx].y_bot + half_pad)
            .clamp(min_y, max_y)
            .max(yt + 0.45)
    };

    if n == 1 {
        batch.prepare(1);
        let yt = top_at(0);
        let yb = bot_at(0);
        batch.painter = std::mem::take(&mut batch.painter)
            .move_to(x_run_left, yt)
            .line_to(x_run_right, yt)
            .line_to(x_run_right, yb)
            .line_to(x_run_left, yb)
            .close_path();
        return;
    }

    let seam = |boundary: usize| -> (f32, f32, f32) {
        if boundary == 0 {
            (x_run_left, top_at(0), bot_at(0))
        } else if boundary >= n {
            (x_run_right, top_at(n - 1), bot_at(n - 1))
        } else {
            (
                0.5 * (columns[boundary - 1].x_mid + columns[boundary].x_mid),
                0.5 * (top_at(boundary - 1) + top_at(boundary)),
                0.5 * (bot_at(boundary - 1) + bot_at(boundary)),
            )
        }
    };

    for tile_start in (0..n).step_by(RIBBON_TILE_COLS) {
        let tile_end = (tile_start + RIBBON_TILE_COLS).min(n);
        batch.prepare(tile_end - tile_start);
        let (xl, yt_l, yb_l) = seam(tile_start);
        let (xr, yt_r, yb_r) = seam(tile_end);
        let k_first = if tile_start == 0 { 1 } else { tile_start };
        let k_last_excl = if tile_end == n { n - 1 } else { tile_end };

        let mut p = std::mem::take(&mut batch.painter).move_to(xl, yt_l);
        let mut prev_y = yt_l;
        for k in k_first..k_last_excl {
            let y = top_at(k);
            let next_y = if k + 1 < k_last_excl {
                top_at(k + 1)
            } else {
                yt_r
            };
            if (y - prev_y).abs() < 0.12 && (next_y - y).abs() < 0.12 {
                continue;
            }
            p = p.line_to(columns[k].x_mid, y);
            prev_y = y;
        }
        if tile_end < n || (yt_r - prev_y).abs() >= 0.01 || xr > xl {
            p = p.line_to(xr, yt_r);
        }

        p = p.line_to(xr, yb_r);
        let mut prev_bot = yb_r;
        for k in (k_first..k_last_excl).rev() {
            let y = bot_at(k);
            let next_y = if k > k_first { bot_at(k - 1) } else { yb_l };
            if (y - prev_bot).abs() < 0.12 && (next_y - y).abs() < 0.12 {
                continue;
            }
            p = p.line_to(columns[k].x_mid, y);
            prev_bot = y;
        }
        batch.painter = p.line_to(xl, yb_l).close_path();
    }
}

#[derive(Default)]
pub(super) struct Projection {
    points: Vec<(f32, f32)>,
    keep: Vec<bool>,
    stack: Vec<(usize, usize)>,
    segments: Vec<((f32, f32), (f32, f32))>,
    columns: Vec<ColumnSpan>,
}

impl Projection {
    pub(super) fn project(&mut self, points: impl Iterator<Item = (f32, f32)>) {
        self.points.clear();
        self.points.extend(points);
    }

    pub(super) fn simplified(&mut self, tol: f32) -> impl Iterator<Item = (f32, f32)> + '_ {
        let Self {
            points,
            keep,
            stack,
            ..
        } = self;
        keep.clear();
        keep.resize(points.len(), points.len() < 3);
        stack.clear();
        if points.len() >= 3 {
            stack.reserve(points.len().div_ceil(64) + 64);
            keep[0] = true;
            keep[points.len() - 1] = true;
            for start in (0..points.len() - 1).step_by(64) {
                let end = (start + 64).min(points.len() - 1);
                keep[end] = true;
                stack.push((start, end));
            }
            let limit = tol * tol;
            while let Some((first, last)) = stack.pop() {
                let a = points[first];
                let b = points[last];
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len_sq = dx * dx + dy * dy;
                let inv_len_sq = if len_sq > 0.0 { 1.0 / len_sq } else { 0.0 };
                let mut best_i = first;
                let mut best_d = limit;
                for (i, pt) in points.iter().enumerate().take(last).skip(first + 1) {
                    let t = (((pt.0 - a.0) * dx + (pt.1 - a.1) * dy) * inv_len_sq).clamp(0.0, 1.0);
                    let (ex, ey) = (pt.0 - a.0 - t * dx, pt.1 - a.1 - t * dy);
                    let d = ex * ex + ey * ey;
                    if d > best_d {
                        best_d = d;
                        best_i = i;
                    }
                }
                if best_i != first {
                    keep[best_i] = true;
                    if best_i > first + 1 {
                        stack.push((first, best_i));
                    }
                    if last > best_i + 1 {
                        stack.push((best_i, last));
                    }
                }
            }
        }
        points
            .iter()
            .zip(keep.iter())
            .filter_map(|(&p, &show)| show.then_some(p))
    }

    fn build_column_spans(
        points: &[(f32, f32)],
        columns: &mut Vec<ColumnSpan>,
        [min_x, min_y, max_x, max_y]: [f32; 4],
    ) -> bool {
        let plot_w = (max_x - min_x).max(1.0);
        let cols_n = (plot_w.ceil() as usize).clamp(1, 8192);
        columns.clear();
        columns.resize(cols_n, ColumnSpan::EMPTY);
        let inv_col_w = cols_n as f32 / plot_w;
        let col_w = plot_w / cols_n as f32;
        let mut any_valid = false;

        let mut iter = points.iter().copied();
        let Some(mut prev) = iter.next() else {
            return false;
        };
        for point in iter {
            if let Some((mut a, mut b)) = clip_seg(prev, point, min_x, min_y, max_x, max_y) {
                if a.0 > b.0 {
                    std::mem::swap(&mut a, &mut b);
                }
                let c0 = (((a.0 - min_x) * inv_col_w).max(0.0) as usize).min(cols_n - 1);
                let c1 = (((b.0 - min_x) * inv_col_w).max(0.0) as usize).min(cols_n - 1);
                if c0 == c1 {
                    let slot = &mut columns[c0];
                    if !slot.is_valid() {
                        slot.x_mid = 0.5 * (a.0 + b.0);
                    }
                    slot.y_top = slot.y_top.min(a.1.min(b.1));
                    slot.y_bot = slot.y_bot.max(a.1.max(b.1));
                    any_valid = true;
                } else {
                    let dx = (b.0 - a.0).max(1e-6);
                    for (c, slot) in columns.iter_mut().enumerate().take(c1 + 1).skip(c0) {
                        let x_l = if c == c0 {
                            a.0
                        } else {
                            min_x + c as f32 * col_w
                        };
                        let x_r = if c == c1 {
                            b.0
                        } else {
                            min_x + (c + 1) as f32 * col_w
                        };
                        let tl = ((x_l - a.0) / dx).clamp(0.0, 1.0);
                        let tr = ((x_r - a.0) / dx).clamp(0.0, 1.0);
                        let yl = a.1 + tl * (b.1 - a.1);
                        let yr = a.1 + tr * (b.1 - a.1);
                        if !slot.is_valid() {
                            slot.x_mid = 0.5 * (x_l + x_r);
                        }
                        slot.y_top = slot.y_top.min(yl.min(yr));
                        slot.y_bot = slot.y_bot.max(yl.max(yr));
                    }
                    any_valid = true;
                }
            }
            prev = point;
        }
        any_valid
    }

    fn inspect_density(&self, [min_x, min_y, max_x, max_y]: [f32; 4], threshold_mult: f32) -> bool {
        if self.points.len() < 96 {
            return false;
        }
        let plot_w = (max_x - min_x).max(1.0);
        let plot_h = (max_y - min_y).max(1.0);
        let y_lo = min_y - plot_h;
        let y_hi = max_y + plot_h;
        let limit = plot_w * threshold_mult;
        let mut approx_arc = 0.0_f32;
        let mut prev_pt: Option<(f32, f32)> = None;
        for &(x, y) in &self.points {
            if x.is_finite() && y.is_finite() {
                if let Some((px, py)) = prev_pt {
                    if x < px - 0.05 {
                        return false;
                    }
                    approx_arc +=
                        (x - px).abs() + (y.clamp(y_lo, y_hi) - py.clamp(y_lo, y_hi)).abs();
                }
                prev_pt = Some((x, y));
            } else {
                prev_pt = None;
            }
        }
        approx_arc > limit
    }

    pub(super) fn draw_overview_curve(
        &mut self,
        mut p: Painter,
        bounds: [f32; 4],
        rgb: [u8; 3],
        alpha: f32,
    ) -> Painter {
        if self.points.len() < 2 {
            return p;
        }
        if self.inspect_density(bounds, 3.2)
            && Self::build_column_spans(&self.points, &mut self.columns, bounds)
        {
            let mut batch = RibbonBatch::new(p.fill_style(rgba_c(rgb[0], rgb[1], rgb[2], alpha)));
            let n = self.columns.len();
            let mut idx = 0usize;
            while idx < n {
                while idx < n && !self.columns[idx].is_valid() {
                    idx += 1;
                }
                if idx >= n {
                    break;
                }
                let start = idx;
                while idx < n && self.columns[idx].is_valid() {
                    idx += 1;
                }
                append_tiled_ribbon_run(&mut batch, &self.columns[start..idx], 0.55, bounds);
            }
            return batch.finish();
        }

        p = p
            .stroke_style(rgba_c(rgb[0], rgb[1], rgb[2], alpha))
            .line_width(1.0)
            .begin_path();
        for (i, (px_x, px_y)) in self.simplified(0.35).enumerate() {
            if i == 0 {
                p = p.move_to(px_x, px_y);
            } else {
                p = p.line_to(px_x, px_y);
            }
        }
        p.stroke()
    }

    pub(super) fn draw(
        &mut self,
        mut p: Painter,
        curves: &[ScopeCurve],
        [min_x, min_y, max_x, max_y]: [f32; 4],
        x_clip: Option<(f64, f64)>,
        is_dark: bool,
        project: impl Fn(bool, f64, f64) -> (f32, f32),
    ) -> Painter {
        let glow_enabled = curves.len() <= 8;
        let bounds = [min_x, min_y, max_x, max_y];
        for c in curves {
            if c.points.is_empty() {
                continue;
            }
            let slice = if let Some((x0, x1)) = x_clip
                && c.points.len() > 64
            {
                let start = c.points.partition_point(|pt| pt[0] < x0).saturating_sub(1);
                let end = (c.points.partition_point(|pt| pt[0] <= x1) + 1).min(c.points.len());
                if start < end {
                    &c.points[start..end]
                } else {
                    &[][..]
                }
            } else {
                c.points.as_slice()
            };
            if slice.is_empty() {
                continue;
            }
            self.project(slice.iter().map(|&[x, y]| project(c.right_axis, x, y)));
            if self.points.len() >= 2 && c.line_width > 0.0 {
                if self.inspect_density(bounds, 4.5) {
                    if Self::build_column_spans(&self.points, &mut self.columns, bounds) {
                        let half_core = (c.line_width * 0.5).max(0.55);
                        let n = self.columns.len();
                        if glow_enabled && c.pattern == CurvePattern::Solid {
                            let half_glow = half_core + 1.4;
                            let mut glow_batch = RibbonBatch::new(p.fill_style(rgba_c(
                                c.rgb[0],
                                c.rgb[1],
                                c.rgb[2],
                                if is_dark { 0.16 } else { 0.10 },
                            )));
                            let mut idx = 0usize;
                            while idx < n {
                                while idx < n && !self.columns[idx].is_valid() {
                                    idx += 1;
                                }
                                if idx >= n {
                                    break;
                                }
                                let start = idx;
                                while idx < n && self.columns[idx].is_valid() {
                                    idx += 1;
                                }
                                append_tiled_ribbon_run(
                                    &mut glow_batch,
                                    &self.columns[start..idx],
                                    half_glow,
                                    bounds,
                                );
                            }
                            p = glow_batch.finish();
                        }

                        let mut core_batch =
                            RibbonBatch::new(p.fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2])));
                        let col_active = |col_idx: usize| -> bool {
                            match c.pattern {
                                CurvePattern::Solid => true,
                                CurvePattern::Dashed => (col_idx % 11) < 7,
                                CurvePattern::Dotted => (col_idx % 6) < 2,
                            }
                        };
                        let mut idx = 0usize;
                        while idx < n {
                            while idx < n && (!self.columns[idx].is_valid() || !col_active(idx)) {
                                idx += 1;
                            }
                            if idx >= n {
                                break;
                            }
                            let start = idx;
                            while idx < n && self.columns[idx].is_valid() && col_active(idx) {
                                idx += 1;
                            }
                            append_tiled_ribbon_run(
                                &mut core_batch,
                                &self.columns[start..idx],
                                half_core,
                                bounds,
                            );
                        }
                        p = core_batch.finish();

                        if glow_enabled
                            && c.pattern == CurvePattern::Solid
                            && c.point_size < 1.0
                            && let Some(&(lx, ly)) = self.points.last()
                            && lx >= min_x
                            && lx <= max_x
                            && ly >= min_y
                            && ly <= max_y
                        {
                            p = p
                                .fill_style(rgba_c(
                                    c.rgb[0],
                                    c.rgb[1],
                                    c.rgb[2],
                                    if is_dark { 0.24 } else { 0.16 },
                                ))
                                .begin_path()
                                .round_rect(rect_bounds(lx - 3.8, ly - 3.8, 7.6, 7.6), px(3.8))
                                .fill()
                                .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                                .begin_path()
                                .round_rect(rect_bounds(lx - 1.9, ly - 1.9, 3.8, 3.8), px(1.9))
                                .fill();
                        }
                    }
                } else {
                    self.segments.clear();
                    {
                        let Self {
                            points,
                            keep,
                            stack,
                            segments,
                            ..
                        } = self;
                        keep.clear();
                        keep.resize(points.len(), points.len() < 3);
                        stack.clear();
                        if points.len() >= 3 {
                            stack.reserve(points.len().div_ceil(64) + 64);
                            keep[0] = true;
                            keep[points.len() - 1] = true;
                            for start in (0..points.len() - 1).step_by(64) {
                                let end = (start + 64).min(points.len() - 1);
                                keep[end] = true;
                                stack.push((start, end));
                            }
                            let limit = 0.09_f32;
                            while let Some((first, last)) = stack.pop() {
                                let a = points[first];
                                let b = points[last];
                                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                                let len_sq = dx * dx + dy * dy;
                                let inv_len_sq = if len_sq > 0.0 { 1.0 / len_sq } else { 0.0 };
                                let mut best_i = first;
                                let mut best_d = limit;
                                for (i, pt) in points.iter().enumerate().take(last).skip(first + 1)
                                {
                                    let t = (((pt.0 - a.0) * dx + (pt.1 - a.1) * dy) * inv_len_sq)
                                        .clamp(0.0, 1.0);
                                    let (ex, ey) = (pt.0 - a.0 - t * dx, pt.1 - a.1 - t * dy);
                                    let d = ex * ex + ey * ey;
                                    if d > best_d {
                                        best_d = d;
                                        best_i = i;
                                    }
                                }
                                if best_i != first {
                                    keep[best_i] = true;
                                    if best_i > first + 1 {
                                        stack.push((first, best_i));
                                    }
                                    if last > best_i + 1 {
                                        stack.push((best_i, last));
                                    }
                                }
                            }
                        }
                        let mut visible = points
                            .iter()
                            .zip(keep.iter())
                            .filter_map(|(&pt, &show)| show.then_some(pt));
                        if let Some(mut prev) = visible.next() {
                            for point in visible {
                                if let Some(seg) = clip_seg(prev, point, min_x, min_y, max_x, max_y)
                                {
                                    segments.push(seg);
                                }
                                prev = point;
                            }
                        }
                    }

                    if !self.segments.is_empty() {
                        if glow_enabled && c.pattern == CurvePattern::Solid {
                            p = p
                                .stroke_style(rgba_c(
                                    c.rgb[0],
                                    c.rgb[1],
                                    c.rgb[2],
                                    if is_dark { 0.16 } else { 0.10 },
                                ))
                                .line_width(c.line_width + 2.8)
                                .line_cap(LineCap::Round)
                                .line_join(LineJoin::Round)
                                .begin_path();
                            let mut prev_end: Option<(f32, f32)> = None;
                            for &(a, b) in &self.segments {
                                let cont = prev_end.is_some_and(|pe| {
                                    (pe.0 - a.0).abs() < 0.25 && (pe.1 - a.1).abs() < 0.25
                                });
                                if !cont {
                                    p = p.move_to(a.0, a.1);
                                }
                                p = p.line_to(b.0, b.1);
                                prev_end = Some(b);
                            }
                            p = p.stroke();
                        }

                        p = p
                            .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                            .line_width(c.line_width)
                            .line_cap(LineCap::Round)
                            .line_join(LineJoin::Round);
                        match c.pattern {
                            CurvePattern::Solid => {}
                            CurvePattern::Dashed => {
                                p = p.line_dash(&[px(7.0), px(4.0)]);
                            }
                            CurvePattern::Dotted => {
                                p = p.line_dash(&[px(1.6), px(4.2)]);
                            }
                        }
                        p = p.begin_path();
                        let mut prev_end: Option<(f32, f32)> = None;
                        for &(a, b) in &self.segments {
                            let cont = prev_end.is_some_and(|pe| {
                                (pe.0 - a.0).abs() < 0.25 && (pe.1 - a.1).abs() < 0.25
                            });
                            if !cont {
                                p = p.move_to(a.0, a.1);
                            }
                            p = p.line_to(b.0, b.1);
                            prev_end = Some(b);
                        }
                        p = p.stroke().line_dash(&[]);

                        if glow_enabled
                            && c.pattern == CurvePattern::Solid
                            && c.point_size < 1.0
                            && let Some(&(lx, ly)) = self.points.last()
                            && lx >= min_x
                            && lx <= max_x
                            && ly >= min_y
                            && ly <= max_y
                        {
                            p = p
                                .fill_style(rgba_c(
                                    c.rgb[0],
                                    c.rgb[1],
                                    c.rgb[2],
                                    if is_dark { 0.24 } else { 0.16 },
                                ))
                                .begin_path()
                                .round_rect(rect_bounds(lx - 3.8, ly - 3.8, 7.6, 7.6), px(3.8))
                                .fill()
                                .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                                .begin_path()
                                .round_rect(rect_bounds(lx - 1.9, ly - 1.9, 3.8, 3.8), px(1.9))
                                .fill();
                        }
                    }
                }
            }

            if c.point_size >= 1.0 {
                let step = (self.points.len() / 512).max(1);
                let d = c.point_size;
                let r = d * 0.5;
                p = p.fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]));
                for &(sx, sy) in self.points.iter().step_by(step) {
                    if sx >= min_x && sx <= max_x && sy >= min_y && sy <= max_y {
                        p = p
                            .begin_path()
                            .round_rect(rect_bounds(sx - r, sy - r, d, d), px(r))
                            .fill();
                    }
                }
            }
        }

        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_reuses_storage_and_clears_old_peaks() {
        let mut work = Projection::default();
        work.project((0..1024).map(|x| (x as f32, if x == 37 { 4.0 } else { 0.0 })));
        assert!(work.simplified(0.3).any(|p| p == (37., 4.)));
        let storage = |w: &Projection| (w.points.capacity(), w.keep.capacity(), w.stack.capacity());
        let initial = storage(&work);
        work.project((0..64).map(|i| (i as f32, 1.)));
        assert_eq!(
            work.simplified(0.3).collect::<Vec<_>>(),
            [(0., 1.), (63., 1.)]
        );
        assert_eq!(storage(&work), initial);
        work.project(std::iter::empty());
        assert_eq!(work.simplified(0.3).count(), 0);
    }

    #[test]
    fn clipping_preserves_visible_segments_and_rejects_invalid_coordinates() {
        let clip = |a, b| clip_seg(a, b, 0., 0., 10., 10.);
        let segment = ((1., 2.), (10., 0.));
        assert_eq!(clip(segment.0, segment.1), Some(segment));
        assert_eq!(clip((-1., 6.), (1., 4.)), Some(((0., 5.), (1., 4.))));
        assert_eq!(clip((0., f32::NAN), (1., 1.)), None);
        assert_eq!(clip((-1., 2.), (-1., 10.)), None);
    }

    #[test]
    fn draw_reuses_segment_buffer_across_glow_and_core_frames() {
        let curve = ScopeCurve {
            source_col: 0,
            normalization: None,
            label: "iq".into(),
            unit: "A".into(),
            rgb: [96, 178, 255],
            right_axis: false,
            pattern: CurvePattern::Solid,
            line_width: 1.6,
            point_size: 0.0,
            points: (0..512)
                .map(|i| [f64::from(i) * 0.002, (f64::from(i) * 0.05).sin()])
                .collect(),
            overview: Vec::new(),
            latest: None,
        };
        let mut work = Projection::default();
        let _ = work.draw(
            Painter::new(),
            std::slice::from_ref(&curve),
            [0.0, 0.0, 800.0, 300.0],
            None,
            true,
            |_, x, y| (x as f32 * 780.0, 150.0 - y as f32 * 120.0),
        );
        let cap_after_first = (
            work.points.capacity(),
            work.keep.capacity(),
            work.stack.capacity(),
            work.segments.capacity(),
        );
        assert!(cap_after_first.3 > 0);
        for dark_mode in [false, true] {
            let _ = work.draw(
                Painter::new(),
                std::slice::from_ref(&curve),
                [0.0, 0.0, 800.0, 300.0],
                None,
                dark_mode,
                |_, x, y| (x as f32 * 780.0, 150.0 - y as f32 * 120.0),
            );
            assert_eq!(
                (
                    work.points.capacity(),
                    work.keep.capacity(),
                    work.stack.capacity(),
                    work.segments.capacity(),
                ),
                cap_after_first
            );
        }
    }

    #[test]
    fn dense_oscillating_curves_consolidate_to_filled_ribbons_without_dash_explosion() {
        use nsh_core::canvas::CanvasOp;

        let make_dense = |pattern: CurvePattern| ScopeCurve {
            source_col: 1,
            normalization: None,
            label: "id".into(),
            unit: "A".into(),
            rgb: [129, 140, 248],
            right_axis: false,
            pattern,
            line_width: 1.85,
            point_size: 0.0,
            points: (0..4800)
                .map(|i| {
                    let t = i as f64 / 4800.0;
                    let y = match i % 4 {
                        0 => 0.0,
                        1 => 1.0,
                        2 => -1.0,
                        _ => 0.05,
                    };
                    [t, y]
                })
                .collect(),
            overview: Vec::new(),
            latest: None,
        };

        let curves = [
            make_dense(CurvePattern::Solid),
            make_dense(CurvePattern::Dashed),
            make_dense(CurvePattern::Dotted),
        ];
        let mut work = Projection::default();
        let drawing = work
            .draw(
                Painter::new(),
                &curves,
                [40.0, 20.0, 1240.0, 420.0],
                None,
                true,
                |_, x, y| (40.0 + x as f32 * 1200.0, 220.0 - y as f32 * 180.0),
            )
            .finish();

        let stroke_count = drawing
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::Stroke(_)))
            .count();
        let fill_count = drawing
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::Fill(_, _)))
            .count();
        let dash_ops = drawing
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::LineDash(d) if !d.is_empty()))
            .count();

        assert_eq!(stroke_count, 0);
        assert_eq!(dash_ops, 0);
        assert!(fill_count >= 120);
        assert!(drawing.ops.len() < 8000);

        let comb_curve = ScopeCurve {
            source_col: 2,
            normalization: None,
            label: "vel".into(),
            unit: "rpm".into(),
            rgb: [59, 130, 246],
            right_axis: false,
            pattern: CurvePattern::Solid,
            line_width: 1.85,
            point_size: 0.0,
            points: (0..4400)
                .map(|i| {
                    let t = i as f64 / 4400.0;
                    let y = (t * 207.0 * std::f64::consts::TAU).sin();
                    [t, y]
                })
                .collect(),
            overview: Vec::new(),
            latest: None,
        };
        let comb_drawing = work
            .draw(
                Painter::new(),
                std::slice::from_ref(&comb_curve),
                [40.0, 20.0, 1140.0, 540.0],
                None,
                false,
                |_, x, y| (40.0 + x as f32 * 1100.0, 280.0 - y as f32 * 240.0),
            )
            .finish();
        let mut max_path_ops = 0usize;
        let mut cur_path_ops = 0usize;
        for op in &comb_drawing.ops {
            match op {
                CanvasOp::BeginPath => cur_path_ops = 0,
                CanvasOp::Path(_) => cur_path_ops += 1,
                CanvasOp::Fill(_, _) => {
                    max_path_ops = max_path_ops.max(cur_path_ops);
                    cur_path_ops = 0;
                }
                _ => {}
            }
        }
        assert!(
            max_path_ops <= 40,
            "expected tiled ribbon paths <= 40 ops per fill, got {max_path_ops}"
        );

        let cols_cap = work.columns.capacity();
        assert!(cols_cap >= 1200);
        let _ = work.draw(
            Painter::new(),
            &curves,
            [40.0, 20.0, 1240.0, 420.0],
            None,
            false,
            |_, x, y| (40.0 + x as f32 * 1200.0, 220.0 - y as f32 * 180.0),
        );
        assert_eq!(work.columns.capacity(), cols_cap);
    }
}
