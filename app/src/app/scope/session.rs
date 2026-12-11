use super::{PlotAxes, ScopeDomain, ScopeMode, ScopeView};
use crate::app::{Workbench, history::History, jobs::Outcome};
use crate::gui;
use crate::views::operation::scope::calibration_plot::{
    CalibrationPageState, CalibrationReviewBadge, CalibrationScopeKind, build_calibration_chart,
};
use abd_core::Sample;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

    fn write(
        self,
        path: &std::path::Path,
        signals: &[abd_core::scope::Signal],
    ) -> Result<(), String> {
        match self {
            Self::Archive(meta, range) => {
                crate::store::scope_history::export_csv(&meta.path, path, range, signals)
            }
            Self::Live(samples) => crate::store::write_atomic(
                path,
                abd_core::scope::csv_selected(&samples, signals).as_bytes(),
            ),
        }
    }
}

#[derive(Default)]
pub(crate) struct ScopePage {
    pub name: String,
    pub signals: abd_core::scope::Signals,
    pub panel_names: HashMap<u64, String>,
    pub axes: HashMap<String, PlotAxes>,
    pub hidden: HashSet<String>,
    pub calibration: Option<CalibrationPageState>,
}

pub(crate) struct ScopeSession {
    pub buffer: abd_core::scope::ScopeBuffer,
    pub signals: abd_core::scope::Signals,
    pub pages: Vec<ScopePage>,
    pub active_page: usize,
    pub page_seq: usize,
    pub editing_page: Option<(usize, String)>,
    pub history: History,
    pub frozen: Option<Arc<VecDeque<Sample>>>,
    pub frozen_signals: Vec<abd_core::scope::Signal>,
    pub view: ScopeView,
    pub last_completed_calibration_seq: u64,
    pub last_completed_gravity_seq: u64,
    pub pending_chart_build: Option<(CalibrationScopeKind, Instant)>,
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
            pages: vec![ScopePage {
                name: "示波器 1".into(),
                ..Default::default()
            }],
            active_page: 0,
            page_seq: 2,
            editing_page: None,
            last_completed_calibration_seq: 0,
            last_completed_gravity_seq: 0,
            pending_chart_build: None,
        }
    }

    fn exchange_page(&mut self, index: usize) {
        let page = &mut self.pages[index];
        std::mem::swap(&mut self.signals, &mut page.signals);
        std::mem::swap(&mut self.view.panel_names, &mut page.panel_names);
        std::mem::swap(&mut self.view.axes, &mut page.axes);
        std::mem::swap(&mut self.view.hidden, &mut page.hidden);
    }

    pub(crate) fn switch_page(&mut self, index: usize) {
        if index == self.active_page || index >= self.pages.len() {
            return;
        }
        self.exchange_page(self.active_page);
        self.exchange_page(index);
        self.active_page = index;
        self.view.editing_panel_name = None;
    }

    pub(crate) fn add_page(&mut self) {
        let name = format!("示波器 {}", self.page_seq);
        self.page_seq += 1;
        self.pages.push(ScopePage {
            name,
            ..Default::default()
        });
        self.switch_page(self.pages.len() - 1);
    }

    pub(crate) fn remove_page(&mut self, index: usize) {
        if self.pages.len() <= 1 || index >= self.pages.len() {
            return;
        }
        if index == self.active_page {
            let next = if index + 1 < self.pages.len() {
                index + 1
            } else {
                index - 1
            };
            self.switch_page(next);
        }
        self.pages.remove(index);
        if self.active_page > index {
            self.active_page -= 1;
        }
        self.editing_page = None;
    }

    pub(crate) fn all_signals(&self) -> Vec<abd_core::scope::Signal> {
        let mut all = Vec::new();
        for signals in
            std::iter::once(&self.signals).chain(self.pages.iter().map(|page| &page.signals))
        {
            for signal in signals.items() {
                if !all.contains(signal) {
                    all.push(signal.clone());
                }
            }
        }
        all
    }

    pub(crate) fn remove_signal(&mut self, signal: &abd_core::scope::Signal) {
        self.signals.remove(signal.clone());
        for page in &mut self.pages {
            page.signals.remove(signal.clone());
        }
    }
}

