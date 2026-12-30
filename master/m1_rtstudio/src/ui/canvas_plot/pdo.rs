use super::*;
use std::time::{Duration, Instant};

pub const PDO_READOUT_INTERVAL: Duration = Duration::from_millis(180);
pub const PDO_READOUT_INTERVAL_S: f64 = 0.180;

pub fn is_lcd_text(text: &str) -> bool {
    let s = text.trim();
    !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'-' | b'+' | b'.' | b':' | b'/' | b'_' | b'=' | b' ')
        })
}

pub fn lcd_text_layout_units(text: &str) -> f32 {
    let s = text.trim();
    let raw_units: f32 = s
        .chars()
        .map(|ch| if matches!(ch, '.' | ':') { 0.35 } else { 0.62 })
        .sum();
    let bytes = s.as_bytes();
    let is_hex = bytes.len() > 2 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X');
    let is_decimal = !is_hex
        && !bytes.is_empty()
        && bytes.iter().any(u8::is_ascii_digit)
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || matches!(*b, b'-' | b'+' | b'.'));
    if !is_decimal {
        return raw_units.max(1.0);
    }
    let has_sign = matches!(bytes[0], b'-' | b'+');
    let signed_units = if has_sign {
        raw_units
    } else {
        raw_units + 0.62
    };
    let floor = if bytes.contains(&b'.') { 4.07 } else { 3.72 };
    signed_units.max(floor)
}

