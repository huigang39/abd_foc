use super::ScopeView;
use crate::app::{Workbench, history::History, jobs::Outcome};
use crate::gui;
use abd_core::Sample;
use std::collections::VecDeque;
use std::sync::Arc;

enum ExportSource {
    Archive(crate::store::scope_history::ScopeMeta, (f64, f64)),
    Live(Vec<Sample>),
}

impl ExportSource {
    fn prepare(
        archive: Option<crate::store::scope_history::ScopeMeta>,
        buffer: &VecDeque<Sample>,
        range: Option<(f64, f64)>,
    ) -> Option<Self> {
        if let Some(meta) = archive {
            let range = range.unwrap_or((meta.start, meta.end));
            return Some(Self::Archive(meta, range));
        }
        let window = range
            .map(|range| abd_core::scope::window_indices(buffer, range))
            .unwrap_or(0..buffer.len());
        (!window.is_empty()).then(|| Self::Live(buffer.range(window).cloned().collect()))
    }

    fn write(self, path: &std::path::Path, signals: &[abd_core::scope::Signal]) -> Result<(), String> {
        match self {
            Self::Archive(meta, range) => {
                crate::store::scope_history::export_csv(&meta.path, path, range, signals)
            }
            Self::Live(samples) => {
                crate::store::write_atomic(path, abd_core::scope::csv_selected(&samples, signals).as_bytes())
            }
        }
    }
}

pub(crate) struct ScopeSession {
    pub buffer: abd_core::scope::ScopeBuffer,
    pub signals: abd_core::scope::Signals,
    pub history: History,
    pub frozen: Option<Arc<VecDeque<Sample>>>,
    pub frozen_signals: Vec<abd_core::scope::Signal>,
    pub view: ScopeView,
}

impl ScopeSession {
    pub(crate) fn clear_display(&mut self) {
        let paused = self.frozen.is_some();
        let latest = self.buffer.samples().back().map(|sample| sample.time);
        let start = self.history.clear_display(latest);
        self.buffer.clear();
        self.clear_frozen();
        self.view.reset_data();
        if paused {
            self.frozen = Some(Arc::default());
            self.history.paused_end = Some(start);
        }
    }

    pub(crate) fn clear_frozen(&mut self) {
        if let Some(samples) = self.frozen.take() {
            let envelopes = std::mem::take(&mut self.view.frozen_envelopes);
            let readouts = std::mem::take(&mut self.view.frozen_readout_envelopes);
            std::thread::spawn(move || drop((samples, envelopes, readouts)));
        }
        self.frozen_signals.clear();
        self.view.frozen_readout = None;
        self.history.paused_end = None;
    }

    pub(in crate::app) fn new(history: History) -> Self {
        Self {
            buffer: Default::default(),
            signals: Default::default(),
            history,
            frozen: None,
            frozen_signals: Vec::new(),
            view: Default::default(),
        }
    }
}

impl Workbench {
    pub(crate) fn available_live_signals(&self) -> Vec<abd_core::scope::Signal> {
        let sample = self.telemetry();
        if !self.sampling() || sample.session == 0 {
            return Vec::new();
        }
        abd_core::scope::Signal::ALL
            .into_iter()
            .filter(|signal| signal.value(&sample).is_finite())
            .collect()
    }
}

pub(crate) fn available_scope_signals(
    catalog: &[abd_core::scope::Signal],
    signals: &abd_core::scope::Signals,
    available: Vec<abd_core::scope::Signal>,
) -> Vec<abd_core::scope::Signal> {
    let mut memory = std::collections::HashSet::new();
    let mut known = std::collections::HashSet::new();
    available
        .into_iter()
        .chain(catalog.iter().cloned())
        .chain(
            signals
                .items()
                .iter()
                .filter(|signal| matches!(signal, abd_core::scope::Signal::Memory(_)))
                .cloned(),
        )
        .filter(|signal| match signal {
            abd_core::scope::Signal::Memory(variable) => memory.insert(variable.id),
            _ => known.insert(signal.clone()),
        })
        .collect()
}
impl Workbench {
    pub fn visible_samples(&self) -> &VecDeque<Sample> {
        if self.scope.history.displaying_disk() {
            &self.scope.history.samples
        } else {
            self.scope
                .frozen
                .as_deref()
                .unwrap_or_else(|| self.scope.buffer.samples())
        }
    }
}

impl Workbench {
    pub(crate) fn toggle_scope_pause(&mut self) {
        let paused = self.scope.frozen.is_some();
        if paused {
            self.scope.clear_frozen();
            return;
        }
        self.scope.frozen_signals = self.scope.buffer.available_signals();
        self.scope.view.frozen_envelopes = self.scope.view.envelopes.clone();
        self.scope.view.frozen_readout_envelopes = self.scope.view.readout_envelopes.clone();
        self.scope.history.paused_end = self
            .scope
            .view
            .history_bounds
            .map(|r| r.1)
            .or_else(|| self.scope.buffer.samples().back().map(|s| s.time));
        let samples = self.scope.buffer.snapshot();
        self.scope.view.readout_mean.update(&samples);
        self.scope.view.frozen_readout = Some(self.scope.view.readout_mean.snapshot());
        self.scope.frozen = Some(samples);
    }

    pub(crate) fn set_display_units(&mut self, units: abd_core::units::DisplayUnits) {
        if self.scope.view.units != units {
            self.scope.view.units = units;
            self.scope.view.fit_y();
            if let Err(error) = crate::store::save_display_units(units) {
                self.runtime_message(error, true);
            }
        }
    }
}

impl Workbench {
    pub fn export_csv(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        let archive = self.scope.history.meta();
        let range = self.scope.view.range;
        let buffer = self.visible_samples();
        let source = ExportSource::prepare(archive, buffer, range);
        let signals = self.scope.signals.items().to_vec();
        if source.is_none() || signals.is_empty() {
            self.runtime_message(abd_core::tr!("workbench.no_window_samples"), true);
            return;
        }
        self.jobs.spawn(
            crate::navigation::Mode::Operate,
            ctx,
            abd_core::tr!("operation.export_csv"),
            None,
            None,
            move || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(abd_core::tr!("workbench.export_waveform_title"))
                    .set_file_name("scope-window.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                else {
                    return Outcome::Cancelled;
                };
                let result = source.unwrap().write(&path, &signals);
                match result {
                    Ok(()) => Outcome::Exported(path),
                    Err(e) => Outcome::Failed(e),
                }
            },
        );
    }
}


