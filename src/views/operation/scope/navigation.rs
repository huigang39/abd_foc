use crate::app::scope::{PlotAxes, ScopeMode, ScopeView};
use eframe::egui::{self, PointerButton, Rect};

#[derive(Clone, Copy, PartialEq)]
enum Region {
    Plot,
    X,
    Y,
}

fn region(outer: Rect, plot: Rect, point: egui::Pos2) -> Option<Region> {
    if !outer.contains(point) {
        None
    } else if plot.contains(point) {
        Some(Region::Plot)
    } else if point.x < plot.left() && point.y <= plot.bottom() {
        Some(Region::Y)
    } else if point.y > plot.bottom() {
        Some(Region::X)
    } else {
        None
    }
}

pub(super) fn fit(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for value in values.filter(|v| v.is_finite()) {
        low = low.min(value);
        high = high.max(value);
    }
    if !low.is_finite() {
        return None;
    }
    let margin = if high - low > (low.abs() + high.abs()).max(1.0) * 1e-12 {
        (high - low) * 0.1
    } else if low != 0.0 {
        low.abs() * 0.1
    } else {
        0.5
    };
    Some((low - margin, high + margin))
}

fn zoom(range: (f64, f64), center: f64, factor: f64) -> (f64, f64) {
    (
        center + (range.0 - center) / factor,
        center + (range.1 - center) / factor,
    )
}

pub(super) fn interact(
    plot: &mut egui_plot::PlotUi<'_>,
    outer: Rect,
    layer: egui::LayerId,
    view: &mut ScopeView,
    axes: &mut PlotAxes,
    latest: Option<f64>,
) {
    let rect = plot.response().rect;
    let ctx = plot.ctx();
    let (pointer, origin, delta, drag, secondary_drag, double, wheel, pinch) = ctx.input(|i| {
        (
            i.pointer.latest_pos(),
            i.pointer.press_origin(),
            i.pointer.delta(),
            i.pointer.button_down(PointerButton::Primary) && i.pointer.is_decidedly_dragging(),
            i.pointer.button_down(PointerButton::Secondary) && i.pointer.is_decidedly_dragging(),
            i.pointer.button_double_clicked(PointerButton::Primary),
            i.smooth_scroll_delta.y,
            i.zoom_delta(),
        )
    });
    let hovered = pointer
        .filter(|p| ctx.layer_id_at(*p) == Some(layer))
        .and_then(|p| region(outer, rect, p));
    if let Some(area) = hovered {
        if double {
            if area == Region::Y {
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
        } else if wheel != 0.0 || pinch != 1.0 {
            let factor = if pinch != 1.0 {
                pinch as f64
            } else {
                (wheel as f64 * 0.003).exp()
            }
            .clamp(0.1, 10.0);
            let p = pointer.unwrap();
            let x =
                axes.x.0 + (p.x - rect.left()) as f64 / rect.width() as f64 * (axes.x.1 - axes.x.0);
            let y =
                axes.y.1 - (p.y - rect.top()) as f64 / rect.height() as f64 * (axes.y.1 - axes.y.0);
            let manual_time = view.mode == ScopeMode::Manual;
            if area != Region::Y {
                axes.x = if let Some(end) = latest {
                    view.zoom_time(factor, x, axes.x, end)
                } else {
                    axes.manual_x = true;
                    zoom(axes.x, x, factor)
                };
            }
            if area == Region::Y || (area == Region::Plot && (latest.is_none() || manual_time)) {
                axes.y = zoom(axes.y, y, factor);
                axes.manual_y = true;
                axes.fit_y = false;
            }
            ctx.input_mut(|i| {
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                i.raw_scroll_delta = egui::Vec2::ZERO;
            });
        }
    }
    let started = origin
        .filter(|p| ctx.layer_id_at(*p) == Some(layer))
        .and_then(|p| region(outer, rect, p));
    if drag && let Some(area) = started {
        if area != Region::Y {
            let shift = -(delta.x as f64) * (axes.x.1 - axes.x.0) / rect.width() as f64;
            axes.x = (axes.x.0 + shift, axes.x.1 + shift);
            axes.manual_x = true;
            if latest.is_some() {
                view.set_mode(ScopeMode::Manual);
            }
        }
        if area != Region::X {
            let shift = (delta.y as f64) * (axes.y.1 - axes.y.0) / rect.height() as f64;
            axes.y = (axes.y.0 + shift, axes.y.1 + shift);
            axes.manual_y = true;
            axes.fit_y = false;
        }
    }
    if secondary_drag && started == Some(Region::Plot) {
        axes.manual_x = true;
        axes.manual_y = true;
        axes.fit_y = false;
        if latest.is_some() {
            view.set_mode(ScopeMode::Manual);
        }
    }
    if let Some(end) = latest {
        if view.mode == ScopeMode::Follow {
            axes.x = view.follow_range(end);
        }
        axes.x = ScopeView::clamp_time_range(axes.x);
        view.range = Some(axes.x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_y_fits_offsets_constants_and_finite_data() {
        assert_eq!(
            fit([47., 48., 49., f64::NAN].into_iter()),
            Some((46.8, 49.2))
        );
        assert_eq!(fit([48., 48.].into_iter()), Some((43.2, 52.8)));
        assert_eq!(fit([0., 0.].into_iter()), Some((-0.5, 0.5)));
        assert_eq!(fit([f64::NAN].into_iter()), None);
    }
}
