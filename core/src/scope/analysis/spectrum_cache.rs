use crate::scope::{Signal, Spectrum};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewKey {
    generation: u64,
    range: [u64; 2],
    scale: u64,
    budget: usize,
}

struct SpectrumView {
    key: ViewKey,
    points: Vec<[f64; 2]>,
}

#[derive(Default)]
pub struct SpectrumCache {
    views: HashMap<Signal, SpectrumView>,
    extents: HashMap<Signal, (u64, Option<f64>)>,
}

impl SpectrumCache {
    pub fn clear(&mut self) {
        self.views.clear();
        self.extents.clear();
    }

    pub fn retain(&mut self, signals: &[Signal]) {
        self.views.retain(|signal, _| signals.contains(signal));
        self.extents.retain(|signal, _| signals.contains(signal));
    }

    pub fn extent(&mut self, generation: u64, signal: &Signal, spectrum: &Spectrum) -> Option<f64> {
        if let Some(&(cached, extent)) = self.extents.get(signal)
            && cached == generation
        {
            return extent;
        }
        let extent = spectral_extent(spectrum);
        self.extents.insert(signal.clone(), (generation, extent));
        extent
    }

    pub fn prepare(
        &mut self,
        generation: u64,
        signal: &Signal,
        spectrum: &Spectrum,
        range: (f64, f64),
        scale: f64,
        budget: usize,
    ) -> bool {
        let key = ViewKey {
            generation,
            range: [range.0.to_bits(), range.1.to_bits()],
            scale: scale.to_bits(),
            budget,
        };
        if self.views.get(signal).is_some_and(|view| view.key == key) {
            return false;
        }
        self.views.insert(
            signal.clone(),
            SpectrumView {
                key,
                points: spectral_points(spectrum, range, scale, budget),
            },
        );
        true
    }

    pub fn points(&self, signal: &Signal) -> &[[f64; 2]] {
        self.views.get(signal).map_or(&[], |view| &view.points)
    }
}

pub fn spectral_extent(spectrum: &Spectrum) -> Option<f64> {
    let bins = || spectrum.freqs.iter().zip(&spectrum.mags).skip(1)
        .filter(|(f, m)| f.is_finite() && **f > 0.0 && m.is_finite() && **m >= 0.0);
    let peak = bins().map(|(_, m)| *m).reduce(f64::max)?;
    let first = bins().next()?.0;
    let last = bins().next_back()?.0;
    let significant = bins().filter(|(_, m)| **m > peak * 0.01)
        .map(|(f, _)| *f).reduce(f64::max).unwrap_or(*first);
    let extent = (significant * 1.15).max(first * 8.0).min(*last);
    let scale = 10.0_f64.powf(extent.log10().floor());
    let rounded = [1.0, 1.5, 2.0, 3.0, 5.0, 7.5, 10.0].into_iter()
        .map(|factor| factor * scale).find(|value| *value >= extent).unwrap_or(extent);
    Some(rounded.min(*last))
}

pub fn spectral_points(
    spectrum: &Spectrum,
    range: (f64, f64),
    scale: f64,
    budget: usize,
) -> Vec<[f64; 2]> {
    let start = spectrum.freqs.partition_point(|f| *f < range.0).max(1);
    let end = spectrum
        .freqs
        .partition_point(|f| *f <= range.1)
        .min(spectrum.mags.len());
    if end <= start {
        return Vec::new();
    }
    let stride = (end - start).div_ceil(budget.max(1));
    let mut points = Vec::with_capacity((end - start).div_ceil(stride) + 1);
    for chunk in (start..end).step_by(stride) {
        let stop = (chunk + stride).min(end);
        if let Some(index) = (chunk..stop)
            .filter(|&i| spectrum.mags[i].is_finite())
            .max_by(|&a, &b| spectrum.mags[a].total_cmp(&spectrum.mags[b]))
        {
            points.push([spectrum.freqs[index], spectrum.mags[index] * scale]);
        }
    }
    if spectrum.mags[end - 1].is_finite()
        && points
            .last()
            .is_some_and(|p| p[0] != spectrum.freqs[end - 1])
    {
        points.push([spectrum.freqs[end - 1], spectrum.mags[end - 1] * scale]);
    }
    points
}


