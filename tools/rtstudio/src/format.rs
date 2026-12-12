use serde_json::Value;

/// Formats an engineering floating-point number cleanly without ever emitting
/// 300+ subnormal zeros (e.g. `5e-324` / `f64::MIN_POSITIVE`) or trailing `.000000`.
pub fn format_smart_num(v: f64) -> String {
    if !v.is_finite() || v == 0.0 || v.abs() < 1e-12 {
        return "0".into();
    }
    let abs = v.abs();
    if abs < 1e-4 || abs >= 1e7 {
        // Scientific notation with trimmed mantissa zeros, e.g. 8.963e-5
        let raw = format!("{v:.4e}");
        if let Some((mantissa, exp)) = raw.split_once('e') {
            let mut m = mantissa.to_owned();
            while m.contains('.') && m.ends_with('0') {
                m.pop();
            }
            if m.ends_with('.') {
                m.pop();
            }
            return format!("{m}e{exp}");
        }
        return raw;
    }

    // Exact or near-exact integer
    if (v - v.round()).abs() < 1e-9 && abs < 1e12 {
        return format!("{}", v.round() as i64);
    }

    let decimals = if abs >= 1000.0 {
        2
    } else if abs >= 10.0 {
        4
    } else {
        6
    };
    let mut s = format!("{v:.decimals$}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/// Formats parameter min/max range bounds into clean human engineering notation:
/// - Subnormal positive lower bounds (`0 < lo < 1e-9`, such as `5e-324`) or `exclusive_min == true` with `lo == 0`
///   render as `> 0` or `(0, hi]`, NEVER `>= 0.000000000000000000...5`!
pub fn format_range_bounds(min: Option<f64>, exclusive_min: bool, max: Option<f64>) -> String {
    let norm_min = min.map(|lo| {
        if lo > 0.0 && lo < 1e-9 {
            (0.0, true)
        } else if lo.abs() < 1e-12 {
            (0.0, exclusive_min)
        } else {
            (lo, exclusive_min)
        }
    });
    let norm_max = max.map(|hi| if hi.abs() < 1e-12 { 0.0 } else { hi });

    match (norm_min, norm_max) {
        (Some((lo, excl)), Some(hi)) => {
            let left_bracket = if excl { '(' } else { '[' };
            format!(
                "{left_bracket}{}, {}]",
                format_compact_si_num(lo),
                format_compact_si_num(hi)
            )
        }
        (Some((lo, true)), None) => format!("> {}", format_compact_si_num(lo)),
        (Some((lo, false)), None) => format!("≥ {}", format_compact_si_num(lo)),
        (None, Some(hi)) => format!("≤ {}", format_compact_si_num(hi)),
        (None, None) => "-".into(),
    }
}

/// Formats a standalone number with compact SI suffix (`G`, `M`, `K`, `m`, `μ`, `n`)
/// when `|v| >= 1000` or `0 < |v| <= 0.001`.
pub fn format_compact_si_num(v: f64) -> String {
    if !v.is_finite() || v == 0.0 || v.abs() < 1e-15 {
        return "0".into();
    }
    let abs = v.abs();
    let (div, suffix) = if abs >= 1e9 {
        (1e9, "G")
    } else if abs >= 1e6 {
        (1e6, "M")
    } else if abs >= 1e3 {
        (1e3, "K")
    } else if abs > 1e-3 {
        (1.0, "")
    } else if abs >= 1e-3 - 1e-15 {
        (1e-3, "m")
    } else if abs >= 1e-6 - 1e-18 {
        (1e-6, "μ")
    } else if abs >= 1e-9 - 1e-21 {
        (1e-9, "n")
    } else {
        return format_smart_num(v);
    };
    format!("{}{suffix}", format_scaled_mantissa(v / div))
}

fn format_scaled_mantissa(v: f64) -> String {
    if !v.is_finite() || v.abs() < 1e-12 {
        return "0".into();
    }
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e12 {
        return format!("{}", v.round() as i64);
    }
    let abs = v.abs();
    let decimals = if abs >= 100.0 {
        3
    } else if abs >= 10.0 {
        4
    } else {
        4
    };
    let mut s = format!("{v:.decimals$}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" { "0".into() } else { s }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum UnitScalingKind<'a> {
    /// Non-SI units (`°C`, `%`, `:1`, `bit`, `KiB`, `对`, `倍`, `1/s`, `1/s²`) that stay at 1:1 scale.
    Fixed,
    /// Moment of inertia (`kg·m²` <-> `kg·cm²` <-> `g·cm²`).
    Inertia,
    /// Rotational speed (`rpm` -> `Krpm` for `>= 1000`, never `mrpm`).
    Rpm,
    /// Standard SI-scalable unit with `(base_unit, canonical_factor, step_down_below_one)`.
    Si {
        base: &'a str,
        canonical_factor: f64,
        step_down_below_one: bool,
    },
}

fn classify_unit_scaling(unit: &str) -> UnitScalingKind<'_> {
    let u = unit.trim();
    match u {
        "%" | ":1" | "°C" | "bit" | "KiB" | "MiB" | "GiB" | "KB" | "MB" | "GB" | "对" | "倍"
        | "1/s" | "1/s²" | "N·m/原始单位" => UnitScalingKind::Fixed,
        "kg·m²" => UnitScalingKind::Inertia,
        "rpm" => UnitScalingKind::Rpm,
        "GHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e9,
            step_down_below_one: false,
        },
        "MHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e6,
            step_down_below_one: false,
        },
        "kHz" | "KHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e3,
            step_down_below_one: false,
        },
        "mrad" => UnitScalingKind::Si {
            base: "rad",
            canonical_factor: 1e-3,
            step_down_below_one: true,
        },
        "ms" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-3,
            step_down_below_one: true,
        },
        "μs" | "µs" | "us" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-6,
            step_down_below_one: true,
        },
        "ns" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-9,
            step_down_below_one: true,
        },
        "Ω" | "H" | "Wb" | "s" | "F" => UnitScalingKind::Si {
            base: u,
            canonical_factor: 1.0,
            step_down_below_one: true,
        },
        _ => UnitScalingKind::Si {
            base: u,
            canonical_factor: 1.0,
            step_down_below_one: false,
        },
    }
}

