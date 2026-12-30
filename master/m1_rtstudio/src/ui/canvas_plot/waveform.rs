use super::*;

pub fn paint_waveform_preview_canvas(
    width: f32,
    height: f32,
    shape: &str,
    amp: f64,
    offset: f64,
    freq_hz: f64,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(90.0);
    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let bg = if is_dark {
        [15, 19, 27]
    } else {
        [243, 245, 248]
    };
    let border = if is_dark {
        [44, 52, 66]
    } else {
        [220, 224, 230]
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

    let safe_amp = if amp.is_finite() { amp } else { 0.0 };
    let safe_off = if offset.is_finite() { offset } else { 0.0 };
    let f = if freq_hz.is_finite() {
        freq_hz.abs().max(0.05)
    } else {
        1.0
    };
    let duration = (2.0 / f).max(0.002);
    let pad_l = 44.0_f32;
    let pad_r = 8.0_f32;
    let pad_t = 8.0_f32;
    let pad_b = 18.0_f32;
    let pw = (w - pad_l - pad_r).max(40.0);
    let ph = (h - pad_t - pad_b).max(32.0);

    let y_span = (safe_amp.abs() * 2.3).max(0.4);
    let y_lo = safe_off - y_span * 0.5;
    let y_hi = safe_off + y_span * 0.5;

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(6.0))
        .fill()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.0))
        .stroke();

    p = p
        .font(&pal::canvas_font_ui(400, 10.0))
        .fill_style(rgb_c(muted[0], muted[1], muted[2]));
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let gy = pad_t + ph - frac * ph;
        if i == 1 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.7))
                .line_width(0.8)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(pad_l, gy)
                .line_to(pad_l + pw, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v = y_lo + f64::from(frac) * (y_hi - y_lo);
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&format_eng_num(v, y_span), pad_l - 5.0, gy);
    }

    p = p
        .text_baseline(CanvasTextBaseline::Top)
        .text_align(CanvasTextAlign::Left)
        .fill_text("0 s", pad_l, pad_t + ph + 3.0)
        .text_align(CanvasTextAlign::Right)
        .fill_text(
            &format!("{} s", format_eng_num(duration, duration)),
            pad_l + pw,
            pad_t + ph + 3.0,
        );

    const SAMPLES: usize = 180;
    let pts: [(f32, f32); SAMPLES + 1] = std::array::from_fn(|i| {
        let frac = i as f64 / SAMPLES as f64;
        let t = frac * duration;
        let phase = (t * f).fract();
        let wave = match shape {
            "square" => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    phase * 4.0
                } else if phase < 0.75 {
                    2.0 - phase * 4.0
                } else {
                    phase * 4.0 - 4.0
                }
            }
            "sawtooth" | "trapezoid" => 2.0 * phase - 1.0,
            "chirp" => {
                let inst_f = f * (1.0 + 2.5 * frac);
                (std::f64::consts::TAU * inst_f * t).sin()
            }
            _ => (std::f64::consts::TAU * f * t).sin(),
        };
        let y = safe_off + safe_amp * wave;
        let sx = pad_l + (frac as f32) * pw;
        let sy = if y.is_finite() {
            pad_t + ph - (((y - y_lo) / (y_hi - y_lo)).clamp(0.0, 1.0) as f32) * ph
        } else {
            pad_t + ph * 0.5
        };
        (sx, sy)
    });

    let mid_y = pad_t + ph * 0.5;
    p = p
        .fill_style(rgba_c(
            accent[0],
            accent[1],
            accent[2],
            if is_dark { 0.13 } else { 0.09 },
        ))
        .begin_path()
        .move_to(pts[0].0, mid_y);
    for &(sx, sy) in &pts {
        p = p.line_to(sx, sy);
    }
    p = p
        .line_to(pts[SAMPLES].0, mid_y)
        .close_path()
        .fill()
        .stroke_style(rgba_c(
            accent[0],
            accent[1],
            accent[2],
            if is_dark { 0.20 } else { 0.13 },
        ))
        .line_width(3.8)
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .begin_path();
    for (i, &(sx, sy)) in pts.iter().enumerate() {
        p = if i == 0 {
            p.move_to(sx, sy)
        } else {
            p.line_to(sx, sy)
        };
    }
    p = p
        .stroke()
        .stroke_style(rgb_c(accent[0], accent[1], accent[2]))
        .line_width(1.7)
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .begin_path();
    for (i, &(sx, sy)) in pts.iter().enumerate() {
        p = if i == 0 {
            p.move_to(sx, sy)
        } else {
            p.line_to(sx, sy)
        };
    }
    p.stroke()
}

