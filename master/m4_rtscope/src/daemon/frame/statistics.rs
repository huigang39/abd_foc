use super::*;

impl RtscopeDaemonState {
    pub(super) fn statistics(
        &self,
        range: std::ops::Range<usize>,
        metadata: &[ResolvedChannelMeta],
        summary_only: bool,
    ) -> (Vec<Value>, Value) {
        let mut stat_rows = Vec::with_capacity(metadata.len());
        let mut sparklines = serde_json::Map::new();
        for (col, meta) in metadata.iter().enumerate() {
            if summary_only && meta.hidden {
                continue;
            }
            let mut count = 0usize;
            let mut sum = 0.0_f64;
            let mut squares = 0.0_f64;
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut latest = 0.0_f64;
            for (_, ys) in self.samples.col_slices(col, range.clone()) {
                for &v in ys {
                    if v.is_finite() {
                        if count == 0 {
                            min = v;
                            max = v;
                        } else {
                            if v < min {
                                min = v;
                            }
                            if v > max {
                                max = v;
                            }
                        }
                        latest = v;
                        count += 1;
                        sum += v;
                        squares += v * v;
                    }
                }
            }
            if count == 0 {
                if !summary_only && !meta.hidden {
                    sparklines.insert(
                        meta.id.clone(),
                        json!({"color":meta.color, "colorIndex":col, "points":[]}),
                    );
                }
                continue;
            }
            let mean = sum / count as f64;
            if !summary_only && !meta.hidden {
                let values = self.samples.iter_col_finite(col, range.clone());
                sparklines.insert(
                    meta.id.clone(),
                    json!({
                        "color": meta.color,
                        "colorIndex": col,
                        "mean": mean, "latest": latest,
                        "min": min, "max": max,
                        "points": decimation::envelope(values, count, 44)
                    }),
                );
            }
            if !meta.hidden {
                let rms = (squares / count as f64).sqrt();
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
