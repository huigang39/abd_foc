pub(super) fn fit(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for value in values.filter(|v| v.is_finite()) {
        low = low.min(value);
        high = high.max(value);
    }
    if !low.is_finite() {
        return None;
    }
    let margin = if high - low > (low.abs() + high.abs()).max(1.0) * 1e-12 {
        (high - low) * 0.1
    } else if low != 0.0 {
        low.abs() * 0.1
    } else {
        0.5
    };
    Some((low - margin, high + margin))
}

pub(super) fn stable_fit(current: (f64, f64), target: (f64, f64), force: bool) -> (f64, f64) {
    if force || target.1 - target.0 < (current.1 - current.0) * 0.5 {
        target
    } else {
        (current.0.min(target.0), current.1.max(target.1))
    }
}

pub(super) fn amplitude_fit(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let maximum = values.filter(|v| v.is_finite() && *v >= 0.0).reduce(f64::max)?;
    Some((0.0, if maximum > 0.0 { maximum * 1.1 } else { 1.0 }))
}

pub(super) fn nonnegative_range(range: (f64, f64)) -> (f64, f64) {
    if !range.0.is_finite() || !range.1.is_finite() {
        return (0.0, 1.0);
    }
    let span = (range.1 - range.0).max(1e-12);
    let low = range.0.max(0.0);
    (low, low + span)
}