#[derive(Clone, Debug)]
pub struct WavePreviewCurve {
    pub label: String,
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub freq_hz: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
    pub rgb: [u8; 3],
}

impl WavePreviewCurve {
    fn eval(&self, t: f64) -> Option<f64> {
        if self.shape == "none" {
            return None;
        }
        let phase0 = self.phase_deg.to_radians() / std::f64::consts::TAU;
        match self.shape.as_str() {
            "sine" => {
                let f0 = self.freq_hz.max(0.01);
                Some(
                    self.offset
                        + self.amplitude * (std::f64::consts::TAU * (f0 * t + phase0)).sin(),
                )
            }
            "square" => {
                let u = (self.freq_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let duty = (self.duty_pct / 100.0).clamp(0.01, 0.99);
                Some(
                    self.offset
                        + if u < duty {
                            self.amplitude
                        } else {
                            -self.amplitude
                        },
                )
            }
            "triangle" => {
                let u = (self.freq_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let rise = (self.duty_pct / 100.0).clamp(0.0, 1.0);
                let tri = if rise <= 1e-4 {
                    1.0 - 2.0 * u
                } else if rise >= 0.9999 {
                    -1.0 + 2.0 * u
                } else if u < rise {
                    -1.0 + 2.0 * (u / rise)
                } else {
                    1.0 - 2.0 * ((u - rise) / (1.0 - rise))
                };
                Some(self.offset + self.amplitude * tri)
            }
            _ => None,
        }
    }
}

pub fn paint_multi_waveform_preview_canvas(
    width: f32,
    height: f32,
    curves: &[WavePreviewCurve],
    is_dark: bool,
) -> Painter {
    let w = width.max(120.0);
    let h = height.max(72.0);
    let surface = if is_dark {
        [31, 34, 40]
    } else {
        [255, 255, 255]
    };
    let bg = if is_dark {
        [22, 25, 31]
    } else {
        [246, 246, 249]
    };
    let border = if is_dark {
        [49, 52, 58]
    } else {
        [228, 228, 231]
    };
    let muted = if is_dark {
        [154, 158, 165]
    } else {
        [95, 99, 106]
    };

    let active: Vec<&WavePreviewCurve> = curves.iter().filter(|c| c.shape != "none").collect();
    let pad_l = 42.0_f32;
    let pad_r = 8.0_f32;
    let pad_t = if active.len() > 1 { 20.0_f32 } else { 8.0_f32 };
    let pad_b = 18.0_f32;
    let pw = (w - pad_l - pad_r).max(40.0);
    let ph = (h - pad_t - pad_b).max(28.0);

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .stroke();

    if active.is_empty() {
        return p
            .font(&pal::canvas_font_ui(400, 11.0))
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text("未启用波形通道", pad_l + pw * 0.5, pad_t + ph * 0.5);
    }

    let duration = active
        .iter()
        .map(|c| (2.0 / c.freq_hz.max(0.05)).max(0.002))
        .fold(0.002_f64, f64::max);

    let mut y_lo = f64::INFINITY;
    let mut y_hi = f64::NEG_INFINITY;
    for c in &active {
        let lo = c.offset - c.amplitude.abs();
        let hi = c.offset + c.amplitude.abs();
        y_lo = y_lo.min(lo);
        y_hi = y_hi.max(hi);
    }
    if !y_lo.is_finite() || !y_hi.is_finite() || (y_hi - y_lo).abs() < 1e-6 {
        let mid = if y_lo.is_finite() { y_lo } else { 0.0 };
        y_lo = mid - 1.0;
        y_hi = mid + 1.0;
    } else {
        let pad = (y_hi - y_lo) * 0.14;
        y_lo -= pad;
        y_hi += pad;
    }
    let y_span = (y_hi - y_lo).max(1e-6);

    p = p
        .font(&pal::canvas_font_ui(400, 10.0))
        .fill_style(rgb_c(muted[0], muted[1], muted[2]));
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let gy = pad_t + ph - frac * ph;
        if i == 1 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.8))
                .line_width(0.8)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(pad_l, gy)
                .line_to(pad_l + pw, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v = y_lo + f64::from(frac) * y_span;
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&format_eng_num(v, y_span), pad_l - 5.0, gy);
    }
    p = p
        .text_baseline(CanvasTextBaseline::Top)
        .text_align(CanvasTextAlign::Left)
        .fill_text("0 s", pad_l, pad_t + ph + 3.0)
        .text_align(CanvasTextAlign::Right)
        .fill_text(
            &format!("{} s", format_eng_num(duration, duration)),
            pad_l + pw,
            pad_t + ph + 3.0,
        );

    if active.len() > 1 {
        let mut lx = pad_l;
        for c in &active {
            p = p
                .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .begin_path()
                .arc(lx + 4.0, 10.0, 3.0, 0.0, std::f32::consts::TAU)
                .fill()
                .font(&pal::canvas_font_ui(500, 9.5))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&c.label, lx + 10.0, 10.0);
            lx += 14.0 + (c.label.chars().count() as f32) * 10.5;
        }
    }

    const MULTI_SAMPLES: usize = 220;
    for c in &active {
        let pts: [Option<(f32, f32)>; MULTI_SAMPLES + 1] = std::array::from_fn(|i| {
            let frac = i as f64 / MULTI_SAMPLES as f64;
            let t = frac * duration;
            let y = c.eval(t).filter(|v| v.is_finite())?;
            let sx = pad_l + (frac as f32) * pw;
            let sy = pad_t + ph - (((y - y_lo) / y_span).clamp(0.0, 1.0) as f32) * ph;
            Some((sx, sy))
        });

        p = p
            .stroke_style(rgba_c(
                c.rgb[0],
                c.rgb[1],
                c.rgb[2],
                if is_dark { 0.18 } else { 0.11 },
            ))
            .line_width(3.6)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();
        let mut started = false;
        for &(sx, sy) in pts.iter().flatten() {
            if !started {
                p = p.move_to(sx, sy);
                started = true;
            } else {
                p = p.line_to(sx, sy);
            }
        }
        p = p
            .stroke()
            .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
            .line_width(1.7)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();
        started = false;
        for &(sx, sy) in pts.iter().flatten() {
            if !started {
                p = p.move_to(sx, sy);
                started = true;
            } else {
                p = p.line_to(sx, sy);
            }
        }
        p = p.stroke();
    }
    p
}

