use super::*;

pub(super) struct LocalScopeViewParams<'a> {
    pub visible: &'a [String],
    pub styles: &'a std::collections::BTreeMap<String, ScopeChannelStyle>,
    pub is_dark: bool,
    pub show_value_labels: bool,
    pub position_view: PositionView,
    pub display_units: DisplayUnits,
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
    let pos = buf.channels.iter().position(|c| c == trig_ch)?;
    let native_unit = buf.channel_unit(pos);
    let level = params
        .display_units
        .from_native(native_unit, params.trig_lvl);
    let col = DisplayColumn::with_units(
        pos + 1,
        trig_ch,
        native_unit,
        &params.position_view,
        params.display_units,
    );
    let latest_t = buf.time_at(end_idx - 1);
    let search_lo_t = (latest_t - win_s * 2.2).max(min_t);
    let lo_idx = buf
        .partition_point_time(|t| t < search_lo_t)
        .min(end_idx.saturating_sub(1));
    let target_latest = latest_t - win_s * 0.5;

    let high = buf
        .partition_point_time(|t| t <= target_latest)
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
    if begin >= end || tx < buf.time_at(begin) || tx > buf.time_at(end - 1) {
        return None;
    }
    let right = buf.partition_point_time(|t| t < tx).clamp(begin, end - 1);
    let idx = if right > begin && tx - buf.time_at(right - 1) < buf.time_at(right) - tx {
        right - 1
    } else {
        right
    };
    buf.display_at(idx, col)
}

pub(super) fn hover_value(
    buf: &ScopeSampleBuffer,
    curve: &ScopeCurve,
    time: f64,
    view: &PositionView,
    units: DisplayUnits,
) -> Option<(f64, String)> {
    let idx = curve.source_col.checked_sub(1)?;
    let id = buf.channels.get(idx)?;
    let native_unit = buf.channel_unit(idx);
    let col = DisplayColumn::with_units(curve.source_col, id, native_unit, view, units);
    let value = if let Some(v) = raw_sample(buf, col, time, 0, buf.len()) {
        v
    } else if buf.has_archive()
        && buf.front_time().is_some_and(|ft| time < ft)
        && curve.points.first().is_some_and(|pt| time >= pt[0])
    {
        let pos = curve.points.partition_point(|pt| pt[0] < time);
        let cand = &curve.points[pos.saturating_sub(1)..(pos + 1).min(curve.points.len())];
        let &[_, y_disp] = cand
            .iter()
            .min_by(|a, b| (a[0] - time).abs().total_cmp(&(b[0] - time).abs()))?;
        if let Some((mid, half)) = curve.normalization {
            mid + (y_disp / 90.0) * half
        } else {
            y_disp
        }
    } else {
        return None;
    };
    let disp_unit = units.label_for(native_unit);
    let y = curve
        .normalization
        .map_or(value, |(mid, half)| (value - mid) / half * 90.);
    Some((y, endpoint_text(value, &disp_unit)))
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
        return buf.extract_raw_points(col, start_idx..end_idx);
    }
    buf.envelope(col, start_idx..end_idx, x_min, x_span, buckets.max(128))
}