pub(crate) fn available_scope_signals(
    catalog: &[abd_core::scope::Signal],
    signals: &[abd_core::scope::Signal],
    available: Vec<abd_core::scope::Signal>,
) -> Vec<abd_core::scope::Signal> {
    let mut memory = HashSet::new();
    let mut known = HashSet::new();
    available
        .into_iter()
        .chain(catalog.iter().cloned())
        .chain(
            signals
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
    pub(crate) fn available_live_signals(&self) -> Vec<abd_core::scope::Signal> {
        if self.gui_bridge_active() {
            return self.runtime.gui_bridge.signals();
        }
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

    pub(crate) fn open_calibration_scope_page(&mut self, kind: CalibrationScopeKind) {
        self.show_ethercat_scope();
        self.scope.history.live();
        self.scope.clear_frozen();
        self.scope.view.domain = ScopeDomain::Time;
        self.scope.view.set_mode(ScopeMode::Follow);

        let target_idx = if let Some(idx) = self.scope.pages.iter().position(|page| {
            page.calibration.as_ref().map(|c| c.kind) == Some(kind)
                || page.name == kind.tab_name()
        }) {
            idx
        } else {
            self.scope.pages.push(ScopePage {
                name: kind.tab_name().into(),
                ..Default::default()
            });
            self.scope.pages.len() - 1
        };
        self.scope.switch_page(target_idx);

        let effort_unit = self.runtime.snapshot.control_modes.effort_unit();
        let panels = kind.live_signal_panels(effort_unit);
        let mut signals = abd_core::scope::Signals::default();
        let mut panel_names = HashMap::new();
        for (title, items) in panels {
            let panel_id = signals.add_panel();
            panel_names.insert(panel_id, title);
            for sig in items {
                signals.drop_on(sig, Some(panel_id), false);
            }
        }
        self.scope.signals = signals;
        self.scope.view.panel_names = panel_names;
        self.scope.view.axes.clear();
        self.scope.view.hidden.clear();
        self.scope.view.editing_panel_name = None;

        let start_time = self
            .scope
            .buffer
            .samples()
            .back()
            .map_or(0.0, |sample| sample.time);
        if let Some(page) = self.scope.pages.get_mut(self.scope.active_page) {
            page.name = kind.tab_name().into();
            page.calibration = Some(CalibrationPageState::new(kind, start_time));
        }
        self.sync_watches();
        self.scope.view.fit_y();
    }

    pub(crate) fn mark_calibration_scope_badge(
        &mut self,
        kind: CalibrationScopeKind,
        badge: CalibrationReviewBadge,
    ) {
        for page in &mut self.scope.pages {
            if let Some(cal) = &mut page.calibration
                && cal.kind == kind
            {
                cal.badge = badge;
            }
        }
    }

    pub(crate) fn poll_calibration_scope(&mut self) {
        let end_time = self.scope.buffer.samples().back().map(|s| s.time);

        if let Some((seq, action)) = self.runtime.snapshot.completed_calibration
            && seq > self.scope.last_completed_calibration_seq
        {
            self.scope.last_completed_calibration_seq = seq;
            let kind = CalibrationScopeKind::Commission(action);
            for page in &mut self.scope.pages {
                if let Some(cal) = &mut page.calibration
                    && cal.kind == kind
                {
                    cal.end_time = end_time;
                }
            }
            self.scope.pending_chart_build = Some((kind, Instant::now()));
        }

        if let Some((kind, started)) = self.scope.pending_chart_build {
            let ready = (!self.runtime.snapshot.parameters.busy
                && started.elapsed() >= Duration::from_millis(35))
                || started.elapsed() >= Duration::from_millis(650);
            if ready {
                self.scope.pending_chart_build = None;
                self.finish_calibration_scope_chart(kind, end_time);
            }
        }

        let grav_seq = self.runtime.snapshot.gravity.completed_sequence;
        if grav_seq > self.scope.last_completed_gravity_seq {
            self.scope.last_completed_gravity_seq = grav_seq;
            for page in &mut self.scope.pages {
                if let Some(cal) = &mut page.calibration
                    && cal.kind == CalibrationScopeKind::Gravity
                {
                    cal.end_time = end_time;
                }
            }
            self.finish_calibration_scope_chart(CalibrationScopeKind::Gravity, end_time);
        }
    }

    fn finish_calibration_scope_chart(
        &mut self,
        kind: CalibrationScopeKind,
        fallback_end: Option<f64>,
    ) {
        let target_idx = if let Some(idx) = self.scope.pages.iter().position(|page| {
            page.calibration.as_ref().map(|c| c.kind) == Some(kind)
                || page.name == kind.tab_name()
        }) {
            idx
        } else {
            self.scope.pages.push(ScopePage {
                name: kind.tab_name().into(),
                ..Default::default()
            });
            self.scope.pages.len() - 1
        };
        let (start_time, end_time) = self
            .scope
            .pages
            .get(target_idx)
            .and_then(|p| p.calibration.as_ref())
            .map(|c| (c.start_time, c.end_time.or(fallback_end)))
            .unwrap_or((0.0, fallback_end));

        let chart = build_calibration_chart(
            kind,
            &self.runtime.snapshot,
            self.scope.buffer.samples(),
            start_time,
            end_time,
            self.motor_geometry(),
        );
        if let Some(page) = self.scope.pages.get_mut(target_idx) {
            let cal = page
                .calibration
                .get_or_insert_with(|| CalibrationPageState::new(kind, start_time));
            cal.end_time = end_time;
            cal.attach_chart(chart);
        }
        self.scope.switch_page(target_idx);
        self.show_ethercat_scope();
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
