use super::{args::*, load_input, window};
use crate::analysis::metrics::{
    compute_metrics, compute_tracking, dominant_fft_peaks, metrics_to_json,
};
use crate::input::table::{default_signal_columns, infer_unit, resolve_column};
use serde_json::{Value, json};

pub(super) fn run_inspect(args: &[String]) -> Result<Value, String> {
    let (input_path, table) = load_input(args)?;
    let mut channels = serde_json::Map::new();
    for header in &table.headers {
        if let Some(values) = table.columns.get(header)
            && let Some(metrics) = compute_metrics(values)
        {
            channels.insert(
                header.clone(),
                metrics_to_json(&metrics, infer_unit(header)),
            );
        }
    }
    Ok(json!({
        "input": input_path.display().to_string(),
        "rows": table.time_s.len(),
        "timeStartS": table.time_s.first().copied().unwrap_or(0.0),
        "timeEndS": table.time_s.last().copied().unwrap_or(0.0),
        "durationS": table.time_s.last().zip(table.time_s.first()).map_or(0.0, |(b, a)| b - a),
        "estimatedRateHz": table.rate_hz,
        "columns": table.headers,
        "channels": channels
    }))
}

pub(super) fn run_analyze(args: &[String]) -> Result<Value, String> {
    let (input_path, table) = load_input(args)?;
    let (start_idx, end_idx) = window(args, &table.time_s)?;
    let window_time = &table.time_s[start_idx..end_idx];

    let selected: Vec<String> = match find_option(args, "--signals") {
        Some(spec) => spec
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        None => default_signal_columns(&table.headers),
    };
    let with_fft = has_flag(args, "--fft");
    let top_peaks = match find_option(args, "--top-peaks") {
        Some(raw) => parse_u32(&raw, "--top-peaks")? as usize,
        None => 5,
    };

    let mut channel_reports = serde_json::Map::new();
    for col_query in &selected {
        let (name, values) = resolve_column(&table, col_query)?;
        let slice = &values[start_idx..end_idx];
        if let Some(metrics) = compute_metrics(slice) {
            let mut report = metrics_to_json(&metrics, infer_unit(name));
            if with_fft {
                report["fftPeaks"] = dominant_fft_peaks(slice, table.rate_hz, top_peaks);
            }
            channel_reports.insert(name.to_owned(), report);
        }
    }

    let tracking = if let (Some(ref_q), Some(meas_q)) = (
        find_option(args, "--reference"),
        find_option(args, "--measured"),
    ) {
        let (_, ref_vals) = resolve_column(&table, &ref_q)?;
        let (_, meas_vals) = resolve_column(&table, &meas_q)?;
        compute_tracking(
            &ref_vals[start_idx..end_idx],
            &meas_vals[start_idx..end_idx],
            window_time,
            table.rate_hz,
        )
    } else {
        Value::Null
    };

    Ok(json!({
        "input": input_path.display().to_string(),
        "windowStartS": window_time.first().copied().unwrap_or(0.0),
        "windowEndS": window_time.last().copied().unwrap_or(0.0),
        "windowSamples": window_time.len(),
        "rateHz": table.rate_hz,
        "channels": channel_reports,
        "tracking": tracking
    }))
}
