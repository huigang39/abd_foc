pub(super) fn fundamental(u_val: f64, phase: f64) -> [f32; 3] {
    const N_CARRIER_PER_FUND: f64 = 7.5;
    const MOD_INDEX: f64 = 0.82;
    let theta = (u_val / N_CARRIER_PER_FUND) * std::f64::consts::TAU + phase;
    let vu = 0.5 * MOD_INDEX * theta.cos();
    let vv = 0.5 * MOD_INDEX * (theta - 2.0 * std::f64::consts::FRAC_PI_3).cos();
    let vw = 0.5 * MOD_INDEX * (theta + 2.0 * std::f64::consts::FRAC_PI_3).cos();
    let vmax = vu.max(vv).max(vw);
    let vmin = vu.min(vv).min(vw);
    let voff = -0.5 * (vmax + vmin);
    let gain = 2.0 / 3.0_f64.sqrt();
    [
        (0.5 + gain * (vu + voff)).clamp(0.08, 0.92) as f32,
        (0.5 + gain * (vv + voff)).clamp(0.08, 0.92) as f32,
        (0.5 + gain * (vw + voff)).clamp(0.08, 0.92) as f32,
    ]
}

fn duty(cycle: i32, div: u32, phase: f64) -> [f32; 3] {
    let start = cycle.div_euclid(div as i32) * (div as i32);
    fundamental(f64::from(start) + 0.5 * f64::from(div), phase)
}

// Each of the three PWM tracks, carrier labels and ADC arrows read the
// same duty triplet. Compute once per control interval, plus one for the
// next duty update at the right edge of the viewport.
pub(super) fn duty_lookup(start: i32, end: i32, div: u32, phase: f64) -> impl Fn(i32) -> [f32; 3] {
    let first = start.div_euclid(div as i32);
    let last = end.div_euclid(div as i32) + 1;
    let values: Vec<_> = (first..=last)
        .map(|interval| duty(interval * div as i32, div, phase))
        .collect();
    move |cycle| {
        let index = cycle.div_euclid(div as i32) - first;
        values[index as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_duty_matches_direct_calculation_for_visible_and_next_intervals() {
        for div in [1, 2, 5, 8, 16, 20, 65_536] {
            let lookup = duty_lookup(-13, 14, div, 0.35);
            for cycle in (-13..=14).chain([14 + div as i32]) {
                assert_eq!(lookup(cycle), duty(cycle, div, 0.35));
            }
        }
    }

    #[test]
    fn hold_duty_across_each_divided_carrier_period() {
        for div in (1..=8u32).chain([10, 16, 20]) {
            for n in -3..=3 {
                let start = n * div as i32;
                let sample = duty(start, div, 0.15);
                assert!(sample.iter().all(|v| (0.08..=0.92).contains(v)));
                for step in 0..div as i32 {
                    assert_eq!(duty(start + step, div, 0.15), sample);
                }
            }
        }
    }
}
