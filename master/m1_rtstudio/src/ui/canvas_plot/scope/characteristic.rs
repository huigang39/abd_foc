use super::{
    ScopePlot,
    axes::{PlotLayout, VerticalAxis},
    paint_chart_base, paint_scope_hover, rect_bounds, rgba_c,
};
use crate::ui::theme::dark;
use nsh_core::{element::canvas, prelude::*};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span(f64, f64);

impl Span {
    const FULL: Self = Self(0., 1.);
    const MIN: f64 = 0.001;
    fn new(lo: f64, width: f64) -> Self {
        let width = width.clamp(Self::MIN, 1.);
        let lo = lo.clamp(0., 1. - width);
        Self(lo, lo + width)
    }
    fn width(self) -> f64 {
        self.1 - self.0
    }
    fn at(self, f: f64) -> f64 {
        self.0 + f * self.width()
    }
    fn select(self, a: f64, b: f64) -> Self {
        let width = ((a - b).abs() * self.width()).max(Self::MIN);
        Self::new(self.at((a + b) * 0.5) - width * 0.5, width)
    }
    fn zoom(self, at: f64, factor: f64) -> Self {
        let width = (self.width() / factor).clamp(Self::MIN, 1.);
        Self::new(self.at(at) - at * width, width)
    }
    fn pan(self, delta: f64) -> Self {
        Self::new(self.0 - self.width() * delta, self.width())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Viewport {
    x: Span,
    y: Span,
}

impl Viewport {
    const FULL: Self = Self {
        x: Span::FULL,
        y: Span::FULL,
    };
    fn scale_axis(self, axis: &VerticalAxis) -> VerticalAxis {
        VerticalAxis::new(
            (
                axis.min + self.y.0 * axis.span,
                axis.min + self.y.1 * axis.span,
            ),
            axis.labels.len() - 1,
        )
    }
    fn layout(self, mut layout: PlotLayout, w: f64) -> PlotLayout {
        let (_, _, start, end) = layout.x_bounds;
        layout.left = self.scale_axis(&layout.left);
        layout.right = layout.right.as_ref().map(|axis| self.scale_axis(axis));
        let left = layout.left.width().max(56.);
        let right = layout
            .right
            .as_ref()
            .map_or(14., |axis| axis.width().max(56.));
        let avail = w - left - right - 60.;
        let gutter = if avail >= 58. && layout.gutter > 0. {
            layout.gutter.min(82.).min(avail)
        } else {
            0.
        };
        layout.gutter = gutter;
        layout.x_bounds = (
            left,
            (w - left - right - gutter).max(60.),
            start + self.x.0 * (end - start),
            start + self.x.1 * (end - start),
        );
        layout
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f64,
    top: f64,
    w: f64,
    h: f64,
}
type XY = (f64, f64);

impl Area {
    fn xy(self, (x, y): XY) -> XY {
        (
            ((x - self.left) / self.w).clamp(0., 1.),
            1. - ((y - self.top) / self.h).clamp(0., 1.),
        )
    }
    fn zoom(self, view: Viewport, p: XY, factor: f64) -> Viewport {
        let (x, y) = self.xy(p);
        Viewport {
            x: if (self.left..=self.left + self.w).contains(&p.0) {
                view.x.zoom(x, factor)
            } else {
                view.x
            },
            y: if (self.top..=self.top + self.h).contains(&p.1) {
                view.y.zoom(y, factor)
            } else {
                view.y
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    from: XY,
    original: Viewport,
    pan: bool,
}
impl Drag {
    fn update(self, area: Area, to: XY) -> Viewport {
        let (x0, y0) = area.xy(self.from);
        let (x1, y1) = area.xy(to);
        let change = |axis: Span, a: f64, b: f64, pixels: f64| {
            if self.pan {
                axis.pan(b - a)
            } else if (b - a).abs() * pixels >= 6. {
                axis.select(a, b)
            } else {
                axis
            }
        };
        Viewport {
            x: change(self.original.x, x0, x1, area.w),
            y: change(self.original.y, y0, y1, area.h),
        }
    }
    fn paint(self, p: Painter, area: Area, to: XY) -> Painter {
        let (x0, y0) = area.xy(self.from);
        let (x1, y1) = area.xy(to);
        let dx = (x0 - x1).abs() * area.w;
        let dy = (y0 - y1).abs() * area.h;
        if self.pan || dx.max(dy) < 6. {
            return p;
        }
        let (x, w) = if dx >= 6. {
            (area.left + x0.min(x1) * area.w, dx)
        } else {
            (area.left, area.w)
        };
        let (y, h) = if dy >= 6. {
            (area.top + (1. - y0.max(y1)) * area.h, dy)
        } else {
            (area.top, area.h)
        };
        let rect = rect_bounds(x as f32, y as f32, w as f32, h as f32);
        p.begin_path()
            .round_rect(rect, px(2.))
            .fill_style(rgba_c(45, 138, 245, 0.15))
            .fill()
            .begin_path()
            .round_rect(rect, px(2.))
            .stroke_style(rgba_c(45, 138, 245, 0.95))
            .line_width(1.2)
            .stroke()
    }
}

pub fn characteristic_view(plot: ScopePlot, id: &'static str) -> AnyElement {
    let size = signal((820., 420.));
    let bounds = signal(Viewport::FULL);
    let hover = signal(None::<XY>);
    let drag = signal(None::<Drag>);
    let plot = Rc::new(plot);
    let source = Rc::clone(&plot);
    let layout = computed(move || {
        let sz = size.get();
        Rc::new(bounds.get().layout(source.layout(sz, None), sz.0))
    });
    let area = computed(move || {
        let l = layout.get();
        Area {
            left: l.x_bounds.0,
            top: l.top as f64,
            w: l.x_bounds.1,
            h: l.height as f64,
        }
    });
    let base_plot = Rc::clone(&plot);
    let base_drawing = computed(move || {
        let (w, h) = size.get();
        paint_chart_base(&base_plot, w, h, dark(), &layout.get()).finish()
    });
    let overlay_drawing = computed(move || {
        let mouse = hover.get();
        let gesture = drag.get();
        let hx = mouse.filter(|_| gesture.is_none()).map(|p| p.0);
        if hx.is_none() && gesture.is_none() {
            return Painter::new().finish();
        }
        let painter = paint_scope_hover(Painter::new(), &plot, dark(), hx, None, &layout.get()).0;
        match (gesture, mouse) {
            (Some(d), Some(to)) => d.paint(painter, area.get(), to),
            _ => painter,
        }
        .finish()
    });
    let coords =
        |p: nsh_core::geometry::Point<nsh_core::geometry::Points>| (p.x.0 as f64, p.y.0 as f64);
    let end = move |to: XY| {
        if let Some(d) = drag.get_untracked() {
            bounds.set(d.update(area.get_untracked(), to));
            drag.set(None);
        }
    };
    view()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_hidden()
        .test_id(id)
        .cursor(Cursor::Crosshair)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let next = (
                    (b.size.width.0 as f64).max(260.),
                    (b.size.height.0 as f64).max(100.),
                );
                if size.get_untracked() != next {
                    size.set(next)
                }
            },
        )
        .on_wheel(move |e: &WheelEvent| {
            let (_, dy) = e.delta.xy();
            if dy.abs() < 0.15 || drag.get_untracked().is_some() {
                return;
            }
            let p = coords(e.position);
            let factor = if dy < 0. { 1.25 } else { 0.8 };
            bounds.set(area.get_untracked().zoom(bounds.get_untracked(), p, factor));
            hover.set(Some(p));
        })
        .on_press_down(move |e: &PressEvent| {
            let from = coords(e.position);
            drag.set(Some(Drag {
                from,
                original: bounds.get_untracked(),
                pan: e.modifiers.shift,
            }));
            hover.set(Some(from));
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let to = coords(e.position);
            if let Some(button) = e.pressed_button {
                if button == MouseButton::Left && drag.get_untracked().is_none() {
                    return;
                }
                let d = drag.get_untracked().unwrap_or_else(|| Drag {
                    from: hover.get_untracked().unwrap_or(to),
                    original: bounds.get_untracked(),
                    pan: button != MouseButton::Left || e.modifiers.shift,
                });
                if drag.get_untracked().is_none() {
                    drag.set(Some(d));
                }
                if d.pan {
                    bounds.set(d.update(area.get_untracked(), to));
                }
            } else if drag.get_untracked().is_some() {
                drag.set(None);
            }
            hover.set(Some(to));
        })
        .on_mouse_up(move |e: &MouseEvent| end(coords(e.position)))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                drag.set(None);
                bounds.set(Viewport::FULL);
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            drag.set(None);
            hover.set(None);
        })
        .child(canvas(move || Painter::from(base_drawing.get())).size_full())
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .inset(px(0.))
                .child(canvas(move || Painter::from(overlay_drawing.get())).size_full()),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    const FRAME: Area = Area {
        left: 70.,
        top: 20.,
        w: 800.,
        h: 400.,
    };
    #[test]
    fn two_axis_wheel_keeps_the_cursor_data_and_respects_axis_gutters() {
        let p = (270., 100.);
        let z = FRAME.zoom(Viewport::FULL, p, 2.);
        let (x, y) = FRAME.xy(p);
        assert!((z.x.at(x) - x).abs() < 1e-10 && (z.y.at(y) - y).abs() < 1e-10);
        assert_eq!(z.x.width(), 0.5);
        assert!((z.y.width() - 0.5).abs() < 1e-10);
        assert_eq!(FRAME.zoom(Viewport::FULL, (15., 100.), 2.).x, Span::FULL);
        assert_eq!(FRAME.zoom(Viewport::FULL, (270., 430.), 2.).y, Span::FULL);
        assert_eq!(FRAME.zoom(z, p, 0.5), Viewport::FULL);
    }
    #[test]
    fn reverse_box_pan_and_tiny_select_are_bounded() {
        let drag = Drag {
            original: Viewport::FULL,
            pan: false,
            from: (670., 320.),
        };
        let select = drag.update(FRAME, (270., 120.));
        assert_eq!(
            select,
            Viewport {
                x: Span(0.25, 0.75),
                y: Span(0.25, 0.75)
            }
        );
        assert_eq!(drag.update(FRAME, (669., 317.)), Viewport::FULL);
        let pan = Drag {
            original: select,
            pan: true,
            ..drag
        };
        assert_eq!(
            pan.update(FRAME, (0., 0.)),
            Viewport {
                x: Span(0.5, 1.),
                y: Span(0., 0.5)
            }
        );
        assert_eq!(Span::new(-1., 0.).width(), Span::MIN);
    }
}