pub fn format_pdo_numeric(value: f64, decimals: u8) -> String {
    if !value.is_finite() {
        return "---".to_owned();
    }
    if decimals == 0 {
        let r = value.round();
        let clean = if r == 0.0 { 0.0 } else { r };
        format!("{clean:.0}")
    } else {
        let lsb = 10.0_f64.powi(-(decimals as i32));
        let clean = if value.abs() < 0.5 * lsb { 0.0 } else { value };
        let prec = decimals as usize;
        format!("{clean:.prec$}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdoReadoutSpec {
    pub decimals: u8,
    pub epoch: u64,
    pub scale: f64,
    pub single_turn: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PdoReadoutStabilizer {
    shown_value: Option<f64>,
    shown_text: String,
    last_wall: Option<Instant>,
    last_sample_t: Option<f64>,
    epoch: u64,
    scale_bits: u64,
    single_turn: bool,
    decimals: u8,
}

impl PdoReadoutStabilizer {
    pub fn reset(&mut self) {
        self.shown_value = None;
        self.shown_text.clear();
        self.last_wall = None;
        self.last_sample_t = None;
    }

    pub fn update(
        &mut self,
        value: f64,
        spec: PdoReadoutSpec,
        sample_t: Option<f64>,
        now: Instant,
    ) -> String {
        if !value.is_finite() {
            self.reset();
            return "---".to_owned();
        }
        let lsb = if spec.decimals == 0 {
            1.0
        } else {
            10.0_f64.powi(-(spec.decimals as i32))
        };
        let period = spec
            .single_turn
            .then(|| std::f64::consts::TAU * spec.scale.abs())
            .filter(|p| p.is_finite() && *p > 0.0);
        let mut clean = if value.abs() < 0.5 * lsb { 0.0 } else { value };
        if let Some(p) = period
            && (p - clean).abs() < 0.5 * lsb
        {
            clean = 0.0;
        }

        let scale_bits = spec.scale.to_bits();
        let time_rewound = match (sample_t, self.last_sample_t) {
            (Some(cur_t), Some(prev_t)) => cur_t + 1e-6 < prev_t,
            _ => false,
        };
        let cfg_changed = self.shown_value.is_none()
            || self.epoch != spec.epoch
            || self.scale_bits != scale_bits
            || self.single_turn != spec.single_turn
            || self.decimals != spec.decimals
            || time_rewound;

        if cfg_changed {
            self.commit(clean, spec, sample_t, now);
            return self.shown_text.clone();
        }

        let prev = self.shown_value.unwrap_or(clean);
        let enter_zero = prev != 0.0
            && (value.abs() <= 0.35 * lsb
                || period.is_some_and(|p| (p - value).abs() <= 0.35 * lsb));
        if enter_zero {
            clean = 0.0;
        }

        let raw_diff = (clean - prev).abs();
        let delta = match period {
            Some(p) if raw_diff > 0.5 * p => (p - raw_diff).abs(),
            _ => raw_diff,
        };

        if !enter_zero && delta < 0.85 * lsb {
            return self.shown_text.clone();
        }

        let step_thresh = (12.0 * lsb).max(0.02 * prev.abs().max(clean.abs()));
        let zero_step = clean == 0.0 && prev.abs() >= 2.0 * lsb;
        let wall_due = self
            .last_wall
            .is_none_or(|t0| now.saturating_duration_since(t0) >= PDO_READOUT_INTERVAL);
        let sample_due = match (sample_t, self.last_sample_t) {
            (Some(t1), Some(t0)) => t1 - t0 >= PDO_READOUT_INTERVAL_S - 1e-6,
            _ => false,
        };

        if delta >= step_thresh || zero_step || wall_due || sample_due {
            self.commit(clean, spec, sample_t, now);
        }
        self.shown_text.clone()
    }

    fn commit(&mut self, clean: f64, spec: PdoReadoutSpec, sample_t: Option<f64>, now: Instant) {
        self.shown_value = Some(clean);
        self.shown_text = format_pdo_numeric(clean, spec.decimals);
        self.last_wall = Some(now);
        self.last_sample_t = sample_t;
        self.epoch = spec.epoch;
        self.scale_bits = spec.scale.to_bits();
        self.single_turn = spec.single_turn;
        self.decimals = spec.decimals;
    }
}

pub fn pdo_tile_tinted_rgb(
    color_idx: usize,
    color_hex: Option<&str>,
    is_dark: bool,
) -> ([u8; 3], [u8; 3]) {
    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);
    let tile_bg = mix_rgb(ch_rgb, surface, if is_dark { 0.72 } else { 0.74 });
    (tile_bg, ch_rgb)
}

pub fn paint_pdo_sparkline_canvas(
    width: f32,
    height: f32,
    unit: &str,
    points: &[[f64; 2]],
    color_idx: usize,
    color_hex: Option<&str>,
    is_dark: bool,
) -> Painter {
    let w = width.max(24.0);
    let h = height.max(24.0);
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
    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.5, w, h - 1.0), px(4.5))
        .fill()
        .stroke_style(rgba_c(border[0], border[1], border[2], 0.55))
        .line_width(0.8)
        .begin_path()
        .round_rect(rect_bounds(0.4, 0.9, w - 0.8, h - 1.8), px(4.2))
        .stroke();

    let mut first_pt: Option<[f64; 2]> = None;
    let mut last_pt: Option<[f64; 2]> = None;
    let mut lo_raw = f64::INFINITY;
    let mut hi_raw = f64::NEG_INFINITY;
    let mut finite_cnt = 0usize;
    for &pt in points {
        if pt[0].is_finite() && pt[1].is_finite() {
            if first_pt.is_none() {
                first_pt = Some(pt);
            }
            last_pt = Some(pt);
            lo_raw = lo_raw.min(pt[1]);
            hi_raw = hi_raw.max(pt[1]);
            finite_cnt += 1;
        }
    }

    if finite_cnt >= 2
        && let (Some(p0), Some(p1)) = (first_pt, last_pt)
    {
        let t0 = p0[0];
        let t1 = p1[0];
        let t_span = (t1 - t0).max(1e-9);
        let min_span = minimum_sparkline_span(unit);
        let raw_span = ((hi_raw - lo_raw) * 1.25).max(min_span).max(1e-4);
        let exp10 = 10.0_f64.powf(raw_span.log10().floor());
        let norm_sp = raw_span / exp10;
        let nice_mult = if norm_sp <= 1.0 {
            1.0
        } else if norm_sp <= 1.5 {
            1.5
        } else if norm_sp <= 2.0 {
            2.0
        } else if norm_sp <= 3.0 {
            3.0
        } else if norm_sp <= 5.0 {
            5.0
        } else if norm_sp <= 7.5 {
            7.5
        } else {
            10.0
        };
        let span = (nice_mult * exp10).max(min_span);
        let center_step = (span * 0.10).max(1e-6);
        let center = (((hi_raw + lo_raw) * 0.5) / center_step).round() * center_step;
        let low = center - span * 0.5;

        p = p
            .stroke_style(rgba_c(border[0], border[1], border[2], 0.45))
            .line_width(0.7)
            .begin_path()
            .move_to(2.0, h * 0.5)
            .line_to(w - 2.0, h * 0.5)
            .stroke();

        let project = |pt: [f64; 2]| -> (f32, f32) {
            let nx = ((pt[0] - t0) / t_span).clamp(0.0, 1.0) as f32;
            let ny = ((pt[1] - low) / span).clamp(0.0, 1.0) as f32;
            (
                2.5 + nx * (w - 5.0).max(1.0),
                h - 3.5 - ny * (h - 7.0).max(1.0),
            )
        };

        let (first_x, first_y) = project(p0);
        let (last_x, last_y) = project(p1);
        let base_y = h - 1.5;

        let plot_min_x = 2.5_f32;
        let plot_max_x = 2.5 + (w - 5.0).max(1.0);
        let plot_min_y = 1.5_f32;
        let plot_max_y = h - 1.5;
        let plot_w = (plot_max_x - plot_min_x).max(1.0);

        let mut approx_arc = 0.0_f32;
        let mut prev_proj: Option<(f32, f32)> = None;
        let mut monotonic_x = true;
        if finite_cnt >= 48 {
            for &pt in points {
                if pt[0].is_finite() && pt[1].is_finite() {
                    let cur = project(pt);
                    if let Some(prev) = prev_proj {
                        if cur.0 < prev.0 - 0.05 {
                            monotonic_x = false;
                            break;
                        }
                        approx_arc += (cur.0 - prev.0).abs() + (cur.1 - prev.1).abs();
                    }
                    prev_proj = Some(cur);
                }
            }
        }

        if finite_cnt >= 48 && monotonic_x && approx_arc > plot_w * 3.5 {
            let cols_n = (plot_w.ceil() as usize).clamp(1, 512);
            let inv_col_w = cols_n as f32 / plot_w;
            let col_w = plot_w / cols_n as f32;
            let mut col_x = [0.0_f32; 512];
            let mut col_top = [f32::INFINITY; 512];
            let mut col_bot = [f32::NEG_INFINITY; 512];

            let mut prev_opt: Option<(f32, f32)> = None;
            for &pt in points {
                if pt[0].is_finite() && pt[1].is_finite() {
                    let cur = project(pt);
                    if let Some(prev) = prev_opt {
                        let (a, b) = if prev.0 <= cur.0 {
                            (prev, cur)
                        } else {
                            (cur, prev)
                        };
                        let c0 =
                            (((a.0 - plot_min_x) * inv_col_w).max(0.0) as usize).min(cols_n - 1);
                        let c1 =
                            (((b.0 - plot_min_x) * inv_col_w).max(0.0) as usize).min(cols_n - 1);
                        if c0 == c1 {
                            if col_top[c0] > col_bot[c0] {
                                col_x[c0] = 0.5 * (a.0 + b.0);
                            }
                            col_top[c0] = col_top[c0].min(a.1.min(b.1));
                            col_bot[c0] = col_bot[c0].max(a.1.max(b.1));
                        } else {
                            let dx = (b.0 - a.0).max(1e-6);
                            for c in c0..=c1 {
                                let xl = if c == c0 {
                                    a.0
                                } else {
                                    plot_min_x + c as f32 * col_w
                                };
                                let xr = if c == c1 {
                                    b.0
                                } else {
                                    plot_min_x + (c + 1) as f32 * col_w
                                };
                                let tl = ((xl - a.0) / dx).clamp(0.0, 1.0);
                                let tr = ((xr - a.0) / dx).clamp(0.0, 1.0);
                                let yl = a.1 + tl * (b.1 - a.1);
                                let yr = a.1 + tr * (b.1 - a.1);
                                if col_top[c] > col_bot[c] {
                                    col_x[c] = 0.5 * (xl + xr);
                                }
                                col_top[c] = col_top[c].min(yl.min(yr));
                                col_bot[c] = col_bot[c].max(yl.max(yr));
                            }
                        }
                    }
                    prev_opt = Some(cur);
                }
            }

            const TILE_COLS: usize = 16;
            p = p.fill_style(rgba_c(
                ch_rgb[0],
                ch_rgb[1],
                ch_rgb[2],
                if is_dark { 0.15 } else { 0.11 },
            ));
            let mut idx = 0usize;
            while idx < cols_n {
                while idx < cols_n && col_top[idx] > col_bot[idx] {
                    idx += 1;
                }
                if idx >= cols_n {
                    break;
                }
                let start = idx;
                while idx < cols_n && col_top[idx] <= col_bot[idx] {
                    idx += 1;
                }
                let run_len = idx - start;
                let run_xl = if start == 0 {
                    first_x.min((col_x[start] - 0.5).max(plot_min_x))
                } else {
                    (col_x[start] - 0.5).max(plot_min_x)
                };
                let run_xr = if idx == cols_n {
                    last_x.max((col_x[idx - 1] + 0.5).min(plot_max_x))
                } else {
                    (col_x[idx - 1] + 0.5).min(plot_max_x)
                };
                for off in (0..run_len).step_by(TILE_COLS) {
                    let t_start = start + off;
                    let t_end = (t_start + TILE_COLS).min(idx);
                    let (xl, ytl) = if t_start == start {
                        (run_xl, col_top[start])
                    } else {
                        (
                            0.5 * (col_x[t_start - 1] + col_x[t_start]),
                            0.5 * (col_top[t_start - 1] + col_top[t_start]),
                        )
                    };
                    let (xr, ytr) = if t_end == idx {
                        (run_xr, col_top[idx - 1])
                    } else {
                        (
                            0.5 * (col_x[t_end - 1] + col_x[t_end]),
                            0.5 * (col_top[t_end - 1] + col_top[t_end]),
                        )
                    };
                    let k_first = if t_start == start { start + 1 } else { t_start };
                    let k_last = if t_end == idx { idx - 1 } else { t_end };
                    p = p.begin_path().move_to(xl, base_y).line_to(xl, ytl);
                    let mut prev_y = ytl;
                    for c in k_first..k_last {
                        let y = col_top[c];
                        let next_y = if c + 1 < k_last { col_top[c + 1] } else { ytr };
                        if (y - prev_y).abs() < 0.15 && (next_y - y).abs() < 0.15 {
                            continue;
                        }
                        p = p.line_to(col_x[c], y);
                        prev_y = y;
                    }
                    p = p.line_to(xr, ytr).line_to(xr, base_y).close_path().fill();
                }
            }

            for (half_pad, alpha) in [
                (1.5_f32, Some(if is_dark { 0.20_f32 } else { 0.13_f32 })),
                (0.7_f32, None),
            ] {
                p = match alpha {
                    Some(a) => p.fill_style(rgba_c(ch_rgb[0], ch_rgb[1], ch_rgb[2], a)),
                    None => p.fill_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2])),
                };
                let top_at = |k: usize| (col_top[k] - half_pad).clamp(plot_min_y, plot_max_y);
                let bot_at = |k: usize| {
                    let yt = top_at(k);
                    (col_bot[k] + half_pad)
                        .clamp(plot_min_y, plot_max_y)
                        .max(yt + 0.45)
                };
                let mut idx = 0usize;
                while idx < cols_n {
                    while idx < cols_n && col_top[idx] > col_bot[idx] {
                        idx += 1;
                    }
                    if idx >= cols_n {
                        break;
                    }
                    let start = idx;
                    while idx < cols_n && col_top[idx] <= col_bot[idx] {
                        idx += 1;
                    }
                    let run_len = idx - start;
                    let run_xl = (col_x[start] - 0.5).max(plot_min_x);
                    let run_xr = (col_x[idx - 1] + 0.5).min(plot_max_x);
                    if run_len == 1 {
                        let yt = top_at(start);
                        let yb = bot_at(start);
                        p = p
                            .begin_path()
                            .move_to(run_xl, yt)
                            .line_to(run_xr, yt)
                            .line_to(run_xr, yb)
                            .line_to(run_xl, yb)
                            .close_path()
                            .fill();
                    } else {
                        for off in (0..run_len).step_by(TILE_COLS) {
                            let t_start = start + off;
                            let t_end = (t_start + TILE_COLS).min(idx);
                            let (xl, ytl, ybl) = if t_start == start {
                                (run_xl, top_at(start), bot_at(start))
                            } else {
                                (
                                    0.5 * (col_x[t_start - 1] + col_x[t_start]),
                                    0.5 * (top_at(t_start - 1) + top_at(t_start)),
                                    0.5 * (bot_at(t_start - 1) + bot_at(t_start)),
                                )
                            };
                            let (xr, ytr, ybr) = if t_end == idx {
                                (run_xr, top_at(idx - 1), bot_at(idx - 1))
                            } else {
                                (
                                    0.5 * (col_x[t_end - 1] + col_x[t_end]),
                                    0.5 * (top_at(t_end - 1) + top_at(t_end)),
                                    0.5 * (bot_at(t_end - 1) + bot_at(t_end)),
                                )
                            };
                            let k_first = if t_start == start { start + 1 } else { t_start };
                            let k_last = if t_end == idx { idx - 1 } else { t_end };
                            p = p.begin_path().move_to(xl, ytl);
                            let mut prev_yt = ytl;
                            for c in k_first..k_last {
                                let yt = top_at(c);
                                let next_y = if c + 1 < k_last { top_at(c + 1) } else { ytr };
                                if (yt - prev_yt).abs() < 0.15 && (next_y - yt).abs() < 0.15 {
                                    continue;
                                }
                                p = p.line_to(col_x[c], yt);
                                prev_yt = yt;
                            }
                            p = p.line_to(xr, ytr).line_to(xr, ybr);
                            let mut prev_yb = ybr;
                            for c in (k_first..k_last).rev() {
                                let yb = bot_at(c);
                                let next_y = if c > k_first { bot_at(c - 1) } else { ybl };
                                if (yb - prev_yb).abs() < 0.15 && (next_y - yb).abs() < 0.15 {
                                    continue;
                                }
                                p = p.line_to(col_x[c], yb);
                                prev_yb = yb;
                            }
                            p = p.line_to(xl, ybl).close_path().fill();
                        }
                    }
                }
            }
        } else {
            let mut slim: Vec<(f32, f32)> = Vec::with_capacity(finite_cnt.min(256));
            for &pt in points {
                if pt[0].is_finite() && pt[1].is_finite() {
                    let cur = project(pt);
                    if slim.len() >= 2 {
                        let n = slim.len();
                        let prev = slim[n - 1];
                        let prev2 = slim[n - 2];
                        if cur.0 >= prev.0
                            && prev.0 >= prev2.0
                            && (prev.1 - prev2.1).abs() < 0.12
                            && (cur.1 - prev.1).abs() < 0.12
                        {
                            slim[n - 1] = cur;
                            continue;
                        }
                    }
                    slim.push(cur);
                }
            }

            p = p
                .fill_style(rgba_c(
                    ch_rgb[0],
                    ch_rgb[1],
                    ch_rgb[2],
                    if is_dark { 0.15 } else { 0.11 },
                ))
                .begin_path()
                .move_to(first_x, base_y)
                .line_to(first_x, first_y);
            for &(px_x, px_y) in &slim {
                p = p.line_to(px_x, px_y);
            }
            p = p.line_to(last_x, base_y).close_path().fill();

            p = p
                .stroke_style(rgba_c(
                    ch_rgb[0],
                    ch_rgb[1],
                    ch_rgb[2],
                    if is_dark { 0.20 } else { 0.13 },
                ))
                .line_width(3.0)
                .line_cap(LineCap::Round)
                .line_join(LineJoin::Round)
                .begin_path();
            for (i, &(px_x, px_y)) in slim.iter().enumerate() {
                if i == 0 {
                    p = p.move_to(px_x, px_y);
                } else {
                    p = p.line_to(px_x, px_y);
                }
            }
            p = p.stroke();

            p = p
                .stroke_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
                .line_width(1.4)
                .line_cap(LineCap::Round)
                .line_join(LineJoin::Round)
                .begin_path();
            for (i, &(px_x, px_y)) in slim.iter().enumerate() {
                if i == 0 {
                    p = p.move_to(px_x, px_y);
                } else {
                    p = p.line_to(px_x, px_y);
                }
            }
            p = p.stroke();
        }

        p = p
            .fill_style(rgba_c(
                ch_rgb[0],
                ch_rgb[1],
                ch_rgb[2],
                if is_dark { 0.28 } else { 0.20 },
            ))
            .begin_path()
            .round_rect(rect_bounds(last_x - 3.6, last_y - 3.6, 7.2, 7.2), px(3.6))
            .fill()
            .fill_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
            .begin_path()
            .round_rect(rect_bounds(last_x - 1.8, last_y - 1.8, 3.6, 3.6), px(1.8))
            .fill();
    } else {
        p = p
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(4.0, h * 0.5)
            .line_to(w - 4.0, h * 0.5)
            .stroke();
    }

    p
}