/// Auto-scales `val` (stored in `canonical_unit`) into engineering SI notation:
/// Returns `(formatted_number_text, displayed_unit_label, scale_to_canonical)`.
/// - `canonical_value = displayed_number * scale_to_canonical`.
/// - Values `>= 1000` display with uppercase `K`, `M`, `G` prefixes (e.g. `20000 Hz` -> `("20", "KHz", 1000.0)`).
/// - Small values (`<= 0.001`, or `< 1.0` for `Ω` / `H` / `Wb` / `s`) display with `m`, `μ`, `n` prefixes
///   (e.g. `8.9633e-5 H` -> `("89.6333", "μH", 1e-6)`, `0.002 Ω` -> `("2", "mΩ", 1e-3)`).
pub fn format_si_scaled(val: Option<f64>, canonical_unit: &str) -> (String, String, f64) {
    let u = canonical_unit.trim();
    let norm_u = if u == "kHz" { "KHz" } else { u };
    let Some(v) = val else {
        return (String::new(), norm_u.to_owned(), 1.0);
    };
    if !v.is_finite() || v == 0.0 || v.abs() < 1e-15 {
        return ("0".into(), norm_u.to_owned(), 1.0);
    }

    match classify_unit_scaling(u) {
        UnitScalingKind::Fixed => (format_smart_num(v), norm_u.to_owned(), 1.0),
        UnitScalingKind::Inertia => {
            let abs = v.abs();
            if abs < 0.01 {
                (format_scaled_mantissa(v / 1e-7), "g·cm²".into(), 1e-7)
            } else if abs < 1.0 {
                (format_scaled_mantissa(v / 1e-4), "kg·cm²".into(), 1e-4)
            } else {
                (format_scaled_mantissa(v), "kg·m²".into(), 1.0)
            }
        }
        UnitScalingKind::Rpm => {
            if v.abs() >= 1000.0 {
                (format_scaled_mantissa(v / 1e3), "Krpm".into(), 1e3)
            } else {
                (format_smart_num(v), "rpm".into(), 1.0)
            }
        }
        UnitScalingKind::Si {
            base,
            canonical_factor,
            step_down_below_one,
        } => {
            let si_val = v * canonical_factor;
            let si_abs = si_val.abs();

            let (prefix, prefix_factor) = if si_abs >= 1e9 {
                ("G", 1e9)
            } else if si_abs >= 1e6 {
                ("M", 1e6)
            } else if si_abs >= 1e3 {
                ("K", 1e3)
            } else if si_abs >= 1.0 {
                ("", 1.0)
            } else {
                let should_step_down = canonical_factor < 1.0
                    || step_down_below_one
                    || si_abs <= 1e-3 + 1e-15;
                if !should_step_down {
                    ("", 1.0)
                } else if si_abs >= 1e-3 - 1e-15 {
                    ("m", 1e-3)
                } else if si_abs >= 1e-6 - 1e-18 {
                    ("μ", 1e-6)
                } else if si_abs >= 1e-9 - 1e-21 {
                    ("n", 1e-9)
                } else {
                    ("p", 1e-12)
                }
            };

            let scale = prefix_factor / canonical_factor;
            let disp_num = format_scaled_mantissa(v / scale);
            let disp_unit = format!("{prefix}{base}");
            (disp_num, disp_unit, scale)
        }
    }
}

