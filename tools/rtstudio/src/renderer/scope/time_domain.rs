use super::*;

pub(super) struct LocalScopeViewParams<'a> {
    pub visible: &'a [String],
    pub styles: &'a std::collections::BTreeMap<String, ScopeChannelStyle>,
    pub is_dark: bool,
    pub show_value_labels: bool,
    pub win_s: f64,
    pub view_mode: ScopeViewMode,
    pub scale_mode: &'a str,
    pub trig_mode: &'a str,
    pub trig_ch: &'a str,
    pub trig_edge: &'a str,
    pub trig_lvl: f64,
    pub frozen_t: Option<f64>,
    pub min_t_cut: Option<f64>,
    pub cursor_a: Option<f64>,
    pub cursor_b: Option<f64>,
    pub px_cols: usize,
}

fn find_local_trigger_t(
    buf: &ScopeSampleBuffer,
    end_idx: usize,
    min_t: f64,
    win_s: f64,
    trig_ch: &str,
    rising: bool,
    level: f64,
) -> Option<f64> {
    if end_idx < 4 {
        return None;
    }
    let col = buf.channels.iter().position(|c| c == trig_ch)? + 1;
    let latest_t = buf.rows.get(end_idx - 1)?.first().copied()?;
    let search_lo_t = (latest_t - win_s * 2.2).max(min_t);
    let lo_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < search_lo_t)
        .min(end_idx.saturating_sub(1));
    let target_latest = latest_t - win_s * 0.5;

    let high = buf
        .rows
        .partition_point(|row| row[0] <= target_latest)
        .saturating_add(1)
        .min(end_idx);
    for idx in ((lo_idx + 1)..high).rev() {
        let r0 = &buf.rows[idx - 1];
        let r1 = &buf.rows[idx];
        let v0 = r0.get(col).copied().unwrap_or(f64::NAN);
        let v1 = r1.get(col).copied().unwrap_or(f64::NAN);
        if !v0.is_finite() || !v1.is_finite() {
            continue;
        }
        let crossed = if rising {
            v0 < level && v1 >= level
        } else {
            v0 > level && v1 <= level
        };
        if crossed {
            let t0 = r0[0];
            let t1 = r1[0];
            let dv = (v1 - v0).abs().max(1e-12);
            let frac = ((level - v0).abs() / dv).clamp(0.0, 1.0);
            let tc = t0 + frac * (t1 - t0);
            if tc <= target_latest {
                return Some(tc);
            }
        }
    }
    None
}

fn raw_sample(
    buf: &ScopeSampleBuffer,
    col: usize,
    tx: f64,
    begin: usize,
    end: usize,
) -> Option<f64> {
    if begin >= end || tx < buf.rows[begin][0] || tx > buf.rows[end - 1][0] {
        return None;
    }
    let right = buf
        .rows
        .partition_point(|row| row[0] < tx)
        .clamp(begin, end - 1);
    let idx = if right > begin && tx - buf.rows[right - 1][0] < buf.rows[right][0] - tx {
        right - 1
    } else {
        right
    };
    buf.rows[idx].get(col).copied().filter(|v| v.is_finite())
}

pub(super) fn hover_value(
    buf: &ScopeSampleBuffer,
    curve: &ScopeCurve,
    time: f64,
) -> Option<(f64, String)> {
    let value = raw_sample(buf, curve.source_col, time, 0, buf.rows.len())?;
    let unit = buf
        .channel_defs
        .get(curve.source_col - 1)
        .and_then(|d| d["unit"].as_str())
        .unwrap_or("");
    let y = curve
        .normalization
        .map_or(value, |(mid, half)| (value - mid) / half * 90.);
    Some((y, endpoint_text(value, unit)))
}

