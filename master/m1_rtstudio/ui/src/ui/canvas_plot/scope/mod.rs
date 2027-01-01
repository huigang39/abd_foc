use super::*;
mod axes;
mod bars;
mod characteristic;
pub use axes::PlotLayout;
pub use characteristic::characteristic_view;
mod labels;
mod lines;
mod model;
mod overview;
use axes::{TICK_GAP, fitted_bounds, format_tick_label};
use labels::{EndpointTag, paint_tags};
pub use model::*;

pub const OVERVIEW_WIDTH: usize = 144;

pub fn show_overview(width: f64, height: f64) -> bool {
    width > 420.0 && height > 195.0
}

pub type SampleReader<'a> = &'a dyn Fn(&ScopeCurve, f64) -> Option<(f64, String)>;

pub fn paint_scope_base(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    range: Option<(f64, f64)>,
) -> (Painter, PlotLayout) {
    let layout = plot.layout((width, height), range);
    let painter = paint_chart_base(plot, width, height, is_dark, &layout);
    (painter, layout)
}

pub fn paint_scope_hover(
    p: Painter,
    plot: &ScopePlot,
    is_dark: bool,
    hover_px_x: Option<f64>,
    read_sample: Option<SampleReader<'_>>,
    layout: &PlotLayout,
) -> (Painter, Option<ChartHoverReadout>) {
    paint_chart_hover(p, plot, is_dark, hover_px_x, read_sample, layout)
}

#[cfg(test)]
pub fn paint_scope_plot(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_px_x: Option<f64>,
    read_sample: Option<SampleReader<'_>>,
) -> (Painter, Option<ChartHoverReadout>) {
    let (p, layout) = paint_scope_base(plot, width, height, is_dark, None);
    paint_scope_hover(p, plot, is_dark, hover_px_x, read_sample, &layout)
}

fn axis_channel_color(curves: &[ScopeCurve], right: bool, normalized: bool) -> Option<[u8; 3]> {
    if normalized && curves.len() > 1 {
        return None;
    }
    let mut first_any: Option<[u8; 3]> = None;
    let mut any_uniform = true;
    let mut first_solid: Option<[u8; 3]> = None;
    let mut solid_uniform = true;
    for c in curves.iter().filter(|c| c.right_axis == right) {
        match first_any {
            None => first_any = Some(c.rgb),
            Some(rgb) if rgb != c.rgb => any_uniform = false,
            _ => {}
        }
        if c.pattern == CurvePattern::Solid && c.line_width > 0.0 {
            match first_solid {
                None => first_solid = Some(c.rgb),
                Some(rgb) if rgb != c.rgb => solid_uniform = false,
                _ => {}
            }
        }
    }
    if let Some(rgb) = first_solid {
        solid_uniform.then_some(rgb)
    } else {
        any_uniform.then_some(first_any?)
    }
}

fn axis_ink_rgb(color: [u8; 3], is_dark: bool) -> [u8; 3] {
    let luma =
        0.2126 * f32::from(color[0]) + 0.7152 * f32::from(color[1]) + 0.0722 * f32::from(color[2]);
    if is_dark {
        let t = if luma < 85.0 { 0.26 } else { 0.12 };
        mix_rgb(color, [255, 255, 255], t)
    } else {
        let t = if luma > 165.0 { 0.28 } else { 0.14 };
        mix_rgb(color, [0, 0, 0], t)
    }
}

