use serde_json::Value;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedUnitInput {
    pub canonical_value: f64,
    pub explicit_unit: Option<(String, f64)>,
}

pub fn normalize_unit_label(unit: &str) -> String {
    match unit.trim() {
        "KHz" => "kHz".into(),
        "℃" => "°C".into(),
        other => other.into(),
    }
}

pub fn format_in_unit(val: Option<f64>, scale: f64) -> String {
    let Some(v) = val else {
        return String::new();
    };
    let s = if scale.is_finite() && scale.abs() > 1e-30 {
        scale
    } else {
        1.0
    };
    format_smart_num(v / s)
}

pub fn format_smart_num(v: f64) -> String {
    if !v.is_finite() || v == 0.0 || v.abs() < 1e-12 {
        return "0".into();
    }
    let abs = v.abs();
    if abs < 1e-4 || abs >= 1e7 {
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

    if (v - v.round()).abs() <= abs * 5e-7 && abs < 1e12 {
        return format!("{}", v.round() as i64);
    }

    let decimals = (5 - abs.log10().floor() as i32).clamp(0, 9) as usize;
    let mut s = format!("{v:.decimals$}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" { "0".into() } else { s }
}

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
        (1e3, "k")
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
    let decimals = if abs >= 100.0 { 3 } else { 4 };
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
    Fixed,
    Inertia,
    Rpm,
    Si {
        base: &'a str,
        canonical_factor: f64,
    },
}

fn classify_unit_scaling(unit: &str) -> UnitScalingKind<'_> {
    let u = unit.trim();
    match u {
        "%" | ":1" | "°C" | "℃" | "bit" | "KiB" | "MiB" | "GiB" | "KB" | "MB" | "GB" | "对"
        | "倍" | "档" | "点" | "圈" | "周" | "1/s" | "1/s²" | "N·m/原始单位" => {
            UnitScalingKind::Fixed
        }
        "kg·m²" => UnitScalingKind::Inertia,
        "rpm" => UnitScalingKind::Rpm,
        "GHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e9,
        },
        "MHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e6,
        },
        "kHz" | "KHz" => UnitScalingKind::Si {
            base: "Hz",
            canonical_factor: 1e3,
        },
        "mrad" => UnitScalingKind::Si {
            base: "rad",
            canonical_factor: 1e-3,
        },
        "ms" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-3,
        },
        "μs" | "µs" | "us" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-6,
        },
        "ns" => UnitScalingKind::Si {
            base: "s",
            canonical_factor: 1e-9,
        },
        _ => UnitScalingKind::Si {
            base: u,
            canonical_factor: 1.0,
        },
    }
}

