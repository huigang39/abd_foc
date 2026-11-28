mod ethercat;
mod firmware;
mod firmware_history;
mod flashing;
mod history;
mod jlink;
mod jobs;
mod progress;
mod project;
mod sampling;
pub(crate) mod scope;
mod shell;
pub(crate) mod simulation;
mod workspace;

pub use progress::BuildProgress;
pub use project::Action;

use crate::{
    navigation::{ConfigPage, Mode, OperationTab, page_for_issue},
    notifications::Notifications,
};
use eframe::egui;
use jobs::Jobs;
use rtcore::*;
use rtscope::ScopeBuffer;
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct Workbench {
    pub(crate) simulation: simulation::Simulation,
    simulation_notifications: Notifications,
    pub(crate) parameter_editor: crate::views::parameters::Editor,
    workspace: Option<workspace::Workspace>,
    pub(crate) ethercat: ethercat::Ethercat,
    pub(crate) jlink: jlink::JlinkSetup,
    pub(crate) project: Project,
    pub(crate) issues: Vec<Issue>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) dirty: bool,
    saved_digest: String,
    pub(crate) mode: Mode,
    pub(crate) theme: egui::ThemePreference,
    pub(crate) page: ConfigPage,
    pub(crate) operation_tab: OperationTab,
    pub(crate) pending: Option<Action>,
    after_save: Option<Action>,
    close_confirmed: bool,
    remember_project_on_exit: bool,
    pub(crate) core: CoreHandle,
    pub(crate) snapshot: RuntimeSnapshot,
    last_runtime_sequence: u64,
    pub(crate) scope: ScopeBuffer,
    pub(crate) scope_signals: rtscope::Signals,
    pub(crate) history: history::History,
    ethercat_history: history::History,
    pub(crate) frozen: Option<VecDeque<Sample>>,
    pub(crate) scope_view: scope::ScopeView,
    pub(crate) target: f64,
    pub(crate) runtime_settings: RuntimeSettings,
    sample_rate_hz: u32,
    sample_rate_meter: sampling::SampleRateMeter,
    pub(crate) transport: rtlink::TransportKind,
    pub(crate) probe: Option<u32>,
    pub(crate) probes: Vec<u32>,
    pub(crate) debug_speed_khz: u32,
    pub(crate) firmware_hex: Option<PathBuf>,
    pub(crate) firmware_history: Vec<rtstore::firmware::FirmwareRecord>,
    pub(crate) firmware_history_error: Option<String>,
    pub(crate) flash: flashing::FlashSetup,
    pub(crate) firmware_digest: Option<String>,
    pub(crate) firmware_usage: Option<codeforge::FlashUsage>,
    pub(crate) toolchains: Vec<serde_json::Value>,
    pub(crate) environment_scan_started: bool,
    pub(crate) toolchains_scanning: bool,
    pub(crate) environment_checks: Option<Vec<(String, bool, String)>>,
    pub(crate) notifications: Notifications,
    pub(crate) runtime_notifications: Notifications,
    pub(crate) jobs: Jobs,
    pub(crate) started: Instant,
    smoke_seconds: Option<f64>,
}