/// Parses user input from an SI-scaled input box back into the field's canonical storage unit:
/// - Bare numbers (`"25"`) use `active_scale` (the currently displayed unit's multiplier).
/// - Explicit SI suffixes or units (`"800Hz"`, `"2.5M"`, `"95.8m"`, `"89.6uH"`, `"89.6μH"`, `"500ns"`)
///   override `active_scale` and convert directly into `canonical_unit`!
pub fn parse_si_input(raw: &str, active_scale: f64, canonical_unit: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<f64>() {
        return n.is_finite().then_some(n * active_scale);
    }

    // Split leading floating-point literal (including optional scientific `e-5`) from unit/prefix suffix
    let bytes = trimmed.as_bytes();
    let mut idx = 0;
    if idx < bytes.len() && (bytes[idx] == b'+' || bytes[idx] == b'-') {
        idx += 1;
    }
    let mut saw_digit = false;
    while idx < bytes.len() && (bytes[idx].is_ascii_digit() || bytes[idx] == b'.') {
        if bytes[idx].is_ascii_digit() {
            saw_digit = true;
        }
        idx += 1;
    }
    if saw_digit && idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
        let mut e_idx = idx + 1;
        if e_idx < bytes.len() && (bytes[e_idx] == b'+' || bytes[e_idx] == b'-') {
            e_idx += 1;
        }
        let exp_start = e_idx;
        while e_idx < bytes.len() && bytes[e_idx].is_ascii_digit() {
            e_idx += 1;
        }
        if e_idx > exp_start {
            idx = e_idx;
        }
    }
    if !saw_digit {
        return None;
    }

    let num_part = trimmed[..idx].trim();
    let suffix_raw = trimmed[idx..].trim();
    let n = num_part.parse::<f64>().ok().filter(|v| v.is_finite())?;
    if suffix_raw.is_empty() {
        return Some(n * active_scale);
    }

    let u = canonical_unit.trim();
    match classify_unit_scaling(u) {
        UnitScalingKind::Fixed => {
            if suffix_raw == u {
                Some(n)
            } else {
                si_prefix_multiplier(suffix_raw).map(|mult| n * mult)
            }
        }
        UnitScalingKind::Inertia => match suffix_raw {
            "g·cm²" | "gcm2" | "g*cm2" => Some(n * 1e-7),
            "kg·cm²" | "kgcm2" | "kg*cm2" => Some(n * 1e-4),
            "kg·m²" | "kgm2" | "kg*m2" => Some(n),
            _ => si_prefix_multiplier(suffix_raw).map(|mult| n * mult),
        },
        UnitScalingKind::Rpm => {
            let p_str = suffix_raw.strip_suffix("rpm").unwrap_or(suffix_raw).trim();
            if p_str.is_empty() {
                Some(n)
            } else {
                si_prefix_multiplier(p_str).map(|mult| n * mult)
            }
        }
        UnitScalingKind::Si {
            base,
            canonical_factor,
            ..
        } => {
            let p_str = if !base.is_empty() && suffix_raw.ends_with(base) {
                suffix_raw[..suffix_raw.len() - base.len()].trim()
            } else {
                suffix_raw
            };
            if p_str.is_empty() && !base.is_empty() && suffix_raw == base {
                Some(n / canonical_factor)
            } else {
                si_prefix_multiplier(p_str).map(|mult| n * (mult / canonical_factor))
            }
        }
    }
}