pub(super) fn paint_chart_base(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    layout: &PlotLayout,
) -> Painter {
    let curves = &plot.curves;
    let tab = &plot.axes;
    let w = (width as f32).max(260.0);
    let h = (height as f32).max(100.0);

    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let plot_bg = if is_dark {
        [15, 19, 27]
    } else {
        [246, 248, 251]
    };
    let border = if is_dark {
        [44, 52, 66]
    } else {
        [220, 224, 230]
    };
    let fg = if is_dark {
        [227, 232, 240]
    } else {
        [40, 48, 59]
    };
    let muted = if is_dark {
        [142, 152, 170]
    } else {
        [107, 116, 130]
    };
    let accent = if is_dark {
        [179, 150, 239]
    } else {
        [124, 82, 204]
    };

    let has_right = layout.right.is_some();
    let has_points = curves.iter().any(|c| !c.points.is_empty());
    let compact = tab["compact"] == true;
    let normalized = tab["scaleMode"] == "normalized";
    let left_ch_rgb = axis_channel_color(curves, false, normalized);
    let right_ch_rgb = has_right
        .then(|| axis_channel_color(curves, true, normalized))
        .flatten();
    let left_ink = left_ch_rgb.map_or(muted, |c| axis_ink_rgb(c, is_dark));
    let right_ink = right_ch_rgb.map_or(muted, |c| axis_ink_rgb(c, is_dark));
    let left_tick_font = pal::canvas_font_ui(if left_ch_rgb.is_some() { 500 } else { 400 }, 11.0);
    let right_tick_font = pal::canvas_font_ui(if right_ch_rgb.is_some() { 500 } else { 400 }, 11.0);
    let gutter = layout.gutter as f32;
    let pad_t = layout.top;
    let (pad_l, pw, x_min, x_max) = layout.x_bounds;
    let bars = tab["binHz"]
        .as_f64()
        .map(|df| bars::Columns::new(x_min, x_max, df, pw as f32, curves.len()));
    let pad_l = pad_l as f32;
    let pw = pw as f32;
    let ph = layout.height;
    let min_x = pad_l;
    let min_y = pad_t;
    let max_x = pad_l + pw;
    let max_y = pad_t + ph;

    let x_span = (x_max - x_min).max(1e-9);
    let y1_min = layout.left.min;
    let y1_span = layout.left.span;
    let y1_max = y1_min + y1_span;
    let y2_min = layout.right.as_ref().map_or(0., |axis| axis.min);
    let y2_span = layout.right.as_ref().map_or(1., |axis| axis.span);

    let map_x = |x: f64| -> f32 { min_x + (((x - x_min) / x_span) as f32) * pw };
    let map_y1 = |y: f64| -> f32 { max_y - (((y - y1_min) / y1_span) as f32) * ph };
    let map_y2 = |y: f64| -> f32 { max_y - (((y - y2_min) / y2_span) as f32) * ph };

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(0.5, 0.5, w - 1.0, h - 1.0), px(6.5))
        .stroke()
        .fill_style(rgb_c(plot_bg[0], plot_bg[1], plot_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(min_x, min_y, pw, ph), px(4.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(min_x, min_y, pw, ph), px(4.0))
        .stroke();

    if let Some(c) = left_ch_rgb {
        p = p
            .stroke_style(rgba_c(c[0], c[1], c[2], if is_dark { 0.62 } else { 0.52 }))
            .line_width(1.5)
            .begin_path()
            .move_to(min_x, min_y + 3.0)
            .line_to(min_x, max_y - 3.0)
            .stroke();
    }
    if let Some(c) = right_ch_rgb {
        p = p
            .stroke_style(rgba_c(c[0], c[1], c[2], if is_dark { 0.62 } else { 0.52 }))
            .line_width(1.5)
            .begin_path()
            .move_to(max_x, min_y + 3.0)
            .line_to(max_x, max_y - 3.0)
            .stroke();
    }

    let y1_lbl = tab["yLabel"].as_str().unwrap_or("").trim();
    if !y1_lbl.is_empty() {
        p = p
            .font(&pal::canvas_font_ui(600, 11.0))
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Left)
            .fill_style(rgb_c(left_ink[0], left_ink[1], left_ink[2]))
            .fill_text(&format!("◀ {y1_lbl}"), 10.0, 15.0);
    }

    let y2_lbl_opt = tab["y2Label"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if has_right && let Some(y2_lbl) = y2_lbl_opt {
        p = p
            .font(&pal::canvas_font_ui(600, 11.0))
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Right)
            .fill_style(rgb_c(right_ink[0], right_ink[1], right_ink[2]))
            .fill_text(&format!("{y2_lbl} ▶"), w - 10.0, 15.0);
    }

    if !compact {
        let mut leg_x = if y1_lbl.is_empty() {
            min_x + 4.0
        } else {
            (min_x + 36.0).max(108.0)
        };
        let leg_max_x = if has_right && y2_lbl_opt.is_some() {
            w - 120.0
        } else {
            w - 16.0
        };
        for c in curves {
            let tag = if c.right_axis {
                format!("{} [右]", c.label)
            } else {
                c.label.clone()
            };
            let char_px: f32 = tag
                .chars()
                .map(|ch| if ch.is_ascii() { 7.2 } else { 12.4 })
                .sum();
            let est_w = 22.0 + char_px + 16.0;
            if leg_x + est_w > leg_max_x {
                break;
            }
            p = p
                .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .line_width(c.line_width.clamp(1.2, 3.2))
                .line_cap(LineCap::Round);
            match c.pattern {
                CurvePattern::Solid => {}
                CurvePattern::Dashed => {
                    p = p.line_dash(&[px(4.5), px(3.0)]);
                }
                CurvePattern::Dotted => {
                    p = p.line_dash(&[px(1.2), px(3.2)]);
                }
            }
            p = p
                .begin_path()
                .move_to(leg_x, 15.0)
                .line_to(leg_x + 15.0, 15.0)
                .stroke()
                .line_dash(&[])
                .font(&pal::canvas_font_ui(600, 11.0))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(fg[0], fg[1], fg[2]))
                .fill_text(&tag, leg_x + 20.0, 15.0);
            leg_x += est_w;
        }
    }

    p = p.font(&pal::canvas_font_ui(400, 11.0));
    let y_ticks = layout.left.labels.len() - 1;
    for i in 0..=y_ticks {
        let frac = i as f64 / y_ticks as f64;
        let gy = max_y - (frac as f32) * ph;
        if i > 0 && i < y_ticks {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.75)
                .line_dash(&[px(3.0), px(4.0)])
                .begin_path()
                .move_to(min_x, gy)
                .line_to(max_x, gy)
                .stroke()
                .line_dash(&[]);
        }
        p = p
            .font(&left_tick_font)
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(left_ink[0], left_ink[1], left_ink[2]))
            .fill_text(&layout.left.labels[i], min_x - TICK_GAP, gy);

        if let Some(axis) = &layout.right {
            p = p
                .font(&right_tick_font)
                .text_align(CanvasTextAlign::Left)
                .fill_style(rgb_c(right_ink[0], right_ink[1], right_ink[2]))
                .fill_text(&axis.labels[i], max_x + gutter + TICK_GAP, gy);
        }
    }

    p = p.font(&pal::canvas_font_ui(400, 11.0));
    let x_unit_lbl = tab["xLabel"].as_str().unwrap_or("").trim();
    let x_ticks = ((pw / 115.0).floor() as usize).clamp(2, 10);
    for i in 0..=x_ticks {
        let frac = i as f64 / x_ticks as f64;
        let gx = min_x + (frac as f32) * pw;
        if i > 0 && i < x_ticks {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.75)
                .line_dash(&[px(3.0), px(4.0)])
                .begin_path()
                .move_to(gx, min_y)
                .line_to(gx, max_y)
                .stroke()
                .line_dash(&[]);
        }
        let xv = x_min + frac * x_span;
        let xlbl = format_tick_label(xv, x_span / x_ticks as f64);
        let align = if i == 0 {
            CanvasTextAlign::Left
        } else if i == x_ticks {
            CanvasTextAlign::Right
        } else {
            CanvasTextAlign::Center
        };
        p = p
            .text_align(align)
            .text_baseline(CanvasTextBaseline::Top)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&xlbl, gx, max_y + 4.0);
    }

    if !x_unit_lbl.is_empty() {
        p = p
            .font(&pal::canvas_font_ui(500, 10.5))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Bottom)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(x_unit_lbl, min_x + pw * 0.5, h - 2.0);
    }

    if y1_min < 0.0 && y1_max > 0.0 {
        let zy = map_y1(0.0);
        p = p
            .stroke_style(rgba_c(muted[0], muted[1], muted[2], 0.35))
            .line_width(1.0)
            .begin_path()
            .move_to(min_x, zy)
            .line_to(max_x, zy)
            .stroke();
    }

    if !has_points {
        if show_overview(width, height) && curves.iter().any(|c| c.overview.len() >= 2) {
            p = lines::with_scratch_projection(|projection| {
                overview::draw(
                    p,
                    plot,
                    projection,
                    (max_x, max_y),
                    (x_min, x_max),
                    is_dark,
                    [surface, border, accent],
                )
            });
        }
        return p;
    }

    if let Some(trig) = tab.get("triggerMarker").filter(|v| v.is_object()) {
        if let Some(lvl) = trig["level"].as_f64() {
            let trig_right = has_right && trig["yAxis"].as_str() == Some("right");
            let ty = if trig_right { map_y2(lvl) } else { map_y1(lvl) };
            if ty >= min_y && ty <= max_y {
                let badge_x = if trig_right {
                    max_x - 16.0
                } else {
                    min_x + 2.0
                };
                p = p
                    .stroke_style(rgba_c(255, 212, 0, 0.85))
                    .line_width(1.0)
                    .line_dash(&[px(4.0), px(3.0)])
                    .begin_path()
                    .move_to(min_x, ty)
                    .line_to(max_x, ty)
                    .stroke()
                    .line_dash(&[])
                    .fill_style(rgb_c(255, 212, 0))
                    .begin_path()
                    .round_rect(rect_bounds(badge_x, ty - 7.0, 14.0, 14.0), px(3.0))
                    .fill()
                    .font(&pal::canvas_font_ui(700, 9.5))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(24, 24, 27))
                    .fill_text("T", badge_x + 7.0, ty);
            }
        }
        if trig["locked"].as_bool() == Some(true)
            && let Some(tt) = trig["t"].as_f64()
        {
            let tx = map_x(tt);
            if tx >= min_x && tx <= max_x {
                p = p
                    .stroke_style(rgba_c(255, 212, 0, 0.75))
                    .line_width(1.0)
                    .line_dash(&[px(2.5), px(2.5)])
                    .begin_path()
                    .move_to(tx, min_y)
                    .line_to(tx, max_y)
                    .stroke()
                    .line_dash(&[]);
            }
        }
    }

    let x_clip = compact.then_some((x_min, x_max));
    p = lines::with_scratch_projection(|projection| {
        let mut cur = if let Some(columns) = bars {
            columns.draw(p, curves, [min_x, min_y, max_x, max_y], |right, y| {
                if right { map_y2(y) } else { map_y1(y) }
            })
        } else {
            projection.draw(
                p,
                curves,
                [min_x, min_y, max_x, max_y],
                x_clip,
                is_dark,
                |right, x, y| (map_x(x), if right { map_y2(y) } else { map_y1(y) }),
            )
        };
        if show_overview(width, height) {
            cur = overview::draw(
                cur,
                plot,
                projection,
                (max_x, max_y),
                (x_min, x_max),
                is_dark,
                [surface, border, accent],
            );
        }
        cur
    });

    for (slot_key, tag, col_rgb, y_off) in [
        ("cursorA", "A", [124, 82, 204], 12.0_f32),
        ("cursorB", "B", [217, 119, 6], 30.0_f32),
    ] {
        if let Some(cx_val) = tab[slot_key].as_f64() {
            let cx = map_x(cx_val);
            if cx >= min_x && cx <= max_x {
                let badge_txt = format!("{tag}: {} s", format_eng_num(cx_val, x_span));
                let bw = 58.0_f32.max(badge_txt.len() as f32 * 6.8 + 10.0);
                let bx = (cx + 4.0).min(max_x - bw - 3.0);
                p = p
                    .stroke_style(rgba_c(col_rgb[0], col_rgb[1], col_rgb[2], 0.16))
                    .line_width(4.5)
                    .begin_path()
                    .move_to(cx, min_y)
                    .line_to(cx, max_y)
                    .stroke()
                    .stroke_style(rgb_c(col_rgb[0], col_rgb[1], col_rgb[2]))
                    .line_width(1.3)
                    .line_dash(&[px(5.0), px(3.0)])
                    .begin_path()
                    .move_to(cx, min_y)
                    .line_to(cx, max_y)
                    .stroke()
                    .line_dash(&[])
                    .fill_style(rgb_c(col_rgb[0], col_rgb[1], col_rgb[2]))
                    .begin_path()
                    .round_rect(rect_bounds(bx, min_y + y_off - 8.0, bw, 16.0), px(3.5))
                    .fill()
                    .font(&pal::canvas_font_ui(600, 10.0))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(255, 255, 255))
                    .fill_text(&badge_txt, bx + bw * 0.5, min_y + y_off);
            }
        }
    }

    if gutter > 0.0 {
        let mut tags = Vec::with_capacity(curves.len());
        for curve in curves {
            if let (Some(text), Some(&[x, value])) = (&curve.latest, curve.points.last()) {
                let y = if curve.right_axis {
                    map_y2(value)
                } else {
                    map_y1(value)
                };
                tags.push(EndpointTag {
                    text,
                    color: curve.rgb,
                    x: map_x(x).clamp(min_x, max_x),
                    y: y.clamp(min_y, max_y),
                });
            }
        }
        p = paint_tags(p, tags, max_x, min_y, max_y, gutter, is_dark);
    }

    p
}

