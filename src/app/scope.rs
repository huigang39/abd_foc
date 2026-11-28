use rtcore::Sample;
use rtscope::{Signal, Spectrum};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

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

pub struct ScopeView {
    pub units: rtcore::units::DisplayUnits,
    pub domain: ScopeDomain,
    pub mode: ScopeMode,
    pub window_seconds: f64,
    pub history_bounds: Option<(f64, f64)>,
    pub drop_targets: Vec<(u64, eframe::egui::Rect)>,
    pub decimated: bool,
    pub statistics: bool,
    pub auto_y: bool,
    pub fullscreen: bool,
    fullscreen_applied: bool,
    pub axes: HashMap<String, PlotAxes>,
    pub range: Option<(f64, f64)>,
    pub epoch: u64,
    pub fft_points: usize,
    pub fft_available: usize,
    pub spectra: Vec<(Signal, Spectrum)>,
    spectrum_key: Option<(u64, u64, u64, u64, Vec<Signal>)>,
    last_analysis: Option<Instant>,
}

impl Default for ScopeView {
    fn default() -> Self {
        Self {
            units: Default::default(),
            domain: ScopeDomain::Time,
            mode: ScopeMode::Follow,
            window_seconds: 10.0,
            history_bounds: None,
            drop_targets: Vec::new(),
            decimated: false,
            statistics: false,
            auto_y: true,
            fullscreen: false,
            fullscreen_applied: false,
            axes: HashMap::new(),
            range: None,
            epoch: 0,
            fft_points: rtscope::DEFAULT_FFT_POINTS,
            fft_available: 0,
            spectra: Vec::new(),
            spectrum_key: None,
            last_analysis: None,
        }
    }
}

impl super::Workbench {
    pub(crate) fn toggle_scope_pause(&mut self) {
        let paused = self.frozen.is_some();
        self.history.paused_end = if paused {
            None
        } else {
            self.scope_view
                .history_bounds
                .map(|r| r.1)
                .or_else(|| self.scope.samples().back().map(|s| s.time))
        };
        self.frozen = if paused {
            None
        } else {
            Some(self.scope.samples().clone())
        };
    }

    pub(crate) fn set_display_units(&mut self, units: rtcore::units::DisplayUnits) {
        if self.scope_view.units != units {
            self.scope_view.units = units;
            self.scope_view.fit_y();
            if let Err(error) = rtstore::save_display_units(units) {
                self.runtime_message(error, true);
            }
        }
    }
}

pub(super) fn take_pause_shortcut(ctx: &eframe::egui::Context) -> bool {
    use eframe::egui::{Event, Key, Popup, TextEdit};

    let editing = ctx
        .memory(|memory| memory.focused())
        .is_some_and(|id| TextEdit::load_state(ctx, id).is_some());
    if editing || Popup::is_any_open(ctx) {
        return false;
    }
    ctx.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            if let Event::Key {
                key: Key::Space,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.is_none()
            {
                pressed |= !repeat;
                // Consume repeats too, so holding Space cannot activate a focused button.
                false
            } else {
                true
            }
        });
        pressed
    })
}