fn si_prefix_multiplier(p: &str) -> Option<f64> {
    match p {
        "G" => Some(1e9),
        "M" => Some(1e6),
        "k" | "K" => Some(1e3),
        "m" => Some(1e-3),
        "u" | "μ" | "µ" => Some(1e-6),
        "n" => Some(1e-9),
        "p" => Some(1e-12),
        _ => None,
    }
}

/// Formats any JSON scalar or enum value into clean human-readable text without
/// ever emitting raw JSON quotes (e.g. `"absent"`, `"unselected"`).
pub fn format_enum_or_value(val: &Value, options: Option<&Value>) -> String {
    if val.is_null() {
        return "-".into();
    }

    // Build lookup key candidate
    let key_str = match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| n.as_f64().map(format_smart_num)),
        Value::Bool(b) => Some(if *b { "true".into() } else { "false".into() }),
        _ => None,
    };

    if let (Some(k), Some(opts)) = (&key_str, options) {
        if let Some(map) = opts.as_object()
            && let Some(lbl) = map.get(k).and_then(Value::as_str)
        {
            return lbl.to_owned();
        }
        if let Some(arr) = opts.as_array() {
            for item in arr {
                let matched = item["value"].as_str().is_some_and(|s| s == k)
                    || item["value"].as_i64().is_some_and(|i| i.to_string() == *k);
                if matched && let Some(lbl) = item["label"].as_str() {
                    return lbl.to_owned();
                }
            }
        }
    }

    match val {
        Value::Bool(b) => {
            if *b {
                "已启用".into()
            } else {
                "已禁用".into()
            }
        }
        Value::Number(n) => n
            .as_f64()
            .map(format_smart_num)
            .unwrap_or_else(|| n.to_string()),
        Value::String(s) => translate_builtin_token(s),
        Value::Array(arr) => {
            if arr.is_empty() {
                "-".into()
            } else {
                arr.iter()
                    .map(|v| format_enum_or_value(v, None))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        _ => "-".into(),
    }
}

pub fn translate_builtin_token(s: &str) -> String {
    match s.trim() {
        "" | "unselected" | "null" => "-".into(),
        "absent" => "未使用".into(),
        "present" => "已配置".into(),
        "enabled" => "已启用".into(),
        "disabled" => "已禁用".into(),
        "none" => "无".into(),
        "positive" => "正向".into(),
        "negative" => "反向".into(),
        "high" => "高电平有效".into(),
        "low" => "低电平有效".into(),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn subnormal_floats_and_enum_tokens_never_produce_garbage() {
        let tiny = f64::from_bits(1); // 5e-324!
        assert_eq!(format_smart_num(tiny), "0");
        assert_eq!(format_range_bounds(Some(tiny), false, None), "> 0");
        assert_eq!(format_range_bounds(Some(0.0), true, None), "> 0");
        assert_eq!(format_range_bounds(Some(0.0), false, Some(100.0)), "[0, 100]");
        assert_eq!(format_smart_num(0.00008963), "8.963e-5");
        assert_eq!(format_smart_num(22.1538), "22.1538");
        assert_eq!(format_smart_num(480_000_000.0), "4.8e8");

        assert_eq!(format_enum_or_value(&json!("absent"), None), "未使用");
        assert_eq!(format_enum_or_value(&json!("unselected"), None), "-");
        let opts = json!({"mode_a": "模式 A", "0": "自动"});
        assert_eq!(format_enum_or_value(&json!("mode_a"), Some(&opts)), "模式 A");
        assert_eq!(format_enum_or_value(&json!(0), Some(&opts)), "自动");
    }

    #[test]
    fn si_engineering_scaling_and_bidirectional_parsing_roundtrip() {
        // Large values >= 1000 scale up to uppercase K / M / G
        assert_eq!(
            format_si_scaled(Some(20_000.0), "Hz"),
            ("20".into(), "KHz".into(), 1000.0)
        );
        assert_eq!(
            format_si_scaled(Some(24_000_000.0), "Hz"),
            ("24".into(), "MHz".into(), 1_000_000.0)
        );
        assert_eq!(
            format_si_scaled(Some(1_200_000_000.0), "Hz"),
            ("1.2".into(), "GHz".into(), 1_000_000_000.0)
        );
        assert_eq!(
            format_si_scaled(Some(480_000_000.0), "Hz"),
            ("480".into(), "MHz".into(), 1_000_000.0)
        );
        assert_eq!(
            format_si_scaled(Some(4000.0), "KHz"),
            ("4".into(), "MHz".into(), 1000.0)
        );
        assert_eq!(
            format_si_scaled(Some(3000.0), "rpm"),
            ("3".into(), "Krpm".into(), 1000.0)
        );
        assert_eq!(
            format_si_scaled(Some(2_500.0), ""),
            ("2.5".into(), "K".into(), 1_000.0)
        );
        assert_eq!(
            format_si_scaled(Some(2_500_000.0), ""),
            ("2.5".into(), "M".into(), 1_000_000.0)
        );
        assert_eq!(format_compact_si_num(15_000.0), "15K");

        // Small circuit/passive values and <= 0.001 values scale down to m / μ / n
        assert_eq!(
            format_si_scaled(Some(0.095833333), "Ω"),
            ("95.8333".into(), "mΩ".into(), 1e-3)
        );
        assert_eq!(
            format_si_scaled(Some(0.002), "Ω"),
            ("2".into(), "mΩ".into(), 1e-3)
        );
        assert_eq!(
            format_si_scaled(Some(0.0000896333), "H"),
            ("89.6333".into(), "μH".into(), 1e-6)
        );
        assert_eq!(
            format_si_scaled(Some(0.006063), "Wb"),
            ("6.063".into(), "mWb".into(), 1e-3)
        );
        assert_eq!(
            format_si_scaled(Some(1e-5), "kg·m²"),
            ("100".into(), "g·cm²".into(), 1e-7)
        );
        assert_eq!(
            format_si_scaled(Some(0.0005), ""),
            ("500".into(), "μ".into(), 1e-6)
        );

        // Normal mid-range values and fixed units stay 1:1
        assert_eq!(
            format_si_scaled(Some(0.18), "A"),
            ("0.18".into(), "A".into(), 1.0)
        );
        assert_eq!(
            format_si_scaled(Some(1024.0), "KiB"),
            ("1024".into(), "KiB".into(), 1.0)
        );
        assert_eq!(
            format_si_scaled(Some(105.0), "°C"),
            ("105".into(), "°C".into(), 1.0)
        );

        // Bidirectional parsing: bare numbers respect active_scale; explicit suffixes override!
        assert_eq!(parse_si_input("25", 1000.0, "Hz"), Some(25_000.0));
        assert_eq!(parse_si_input("800Hz", 1000.0, "Hz"), Some(800.0));
        assert_eq!(parse_si_input("800 Hz", 1000.0, "Hz"), Some(800.0));
        assert_eq!(parse_si_input("2.5M", 1.0, "Hz"), Some(2_500_000.0));
        assert_eq!(parse_si_input("8", 1000.0, "KHz"), Some(8000.0));
        assert_eq!(parse_si_input("500 KHz", 1000.0, "KHz"), Some(500.0));
        assert_eq!(parse_si_input("500 kHz", 1000.0, "kHz"), Some(500.0));
        assert_eq!(parse_si_input("3Krpm", 1.0, "rpm"), Some(3000.0));
        assert_eq!(parse_si_input("92uH", 1e-6, "H"), Some(92e-6));
        assert_eq!(parse_si_input("92μ", 1.0, "H"), Some(92e-6));
        assert_eq!(parse_si_input("120", 1e-7, "kg·m²"), Some(1.2e-5));
    }
}
