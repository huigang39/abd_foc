pub fn decimate_minmax(points: &[[f64; 2]], max_buckets: usize) -> Vec<[f64; 2]> {
    envelope(points.iter().copied(), points.len(), max_buckets)
}

fn envelope(
    mut points: impl Iterator<Item = [f64; 2]>,
    count: usize,
    buckets: usize,
) -> Vec<[f64; 2]> {
    if buckets == 0 || count <= buckets.saturating_mul(2) {
        return points.collect();
    }
    let width = count.div_ceil(buckets);
    let mut output = Vec::with_capacity(buckets * 2);
    while let Some(first) = points.next() {
        let (mut min, mut max) = (first, first);
        let (mut lo, mut hi) = (0, 0);
        for (i, point) in points.by_ref().take(width - 1).enumerate() {
            if point[1].is_finite() {
                if !min[1].is_finite() || point[1] < min[1] {
                    min = point;
                    lo = i + 1;
                }
                if !max[1].is_finite() || point[1] > max[1] {
                    max = point;
                    hi = i + 1;
                }
            }
        }
        if !min[1].is_finite() {
            continue;
        }
        if lo > hi {
            output.push(max);
            output.push(min);
        } else {
            output.push(min);
            if lo != hi {
                output.push(max);
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minmax_keeps_peak_order_and_only_allocates_the_viewport() {
        let v = envelope(
            (0..50_000).map(|i| {
                [
                    i as f64,
                    match i {
                        51 => 5.,
                        121 => -7.,
                        _ => 0.,
                    },
                ]
            }),
            50_000,
            44,
        );
        assert_eq!(v[..2], [[51., 5.], [121., -7.]]);
        assert!(v.windows(2).all(|w| w[1][0] > w[0][0]));
        assert!(v.capacity() <= 88);
        assert_eq!(decimate_minmax(&v, usize::MAX), v);
    }
}
