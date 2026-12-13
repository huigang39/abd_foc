use super::*;

pub(super) fn format_compact_num(v: f64) -> String {
    let a = v.abs();
    if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

pub(super) fn format_cursor_banner_texts(readout: &Value) -> (String, String) {
    let xa = readout["xA"]
        .as_f64()
        .map(|v| format!("A: {v:.4}s"))
        .unwrap_or_default();
    let xb = readout["xB"]
        .as_f64()
        .map(|v| format!("B: {v:.4}s"))
        .unwrap_or_default();
    let dt = readout["dx"]
        .as_f64()
        .map(|d| {
            let f_txt = readout["freqHz"]
                .as_f64()
                .map(|f| format!(" ({f:.2} Hz)"))
                .unwrap_or_default();
            format!("Δt: {d:+.4}s{f_txt}")
        })
        .unwrap_or_default();
    let head = [xa, xb, dt]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("   ");

    let mut parts = Vec::new();
    if let Some(deltas) = readout["deltas"].as_array() {
        for d in deltas {
            let lbl = d["label"].as_str().unwrap_or("");
            let unit = d["unit"].as_str().unwrap_or("");
            if let Some(dy) = d["dy"].as_f64() {
                parts.push(format!("{lbl}: Δ={dy:+.3}{unit}"));
            } else if let Some(ya) = d["yA"].as_f64() {
                parts.push(format!("{lbl}: {ya:.3}{unit}"));
            }
        }
    }
    (head, parts.join("   ·   "))
}

pub(super) fn interpolate_at_x(points: &[[f64; 2]], x: f64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    if x <= points[0][0] {
        return Some(points[0][1]);
    }
    let last = points[points.len() - 1];
    if x >= last[0] {
        return Some(last[1]);
    }
    let idx = points.partition_point(|p| p[0] < x);
    if idx == 0 {
        return Some(points[0][1]);
    }
    let p0 = points[idx - 1];
    let p1 = points[idx.min(points.len() - 1)];
    let span = (p1[0] - p0[0]).abs();
    if span < 1e-12 {
        Some(p1[1])
    } else {
        let t = ((x - p0[0]) / (p1[0] - p0[0])).clamp(0.0, 1.0);
        Some(p0[1] + t * (p1[1] - p0[1]))
    }
}

pub(super) fn build_cursor_readout(
    cursor_a: Option<f64>,
    cursor_b: Option<f64>,
    series: &[(ResolvedChannelMeta, Vec<[f64; 2]>)],
) -> Value {
    if cursor_a.is_none() && cursor_b.is_none() {
        return Value::Null;
    }
    let dx = match (cursor_a, cursor_b) {
        (Some(a), Some(b)) => Some(b - a),
        _ => None,
    };
    let freq_hz = dx.and_then(|d| (d.abs() > 1e-9).then_some(1.0 / d.abs()));

    let mut deltas = Vec::new();
    for (meta, pts) in series {
        let ya = cursor_a.and_then(|a| interpolate_at_x(pts, a));
        let yb = cursor_b.and_then(|b| interpolate_at_x(pts, b));
        let dy = match (ya, yb) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        };
        deltas.push(json!({
            "id": meta.id,
            "label": meta.label,
            "unit": meta.unit,
            "color": meta.color,
            "yA": ya,
            "yB": yb,
            "dy": dy
        }));
    }
    json!({
        "xA": cursor_a,
        "xB": cursor_b,
        "dx": dx,
        "freqHz": freq_hz,
        "deltas": deltas
    })
}
