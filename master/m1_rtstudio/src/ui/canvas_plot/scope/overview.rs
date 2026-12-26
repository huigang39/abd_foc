use super::*;

pub(super) fn draw(
    mut p: Painter,
    plot: &ScopePlot,
    projection: &mut lines::Projection,
    (max_x, max_y): (f32, f32),
    (x_min, x_max): (f64, f64),
    is_dark: bool,
    [surface, border, accent]: [[u8; 3]; 3],
) -> Painter {
    let curves = &plot.curves;
    let tab = &plot.axes;
    if !curves.iter().any(|c| c.overview.len() >= 2) {
        return p;
    }
    let mut ox = (
        tab["fullXMin"].as_f64().unwrap_or(f64::INFINITY),
        tab["fullXMax"].as_f64().unwrap_or(f64::NEG_INFINITY),
    );
    let mut oy1 = (f64::INFINITY, f64::NEG_INFINITY);
    let mut oy2 = (f64::INFINITY, f64::NEG_INFINITY);
    for c in curves {
        for &[tx, ty] in &c.overview {
            ox.0 = ox.0.min(tx);
            ox.1 = ox.1.max(tx);
            if c.right_axis {
                oy2.0 = oy2.0.min(ty);
                oy2.1 = oy2.1.max(ty);
            } else {
                oy1.0 = oy1.0.min(ty);
                oy1.1 = oy1.1.max(ty);
            }
        }
    }
    if ox.1 > ox.0 + 1e-6 {
        let qy1 = fitted_bounds(oy1.0, oy1.1);
        let qy2 = fitted_bounds(oy2.0, oy2.1);
        let mw = OVERVIEW_WIDTH as f32;
        let mh = 50.0_f32;
        let mx = max_x - mw - 10.0;
        let my = max_y - mh - 10.0;

        p = p
            .fill_style(rgba_c(0, 0, 0, if is_dark { 0.28 } else { 0.08 }))
            .begin_path()
            .round_rect(rect_bounds(mx + 1.0, my + 2.0, mw, mh), px(4.5))
            .fill()
            .fill_style(rgba_c(surface[0], surface[1], surface[2], 0.94))
            .begin_path()
            .round_rect(rect_bounds(mx, my, mw, mh), px(4.5))
            .fill()
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(mx, my, mw, mh), px(4.5))
            .stroke();

        let ox_span = (ox.1 - ox.0).max(1e-9);
        let qy1_span = (qy1.1 - qy1.0).max(f64::MIN_POSITIVE);
        let qy2_span = (qy2.1 - qy2.0).max(f64::MIN_POSITIVE);

        for c in curves {
            if c.overview.len() < 2 {
                continue;
            }
            let (ylo, ysp) = if c.right_axis {
                (qy2.0, qy2_span)
            } else {
                (qy1.0, qy1_span)
            };
            projection.project(c.overview.iter().map(|&[tx, ty]| {
                (
                    mx + (((tx - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw,
                    my + mh - 3.0 - (((ty - ylo) / ysp).clamp(0.0, 1.0) as f32) * (mh - 6.0),
                )
            }));
            p = p
                .stroke_style(rgba_c(c.rgb[0], c.rgb[1], c.rgb[2], 0.85))
                .line_width(1.0)
                .begin_path();
            for (i, (px_x, px_y)) in projection.simplified(0.35).enumerate() {
                if i == 0 {
                    p = p.move_to(px_x, px_y);
                } else {
                    p = p.line_to(px_x, px_y);
                }
            }
            p = p.stroke();
        }

        let vl = (mx + (((x_min - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
        let vr = (mx + (((x_max - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
        let vw = (vr - vl).max(3.0);
        let vl = vl.min(mx + mw - vw);
        let vr_clamped = (vl + vw).min(mx + mw);
        let (vt, vh) = if let Some((ym0, ym1)) = tab["yMin"]
            .as_f64()
            .zip(tab["yMax"].as_f64())
            .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a && qy1.1 > qy1.0)
        {
            let f0 = ((ym0 - qy1.0) / qy1_span).clamp(0.0, 1.0) as f32;
            let f1 = ((ym1 - qy1.0) / qy1_span).clamp(0.0, 1.0) as f32;
            let top = (my + mh - f1 * mh).clamp(my, my + mh);
            let bot = (my + mh - f0 * mh).clamp(my, my + mh);
            let h = (bot - top).max(3.0);
            (top.min(my + mh - h), h)
        } else {
            (my, mh)
        };
        let vb_clamped = (vt + vh).min(my + mh);
        if vl > mx + 0.5 {
            p = p
                .fill_style(rgba_c(0, 0, 0, if is_dark { 0.24 } else { 0.06 }))
                .fill_rect(mx + 0.5, my + 0.5, vl - mx - 0.5, mh - 1.0);
        }
        if vr_clamped < mx + mw - 0.5 {
            p = p
                .fill_style(rgba_c(0, 0, 0, if is_dark { 0.24 } else { 0.06 }))
                .fill_rect(vr_clamped, my + 0.5, mx + mw - 0.5 - vr_clamped, mh - 1.0);
        }
        p = p
            .fill_style(rgba_c(accent[0], accent[1], accent[2], 0.16))
            .fill_rect(vl, vt, vw, vh)
            .fill_style(rgb_c(accent[0], accent[1], accent[2]))
            .fill_rect(vl, vt, vw, 1.8)
            .fill_rect(vl, vb_clamped - 1.8, vw, 1.8)
            .stroke_style(rgb_c(accent[0], accent[1], accent[2]))
            .line_width(1.1)
            .begin_path()
            .move_to(vl, vt)
            .line_to(vl, vb_clamped)
            .move_to(vr_clamped, vt)
            .line_to(vr_clamped, vb_clamped)
            .stroke();
    }

    p
}