#[cfg(test)]
pub fn format_si_scaled(val: Option<f64>, canonical_unit: &str) -> (String, String, f64) {
    let u = canonical_unit.trim();
    let norm_u = match u {
        "KHz" => "kHz",
        "℃" => "°C",
        _ => u,
    };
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
                (format_scaled_mantissa(v / 1e3), "krpm".into(), 1e3)
            } else {
                (format_smart_num(v), "rpm".into(), 1.0)
            }
        }
        UnitScalingKind::Si {
            base,
            canonical_factor,
        } => {
            let step_down_below_one = matches!(u, "Ω" | "H" | "Wb" | "s" | "F");
            let si_val = v * canonical_factor;
            let si_abs = si_val.abs();

            let (prefix, prefix_factor) = if si_abs >= 1e9 {
                ("G", 1e9)
            } else if si_abs >= 1e6 {
                ("M", 1e6)
            } else if si_abs >= 1e3 {
                ("k", 1e3)
            } else if si_abs >= 1.0 {
                ("", 1.0)
            } else {
                let should_step_down =
                    canonical_factor < 1.0 || step_down_below_one || si_abs <= 1e-3 + 1e-15;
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

pub fn eval_math_expr(raw: &str) -> Option<f64> {
    parse_math_expr_inner(raw).0
}

fn is_div_by_zero_expr(raw: &str) -> bool {
    let (res, div_zero) = parse_math_expr_inner(raw);
    res.is_none() && div_zero
}

fn parse_math_expr_inner(raw: &str) -> (Option<f64>, bool) {
    struct ExprParser<'a> {
        s: &'a str,
        pos: usize,
        div_by_zero: bool,
    }

    impl<'a> ExprParser<'a> {
        fn skip_ws(&mut self) {
            while let Some(ch) = self.s[self.pos..].chars().next() {
                if ch.is_whitespace() {
                    self.pos += ch.len_utf8();
                } else {
                    break;
                }
            }
        }

        fn peek_byte(&self) -> Option<u8> {
            self.s.as_bytes().get(self.pos).copied()
        }

        fn parse_all(&mut self) -> Option<f64> {
            let v = self.parse_add_sub()?;
            self.skip_ws();
            (self.pos == self.s.len() && v.is_finite()).then_some(v)
        }

        fn parse_add_sub(&mut self) -> Option<f64> {
            let mut left = self.parse_mul_div()?;
            loop {
                self.skip_ws();
                match self.peek_byte() {
                    Some(b'+') => {
                        self.pos += 1;
                        left += self.parse_mul_div()?;
                    }
                    Some(b'-') => {
                        self.pos += 1;
                        left -= self.parse_mul_div()?;
                    }
                    _ => break,
                }
            }
            left.is_finite().then_some(left)
        }

        fn parse_mul_div(&mut self) -> Option<f64> {
            let mut left = self.parse_unary()?;
            loop {
                self.skip_ws();
                match self.peek_byte() {
                    Some(b'*') => {
                        self.pos += 1;
                        left *= self.parse_unary()?;
                    }
                    Some(b'/') => {
                        self.pos += 1;
                        let right = self.parse_unary()?;
                        if right == 0.0 {
                            self.div_by_zero = true;
                            return None;
                        }
                        left /= right;
                    }
                    Some(b'(') => {
                        left *= self.parse_primary()?;
                    }
                    _ if self.starts_with_const() => {
                        left *= self.parse_primary()?;
                    }
                    _ => break,
                }
                if !left.is_finite() {
                    return None;
                }
            }
            Some(left)
        }

        fn parse_unary(&mut self) -> Option<f64> {
            self.skip_ws();
            match self.peek_byte() {
                Some(b'+') => {
                    self.pos += 1;
                    self.parse_unary()
                }
                Some(b'-') => {
                    self.pos += 1;
                    self.parse_unary().map(|v| -v)
                }
                _ => self.parse_primary(),
            }
        }

        fn starts_with_const(&self) -> bool {
            let rest = &self.s[self.pos..];
            if rest.starts_with('π') {
                return true;
            }
            for kw in ["tau", "pi"] {
                if rest
                    .get(..kw.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(kw))
                {
                    let next = rest[kw.len()..].chars().next();
                    if !next.is_some_and(|c| c.is_alphabetic() || c == '_') {
                        return true;
                    }
                }
            }
            false
        }

        fn parse_primary(&mut self) -> Option<f64> {
            self.skip_ws();
            if self.peek_byte() == Some(b'(') {
                self.pos += 1;
                let inner = self.parse_add_sub()?;
                self.skip_ws();
                if self.peek_byte() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return Some(inner);
            }
            let rest = &self.s[self.pos..];
            if rest.starts_with('π') {
                self.pos += 'π'.len_utf8();
                return Some(PI);
            }
            for (kw, val) in [("tau", TAU), ("pi", PI)] {
                if rest
                    .get(..kw.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(kw))
                {
                    let next = rest[kw.len()..].chars().next();
                    if !next.is_some_and(|c| c.is_alphabetic() || c == '_') {
                        self.pos += kw.len();
                        return Some(val);
                    }
                }
            }
            self.parse_number()
        }

        fn digit_sep_len(rest: &str) -> Option<usize> {
            let ch = rest.chars().next()?;
            matches!(ch, ',' | '_' | '\u{ff0c}').then(|| ch.len_utf8())
        }

        fn scan_digits(s: &str, mut idx: usize) -> (usize, bool, bool) {
            let bytes = s.as_bytes();
            let mut saw_digit = false;
            let mut saw_sep = false;
            while idx < bytes.len() {
                if bytes[idx].is_ascii_digit() {
                    saw_digit = true;
                    idx += 1;
                } else if saw_digit
                    && let Some(sep_len) = Self::digit_sep_len(&s[idx..])
                    && bytes.get(idx + sep_len).is_some_and(u8::is_ascii_digit)
                {
                    saw_sep = true;
                    idx += sep_len;
                } else {
                    break;
                }
            }
            (idx, saw_digit, saw_sep)
        }

        fn parse_number(&mut self) -> Option<f64> {
            let bytes = self.s.as_bytes();
            let start = self.pos;
            let (mut idx, mut saw_digit, mut saw_sep) = Self::scan_digits(self.s, start);
            if idx < bytes.len() && bytes[idx] == b'.' {
                let (frac_end, frac_digit, frac_sep) = Self::scan_digits(self.s, idx + 1);
                idx = frac_end;
                saw_digit |= frac_digit;
                saw_sep |= frac_sep;
            }
            if !saw_digit {
                return None;
            }
            if idx < bytes.len() && (bytes[idx] == b'e' || bytes[idx] == b'E') {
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
            let raw_num = &self.s[start..idx];
            let num = if saw_sep {
                let cleaned: String = raw_num
                    .chars()
                    .filter(|c| !matches!(c, ',' | '_' | '\u{ff0c}'))
                    .collect();
                cleaned.parse::<f64>().ok()
            } else {
                raw_num.parse::<f64>().ok()
            }
            .filter(|v| v.is_finite())?;
            self.pos = idx;
            Some(num)
        }
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, false);
    }
    let mut parser = ExprParser {
        s: trimmed,
        pos: 0,
        div_by_zero: false,
    };
    let out = parser.parse_all();
    (out, parser.div_by_zero)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DimBase {
    AngleRad,
    AngleDeg,
    AngleRound,
    VelRadS,
    VelDegS,
    VelRpm,
    VelRps,
    AccRadS2,
    AccDegS2,
    AccRpmS,
    AccRoundS2,
    TimeS,
    TimeMin,
}

impl DimBase {
    fn family(self) -> u8 {
        match self {
            Self::AngleRad | Self::AngleDeg | Self::AngleRound => 1,
            Self::VelRadS | Self::VelDegS | Self::VelRpm | Self::VelRps => 2,
            Self::AccRadS2 | Self::AccDegS2 | Self::AccRpmS | Self::AccRoundS2 => 3,
            Self::TimeS | Self::TimeMin => 4,
        }
    }

    fn si_factor(self) -> f64 {
        match self {
            Self::AngleRad | Self::VelRadS | Self::AccRadS2 | Self::TimeS => 1.0,
            Self::AngleDeg | Self::VelDegS | Self::AccDegS2 => PI / 180.0,
            Self::AngleRound | Self::VelRps | Self::AccRoundS2 => TAU,
            Self::VelRpm | Self::AccRpmS => TAU / 60.0,
            Self::TimeMin => 60.0,
        }
    }

    fn ratio_to(self, target: Self) -> Option<f64> {
        if self.family() != target.family() {
            return None;
        }
        if self == target {
            return Some(1.0);
        }
        let r = match (self, target) {
            (Self::AngleDeg, Self::AngleRound) => 1.0 / 360.0,
            (Self::AngleRound, Self::AngleDeg) => 360.0,
            (Self::VelDegS, Self::VelRpm) => 1.0 / 6.0,
            (Self::VelRpm, Self::VelDegS) => 6.0,
            (Self::VelDegS, Self::VelRps) => 1.0 / 360.0,
            (Self::VelRps, Self::VelDegS) => 360.0,
            (Self::VelRpm, Self::VelRps) => 1.0 / 60.0,
            (Self::VelRps, Self::VelRpm) => 60.0,
            (Self::AccDegS2, Self::AccRoundS2) => 1.0 / 360.0,
            (Self::AccRoundS2, Self::AccDegS2) => 360.0,
            _ => self.si_factor() / target.si_factor(),
        };
        Some(r)
    }
}

fn eq_ci(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn strip_suffix_ci<'a>(s: &'a str, pat: &str) -> Option<&'a str> {
    if s.len() < pat.len() {
        return None;
    }
    let split = s.len() - pat.len();
    let tail = s.get(split..)?;
    tail.eq_ignore_ascii_case(pat).then_some(&s[..split])
}

fn parse_dim_unit(raw: &str) -> Option<(String, DimBase, f64)> {
    let u = raw.trim();
    if u.is_empty() {
        return None;
    }
    const EXACTS: &[(&str, &str, DimBase)] = &[
        ("rad", "rad", DimBase::AngleRad),
        ("deg", "deg", DimBase::AngleDeg),
        ("°", "°", DimBase::AngleDeg),
        ("round", "round", DimBase::AngleRound),
        ("rev", "round", DimBase::AngleRound),
        ("圈", "圈", DimBase::AngleRound),
        ("rad/s", "rad/s", DimBase::VelRadS),
        ("deg/s", "deg/s", DimBase::VelDegS),
        ("°/s", "°/s", DimBase::VelDegS),
        ("rpm", "rpm", DimBase::VelRpm),
        ("r/min", "rpm", DimBase::VelRpm),
        ("rps", "round/s", DimBase::VelRps),
        ("round/s", "round/s", DimBase::VelRps),
        ("rev/s", "round/s", DimBase::VelRps),
        ("rad/s²", "rad/s²", DimBase::AccRadS2),
        ("rad/s2", "rad/s²", DimBase::AccRadS2),
        ("deg/s²", "deg/s²", DimBase::AccDegS2),
        ("deg/s2", "deg/s²", DimBase::AccDegS2),
        ("rpm/s", "rpm/s", DimBase::AccRpmS),
        ("round/s²", "round/s²", DimBase::AccRoundS2),
        ("round/s2", "round/s²", DimBase::AccRoundS2),
        ("s", "s", DimBase::TimeS),
        ("min", "min", DimBase::TimeMin),
    ];
    for &(pat, lbl, base) in EXACTS {
        if eq_ci(u, pat) {
            return Some((lbl.to_owned(), base, 1.0));
        }
    }

    const SUFFIXES: &[(&str, &str, DimBase)] = &[
        ("round/s²", "round/s²", DimBase::AccRoundS2),
        ("round/s2", "round/s²", DimBase::AccRoundS2),
        ("rad/s²", "rad/s²", DimBase::AccRadS2),
        ("rad/s2", "rad/s²", DimBase::AccRadS2),
        ("deg/s²", "deg/s²", DimBase::AccDegS2),
        ("deg/s2", "deg/s²", DimBase::AccDegS2),
        ("round/s", "round/s", DimBase::VelRps),
        ("rev/s", "round/s", DimBase::VelRps),
        ("rpm/s", "rpm/s", DimBase::AccRpmS),
        ("rad/s", "rad/s", DimBase::VelRadS),
        ("deg/s", "deg/s", DimBase::VelDegS),
        ("round", "round", DimBase::AngleRound),
        ("rev", "round", DimBase::AngleRound),
        ("rpm", "rpm", DimBase::VelRpm),
        ("rps", "round/s", DimBase::VelRps),
        ("rad", "rad", DimBase::AngleRad),
        ("deg", "deg", DimBase::AngleDeg),
        ("s", "s", DimBase::TimeS),
    ];

    for &(pat, norm_base, dim_base) in SUFFIXES {
        if let Some(p_raw) = strip_suffix_ci(u, pat)
            && let Some((norm_p, mult)) = si_prefix_for_base(p_raw.trim(), false)
        {
            return Some((format!("{norm_p}{norm_base}"), dim_base, mult));
        }
    }
    None
}

fn si_prefix_for_base(p: &str, allow_mega: bool) -> Option<(&'static str, f64)> {
    match p {
        "G" | "g" => Some(("G", 1e9)),
        "M" if allow_mega => Some(("M", 1e6)),
        "m" | "M" => Some(("m", 1e-3)),
        "k" | "K" => Some(("k", 1e3)),
        "u" | "U" | "μ" | "µ" => Some(("μ", 1e-6)),
        "n" | "N" => Some(("n", 1e-9)),
        "p" | "P" => Some(("p", 1e-12)),
        _ => None,
    }
}

fn si_prefix_normalized(p: &str) -> Option<(&'static str, f64)> {
    si_prefix_for_base(p, true)
}

fn normalize_torque_base(u: &str) -> Option<&'static str> {
    if ["N·m", "Nm", "N.m", "N*m"].iter().any(|p| eq_ci(u, p)) {
        Some("N·m")
    } else if ["N·m/s", "Nm/s", "N.m/s", "N*m/s"]
        .iter()
        .any(|p| eq_ci(u, p))
    {
        Some("N·m/s")
    } else {
        None
    }
}

