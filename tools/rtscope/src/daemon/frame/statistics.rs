use super::*;
use crate::analysis::moments::{Moments, summarize};

impl RtscopeDaemonState {
    pub(super) fn statistics(
        &self,
        range: std::ops::Range<usize>,
        metadata: &[ResolvedChannelMeta],
        summary_only: bool,
    ) -> (Vec<Value>, Value) {
        let columns: Vec<_> = metadata
            .iter()
            .enumerate()
            .filter_map(|(col, meta)| (!summary_only || !meta.hidden).then_some(col))
            .collect();
        let mut stat_rows = Vec::with_capacity(columns.len());
        let mut sparklines = serde_json::Map::new();
        let moments = summarize(self.samples.range(range.clone()), &columns);
        for (col, stats) in columns.into_iter().zip(moments) {
            let meta = &metadata[col];
            let Moments {
                count,
                sum,
                squares,
                min,
                max,
                latest,
            } = stats;
            if count == 0 {
                if !summary_only {
                    sparklines.insert(
                        meta.id.clone(),
                        json!({"color":meta.color, "colorIndex":col, "points":[]}),
                    );
                }
                continue;
            }
            let mean = sum / count as f64;
            if !summary_only {
                let values = self.samples.range(range.clone()).filter_map(|row| {
                    let &v = row.get(col + 1)?;
                    v.is_finite().then_some([row[0], v])
                });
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
