use crate::{
    app::scope::{PlotAxes, ScopeDomain, ScopeMode, ScopeView},
    gui::{self, Ui},
};
use rtcore::Sample;
use rtscope::{LinePattern, Signal, Signals};
use rtui::{Color, Font, Painter, Sizing};
use std::{collections::VecDeque, sync::Arc};

const STATISTICS_ROW_HEIGHT: f32 = 28.0;
const STATISTICS_VISIBLE_ROWS: usize = 12;

pub(crate) enum Analysis<'a> {
    Raw(&'a VecDeque<Sample>),
    Shared(&'a Arc<VecDeque<Sample>>),
}

#[derive(Clone, Copy)]
pub(crate) enum Display<'a> {
    History(&'a VecDeque<Sample>),
    Frozen(&'a VecDeque<Sample>),
}

struct Curve {
    label: String,
    points: Vec<[f64; 2]>,
    overview: Vec<[f64; 2]>,
    color: Color,
    width: f32,
    pattern: LinePattern,
    point_size: Option<f32>,
    spectrum: bool,
}
#[derive(Clone, Copy)]
struct Drag {
    origin: (f32, f32),
    last: (f32, f32),
    area: u8,
    boxed: bool,
    secondary: bool,
}
fn plot_rect(width: f32, height: f32) -> gui::Rect {
    gui::Rect::from_min_max(
        gui::pos2(70.0, 12.0),
        gui::pos2((width - 12.0).max(71.0), (height - 30.0).max(13.0)),
    )
}
fn label(value: f64, step: f64) -> String {
    if value != 0.0 && (value.abs() >= 1e7 || value.abs() < 1e-5) {
        format!("{value:.2e}")
    } else {
        let digits = (1.0 - step.abs().max(1e-12).log10().floor()).clamp(0.0, 9.0) as usize;
        format!("{value:.digits$}")
    }
}

fn zoom(range: (f64, f64), at: f64, factor: f64) -> (f64, f64) {
    (at + (range.0 - at) / factor, at + (range.1 - at) / factor)
}
fn data_at(point: (f32, f32), plot: gui::Rect, axes: &PlotAxes) -> (f64, f64) {
    (
        axes.x.0 + (point.0 - plot.min.x) as f64 / plot.width() as f64 * (axes.x.1 - axes.x.0),
        axes.y.1 - (point.1 - plot.min.y) as f64 / plot.height() as f64 * (axes.y.1 - axes.y.0),
    )
}

fn clip(mut a: (f32, f32), mut b: (f32, f32), r: gui::Rect) -> Option<((f32, f32), (f32, f32))> {
    if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-dx, a.0 - r.min.x),
        (dx, r.max.x - a.0),
        (-dy, a.1 - r.min.y),
        (dy, r.max.y - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                low = low.max(t);
            } else {
                high = high.min(t);
            }
            if low > high {
                return None;
            }
        }
    }
    b = (a.0 + high * dx, a.1 + high * dy);
    a = (a.0 + low * dx, a.1 + low * dy);
    Some((a, b))
}
fn segment(p: &mut Painter<'_>, a: (f32, f32), b: (f32, f32), curve: &Curve, phase: &mut f32) {
    if curve.pattern == LinePattern::Solid {
        p.line(a, b, curve.width, curve.color);
        return;
    }
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    if length < 0.001 {
        return;
    }
    let (on, period) = if curve.pattern == LinePattern::Dashed {
        (8.0, 13.0)
    } else {
        (1.0, 5.0)
    };
    let mut at = 0.0;
    while at < length {
        let offset = (*phase + at) % period;
        let drawn = offset < on;
        let next = (at + if drawn { on - offset } else { period - offset }).min(length);
        if drawn {
            let point = |t: f32| {
                (
                    a.0 + (b.0 - a.0) * t / length,
                    a.1 + (b.1 - a.1) * t / length,
                )
            };
            p.line(point(at), point(next), curve.width, curve.color);
        }
        if next <= at {
            break;
        }
        at = next;
    }
    *phase = (*phase + length) % period;
}
fn simplify(points: &[(f32, f32)], tolerance: f32) -> Vec<(f32, f32)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut pending = vec![(0, points.len() - 1)];
    let limit = tolerance * tolerance;
    while let Some((first, last)) = pending.pop() {
        let a = points[first];
        let b = points[last];
        let delta = (b.0 - a.0, b.1 - a.1);
        let length = delta.0 * delta.0 + delta.1 * delta.1;
        let mut furthest = first;
        let mut distance = limit;
        for (i, p) in points.iter().enumerate().take(last).skip(first + 1) {
            let t = if length > 0.0 {
                (((p.0 - a.0) * delta.0 + (p.1 - a.1) * delta.1) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = p.0 - a.0 - t * delta.0;
            let dy = p.1 - a.1 - t * delta.1;
            let d = dx * dx + dy * dy;
            if d > distance {
                distance = d;
                furthest = i;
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
    points
        .iter()
        .zip(keep)
        .filter_map(|(&p, keep)| keep.then_some(p))
        .collect()
}
fn paint(
    p: &mut Painter<'_>,
    axes: &PlotAxes,
    curves: &[Curve],
    unit: &str,
    cursor: Option<f64>,
    grid: bool,
    minimap: bool,
    time_origin: Option<f64>,
) {
    let (w, h) = p.size();
    let t = *p.theme();
    let r = plot_rect(w, h);
    let font = Font::mono(11.0);
    p.rounded(rtui::Rect::new(0.0, 0.0, w, h), 6.0, t.surface);
    p.opaque();
    for n in 0..=5 {
        let f = n as f64 / 5.0;
        let x = r.min.x + r.width() * f as f32;
        let y = r.max.y - r.height() * f as f32;
        if grid {
            dash(p, (x, r.min.y), (x, r.max.y), t.border.alpha(0.7));
            dash(p, (r.min.x, y), (r.max.x, y), t.border.alpha(0.7));
        }
        let value = label(
            axes.y.0 + (axes.y.1 - axes.y.0) * f,
            (axes.y.1 - axes.y.0) / 5.0,
        );
        p.text(
            font,
            ((r.min.x - p.measure(font, &value) - 8.0).max(0.0), y - 6.0),
            &value,
            t.muted_foreground,
        );
    }
    let ticks = if time_origin.is_some() {
        (r.width() / 110.0).floor().clamp(1.0, 5.0) as usize
    } else {
        5
    };
    for n in 0..=ticks {
        let fraction = n as f64 / ticks as f64;
        let x = r.min.x + r.width() * fraction as f32;
        let seconds = axes.x.0 + (axes.x.1 - axes.x.0) * fraction;
        let rows = if let Some(origin) = time_origin {
            vec![
                crate::app::scope::absolute_time(origin, seconds, "%Y-%m-%d"),
                crate::app::scope::absolute_time(origin, seconds, "%H:%M:%S"),
            ]
        } else {
            vec![label(seconds, (axes.x.1 - axes.x.0) / ticks as f64)]
        };
        for (row, value) in rows.iter().enumerate() {
            let width = p.measure(font, value);
            p.text(
                font,
                (
                    (x - width * 0.5).clamp(0.0, (w - width).max(0.0)),
                    r.max.y + 4.0 + row as f32 * 12.0,
                ),
                value,
                t.muted_foreground,
            );
        }
    }
    p.text(
        Font::ui(10.0),
        (r.max.x - 20.0, 0.0),
        unit,
        t.muted_foreground,
    );
    let point = |v: [f64; 2]| {
        (
            r.min.x + ((v[0] - axes.x.0) / (axes.x.1 - axes.x.0)) as f32 * r.width(),
            r.max.y - ((v[1] - axes.y.0) / (axes.y.1 - axes.y.0)) as f32 * r.height(),
        )
    };
    for curve in curves {
        let mut phase = 0.0;
        let projected: Vec<_> = curve.points.iter().copied().map(point).collect();
        let projected = if curve.spectrum {
            projected
        } else {
            simplify(&projected, 0.3)
        };
        for pair in projected.windows(2) {
            if let Some((a, b)) = clip(pair[0], pair[1], r) {
                segment(p, a, b, curve, &mut phase);
            }
        }
        if let Some(size) = curve.point_size {
            let radius = size * 0.5;
            let mut previous: Option<(f32, f32)> = None;
            for &sample in &curve.points {
                if !sample.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let (x, y) = point(sample);
                if !r.contains(gui::pos2(x, y))
                    || previous.is_some_and(|p| (x - p.0).abs() < size)
                {
                    continue;
                }
                p.rounded(rtui::Rect::new(x - radius, y - radius, size, size), radius, curve.color);
                previous = Some((x, y));
            }
        }
    }
    if let Some(cursor) = cursor.filter(|x| *x >= axes.x.0 && *x <= axes.x.1) {
        let x = point([cursor, 0.0]).0;
        p.line(
            (x, r.min.y),
            (x, r.max.y),
            1.0,
            t.muted_foreground.alpha(0.7),
        );
        for curve in curves {
            if let Some(v) = curve
                .points
                .iter()
                .filter(|v| v[1].is_finite())
                .min_by(|a, b| (a[0] - cursor).abs().total_cmp(&(b[0] - cursor).abs()))
            {
                let (x, y) = point(*v);
                if r.contains(gui::pos2(x, y)) {
                    p.rounded(rtui::Rect::new(x - 4., y - 4., 8., 8.), 4., t.surface);
                    p.rounded(rtui::Rect::new(x - 2.5, y - 2.5, 5., 5.), 2.5, curve.color);
                }
            }
        }
    }
    if minimap && w > 360. && h > 160. {
        let map = mini_rect(r);
        let bounds = overview_bounds(curves);
        if let Some((x, y)) = bounds {
            p.rounded(
                rtui::Rect::new(
                    map.min.x - 1.,
                    map.min.y - 1.,
                    map.width() + 2.,
                    map.height() + 2.,
                ),
                4.,
                t.border,
            );
            p.rounded(
                rtui::Rect::new(map.min.x, map.min.y, map.width(), map.height()),
                3.,
                t.surface.alpha(0.94),
            );
            let project = |v: [f64; 2]| {
                (
                    map.min.x + ((v[0] - x.0) / (x.1 - x.0)) as f32 * map.width(),
                    map.max.y - ((v[1] - y.0) / (y.1 - y.0)) as f32 * map.height(),
                )
            };
            for c in curves {
                let points: Vec<_> = c.overview.iter().copied().map(project).collect();
                for pair in simplify(&points, 0.3).windows(2) {
                    if let Some((a, b)) = clip(pair[0], pair[1], map) {
                        p.line(a, b, 0.8, c.color.alpha(0.8));
                    }
                }
            }
            let left = project([axes.x.0, y.0]).0.clamp(map.min.x, map.max.x);
            let right = project([axes.x.1, y.0]).0.clamp(map.min.x, map.max.x);
            p.rect(
                rtui::Rect::new(left, map.min.y, (right - left).max(2.), map.height()),
                t.accent.alpha(0.14),
            );
            p.line((left, map.min.y), (left, map.max.y), 1., t.accent);
            p.line((right, map.min.y), (right, map.max.y), 1., t.accent);
        }
    }
}
fn dash(p: &mut Painter<'_>, a: (f32, f32), b: (f32, f32), color: Color) {
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    let mut at = 0.;
    while at < length {
        let end = (at + 3.).min(length);
        p.line(
            (
                a.0 + (b.0 - a.0) * at / length,
                a.1 + (b.1 - a.1) * at / length,
            ),
            (
                a.0 + (b.0 - a.0) * end / length,
                a.1 + (b.1 - a.1) * end / length,
            ),
            0.6,
            color,
        );
        at += 7.;
    }
}
fn mini_rect(r: gui::Rect) -> gui::Rect {
    gui::Rect::from_min_max(
        gui::pos2(r.max.x - 154., r.max.y - 64.),
        gui::pos2(r.max.x - 10., r.max.y - 10.),
    )
}
fn overview_bounds(curves: &[Curve]) -> Option<((f64, f64), (f64, f64))> {
    let mut x = (f64::INFINITY, f64::NEG_INFINITY);
    let mut y = x;
    for p in curves
        .iter()
        .flat_map(|c| &c.overview)
        .filter(|p| p[0].is_finite() && p[1].is_finite())
    {
        x.0 = x.0.min(p[0]);
        x.1 = x.1.max(p[0]);
        y.0 = y.0.min(p[1]);
        y.1 = y.1.max(p[1]);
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
fn chart(
    ui: &mut Ui,
    key: &str,
    height: f32,
    axes: &mut PlotAxes,
    view: &mut ScopeView,
    curves: &[Curve],
    latest: Option<f64>,
) -> gui::Rect {
    let time_origin = (latest.is_some() && view.time_axis == crate::app::scope::TimeAxis::Absolute)
        .then_some(view.time_origin_unix_s)
        .flatten();
    let unit = if time_origin.is_some() {
        ""
    } else if latest.is_some() {
        "s"
    } else {
        "Hz"
    };
    let ctx = ui.ctx().clone();
    let id = ui.id().with(("plot-drag", key));
    let mut drag = ctx.data(|d| d.get_temp::<Drag>(id));
    if ui.native.key_pressed(rtui::Key::Escape) {
        view.box_zoom = false;
        drag = None;
    }
    let input = ui.native.input();
    let (pointer, pressed, released, down, wheel, shift) = (
        input.pointer,
        input.pressed,
        input.released,
        input.down,
        input.scroll,
        input.shift,
    );
    let secondary = ui.native.input().secondary;
    let press_origin = ui.native.input().press_origin;
    let secondary_origin = ui.native.input().secondary_origin;
    let secondary_down = ui.native.input().secondary_down;
    let secondary_released = ui.native.input().secondary_released;
    let before = (axes.x, axes.y, view.mode);
    let mut tooltip = String::new();
    let mut tooltip_values = Vec::new();
    let native = ui
        .native
        .canvas(Sizing::FILL, height.max(80.0))
        .focusable()
        .aria_label(key)
        .paint(|p| {
            let (w, h) = p.size();
            let rect = p.response().rect();
            let plot = plot_rect(w, h);
            let point = pointer.map(|(x, y)| (x - rect.x, y - rect.y));
            let inside = point.filter(|&(x, y)| x >= 0.0 && y >= 0.0 && x <= w && y <= h);
            let area = inside.map(|(x, y)| {
                if view.minimap
                    && w > 360.
                    && h > 160.
                    && overview_bounds(curves).is_some()
                    && mini_rect(plot).contains(gui::pos2(x, y))
                {
                    3
                } else if x < plot.min.x {
                    2
                } else if y > plot.max.y {
                    1
                } else {
                    0
                }
            });
            if p.response().double_clicked() {
                if area == Some(2) {
                    axes.manual_y = false;
                    axes.fit_y = true;
                } else if latest.is_some() {
                    view.double_click_time();
                    axes.manual_y = false;
                    axes.fit_y = true;
                } else {
                    axes.manual_x = false;
                    axes.manual_y = false;
                    axes.fit_y = true;
                }
            }
            if let (Some(at), Some(area)) = (inside, area) {
                if wheel != 0.0 && area != 3 && p.response().hovered() {
                    let factor = (f64::from(wheel) * 0.003).exp().clamp(0.1, 10.0);
                    let (x, y) = data_at(at, plot, axes);
                    let manual = view.mode == ScopeMode::Manual;
                    if area != 2 {
                        axes.x = if let Some(end) = latest {
                            view.zoom_time(factor, x, axes.x, end)
                        } else {
                            axes.manual_x = true;
                            axes.manual_y = false;
                            axes.fit_y = true;
                            zoom(axes.x, x, factor)
                        };
                    }
                    if area == 2 || (area == 0 && latest.is_some() && manual) {
                        axes.y = zoom(axes.y, y, factor);
                        axes.manual_y = true;
                        axes.fit_y = false;
                    }
                }
                if (pressed && p.response().pressed()) || (secondary && p.response().hovered()) {
                    let origin = if secondary { secondary_origin } else { press_origin }
                        .map(|(x, y)| (x - rect.x, y - rect.y)).unwrap_or(at);
                    drag = Some(Drag {
                        origin,
                        last: origin,
                        area,
                        boxed: (view.box_zoom || shift || secondary) && area == 0,
                        secondary,
                    });
                }
            }
            if let (Some(at), Some(mut state)) = (point, drag) {
                let released = if state.secondary {
                    secondary_released
                } else {
                    released
                };
                let down = if state.secondary {
                    secondary_down
                } else {
                    down
                };
                if state.boxed {
                    if released
                        && (at.0 - state.origin.0).abs() > 4.0
                        && (at.1 - state.origin.1).abs() > 4.0
                    {
                        let a = data_at(state.origin, plot, axes);
                        let b = data_at(at, plot, axes);
                        axes.x = (a.0.min(b.0), a.0.max(b.0));
                        axes.manual_x = true;
                        if latest.is_some() {
                            axes.y = (a.1.min(b.1), a.1.max(b.1));
                            axes.manual_y = true;
                            axes.fit_y = false;
                            view.set_mode(ScopeMode::Manual);
                        } else {
                            axes.manual_y = false;
                            axes.fit_y = true;
                        }
                    }
                } else if (down || released) && state.area == 3 {
                    if let Some((x, _)) = overview_bounds(curves) {
                        let map = mini_rect(plot);
                        let center = x.0
                            + (x.1 - x.0) * ((at.0 - map.min.x) / map.width()).clamp(0., 1.) as f64;
                        let span = axes.x.1 - axes.x.0;
                        axes.x = (center - span * 0.5, center + span * 0.5);
                        axes.manual_x = true;
                        if latest.is_some() {
                            view.set_mode(ScopeMode::Manual);
                        }
                    }
                } else if down || released {
                    let (dx, dy) = (at.0 - state.last.0, at.1 - state.last.1);
                    if (at.0 - state.origin.0).hypot(at.1 - state.origin.1) > 3.0 {
                        if state.area != 2 {
                            let d = -(dx as f64) * (axes.x.1 - axes.x.0) / plot.width() as f64;
                            axes.x = (axes.x.0 + d, axes.x.1 + d);
                            axes.manual_x = true;
                            if latest.is_some() {
                                view.set_mode(ScopeMode::Manual);
                            } else {
                                axes.manual_y = false;
                                axes.fit_y = true;
                            }
                        }
                        if state.area == 2 || state.area == 0 && latest.is_some() {
                            let d = dy as f64 * (axes.y.1 - axes.y.0) / plot.height() as f64;
                            axes.y = (axes.y.0 + d, axes.y.1 + d);
                            axes.manual_y = true;
                            axes.fit_y = false;
                        }
                    }
                }
                state.last = at;
                drag = (!released && down).then_some(state);
            }
            if let Some(end) = latest {
                if view.mode == ScopeMode::Follow {
                    axes.x = view.follow_range(end);
                } else if view.mode == ScopeMode::All {
                    axes.x = view.history_bounds.unwrap_or(axes.x);
                }
                axes.x = ScopeView::clamp_time_range(axes.x);
                view.range = Some(axes.x);
            } else {
                axes.x = ScopeView::clamp_time_range(axes.x);
            }
            if axes.fit_y
                || view.auto_y
                    && !axes.manual_y
                    && (latest.is_none() || view.mode != ScopeMode::Manual)
            {
                let values = curves.iter().flat_map(|c| {
                    c.points
                        .iter()
                        .filter(|p| p[0] >= axes.x.0 && p[0] <= axes.x.1)
                        .map(|p| p[1])
                });
                let bounds = if latest.is_none() {
                    super::navigation::amplitude_fit(values)
                } else {
                    super::navigation::fit(values)
                };
                if let Some(bounds) = bounds {
                    axes.y = super::navigation::stable_fit(axes.y, bounds, axes.fit_y);
                    if latest.is_none() { axes.y.0 = 0.0; }
                    axes.fit_y = false;
                }
            }
            if latest.is_none() {
                axes.y = super::navigation::nonnegative_range(axes.y);
            }
            if axes.x.1 <= axes.x.0 {
                axes.x.1 = axes.x.0 + 1e-9;
            }
            if axes.y.1 <= axes.y.0 {
                axes.y.1 = axes.y.0 + 1e-9;
            }
            let cursor = inside
                .filter(|_| p.response().hovered() && view.cursor && area != Some(3))
                .filter(|&(x, y)| plot.contains(gui::pos2(x, y)))
                .map(|at| data_at(at, plot, axes).0);
            if let Some(x) = cursor.filter(|_| drag.is_none()) {
                tooltip = time_origin.map_or_else(
                    || format!("{x:.6} {unit}"),
                    |origin| crate::app::scope::absolute_time(origin, x, "%Y-%m-%d %H:%M:%S"),
                );
                for curve in curves {
                    if let Some(point) = curve
                        .points
                        .iter()
                        .filter(|p| p[1].is_finite())
                        .min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs()))
                    {
                        tooltip_values.push((
                            curve.label.clone(),
                            format!("{:.4}", point[1]),
                            curve.color,
                        ));
                    }
                }
            }
            if p.is_visible() {
                paint(
                    p,
                    axes,
                    curves,
                    unit,
                    cursor,
                    view.grid,
                    view.minimap,
                    time_origin,
                );
            }
            if let Some(state) = drag.filter(|d| d.boxed)
                && let Some(at) = point
            {
                let x = state.origin.0.min(at.0).clamp(plot.min.x, plot.max.x);
                let y = state.origin.1.min(at.1).clamp(plot.min.y, plot.max.y);
                p.rect(
                    rtui::Rect::new(
                        x,
                        y,
                        (state.origin.0 - at.0).abs().min(plot.width()),
                        (state.origin.1 - at.1).abs().min(plot.height()),
                    ),
                    p.theme().accent.alpha(0.16),
                );
            }
        });
    ctx.data_mut(|d| {
        if let Some(drag) = drag {
            d.insert_temp(id, drag);
        } else {
            d.remove::<Drag>(id);
        }
    });
    ui.native.grab(&native);
    ui.native.grab_wheel(&native);
    if !tooltip.is_empty() {
        ui.native.data_tooltip(&native, tooltip, tooltip_values);
    }
    if before != (axes.x, axes.y, view.mode) {
        ui.native.request_repaint();
    }
    gui::rect(native.rect())
}

pub(crate) fn draw(
    ui: &mut Ui,
    samples: &VecDeque<Sample>,
    display: Option<Display<'_>>,
    analysis_samples: Option<Analysis<'_>>,
    signals: &Signals,
    overview: Option<&rtscope::Overview>,
    view: &mut ScopeView,
    height: f32,
) {
    let frozen = matches!(display, Some(Display::Frozen(_)));
    let time_overview = overview.filter(|overview| {
        view.mode == ScopeMode::All && view.domain == ScopeDomain::Time
            && !view.statistics && !matches!(display, Some(Display::History(_)))
            && !overview.is_empty()
    });
    if ui.native.key_pressed(rtui::Key::Escape) {
        view.box_zoom = false;
    }
    let live_samples = display.map(|display| match display {
        Display::History(samples) | Display::Frozen(samples) => samples,
    });
    let Some(range) = view.time_range(samples) else {
        return;
    };
    let groups = signals.panels();
    view.envelopes.retain(signals.items());
    view.history_envelopes.retain(signals.items());
    view.frozen_envelopes.retain(signals.items());
    view.overview_envelopes.retain(signals.items());
    view.retain_frequency_points(signals.items());
    
    view.drop_targets.clear();
    if view.domain != ScopeDomain::Time {
        
        match analysis_samples.unwrap_or(Analysis::Raw(samples)) {
            Analysis::Raw(samples) => view.analyze(samples, range, signals.items()),
            Analysis::Shared(samples) => view.analyze_shared(samples, range, signals.items()),
        }
        
    }
    let stats_height = if view.statistics {
        (signals.items().len().min(STATISTICS_VISIBLE_ROWS) + 1) as f32 * STATISTICS_ROW_HEIGHT
            + 16.0
    } else {
        0.0
    };
    let h = ((height - stats_height - 106.0 * groups.len() as f32) / groups.len().max(1) as f32)
        .max(if view.domain == ScopeDomain::Split {
            200.0
        } else {
            120.0
        });
    let ctx = ui.ctx().clone();
    for (index, panel) in groups.into_iter().enumerate() {
        let response = ui.push_id(panel.id, |ui| {
            let theme = ui.native.theme();
            ui.virtualized(
                rtui::Style::column()
                    .w_fill()
                    .border(1., theme.border)
                    .rounded(8)
                    .p(10)
                    .gap(8),
                (
                    &panel.signals,
                    view.domain as u8,
                    h.to_bits(),
                    view.units.speed as u8,
                    view.units.position as u8,
                ),
                |ui| {
                    let visible = ui.native.is_visible();
                    if visible && view.domain != ScopeDomain::Frequency {
                        if view.minimap && overview.is_none() {
                            view.overview_envelopes.update_selected(samples, &panel.signals);
                        }
                        
                        let cache = if frozen {
                            &mut view.frozen_envelopes
                        } else if live_samples.is_some() {
                            &mut view.history_envelopes
                        } else {
                            &mut view.envelopes
                        };
                        cache.update_selected(samples, &panel.signals);
                        if let Some(live) = live_samples {
                            view.envelopes.update_selected(live, &panel.signals);
                        }
                        
                    }
                    chart_tools(ui, view, panel, index + 1);
                    ui.horizontal_wrapped(|ui| {
                        for signal in &panel.signals {
                            let muted = ui.native.theme().muted_foreground;
                            let key = signal.style_key();
                            let shown = !view.hidden.contains(&key);
                            let color = gui::color(view.color(&ctx, signal));
                            let response = ui
                                .native
                                .button(format!("■  {}", signal.label()))
                                .small()
                                .ghost()
                                .text_color(if shown { color } else { muted })
                                .border(1., color.alpha(if shown { 0.45 } else { 0.18 }))
                                .tooltip(if shown {
                                    "隐藏通道"
                                } else {
                                    "显示通道"
                                })
                                .response();
                            if response.hovered() && ui.native.input().secondary {
                                for channel in &panel.signals {
                                    let channel_key = channel.style_key();
                                    if channel_key == key {
                                        view.hidden.remove(&channel_key);
                                    } else {
                                        view.hidden.insert(channel_key);
                                    }
                                }
                            } else if response.clicked() {
                                if shown {
                                    view.hidden.insert(key);
                                } else {
                                    view.hidden.remove(&key);
                                }
                            }
                        }
                    });
                    if view.domain != ScopeDomain::Frequency {
                        let key = format!("time:{}", panel.id);
                        let mut axes = view.axes.remove(&key).unwrap_or_default();
                        axes.x = view.time_range(samples).unwrap_or(range);
                        let indices = rtscope::window_indices(samples, axes.x);
                        let start = indices.start.saturating_sub(1);
                        let end = (indices.end + 1).min(samples.len());
                        let point_budget =
                            ((ui.available_width() - 82.0).max(128.0) as usize * 2).min(2400);
                        
                        let curves: Vec<_> = panel
                            .signals
                            .iter()
                            .filter_map(|signal| {
                                if !visible || view.hidden.contains(&signal.style_key()) {
                                    return None;
                                }
                                let cache = if frozen {
                                    &mut view.frozen_envelopes
                                } else if live_samples.is_some() {
                                    &mut view.history_envelopes
                                } else {
                                    &mut view.envelopes
                                };
                                let mut points = if let Some(overview) = time_overview {
                                    let mut points = overview.points(signal, point_budget);
                                    points.retain(|point| point[0] >= axes.x.0 && point[0] <= axes.x.1);
                                    let last = points.last().map_or(axes.x.0, |point| point[0]);
                                    let tail = rtscope::window_indices(samples, (last, axes.x.1));
                                    points.extend(cache.window_envelope(samples, signal, tail, (last, axes.x.1), 128)
                                        .iter().copied().filter(|point| point[0] > last));
                                    points
                                } else {
                                    cache.window_envelope(
                                        samples,
                                        signal,
                                        start..end,
                                        axes.x,
                                        point_budget,
                                    )
                                    .as_ref()
                                    .clone()
                                };
                                for p in &mut points {
                                    p[1] *= signal.display_scale(view.units);
                                }
                                let style = view.styles.get(signal);
                                Some(Curve {
                                    label: format!(
                                        "{} ({})",
                                        signal.label(),
                                        signal.display_unit(view.units)
                                    ),
                                    overview: if view.minimap {
                                        overview.map(|overview| overview.points(signal, 576)).unwrap_or_else(|| {
                                            view.overview_envelopes.cached_envelope(samples, signal, 0..samples.len(), 576).as_ref().clone()
                                        })
                                            .iter()
                                            .copied()
                                            .map(|mut p| {
                                                p[1] *= signal.display_scale(view.units);
                                                p
                                            })
                                            .collect()
                                    } else {
                                        Vec::new()
                                    },
                                    points,
                                    color: gui::color(view.color(&ctx, signal)),
                                    width: style.width,
                                    pattern: style.pattern,
                                    point_size: style.show_points.then_some(style.point_size),
                                    spectrum: false,
                                })
                            })
                            .collect();
                        
                        
                        chart(
                            ui,
                            &key,
                            if view.domain == ScopeDomain::Split {
                                h * 0.55
                            } else {
                                h
                            },
                            &mut axes,
                            view,
                            &curves,
                            view.history_bounds
                                .map(|r| r.1)
                                .or_else(|| samples.back().map(|s| s.time)),
                        );
                        
                        view.range = Some(axes.x);
                        view.axes.insert(key, axes);
                    }
                    if view.domain != ScopeDomain::Time {
                        
                        let h = if view.domain == ScopeDomain::Split {
                            h * 0.45
                        } else {
                            h
                        };
                        if view.fft_available < view.fft_points {
                            super::panels::placeholder(
                                ui,
                                h,
                                &format!("样本不足：{} / {}", view.fft_available, view.fft_points),
                            );
                        } else {
                            let key = format!("frequency:{}", panel.id);
                            let mut axes = view.axes.remove(&key).unwrap_or_default();
                            let point_budget =
                                (ui.available_width() - 82.0).clamp(128.0, 4096.0) as usize;
                            if visible {
                                if !axes.manual_x
                                    && let Some(end) = view.frequency_extent(&panel.signals)
                                    && (axes.fit_y || end > axes.x.1 || end < axes.x.1 * 0.65)
                                {
                                    axes.x = (0.0, end);
                                }
                                view.prepare_frequency_points(
                                    &panel.signals,
                                    axes.x,
                                    point_budget,
                                );
                            }
                            let curves: Vec<_> = view
                                .spectra
                                .iter()
                                .filter(|(s, _)| {
                                    visible
                                        && panel.signals.contains(s)
                                        && !view.hidden.contains(&s.style_key())
                                })
                                .map(|(signal, _)| Curve {
                                    label: format!(
                                        "{} ({})",
                                        signal.label(),
                                        signal.display_unit(view.units)
                                    ),
                                    points: view.frequency_points(signal).to_vec(),
                                    color: gui::color(view.color(&ctx, signal)),
                                    width: view.styles.get(signal).width.max(2.0),
                                    pattern: view.styles.get(signal).pattern,
                                    point_size: view.styles.get(signal).show_points.then_some(view.styles.get(signal).point_size),
                                    spectrum: true,
                                    overview: Vec::new(),
                                })
                                .collect();
                            chart(ui, &key, h, &mut axes, view, &curves, None);
                            view.axes.insert(key, axes);
                        }
                        
                    }
                },
            );
        });
        view.drop_targets.push((panel.id, response.response.rect));
    }
    if view.statistics {
        
        if view.decimated {
            ui.label("缩小时间范围后查看统计");
        } else {
            ui.virtualized(rtui::Style::column().w_fill(), signals.items(), |ui| {
                let cache = if frozen {
                    &mut view.frozen_envelopes
                } else if live_samples.is_some() {
                    &mut view.history_envelopes
                } else {
                    &mut view.envelopes
                };
                cache.update_selected(samples, signals.items());
                if let Some(live) = live_samples {
                    view.envelopes.update_selected(live, signals.items());
                }
                statistics(
                    ui,
                    samples,
                    view.range.unwrap_or(range),
                    signals.items(),
                    view,
                    live_samples.is_some(),
                    frozen,
                );
            });
        }
        
    }
}
fn statistics(
    ui: &mut Ui,
    samples: &VecDeque<Sample>,
    range: (f64, f64),
    signals: &[Signal],
    view: &ScopeView,
    history: bool,
    frozen: bool,
) {
    let indices = rtscope::window_indices(samples, range);
    gui::Grid::new("scope-statistics")
        .num_columns(4)
        .show(ui, |ui| {
            for name in ["信号", "平均值", "有效值 RMS", "峰峰值"] {
                ui.label(name);
            }
        });
    let ctx = ui.ctx().clone();
    let id = ui.id().with("scope-statistics-rows");
    ui.native.key(id, |native| {
        native
            .list(signals.len())
            .row_height(STATISTICS_ROW_HEIGHT)
            .h(signals.len().min(STATISTICS_VISIBLE_ROWS) as f32 * STATISTICS_ROW_HEIGHT)
            .show(|native, index| {
                let signal = &signals[index];
                let mut ui = Ui {
                    native,
                    ctx: ctx.clone(),
                    id,
                };
                gui::Grid::new(signal.style_key())
                    .num_columns(4)
                    .show(&mut ui, |ui| {
                        let cache = if frozen {
                            &view.frozen_envelopes
                        } else if history {
                            &view.history_envelopes
                        } else {
                            &view.envelopes
                        };
                        let mut stats = cache.statistics(samples, signal, indices.clone());
                        let scale = signal.display_scale(view.units);
                        stats.mean *= scale;
                        stats.rms *= scale.abs();
                        stats.peak_to_peak *= scale.abs();
                        ui.colored_label(view.color(ui.ctx(), signal), signal.label());
                        for value in [stats.mean, stats.rms, stats.peak_to_peak] {
                            ui.monospace(if stats.count == 0 {
                                "—".into()
                            } else {
                                format!("{value:.3} {}", signal.display_unit(view.units))
                            });
                        }
                    });
            });
    });
}
pub(crate) fn preview(ui: &mut Ui, points: Vec<[f64; 2]>, unit: &str, height: f32) {
    let x = points.last().map_or(1.0, |p| p[0]).max(1e-9);
    let y = super::navigation::fit(points.iter().map(|p| p[1])).unwrap_or((-0.5, 0.5));
    let curve = Curve {
        label: unit.into(),
        overview: Vec::new(),
        points,
        color: ui.native.theme().accent,
        width: 1.8,
        pattern: LinePattern::Solid,
        point_size: None,
        spectrum: false,
    };
    ui.native.canvas(Sizing::FILL, height).paint(|p| {
        paint(
            p,
            &PlotAxes {
                x: (0.0, x),
                y,
                ..Default::default()
            },
            &[curve],
            "s",
            None,
            true,
            false,
            None,
        )
    });
}






fn chart_tools(ui: &mut Ui, view: &mut ScopeView, group: &rtscope::SignalPanel, index: usize) {
    use rtui::IconName as I;
    let panel = group.id;
    let mut keys: Vec<_> = group.signals.iter().map(Signal::style_key).collect();
    keys.sort();
    let name_key = serde_json::to_string(&keys).unwrap_or_default();
    if !view.panel_names.contains_key(&panel) {
        if let Some(name) = view.saved_panel_names.get(&name_key) {
            view.panel_names.insert(panel, name.clone());
        }
    }
    let default_title = format!(
        "{} {index}",
        if view.domain == ScopeDomain::Frequency {
            "频谱"
        } else {
            "波形"
        }
    );
    let title = view
        .panel_names
        .get(&panel)
        .cloned()
        .unwrap_or(default_title);
    if let Some(name) = view.panel_names.get(&panel) {
        if view.saved_panel_names.get(&name_key) != Some(name) {
            view.saved_panel_names
                .insert(name_key.clone(), name.clone());
            view.style_error = rtstore::save_scope_panel_names(&view.saved_panel_names).err();
        }
    }
    let tools = [
        (I::Home, "复位视图"),
        (I::ZoomIn, "框选缩放"),
        (I::ArrowLeftRight, "适配 X 轴"),
        (I::ArrowUpDown, "适配 Y 轴"),
        (I::Move, "平移"),
        (I::Grid, "网格"),
        (I::Pointer, "游标"),
        (I::Chart, "缩略视图"),
    ];
    let border = ui.native.theme().border;
    ui.native
        .row()
        .w_fill()
        .h(32)
        .gap(2)
        .items_center()
        .children(|native| {
            let heading = native
                .button(&title)
                .ghost()
                .align_start()
                .font_semibold()
                .truncate()
                .tooltip(&title)
                .w_fill()
                .h(32)
                .response();
            let dialog_id = ("waveform-name", panel);
            if heading.double_clicked() {
                view.editing_panel_name = Some((panel, title.clone()));
                native.open_dialog(dialog_id);
            }
            native.context_menu(&heading).children(|native| {
                if native.menu_item("重命名").clicked() {
                    view.editing_panel_name = Some((panel, title.clone()));
                    native.open_dialog(dialog_id);
                }
            });
            native
                .dialog(dialog_id)
                .title("波形名称")
                .w(340)
                .children(|native| {
                    if let Some((_, name)) = view
                        .editing_panel_name
                        .as_mut()
                        .filter(|(id, _)| *id == panel)
                    {
                        native.text_input(name).w_fill().aria_label("波形名称");
                        if native.key_pressed(rtui::Key::Escape) {
                            native.close_dialog(dialog_id);
                        }
                        native
                            .row()
                            .w_fill()
                            .gap(8)
                            .justify_end()
                            .children(|native| {
                                if native.button("取消").clicked() {
                                    native.close_dialog(dialog_id);
                                }
                                if native.button("确定").primary().clicked()
                                    || native.key_pressed(rtui::Key::Enter)
                                {
                                    let name: String = name
                                        .trim()
                                        .chars()
                                        .filter(|ch| !ch.is_control())
                                        .take(64)
                                        .collect();
                                    if name.is_empty() {
                                        view.panel_names.remove(&panel);
                                        view.saved_panel_names.remove(&name_key);
                                    } else {
                                        view.panel_names.insert(panel, name.clone());
                                        view.saved_panel_names.insert(name_key.clone(), name);
                                    }
                                    view.style_error =
                                        rtstore::save_scope_panel_names(&view.saved_panel_names)
                                            .err();
                                    native.close_dialog(dialog_id);
                                }
                            });
                    }
                });
            for (index, (icon, label)) in tools.into_iter().enumerate() {
                let selected = match index {
                    1 => view.box_zoom,
                    4 => !view.box_zoom,
                    5 => view.grid,
                    6 => view.cursor,
                    7 => view.minimap,
                    _ => false,
                };
                if index == 5 {
                    native.column().w(1).h(16).bg(border).children(|_| {});
                }
                if native
                    .button(label)
                    .small()
                    .icon(icon)
                    .icon_only()
                    .ghost()
                    .selected(selected)
                    .tooltip(label)
                    .clicked()
                {
                    match index {
                        0 => {
                            view.set_mode(ScopeMode::All);
                            view.reset_axes();
                        }
                        1 => view.box_zoom = !view.box_zoom,
                        2 => {
                            view.set_mode(ScopeMode::All);
                            if let Some(axes) = view.axes.get_mut(&format!("frequency:{panel}")) {
                                axes.manual_x = false;
                                axes.manual_y = false;
                                axes.fit_y = true;
                            }
                        }
                        3 => {
                            for key in [format!("time:{panel}"), format!("frequency:{panel}")] {
                                if let Some(axes) = view.axes.get_mut(&key) {
                                    axes.manual_y = false;
                                    axes.fit_y = true;
                                }
                            }
                        }
                        4 => view.box_zoom = false,
                        5 => view.grid = !view.grid,
                        6 => view.cursor = !view.cursor,
                        7 => view.minimap = !view.minimap,
                        _ => {}
                    }
                }
            }
        });
}