#[derive(Clone, Debug)]
pub struct TrajectoryPreviewCurve {
    pub label: String,
    pub points: Vec<[f64; 2]>,
    pub step: bool,
    pub rgb: [u8; 3],
}

pub fn paint_trajectory_preview_canvas(
    width: f32,
    height: f32,
    loaded: bool,
    duration_s: f64,
    playhead_s: Option<f64>,
    curves: &[TrajectoryPreviewCurve],
    is_dark: bool,
) -> Painter {
    let w = width.max(120.0);
    let h = height.max(72.0);
    let surface = if is_dark {
        [31, 34, 40]
    } else {
        [255, 255, 255]
    };
    let bg = if is_dark {
        [22, 25, 31]
    } else {
        [246, 246, 249]
    };
    let border = if is_dark {
        [49, 52, 58]
    } else {
        [228, 228, 231]
    };
    let muted = if is_dark {
        [154, 158, 165]
    } else {
        [95, 99, 106]
    };
    let cursor_rgb = if is_dark {
        [244, 246, 250]
    } else {
        [45, 52, 66]
    };

    let active: Vec<&TrajectoryPreviewCurve> =
        curves.iter().filter(|c| !c.points.is_empty()).collect();
    if !loaded || active.is_empty() {
        let hint = if !loaded {
            "尚未导入轨迹文件"
        } else {
            "请选择通道数据列"
        };
        return Painter::new()
            .fill_style(rgb_c(bg[0], bg[1], bg[2]))
            .begin_path()
            .rect(rect_bounds(0.0, 0.0, w, h))
            .fill()
            .font(&pal::canvas_font_ui(400, 11.0))
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(hint, w * 0.5, h * 0.5);
    }

    let pad_l = 42.0_f32;
    let pad_r = 10.0_f32;
    let pad_t = if active.len() > 1 { 20.0_f32 } else { 8.0_f32 };
    let pad_b = 18.0_f32;
    let pw = (w - pad_l - pad_r).max(40.0);
    let ph = (h - pad_t - pad_b).max(28.0);

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .stroke();

    let dur = duration_s.max(
        active
            .iter()
            .filter_map(|c| c.points.last().map(|pt| pt[0]))
            .fold(0.0_f64, f64::max),
    );
    let eff_dur = dur.max(1e-6);

    let mut y_lo = f64::INFINITY;
    let mut y_hi = f64::NEG_INFINITY;
    for c in &active {
        for &[_, y] in &c.points {
            if y.is_finite() {
                y_lo = y_lo.min(y);
                y_hi = y_hi.max(y);
            }
        }
    }
    if !y_lo.is_finite() || !y_hi.is_finite() || (y_hi - y_lo).abs() < 1e-6 {
        let mid = if y_lo.is_finite() { y_lo } else { 0.0 };
        y_lo = mid - 1.0;
        y_hi = mid + 1.0;
    } else {
        let pad = (y_hi - y_lo) * 0.14;
        y_lo -= pad;
        y_hi += pad;
    }
    let y_span = (y_hi - y_lo).max(1e-6);

    p = p
        .font(&pal::canvas_font_ui(400, 10.0))
        .fill_style(rgb_c(muted[0], muted[1], muted[2]));
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let gy = pad_t + ph - frac * ph;
        if i == 1 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.8))
                .line_width(0.8)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(pad_l, gy)
                .line_to(pad_l + pw, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v = y_lo + f64::from(frac) * y_span;
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&format_eng_num(v, y_span), pad_l - 5.0, gy);
    }
    p = p
        .text_baseline(CanvasTextBaseline::Top)
        .text_align(CanvasTextAlign::Left)
        .fill_text("0 s", pad_l, pad_t + ph + 3.0)
        .text_align(CanvasTextAlign::Right)
        .fill_text(
            &format!("{} s", format_eng_num(dur, dur.max(0.01))),
            pad_l + pw,
            pad_t + ph + 3.0,
        );

    if active.len() > 1 {
        let mut lx = pad_l;
        for c in &active {
            p = p
                .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .begin_path()
                .arc(lx + 4.0, 10.0, 3.0, 0.0, std::f32::consts::TAU)
                .fill()
                .font(&pal::canvas_font_ui(500, 9.5))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&c.label, lx + 10.0, 10.0);
            lx += 14.0 + (c.label.chars().count() as f32) * 10.5;
        }
    }

    for c in &active {
        let mut coords: Vec<(f32, f32)> = Vec::with_capacity(c.points.len());
        for &[t, y] in &c.points {
            if !t.is_finite() || !y.is_finite() {
                continue;
            }
            let x_frac = if dur <= 1e-9 {
                0.5
            } else {
                (t / eff_dur).clamp(0.0, 1.0) as f32
            };
            let sx = pad_l + x_frac * pw;
            let sy = pad_t + ph - (((y - y_lo) / y_span).clamp(0.0, 1.0) as f32) * ph;
            coords.push((sx, sy));
        }
        if coords.is_empty() {
            continue;
        }

        let trace_path = |mut painter: Painter| -> Painter {
            if coords.len() == 1 {
                let (_, sy) = coords[0];
                painter = painter.move_to(pad_l, sy).line_to(pad_l + pw, sy);
                return painter;
            }
            for (idx, &(sx, sy)) in coords.iter().enumerate() {
                if idx == 0 {
                    painter = painter.move_to(sx, sy);
                } else if c.step {
                    let (_, prev_y) = coords[idx - 1];
                    painter = painter.line_to(sx, prev_y).line_to(sx, sy);
                } else {
                    painter = painter.line_to(sx, sy);
                }
            }
            painter
        };

        p = trace_path(
            p.stroke_style(rgba_c(
                c.rgb[0],
                c.rgb[1],
                c.rgb[2],
                if is_dark { 0.18 } else { 0.11 },
            ))
            .line_width(3.4)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path(),
        )
        .stroke();

        p = trace_path(
            p.stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .line_width(1.65)
                .line_cap(LineCap::Round)
                .line_join(LineJoin::Round)
                .begin_path(),
        )
        .stroke();
    }

    if let Some(cur_t) = playhead_s.filter(|v| v.is_finite() && dur > 1e-9) {
        let x_frac = (cur_t / eff_dur).clamp(0.0, 1.0) as f32;
        let cx = pad_l + x_frac * pw;
        p = p
            .stroke_style(rgba_c(cursor_rgb[0], cursor_rgb[1], cursor_rgb[2], 0.72))
            .line_width(1.1)
            .line_dash(&[px(2.5), px(2.0)])
            .begin_path()
            .move_to(cx, pad_t + 1.0)
            .line_to(cx, pad_t + ph - 1.0)
            .stroke()
            .line_dash(&[])
            .fill_style(rgb_c(cursor_rgb[0], cursor_rgb[1], cursor_rgb[2]))
            .begin_path()
            .arc(cx, pad_t + 3.0, 2.2, 0.0, std::f32::consts::TAU)
            .fill();
    }
    p
}
