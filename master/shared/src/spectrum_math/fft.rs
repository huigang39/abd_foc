use std::sync::OnceLock;

type Rotation = [f64; 2];

const CACHED_STAGES: usize = 20;
static ROTATIONS: [OnceLock<Box<[Rotation]>>; CACHED_STAGES] =
    [const { OnceLock::new() }; CACHED_STAGES];
static BITREV_SWAPS: [OnceLock<Box<[(u32, u32)]>>; CACHED_STAGES] =
    [const { OnceLock::new() }; CACHED_STAGES];

fn build_rotations(len: usize) -> Box<[Rotation]> {
    let half = len / 2;
    let scale = -std::f64::consts::TAU / len as f64;
    (0..half)
        .map(|k| {
            let (sin, cos) = (scale * k as f64).sin_cos();
            [cos, sin]
        })
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

pub(super) fn stage_rotations(stage: usize) -> Option<&'static [Rotation]> {
    let len = 2usize.checked_shl(stage as u32)?;
    ROTATIONS
        .get(stage)
        .map(|slot| slot.get_or_init(|| build_rotations(len)).as_ref())
}

fn bitrev_swaps(n: usize) -> Option<&'static [(u32, u32)]> {
    if !n.is_power_of_two() || n <= 1 {
        return None;
    }
    let idx = (n.ilog2() as usize).checked_sub(1)?;
    BITREV_SWAPS.get(idx).map(|slot| {
        slot.get_or_init(|| {
            let mut swaps = Vec::with_capacity(n / 2);
            let mut j = 0usize;
            for i in 1..n {
                let mut bit = n >> 1;
                while (j & bit) != 0 {
                    j ^= bit;
                    bit >>= 1;
                }
                j ^= bit;
                if i < j {
                    swaps.push((i as u32, j as u32));
                }
            }
            swaps.into_boxed_slice()
        })
        .as_ref()
    })
}

#[inline]
fn butterflies_slice(re: &mut [f64], im: &mut [f64], weights: &[Rotation]) {
    let half = re.len() / 2;
    let (left_re, right_re) = re.split_at_mut(half);
    let (left_im, right_im) = im.split_at_mut(half);
    for k in 0..half {
        let [wr, wi] = weights[k];
        let br = right_re[k];
        let bi = right_im[k];
        let vr = br * wr - bi * wi;
        let vi = br * wi + bi * wr;
        let ar = left_re[k];
        let ai = left_im[k];
        right_re[k] = ar - vr;
        right_im[k] = ai - vi;
        left_re[k] = ar + vr;
        left_im[k] = ai + vi;
    }
}

pub fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n != im.len() || n <= 1 || !n.is_power_of_two() {
        return;
    }
    if let Some(swaps) = bitrev_swaps(n) {
        for &(i, j) in swaps {
            re.swap(i as usize, j as usize);
            im.swap(i as usize, j as usize);
        }
    } else {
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
    }

    let stages = n.ilog2() as usize;
    for (r, ii) in re.chunks_exact_mut(2).zip(im.chunks_exact_mut(2)) {
        let (ar, br) = (r[0], r[1]);
        let (ai, bi) = (ii[0], ii[1]);
        r[0] = ar + br;
        r[1] = ar - br;
        ii[0] = ai + bi;
        ii[1] = ai - bi;
    }
    if stages == 1 {
        return;
    }

    for (r, ii) in re.chunks_exact_mut(4).zip(im.chunks_exact_mut(4)) {
        let (ar0, br0) = (r[0], r[2]);
        let (ai0, bi0) = (ii[0], ii[2]);
        r[0] = ar0 + br0;
        r[2] = ar0 - br0;
        ii[0] = ai0 + bi0;
        ii[2] = ai0 - bi0;

        let (ar1, br1) = (r[1], r[3]);
        let (ai1, bi1) = (ii[1], ii[3]);
        let vr1 = bi1;
        let vi1 = -br1;
        r[1] = ar1 + vr1;
        r[3] = ar1 - vr1;
        ii[1] = ai1 + vi1;
        ii[3] = ai1 - vi1;
    }

    for stage in 2..stages {
        let len = 2 << stage;
        if let Some(weights) = stage_rotations(stage) {
            for (real, imaginary) in re.chunks_exact_mut(len).zip(im.chunks_exact_mut(len)) {
                butterflies_slice(real, imaginary, weights);
            }
        } else {
            let owned = build_rotations(len);
            for (real, imaginary) in re.chunks_exact_mut(len).zip(im.chunks_exact_mut(len)) {
                butterflies_slice(real, imaginary, &owned);
            }
        }
    }
}

pub fn accumulate_real_power(
    real_input: &[f64],
    scratch_re: &mut [f64],
    scratch_im: &mut [f64],
    power_bins: &mut [[f64; 2]],
) {
    let n = real_input.len();
    let half = n / 2;
    if n < 4
        || !n.is_power_of_two()
        || scratch_re.len() != half
        || scratch_im.len() != half
        || power_bins.len() < half + 1
    {
        return;
    }
    for m in 0..half {
        scratch_re[m] = real_input[2 * m];
        scratch_im[m] = real_input[2 * m + 1];
    }
    transform(scratch_re, scratch_im);

    let nyq = scratch_re[0] - scratch_im[0];
    power_bins[half][1] += nyq * nyq;

    let stage = (n.ilog2() as usize) - 1;
    let owned;
    let twiddles: &[Rotation] = match stage_rotations(stage) {
        Some(t) => t,
        None => {
            owned = build_rotations(n);
            &owned
        }
    };

    let quarter = half / 2;
    for k in 1..quarter {
        let mk = half - k;
        let (ar, ai) = (scratch_re[k], scratch_im[k]);
        let (br, bi) = (scratch_re[mk], scratch_im[mk]);
        let er = 0.5 * (ar + br);
        let ei = 0.5 * (ai - bi);
        let or_ = 0.5 * (ai + bi);
        let oi = 0.5 * (br - ar);
        let [wr, wi] = twiddles[k];
        let tr = wr * or_ - wi * oi;
        let ti = wr * oi + wi * or_;

        let xk_r = er + tr;
        let xk_i = ei + ti;
        power_bins[k][1] += xk_r * xk_r + xk_i * xk_i;

        let xmk_r = er - tr;
        let xmk_i = ti - ei;
        power_bins[mk][1] += xmk_r * xmk_r + xmk_i * xmk_i;
    }
    if quarter > 0 {
        let qr = scratch_re[quarter];
        let qi = -scratch_im[quarter];
        power_bins[quarter][1] += qr * qr + qi * qi;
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
    fn real_power_accumulator_matches_full_complex_fft() {
        for n in [16usize, 64, 512, 2048] {
            let real: Vec<f64> = (0..n)
                .map(|i| (i as f64 * 0.213).sin() + 0.4 * (i as f64 * 0.77).cos())
                .collect();
            let mut full_re = real.clone();
            let mut full_im = vec![0.0; n];
            transform(&mut full_re, &mut full_im);

            let mut scratch_re = vec![0.0; n / 2];
            let mut scratch_im = vec![0.0; n / 2];
            let mut bins = vec![[0.0, 0.0]; n / 2 + 1];
            accumulate_real_power(&real, &mut scratch_re, &mut scratch_im, &mut bins);

            for k in 1..=n / 2 {
                let expected = full_re[k] * full_re[k] + full_im[k] * full_im[k];
                assert!(
                    (bins[k][1] - expected).abs() < 1e-8,
                    "n={n} k={k}: got {} expected {}",
                    bins[k][1],
                    expected
                );
            }
        }
    }
}