#[cfg(test)]
mod tests {
    use super::is_lcd_text;

    #[test]
    fn lcd_font_matches_supported_alphanumeric_and_rejects_non_lcd_text() {
        for ok in [
            "---",
            "-",
            "0",
            "-0.002",
            "47.828",
            "0x0027",
            "0x00000000",
            "0xABCD",
            "CSV",
            "CSP",
            "CST",
            "PD",
            "PP",
            "PV",
            "PT",
            "HM",
            "ASC",
            "+12:34",
        ] {
            assert!(is_lcd_text(ok), "expected LCD font for {ok:?}");
        }
        for ui in ["", "   ", "位置模式", "CSV · 速度", "100%"] {
            assert!(!is_lcd_text(ui), "expected UI font for {ui:?}");
        }
    }

    #[test]
    fn lcd_layout_units_keep_font_size_stable_across_sign_flips_and_small_ranges() {
        use super::lcd_text_layout_units;

        let base = lcd_text_layout_units("0.000");
        for sample in ["-0.001", "0.001", "9.999", "10.000", "48.125", "-99.999"] {
            assert!(
                (lcd_text_layout_units(sample) - base).abs() < 1e-4,
                "expected stable units for {sample}, got {}",
                lcd_text_layout_units(sample)
            );
        }
        assert!(
            (lcd_text_layout_units("123.456") - lcd_text_layout_units("-123.456")).abs() < 1e-4
        );
        assert!((lcd_text_layout_units("0") - lcd_text_layout_units("-1024")).abs() < 1e-4);
    }

