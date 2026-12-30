#[cfg(feature = "cloud-protocol")]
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
