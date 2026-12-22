use crate::input::HubState;
use serde_json::Value;
use std::collections::HashSet;

pub(super) struct Batch {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<f64>>,
}

impl Batch {
    pub fn decode(bytes: &[u8], text_parser: &mut HubState) -> Result<Self, &'static str> {
        if let Ok(doc) = serde_json::from_slice::<Value>(bytes) {
            if doc.get("columns").is_some() || doc.get("rows").is_some() {
                return Self::matrix(&doc);
            }
            if let Some(samples) = doc.get("samples") {
                return Self::samples(samples.as_array().ok_or("invalid samples")?);
            }
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8")?;
        for line in text.lines() {
            text_parser.ingest_line(line);
        }
        Ok(Self {
            columns: text_parser.channels.clone(),
            rows: text_parser.take_rows(),
        })
    }

    fn matrix(doc: &Value) -> Result<Self, &'static str> {
        let mut seen = HashSet::new();
        let columns = doc["columns"]
            .as_array()
            .ok_or("missing columns")?
            .iter()
            .map(|col| {
                col.as_str()
                    .filter(|s| !s.trim().is_empty() && seen.insert(*s))
                    .map(str::to_owned)
                    .ok_or("invalid or duplicate column")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let values = doc["rows"].as_array().ok_or("missing rows")?;
        let width = columns.len() + 1;
        let mut rows = Vec::with_capacity(values.len());
        for row in values {
            let cells = row.as_array().ok_or("invalid row")?;
            if cells.len() > width || cells.first().and_then(Value::as_f64).is_none() {
                return Err("invalid row width or timestamp");
            }
            let mut row = Vec::with_capacity(width);
            row.extend(cells.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)));
            row.resize(width, f64::NAN);
            rows.push(row);
        }
        Ok(Self { columns, rows })
    }

    fn samples(samples: &[Value]) -> Result<Self, &'static str> {
        let mut data = HubState::stream(samples.len(), None);
        let mut values = Vec::new();
        for sample in samples {
            let time = sample
                .get("t")
                .or_else(|| sample.get("time_s"))
                .and_then(Value::as_f64)
                .ok_or("invalid timestamp")?;
            let fields = sample["values"].as_object().ok_or("invalid values")?;
            values.clear();
            values.extend(
                fields
                    .iter()
                    .filter_map(|(key, v)| Some((key.clone(), v.as_f64()?))),
            );
            data.push_sample(time, &values);
        }
        let rows = data.take_rows();
        Ok(Self {
            columns: data.channels,
            rows,
        })
    }
}