impl Workbench {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let args: Vec<String> = std::env::args().collect();
        let value = |name: &str| {
            args.windows(2)
                .find(|pair| pair[0] == name)
                .map(|pair| pair[1].clone())
        };
        let smoke_seconds = value("--smoke-seconds").and_then(|v| v.parse().ok());
        // Smoke runs do not read or replace the user's last project.
        let restored = if smoke_seconds.is_some() {
            Ok(None)
        } else {
            rtstore::restore_last_project()
        };
        let (mut project, path, restore_error) = match restored {
            Ok(Some((path, project))) => (project, Some(path), None),
            Ok(None) => (Project::reference_new(), None, None),
            Err(error) => (Project::reference_new(), None, Some(error)),
        };
        project.ensure_configuration();
        let digest = project.digest();
        let issues = validate(&project);
        let theme = match value("--theme").as_deref() {
            Some("dark") => egui::ThemePreference::Dark,
            Some("light") => egui::ThemePreference::Light,
            _ => egui::ThemePreference::System,
        };
        cc.egui_ctx.set_theme(theme);
        let jlink_target = rtlink::jlink::Target::for_mcu(
            project.document()["target"]["mcu"].as_str().unwrap_or(""),
        );
        let core = CoreHandle::start(Box::new(rtlink::jlink::JlinkDevice::with_target(
            jlink_target,
        )));
        let sample_rate_hz = rtstore::load_sample_rate_hz();
        let _ = core.send(AppCommand::SetSampleRate(sample_rate_hz));
        let history = history::History::new(&core);
        let ethercat_history = history::History::detached();
        let ethercat = ethercat::Ethercat::default();
        ethercat.controller.set_sample_sink(ethercat_history.sink());
        let _ = core.send(AppCommand::SetCalibrationStore(Box::new(
            rtstore::calibration::LocalCalibrationStore::default(),
        )));
        let mut app = Self {
            simulation: simulation::Simulation::default(),
            simulation_notifications: Notifications::default(),
            parameter_editor: Default::default(),
            workspace: Some(workspace::Workspace::load()),
            ethercat,
            jlink: jlink::JlinkSetup {
                target: jlink_target,
                ..Default::default()
            },
            project,
            issues,
            path,
            dirty: false,
            saved_digest: digest,
            mode: Mode::Configure,
            theme,
            page: ConfigPage::Overview,
            operation_tab: OperationTab::Telemetry,
            pending: None,
            after_save: None,
            close_confirmed: false,
            remember_project_on_exit: restore_error.is_none(),
            core,
            snapshot: RuntimeSnapshot::default(),
            last_runtime_sequence: 0,
            scope: ScopeBuffer::default(),
            scope_signals: rtscope::Signals::default(),
            history,
            ethercat_history,
            frozen: None,
            scope_view: Default::default(),
            target: 0.0,
            runtime_settings: RuntimeSettings::default(),
            sample_rate_hz,
            sample_rate_meter: Default::default(),
            transport: rtlink::TransportKind::Jlink,
            probe: None,
            probes: Vec::new(),
            debug_speed_khz: 4000,
            firmware_hex: None,
            firmware_history: Vec::new(),
            firmware_history_error: None,
            flash: Default::default(),
            firmware_digest: None,
            firmware_usage: None,
            environment_checks: None,
            toolchains: Vec::new(),
            environment_scan_started: false,
            toolchains_scanning: false,
            notifications: Notifications::default(),
            runtime_notifications: Notifications::default(),
            jobs: Jobs::new(),
            started: Instant::now(),
            smoke_seconds,
        };
        if let Some(error) = restore_error {
            app.message(format!("未能恢复上次工程。{error}"), true);
        }
        app.simulation.load_project(&app.project);
        if args.iter().any(|a| {
            a == "--simulation" || a == "--simulation-switching" || a == "--simulation-run"
        }) {
            app.mode = Mode::Simulate;
            if args.iter().any(|a| a == "--simulation-switching") {
                app.simulation.set_fidelity(rtsim::Fidelity::Switching);
                app.simulation.default_channels();
            }
            if args.iter().any(|a| a == "--simulation-run") {
                app.simulation
                    .request(simulation::Action::Play, &app.project);
            }
        }
        app.scope_view.units = rtstore::load_display_units();
        app.scope_view.fft_points = rtstore::load_fft_points();
        let page = value("--page").and_then(|v| {
            Section::ALL
                .into_iter()
                .find(|section| format!("{section:?}").to_lowercase() == v)
        });
        if let Some(section) = page {
            app.goto_section(section);
        }
        app.refresh_firmware_history();
        app.restore_matching_firmware();
        app.refresh_probes();
        app.flash.set_probes(app.probes.clone());
        app
    }

    pub fn busy(&self) -> bool {
        self.jobs.busy()
            || self.ethercat.snapshot.busy
            || self.simulation.exporting
            || self.simulation.preparing
    }

    pub fn connected(&self) -> bool {
        self.snapshot.state != DeviceState::Disconnected
    }

    pub fn jlink_connected(&self) -> bool {
        self.transport == rtlink::TransportKind::Jlink && self.connected()
    }

    pub(crate) fn select_runtime_transport(&mut self) {
        let device: Box<dyn DevicePort> = match self.transport {
            rtlink::TransportKind::Ethercat => Box::new(
                rtlink::ethercat::device::EthercatDevice::new(self.ethercat.controller.clone()),
            ),
            _ => Box::new(rtlink::jlink::JlinkDevice::with_target(self.jlink.target)),
        };
        self.core = CoreHandle::start(device);
        self.jlink.watches.clear();
        self.sync_watches();
        self.sample_rate_meter = Default::default();
        self.command(AppCommand::SetSampleRate(self.sample_rate_hz));
        self.snapshot = RuntimeSnapshot::default();
        self.last_runtime_sequence = 0;
        self.target = 0.0;
        self.command(AppCommand::SetCalibrationStore(Box::new(
            rtstore::calibration::LocalCalibrationStore::default(),
        )));
        if self.transport == rtlink::TransportKind::Jlink {
            self.command(AppCommand::SetSampleSink(self.history.sink()));
            self.push_connection();
        }
    }

    pub fn sampling(&self) -> bool {
        match self.transport {
            rtlink::TransportKind::Jlink => self.connected(),
            rtlink::TransportKind::Ethercat => self.ethercat.snapshot.running,
            rtlink::TransportKind::CanFd => false,
        }
    }

    pub(crate) fn available_live_signals(&self) -> Vec<rtscope::Signal> {
        let sample = self.telemetry();
        if !self.sampling() || sample.session == 0 {
            return Vec::new();
        }
        rtscope::Signal::ALL
            .into_iter()
            .filter(|signal| signal.value(&sample).is_finite())
            .collect()
    }

    pub(crate) fn available_scope_signals(&self) -> Vec<rtscope::Signal> {
        let mut available = self.available_live_signals();
        let mut seen = std::collections::HashSet::new();
        for signal in self.scope_signals.items() {
            if let rtscope::Signal::Memory(v) = signal {
                seen.insert(v.id);
                available.push(signal.clone());
            }
        }
        for sample in self.visible_samples() {
            for reading in sample.variables.iter() {
                if seen.insert(reading.variable.id) {
                    available.push(rtscope::Signal::Memory(reading.variable.clone()));
                }
            }
        }
        // Retained/loaded samples are real data and remain inspectable offline.
        for signal in rtscope::Signal::ALL {
            if !available.contains(&signal)
                && self
                    .visible_samples()
                    .iter()
                    .any(|sample| signal.value(sample).is_finite())
            {
                available.push(signal);
            }
        }
        available
    }

    pub fn telemetry(&self) -> Sample {
        if self.transport == rtlink::TransportKind::Ethercat {
            self.ethercat.snapshot.telemetry.clone()
        } else {
            self.snapshot.telemetry.clone()
        }
    }

    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count()
    }

    pub fn message(&mut self, message: impl Into<String>, error: bool) {
        self.message_in(Mode::Configure, message, error);
    }

    pub fn runtime_message(&mut self, message: impl Into<String>, error: bool) {
        self.message_in(Mode::Operate, message, error);
    }

    fn message_in(&mut self, mode: Mode, message: impl Into<String>, error: bool) {
        let level = if error {
            EventLevel::Error
        } else {
            EventLevel::Success
        };
        let notifications = match mode {
            Mode::Configure => &mut self.notifications,
            Mode::Simulate => &mut self.simulation_notifications,
            Mode::Operate => &mut self.runtime_notifications,
        };
        notifications.push(level, message, self.started.elapsed().as_secs_f64());
    }

    pub fn command(&mut self, cmd: AppCommand) {
        if let Err(e) = self.core.send(cmd) {
            self.runtime_message(e, true);
        }
    }

    pub fn refresh_probes(&mut self) {
        if self.connected() {
            return;
        }
        self.probes = rtlink::jlink::list_probes();
        if self
            .probe
            .is_none_or(|serial| !self.probes.contains(&serial))
        {
            self.probe = self.probes.first().copied();
        }
        self.push_connection();
    }

    pub fn push_connection(&mut self) {
        self.command(AppCommand::SetConnection {
            probe: self.probe,
            speed_khz: self.debug_speed_khz,
        });
    }

    pub fn goto_page(&mut self, page: ConfigPage) {
        self.mode = Mode::Configure;
        self.page = page;
    }

    pub fn goto_section(&mut self, section: Section) {
        match section {
            Section::Debug | Section::Scope => self.mode = Mode::Operate,
            _ => self.goto_page(page_for_issue(section, "")),
        }
    }

    pub fn goto_issue(&mut self, issue: &Issue) {
        self.goto_page(page_for_issue(issue.section, issue.field));
    }

    pub fn visible_samples(&self) -> &VecDeque<Sample> {
        if self.history.use_disk {
            &self.history.samples
        } else {
            self.frozen.as_ref().unwrap_or_else(|| self.scope.samples())
        }
    }

    fn project_changed(&mut self, before: &Project) {
        if self.project.control.mode != before.control.mode
            && let Some(config) = self.project.configuration.as_mut()
        {
            config.set_parameter(
                "app-control",
                "activeMode",
                serde_json::json!(if self.project.control.mode == ControlMode::Speed {
                    "speed"
                } else {
                    "current"
                }),
            );
        }
        self.project.sync_configuration();
        self.project.revision += 1;
        self.issues = validate(&self.project);
        self.dirty = self.project.digest() != self.saved_digest;
        if self.firmware_digest.as_deref()
            != Some(rtstore::firmware::fingerprint(&self.project).as_str())
        {
            self.firmware_hex = None;
            self.firmware_digest = None;
            self.firmware_usage = None;
            self.restore_matching_firmware();
        }
    }

    fn pump(&mut self, ctx: &egui::Context) {
        self.sync_watches();
        self.poll_ethercat();
        self.jobs.feed();
        for (mode, outcome) in self.jobs.poll() {
            self.apply(mode, outcome, ctx);
        }
        self.snapshot = self.core.snapshot();
        if self.connected() {
            self.runtime_settings.mode = self.snapshot.mode;
        }
        let now = self.started.elapsed().as_secs_f64();
        for event in self
            .snapshot
            .logs
            .iter()
            .filter(|event| event.sequence > self.last_runtime_sequence)
        {
            self.runtime_notifications
                .push(event.level, event.message.clone(), now);
        }
        self.last_runtime_sequence = self.snapshot.sequence;
        self.scope.set_retention(60.0);
        let jlink = self.core.drain_samples();
        let ethercat = self.ethercat.controller.drain_samples();
        let samples = if self.transport == rtlink::TransportKind::Ethercat {
            ethercat
        } else {
            jlink
        };
        if let Some(sample) = samples.last() {
            self.history.observe_session(sample.session);
            if self
                .scope
                .samples()
                .back()
                .is_some_and(|old| old.session != sample.session)
            {
                self.frozen = None;
                self.history.paused_end = None;
                self.scope_view.reset_data();
            }
        }
        self.sample_rate_meter.observe(&samples, Instant::now());
        self.scope.push(samples);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.mode == Mode::Simulate && self.pending.is_none() && scope::take_pause_shortcut(ctx)
        {
            self.simulation.freeze();
        }
        if self.mode == Mode::Operate
            && self.transport != rtlink::TransportKind::CanFd
            && self.pending.is_none()
            && scope::take_pause_shortcut(ctx)
        {
            self.toggle_scope_pause();
        }
        if self.mode == Mode::Configure
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S))
        {
            self.save(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_workspace();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_confirmed {
            if self.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.message_in(self.mode, "请等待当前任务结束后退出。", false);
            } else if self.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending = Some(Action::Quit);
            }
        }
    }

    fn schedule_repaint(&self, ctx: &egui::Context) {
        let delay = if self.simulation.running || self.simulation.pending {
            Duration::from_millis(16)
        } else if self.connected() || self.ethercat.snapshot.running {
            Duration::from_millis(33)
        } else if self.busy() {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(200)
        };
        ctx.request_repaint_after(delay);
    }

    fn close_for_smoke_test(&mut self, ctx: &egui::Context) {
        if self
            .smoke_seconds
            .is_some_and(|s| self.started.elapsed().as_secs_f64() > s)
        {
            self.close_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for Workbench {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Record only after the close/save/discard flow has actually completed.
        // Keep a failed restore's path so a temporarily unavailable file can retry.
        if self.remember_project_on_exit
            && self.smoke_seconds.is_none()
            && let Err(error) = rtstore::remember_last_project(self.path.as_deref())
        {
            eprintln!("无法记住上次工程：{error}");
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.simulation.poll(&self.project);
        if !self.simulation.notice.is_empty() {
            let notice = std::mem::take(&mut self.simulation.notice);
            self.message_in(Mode::Simulate, notice, false);
        }
        self.pump(ctx);
        self.handle_shortcuts(ctx);
        let has_input = ctx.input(|i| {
            i.events
                .iter()
                .any(|event| !matches!(event, egui::Event::PointerMoved(_)))
        });
        let before = has_input.then(|| self.project.clone());
        crate::widgets::rotate_outline(ctx);
        self.toolbar(ctx);
        self.status_bar(ctx);
        match self.mode {
            Mode::Configure => self.configure_view(ctx),
            Mode::Simulate => self.simulation_view(ctx),
            Mode::Operate => self.operate_view(ctx),
        }
        if self.mode == Mode::Simulate {
            self.scope_view.sync_fullscreen(ctx, false);
            self.simulation.view.sync_fullscreen(ctx, true);
        } else {
            self.simulation.view.sync_fullscreen(ctx, false);
            self.scope_view.sync_fullscreen(
                ctx,
                self.mode == Mode::Operate && self.transport != rtlink::TransportKind::CanFd,
            );
        }
        self.dialogs(ctx);
        if let Some(before) = before
            && self.project != before
        {
            self.project_changed(&before);
        }
        self.schedule_repaint(ctx);
        self.close_for_smoke_test(ctx);
    }
}