fn resolve_unit_suffix(suffix_raw: &str, canonical_unit: &str) -> Option<(String, f64, bool)> {
    let s = suffix_raw.trim();
    if s.is_empty() {
        return None;
    }
    let cu = canonical_unit.trim();

    if let Some((_, can_base, can_mult)) = parse_dim_unit(cu) {
        if let Some((disp_lbl, suf_base, suf_mult)) = parse_dim_unit(s)
            && let Some(base_ratio) = suf_base.ratio_to(can_base)
        {
            return Some((disp_lbl, (suf_mult / can_mult) * base_ratio, true));
        }
        if let Some((_, mult)) = si_prefix_normalized(s) {
            return Some((normalize_unit_label(cu), mult / can_mult, false));
        }
        return None;
    }

    if let Some(can_trq) = normalize_torque_base(cu) {
        if let Some(suf_trq) = normalize_torque_base(s)
            && suf_trq == can_trq
        {
            return Some((can_trq.to_owned(), 1.0, true));
        }
        for pat in ["N·m/s", "Nm/s", "N.m/s", "N*m/s", "N·m", "Nm", "N.m", "N*m"] {
            if let Some(p_raw) = strip_suffix_ci(s, pat)
                && normalize_torque_base(pat) == Some(can_trq)
                && let Some((norm_p, mult)) = si_prefix_for_base(p_raw.trim(), false)
            {
                return Some((format!("{norm_p}{can_trq}"), mult, true));
            }
        }
    }

    match classify_unit_scaling(cu) {
        UnitScalingKind::Fixed => {
            if eq_ci(s, cu) || (cu == "℃" && eq_ci(s, "°C")) || (cu == "°C" && s == "℃") {
                Some((normalize_unit_label(cu), 1.0, true))
            } else {
                si_prefix_multiplier(s).map(|mult| (normalize_unit_label(cu), mult, false))
            }
        }
        UnitScalingKind::Inertia => {
            if ["g·cm²", "gcm2", "g*cm2"].iter().any(|p| eq_ci(s, p)) {
                Some(("g·cm²".into(), 1e-7, true))
            } else if ["kg·cm²", "kgcm2", "kg*cm2"].iter().any(|p| eq_ci(s, p)) {
                Some(("kg·cm²".into(), 1e-4, true))
            } else if ["kg·m²", "kgm2", "kg*m2"].iter().any(|p| eq_ci(s, p)) {
                Some(("kg·m²".into(), 1.0, true))
            } else {
                si_prefix_multiplier(s).map(|mult| (normalize_unit_label(cu), mult, false))
            }
        }
        UnitScalingKind::Rpm => {
            if let Some(p_raw) = strip_suffix_ci(s, "rpm") {
                let p_str = p_raw.trim();
                if p_str.is_empty() {
                    Some(("rpm".into(), 1.0, true))
                } else {
                    si_prefix_for_base(p_str, false)
                        .map(|(np, mult)| (format!("{np}rpm"), mult, true))
                }
            } else {
                si_prefix_multiplier(s).map(|mult| ("rpm".into(), mult, false))
            }
        }
        UnitScalingKind::Si {
            base,
            canonical_factor,
        } => {
            if !base.is_empty() && eq_ci(s, base) {
                return Some((base.to_owned(), 1.0 / canonical_factor, true));
            }
            if !base.is_empty()
                && let Some(p_raw) = strip_suffix_ci(s, base)
                && let Some((norm_p, mult)) =
                    si_prefix_for_base(p_raw.trim(), matches!(base, "Hz" | "Ω" | "W"))
            {
                return Some((format!("{norm_p}{base}"), mult / canonical_factor, true));
            }
            si_prefix_multiplier(s)
                .map(|mult| (normalize_unit_label(cu), mult / canonical_factor, false))
        }
    }
}

