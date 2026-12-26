pub(super) fn format_count(value: impl Into<u64>) -> String {
    let value = value.into();
    if value < 1_000 {
        return value.to_string();
    }
    for (scale, unit) in [
        (1_000.0, "K"),
        (1_000_000.0, "M"),
        (1_000_000_000.0, "G"),
        (1_000_000_000_000.0, "T"),
    ] {
        let scaled = (value as f64 / scale * 100.0).round() / 100.0;
        if scaled < 1_000.0 {
            let text = format!("{scaled:.2}");
            return format!(
                "{} {unit}",
                text.trim_end_matches('0').trim_end_matches('.')
            );
        }
    }
    value.to_string()
}

pub(super) fn format_interval_us(value: u32) -> String {
    if value < 1_000 {
        return format!("{value} μs");
    }
    let (scale, unit) = if value < 1_000_000 {
        (1_000.0, "ms")
    } else {
        (1_000_000.0, "s")
    };
    let text = format!("{:.3}", f64::from(value) / scale);
    format!(
        "{} {unit}",
        text.trim_end_matches('0').trim_end_matches('.')
    )
}
