use super::*;

pub(super) struct LocalScopeViewParams<'a> {
    pub visible: &'a [String],
    pub styles: &'a std::collections::BTreeMap<String, ScopeChannelStyle>,
    pub is_dark: bool,
    pub show_value_labels: bool,
    pub position_view: PositionView,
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
    pub show_overview: bool,
}

fn find_local_trigger_t(
    buf: &ScopeSampleBuffer,
    end_idx: usize,
    min_t: f64,
    win_s: f64,
    params: &LocalScopeViewParams,
) -> Option<f64> {
    if end_idx < 4 {
        return None;
    }
    let trig_ch = params.trig_ch;
    let rising = params.trig_edge != "falling";
    let level = params.trig_lvl;
    let idx = buf.channels.iter().position(|c| c == trig_ch)? + 1;
    let col = DisplayColumn::new(idx, trig_ch, &params.position_view);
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
    buf.latest_crossing(col, lo_idx..high, rising, level, target_latest)
}

fn raw_sample(
    buf: &ScopeSampleBuffer,
    col: DisplayColumn,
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
    col.read(&buf.rows[idx]).filter(|v| v.is_finite())
}

pub(super) fn hover_value(
    buf: &ScopeSampleBuffer,
    curve: &ScopeCurve,
    time: f64,
    view: &PositionView,
) -> Option<(f64, String)> {
    let id = buf.channels.get(curve.source_col.checked_sub(1)?)?;
    let col = DisplayColumn::new(curve.source_col, id, view);
    let value = raw_sample(buf, col, time, 0, buf.rows.len())?;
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
    col: DisplayColumn,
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
            let y = col.read(row).unwrap_or(f64::NAN);
            if t.is_finite() && y.is_finite() {
                out.push([t, y]);
            }
        }
        return out;
    }

    buf.envelope(col, start_idx..end_idx, x_min, x_span, buckets.max(128))
}