pub fn parse_unit_expr(
    raw: &str,
    active_scale: f64,
    canonical_unit: &str,
) -> Option<ParsedUnitInput> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let scale = if active_scale.is_finite() && active_scale.abs() > 1e-30 {
        active_scale
    } else {
        1.0
    };
    if let Some(n) = eval_math_expr(trimmed) {
        let canonical_value = n * scale;
        return canonical_value.is_finite().then_some(ParsedUnitInput {
            canonical_value,
            explicit_unit: None,
        });
    }

    for (split_idx, _) in trimmed.char_indices().skip(1) {
        let left = trimmed[..split_idx].trim();
        let right = trimmed[split_idx..].trim();
        if left.is_empty() || right.is_empty() {
            continue;
        }
        if let Some((disp_u, unit_scale, changes_unit)) = resolve_unit_suffix(right, canonical_unit)
            && let Some(n) = eval_math_expr(left)
        {
            let canonical_value = n * unit_scale;
            if canonical_value.is_finite() {
                return Some(ParsedUnitInput {
                    canonical_value,
                    explicit_unit: changes_unit.then_some((disp_u, unit_scale)),
                });
            }
        }
    }
    None
}

fn looks_like_unit_tail(right: &str) -> bool {
    right
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || matches!(c, '°' | '℃' | '%' | 'Ω' | 'μ' | 'µ'))
        && !(right.eq_ignore_ascii_case("e")
            || right
                .strip_prefix(['e', 'E'])
                .is_some_and(|t| matches!(t, "" | "+" | "-")))
}

