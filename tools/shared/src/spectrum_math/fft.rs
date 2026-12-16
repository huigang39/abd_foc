//! In-place radix-2 FFT shared by RTStudio, RTScope and batch analysis.
use std::sync::OnceLock;

type Rotation = [f64; 2];

// One table per stage, shared across windows, channels and FFT sizes.
// Cap at the largest UI window (256 KiB in total). For longer CLI recordings,
// stream the remaining rotations without allocating a table per recording.
const CACHED_STAGES: usize = super::FFT_SIZES[super::FFT_SIZES.len() - 1].ilog2() as usize;
static ROTATIONS: [OnceLock<Vec<Rotation>>; CACHED_STAGES] =
    [const { OnceLock::new() }; CACHED_STAGES];

fn rotations(len: usize) -> impl Iterator<Item = Rotation> {
    let angle = -std::f64::consts::TAU / len as f64;
    let (cos, sin) = (angle.cos(), angle.sin());
    let mut current = [1., 0.];
    std::iter::from_fn(move || {
        let [re, im] = current;
        current = [re * cos - im * sin, re * sin + im * cos];
        Some([re, im])
    })
    .take(len / 2)
}

fn butterflies(re: &mut [f64], im: &mut [f64], weights: impl Iterator<Item = Rotation>) {
    let (left_re, right_re) = re.split_at_mut(re.len() / 2);
    let (left_im, right_im) = im.split_at_mut(im.len() / 2);
    let left = left_re.iter_mut().zip(left_im);
    let right = right_re.iter_mut().zip(right_im);
    for (((ar, ai), (br, bi)), [wr, wi]) in left.zip(right).zip(weights) {
        let vr = *br * wr - *bi * wi;
        let vi = *br * wi + *bi * wr;
        *br = *ar - vr;
        *bi = *ai - vi;
        *ar += vr;
        *ai += vi;
    }
}

pub fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n != im.len() || n <= 1 || !n.is_power_of_two() {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    for stage in 0..n.ilog2() as usize {
        let len = 2 << stage;
        let table = ROTATIONS
            .get(stage)
            .map(|slot| slot.get_or_init(|| rotations(len).collect()));
        for (real, imaginary) in re.chunks_exact_mut(len).zip(im.chunks_exact_mut(len)) {
            match table {
                Some(weights) => butterflies(real, imaginary, weights.iter().copied()),
                None => butterflies(real, imaginary, rotations(len)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn complex_input_matches_direct_dft() {
        let signal: Vec<_> = (0..64).map(|i| (i as f64 * 0.37).sin_cos()).collect();
        let (mut re, mut im): (Vec<_>, Vec<_>) = signal.iter().copied().unzip();
        transform(&mut re, &mut im);
        for k in 0..signal.len() {
            let mut expected = [0., 0.];
            for (i, &(x, y)) in signal.iter().enumerate() {
                let (sin, cos) = (-TAU * (k * i) as f64 / signal.len() as f64).sin_cos();
                expected[0] += x * cos - y * sin;
                expected[1] += x * sin + y * cos;
            }
            assert!((expected[0] - re[k]).abs() < 1e-10);
            assert!((expected[1] - im[k]).abs() < 1e-10);
        }
    }

    #[test]
    fn batch_transform_beyond_the_cached_sizes_preserves_phase() {
        let size = 2 << CACHED_STAGES;
        let mut re = vec![0.; size];
        let mut im = vec![0.; size];
        re[1] = 1.;
        transform(&mut re, &mut im);
        for k in 0..size {
            let (sin, cos) = (-TAU * k as f64 / size as f64).sin_cos();
            assert!((re[k] - cos).abs() < 1e-10);
            assert!((im[k] - sin).abs() < 1e-10);
        }
    }
}