    #[test]
    fn stabilizer_throttles_small_drift_suppresses_lsb_chatter_and_bypasses_zero_drop() {
        use super::{
            PDO_READOUT_INTERVAL, PdoReadoutSpec, PdoReadoutStabilizer, format_pdo_numeric,
        };
        use std::time::{Duration, Instant};

        assert_eq!(format_pdo_numeric(-0.0002, 3), "0.000");
        assert_eq!(format_pdo_numeric(-0.2, 0), "0");

        let t0 = Instant::now();
        let spec = PdoReadoutSpec {
            decimals: 3,
            epoch: 1,
            scale: 1.0,
            single_turn: false,
        };
        let mut stab = PdoReadoutStabilizer::default();
        assert_eq!(stab.update(1.234, spec, Some(0.00), t0), "1.234");
        assert_eq!(
            stab.update(1.238, spec, Some(0.03), t0 + Duration::from_millis(32)),
            "1.234"
        );
        assert_eq!(
            stab.update(1.238, spec, Some(0.20), t0 + PDO_READOUT_INTERVAL),
            "1.238"
        );
        assert_eq!(
            stab.update(1.2386, spec, Some(0.40), t0 + PDO_READOUT_INTERVAL * 2),
            "1.238"
        );
        assert_eq!(
            stab.update(
                0.0001,
                spec,
                Some(0.43),
                t0 + PDO_READOUT_INTERVAL * 2 + Duration::from_millis(32),
            ),
            "0.000"
        );
        assert_eq!(
            stab.update(-0.0007, spec, Some(0.65), t0 + PDO_READOUT_INTERVAL * 4),
            "0.000"
        );
    }

    #[test]
    fn stabilizer_handles_single_turn_seam_and_unit_switches_immediately() {
        use super::{PdoReadoutSpec, PdoReadoutStabilizer};
        use std::time::{Duration, Instant};

        let t0 = Instant::now();
        let deg_spec = PdoReadoutSpec {
            decimals: 3,
            epoch: 1,
            scale: 180.0 / std::f64::consts::PI,
            single_turn: true,
        };
        let rad_spec = PdoReadoutSpec {
            scale: 1.0,
            ..deg_spec
        };
        let mut stab = PdoReadoutStabilizer::default();
        assert_eq!(stab.update(359.9998, deg_spec, Some(0.0), t0), "0.000");
        assert_eq!(
            stab.update(
                359.9994,
                deg_spec,
                Some(0.25),
                t0 + Duration::from_millis(250),
            ),
            "0.000"
        );
        assert_eq!(
            stab.update(1.571, rad_spec, Some(0.26), t0 + Duration::from_millis(260)),
            "1.571"
        );
    }
}
