use crate::{
    app::scope::{PlotAxes, ScopeDomain, ScopeMode, ScopeView, StatisticsDock},
    gui::{self, Ui},
};
use abd_core::Sample;
use abd_core::scope::{
    LinePattern, Signal, Signals,
    plot::{
        PlotColor, PlotCurve, PlotFont, PlotPanelSpec, PlotRect, PlotSurface, PlotTheme,
        format_tick_label, paint_panel,
    },
};
use crate::toolkit::{Color, Font, Painter, Sizing};
use std::{collections::VecDeque, sync::Arc};

const STATISTICS_ROW_HEIGHT: f32 = 30.0;
const STATISTICS_HEADER_ROW_HEIGHT: f32 = 40.0;
const STATISTICS_VISIBLE_ROWS: usize = 8;
const STATISTICS_HEADER_HEIGHT: f32 = 34.0;
const STATISTICS_WINDOW_WIDTH: f32 = 1080.0;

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
fn to_plot_color(color: Color) -> PlotColor {
    PlotColor::rgba(
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn from_plot_color(color: PlotColor) -> Color {
    Color {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: f32::from(color.a) / 255.0,
    }
}

fn to_gui_rect(rect: PlotRect) -> gui::Rect {
    gui::Rect::from_min_max(gui::pos2(rect.min_x, rect.min_y), gui::pos2(rect.max_x, rect.max_y))
}

fn plot_rect(width: f32, height: f32) -> gui::Rect {
    to_gui_rect(abd_core::scope::plot::plot_rect(width, height))
}

fn mini_rect(r: gui::Rect) -> gui::Rect {
    to_gui_rect(abd_core::scope::plot::mini_rect(PlotRect::from_min_max(
        r.min.x, r.min.y, r.max.x, r.max.y,
    )))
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

struct PainterSurface<'a, 'p> {
    painter: &'a mut Painter<'p>,
}

impl PlotSurface for PainterSurface<'_, '_> {
    fn size(&self) -> (f32, f32) {
        self.painter.size()
    }

    fn theme(&self) -> PlotTheme {
        let native = *self.painter.theme();
        PlotTheme {
            dark: native.is_dark(),
            background: to_plot_color(native.background),
            surface: to_plot_color(native.surface),
            foreground: to_plot_color(native.foreground),
            muted_foreground: to_plot_color(native.muted_foreground),
            border: to_plot_color(native.border),
            accent: to_plot_color(native.accent),
        }
    }

    fn measure_text(&self, font: PlotFont, text: &str) -> f32 {
        let native_font = if font.mono {
            Font::mono(font.size)
        } else {
            Font::ui(font.size)
        };
        self.painter.measure(native_font, text)
    }

    fn fill_rect(&mut self, rect: PlotRect, radius: f32, color: PlotColor) {
        let native_rect =
            crate::toolkit::Rect::new(rect.min_x, rect.min_y, rect.width(), rect.height());
        if radius > 0.0 {
            self.painter
                .rounded(native_rect, radius, from_plot_color(color));
        } else {
            self.painter.rect(native_rect, from_plot_color(color));
        }
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: PlotColor) {
        self.painter.line(from, to, width, from_plot_color(color));
    }

    fn text(&mut self, font: PlotFont, position: (f32, f32), text: &str, color: PlotColor) {
        let native_font = if font.mono {
            Font::mono(font.size)
        } else {
            Font::ui(font.size)
        };
        self.painter
            .text(native_font, position, text, from_plot_color(color));
    }

    fn mark_opaque(&mut self) {
        self.painter.opaque();
    }
}

fn to_plot_curves(curves: &[Curve]) -> Vec<PlotCurve<'_>> {
    curves
        .iter()
        .map(|curve| PlotCurve {
            label: &curve.label,
            points: &curve.points,
            overview: &curve.overview,
            color: to_plot_color(curve.color),
            width: curve.width,
            pattern: curve.pattern,
            point_size: curve.point_size,
            spectrum: curve.spectrum,
        })
        .collect()
}

fn overview_bounds(curves: &[Curve]) -> Option<((f64, f64), (f64, f64))> {
    let shared = to_plot_curves(curves);
    abd_core::scope::plot::overview_bounds(&shared)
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
    let r = plot_rect(w, h);
    let ticks = if time_origin.is_some() {
        (r.width() / 110.0).floor().clamp(1.0, 5.0) as usize
    } else {
        5
    };
    let shared_curves = to_plot_curves(curves);
    let formatter = |seconds: f64, step: f64| {
        if let Some(origin) = time_origin {
            vec![
                crate::app::scope::absolute_time(origin, seconds, "%Y-%m-%d"),
                crate::app::scope::absolute_time(origin, seconds, "%H:%M:%S"),
            ]
        } else {
            vec![format_tick_label(seconds, step)]
        }
    };
    let spec = PlotPanelSpec {
        x_range: axes.x,
        y_range: axes.y,
        curves: &shared_curves,
        unit,
        y_unit: "",
        cursor,
        grid,
        minimap,
        top_padding: 12.0,
        x_ticks: ticks,
        x_label_formatter: Some(&formatter),
    };
    let mut surface = PainterSurface { painter: p };
    paint_panel(&mut surface, &spec);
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
    if ui.native.key_pressed(crate::toolkit::Key::Escape) {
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
            if point.is_none() {
                drag = drag.filter(|s| if s.secondary { secondary_down } else { down });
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
                    crate::toolkit::Rect::new(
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
    signals: &mut Signals,
    overview: Option<&abd_core::scope::Overview>,
    view: &mut ScopeView,
    height: f32,
) {
    let frozen = matches!(display, Some(Display::Frozen(_)));
    let time_overview = overview.filter(|overview| {
        view.mode == ScopeMode::All && view.domain == ScopeDomain::Time
            && !view.statistics && !matches!(display, Some(Display::History(_)))
            && !overview.is_empty()
    });
    if ui.native.key_pressed(crate::toolkit::Key::Escape) {
        view.box_zoom = false;
    }
    let live_samples = display.map(|display| match display {
        Display::History(samples) | Display::Frozen(samples) => samples,
    });
    let Some(range) = view.time_range(samples) else {
        return;
    };
    let groups = signals.panels().to_vec();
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
    let h = ((height - 106.0 * groups.len() as f32) / groups.len().max(1) as f32)
        .max(if view.domain == ScopeDomain::Split {
            200.0
        } else {
            120.0
        });
    let ctx = ui.ctx().clone();
    let mut removed_panel = None;
    for (index, panel) in groups.iter().enumerate() {
        let response = ui.push_id(panel.id, |ui| {
            let theme = ui.native.theme();
            ui.virtualized(
                crate::toolkit::Style::column()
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
                    if chart_tools(ui, view, panel, index + 1) {
                        removed_panel = Some(panel.id);
                    }
                    ui.horizontal_wrapped(|ui| {
                        for signal in &panel.signals {
                            let muted = ui.native.theme().muted_foreground;
                            let key = signal.style_key();
                            let shown = !view.hidden.contains(&key);
                            let color = gui::color(view.color(&ctx, signal));
                            let response = ui
                                .native
                                .button(format!("●  {}", signal.label()))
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
                        let indices = abd_core::scope::window_indices(samples, axes.x);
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
                                    let tail = abd_core::scope::window_indices(samples, (last, axes.x.1));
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
    if let Some(panel_id) = removed_panel {
        signals.remove_panel(panel_id);
        view.panel_names.remove(&panel_id);
        view.axes.remove(&format!("time:{panel_id}"));
        view.axes.remove(&format!("frequency:{panel_id}"));
        ui.native.request_repaint();
    }
}

fn visible_statistics_signals(signals: &[Signal], view: &ScopeView) -> Vec<Signal> {
    signals
        .iter()
        .filter(|signal| !view.hidden.contains(&signal.style_key()))
        .cloned()
        .collect()
}

fn prepare_statistics_envelopes(
    samples: &VecDeque<Sample>,
    display: Option<Display<'_>>,
    visible_signals: &[Signal],
    view: &mut ScopeView,
) -> (bool, bool) {
    let frozen = matches!(display, Some(Display::Frozen(_)));
    let live_samples = display.map(|item| match item {
        Display::History(live) | Display::Frozen(live) => live,
    });
    if !samples.is_empty() && !visible_signals.is_empty() {
        let cache = if frozen {
            &mut view.frozen_envelopes
        } else if live_samples.is_some() {
            &mut view.history_envelopes
        } else {
            &mut view.envelopes
        };
        cache.update_selected(samples, visible_signals);
        if let Some(live) = live_samples {
            view.envelopes.update_selected(live, visible_signals);
        }
    }
    (live_samples.is_some(), frozen)
}

fn statistics_total_height(visible_count: usize) -> f32 {
    let visible_rows = visible_count.clamp(1, STATISTICS_VISIBLE_ROWS);
    STATISTICS_HEADER_HEIGHT
        + 1.0
        + STATISTICS_HEADER_ROW_HEIGHT
        + 1.0
        + visible_rows as f32 * STATISTICS_ROW_HEIGHT
        + 2.0
}

pub(crate) fn statistics_dock_height(view: &ScopeView, signals: &[Signal]) -> f32 {
    if !view.statistics || view.statistics_dock == StatisticsDock::Floating {
        return 0.0;
    }
    let visible_count = signals
        .iter()
        .filter(|signal| !view.hidden.contains(&signal.style_key()))
        .count();
    statistics_total_height(visible_count) + 6.0
}

fn dock_zone_at(dock_area: gui::Rect, pointer: (f32, f32)) -> Option<StatisticsDock> {
    if dock_area.width() < 120.0 || dock_area.height() < 120.0 {
        return None;
    }
    let (px, py) = pointer;
    if px < dock_area.min.x || px > dock_area.max.x || py < dock_area.min.y || py > dock_area.max.y
    {
        return None;
    }
    let band = (dock_area.height() * 0.22).clamp(44.0, 76.0);
    if py <= dock_area.min.y + band {
        Some(StatisticsDock::Top)
    } else if py >= dock_area.max.y - band {
        Some(StatisticsDock::Bottom)
    } else {
        None
    }
}

pub(crate) fn statistics_docked(
    ui: &mut Ui,
    samples: &VecDeque<Sample>,
    display: Option<Display<'_>>,
    signals: &[Signal],
    view: &mut ScopeView,
) {
    if !view.statistics || view.statistics_dock == StatisticsDock::Floating {
        return;
    }
    let visible_signals = visible_statistics_signals(signals, view);
    let (history, frozen) = prepare_statistics_envelopes(samples, display, &visible_signals, view);
    let range = view
        .range
        .or_else(|| view.time_range(samples))
        .unwrap_or((0.0, 0.0));
    let theme = ui.native.theme();
    let ctx = ui.ctx().clone();
    let (window_width, _) = ui.native.window_size();
    let float_width = STATISTICS_WINDOW_WIDTH.min((window_width - 24.0).max(280.0));
    let mut closed = false;
    let mut undock_at: Option<(f32, f32)> = None;

    ui.native.key("scope-statistics-docked", |native| {
        native
            .column()
            .w_fill()
            .bg(theme.surface)
            .border(1.0, theme.border_strong)
            .rounded(8)
            .overflow_hidden()
            .children(|native| {
                native
                    .row()
                    .w_fill()
                    .h(STATISTICS_HEADER_HEIGHT)
                    .px(10)
                    .gap(6)
                    .bg(theme.muted)
                    .items_center()
                    .children(|native| {
                        let (_, drag_handle) = native
                            .row()
                            .w_fill()
                            .h_fill()
                            .gap(6)
                            .items_center()
                            .interactive()
                            .children_with_response(|native| {
                                native
                                    .icon(crate::toolkit::IconName::Table)
                                    .size(14)
                                    .text_color(theme.accent);
                                native.text("统计表").text_size(13).font_semibold();
                                if !signals.is_empty() {
                                    let count_text = if visible_signals.len() == signals.len() {
                                        format!("({} 通道)", visible_signals.len())
                                    } else {
                                        format!("({}/{} 通道)", visible_signals.len(), signals.len())
                                    };
                                    native.text(count_text).text_size(12).muted();
                                }
                                native.text("拖动可悬浮或停靠").text_size(11).muted();
                                native.spacer();
                            });
                        if drag_handle.hovered() {
                            native.set_cursor(crate::toolkit::CursorIcon::Grab);
                        }
                        if (drag_handle.pressed()
                            || (drag_handle.hovered() && native.input().pressed))
                            && let Some(pointer) = native.pointer()
                        {
                            undock_at = Some(pointer);
                        }
                        if native
                            .button("关闭统计表")
                            .icon(crate::toolkit::IconName::Close)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip("关闭统计表")
                            .clicked()
                        {
                            closed = true;
                        }
                    });
                native
                    .column()
                    .w_fill()
                    .h(1)
                    .bg(theme.border)
                    .children(|_| {});
                let mut body_ui = Ui::new(native, ctx.clone());
                statistics(
                    &mut body_ui,
                    samples,
                    range,
                    &visible_signals,
                    !signals.is_empty(),
                    view,
                    history,
                    frozen,
                );
            });
    });

    if let Some((px, py)) = undock_at {
        let ox = float_width * 0.5;
        let oy = STATISTICS_HEADER_HEIGHT * 0.5;
        view.statistics_dock = StatisticsDock::Floating;
        view.statistics_pos = Some((px - ox, py - oy));
        view.statistics_drag = Some((ox, oy));
        ui.native.request_repaint();
    }
    if closed {
        view.statistics = false;
        view.statistics_drag = None;
        ui.native.request_repaint();
    }
}

pub(crate) fn statistics_overlay(
    ui: &mut Ui,
    samples: &VecDeque<Sample>,
    display: Option<Display<'_>>,
    signals: &[Signal],
    view: &mut ScopeView,
    dock_area: gui::Rect,
) {
    if !view.statistics {
        view.statistics_drag = None;
        return;
    }
    if view.statistics_dock != StatisticsDock::Floating {
        return;
    }
    let visible_signals = visible_statistics_signals(signals, view);
    let (history, frozen) = prepare_statistics_envelopes(samples, display, &visible_signals, view);
    let (window_width, window_height) = ui.native.window_size();
    let width = STATISTICS_WINDOW_WIDTH.min((window_width - 24.0).max(280.0));
    let total_height = statistics_total_height(visible_signals.len());
    let max_x = (window_width - width - 12.0).max(12.0);
    let max_y = (window_height - total_height - 32.0).max(44.0);
    let (mut pos_x, mut pos_y) = view
        .statistics_pos
        .unwrap_or(((window_width - width - 28.0).max(12.0), 108.0));
    let mut dock_preview = None;
    if !ui.native.input().down {
        if view.statistics_drag.is_some()
            && let Some(pointer) = ui.native.pointer()
            && let Some(zone) = dock_zone_at(dock_area, pointer)
        {
            view.statistics_dock = zone;
            view.statistics_drag = None;
            ui.native.request_repaint();
            return;
        }
        view.statistics_drag = None;
    } else if let (Some((ox, oy)), Some((px, py))) = (view.statistics_drag, ui.native.pointer()) {
        pos_x = px - ox;
        pos_y = py - oy;
        dock_preview = dock_zone_at(dock_area, (px, py));
        ui.native.set_cursor(crate::toolkit::CursorIcon::Grabbing);
        ui.native.request_repaint();
    }
    pos_x = pos_x.clamp(12.0, max_x);
    pos_y = pos_y.clamp(44.0, max_y);
    view.statistics_pos = Some((pos_x, pos_y));

    let range = view
        .range
        .or_else(|| view.time_range(samples))
        .unwrap_or((0.0, 0.0));
    let theme = ui.native.theme();
    let ctx = ui.ctx().clone();
    let mut closed = false;
    let mut drag_started = None;

    if let Some(zone) = dock_preview {
        let preview_h = total_height.min((dock_area.height() * 0.45).max(80.0));
        let preview_y = match zone {
            StatisticsDock::Top => dock_area.min.y,
            StatisticsDock::Bottom => (dock_area.max.y - preview_h).max(dock_area.min.y),
            StatisticsDock::Floating => dock_area.min.y,
        };
        let label = match zone {
            StatisticsDock::Top => "释放以停靠到顶部",
            StatisticsDock::Bottom => "释放以停靠到底部",
            StatisticsDock::Floating => "",
        };
        ui.native.key("scope-statistics-dock-preview", |native| {
            native
                .overlay(crate::toolkit::Place::At(dock_area.min.x, preview_y))
                .size(dock_area.width(), preview_h)
                .bg(theme.accent.alpha(0.14))
                .border(2.0, theme.accent)
                .rounded(8)
                .items_center()
                .justify_center()
                .children(|native| {
                    native
                        .text(label)
                        .text_size(13)
                        .font_semibold()
                        .text_color(theme.accent);
                });
        });
    }

    ui.native.key("scope-statistics-floating", |native| {
        native
            .overlay(crate::toolkit::Place::At(pos_x, pos_y))
            .occlude()
            .style(
                crate::toolkit::Style::column()
                    .w(width)
                    .bg(theme.surface)
                    .border(1.0, theme.border_strong)
                    .rounded(10)
                    .overflow_hidden(),
            )
            .children(|native| {
                native
                    .row()
                    .w_fill()
                    .h(STATISTICS_HEADER_HEIGHT)
                    .px(10)
                    .gap(6)
                    .bg(theme.muted)
                    .items_center()
                    .children(|native| {
                        let (_, drag_handle) = native
                            .row()
                            .w_fill()
                            .h_fill()
                            .gap(6)
                            .items_center()
                            .interactive()
                            .children_with_response(|native| {
                                native
                                    .icon(crate::toolkit::IconName::Table)
                                    .size(14)
                                    .text_color(theme.accent);
                                native.text("统计表").text_size(13).font_semibold();
                                if !signals.is_empty() {
                                    let count_text = if visible_signals.len() == signals.len() {
                                        format!("({} 通道)", visible_signals.len())
                                    } else {
                                        format!("({}/{} 通道)", visible_signals.len(), signals.len())
                                    };
                                    native.text(count_text).text_size(12).muted();
                                }
                                native.text("拖到波形顶/底可停靠").text_size(11).muted();
                                native.spacer();
                            });
                        if drag_handle.hovered() && view.statistics_drag.is_none() {
                            native.set_cursor(crate::toolkit::CursorIcon::Grab);
                        }
                        if (drag_handle.pressed()
                            || (drag_handle.hovered() && native.input().pressed))
                            && view.statistics_drag.is_none()
                        {
                            if let Some((px, py)) = native.pointer() {
                                drag_started = Some((px - pos_x, py - pos_y));
                                native.grab(&drag_handle);
                            }
                        }
                        if native
                            .button("关闭统计表")
                            .icon(crate::toolkit::IconName::Close)
                            .icon_only()
                            .ghost()
                            .small()
                            .tooltip("关闭统计表")
                            .clicked()
                        {
                            closed = true;
                        }
                    });
                native
                    .column()
                    .w_fill()
                    .h(1)
                    .bg(theme.border)
                    .children(|_| {});
                let mut body_ui = Ui::new(native, ctx.clone());
                statistics(
                    &mut body_ui,
                    samples,
                    range,
                    &visible_signals,
                    !signals.is_empty(),
                    view,
                    history,
                    frozen,
                );
            });
    });

    if let Some(offset) = drag_started {
        view.statistics_drag = Some(offset);
        ui.native.request_repaint();
    }
    if closed {
        view.statistics = false;
        view.statistics_drag = None;
        ui.native.request_repaint();
    }
}
fn tracking_reference(signal: &Signal) -> Option<Signal> {
    match signal {
        Signal::MotorSpeed => Some(Signal::SpeedTarget),
        Signal::QCurrent => Some(Signal::CurrentTarget),
        Signal::Position => Some(Signal::PositionTarget),
        Signal::LoadTorque | Signal::ElectromagneticTorque => Some(Signal::TorqueTarget),
        _ => None,
    }
}

fn tracking_error_stats(
    samples: &VecDeque<Sample>,
    signal: &Signal,
    indices: std::ops::Range<usize>,
    scale: f64,
) -> Option<(f64, f64, f64)> {
    let reference = tracking_reference(signal)?;
    let total = indices.len();
    if total == 0 {
        return None;
    }
    let step = (total / 16_384).max(1);
    let mut sum_sq = 0.0;
    let mut sum_abs = 0.0;
    let mut max_abs = 0.0f64;
    let mut count = 0usize;
    let mut idx = indices.start;
    while idx < indices.end {
        if let Some(sample) = samples.get(idx) {
            let actual = signal.value(sample);
            let target = reference.value(sample);
            if actual.is_finite() && target.is_finite() {
                let err = (actual - target) * scale;
                let abs_err = err.abs();
                sum_sq += err * err;
                sum_abs += abs_err;
                max_abs = max_abs.max(abs_err);
                count += 1;
            }
        }
        idx += step;
    }
    if count == 0 {
        return None;
    }
    Some(((sum_sq / count as f64).sqrt(), sum_abs / count as f64, max_abs))
}

fn statistics(
    ui: &mut Ui,
    samples: &VecDeque<Sample>,
    range: (f64, f64),
    signals: &[Signal],
    has_any_channel: bool,
    view: &ScopeView,
    history: bool,
    frozen: bool,
) {
    let indices = abd_core::scope::window_indices(samples, range);
    let theme = ui.native.theme();
    let headers = [
        ("通道", "Channel"),
        ("最新", "Latest"),
        ("平均值", "Mean"),
        ("最大值", "Max"),
        ("最小值", "Min"),
        ("有效值", "RMS"),
        ("峰峰值", "Peak-to-Peak"),
        ("均方根误差", "RMSE"),
        ("平均绝对误差", "MAE"),
        ("最大绝对误差", "Max Error"),
    ];
    ui.container(
        crate::toolkit::Style::column()
            .w_fill()
            .bg(theme.surface)
            .overflow_hidden(),
        false,
        |ui| {
            ui.container(
                crate::toolkit::Style::row()
                    .w_fill()
                    .h(STATISTICS_HEADER_ROW_HEIGHT)
                    .bg(theme.muted.alpha(0.55))
                    .items_center(),
                false,
                |ui| {
                    for (col, (zh, en)) in headers.into_iter().enumerate() {
                        if col > 0 {
                            ui.native
                                .column()
                                .w(1)
                                .h_fill()
                                .bg(theme.border)
                                .children(|_| {});
                        }
                        ui.container(
                            crate::toolkit::Style::column()
                                .w_fill()
                                .min_w(0)
                                .h_fill()
                                .px(10)
                                .justify_center()
                                .overflow_hidden(),
                            false,
                            |ui| {
                                ui.native
                                    .text(zh)
                                    .text_size(11.5)
                                    .font_semibold()
                                    .muted();
                                ui.native
                                    .text(en)
                                    .text_size(10)
                                    .muted();
                            },
                        );
                    }
                },
            );
            ui.native
                .column()
                .w_fill()
                .h(1)
                .bg(theme.border)
                .children(|_| {});
            let ctx = ui.ctx().clone();
            let id = ui.id().with("scope-statistics-rows");
            let total_rows = signals.len();
            if total_rows == 0 {
                ui.container(
                    crate::toolkit::Style::row()
                        .w_fill()
                        .h(STATISTICS_ROW_HEIGHT)
                        .px(12)
                        .items_center()
                        .justify_center(),
                    false,
                    |ui| {
                        ui.native
                            .text(if has_any_channel {
                                "当前通道已隐藏"
                            } else {
                                "暂无已选通道"
                            })
                            .text_size(12)
                            .muted();
                    },
                );
                return;
            }
            ui.native.key(id, |native| {
                native
                    .list(total_rows)
                    .row_height(STATISTICS_ROW_HEIGHT)
                    .h(total_rows.min(STATISTICS_VISIBLE_ROWS) as f32 * STATISTICS_ROW_HEIGHT)
                    .show(|native, index| {
                        let signal = &signals[index];
                        let mut ui = Ui {
                            native,
                            ctx: ctx.clone(),
                            id,
                        };
                        let cache = if frozen {
                            &view.frozen_envelopes
                        } else if history {
                            &view.history_envelopes
                        } else {
                            &view.envelopes
                        };
                        let mut stats = if history && !frozen {
                            view.disk_statistics
                                .get(signal)
                                .copied()
                                .unwrap_or_else(|| cache.statistics(samples, signal, indices.clone()))
                        } else {
                            cache.statistics(samples, signal, indices.clone())
                        };
                        let scale = signal.display_scale(view.units);
                        let (scaled_max, scaled_min) = if scale >= 0.0 {
                            (stats.max * scale, stats.min * scale)
                        } else {
                            (stats.min * scale, stats.max * scale)
                        };
                        let latest = stats.latest * scale;
                        stats.mean *= scale;
                        stats.rms *= scale.abs();
                        stats.peak_to_peak *= scale.abs();
                        let error_metrics = tracking_error_stats(
                            samples,
                            signal,
                            indices.clone(),
                            scale,
                        );
                        let cells = [
                            (stats.count > 0 && latest.is_finite()).then_some(latest),
                            (stats.count > 0).then_some(stats.mean),
                            (stats.count > 0).then_some(scaled_max),
                            (stats.count > 0).then_some(scaled_min),
                            (stats.count > 0).then_some(stats.rms),
                            (stats.count > 0).then_some(stats.peak_to_peak),
                            error_metrics.map(|m| m.0),
                            error_metrics.map(|m| m.1),
                            error_metrics.map(|m| m.2),
                        ];
                        let row_bg = if index % 2 == 1 {
                            theme.muted.alpha(0.32)
                        } else {
                            theme.surface
                        };
                        let channel_color = gui::color(view.color(ui.ctx(), signal));
                        let unit = signal.display_unit(view.units);
                        ui.container(
                            crate::toolkit::Style::column()
                                .w_fill()
                                .h(STATISTICS_ROW_HEIGHT)
                                .bg(row_bg),
                            false,
                            |ui| {
                                if index > 0 {
                                    ui.native
                                        .column()
                                        .w_fill()
                                        .h(1)
                                        .bg(theme.border.alpha(0.75))
                                        .children(|_| {});
                                }
                                ui.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .h_fill()
                                        .items_center(),
                                    false,
                                    |ui| {
                                        ui.container(
                                            crate::toolkit::Style::row()
                                                .w_fill()
                                                .min_w(0)
                                                .h_fill()
                                                .px(10)
                                                .gap(6)
                                                .items_center(),
                                            false,
                                            |ui| {
                                                ui.native
                                                    .text("●")
                                                    .text_size(10)
                                                    .text_color(channel_color);
                                                ui.native
                                                    .text(signal.label())
                                                    .text_size(12)
                                                    .font_semibold()
                                                    .text_color(channel_color)
                                                    .truncate()
                                                    .w_fill();
                                            },
                                        );
                                        for value in cells {
                                            ui.native
                                                .column()
                                                .w(1)
                                                .h_fill()
                                                .bg(theme.border.alpha(0.75))
                                                .children(|_| {});
                                            let formatted = match value {
                                                None => "—".into(),
                                                Some(v) if unit.is_empty() => format!("{v:.3}"),
                                                Some(v) => format!("{v:.3} {unit}"),
                                            };
                                            ui.container(
                                                crate::toolkit::Style::row()
                                                    .w_fill()
                                                    .min_w(0)
                                                    .h_fill()
                                                    .px(10)
                                                    .items_center(),
                                                false,
                                                |ui| {
                                                    ui.native
                                                        .text(formatted)
                                                        .mono()
                                                        .text_size(12)
                                                        .truncate()
                                                        .w_fill();
                                                },
                                            );
                                        }
                                    },
                                );
                            },
                        );
                    });
            });
        },
    );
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






fn chart_tools(
    ui: &mut Ui,
    view: &mut ScopeView,
    group: &abd_core::scope::SignalPanel,
    index: usize,
) -> bool {
    use crate::toolkit::IconName as I;
    let mut closed = false;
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
            view.style_error = crate::store::save_scope_panel_names(&view.saved_panel_names).err();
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
                if native.menu_item("关闭窗口").clicked() {
                    closed = true;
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
                        if native.key_pressed(crate::toolkit::Key::Escape) {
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
                                    || native.key_pressed(crate::toolkit::Key::Enter)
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
                                        crate::store::save_scope_panel_names(&view.saved_panel_names)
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
            native.column().w(1).h(16).bg(border).children(|_| {});
            if native
                .button("关闭窗口")
                .small()
                .icon(I::Close)
                .icon_only()
                .ghost()
                .tooltip("关闭波形窗口")
                .clicked()
            {
                closed = true;
            }
        });
    closed
}