pub fn explain_unit_input_error(raw: &str, canonical_unit: &str) -> (&'static str, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("输入格式无效", "请输入有效的数值".into());
    }
    if trimmed.contains([',', '_', '\u{ff0c}']) {
        let stripped: String = trimmed
            .chars()
            .filter(|c| !matches!(c, ',' | '_' | '\u{ff0c}'))
            .collect();
        if parse_unit_expr(&stripped, 1.0, canonical_unit).is_some() {
            return (
                "输入格式无效",
                format!("\"{trimmed}\" 中的分隔符位置有误, 逗号仅可置于相邻数字之间 (如 1,000)"),
            );
        }
    }
    if is_div_by_zero_expr(trimmed)
        || trimmed.char_indices().skip(1).any(|(idx, _)| {
            let left = trimmed[..idx].trim();
            let right = trimmed[idx..].trim();
            !left.is_empty()
                && !right.is_empty()
                && resolve_unit_suffix(right, canonical_unit).is_some()
                && is_div_by_zero_expr(left)
        })
    {
        return ("输入格式无效", "算式除数不能为 0".into());
    }
    for (split_idx, _) in trimmed.char_indices().skip(1) {
        let left = trimmed[..split_idx].trim();
        let right = trimmed[split_idx..].trim();
        if !left.is_empty()
            && !right.is_empty()
            && looks_like_unit_tail(right)
            && eval_math_expr(left).is_some()
        {
            let cu = normalize_unit_label(canonical_unit);
            return if cu.is_empty() {
                (
                    "输入格式无效",
                    format!("当前参数无单位, 不支持单位后缀 \"{right}\""),
                )
            } else {
                (
                    "单位不匹配",
                    format!("不支持单位 \"{right}\", 当前参数单位为 {cu}"),
                )
            };
        }
    }
    (
        "输入格式无效",
        format!("\"{trimmed}\" 不是有效的数值或算式"),
    )
}