fn decimate_column_envelope(
    buf: &ScopeSampleBuffer,
    start_idx: usize,
    end_idx: usize,
    col: usize,
    x_min: f64,
    x_span: f64,
    buckets: usize,
) -> Vec<[f64; 2]> {
    let count = end_idx.saturating_sub(start_idx);
    if count == 0 {
        return Vec::new();
    }
    let max_raw = buckets.saturating_mul(2).max(256);
    if count <= max_raw {
        let mut out = Vec::with_capacity(count);
        for idx in start_idx..end_idx {
            let row = &buf.rows[idx];
            let t = row[0];
            let y = row.get(col).copied().unwrap_or(f64::NAN);
            if t.is_finite() && y.is_finite() {
                out.push([t, y]);
            }
        }
        return out;
    }

    let nb = buckets.max(128);
    let inv_span = (nb as f64) / x_span.max(1e-9);
    let mut out = Vec::with_capacity(nb * 2 + 4);
    let mut cur_b: Option<usize> = None;
    let mut first_pt = [0.0, 0.0];
    let mut last_pt = [0.0, 0.0];
    let mut min_pt = [0.0, f64::INFINITY];
    let mut max_pt = [0.0, f64::NEG_INFINITY];
    let mut min_ord = 0usize;
    let mut max_ord = 0usize;
    let mut ord = 0usize;

    let flush_bucket = |out: &mut Vec<[f64; 2]>,
                        first_pt: [f64; 2],
                        last_pt: [f64; 2],
                        min_pt: [f64; 2],
                        max_pt: [f64; 2],
                        min_ord: usize,
                        max_ord: usize| {
        out.push(first_pt);
        if min_ord <= max_ord {
            if (min_pt[0] - first_pt[0]).abs() > 1e-12 || (min_pt[1] - first_pt[1]).abs() > 1e-12 {
                out.push(min_pt);
            }
            if (max_pt[0] - min_pt[0]).abs() > 1e-12 || (max_pt[1] - min_pt[1]).abs() > 1e-12 {
                out.push(max_pt);
            }
        } else {
            if (max_pt[0] - first_pt[0]).abs() > 1e-12 || (max_pt[1] - first_pt[1]).abs() > 1e-12 {
                out.push(max_pt);
            }
            if (min_pt[0] - max_pt[0]).abs() > 1e-12 || (min_pt[1] - max_pt[1]).abs() > 1e-12 {
                out.push(min_pt);
            }
        }
        if let Some(&prev) = out.last()
            && ((last_pt[0] - prev[0]).abs() > 1e-12 || (last_pt[1] - prev[1]).abs() > 1e-12)
        {
            out.push(last_pt);
        }
    };

    for idx in start_idx..end_idx {
        let row = &buf.rows[idx];
        let t = row[0];
        let y = row.get(col).copied().unwrap_or(f64::NAN);
        if !t.is_finite() || !y.is_finite() {
            continue;
        }
        let b = (((t - x_min) * inv_span).floor().max(0.0) as usize).min(nb - 1);
        if cur_b != Some(b) {
            if cur_b.is_some() {
                flush_bucket(
                    &mut out, first_pt, last_pt, min_pt, max_pt, min_ord, max_ord,
                );
            }
            cur_b = Some(b);
            first_pt = [t, y];
            last_pt = [t, y];
            min_pt = [t, y];
            max_pt = [t, y];
            min_ord = 0;
            max_ord = 0;
            ord = 1;
        } else {
            last_pt = [t, y];
            if y < min_pt[1] {
                min_pt = [t, y];
                min_ord = ord;
            }
            if y > max_pt[1] {
                max_pt = [t, y];
                max_ord = ord;
            }
            ord += 1;
        }
    }
    if cur_b.is_some() {
        flush_bucket(
            &mut out, first_pt, last_pt, min_pt, max_pt, min_ord, max_ord,
        );
    }
    out
}

