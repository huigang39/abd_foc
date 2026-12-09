mod session;
pub(crate) use session::ScopeSession;
pub(crate) use session::available_scope_signals;

use abd_core::Sample;
use abd_core::scope::{Signal, Spectrum};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

type SpectrumKey = (u64, u64, u64, u64, Vec<Signal>);
type SpectrumResult = (u64, SpectrumKey, Vec<(Signal, Spectrum)>);

struct SpectrumCapture {
    epoch: u64,
    key: SpectrumKey,
    samples: VecDeque<Sample>,
}

const SPECTRUM_CAPTURE_BATCH: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct PlotAxes {
    pub x: (f64, f64),
    pub y: (f64, f64),
    pub manual_x: bool,
    pub manual_y: bool,
    pub fit_y: bool,
}

impl Default for PlotAxes {
    fn default() -> Self {
        Self {
            x: (0.0, 1.0),
            y: (-0.5, 0.5),
            manual_x: false,
            manual_y: false,
            fit_y: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatisticsDock {
    #[default]
    Floating,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeDomain {
    Time,
    Frequency,
    Split,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeMode {
    Follow,
    All,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeAxis {
    #[default]
    Relative,
    Absolute,
}

pub fn absolute_time(origin: f64, seconds: f64, format: &str) -> String {
    let seconds = origin + seconds;
    if !seconds.is_finite() || seconds.abs() > 8e12 {
        return "—".into();
    }
    chrono::DateTime::from_timestamp(seconds.floor() as i64, 0)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format(format)
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}



pub struct ScopeView {
    pub panel_names: HashMap<u64, String>,
    pub saved_panel_names: std::collections::BTreeMap<String, String>,
    pub editing_panel_name: Option<(u64, String)>,
    pub readout_mean: abd_core::scope::ReadoutMean,
    pub readout_history_mean: abd_core::scope::ReadoutMean,
    pub frozen_readout: Option<abd_core::scope::ReadoutSnapshot>,
    pub readout_snapshot_mean: abd_core::scope::ReadoutMean,







    pub envelopes: abd_core::scope::analysis::EnvelopeCache,
    pub history_envelopes: abd_core::scope::analysis::EnvelopeCache,
    pub frozen_envelopes: abd_core::scope::analysis::EnvelopeCache,
    pub overview_envelopes: abd_core::scope::analysis::EnvelopeCache,
    pub readout_envelopes: abd_core::scope::analysis::EnvelopeCache,
    pub frozen_readout_envelopes: abd_core::scope::analysis::EnvelopeCache,
    frequency_cache: abd_core::scope::analysis::SpectrumCache,
    frequency_generation: u64,
    pub styles: abd_core::scope::Styles,
    pub style_error: Option<String>,
    pub units: abd_core::units::DisplayUnits,
    pub position_single_turn: bool,
    pub readout_commands: bool,
    pub domain: ScopeDomain,
    pub mode: ScopeMode,
    pub window_seconds: f64,
    pub time_axis: TimeAxis,
    pub time_origin_unix_s: Option<f64>,
    pub history_bounds: Option<(f64, f64)>,
    pub drop_targets: Vec<(u64, crate::gui::Rect)>,
    pub decimated: bool,
    pub disk_statistics: HashMap<Signal, abd_core::scope::Statistics>,
    pub statistics: bool,
    pub statistics_dock: StatisticsDock,
    pub statistics_pos: Option<(f32, f32)>,
    pub statistics_drag: Option<(f32, f32)>,
    pub auto_y: bool,
    pub fullscreen: bool,
    pub grid: bool,
    pub cursor: bool,
    pub minimap: bool,
    pub box_zoom: bool,
    pub hidden: HashSet<String>,
    pub axes: HashMap<String, PlotAxes>,
    pub range: Option<(f64, f64)>,
    pub epoch: u64,
    pub fft_points: usize,
    pub fft_available: usize,
    pub spectra: Vec<(Signal, Spectrum)>,
    spectrum_key: Option<SpectrumKey>,
    spectrum_pending: Option<Receiver<SpectrumResult>>,
    spectrum_capture: Option<SpectrumCapture>,
    last_analysis: Option<Instant>,
}

impl Default for ScopeView {
    fn default() -> Self {
        Self {
            panel_names: HashMap::new(),
            saved_panel_names: crate::store::load_scope_panel_names(),
            editing_panel_name: None,
            readout_mean: Default::default(),
            readout_history_mean: Default::default(),
            frozen_readout: None,
            readout_snapshot_mean: Default::default(),







            envelopes: Default::default(),
            history_envelopes: Default::default(),
            frozen_envelopes: Default::default(),
            overview_envelopes: Default::default(),
            readout_envelopes: Default::default(),
            frozen_readout_envelopes: Default::default(),
            frequency_cache: Default::default(),
            frequency_generation: 0,
            styles: crate::store::load_scope_styles(),
            style_error: None,
            units: Default::default(),
            position_single_turn: crate::store::load_position_single_turn(),
            readout_commands: false,
            domain: ScopeDomain::Time,
            mode: ScopeMode::Follow,
            window_seconds: 10.0,
            time_axis: TimeAxis::Relative,
            time_origin_unix_s: None,
            history_bounds: None,
            drop_targets: Vec::new(),
            decimated: false,
            disk_statistics: HashMap::new(),
            statistics: false,
            statistics_dock: StatisticsDock::default(),
            statistics_pos: None,
            statistics_drag: None,
            auto_y: true,
            fullscreen: false,
            grid: true,
            cursor: true,
            minimap: true,
            box_zoom: false,
            hidden: HashSet::new(),
            axes: HashMap::new(),
            range: None,
            epoch: 0,
            fft_points: abd_core::scope::DEFAULT_FFT_POINTS,
            fft_available: 0,
            spectra: Vec::new(),
            spectrum_key: None,
            spectrum_pending: None,
            spectrum_capture: None,
            last_analysis: None,
        }
    }
}

impl ScopeView {
    fn replace_spectra(&mut self, spectra: Vec<(Signal, Spectrum)>) {
        self.frequency_generation = self.frequency_generation.wrapping_add(1);
        if spectra.is_empty() || self.frequency_generation == 0 {
            self.frequency_cache.clear();
        }
        Self::retire_spectra(std::mem::replace(&mut self.spectra, spectra));
    }

    pub fn retain_frequency_points(&mut self, signals: &[Signal]) {
        self.frequency_cache.retain(signals);
    }

    pub fn prepare_frequency_points(
        &mut self,
        signals: &[Signal],
        range: (f64, f64),
        budget: usize,
    ) {
        for (signal, spectrum) in &self.spectra {
            if signals.contains(signal) && !self.hidden.contains(&signal.style_key()) {
                self.frequency_cache.prepare(
                    self.frequency_generation,
                    signal,
                    spectrum,
                    range,
                    signal.display_scale(self.units),
                    budget,
                );
            }
        }
    }

    pub fn frequency_points(&self, signal: &Signal) -> &[[f64; 2]] {
        self.frequency_cache.points(signal)
    }

    pub fn frequency_extent(&mut self, signals: &[Signal]) -> Option<f64> {
        self.spectra.iter()
            .filter(|(signal, _)| signals.contains(signal) && !self.hidden.contains(&signal.style_key()))
            .filter_map(|(signal, spectrum)| self.frequency_cache.extent(self.frequency_generation, signal, spectrum))
            .reduce(f64::max)
    }

    fn retire_spectra(spectra: Vec<(Signal, Spectrum)>) {
        if spectra
            .iter()
            .map(|(_, spectrum)| spectrum.mags.len())
            .sum::<usize>()
            > 8192
        {
            std::thread::spawn(move || drop(spectra));
        }
    }

    pub fn color(&self, ctx: &crate::gui::Context, signal: &Signal) -> crate::gui::Color32 {
        self.styles.get(signal).color.map_or_else(
            || crate::theme::scope_color(ctx, signal.color_index()),
            |[r, g, b]| crate::gui::Color32::from_rgb(r, g, b),
        )
    }

    pub fn reset_axes(&mut self) {
        self.epoch += 1;
        self.range = None;
        self.axes.clear();
    }

    pub fn fit_y(&mut self) {
        for axes in self.axes.values_mut() {
            axes.manual_y = false;
            axes.fit_y = true;
        }
    }

    pub fn set_mode(&mut self, mode: ScopeMode) {
        if mode != self.mode && mode != ScopeMode::Manual {
            self.fit_y();
        }
        self.mode = mode;
    }

    pub fn double_click_time(&mut self) {
        self.set_mode(match self.mode {
            ScopeMode::Manual => ScopeMode::Follow,
            ScopeMode::Follow | ScopeMode::All => ScopeMode::All,
        });
        self.fit_y();
    }

    pub fn zoom_time(
        &mut self,
        factor: f64,
        center: f64,
        current: (f64, f64),
        latest: f64,
    ) -> (f64, f64) {
        if self.mode == ScopeMode::Manual {
            Self::clamp_time_range((
                center + (current.0 - center) / factor,
                center + (current.1 - center) / factor,
            ))
        } else {
            self.window_seconds = ((current.1 - current.0) / factor).clamp(1e-9, 1e15);
            self.set_mode(ScopeMode::Follow);
            self.follow_range(latest)
        }
    }
    pub fn clamp_time_range(range: (f64, f64)) -> (f64, f64) {
        if !range.0.is_finite() || !range.1.is_finite() {
            return (0.0, 1.0);
        }
        let width = (range.1 - range.0).clamp(1e-9, 1e15);
        let start = range.0.max(0.0);
        (start, start + width)
    }

    pub fn follow_range(&self, latest: f64) -> (f64, f64) {
        Self::clamp_time_range((latest - self.window_seconds, latest))
    }

    pub fn reset_data(&mut self) {
        self.readout_mean = Default::default();
        self.readout_history_mean = Default::default();
        self.readout_snapshot_mean = Default::default();
        self.envelopes.clear();
        self.history_envelopes.clear();
        self.disk_statistics.clear();
        self.frozen_envelopes.clear();
        self.overview_envelopes.clear();
        self.readout_envelopes.clear();
        self.frozen_readout_envelopes.clear();
        self.reset_axes();
        self.replace_spectra(Vec::new());
        self.fft_available = 0;
        self.spectrum_key = None;
        if let Some(capture) = self.spectrum_capture.take() {
            std::thread::spawn(move || drop(capture));
        }
        self.last_analysis = None;
    }

    pub fn time_range(&self, samples: &VecDeque<Sample>) -> Option<(f64, f64)> {
        let (first, end) = self
            .history_bounds
            .or_else(|| Some((samples.front()?.time, samples.back()?.time)))?;
        Some(Self::clamp_time_range(match self.mode {
            ScopeMode::Follow => self.follow_range(end),
            ScopeMode::All => (first, end.max(first + 0.001)),
            ScopeMode::Manual => self.range.unwrap_or((first, end.max(first + 0.001))),
        }))
    }

    pub fn analyze(&mut self, samples: &VecDeque<Sample>, range: (f64, f64), signals: &[Signal]) {
        self.analyze_samples(samples, None, range, signals);
    }

    pub fn analyze_shared(
        &mut self,
        samples: &Arc<VecDeque<Sample>>,
        range: (f64, f64),
        signals: &[Signal],
    ) {
        self.analyze_samples(samples, Some(samples), range, signals);
    }

    fn analyze_samples(
        &mut self,
        samples: &VecDeque<Sample>,
        shared: Option<&Arc<VecDeque<Sample>>>,
        range: (f64, f64),
        signals: &[Signal],
    ) {
        let completed = self
            .spectrum_pending
            .as_ref()
            .and_then(|pending| pending.try_recv().ok());
        if completed.is_some() {
            self.spectrum_pending = None;
        }
        let indices = abd_core::scope::spectrum_indices(samples, range, self.fft_points);
        self.fft_available = indices.len();
        if !abd_core::scope::FFT_POINTS.contains(&self.fft_points) || indices.len() < self.fft_points {
            self.replace_spectra(Vec::new());
            self.spectrum_key = None;
            if let Some((_, _, spectra)) = completed {
                Self::retire_spectra(spectra);
            }
            return;
        }
        let first = &samples[indices.start];
        let last = &samples[indices.end - 1];
        let key = (
            first.session,
            first.time.to_bits(),
            last.time.to_bits(),
            indices.len() as u64,
            signals.to_vec(),
        );
        if self
            .spectrum_key
            .as_ref()
            .is_some_and(|old| old.0 != key.0 || old.3 != key.3 || old.4 != key.4)
        {
            self.replace_spectra(Vec::new());
            self.spectrum_key = None;
        }
        if let Some((epoch, finished, spectra)) = completed {
            if epoch == self.epoch
                && finished.0 == key.0
                && finished.3 == key.3
                && finished.4 == key.4
                && f64::from_bits(finished.1) >= range.0
                && f64::from_bits(finished.2) <= range.1
                && (self.mode != ScopeMode::Manual || finished == key)
            {
                self.spectrum_key = Some(finished);
                self.replace_spectra(spectra);
            } else {
                Self::retire_spectra(spectra);
            }
        }
        if self.spectrum_key.as_ref() == Some(&key) {
            return;
        }
        if self.spectrum_pending.is_some() {
            return;
        }
        if self.advance_capture(samples, &key, range) {
            return;
        }
        if self
            .spectrum_key
            .as_ref()
            .is_some_and(|old| old.0 == key.0 && old.3 == key.3 && old.4 == key.4)
            && self
                .last_analysis
                .is_some_and(|time| time.elapsed() < Duration::from_millis(200))
        {
            return;
        }
        let rate = (indices.len() - 1) as f64 / (last.time - first.time);
        if indices.len().saturating_mul(signals.len()) > 8192 {
            if shared.is_none() && indices.len() > SPECTRUM_CAPTURE_BATCH {
                self.spectrum_capture = Some(SpectrumCapture {
                    epoch: self.epoch,
                    samples: VecDeque::with_capacity(indices.len()),
                    key: key.clone(),
                });
                self.advance_capture(samples, &key, range);
                return;
            }
            let (snapshot, selected) = if let Some(shared) = shared {
                (shared.clone(), indices)
            } else {
                let selected = 0..indices.len();
                (
                    Arc::new(samples.range(indices).cloned().collect()),
                    selected,
                )
            };
            self.start_analysis(snapshot, selected, key, rate);
            return;
        }
        let spectra = signals
            .iter()
            .filter_map(|signal| {
                let values: Vec<_> = samples
                    .range(indices.clone())
                    .map(|sample| signal.value(sample))
                    .collect();
                abd_core::scope::spectrum(&values, rate).map(|spectrum| (signal.clone(), spectrum))
            })
            .collect();
        self.replace_spectra(spectra);
        self.spectrum_key = Some(key);
        self.last_analysis = Some(Instant::now());
    }

    fn advance_capture(
        &mut self,
        samples: &VecDeque<Sample>,
        key: &SpectrumKey,
        range: (f64, f64),
    ) -> bool {
        let Some(mut capture) = self.spectrum_capture.take() else {
            return false;
        };
        if capture.epoch != self.epoch
            || capture.key.0 != key.0
            || capture.key.3 != key.3
            || capture.key.4 != key.4
            || f64::from_bits(capture.key.1) < range.0
            || f64::from_bits(capture.key.2) > range.1
            || self.mode == ScopeMode::Manual && capture.key != *key
        {
            std::thread::spawn(move || drop(capture));
            return false;
        }
        let start = capture
            .samples
            .back()
            .map_or(f64::from_bits(capture.key.1), |sample| sample.time);
        let end = f64::from_bits(capture.key.2);
        let mut available = abd_core::scope::window_indices(samples, (start, end));
        if !capture.samples.is_empty()
            && samples
                .get(available.start)
                .is_some_and(|sample| sample.time == start)
        {
            available.start += 1;
        }
        let count = available.len().min(SPECTRUM_CAPTURE_BATCH);
        capture.samples.extend(
            samples
                .range(available.start..available.start + count)
                .cloned(),
        );
        if capture.samples.len() == capture.key.3 as usize
            && capture
                .samples
                .back()
                .is_some_and(|sample| sample.time.to_bits() == capture.key.2)
        {
            let count = capture.samples.len();
            let rate = (count - 1) as f64 / (end - f64::from_bits(capture.key.1));
            self.start_analysis(Arc::new(capture.samples), 0..count, capture.key, rate);
        } else if count == available.len() || capture.samples.len() > capture.key.3 as usize {
            std::thread::spawn(move || drop(capture));
        } else {
            self.spectrum_capture = Some(capture);
        }
        true
    }

    fn start_analysis(
        &mut self,
        snapshot: Arc<VecDeque<Sample>>,
        selected: std::ops::Range<usize>,
        key: SpectrumKey,
        rate: f64,
    ) {
        let epoch = self.epoch;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let spectra = key
                .4
                .iter()
                .filter_map(|signal| {
                    let values: Vec<_> = snapshot
                        .range(selected.clone())
                        .map(|sample| signal.value(sample))
                        .collect();
                    abd_core::scope::spectrum(&values, rate).map(|spectrum| (signal.clone(), spectrum))
                })
                .collect();
            let _ = tx.send((epoch, key, spectra));
        });
        self.spectrum_pending = Some(rx);
        self.last_analysis = Some(Instant::now());
    }
}