pub fn explain_raw_number_error(raw: &str) -> (&'static str, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("输入格式无效", "请输入有效的数值".into());
    }
    if trimmed.contains([',', '_', '\u{ff0c}']) {
        let stripped: String = trimmed
            .chars()
            .filter(|c| !matches!(c, ',' | '_' | '\u{ff0c}'))
            .collect();
        if eval_math_expr(&stripped).is_some() {
            return (
                "输入格式无效",
                format!("\"{trimmed}\" 中的分隔符位置有误, 逗号仅可置于相邻数字之间 (如 1,000)"),
            );
        }
    }
    if is_div_by_zero_expr(trimmed) {
        return ("输入格式无效", "算式除数不能为 0".into());
    }
    for (split_idx, _) in trimmed.char_indices().skip(1) {
        let left = trimmed[..split_idx].trim();
        let right = trimmed[split_idx..].trim();
        if !left.is_empty()
            && !right.is_empty()
            && looks_like_unit_tail(right)
            && eval_math_expr(left).is_some()
        {
            return (
                "输入格式无效",
                format!("该参数不支持单位后缀 \"{right}\", 请输入纯数值或算式"),
            );
        }
    }
    (
        "输入格式无效",
        format!("\"{trimmed}\" 不是有效的数值或算式"),
    )
}

#[cfg(test)]
pub fn parse_si_input(raw: &str, active_scale: f64, canonical_unit: &str) -> Option<f64> {
    parse_unit_expr(raw, active_scale, canonical_unit).map(|p| p.canonical_value)
}

fn si_prefix_multiplier(p: &str) -> Option<f64> {
    si_prefix_normalized(p).map(|(_, mult)| mult)
}

