use std::collections::BTreeMap;

const SECONDS: [&str; 9] = [
    "seconds",
    "time_s",
    "time",
    "t",
    "elapsed_s",
    "timestamp_s",
    "timestamp",
    "t_s",
    "sec",
];

pub(super) fn is_time_column(name: &str) -> bool {
    SECONDS
        .iter()
        .any(|key| name.trim().eq_ignore_ascii_case(key))
}

fn scaled_time(name: &str) -> Option<f64> {
    let lower = name.to_ascii_lowercase();
    let (base, unit) = lower.rsplit_once('_')?;
    if !matches!(
        base.rsplit('_').next()?,
        "time" | "timestamp" | "elapsed" | "t"
    ) {
        return None;
    }
    match unit {
        "us" => Some(1e-6),
        "ms" => Some(1e-3),
        "ns" => Some(1e-9),
        _ => None,
    }
}

pub(super) fn is_timestamp(name: &str) -> bool {
    is_time_column(name) || scaled_time(name).is_some()
}

pub(super) fn resolve_time_axis(
    headers: &[String],
    columns: &BTreeMap<String, Vec<f64>>,
    row_count: usize,
    override_rate_hz: Option<f64>,
) -> Vec<f64> {
    let dt = 1.0 / override_rate_hz.unwrap_or(1000.);
    let seconds = SECONDS.iter().flat_map(|key| {
        headers
            .iter()
            .filter(move |name| name.eq_ignore_ascii_case(key))
            .map(|name| (name, None))
    });
    let scaled = headers
        .iter()
        .filter_map(|name| scaled_time(name).map(|scale| (name, Some(scale))));
    for (name, scale) in seconds.chain(scaled) {
        if let Some(column) = columns.get(name)
            && let Some(times) = normalize_time(column, scale, dt)
        {
            return times;
        }
    }
    (0..row_count).map(|i| i as f64 * dt).collect()
}

fn normalize_time(values: &[f64], scale: Option<f64>, dt: f64) -> Option<Vec<f64>> {
    let first = values.iter().copied().find(|v| v.is_finite())?;
    let origin = if scale.is_some() { first } else { 0. };
    let mut out = Vec::with_capacity(values.len());
    let mut last = first;
    let mut offset = 0.;
    let mut anchor = None;
    for (i, v) in values.iter().copied().enumerate() {
        if !v.is_finite() {
            continue;
        }
        if scale.is_some() && last - v > 2_147_483_648. {
            offset += 4_294_967_296.;
        }
        let time = (v - origin + offset) * scale.unwrap_or(1.);
        let (start, t0) = anchor.unwrap_or((0, time - i as f64 * dt));
        if time < t0 {
            return None;
        }
        for j in out.len()..i {
            out.push(t0 + (time - t0) * (j - start) as f64 / (i - start) as f64);
        }
        out.push(time);
        anchor = Some((i, time));
        last = v;
    }
    let (idx, time) = anchor?;
    out.extend((idx + 1..values.len()).map(|i| time + (i - idx) as f64 * dt));
    Some(out)
}

#[test]
fn missing_timestamps_respect_rate_and_counter_wrap() {
    let t = normalize_time(&[1., f64::NAN, 2., f64::NAN], None, 0.25).unwrap();
    assert_eq!(t, [1., 1.5, 2., 2.25]);
    let ticks_us = normalize_time(&[4_294_967_291., 5.], Some(1e-6), 1.).unwrap();
    assert!((ticks_us[1] - 1e-5).abs() < 1e-12);
    let ticks_ns = normalize_time(&[4_294_967_291., 5.], Some(1e-9), 1.).unwrap();
    assert!((ticks_ns[1] - 1e-8).abs() < 1e-15);
    let ticks_ms = normalize_time(&[4_294_967_291., 5.], Some(1e-3), 1.).unwrap();
    assert!((ticks_ms[1] - 1e-2).abs() < 1e-9);
    assert!(normalize_time(&[2., f64::NAN, 1.], None, 1.).is_none());
}
