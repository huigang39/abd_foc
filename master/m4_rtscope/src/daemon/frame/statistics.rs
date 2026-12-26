use super::*;

impl RtscopeDaemonState {
    pub(super) fn statistics(
        &self,
        range: std::ops::Range<usize>,
        t_start: f64,
        t_span: f64,
        metadata: &[ResolvedChannelMeta],
        summary_only: bool,
    ) -> (Vec<Value>, Value) {
        let mut stat_rows = Vec::with_capacity(metadata.len());
        let mut sparklines = serde_json::Map::new();
        for (col, meta) in metadata.iter().enumerate() {
            if summary_only && meta.hidden {
                continue;
            }
            let stats = self.samples.column_stats(col, range.clone());
            if stats.count == 0 {
                if !summary_only && !meta.hidden {
                    sparklines.insert(
                        meta.id.clone(),
                        json!({"color":meta.color, "colorIndex":col, "points":[]}),
                    );
                }
                continue;
            }
            let mean = stats.mean().unwrap_or(0.0);
            let latest = stats.latest.unwrap_or(0.0);
            let min = stats.min;
            let max = stats.max;
            if !summary_only && !meta.hidden {
                let points = self
                    .samples
                    .envelope(col, range.clone(), t_start, t_span, 44);
                sparklines.insert(
                    meta.id.clone(),
                    json!({
                        "color": meta.color,
                        "colorIndex": col,
                        "mean": mean, "latest": latest,
                        "min": min, "max": max,
                        "points": points
                    }),
                );
            }
            if !meta.hidden {
                let rms = stats.rms().unwrap_or(0.0);
                let label = if meta.unit.is_empty() {
                    meta.label.clone()
                } else {
                    format!("{} ({})", meta.label, meta.unit)
                };
                stat_rows.push(json!({
                    "id":meta.id,
                    "cells":[label,format!("{latest:.4}"),format!("{mean:.4}"),
                        format!("{rms:.4}"),format!("{:.4}",max-min),
                        format!("{max:.4}"),format!("{min:.4}")]
                }));
            }
        }
        (stat_rows, Value::Object(sparklines))
    }
}