pub fn format_enum_or_value(val: &Value, options: Option<&Value>) -> String {
    if val.is_null() {
        return "-".into();
    }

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
        let tiny = f64::from_bits(1);
        assert_eq!(format_smart_num(tiny), "0");
        assert_eq!(format_range_bounds(Some(tiny), false, None), "> 0");
        assert_eq!(format_range_bounds(Some(0.0), true, None), "> 0");
        assert_eq!(
            format_range_bounds(Some(0.0), false, Some(100.0)),
            "[0, 100]"
        );
        assert_eq!(format_smart_num(0.00008963), "8.963e-5");
        assert_eq!(format_smart_num(22.1538), "22.1538");
        assert_eq!(format_smart_num(480_000_000.0), "4.8e8");
        assert_eq!(format_smart_num(999.99994), "1000");
        assert_eq!(format_smart_num(f64::from(0.15_f32)), "0.15");
        assert_eq!(format_smart_num(f64::from(0.0001755_f32)), "0.0001755");

        assert_eq!(format_enum_or_value(&json!("absent"), None), "未使用");
        assert_eq!(format_enum_or_value(&json!("unselected"), None), "-");
        let opts = json!({"mode_a": "模式 A", "0": "自动"});
        assert_eq!(
            format_enum_or_value(&json!("mode_a"), Some(&opts)),
            "模式 A"
        );
        assert_eq!(format_enum_or_value(&json!(0), Some(&opts)), "自动");
    }

    #[test]
    fn si_engineering_scaling_and_bidirectional_parsing_roundtrip() {
        assert_eq!(
            format_si_scaled(Some(20_000.0), "Hz"),
            ("20".into(), "kHz".into(), 1000.0)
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
            format_si_scaled(Some(4000.0), "kHz"),
            ("4".into(), "MHz".into(), 1000.0)
        );
        assert_eq!(
            format_si_scaled(Some(3000.0), "rpm"),
            ("3".into(), "krpm".into(), 1000.0)
        );
        assert_eq!(
            format_si_scaled(Some(2_500.0), ""),
            ("2.5".into(), "k".into(), 1_000.0)
        );
        assert_eq!(
            format_si_scaled(Some(2_500_000.0), ""),
            ("2.5".into(), "M".into(), 1_000_000.0)
        );
        assert_eq!(format_compact_si_num(15_000.0), "15k");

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

    #[test]
    fn math_expressions_and_explicit_unit_overrides_parse_accurately() {
        assert_eq!(eval_math_expr("259-10"), Some(249.0));
        assert_eq!(eval_math_expr(" 360 * 3 "), Some(1080.0));
        assert_eq!(eval_math_expr("(100 + 20) / 4"), Some(30.0));
        assert_eq!(eval_math_expr("-12.5 + 2.5"), Some(-10.0));
        assert!((eval_math_expr("1e-3 + 2e-4").unwrap() - 0.0012).abs() < 1e-15);
        assert!((eval_math_expr("2*pi").unwrap() - TAU).abs() < 1e-12);
        assert!((eval_math_expr("2π").unwrap() - TAU).abs() < 1e-12);
        assert_eq!(eval_math_expr("10 / 0"), None);
        assert_eq!(eval_math_expr("259-"), None);

        let plain = parse_unit_expr("259-10", 1.0, "rpm").unwrap();
        assert_eq!(plain.canonical_value, 249.0);
        assert_eq!(plain.explicit_unit, None);

        let kdeg_from_deg = parse_unit_expr("1.5 kdeg", 1.0, "deg").unwrap();
        assert_eq!(kdeg_from_deg.canonical_value, 1500.0);
        assert_eq!(kdeg_from_deg.explicit_unit, Some(("kdeg".into(), 1000.0)));

        let back_to_deg = parse_unit_expr("360*3 deg", 1000.0, "deg").unwrap();
        assert_eq!(back_to_deg.canonical_value, 1080.0);
        assert_eq!(back_to_deg.explicit_unit, Some(("deg".into(), 1.0)));

        let deg_in_rad = parse_unit_expr("180 deg", 1.0, "rad").unwrap();
        assert!((deg_in_rad.canonical_value - PI).abs() < 1e-12);
        assert_eq!(deg_in_rad.explicit_unit.as_ref().unwrap().0, "deg");

        let kdeg_in_rad = parse_unit_expr("0.18 kdeg", 1.0, "rad").unwrap();
        assert!((kdeg_in_rad.canonical_value - PI).abs() < 1e-12);
        assert_eq!(kdeg_in_rad.explicit_unit.as_ref().unwrap().0, "kdeg");

        let ms_in_s = parse_unit_expr("500 ms", 1.0, "s").unwrap();
        assert!((ms_in_s.canonical_value - 0.5).abs() < 1e-12);
        assert_eq!(ms_in_s.explicit_unit, Some(("ms".into(), 1e-3)));

        let bare_prefix = parse_unit_expr("2.5k", 1.0, "deg").unwrap();
        assert_eq!(bare_prefix.canonical_value, 2500.0);
        assert_eq!(bare_prefix.explicit_unit, None);

        let upper_deg = parse_unit_expr("180 DEG", 1.0, "rad").unwrap();
        assert!((upper_deg.canonical_value - PI).abs() < 1e-12);
        assert_eq!(upper_deg.explicit_unit.as_ref().unwrap().0, "deg");

        let upper_kdeg = parse_unit_expr("1.5 KDEG", 1.0, "deg").unwrap();
        assert_eq!(upper_kdeg.canonical_value, 1500.0);
        assert_eq!(upper_kdeg.explicit_unit, Some(("kdeg".into(), 1000.0)));

        let mixed_deg_s = parse_unit_expr("360 Deg/S", 1.0, "rpm").unwrap();
        assert!((mixed_deg_s.canonical_value - 60.0).abs() < 1e-12);
        assert_eq!(mixed_deg_s.explicit_unit.as_ref().unwrap().0, "deg/s");

        let upper_ms = parse_unit_expr("500 MS", 1.0, "s").unwrap();
        assert!((upper_ms.canonical_value - 0.5).abs() < 1e-12);
        assert_eq!(upper_ms.explicit_unit, Some(("ms".into(), 1e-3)));

        let upper_ma = parse_unit_expr("250 MA", 1.0, "A").unwrap();
        assert!((upper_ma.canonical_value - 0.25).abs() < 1e-12);
        assert_eq!(upper_ma.explicit_unit, Some(("mA".into(), 1e-3)));

        let lower_khz = parse_unit_expr("20 khz", 1.0, "Hz").unwrap();
        assert_eq!(lower_khz.canonical_value, 20_000.0);
        assert_eq!(lower_khz.explicit_unit, Some(("kHz".into(), 1e3)));
    }

    #[test]
    fn comma_grouped_numbers_parse_across_plain_math_and_unit_inputs() {
        assert_eq!(eval_math_expr("1,000"), Some(1000.0));
        assert_eq!(eval_math_expr("524,288"), Some(524_288.0));
        assert_eq!(eval_math_expr("-12,345.67"), Some(-12_345.67));
        assert_eq!(
            eval_math_expr("1\u{ff0c}000\u{ff0c}500.25"),
            Some(1_000_500.25)
        );
        assert_eq!(eval_math_expr("1_000_000"), Some(1_000_000.0));
        assert_eq!(eval_math_expr("(1,000 + 2,500) * 2"), Some(7000.0));
        assert_eq!(eval_math_expr("131,072 / 4"), Some(32_768.0));
        assert!((eval_math_expr("1,200.5e-3").unwrap() - 1.2005).abs() < 1e-12);

        let hz = parse_unit_expr("20,000 Hz", 1.0, "Hz").unwrap();
        assert_eq!(hz.canonical_value, 20_000.0);
        assert_eq!(hz.explicit_unit, Some(("Hz".into(), 1.0)));

        let rpm = parse_unit_expr("1,500 rpm", 1.0, "rpm").unwrap();
        assert_eq!(rpm.canonical_value, 1500.0);
        assert_eq!(rpm.explicit_unit, Some(("rpm".into(), 1.0)));

        let k_suffix = parse_unit_expr("1,200k", 1.0, "Hz").unwrap();
        assert_eq!(k_suffix.canonical_value, 1_200_000.0);

        for invalid in [",100", "100,", "1,,000", "1,.5", "1.,5", "100, Hz", "1e1,0"] {
            assert_eq!(eval_math_expr(invalid), None, "{invalid}");
            assert_eq!(parse_unit_expr(invalid, 1.0, "Hz"), None, "{invalid}");
        }
    }

    #[test]
    fn invalid_input_explanations_pinpoint_separator_unit_zero_div_and_syntax() {
        assert_eq!(
            explain_unit_input_error("   ", "Hz"),
            ("输入格式无效", "请输入有效的数值".into())
        );
        let (t_sep, d_sep) = explain_unit_input_error("1,000,", "Hz");
        assert_eq!(t_sep, "输入格式无效");
        assert!(d_sep.contains("分隔符位置有误"), "{d_sep}");

        let (t_div, d_div) = explain_unit_input_error("10 / 0 Hz", "Hz");
        assert_eq!(t_div, "输入格式无效");
        assert_eq!(d_div, "算式除数不能为 0");

        let (t_unit, d_unit) = explain_unit_input_error("100 rpm", "Hz");
        assert_eq!(t_unit, "单位不匹配");
        assert!(d_unit.contains("rpm") && d_unit.contains("Hz"), "{d_unit}");

        let (t_nounit, d_nounit) = explain_unit_input_error("10 Hz", "");
        assert_eq!(t_nounit, "输入格式无效");
        assert!(d_nounit.contains("当前参数无单位"), "{d_nounit}");

        let (t_exp, d_exp) = explain_unit_input_error("1e+", "Hz");
        assert_eq!(t_exp, "输入格式无效");
        assert!(d_exp.contains("不是有效的数值或算式"), "{d_exp}");

        let (t_gain, d_gain) = explain_raw_number_error("2k");
        assert_eq!(t_gain, "输入格式无效");
        assert!(d_gain.contains("不支持单位后缀"), "{d_gain}");
    }
}