pub(super) fn build_time_plot(
    buf: &ScopeSampleBuffer,
    p: &LocalScopeViewParams<'_>,
) -> (ScopePlot, Option<Value>, std::ops::Range<usize>) {
    let win_s = p.win_s.max(0.02);
    let min_cut = p.min_t_cut.unwrap_or(f64::NEG_INFINITY);
    let first_valid_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < min_cut);
    let end_idx = if let Some(ft) = p.frozen_t {
        buf.rows
            .partition_point(|r| r.first().copied().unwrap_or(0.0) <= ft)
            .max(first_valid_idx)
    } else {
        buf.rows.len()
    };

    if end_idx <= first_valid_idx || buf.channels.is_empty() {
        return (
            ScopePlot {
                axes: json!({"compact":true, "xMin": 0.0, "xMax": win_s, "scaleMode": p.scale_mode}),
                curves: Vec::new(),
            },
            None,
            0..0,
        );
    }

    let first_t = buf.rows[first_valid_idx][0];
    let latest_t = buf.rows[end_idx - 1][0];

    let mut trig_t: Option<f64> = None;
    if p.trig_mode != "auto" && !p.trig_ch.is_empty() {
        trig_t = find_local_trigger_t(
            buf,
            end_idx,
            first_t,
            win_s,
            p.trig_ch,
            p.trig_edge != "falling",
            p.trig_lvl,
        );
    }

    let (x_min, x_max) = match p.view_mode {
        ScopeViewMode::Manual { x_min, x_max } if x_max > x_min + 1e-6 => {
            let span = x_max - x_min;
            let lo = x_min.clamp(first_t, (latest_t - span).max(first_t));
            (lo, lo + span)
        }
        ScopeViewMode::All => {
            let span = (latest_t - first_t).max(0.05);
            (first_t, first_t + span)
        }
        _ => {
            if let Some(tt) = trig_t {
                let lo = (tt - win_s * 0.5).max(first_t);
                (lo, lo + win_s)
            } else if latest_t - first_t <= win_s {
                (first_t, first_t + win_s)
            } else {
                (latest_t - win_s, latest_t)
            }
        }
    };

    let win_start_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) < x_min)
        .max(first_valid_idx);
    let win_end_idx = buf
        .rows
        .partition_point(|r| r.first().copied().unwrap_or(0.0) <= x_max)
        .min(end_idx)
        .max(win_start_idx);

    let use_dual = p.scale_mode == "dual";
    let normalized = p.scale_mode == "normalized";
    let ov_total = end_idx.saturating_sub(first_valid_idx);

    let mut trigger_level = (!normalized).then_some(p.trig_lvl);
    let mut series_arr = Vec::new();
    let mut cursor_details = Vec::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !p.visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = c_idx + 1;
        let ch_def = buf.channel_defs.get(c_idx);
        let unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let label = ch_def.and_then(|d| d["label"].as_str()).unwrap_or(ch_id);
        let ch_style = p.styles.get(ch_id);
        let right_axis = use_dual
            && !normalized
            && match ch_style.map(|st| st.y_axis.as_str()) {
                Some("right") => true,
                Some("left") => false,
                _ => is_right_axis_channel(buf, ch_id, ch_def),
            };

        let mut pts = decimate_column_envelope(
            buf,
            win_start_idx,
            win_end_idx,
            col,
            x_min,
            (x_max - x_min).max(1e-6),
            p.px_cols,
        );

        let latest = if p.show_value_labels {
            pts.last().map(|pt| endpoint_text(pt[1], unit))
        } else {
            None
        };
        let mut curve = make_curve(buf, c_idx, ch_style, p.is_dark, right_axis);
        if normalized && !pts.is_empty() {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for &[_, y] in &pts {
                lo = lo.min(y);
                hi = hi.max(y);
            }
            let mid = (hi + lo) * 0.5;
            let half = ((hi - lo) * 0.5).max(1e-6);
            curve.normalization = Some((mid, half));
            if p.trig_ch == ch_id {
                trigger_level = Some(((p.trig_lvl - mid) / half) * 90.0);
            }
            for pt in &mut pts {
                pt[1] = ((pt[1] - mid) / half) * 90.0;
            }
        }

        if let (Some(ca), Some(cb)) = (p.cursor_a, p.cursor_b)
            && !pts.is_empty()
        {
            if let (Some(ya), Some(yb)) = (
                raw_sample(buf, col, ca, first_valid_idx, end_idx),
                raw_sample(buf, col, cb, first_valid_idx, end_idx),
            ) {
                cursor_details.push(format!("{label} Δ{} {unit}", format_smart_num(yb - ya)));
            }
        }
        let mut ov_pts = if ov_total >= 2 {
            buf.overview(col, first_valid_idx, end_idx, 144)
        } else {
            Vec::new()
        };
        if normalized && !ov_pts.is_empty() {
            let lo = ov_pts.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
            let hi = ov_pts
                .iter()
                .map(|v| v[1])
                .fold(f64::NEG_INFINITY, f64::max);
            for point in &mut ov_pts {
                point[1] = (point[1] - (hi + lo) * 0.5) * 180. / (hi - lo).max(1e-6);
            }
        }
        if normalized {
            curve.unit = "%".to_owned();
        }
        curve.points = pts;
        curve.overview = ov_pts;
        curve.latest = latest;
        series_arr.push(curve);
    }

    let mut plot_doc = json!({
        "xLabel": "",
        "compact":true, "xMin": x_min,
        "xMax": x_max,
        "fullXMin": first_t,
        "fullXMax": latest_t,
        "scaleMode": p.scale_mode,
    });

    if p.trig_mode != "auto" {
        let trig_right = use_dual
            && !normalized
            && !p.trig_ch.is_empty()
            && match p.styles.get(p.trig_ch).map(|st| st.y_axis.as_str()) {
                Some("right") => true,
                Some("left") => false,
                _ => {
                    let def = buf
                        .channels
                        .iter()
                        .position(|c| c == p.trig_ch)
                        .and_then(|idx| buf.channel_defs.get(idx));
                    is_right_axis_channel(buf, p.trig_ch, def)
                }
            };
        plot_doc["triggerMarker"] = json!({
            "level": trigger_level,
            "locked": trig_t.is_some(),
            "t": trig_t,
            "yAxis": if trig_right { "right" } else { "left" },
        });
    }
    if let Some(ca) = p.cursor_a {
        plot_doc["cursorA"] = json!(ca);
    }
    if let Some(cb) = p.cursor_b {
        plot_doc["cursorB"] = json!(cb);
    }

    let cursor_summary = match (p.cursor_a, p.cursor_b) {
        (Some(ca), Some(cb)) => {
            let dt = (cb - ca).abs();
            let freq_str = if dt > 1e-9 {
                format!(" ({:.2} Hz)", 1.0 / dt)
            } else {
                String::new()
            };
            Some(json!({
                "headline": format!(
                    "A = {:.4} s   B = {:.4} s   |Δt| = {:.4} s{}",
                    ca, cb, dt, freq_str
                ),
                "details": cursor_details.join("   ")
            }))
        }
        (Some(ca), None) => Some(json!({
            "headline": format!("A = {:.4} s (点击波形放置游标 B)", ca),
            "details": ""
        })),
        _ => None,
    };

    (
        ScopePlot {
            axes: plot_doc,
            curves: series_arr,
        },
        cursor_summary,
        win_start_idx..win_end_idx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_labels_use_visible_raw_values_in_all_scale_modes() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({"seq":5,"channels":["x","y"],"channelDefs":[{"label":"x","unit":"V"},{"label":"y","unit":"A"}],"rows":[[0,0,0],[1,2,-1],[2,4,-2],[3,6,-3],[4,8,-4]]}));
        for mode in ["normalized", "dual", "single"] {
            let mut params = LocalScopeViewParams {
                visible: &buf.channels,
                styles: &Default::default(),
                is_dark: false,
                show_value_labels: true,
                win_s: 2.,
                view_mode: ScopeViewMode::Follow,
                scale_mode: mode,
                trig_mode: "auto",
                trig_ch: "",
                trig_edge: "rising",
                trig_lvl: 0.,
                frozen_t: None,
                min_t_cut: None,
                cursor_a: Some(2.),
                cursor_b: Some(3.),
                px_cols: 256,
            };
            let (plot, summary, _) = build_time_plot(&buf, &params);
            assert_eq!(plot.curves[1].right_axis, mode == "dual");
            assert_eq!(plot.curves[0].latest.as_deref(), Some("8 V"));
            assert_eq!(hover_value(&buf, &plot.curves[0], 2.93).unwrap().1, "6 V");
            assert!(hover_value(&buf, &plot.curves[0], 4.1).is_none());
            assert_eq!(plot.curves[1].latest.as_deref(), Some("-4 A"));
            assert_eq!(plot.curves[0].overview.first().unwrap()[0], 0.);
            assert_eq!(plot.curves[0].overview.last().unwrap()[0], 4.);
            assert!(
                summary.unwrap()["details"]
                    .as_str()
                    .unwrap()
                    .contains("Δ2 V")
            );
            params.view_mode = ScopeViewMode::Manual {
                x_min: 1.,
                x_max: 2.,
            };
            let (plot, _, _) = build_time_plot(&buf, &params);
            assert_eq!(plot.curves[0].latest.as_deref(), Some("4 V"));
            params.frozen_t = Some(1.);
            params.view_mode = ScopeViewMode::All;
            let (plot, _, _) = build_time_plot(&buf, &params);
            assert_eq!(plot.curves[1].latest.as_deref(), Some("-1 A"));
            params.show_value_labels = false;
            let (hidden, _, _) = build_time_plot(&buf, &params);
            assert!(hidden.curves.iter().all(|curve| curve.latest.is_none()));
            assert_eq!(plot.curves[0].points, hidden.curves[0].points);
            assert_eq!(hidden.x_bounds(960.).1 - plot.x_bounds(960.).1, 102.);
            params.show_value_labels = true;
            assert!(build_time_plot(&buf, &params).0 == plot);
        }
    }
    #[test]
    fn envelope_preserves_peaks_and_last_finite_sample() {
        let mut b = ScopeSampleBuffer::default();
        b.rows = (0..5000)
            .map(|i| {
                Rc::from([
                    i as f64,
                    match i {
                        233 => -99.,
                        234 => 100.,
                        4998 => 2.,
                        4999 => f64::NAN,
                        _ => 0.,
                    },
                ])
            })
            .collect();
        let pts = decimate_column_envelope(&b, 0, b.rows.len(), 1, 0., 5000., 150);
        assert_eq!(pts.last(), Some(&[4998., 2.]));
        assert!(pts.contains(&[233., -99.]) && pts.contains(&[234., 100.]));
        assert!(pts.windows(2).all(|pair| pair[0][0] < pair[1][0]));
        assert!(pts.len() <= 600);
    }
}