fn paint_chart_hover(
    mut p: Painter,
    plot: &ScopePlot,
    is_dark: bool,
    hover_px_x: Option<f64>,
    read_sample: Option<SampleReader<'_>>,
    layout: &PlotLayout,
) -> (Painter, Option<ChartHoverReadout>) {
    let Some(hx_raw) = hover_px_x else {
        return (p, None);
    };
    let curves = &plot.curves;
    if !curves.iter().any(|c| !c.points.is_empty()) {
        return (p, None);
    }
    let tab = &plot.axes;
    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let fg = if is_dark {
        [227, 232, 240]
    } else {
        [40, 48, 59]
    };
    let muted = if is_dark {
        [142, 152, 170]
    } else {
        [107, 116, 130]
    };

    let compact = tab["compact"] == true;
    let pad_t = layout.top;
    let (pad_l_f64, pw_f64, x_min, x_max) = layout.x_bounds;
    let bars = tab["binHz"]
        .as_f64()
        .map(|df| bars::Columns::new(x_min, x_max, df, pw_f64 as f32, curves.len()));
    let pad_l = pad_l_f64 as f32;
    let pw = pw_f64 as f32;
    let ph = layout.height;
    let min_x = pad_l;
    let min_y = pad_t;
    let max_x = pad_l + pw;
    let max_y = pad_t + ph;

    let x_span = (x_max - x_min).max(1e-9);
    let y1_min = layout.left.min;
    let y1_span = layout.left.span;
    let y2_min = layout.right.as_ref().map_or(0., |axis| axis.min);
    let y2_span = layout.right.as_ref().map_or(1., |axis| axis.span);

    let map_x = |x: f64| -> f32 { min_x + (((x - x_min) / x_span) as f32) * pw };
    let map_y1 = |y: f64| -> f32 { max_y - (((y - y1_min) / y1_span) as f32) * ph };
    let map_y2 = |y: f64| -> f32 { max_y - (((y - y2_min) / y2_span) as f32) * ph };

    let snapped_px_x = if let Some(columns) = bars
        && hx_raw >= min_x as f64
        && hx_raw <= max_x as f64
    {
        let hz = x_min + (hx_raw - min_x as f64) / pw_f64 * x_span;
        f64::from(map_x(columns.snap(hz, curves, [y1_span, y2_span])))
    } else {
        hx_raw
    };

    let hx = snapped_px_x as f32;
    if hx < min_x || hx > max_x {
        return (p, None);
    }

    let x_unit_lbl = tab["xLabel"].as_str().unwrap_or("").trim();
    let norm = f64::from(((hx - min_x) / pw).clamp(0.0, 1.0));
    let x_val = x_min + norm * x_span;

    p = p
        .stroke_style(rgba_c(
            muted[0],
            muted[1],
            muted[2],
            if is_dark { 0.12 } else { 0.08 },
        ))
        .line_width(5.0)
        .begin_path()
        .move_to(hx, min_y)
        .line_to(hx, max_y)
        .stroke()
        .stroke_style(rgba_c(muted[0], muted[1], muted[2], 0.65))
        .line_width(1.0)
        .line_dash(&[px(3.0), px(3.0)])
        .begin_path()
        .move_to(hx, min_y)
        .line_to(hx, max_y)
        .stroke()
        .line_dash(&[]);

    let mut items = Vec::with_capacity(curves.len());
    for c in curves {
        let point = if let Some(read) = read_sample {
            read(c, x_val).map(|(y, value)| (x_val, y, value))
        } else {
            let idx = c.points.partition_point(|point| point[0] < x_val);
            let neighbors = &c.points[idx.saturating_sub(1)..(idx + 1).min(c.points.len())];
            neighbors
                .iter()
                .min_by(|a, b| (a[0] - x_val).abs().total_cmp(&(b[0] - x_val).abs()))
                .map(|&[x, sy_v]| {
                    let y_sp = if c.right_axis { y2_span } else { y1_span };
                    let val_txt = if bars.is_some() {
                        bars::units(sy_v, &c.unit)
                    } else if c.line_width == 0.
                        && let Some(unit) = tab["xUnit"].as_str()
                    {
                        format!(
                            "{} {} @ {} {unit}",
                            format_eng_num(sy_v, y_sp),
                            c.unit,
                            format_eng_num(x, x_span)
                        )
                    } else if c.unit.is_empty() {
                        format_eng_num(sy_v, y_sp)
                    } else {
                        format!("{} {}", format_eng_num(sy_v, y_sp), c.unit)
                    };
                    (x, sy_v, val_txt)
                })
        };
        if let Some((sx_v, sy_v, val_txt)) = point {
            let dx = map_x(sx_v);
            let dy = if c.right_axis {
                map_y2(sy_v)
            } else {
                map_y1(sy_v)
            };
            if dx >= min_x && dx <= max_x && dy >= min_y && dy <= max_y {
                p = p
                    .fill_style(rgba_c(
                        c.rgb[0],
                        c.rgb[1],
                        c.rgb[2],
                        if is_dark { 0.28 } else { 0.20 },
                    ))
                    .begin_path()
                    .round_rect(rect_bounds(dx - 6.6, dy - 6.6, 13.2, 13.2), px(6.6))
                    .fill()
                    .fill_style(rgb_c(surface[0], surface[1], surface[2]))
                    .begin_path()
                    .round_rect(rect_bounds(dx - 4.2, dy - 4.2, 8.4, 8.4), px(4.2))
                    .fill()
                    .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                    .begin_path()
                    .round_rect(rect_bounds(dx - 2.6, dy - 2.6, 5.2, 5.2), px(2.6))
                    .fill();
            }
            let color = format!("#{:02X}{:02X}{:02X}", c.rgb[0], c.rgb[1], c.rgb[2]);
            if bars.is_some()
                && matches!(c.unit.as_str(), "°C" | "℃")
                && let Some(mean) = tab["means"][c.source_col.to_string()].as_f64()
            {
                items.push(SeriesReadoutItem {
                    label: format!("{}均值", c.label),
                    color: color.clone(),
                    value_text: bars::units(mean, &c.unit),
                });
            }
            items.push(SeriesReadoutItem {
                label: if bars.is_some() {
                    format!("{}幅值", c.label)
                } else {
                    c.label.clone()
                },
                color,
                value_text: val_txt,
            });
        }
    }

    if items.is_empty() {
        return (p, None);
    }

    let x_txt = if let Some(columns) = bars {
        let hz = if columns.bin > 0. {
            (x_val / columns.bin).round() * columns.bin
        } else {
            x_val
        };
        format!("f = {}", bars::units(hz, "Hz"))
    } else if x_unit_lbl.contains("Hz") {
        format!("f = {} Hz", format_eng_num(x_val, x_span))
    } else if let Some(unit) = tab["xUnit"].as_str() {
        let label = tab["xSymbol"].as_str().unwrap_or(match unit {
            "rad" => "θ",
            "ms" | "s" => "t",
            _ => "ω",
        });
        format!("{label} = {} {unit}", format_eng_num(x_val, x_span))
    } else {
        format!("t = {} s", format_eng_num(x_val, x_span))
    };

    let show_axis_badge = compact || tab["hoverOverlay"] == true || x_unit_lbl.contains("Hz");
    if show_axis_badge {
        let badge_w = ((x_txt.chars().count() as f32) * 6.8 + 14.0).min(pw);
        if badge_w >= 62.0 {
            let x = (hx - badge_w * 0.5).clamp(min_x, (max_x - badge_w).max(min_x));
            let mask_x = (x - 10.0).max(min_x - 16.0);
            let mask_w = (badge_w + 20.0).min(max_x + 16.0 - mask_x);
            p = p
                .fill_style(rgb_c(surface[0], surface[1], surface[2]))
                .fill_rect(mask_x, max_y + 1.0, mask_w, 18.0)
                .fill_style(rgb_c(fg[0], fg[1], fg[2]))
                .begin_path()
                .round_rect(rect_bounds(x, max_y + 1.0, badge_w, 17.0), px(4.0))
                .fill()
                .font("500 11px 'Consolas', monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(surface[0], surface[1], surface[2]))
                .fill_text(&x_txt, x + badge_w * 0.5, max_y + 9.5);
        }
    }

    if show_axis_badge && pw > 194. && ph >= 54. {
        let width = (pw - 14.).min(230.);
        let x = if hx + 12. + width <= max_x - 5. {
            hx + 12.
        } else {
            (hx - width - 12.).max(min_x + 5.)
        };
        p = labels::paint_readout(p, &items, x, min_y + 6., width, ph, is_dark);
    }

    let hover_readout = ChartHoverReadout {
        x_text: x_txt,
        items,
    };
    (p, Some(hover_readout))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_curve(rgb: [u8; 3], right_axis: bool, pattern: CurvePattern) -> ScopeCurve {
        ScopeCurve {
            source_col: 0,
            normalization: None,
            label: "ch".into(),
            unit: "A".into(),
            rgb,
            right_axis,
            pattern,
            line_width: 1.6,
            point_size: 0.0,
            points: vec![[0.0, -1.0], [1.0, 1.0]],
            overview: Vec::new(),
            latest: None,
        }
    }

    #[test]
    fn axis_channel_color_matches_single_or_primary_solid_curve_per_side() {
        let red = [239, 68, 68];
        let blue = [14, 165, 233];
        let green = [52, 211, 153];
        let amber = [245, 158, 11];

        let dual = vec![
            sample_curve(red, false, CurvePattern::Solid),
            sample_curve(blue, true, CurvePattern::Solid),
        ];
        assert_eq!(axis_channel_color(&dual, false, false), Some(red));
        assert_eq!(axis_channel_color(&dual, true, false), Some(blue));
        assert_eq!(axis_channel_color(&dual, false, true), None);

        let tx_plus_rx = vec![
            sample_curve(blue, false, CurvePattern::Solid),
            sample_curve(green, false, CurvePattern::Dashed),
            sample_curve(red, true, CurvePattern::Solid),
        ];
        assert_eq!(axis_channel_color(&tx_plus_rx, false, false), Some(blue));
        assert_eq!(axis_channel_color(&tx_plus_rx, true, false), Some(red));

        let shared_left = vec![
            sample_curve(blue, false, CurvePattern::Solid),
            sample_curve(amber, false, CurvePattern::Solid),
            sample_curve(red, true, CurvePattern::Solid),
        ];
        assert_eq!(axis_channel_color(&shared_left, false, false), None);
        assert_eq!(axis_channel_color(&shared_left, true, false), Some(red));
    }
}
