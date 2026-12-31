#[cfg(feature = "cloud-sync")]
pub mod cloud_sync;
pub mod contracts;
pub mod device_sn;
pub mod diagnostics;
pub mod drive_error;
pub mod f64_b64;
pub mod friction;
pub mod fs_util;
pub mod gravity;
pub mod gui;
pub mod model;
pub mod project;
pub mod sample_pyramid;
pub mod shm;
#[cfg(feature = "sound")]
pub mod sound;
pub mod spectrum_math;
pub mod sysid;
pub mod terminal;
#[cfg(feature = "tui")]
pub mod terminal_ui;
#[cfg(feature = "updates")]
pub mod updates;

pub fn strip_number_separators(raw: &str) -> std::borrow::Cow<'_, str> {
    let trimmed = raw.trim();
    if !trimmed.contains([',', '_', '\u{ff0c}']) {
        return std::borrow::Cow::Borrowed(trimmed);
    }
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let hex_start = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
        .map(|rest| trimmed.len() - rest.len());
    let exp_pos = if hex_start.is_none() {
        trimmed.find(['e', 'E'])
    } else {
        None
    };
    let is_valid_digit = |idx: usize, b: u8| -> bool {
        if let Some(hs) = hex_start {
            idx >= hs && b.is_ascii_hexdigit()
        } else {
            exp_pos.is_none_or(|ep| idx < ep) && b.is_ascii_digit()
        }
    };
    let bytes = trimmed.as_bytes();
    let mut out = String::with_capacity(trimmed.len());
    for (idx, ch) in trimmed.char_indices() {
        if matches!(ch, ',' | '_' | '\u{ff0c}') {
            let next_idx = idx + ch.len_utf8();
            let prev_ok = idx > 0 && is_valid_digit(idx - 1, bytes[idx - 1]);
            let next_ok = next_idx < bytes.len() && is_valid_digit(next_idx, bytes[next_idx]);
            if prev_ok && next_ok {
                continue;
            }
        }
        out.push(ch);
    }
    std::borrow::Cow::Owned(out)
}

pub(crate) fn json_number(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| strip_number_separators(value.as_str()?).parse().ok())
        .filter(|v| v.is_finite())
}

pub fn parse_csv_line(line: &str) -> Vec<String> {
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

pub fn format_divider_rate(hz: f64) -> String {
    if !hz.is_finite() || hz <= 0.0 {
        return String::new();
    }
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        let text = format!("{khz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} kHz")
    } else {
        let text = format!("{hz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} Hz")
    }
}

pub fn divider_candidates(
    upstream_hz: f64,
    current: Option<u64>,
    min_out_hz: f64,
    max_div: u64,
) -> Vec<u64> {
    let mut divs: Vec<u64> = [1u64, 2, 4, 5, 8, 10, 20]
        .into_iter()
        .filter(|&d| {
            d <= max_div
                && (!upstream_hz.is_finite()
                    || upstream_hz <= 0.0
                    || upstream_hz / d as f64 >= min_out_hz)
        })
        .collect();
    if let Some(c) = current
        && !divs.contains(&c)
    {
        divs.push(c);
        divs.sort_unstable();
    }
    if divs.is_empty() {
        divs.push(1);
    }
    divs
}

pub fn divider_options_and_notes(
    upstream_hz: f64,
    current: Option<u64>,
    min_out_hz: f64,
    max_div: u64,
) -> (
    serde_json::Map<String, serde_json::Value>,
    serde_json::Map<String, serde_json::Value>,
) {
    let divs = divider_candidates(upstream_hz, current, min_out_hz, max_div);
    let mut opts = serde_json::Map::new();
    let mut notes = serde_json::Map::new();
    for d in divs {
        let key = d.to_string();
        opts.insert(key.clone(), serde_json::json!(key));
        let note = format_divider_rate(upstream_hz / d as f64);
        if !note.is_empty() {
            notes.insert(key, serde_json::json!(note));
        }
    }
    (opts, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_number_separators_handles_commas_and_rejects_malformed_positions() {
        assert_eq!(strip_number_separators("1,000"), "1000");
        assert_eq!(strip_number_separators(" 1,234,567.89 "), "1234567.89");
        assert_eq!(strip_number_separators("-524,288"), "-524288");
        assert_eq!(strip_number_separators("1\u{ff0c}000.5"), "1000.5");
        assert_eq!(strip_number_separators("1_000_000"), "1000000");
        assert_eq!(strip_number_separators("1,200.5e-3"), "1200.5e-3");
        assert_eq!(strip_number_separators("0x8001,0000"), "0x80010000");
        assert_eq!(strip_number_separators("-0XDEAD_BEEF"), "-0XDEADBEEF");

        for bad in [",100", "100,", "1,,000", "1,.5", "1.,5", "0x,1000", "1e1,0"] {
            let cleaned = strip_number_separators(bad);
            assert!(cleaned.parse::<f64>().is_err(), "{bad} -> {cleaned}");
        }
    }
}