impl ScopeView {
    pub fn sync_fullscreen(&mut self, ctx: &eframe::egui::Context, active: bool) {
        if !active {
            self.fullscreen = false;
        }
        if self.fullscreen != self.fullscreen_applied {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Fullscreen(self.fullscreen));
            self.fullscreen_applied = self.fullscreen;
        }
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
        self.reset_axes();
        self.spectra.clear();
        self.fft_available = 0;
        self.spectrum_key = None;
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
        let indices = rtscope::spectrum_indices(samples, range, self.fft_points);
        self.fft_available = indices.len();
        if !rtscope::FFT_POINTS.contains(&self.fft_points) || indices.len() < self.fft_points {
            self.spectra.clear();
            self.spectrum_key = None;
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
        if self.spectrum_key.as_ref() == Some(&key) {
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
        self.spectra = signals
            .iter()
            .filter_map(|signal| {
                let values: Vec<_> = samples
                    .range(indices.clone())
                    .map(|sample| signal.value(sample))
                    .collect();
                rtscope::spectrum(&values, rate).map(|spectrum| (signal.clone(), spectrum))
            })
            .collect();
        self.spectrum_key = Some(key);
        self.last_analysis = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space_input(repeat: bool) -> eframe::egui::RawInput {
        use eframe::egui::{Event, Key, Modifiers, RawInput};
        RawInput {
            events: vec![Event::Key {
                key: Key::Space,
                physical_key: Some(Key::Space),
                pressed: true,
                repeat,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn space_toggles_once_without_activating_a_focused_button() {
        use eframe::egui::{CentralPanel, Context};
        let ctx = Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.button("操作").request_focus();
            });
        });
        let _ = ctx.run(space_input(false), |ctx| {
            assert!(take_pause_shortcut(ctx));
            CentralPanel::default().show(ctx, |ui| {
                assert!(!ui.button("操作").clicked());
            });
        });
        let _ = ctx.run(space_input(true), |ctx| {
            assert!(!take_pause_shortcut(ctx));
            CentralPanel::default().show(ctx, |ui| {
                assert!(!ui.button("操作").clicked());
            });
        });
    }

    #[test]
    fn space_remains_available_to_text_edits_and_popups() {
        use eframe::egui::{CentralPanel, Context, Event, Id, Key, Popup, TextEdit};
        let ctx = Context::default();
        let id = Id::new("editing");
        let mut text = String::new();
        let _ = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.add(TextEdit::singleline(&mut text).id(id))
                    .request_focus();
            });
        });
        let mut input = space_input(false);
        input.events.push(Event::Text(" ".to_owned()));
        let _ = ctx.run(input, |ctx| {
            assert!(!take_pause_shortcut(ctx));
            CentralPanel::default().show(ctx, |ui| {
                ui.add(TextEdit::singleline(&mut text).id(id));
            });
        });
        assert_eq!(text, " ");

        let ctx = Context::default();
        Popup::open_id(&ctx, Id::new("popup"));
        let _ = ctx.run(space_input(false), |ctx| {
            assert!(!take_pause_shortcut(ctx));
            assert!(ctx.input(|input| input.key_pressed(Key::Space)));
        });
    }

    #[test]
    fn disk_bounds_allow_full_history_beyond_the_memory_cache() {
        let samples = VecDeque::from([Sample {
            time: 10000.0,
            ..Default::default()
        }]);
        let mut view = ScopeView {
            history_bounds: Some((0.0, 10000.0)),
            mode: ScopeMode::All,
            ..Default::default()
        };
        assert_eq!(view.time_range(&samples), Some((0.0, 10000.0)));
        view.zoom_time(0.5, 0.0, (0.0, 10000.0), 10000.0);
        assert_eq!(view.window_seconds, 20000.0);
        assert_eq!(view.time_range(&samples), Some((0.0, 20000.0)));
    }
    #[test]
    fn full_screen_restores_window_without_changing_the_view() {
        let ctx = eframe::egui::Context::default();
        let mut view = ScopeView {
            mode: ScopeMode::Manual,
            range: Some((2.0, 6.0)),
            fullscreen: true,
            ..Default::default()
        };
        let result = ctx.run(Default::default(), |ctx| view.sync_fullscreen(ctx, true));
        assert!(
            result.viewport_output[&eframe::egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|command| matches!(command, eframe::egui::ViewportCommand::Fullscreen(true)))
        );
        let result = ctx.run(Default::default(), |ctx| view.sync_fullscreen(ctx, false));
        assert!(
            result.viewport_output[&eframe::egui::ViewportId::ROOT]
                .commands
                .iter()
                .any(|command| matches!(command, eframe::egui::ViewportCommand::Fullscreen(false)))
        );
        assert_eq!(view.range, Some((2.0, 6.0)));
        assert_eq!(view.mode, ScopeMode::Manual);
        assert!(!view.fullscreen);
    }
    #[test]
    fn follow_preserves_window_width_at_startup_and_after_clear() {
        let samples = VecDeque::from([Sample {
            time: 0.5,
            ..Default::default()
        }]);
        let mut view = ScopeView::default();
        assert_eq!(view.time_range(&samples), Some((0.0, 10.0)));
        view.window_seconds = 2.0;
        view.reset_data();
        assert_eq!(view.time_range(&samples), Some((0.0, 2.0)));
        assert_eq!(view.follow_range(3.0), (1.0, 3.0));
        view.mode = ScopeMode::Manual;
        view.range = Some((-5.0, 3.0));
        assert_eq!(view.time_range(&samples), Some((0.0, 8.0)));
        assert_eq!(view.zoom_time(0.5, 1.0, (0.0, 2.0), 3.0), (0.0, 4.0));
    }
    #[test]
    fn manual_ranges_stay_fixed_and_fft_uses_sample_intervals() {
        let samples: VecDeque<_> = (0..1001)
            .map(|i| Sample {
                session: 1,
                time: i as f64 / 100.0,
                iq_a: (std::f64::consts::TAU * 5.0 * i as f64 / 100.0).sin(),
                ..Default::default()
            })
            .collect();
        let mut view = ScopeView {
            mode: ScopeMode::Manual,
            range: Some((2.0, 6.0)),
            fft_points: 256,
            ..Default::default()
        };
        assert_eq!(view.time_range(&samples), Some((2.0, 6.0)));
        view.analyze(&samples, (2.0, 6.0), &[Signal::QCurrent]);
        let spectrum = &view.spectra[0].1;
        let peak = spectrum
            .mags
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert!((spectrum.freqs[peak] - 5.0).abs() < 0.2);
    }

    #[test]
    fn fft_points_change_resolution_immediately_and_require_full_raw_window() {
        let rate = 1024.0;
        let samples: VecDeque<_> = (0..4096)
            .map(|i| Sample {
                session: 1,
                time: i as f64 / rate,
                iq_a: (std::f64::consts::TAU * 64.0 * i as f64 / rate).sin(),
                ..Default::default()
            })
            .collect();
        let mut view = ScopeView {
            fft_points: 256,
            ..Default::default()
        };
        for points in [256, 1024, 4096] {
            view.fft_points = points;
            view.analyze(&samples, (0.0, 4.0), &[Signal::QCurrent]);
            let spectrum = &view.spectra[0].1;
            assert_eq!(spectrum.mags.len(), points / 2);
            assert_eq!(spectrum.freqs[1], rate / points as f64);
            let peak = spectrum
                .mags
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap()
                .0;
            assert_eq!(spectrum.freqs[peak], 64.0);
            assert!((spectrum.mags[peak] - 1.0).abs() < 0.01);
        }
        view.fft_points = 8192;
        view.analyze(&samples, (0.0, 4.0), &[Signal::QCurrent]);
        assert!(view.spectra.is_empty());
        assert_eq!(view.fft_available, 4096);
    }
}
