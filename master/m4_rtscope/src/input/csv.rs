use super::table::LoadedColumns;
use std::collections::{BTreeMap, HashSet};

pub(super) fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    fields.push(current.trim().to_owned());
    fields
}

pub(super) fn load_csv_columns(text: &str) -> Result<LoadedColumns, String> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let header_line = lines
        .next()
        .ok_or_else(|| crate::tr("CSV file is empty", "CSV 文件为空").to_owned())?;
    let headers: Vec<String> = parse_csv_line(header_line.trim_start_matches('\u{feff}'))
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            if name.is_empty() {
                format!("column_{index}")
            } else {
                name
            }
        })
        .collect();

    let mut seen = HashSet::with_capacity(headers.len());
    for header in &headers {
        if !seen.insert(header.as_str()) {
            return Err(crate::tr_format!(
                "Duplicate column header \"{header}\" in CSV",
                "CSV 中存在重复的列名 \"{header}\""
            ));
        }
    }

    let est_rows = text.as_bytes().iter().filter(|&&b| b == b'\n').count();
    let mut columns: Vec<Vec<f64>> = (0..headers.len())
        .map(|_| Vec::with_capacity(est_rows))
        .collect();
    for line in lines {
        if line.contains('"') {
            let cells = parse_csv_line(line);
            append(&mut columns, cells.iter().map(String::as_str));
        } else {
            append(&mut columns, line.split(',').map(str::trim));
        }
    }
    let mut map = BTreeMap::new();
    let mut kept_headers = Vec::with_capacity(headers.len());
    for (header, values) in headers.into_iter().zip(columns) {
        if values.iter().any(|v| v.is_finite()) {
            kept_headers.push(header.clone());
            map.insert(header, values);
        }
    }
    Ok((kept_headers, map))
}

fn append<'a>(columns: &mut [Vec<f64>], mut fields: impl Iterator<Item = &'a str>) {
    for column in columns {
        let value = fields
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(f64::NAN);
        column.push(value);
    }
}

#[test]
fn quoted_and_plain_csv_agree_on_missing_and_extra_fields() {
    let csv = "\u{feff}time_s,\"x, y\",u,\n0, 2e-4,,-3,ignored\n1,\" 2e-4 \",,\"-3\"\n2,-1,8\n3,\"1,2\",0,1\n";
    let (headers, columns) = load_csv_columns(csv).unwrap();
    assert_eq!(headers, ["time_s", "x, y", "u", "column_3"]);
    assert_eq!(&columns["x, y"][..3], &[2e-4, 2e-4, -1.]);
    assert!(columns["x, y"][3].is_nan());
    assert!(columns["u"][..2].iter().all(|n| n.is_nan()));
    assert_eq!(&columns["column_3"][..2], &[-3., -3.]);
    assert!(columns["column_3"][2].is_nan());
    assert!(load_csv_columns("a,a\n1,2").is_err());
    assert!(load_csv_columns("a,a\n1,").is_err());
}

#[test]
#[ignore = "timing harness, run with --ignored --nocapture"]
fn perf_scope_csv() {
    let mut csv = String::from("time_s,velocity,torque,voltage,current,iq,id,mode\n");
    for n in 0..100_000 {
        csv.push_str(&format!("{n},2.332,-0.12,48.0,0.01,1e-3,,4\n"));
    }
    let start = std::time::Instant::now();
    let (_, columns) = load_csv_columns(std::hint::black_box(&csv)).unwrap();
    eprintln!("100000 × 8 CSV fields in {:?}", start.elapsed());
    assert_eq!(columns["mode"].len(), 100_000);
}
