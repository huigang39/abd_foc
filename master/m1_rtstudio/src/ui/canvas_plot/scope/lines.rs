use super::*;
use std::cell::RefCell;

thread_local! {
    static SCRATCH_PROJECTION: RefCell<Projection> = RefCell::new(Projection::default());
}

pub(super) fn with_scratch_projection<R>(f: impl FnOnce(&mut Projection) -> R) -> R {
    SCRATCH_PROJECTION.with(|slot| f(&mut slot.borrow_mut()))
}

#[derive(Default)]
pub(super) struct Projection {
    points: Vec<(f32, f32)>,
    keep: Vec<bool>,
    stack: Vec<(usize, usize)>,
    segments: Vec<((f32, f32), (f32, f32))>,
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
                self.segments.clear();
                {
                    let Self {
                        points,
                        keep,
                        stack,
                        segments,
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
                            for (i, pt) in points.iter().enumerate().take(last).skip(first + 1) {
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
                            if let Some(seg) = clip_seg(prev, point, min_x, min_y, max_x, max_y) {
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
}
