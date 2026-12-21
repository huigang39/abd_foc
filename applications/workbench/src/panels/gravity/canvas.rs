use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap},
    element::Painter,
    geometry::px,
};
use rtstudio_ui::{
    canvas_plot::{rgb_c, rgba_c},
    theme::pal,
};
use std::f32::consts::{FRAC_PI_2, TAU};

fn point(cx: f32, cy: f32, length: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    (cx + length * s, cy + length * c)
}

pub(crate) fn paint_pendulum(w: f32, h: f32, angle: Option<f64>, dark: bool) -> Painter {
    let mut p = Painter::new();
    let (cx, cy) = (w * 0.5, h * 0.5);
    let radius = (cx - 54.).min(cy - 26.);
    if radius < 32. {
        return p;
    }
    let (surface, grid, ink, muted, blue, soft) = if dark {
        (
            rgb_c(31, 35, 42),
            rgb_c(58, 64, 74),
            rgb_c(224, 229, 236),
            rgb_c(157, 166, 181),
            rgb_c(126, 168, 255),
            rgba_c(126, 168, 255, 0.13),
        )
    } else {
        (
            rgb_c(247, 249, 252),
            rgb_c(220, 226, 234),
            rgb_c(47, 58, 76),
            rgb_c(98, 111, 130),
            rgb_c(61, 99, 209),
            rgba_c(61, 99, 209, 0.10),
        )
    };
    let mass = (radius * 0.085).clamp(6., 17.);
    let len = radius - mass - 11.;
    p = p
        .begin_path()
        .arc(cx, cy, radius, 0., TAU)
        .fill_style(surface)
        .fill()
        .stroke_style(grid)
        .line_width(1.)
        .stroke();
    let divisions = if radius >= 135. { 72 } else { 36 };
    for major in [false, true] {
        p = p.begin_path();
        for i in 0..divisions {
            if (i % (divisions / 12) == 0) != major {
                continue;
            }
            let a = TAU * i as f32 / divisions as f32;
            let (x, y) = point(cx, cy, radius - if major { 8. } else { 4. }, a);
            let (u, v) = point(cx, cy, radius - 1., a);
            p = p.move_to(x, y).line_to(u, v);
        }
        p = p
            .stroke_style(if major { muted } else { grid })
            .line_width(if major { 1.4 } else { 1. })
            .stroke();
    }
    p = p
        .font(&pal::canvas_font_ui(500, 11.0))
        .text_baseline(CanvasTextBaseline::Middle)
        .text_align(CanvasTextAlign::Center)
        .fill_style(muted)
        .fill_text("±180 deg", cx, cy - radius - 13.)
        .fill_text("0 deg", cx, cy + radius + 14.)
        .text_align(CanvasTextAlign::Right)
        .fill_text("−90 deg", cx - radius - 7., cy)
        .text_align(CanvasTextAlign::Left)
        .fill_text("+90 deg", cx + radius + 7., cy)
        .stroke_style(grid)
        .line_width(1.)
        .line_dash(&[px(3.), px(4.)])
        .begin_path()
        .move_to(cx - radius + 10., cy)
        .line_to(cx + radius - 10., cy)
        .move_to(cx, cy - radius + 10.)
        .line_to(cx, cy)
        .stroke()
        .stroke_style(muted)
        .begin_path()
        .move_to(cx, cy)
        .line_to(cx, cy + radius - 8.)
        .stroke()
        .line_dash(&[]);
    if let Some(rad) = angle.filter(|v| v.is_finite()) {
        let a = rad as f32;
        let (x, y) = point(cx, cy, len, a);
        if a.abs() > 0.001 {
            let start = FRAC_PI_2 - a.max(0.);
            let end = FRAC_PI_2 - a.min(0.);
            p = p
                .begin_path()
                .move_to(cx, cy)
                .arc(cx, cy, len, start, end)
                .line_to(cx, cy)
                .fill_style(soft)
                .fill()
                .begin_path()
                .arc(cx, cy, len * 0.49, start, end)
                .stroke_style(blue)
                .line_width(1.8)
                .stroke();
        }
        p = p
            .line_cap(LineCap::Round)
            .stroke_style(ink)
            .line_width((len * 0.035).clamp(3., 6.))
            .begin_path()
            .move_to(cx, cy)
            .line_to(x, y)
            .stroke()
            .fill_style(soft)
            .begin_path()
            .arc(x, y, mass + 5., 0., TAU)
            .fill()
            .fill_style(blue)
            .begin_path()
            .arc(x, y, mass, 0., TAU)
            .fill()
            .fill_style(surface)
            .begin_path()
            .arc(x, y, mass * 0.33, 0., TAU)
            .fill();
    }
    p.fill_style(ink)
        .begin_path()
        .arc(cx, cy, 7., 0., TAU)
        .fill()
        .fill_style(surface)
        .begin_path()
        .arc(cx, cy, 3., 0., TAU)
        .fill()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bob_follows_feedback_through_a_full_turn() {
        for (angle, x, y) in [
            (0., 100., 180.),
            (FRAC_PI_2, 180., 100.),
            (-FRAC_PI_2, 20., 100.),
            (TAU / 2., 100., 20.),
            (TAU, 100., 180.),
        ] {
            let (px, py) = point(100., 100., 80., angle);
            assert!((px - x).abs() < 0.001 && (py - y).abs() < 0.001);
        }
    }
}
