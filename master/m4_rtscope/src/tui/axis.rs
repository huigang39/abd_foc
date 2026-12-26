use super::*;

pub(super) fn clamp_time_window(start: f64, width: f64) -> (f64, f64) {
    let w = width.clamp(0.02, 3600.0);
    let s = if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    };
    (s, s + w)
}

pub(super) fn nice_time_step(raw_step: f64) -> f64 {
    if !raw_step.is_finite() || raw_step <= 0.0 {
        return 0.5;
    }
    let exp = raw_step.log10().floor();
    let base = 10.0_f64.powf(exp);
    let frac = raw_step / base;
    let nice = if frac <= 1.2 {
        1.0
    } else if frac <= 2.2 {
        2.0
    } else if frac <= 5.5 {
        5.0
    } else {
        10.0
    };
    (nice * base).max(0.005)
}

pub(super) fn compute_time_ticks(t0: f64, t1: f64, width: u16) -> (f64, Vec<f64>) {
    let lo = t0.max(0.0);
    let hi = t1.max(lo + 1e-4);
    let span = hi - lo;
    let target = ((width as usize) / 14).clamp(2, 7) as f64;
    let step = nice_time_step(span / target);
    let first_k = (lo / step).ceil() as i64;
    let last_k = (hi / step).floor() as i64;
    let mut ticks = Vec::new();
    for k in first_k..=last_k.min(first_k + 32) {
        let v = (k as f64 * step).max(0.0);
        if v >= lo - 1e-9 && v <= hi + 1e-9 {
            ticks.push((v * 1e6).round() / 1e6);
        }
    }
    if ticks.is_empty() {
        ticks.push(lo);
        ticks.push(hi);
    }
    (step, ticks)
}

pub(super) fn format_time_label(t: f64, step: f64) -> String {
    let v = if t.abs() < 1e-9 { 0.0 } else { t.max(0.0) };
    if step < 0.05 {
        format!("{v:.3} s")
    } else if step < 1.0 {
        format!("{v:.2} s")
    } else if step < 10.0 {
        format!("{v:.1} s")
    } else {
        format!("{v:.0} s")
    }
}

pub(super) fn build_time_axis_line(
    width: u16,
    t0: f64,
    x_hi: f64,
    step: f64,
    ticks: &[f64],
) -> Line<'static> {
    let w = width as usize;
    if w == 0 {
        return Line::default();
    }
    let mut chars = vec!['─'; w];
    let span = (x_hi - t0).max(1e-6);
    let mut label_ranges: Vec<(usize, String)> = Vec::new();
    for &tk in ticks {
        let ratio = ((tk - t0) / span).clamp(0.0, 1.0);
        let pos = ((ratio * (w.saturating_sub(1) as f64)).round() as usize).min(w - 1);
        chars[pos] = '┴';
        let lbl = format_time_label(tk, step);
        let lw = lbl.len();
        if lw > w {
            continue;
        }
        let start = pos.saturating_sub(lw / 2).min(w - lw);
        let overlaps = label_ranges
            .iter()
            .any(|(prev_s, prev_l)| start < prev_s + prev_l.len() + 2 && start + lw + 2 > *prev_s);
        if !overlaps {
            label_ranges.push((start, lbl));
        }
    }
    for (start, lbl) in label_ranges {
        for (i, ch) in lbl.chars().enumerate() {
            if start + i < w {
                chars[start + i] = ch;
            }
        }
    }
    let text: String = chars.into_iter().collect();
    Line::from(Span::styled(text, Style::default().fg(Color::Gray)))
}

pub(super) fn render_y_axis_gutter(f: &mut Frame, area: Rect, y_min: f64, y_max: f64) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let w = area.width.saturating_sub(1) as usize;
    let h = area.height as usize;
    let mut lines: Vec<Line> = (0..h)
        .map(|_| {
            Line::from(Span::styled(
                format!("{:>width$}│", "", width = w),
                Style::default().fg(Color::DarkGray),
            ))
        })
        .collect();
    let put_label = |lines: &mut [Line], row_idx: usize, val: f64, color: Color| {
        if row_idx < lines.len() {
            let mut s = fmt_val(val);
            if s.len() > w {
                s.truncate(w);
            }
            lines[row_idx] = Line::from(vec![
                Span::styled(
                    format!("{s:>width$}", width = w),
                    Style::default().fg(color),
                ),
                Span::styled("┤", Style::default().fg(Color::DarkGray)),
            ]);
        }
    };
    put_label(&mut lines, 0, y_max, Color::Gray);
    if h >= 3 {
        put_label(&mut lines, h - 1, y_min, Color::Gray);
    }
    if h >= 5 {
        if y_min < 0.0 && y_max > 0.0 && (y_max - y_min).abs() > 1e-9 {
            let zero_ratio = (y_max - 0.0) / (y_max - y_min);
            let zero_row = ((zero_ratio * (h - 1) as f64).round() as usize).clamp(1, h - 2);
            if zero_row > 0 && zero_row + 1 < h {
                put_label(&mut lines, zero_row, 0.0, Color::Cyan);
            }
        } else {
            let mid = 0.5 * (y_min + y_max);
            put_label(&mut lines, h / 2, mid, Color::DarkGray);
        }
    }
    f.render_widget(Paragraph::new(lines), area);
}