pub(super) fn build_time_plot(
    buf: &ScopeSampleBuffer,
    p: &LocalScopeViewParams<'_>,
) -> (ScopePlot, Option<Value>, std::ops::Range<usize>) {
    let win_s = p.win_s.max(MIN_TIME_SPAN_S);
    let min_cut = p.min_t_cut.unwrap_or(f64::NEG_INFINITY);
    let first_valid_idx = buf.partition_point_time(|t| t < min_cut);
    let end_idx = if let Some(ft) = p.frozen_t {
        buf.partition_point_time(|t| t <= ft).max(first_valid_idx)
    } else {
        buf.len()
    };

    if end_idx <= first_valid_idx || buf.channels.is_empty() {
        let (ex0, ex1) = match p.view_mode {
            ScopeViewMode::Free(free) => free
                .x
                .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a + 1e-9)
                .unwrap_or((0.0, win_s)),
            _ => (0.0, win_s),
        };
        let mut axes_empty =
            json!({"compact":true, "xMin": ex0, "xMax": ex1, "scaleMode": p.scale_mode});
        if let ScopeViewMode::Free(free) = p.view_mode {
            if let Some((y0, y1)) = free
                .y_left
                .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a)
            {
                axes_empty["yMin"] = json!(y0);
                axes_empty["yMax"] = json!(y1);
            }
            if let Some((y0, y1)) = free
                .y_right
                .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a)
            {
                axes_empty["y2Min"] = json!(y0);
                axes_empty["y2Max"] = json!(y1);
            }
        }
        return (
            ScopePlot {
                axes: axes_empty,
                curves: Vec::new(),
            },
            None,
            0..0,
        );
    }

    let raw_first_t = buf.time_at(first_valid_idx);
    let use_session_archive = buf.has_archive()
        && first_valid_idx == 0
        && buf
            .session_start_time()
            .is_some_and(|st| st >= min_cut && st < raw_first_t);
    let first_t = if use_session_archive {
        buf.session_start_time().unwrap_or(raw_first_t)
    } else {
        raw_first_t
    };
    let latest_t = buf.time_at(end_idx - 1);

    let mut trig_t: Option<f64> = None;
    if p.trig_mode != "auto" && !p.trig_ch.is_empty() {
        trig_t = find_local_trigger_t(buf, end_idx, raw_first_t, win_s, p);
    }

    let (x_min, x_max) = match p.view_mode {
        ScopeViewMode::Free(free) => {
            if let Some((xm0, xm1)) = free
                .x
                .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a + 1e-9)
            {
                (xm0, xm1)
            } else if p.frozen_t.is_none() && latest_t - first_t > win_s {
                (latest_t - win_s, latest_t)
            } else {
                let span = (latest_t - first_t).max(MIN_TIME_SPAN_S);
                (
                    first_t,
                    first_t + if p.frozen_t.is_some() { span } else { win_s },
                )
            }
        }
        ScopeViewMode::All => {
            let span = (latest_t - first_t).max(0.05);
            (first_t, first_t + span)
        }
        ScopeViewMode::Follow => {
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

    let win_start_idx = buf.partition_point_time(|t| t < x_min).max(first_valid_idx);
    let win_end_idx = buf
        .partition_point_time(|t| t <= x_max)
        .min(end_idx)
        .max(win_start_idx);

    let axes = Axes::new(buf, p.visible, p.scale_mode);
    let normalized = p.scale_mode == "normalized";
    let ov_total = end_idx.saturating_sub(first_valid_idx);

    let trig_native_unit = buf
        .channels
        .iter()
        .position(|ch| ch == p.trig_ch)
        .map(|i| buf.channel_unit(i))
        .unwrap_or("");
    let trig_lvl_disp = p.display_units.from_native(trig_native_unit, p.trig_lvl);
    let mut trigger_level = (!normalized).then_some(trig_lvl_disp);
    let mut series_arr = Vec::new();
    let mut cursor_details = Vec::new();

    for (c_idx, ch_id) in buf.channels.iter().enumerate() {
        if !p.visible.iter().any(|v| v == ch_id) {
            continue;
        }
        let ch_def = buf.channel_defs.get(c_idx);
        let native_unit = ch_def.and_then(|d| d["unit"].as_str()).unwrap_or("");
        let disp_unit = p.display_units.label_for(native_unit);
        let col = DisplayColumn::with_units(
            c_idx + 1,
            ch_id,
            native_unit,
            &p.position_view,
            p.display_units,
        );
        let label = ch_def.and_then(|d| d["label"].as_str()).unwrap_or(ch_id);
        let ch_style = p.styles.get(ch_id);
        let right_axis = axes.right(ch_id, ch_def, ch_style);

        let x_span = (x_max - x_min).max(1e-6);
        let mut pts = if use_session_archive && x_min < raw_first_t {
            let mut full = buf.session_envelope(col, x_min, x_span, p.px_cols.max(128));
            if let Some(ft) = p.frozen_t {
                full.retain(|pt| pt[0] <= ft);
            }
            full
        } else {
            decimate_column_envelope(
                buf,
                win_start_idx,
                win_end_idx,
                col,
                x_min,
                x_span,
                p.px_cols,
            )
        };

        let latest = if p.show_value_labels {
            pts.last().map(|pt| endpoint_text(pt[1], &disp_unit))
        } else {
            None
        };
        if matches!(p.view_mode, ScopeViewMode::Free(_))
            && pts.len() < 2
            && end_idx.saturating_sub(first_valid_idx) >= 2
            && x_max >= raw_first_t
            && x_min <= latest_t
        {
            let b_start = win_start_idx.saturating_sub(1).max(first_valid_idx);
            let b_end = (win_end_idx + 1).min(end_idx);
            pts = buf.extract_raw_points(col, b_start..b_end);
        }
        let mut curve = make_curve(buf, c_idx, ch_style, p.is_dark, right_axis, p.display_units);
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
                trigger_level = Some(((trig_lvl_disp - mid) / half) * 90.0);
            }
            for pt in &mut pts {
                pt[1] = ((pt[1] - mid) / half) * 90.0;
            }
        }

        if let (Some(ca), Some(cb)) = (p.cursor_a, p.cursor_b)
            && !pts.is_empty()
            && let (Some(ya), Some(yb)) = (
                raw_sample(buf, col, ca, first_valid_idx, end_idx),
                raw_sample(buf, col, cb, first_valid_idx, end_idx),
            )
        {
            cursor_details.push(format!(
                "{label} Δ{} {disp_unit}",
                format_smart_num(yb - ya)
            ));
        }
        let mut ov_pts = if p.show_overview && (ov_total >= 2 || use_session_archive) {
            if use_session_archive {
                let mut ov = buf.session_overview(
                    col,
                    first_t,
                    latest_t,
                    crate::ui::canvas_plot::OVERVIEW_WIDTH,
                );
                if let Some(ft) = p.frozen_t {
                    ov.retain(|pt| pt[0] <= ft);
                }
                ov
            } else {
                buf.overview(
                    col,
                    first_valid_idx,
                    end_idx,
                    crate::ui::canvas_plot::OVERVIEW_WIDTH,
                )
            }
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
        "compact": true,
        "xMin": x_min,
        "xMax": x_max,
        "fullXMin": first_t,
        "fullXMax": latest_t,
        "scaleMode": p.scale_mode,
    });
    if let ScopeViewMode::Free(free) = p.view_mode {
        if let Some((y0, y1)) = free
            .y_left
            .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a)
        {
            plot_doc["yMin"] = json!(y0);
            plot_doc["yMax"] = json!(y1);
        }
        if let Some((y0, y1)) = free
            .y_right
            .filter(|(a, b)| a.is_finite() && b.is_finite() && *b > *a)
        {
            plot_doc["y2Min"] = json!(y0);
            plot_doc["y2Max"] = json!(y1);
        }
    }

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
            display_units: DisplayUnits::default(),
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
        buf.push_row(&[6., 60.]);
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
            display_units: DisplayUnits::default(),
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
            buf.push_row(&[end, end * 10.]);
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
                display_units: DisplayUnits::default(),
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
                hover_value(
                    &buf,
                    &plot.curves[0],
                    2.93,
                    &params.position_view,
                    params.display_units
                )
                .unwrap()
                .1,
                "6 V"
            );
            assert!(
                hover_value(
                    &buf,
                    &plot.curves[0],
                    4.1,
                    &params.position_view,
                    params.display_units
                )
                .is_none()
            );
            assert_eq!(plot.curves[1].latest.as_deref(), Some("-4 A"));
            assert_eq!(plot.curves[0].overview.first().unwrap()[0], 0.);
            assert_eq!(plot.curves[0].overview.last().unwrap()[0], 4.);
            assert!(
                summary.unwrap()["details"]
                    .as_str()
                    .unwrap()
                    .contains("Δ2 V")
            );
            params.view_mode = ScopeViewMode::Free(ScopeFreeView {
                x: Some((1., 2.)),
                y_left: None,
                y_right: None,
            });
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
            display_units: DisplayUnits::default(),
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
            hover_value(
                &buf,
                output,
                3.,
                &params.position_view,
                params.display_units
            )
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
        assert_eq!(buf.raw_value_at(4, 1), Some(TAU + 3.));

        let deg_params = LocalScopeViewParams {
            display_units: DisplayUnits::Deg,
            ..params
        };
        let (deg_plot, deg_summary, _) = build_time_plot(&buf, &deg_params);
        let deg_output = &deg_plot.curves[0];
        assert_eq!(deg_output.unit, "deg");
        assert!((deg_output.points[0][1] - (TAU - 1.) * 180. / std::f64::consts::PI).abs() < 1e-6);
        assert_eq!(deg_plot.axes["triggerMarker"]["locked"], true);
        assert!(
            deg_summary.unwrap()["details"]
                .as_str()
                .unwrap()
                .contains("deg")
        );
        assert!(
            hover_value(
                &buf,
                deg_output,
                3.,
                &deg_params.position_view,
                deg_params.display_units
            )
            .unwrap()
            .1
            .ends_with(" deg")
        );
    }

    #[test]
    fn envelope_preserves_peaks_and_last_finite_sample() {
        let mut b = ScopeSampleBuffer::default();
        b.channels.push("x".into());
        b.sync_channel_layout();
        for i in 0..5000 {
            b.push_row(&[
                i as f64,
                match i {
                    233 => -99.,
                    234 => 100.,
                    4998 => 2.,
                    4999 => f64::NAN,
                    _ => 0.,
                },
            ]);
        }
        let pts = decimate_column_envelope(
            &b,
            0,
            b.len(),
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
