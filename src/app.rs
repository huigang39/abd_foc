use crate::{
    navigation::{ConfigModule, OperationPanel, Page, ProjectWindow, Step, issue_route},
    theme::*,
    widgets as w,
};
use eframe::egui::{self, RichText};
use rtcore::*;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Action {
    New,
    Example,
    Open,
    Quit,
}
enum IoResult {
    Saved(PathBuf, String),
    Loaded(PathBuf, Box<Project>),
    Exported(PathBuf),
    Cancelled,
    Built(PathBuf),
    Generated(PathBuf),
    Flashed(PathBuf),
    Error(String),
}
pub struct RecordingSession {
    pub db: std::sync::Arc<rtstore::RecordingDb>,
    pub recording: u64,
    pub channels: Vec<(rtscope::Signal, u64)>,
    pub pending: Vec<(u64, Vec<(i64, f64)>)>,
    pub points: u64,
}

pub struct Workbench {
    pub project: Project,
    pub page: Page,
    pub module: ConfigModule,
    pub checks_open: bool,
    pub operation_panel: Option<OperationPanel>,
    pub operation_logs_open: bool,
    pub project_windows: HashSet<ProjectWindow>,
    focus_window: Option<ProjectWindow>,
    pub control_window_open: bool,
    pub feedback_window_open: bool,
    pub scope_window_open: bool,
    pub layout_generation: u64,
    pub scope_expanded: bool,
    pub scope_signals: rtscope::Signals,
    pub core: CoreHandle,
    pub snapshot: RuntimeSnapshot,
    pub scope: rtscope::ScopeBuffer,
    pub spectrum_open: bool,
    pub recording_db: Option<std::sync::Arc<rtstore::RecordingDb>>,
    pub recording: Option<RecordingSession>,
    pub recording_name: String,
    pub frozen: Option<Vec<Sample>>,
    pub firmware_hex: Option<PathBuf>,
    pub titlebar_transparent_done: bool,
    pub seconds: f64,
    pub target: f64,
    pub issues: Vec<Issue>,
    pub selected_preview: usize,
    pub adapter_index: usize,
    pub probe_serial: String,
    pub swd_speed_khz: u32,
    pub network_interface: String,
    pub notifications: crate::notifications::Notifications,
    pub notification_anchor: egui::Rect,
    last_runtime_sequence: u64,
    pub busy: bool,
    pub path: Option<PathBuf>,
    saved_digest: String,
    pending: Option<Action>,
    after_save: Option<Action>,
    io_tx: Sender<IoResult>,
    io_rx: Receiver<IoResult>,
    started: Instant,
    smoke_seconds: Option<f64>,
    close_confirmed: bool,
}
impl Workbench {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let project = Project::reference_example();
        let digest = project.digest();
        let issues = validate(&project);
        let (io_tx, io_rx) = mpsc::channel();
        let args: Vec<_> = std::env::args().collect();
        let value = |name: &str| args.windows(2).find(|p| p[0] == name).map(|p| p[1].clone());
        let page = value("--page")
            .and_then(|v| {
                Section::ALL
                    .into_iter()
                    .find(|p| format!("{p:?}").to_lowercase() == v)
            })
            .unwrap_or(Section::Overview);
        let mut app = Self {
            project,
            page: Page::Project,
            module: ConfigModule::Drivers,
            checks_open: false,
            operation_panel: None,
            operation_logs_open: false,
            project_windows: [
                ProjectWindow::Info,
                ProjectWindow::Actuator,
                ProjectWindow::Driver,
            ]
            .into(),
            focus_window: None,
            control_window_open: true,
            feedback_window_open: true,
            scope_window_open: true,
            layout_generation: 0,
            scope_expanded: false,
            scope_signals: Default::default(),
            core: CoreHandle::start(Box::new(rtlink::UnavailableDevice)),
            snapshot: RuntimeSnapshot::default(),
            scope: Default::default(),
            spectrum_open: false,
            recording_db: None,
            recording: None,
            recording_name: String::new(),
            frozen: None,
            firmware_hex: None,
            titlebar_transparent_done: false,
            seconds: 5.0,
            target: 300.0,
            issues,
            selected_preview: 0,
            adapter_index: 0,
            probe_serial: String::new(),
            swd_speed_khz: 4000,
            network_interface: String::new(),
            notifications: Default::default(),
            notification_anchor: egui::Rect::NOTHING,
            last_runtime_sequence: 0,
            busy: false,
            path: None,
            saved_digest: digest,
            pending: None,
            after_save: None,
            io_tx,
            io_rx,
            started: Instant::now(),
            smoke_seconds: value("--smoke-seconds").and_then(|v| v.parse().ok()),
            close_confirmed: false,
        };
        app.goto_section(page);
        app
    }
    pub fn go_step(&mut self, step: Step) {
        self.page = Page::Project;
        match step {
            Step::Selection => self.project_windows.extend([
                ProjectWindow::Info,
                ProjectWindow::Actuator,
                ProjectWindow::Driver,
            ]),
            Step::Build => {
                self.project_windows.insert(ProjectWindow::Build);
            }
            _ => {
                if let Some(module) = step.modules().first() {
                    self.project_windows.insert(ProjectWindow::Module(*module));
                }
            }
        }
    }
    pub fn goto_section(&mut self, section: Section) {
        match section {
            Section::Overview => self.go_step(Step::Selection),
            Section::Debug | Section::Scope => self.page = Page::Operation,
            _ => self.goto_issue(&Issue {
                severity: Severity::Error,
                section,
                field: "",
                message: String::new(),
            }),
        }
    }
    pub fn goto_issue(&mut self, issue: &Issue) {
        let (step, module) = issue_route(issue);
        self.go_step(step);
        let window = if let Some(module) = module {
            ProjectWindow::Module(module)
        } else if step == Step::Build {
            ProjectWindow::Build
        } else if issue.section == Section::Target {
            ProjectWindow::Driver
        } else {
            ProjectWindow::Actuator
        };
        self.project_windows.insert(window);
        self.focus_window = Some(window);
    }
    pub fn dirty(&self) -> bool {
        self.project.digest() != self.saved_digest
    }
    pub fn connected(&self) -> bool {
        self.snapshot.state != DeviceState::Disconnected
    }
    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count()
    }
    pub fn message(&mut self, message: impl Into<String>, error: bool) {
        self.notifications.push(
            if error {
                EventLevel::Error
            } else {
                EventLevel::Success
            },
            message,
            self.started.elapsed().as_secs_f64(),
            true,
        );
    }
    pub fn command(&mut self, cmd: AppCommand) {
        if let Err(e) = self.core.send(cmd) {
            self.message(e, true);
        }
    }
    fn request_action(&mut self, action: Action, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        if self.connected() && !matches!(action, Action::Quit) {
            self.message(rtcore::tr!("workbench.disconnect_before_switch"), true);
            return;
        }
        self.operation_panel = None;
        self.checks_open = false;
        if self.dirty() {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }
    fn replace_project(&mut self, p: Project, path: Option<PathBuf>, dirty: bool) {
        self.project = p;
        self.project.ensure_configuration();
        self.saved_digest = if dirty {
            String::new()
        } else {
            self.project.digest()
        };
        self.path = path;
        self.issues = validate(&self.project);
        self.go_step(Step::Selection);
        self.scope.clear();
        self.scope_signals = Default::default();
        self.frozen = None;
    }
    fn perform(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::New => {
                self.replace_project(Project::reference_new(), None, true);
                self.message(rtcore::tr!("workbench.project_created"), false);
            }
            Action::Example => {
                self.replace_project(Project::reference_example(), None, false);
                self.message(rtcore::tr!("workbench.example_loaded"), false);
            }
            Action::Quit => {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Action::Open => {
                self.spawn_io(ctx, move || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_title(rtcore::tr!("workbench.open_project_title"))
                        .add_filter(rtcore::tr!("workbench.project_file_type"), &["json"])
                        .pick_file()
                    else {
                        return IoResult::Cancelled;
                    };
                    match rtstore::load_project(&path) {
                        Ok(p) => IoResult::Loaded(path, Box::new(p)),
                        Err(e) => IoResult::Error(e),
                    }
                });
            }
        }
    }
    fn spawn_io(&mut self, ctx: &egui::Context, task: impl FnOnce() -> IoResult + Send + 'static) {
        self.busy = true;
        let tx = self.io_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = task();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn save(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let p = self.project.clone();
        let path = self.path.clone();
        self.spawn_io(ctx, move || {
            let path = path.or_else(|| {
                rfd::FileDialog::new()
                    .set_title(rtcore::tr!("workbench.save_project_title"))
                    .set_file_name("project.foc.json")
                    .add_filter(rtcore::tr!("workbench.project_json"), &["json"])
                    .save_file()
            });
            let Some(path) = path else {
                return IoResult::Cancelled;
            };
            match rtstore::save_project(&path, &p) {
                Ok(()) => IoResult::Saved(path, p.digest()),
                Err(e) => IoResult::Error(e),
            }
        });
    }
    pub fn export_bundle(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let files = match codeforge::configuration_bundle(&self.project) {
            Ok(f) => f,
            Err(e) => {
                self.message(e, true);
                return;
            }
        };
        let revision = self.project.revision;
        self.spawn_io(ctx, move || {
            let Some(parent) = rfd::FileDialog::new()
                .set_title(rtcore::tr!("workbench.choose_export_directory"))
                .pick_folder()
            else {
                return IoResult::Cancelled;
            };
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let folder = parent.join(format!("foc-config-r{revision}-{stamp}"));
            if let Err(e) = std::fs::create_dir(&folder) {
                return IoResult::Error(e.to_string());
            }
            for file in files {
                if let Err(e) =
                    rtstore::write_atomic(&folder.join(file.name), file.contents.as_bytes())
                {
                    return IoResult::Error(rtcore::tr!("workbench.export_failed", error = e));
                }
            }
            IoResult::Exported(folder)
        });
    }
    pub fn export_csv(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let samples = self.visible_samples();
        let signals = self.scope_signals.items().to_vec();
        if samples.is_empty() || signals.is_empty() {
            self.message(rtcore::tr!("workbench.no_window_samples"), true);
            return;
        }
        self.spawn_io(ctx, move || {
            let Some(path) = rfd::FileDialog::new()
                .set_title(rtcore::tr!("workbench.export_waveform_title"))
                .set_file_name("scope-window.csv")
                .add_filter("CSV", &["csv"])
                .save_file()
            else {
                return IoResult::Cancelled;
            };
            match rtstore::write_atomic(&path, rtscope::csv_selected(&samples, &signals).as_bytes())
            {
                Ok(()) => IoResult::Exported(path),
                Err(e) => IoResult::Error(e),
            }
        });
    }
    pub fn start_recording(&mut self) {
        if !self.connected() {
            self.message(rtcore::tr!("operation.recording_requires_connection"), true);
            return;
        }
        let signals = self.scope_signals.items().to_vec();
        if signals.is_empty() {
            self.message(rtcore::tr!("operation.recording_needs_signals"), true);
            return;
        }
        let name = self.recording_name.trim().to_owned();
        let name = if name.is_empty() {
            format!(
                "recording-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            )
        } else {
            name
        };
        let window = self.scope.window(self.seconds);
        let span = window.last().map(|s| s.time).unwrap_or(0.0)
            - window.first().map(|s| s.time).unwrap_or(0.0);
        let rate = if window.len() > 1 && span > 0.0 {
            (window.len() as f64 / span).clamp(1.0, 100000.0)
        } else {
            60.0
        };
        let db = self.recording_db();
        let recording = match db.create_recording(&name, rate) {
            Ok(id) => id,
            Err(error) => {
                self.message(
                    rtcore::tr!("operation.recording_failed", error = error),
                    true,
                );
                return;
            }
        };
        let mut channels = Vec::new();
        for signal in &signals {
            match db.add_channel(recording, signal.csv_name(), signal.unit()) {
                Ok(id) => channels.push((*signal, id)),
                Err(error) => {
                    let _ = db.delete_recording(recording);
                    self.message(
                        rtcore::tr!("operation.recording_failed", error = error),
                        true,
                    );
                    return;
                }
            }
        }
        self.recording_db = Some(db.clone());
        self.recording = Some(RecordingSession {
            db,
            recording,
            channels,
            pending: Vec::new(),
            points: 0,
        });
        self.message(
            rtcore::tr!("operation.recording_started", name = name),
            false,
        );
    }

    pub fn stop_recording(&mut self) {
        self.flush_recording();
        let Some(session) = self.recording.take() else {
            return;
        };
        let _ = session.db.flush_all();
        self.message(
            rtcore::tr!("operation.recording_stopped", points = session.points),
            false,
        );
    }

    pub fn flush_recording(&mut self) {
        let Some(session) = &mut self.recording else {
            return;
        };
        let mut failure = None;
        for (channel, batch) in session.pending.iter_mut() {
            if batch.is_empty() {
                continue;
            }
            if let Err(error) = session.db.append(session.recording, *channel, batch) {
                failure = Some(error);
            }
            batch.clear();
        }
        if let Some(error) = failure {
            self.message(
                rtcore::tr!("operation.recording_failed", error = error),
                true,
            );
        }
    }

    fn record_sample(&mut self) {
        let sample = self.snapshot.telemetry;
        let t_us = (sample.time * 1.0e6) as i64;
        let Some(session) = &mut self.recording else {
            return;
        };
        session.points += 1;
        for (signal, channel) in &session.channels {
            match session.pending.iter_mut().find(|(id, _)| id == channel) {
                Some((_, batch)) => batch.push((t_us, signal.value(&sample))),
                None => session
                    .pending
                    .push((*channel, vec![(t_us, signal.value(&sample))])),
            }
        }
        let needs_flush = session.pending.iter().any(|(_, batch)| batch.len() >= 64);
        if needs_flush {
            self.flush_recording();
        }
    }

    fn recording_db(&mut self) -> std::sync::Arc<rtstore::RecordingDb> {
        if self.recording_db.is_none() {
            let home = std::env::var_os("HOME")
                .map(|home| {
                    std::path::PathBuf::from(home)
                        .join(".adb-foc")
                        .join("recordings")
                })
                .unwrap_or_else(|| std::path::PathBuf::from("recordings"));
            let db = rtstore::RecordingDb::open(&home).unwrap_or_else(|_| {
                rtstore::RecordingDb::open(&std::env::temp_dir().join("adb-foc-recordings"))
                    .expect("temporary recording database")
            });
            self.recording_db = Some(std::sync::Arc::new(db));
        }
        self.recording_db.clone().expect("recording database")
    }

    pub fn visible_samples(&self) -> Vec<Sample> {
        self.frozen
            .clone()
            .unwrap_or_else(|| self.scope.window(self.seconds))
    }
    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.io_rx.try_recv() {
            self.busy = false;
            match result {
                IoResult::Saved(path, digest) => {
                    self.path = Some(path.clone());
                    self.saved_digest = digest;
                    self.message(rtcore::tr!("project.saved", path = path.display()), false);
                    if let Some(action) = self.after_save.take() {
                        self.perform(action, ctx);
                    }
                }
                IoResult::Loaded(path, p) => {
                    self.replace_project(*p, Some(path), false);
                    self.message(rtcore::tr!("workbench.project_opened"), false);
                }
                IoResult::Exported(path) => {
                    self.message(
                        rtcore::tr!("workbench.exported_path", path = path.display()),
                        false,
                    );
                }
                IoResult::Built(hex) => {
                    self.firmware_hex = Some(hex.clone());
                    self.message(
                        rtcore::tr!("build.firmware_ready", path = hex.display()),
                        false,
                    );
                }
                IoResult::Generated(dir) => {
                    self.message(
                        rtcore::tr!("build.firmware_generated", path = dir.display()),
                        false,
                    );
                }
                IoResult::Flashed(script) => {
                    self.message(
                        rtcore::tr!("build.firmware_flashed", path = script.display()),
                        false,
                    );
                }
                IoResult::Cancelled => {
                    self.after_save = None;
                }
                IoResult::Error(e) => {
                    self.after_save = None;
                    self.message(e, true);
                }
            }
        }
    }

    pub fn reset_layout(&mut self, ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.reset_areas());
        self.layout_generation += 1;
        self.scope_expanded = false;
    }

    fn project_view(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("project-directory")
            .resizable(false)
            .default_width(SIDEBAR_WIDTH)
            .min_width(SIDEBAR_WIDTH)
            .show(ctx, |ui| {
                ui.vertical_centered_justified(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(rtcore::tr!("app.title")).size(32.0).strong());
                    ui.add_space(4.0);
                    self.project_window_toggle(ui, ProjectWindow::Info);
                });
                ui.add_space(4.0);
                ui.separator();
                let scroll_height = (ui.available_height() - 44.0).max(120.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), scroll_height),
                    egui::Layout::top_down_justified(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .max_height(scroll_height)
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::top_down_justified(egui::Align::LEFT),
                                    |ui| {
                                        for step in Step::ALL {
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(step.title())
                                                        .font(crate::theme::heading_font(14.0))
                                                        .strong(),
                                                );
                                            });
                                            match step {
                                                Step::Selection => {
                                                    self.project_window_toggle(
                                                        ui,
                                                        ProjectWindow::Actuator,
                                                    );
                                                    self.project_window_toggle(
                                                        ui,
                                                        ProjectWindow::Driver,
                                                    );
                                                }
                                                Step::Build => self.project_window_toggle(
                                                    ui,
                                                    ProjectWindow::Build,
                                                ),
                                                _ => {
                                                    for module in step.modules() {
                                                        self.project_window_toggle(
                                                            ui,
                                                            ProjectWindow::Module(*module),
                                                        );
                                                    }
                                                }
                                            }
                                            ui.separator();
                                        }
                                        ui.add_space(4.0);
                                    },
                                );
                            });
                    },
                );
                ui.separator();
                ui.horizontal(|ui| {
                    let half = (ui.available_width() - 8.0) / 2.0;
                    if ui
                        .add_sized(
                            [half, 24.0],
                            egui::Button::new(
                                RichText::new(rtcore::tr!("layout.reset")).size(12.0),
                            ),
                        )
                        .clicked()
                    {
                        self.reset_layout(ctx);
                    }
                    let unread = self.notifications.unread_count();
                    let label = if unread == 0 {
                        rtcore::tr!("notifications.title").to_owned()
                    } else {
                        format!("{} ({unread})", rtcore::tr!("notifications.title"))
                    };
                    let response = ui.add_sized(
                        [half, 24.0],
                        egui::Button::new(RichText::new(label).size(12.0).color(
                            if self.notifications.has_unread_error() {
                                error(ui.ctx())
                            } else {
                                muted(ui.ctx())
                            },
                        )),
                    );
                    self.notification_anchor = response.rect;
                    if response.clicked() {
                        self.notifications.toggle();
                    }
                });
            });
        let canvas = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg(ctx)))
            .show(ctx, |ui| ui.max_rect())
            .inner;
        let windows: Vec<_> = ProjectWindow::all()
            .into_iter()
            .filter(|window| self.project_windows.contains(window))
            .collect();
        let ids: Vec<_> = windows
            .iter()
            .map(|window| egui::Id::new(("project-window", window)))
            .collect();
        let reflow = w::layout_changed(
            ctx,
            egui::Id::new("project-layout"),
            canvas,
            &ids,
            self.layout_generation,
        );
        let rects = w::tiled_rects(canvas.shrink(8.0), windows.len());
        for ((window, id), rect) in windows.into_iter().zip(ids).zip(rects) {
            let mut open = true;
            w::workspace_window(
                ctx,
                id,
                window.title(),
                &mut open,
                w::WindowPlacement {
                    bounds: canvas,
                    rect,
                    reflow,
                },
                |ui| match window {
                    ProjectWindow::Info => self.project_info(ui, ctx),
                    ProjectWindow::Build => self.build_view(ui, ctx),
                    _ => {
                        ui.add_enabled_ui(!self.connected() && !self.busy, |ui| match window {
                            ProjectWindow::Actuator => self.actuator_view(ui),
                            ProjectWindow::Driver => self.driver_view(ui),
                            ProjectWindow::Module(module) => {
                                self.module = module;
                                self.configuration_view(ui);
                            }
                            _ => {}
                        });
                    }
                },
            );
            if !open {
                self.project_windows.remove(&window);
            }
            if self.focus_window == Some(window) {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
                self.focus_window = None;
            }
        }
    }

    fn project_window_toggle(&mut self, ui: &mut egui::Ui, window: ProjectWindow) {
        let mut open = self.project_windows.contains(&window);
        let response = ui.toggle_value(&mut open, window.title());
        if open {
            self.project_windows.insert(window);
        } else {
            self.project_windows.remove(&window);
        }
        if response.secondary_clicked() {
            self.project_windows.clear();
            self.project_windows.insert(window);
        }
    }

    fn project_info(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!self.connected() && !self.busy, |ui| {
                if ui.button(rtcore::tr!("project.new")).clicked() {
                    self.request_action(Action::New, ctx);
                }
                if ui.button(rtcore::tr!("project.open")).clicked() {
                    self.request_action(Action::Open, ctx);
                }
                if ui.button(rtcore::tr!("project.example")).clicked() {
                    self.request_action(Action::Example, ctx);
                }
            });
            if self.dirty() {
                ui.label(RichText::new("•").color(warn(ui.ctx())));
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new(rtcore::tr!("project.save")))
                .clicked()
            {
                self.save(ctx);
            }
        });
        ui.add_enabled_ui(!self.connected() && !self.busy, |ui| {
            w::grid(ui, "project-information", |ui| {
                w::text(ui, rtcore::tr!("project.name"), &mut self.project.name);
                w::readonly(
                    ui,
                    rtcore::tr!("device.actuator"),
                    self.project.motor.name.clone(),
                );
                w::readonly(
                    ui,
                    rtcore::tr!("device.driver"),
                    self.project.target.preset.label(),
                );
            });
        });
        ui.separator();
        if let Some(path) = &self.path {
            ui.label(path.display().to_string());
        }
        ui.label(if self.error_count() == 0 {
            rtcore::tr!("workbench.basic_checks_passed").to_owned()
        } else {
            rtcore::tr!("workbench.issues_to_fix", errors = self.error_count())
        });
        if ui.button(rtcore::tr!("project.checks")).clicked() {
            self.checks_open = true;
        }
    }

    fn checks(&mut self, ctx: &egui::Context) {
        if !self.checks_open {
            return;
        }
        let mut selected = None;
        let close = w::dialog(
            ctx,
            "project-checks",
            rtcore::tr!("project.checks"),
            620.0,
            |ui| {
                let errors = self.error_count();
                ui.label(if errors == 0 {
                    rtcore::tr!("workbench.basic_checks_passed").to_owned()
                } else {
                    rtcore::tr!("workbench.issues_to_fix", errors = errors)
                });
                ui.add_space(12.0);
                egui::ScrollArea::vertical()
                    .max_height(500.0)
                    .show(ui, |ui| {
                        for issue in &self.issues {
                            let color = if issue.severity == Severity::Error {
                                error(ui.ctx())
                            } else {
                                warn(ui.ctx())
                            };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(&issue.message).color(color))
                                        .wrap()
                                        .min_size(egui::vec2(ui.available_width(), 38.0)),
                                )
                                .clicked()
                            {
                                selected = Some(issue.clone());
                            }
                        }
                    });
            },
        );
        self.checks_open = !close;
        if let Some(issue) = selected {
            self.goto_issue(&issue);
            self.checks_open = false;
        }
    }
    fn confirmation(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else {
            return;
        };
        let mut choice = None;
        let close = w::dialog(
            ctx,
            "unsaved-project",
            rtcore::tr!("project.unsaved_title"),
            480.0,
            |ui| {
                ui.label(rtcore::tr!("project.unsaved_body"));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if w::primary(ui, rtcore::tr!("project.save_and_continue")).clicked() {
                        choice = Some(0);
                    }
                    if ui.button(rtcore::tr!("project.discard")).clicked() {
                        choice = Some(1);
                    }
                    if ui.button(rtcore::tr!("common.cancel")).clicked() {
                        choice = Some(2);
                    }
                });
            },
        );
        if close {
            choice = Some(2);
        }
        match choice {
            Some(0) => {
                self.pending = None;
                self.after_save = Some(action);
                self.save(ctx);
            }
            Some(1) => {
                self.pending = None;
                self.perform(action, ctx);
            }
            Some(2) => self.pending = None,
            _ => {}
        }
    }

    pub fn start_firmware_build(&mut self, ctx: &egui::Context, generate_only: bool) {
        if self.busy {
            return;
        }
        let mut project = self.project.clone();
        project.ensure_configuration();
        project.sync_configuration();
        let slug: String = {
            let raw = self.project.name.trim();
            let mut owned: String = raw
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            while owned.contains("--") {
                owned = owned.replace("--", "-");
            }
            let owned = owned.trim_matches('-').to_owned();
            if owned.is_empty() {
                "untitled".to_owned()
            } else {
                owned
            }
        };
        let output = self.workspace_root().join("project").join(slug);
        self.spawn_io(ctx, move || {
            if generate_only {
                codeforge::generate(&project, &output)
                    .map(|_| IoResult::Generated(output.join("src")))
                    .unwrap_or_else(IoResult::Error)
            } else {
                codeforge::build(&project, &output)
                    .map_err(|error| codeforge::friendly_error(&error))
                    .map(|report| {
                        let hex = report["artifacts"]
                            .as_array()
                            .and_then(|items| {
                                items
                                    .iter()
                                    .find(|a| a["kind"] == "hex")
                                    .and_then(|a| a["path"].as_str())
                            })
                            .map(PathBuf::from)
                            .unwrap_or(output.join("foc.hex"));
                        IoResult::Built(hex)
                    })
                    .unwrap_or_else(IoResult::Error)
            }
        });
    }

    pub fn flash_firmware(&mut self, ctx: &egui::Context, hex: PathBuf) {
        if self.busy {
            return;
        }
        self.spawn_io(ctx, move || {
            rtflash::flash(&hex)
                .map(IoResult::Flashed)
                .unwrap_or_else(IoResult::Error)
        });
    }

    pub fn workspace_root(&self) -> PathBuf {
        std::env::var("ADB_FOC_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
            })
    }

    pub fn titlebar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("titlebar")
            .exact_height(28.0)
            .frame(egui::Frame::new().fill(bg(ctx)).inner_margin(egui::Margin {
                left: 84,
                right: 12,
                top: 0,
                bottom: 0,
            }))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(4.0);
                    ui.visuals_mut().button_frame = false;
                    if ui
                        .selectable_label(self.page == Page::Project, rtcore::tr!("nav.project"))
                        .clicked()
                    {
                        self.page = Page::Project;
                    }
                    if ui
                        .selectable_label(
                            self.page == Page::Operation,
                            rtcore::tr!("nav.operation"),
                        )
                        .clicked()
                    {
                        self.page = Page::Operation;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let state_color = if self.snapshot.state == DeviceState::Fault {
                            error(ui.ctx())
                        } else {
                            muted(ui.ctx())
                        };
                        ui.label(
                            RichText::new(self.snapshot.state.label())
                                .size(12.0)
                                .color(state_color),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(rtlink::capabilities()[self.adapter_index].name)
                                .size(12.0)
                                .color(muted(ui.ctx())),
                        );
                    });
                });
            });
    }

    #[cfg(target_os = "macos")]
    fn set_titlebar_transparent(frame: &eframe::Frame) {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2::runtime::Bool;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let Ok(handle) = handle.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(appkit) = RawWindowHandle::from(handle) else {
            return;
        };
        let view: *mut AnyObject = appkit.ns_view.as_ptr().cast();
        if view.is_null() {
            return;
        }
        unsafe {
            let window: *mut AnyObject = msg_send![view, window];
            if !window.is_null() {
                let _: () = msg_send![window, setTitlebarAppearsTransparent: Bool::new(true)];
            }
        }
    }
}
impl eframe::App for Workbench {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        if !self.titlebar_transparent_done {
            Self::set_titlebar_transparent(_frame);
            self.titlebar_transparent_done = true;
        }
        self.titlebar(ctx);
        self.receive(ctx);
        self.snapshot = self.core.snapshot();
        for event in self
            .snapshot
            .logs
            .iter()
            .filter(|event| event.sequence > self.last_runtime_sequence)
        {
            self.notifications.push(
                event.level,
                event.message.clone(),
                self.started.elapsed().as_secs_f64(),
                true,
            );
        }
        self.last_runtime_sequence = self.snapshot.sequence;
        self.scope.push(self.core.drain_samples());
        if self.recording.is_some() {
            if self.connected() {
                self.record_sample();
            } else {
                self.stop_recording();
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command) {
            self.save(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_confirmed && self.dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Action::Quit);
        }
        let before = self.project.clone();
        match self.page {
            Page::Operation => self.operation_view(ctx),
            Page::Project => self.project_view(ctx),
        }
        if self.page == Page::Operation {
            self.operation_tool_window(ctx);
        }
        let modal_open = self.pending.is_some() || self.checks_open;
        if self.pending.is_some() {
            self.confirmation(ctx);
        } else if self.checks_open {
            self.checks(ctx);
        }
        self.notifications.show(
            ctx,
            self.notification_anchor,
            modal_open,
            self.started.elapsed().as_secs_f64(),
        );
        if self.project != before {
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
        }
        ctx.request_repaint_after(if self.connected() {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(200)
        });
        if self
            .smoke_seconds
            .is_some_and(|s| self.started.elapsed().as_secs_f64() > s)
        {
            self.close_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
