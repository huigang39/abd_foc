use super::time::{is_timestamp, resolve_time_axis};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

pub(crate) struct DataTable {
    pub time_s: Vec<f64>,
    pub rate_hz: f64,
    pub headers: Vec<String>,
    pub columns: BTreeMap<String, Vec<f64>>,
}

pub(crate) fn load_table(path: &Path, override_rate_hz: Option<f64>) -> Result<DataTable, String> {
    if override_rate_hz.is_some_and(|rate| !rate.is_finite() || rate <= 0.) {
        return Err(crate::tr("--rate-hz must be positive", "--rate-hz 必须为正数").into());
    }
    let text = std::fs::read_to_string(path).map_err(|error| {
        crate::tr_format!(
            "Failed to read waveform file \"{}\": {error}",
            "无法读取波形文件 \"{}\": {error}",
            path.display()
        )
    })?;
    let is_json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('{')
        || text.trim_start().starts_with('[');

    let (headers, raw_columns) = if is_json {
        load_json_columns(&text)?
    } else {
        super::csv::load_csv_columns(&text)?
    };

    if headers.is_empty() {
        return Err(crate::tr(
            "Waveform input contains no numeric columns",
            "波形数据中没有任何数值列",
        )
        .into());
    }
    let row_count = raw_columns.values().next().map_or(0, Vec::len);
    if row_count == 0 {
        return Err(crate::tr("Waveform input contains 0 rows", "波形数据行数为 0").into());
    }

    let time_s = resolve_time_axis(&headers, &raw_columns, row_count, override_rate_hz);
    let duration = if time_s.len() >= 2 {
        (time_s[time_s.len() - 1] - time_s[0]).max(0.0)
    } else {
        0.0
    };
    let rate_hz = override_rate_hz.unwrap_or_else(|| {
        if duration > 1e-9 && time_s.len() >= 2 {
            (time_s.len() - 1) as f64 / duration
        } else {
            1000.0
        }
    });

    Ok(DataTable {
        time_s,
        rate_hz,
        headers,
        columns: raw_columns,
    })
}

pub(super) type LoadedColumns = (Vec<String>, BTreeMap<String, Vec<f64>>);

fn load_json_columns(text: &str) -> Result<LoadedColumns, String> {
    let parsed: Value = serde_json::from_str(text).map_err(|error| {
        crate::tr_format!("Failed to parse JSON: {error}", "JSON 解析失败: {error}")
    })?;
    let mut map = BTreeMap::new();
    let mut headers = Vec::new();
    if let Some(rows) = parsed
        .as_array()
        .or_else(|| parsed.get("samples").and_then(Value::as_array))
    {
        for (row_idx, row) in rows.iter().enumerate() {
            let Some(obj) = row.as_object() else {
                continue;
            };
            for (key, val) in obj {
                if let Some(num) = val.as_f64() {
                    let col = map.entry(key.clone()).or_insert_with(|| {
                        headers.push(key.clone());
                        vec![f64::NAN; row_idx]
                    });
                    if col.len() < row_idx {
                        col.resize(row_idx, f64::NAN);
                    }
                    col.push(num);
                }
            }
        }
        let max_len = rows.len();
        for col in map.values_mut() {
            col.resize(max_len, f64::NAN);
        }
    } else if let Some(obj) = parsed
        .get("columns")
        .and_then(Value::as_object)
        .or_else(|| parsed.as_object())
    {
        for (key, val) in obj {
            if let Some(arr) = val.as_array() {
                let nums: Vec<f64> = arr
                    .iter()
                    .map(|item| item.as_f64().unwrap_or(f64::NAN))
                    .collect();
                if nums.iter().any(|v| v.is_finite()) {
                    headers.push(key.clone());
                    map.insert(key.clone(), nums);
                }
            }
        }
    }
    let row_count = map.values().map(Vec::len).max().unwrap_or_default();
    for values in map.values_mut() {
        values.resize(row_count, f64::NAN);
    }
    Ok((headers, map))
}

pub(crate) fn slice_window(
    time_s: &[f64],
    from_s: Option<f64>,
    to_s: Option<f64>,
) -> (usize, usize) {
    let start = match from_s {
        Some(t0) => time_s.partition_point(|t| *t < t0),
        None => 0,
    };
    let end = match to_s {
        Some(t1) => time_s.partition_point(|t| *t <= t1),
        None => time_s.len(),
    };
    (start.min(time_s.len()), end.max(start).min(time_s.len()))
}

pub(crate) fn default_signal_columns(headers: &[String]) -> Vec<String> {
    headers
        .iter()
        .filter(|h| !is_timestamp(h) && !h.to_ascii_lowercase().ends_with("_sequence"))
        .take(6)
        .cloned()
        .collect()
}

pub(crate) fn resolve_column<'a>(
    table: &'a DataTable,
    query: &str,
) -> Result<(&'a str, &'a [f64]), String> {
    if let Some((key, vals)) = table.columns.get_key_value(query) {
        return Ok((key.as_str(), vals.as_slice()));
    }
    if let Some(found) = table.headers.iter().find(|h| h.eq_ignore_ascii_case(query))
        && let Some((key, vals)) = table.columns.get_key_value(found)
    {
        return Ok((key.as_str(), vals.as_slice()));
    }
    Err(crate::tr_format!(
        "Signal column \"{query}\" not found in input. Available columns: {}",
        "在输入数据中未找到信号列 \"{query}\". 可用列: {}",
        table.headers.join(", ")
    ))
}

pub(crate) fn signal_headers(headers: &[String]) -> impl Iterator<Item = &String> {
    headers.iter().filter(|h| !is_timestamp(h))
}

pub(crate) fn infer_unit(name: &str) -> &str {
    if let Some((_, tail)) = name.rsplit_once('[')
        && let Some(unit) = tail.strip_suffix(']')
    {
        return unit.trim();
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with("_rad_s") {
        return "rad/s";
    }
    let Some((_, suffix)) = lower.rsplit_once('_') else {
        return "";
    };
    match suffix {
        "nm" => "N·m",
        "rpm" => "rpm",
        "rad" => "rad",
        "deg" => "deg",
        "a" => "A",
        "v" => "V",
        "c" => "°C",
        "hz" => "Hz",
        "us" => "μs",
        "ms" => "ms",
        "s" => "s",
        "mm" => "mm",
        "pa" => "Pa",
        _ => "",
    }
}
