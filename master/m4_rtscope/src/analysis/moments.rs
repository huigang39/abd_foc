#[derive(Default)]
pub(crate) struct Moments {
    pub(crate) count: usize,
    mean_acc: f64,
    rms_scale: f64,
    rms_sum_sq: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    pub(crate) latest: f64,
}

impl Moments {
    fn add(&mut self, y: f64) {
        if self.count == 0 {
            self.min = y;
            self.max = y;
        } else {
            self.min = self.min.min(y);
            self.max = self.max.max(y);
        }
        self.latest = y;
        self.count += 1;
        self.mean_acc += (y - self.mean_acc) / self.count as f64;
        let ay = y.abs();
        if ay > 0.0 {
            if ay > self.rms_scale {
                let ratio = self.rms_scale / ay;
                self.rms_sum_sq = self.rms_sum_sq * ratio * ratio + 1.0;
                self.rms_scale = ay;
            } else {
                let ratio = ay / self.rms_scale;
                self.rms_sum_sq += ratio * ratio;
            }
        }
    }

    pub(crate) fn mean(&self) -> f64 {
        if self.count == 0 {
            f64::NAN
        } else {
            self.mean_acc
        }
    }

    pub(crate) fn rms(&self) -> f64 {
        if self.count == 0 {
            f64::NAN
        } else if self.rms_scale == 0.0 {
            0.0
        } else {
            self.rms_scale * (self.rms_sum_sq / self.count as f64).sqrt()
        }
    }
}

pub(crate) fn summarize<'a>(
    rows: impl Iterator<Item = &'a Vec<f64>>,
    columns: &[usize],
) -> Vec<Moments> {
    let mut moments: Vec<Moments> = columns.iter().map(|_| Moments::default()).collect();
    for row in rows {
        for (&col, stats) in columns.iter().zip(&mut moments) {
            if let Some(&value) = row.get(col + 1)
                && value.is_finite()
            {
                stats.add(value);
            }
        }
    }
    moments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forty_channels_share_one_pass_over_the_window() {
        let rows = vec![vec![1.; 41]; 2048];
        let mut reads = 0;
        let stats = summarize(
            rows.iter().inspect(|_| reads += 1),
            &(0..40).collect::<Vec<_>>(),
        );
        assert_eq!(reads, 2048);
        assert_eq!(stats.len(), 40);
        assert!(stats.iter().all(|s| s.count == 2048
            && (s.mean() - 1.0).abs() < 1e-12
            && (s.rms() - 1.0).abs() < 1e-12));
    }
}
