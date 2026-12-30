use serde_json::Value;

pub const SCHEMA_V1: &str = "actuator-project/v1";

pub fn is_v1(doc: &Value) -> bool {
    doc["schema"] == SCHEMA_V1
        && doc["schemaVersion"] == 1
        && doc["board"].is_object()
        && doc["actuator"].is_object()
        && doc["firmware"].is_object()
}

fn interpolate_torque_branch(points: &[(f32, f32)], value: f32) -> f32 {
    let positive = value > 0.0;
    let end = if positive { points.len() - 1 } else { 0 };
    if value.abs() >= points[end].0.abs() {
        return points[end].1;
    }
    let mut lower = 0usize;
    let mut upper = points.len();
    while lower < upper {
        let mid = lower + (upper - lower) / 2;
        if points[mid].0 < value {
            lower = mid + 1;
        } else {
            upper = mid;
        }
    }
    if lower < points.len() && points[lower].0 == value {
        return points[lower].1;
    }
    let outer = if positive { lower } else { lower - 1 };
    let mut inner_x = 0.0f32;
    let mut inner_y = 0.0f32;
    if (positive && lower > 0 && points[lower - 1].0 > 0.0)
        || (!positive && lower < points.len() && points[lower].0 < 0.0)
    {
        let inner = if positive { lower - 1 } else { lower };
        inner_x = points[inner].0;
        inner_y = points[inner].1;
    }
    let span = points[outer].0 - inner_x;
    if span == 0.0 {
        return f32::NAN;
    }
    let weight = (value - inner_x) / span;
    inner_y + weight * (points[outer].1 - inner_y)
}

fn interpolate_torque(points: &[(f32, f32)], value: f32) -> f32 {
    if value == 0.0 {
        return 0.0;
    }
    let count = points.len();
    if count == 1 || (count == 2 && (points[0].0 == 0.0 || points[1].0 == 0.0)) {
        let single = usize::from(points[0].0 == 0.0);
        if points[single].0 == 0.0 {
            return f32::NAN;
        }
        return value * (points[single].1 / points[single].0);
    }
    let mirror = (value < 0.0 && points[0].0 >= 0.0) || (value > 0.0 && points[count - 1].0 <= 0.0);
    if mirror {
        -interpolate_torque_branch(points, -value)
    } else {
        interpolate_torque_branch(points, value)
    }
}

pub fn current_to_torque_nm(points: &[(f32, f32)], current_a: f32) -> Option<f32> {
    if !current_a.is_finite() || points.is_empty() || points.len() > 32 {
        return None;
    }
    let torque = interpolate_torque(points, current_a);
    torque.is_finite().then_some(torque)
}

pub fn torque_to_current_a(
    points: &[(f32, f32)],
    torque_nm: f32,
    limit_a: Option<f32>,
) -> Option<f32> {
    if !torque_nm.is_finite() || points.is_empty() || points.len() > 32 {
        return None;
    }
    let mut inverse = [(0.0f32, 0.0f32); 32];
    for (dst, &(curr, trq)) in inverse.iter_mut().zip(points.iter()) {
        *dst = (trq, curr);
    }
    let mut current = interpolate_torque(&inverse[..points.len()], torque_nm);
    if !current.is_finite() {
        return None;
    }
    if let Some(lim) = limit_a.filter(|v| v.is_finite() && *v > 0.0) {
        current = current.clamp(-lim, lim);
    }
    Some(current)
}

pub fn torque_effort_limits(points: &[(f32, f32)], limit_a: f32) -> Option<(f32, f32)> {
    if !limit_a.is_finite() || limit_a <= 0.0 || points.len() > 32 {
        return None;
    }
    let (low, high) = if points.is_empty() {
        (-limit_a, limit_a)
    } else {
        (
            interpolate_torque(points, -limit_a),
            interpolate_torque(points, limit_a),
        )
    };
    (low.is_finite() && high.is_finite() && low < 0.0 && high > 0.0).then_some((low, high))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torque_effort_limits_match_firmware_piecewise_interpolation() {
        assert_eq!(torque_effort_limits(&[], 10.0), Some((-10.0, 10.0)));
        assert_eq!(
            torque_effort_limits(&[(1.0, 2.5)], 10.0),
            Some((-25.0, 25.0))
        );
        assert_eq!(
            torque_effort_limits(&[(5.0, 10.0), (10.0, 18.0)], 15.0),
            Some((-18.0, 18.0))
        );
        let curve = [(0.0, 0.0), (5.0, 10.0), (10.0, 18.0)];
        let trq = current_to_torque_nm(&curve, -7.5).unwrap();
        assert!((trq - -14.0).abs() < 1e-5);
        let iq = torque_to_current_a(&curve, -14.0, Some(12.0)).unwrap();
        assert!((iq - -7.5).abs() < 1e-5);
    }
}