pub(super) fn build_time_plot(
    buf: &ScopeSampleBuffer,
    p: &LocalScopeViewParams<'_>,
) -> (ScopePlot, Option<Value>, std::ops::Range<usize>) {
    let win_s = p.win_s.max(MIN_TIME_SPAN_S);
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
        trig_t = find_local_trigger_t(buf, end_idx, first_t, win_s, p);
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

    let axes = Axes::new(buf, p.visible, p.scale_mode);
    let normalized = p.scale_mode == "normalized";
    let ov_total = end_idx.saturating_sub(first_valid_idx);

    let mut trigger_level = (!normalized).then_some(p.trig_lvl);
    let mut series_arr = Vec::new();
    let mut cursor_details = Vec::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !p.visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let col = DisplayColumn::new(c_idx + 1, ch_id, &p.position_view);
        let ch_def = buf.channel_defs.get(c_idx);
        let unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let label = ch_def.and_then(|d| d["label"].as_str()).unwrap_or(ch_id);
        let ch_style = p.styles.get(ch_id);
        let right_axis = axes.right(ch_id, ch_def, ch_style);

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
            if p.trig_mode != "auto" && p.trig_ch == ch_id {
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
        let mut ov_pts = if p.show_overview && ov_total >= 2 {
            buf.overview(
                col,
                first_valid_idx,
                end_idx,
                crate::canvas_plot::OVERVIEW_WIDTH,
            )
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
        let trigger = buf
            .channels
            .iter()
            .position(|ch| ch == p.trig_ch)
            .and_then(|i| buf.channel_defs.get(i));
        let trig_right = axes.right(p.trig_ch, trigger, p.styles.get(p.trig_ch));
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
            "headline": format!("A = {:.4} s", ca),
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
    fn zoom_from_live_overview_advances_and_paused_overview_keeps_its_samples() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(
            &json!({"seq":5,"channels":["x"],"rows":[[1,10],[2,20],[3,30],[4,40],[5,50]]}),
        );
        let channels = buf.channels.clone();
        let mut params = LocalScopeViewParams {
            visible: &channels,
            styles: &Default::default(),
            is_dark: false,
            show_value_labels: true,
            position_view: PositionView::default(),
            win_s: 5.,
            view_mode: ScopeViewMode::All,
            scale_mode: "single",
            trig_mode: "auto",
            trig_ch: "",
            trig_edge: "rising",
            trig_lvl: 0.,
            frozen_t: None,
            min_t_cut: None,
            cursor_a: None,
            cursor_b: None,
            px_cols: 256,
            show_overview: false,
        };
        let full = build_time_plot(&buf, &params).0.x_range();
        (params.view_mode, params.win_s) = wheel_view(params.view_mode, false, full, 0.5, 2.);
        buf.rows.push_back(Rc::from([6., 60.]));
        let (live, _, window) = build_time_plot(&buf, &params);
        assert_eq!(params.view_mode, ScopeViewMode::Follow);
        assert_eq!(live.x_range(), (4., 6.));
        assert_eq!(window, 3..6);
        assert_eq!(live.curves[0].points, [[4., 40.], [5., 50.], [6., 60.]]);
        params.frozen_t = Some(5.);
        (params.view_mode, params.win_s) = wheel_view(ScopeViewMode::All, true, full, 0.5, 2.);
        let (plot, _, window) = build_time_plot(&buf, &params);
        assert_eq!(plot.x_range(), (2., 4.));
        assert_eq!(window, 1..4);
        assert_eq!(plot.curves[0].points, [[2., 20.], [3., 30.], [4., 40.]]);
        params.frozen_t = None;
        params.view_mode = ScopeViewMode::All;
        assert_eq!(build_time_plot(&buf, &params).0.x_range(), (1., 6.));
    }

    #[test]
    fn live_zoom_in_and_out_keep_advancing_with_incoming_data() {
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(
            &json!({"seq":5,"channels":["x"],"rows":[[1,10],[2,20],[3,30],[4,40],[5,50]]}),
        );
        let channels = buf.channels.clone();
        let mut p = LocalScopeViewParams {
            visible: &channels,
            styles: &Default::default(),
            is_dark: false,
            show_value_labels: true,
            position_view: PositionView::default(),
            win_s: 4.,
            view_mode: ScopeViewMode::Follow,
            scale_mode: "single",
            trig_mode: "auto",
            trig_ch: "",
            trig_edge: "rising",
            trig_lvl: 0.,
            frozen_t: None,
            min_t_cut: None,
            cursor_a: None,
            cursor_b: None,
            px_cols: 256,
            show_overview: false,
        };
        for (factor, end, span) in [(2., 6., 2.), (0.5, 7., 4.), (10000., 8., MIN_TIME_SPAN_S)] {
            let bounds = build_time_plot(&buf, &p).0.x_range();
            (p.view_mode, p.win_s) = wheel_view(p.view_mode, false, bounds, 0.1, factor);
            buf.rows.push_back(Rc::from([end, end * 10.]));
            assert_eq!(p.view_mode, ScopeViewMode::Follow);
            assert_eq!(build_time_plot(&buf, &p).0.x_range(), (end - span, end));
        }
    }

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
                position_view: PositionView::default(),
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
                show_overview: true,
            };
            let (plot, summary, _) = build_time_plot(&buf, &params);
            assert_eq!(plot.curves[1].right_axis, mode == "dual");
            assert_eq!(plot.curves[0].latest.as_deref(), Some("8 V"));
            assert_eq!(
                hover_value(&buf, &plot.curves[0], 2.93, &params.position_view)
                    .unwrap()
                    .1,
                "6 V"
            );
            assert!(hover_value(&buf, &plot.curves[0], 4.1, &params.position_view).is_none());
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
            assert_eq!(
                hidden.x_bounds((960., 360.), None).1 - plot.x_bounds((960., 360.), None).1,
                102.
            );
            params.show_value_labels = true;
            assert!(build_time_plot(&buf, &params).0 == plot);
            params.show_overview = false;
            let (narrow, _, _) = build_time_plot(&buf, &params);
            assert!(narrow.curves.iter().all(|curve| curve.overview.is_empty()));
            assert_eq!(narrow.curves[0].points, plot.curves[0].points);
        }
    }
    #[test]
    fn single_turn_applies_before_plot_trigger_and_cursor_measurement() {
        use std::f64::consts::TAU;
        let mut buf = ScopeSampleBuffer::default();
        buf.ingest_delta(&json!({
            "seq":5, "channels":["output_position_rad","motor_position_rad"],
            "channelDefs":[{"label":"输出轴","unit":"rad"},{"label":"电机轴","unit":"rad"}],
            "rows":[[0,-1.,-1.],[1,0.,0.],[2,1.,1.],[3,TAU+2.,TAU+2.],[4,TAU+3.,TAU+3.]]
        }));
        let params = LocalScopeViewParams {
            visible: &buf.channels,
            styles: &Default::default(),
            is_dark: false,
            show_value_labels: true,
            position_view: PositionView::from_settings(&serde_json::json!({"output":true})),
            win_s: 2.,
            view_mode: ScopeViewMode::All,
            scale_mode: "single",
            trig_mode: "normal",
            trig_ch: "output_position_rad",
            trig_edge: "falling",
            trig_lvl: 3.,
            frozen_t: None,
            min_t_cut: None,
            cursor_a: Some(2.),
            cursor_b: Some(4.),
            px_cols: 300,
            show_overview: true,
        };
        let (plot, summary, _) = build_time_plot(&buf, &params);
        let output = &plot.curves[0];
        assert_eq!(output.points[0][1], TAU - 1.);
        assert_eq!(output.overview.last().unwrap()[1], 3.);
        assert_eq!(output.latest.as_deref(), Some("3 rad"));
        assert_eq!(
            hover_value(&buf, output, 3., &params.position_view)
                .unwrap()
                .0,
            2.
        );
        assert_eq!(plot.curves[1].points[0][1], -1.);
        assert_eq!(plot.axes["triggerMarker"]["locked"], true);
        assert!(
            summary.unwrap()["details"]
                .as_str()
                .unwrap()
                .contains("Δ2 rad")
        );
        assert_eq!(buf.rows[4][1], TAU + 3.);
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
        let pts = decimate_column_envelope(
            &b,
            0,
            b.rows.len(),
            DisplayColumn::new(1, "x", &PositionView::default()),
            0.,
            5000.,
            150,
        );
        assert_eq!(pts.last(), Some(&[4998., 2.]));
        assert!(pts.contains(&[233., -99.]) && pts.contains(&[234., 100.]));
        assert!(pts.windows(2).all(|pair| pair[0][0] < pair[1][0]));
        assert!(pts.len() <= 600);
    }
}
