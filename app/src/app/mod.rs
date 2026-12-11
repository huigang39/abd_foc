mod build;
mod device;
mod project;
pub(crate) mod scope;
mod shell;
pub(crate) mod simulation;
mod tasks;
mod workspace;

pub(in crate::app) use build::{firmware, flashing};
pub(crate) use device::{gui_bridge, sound, waveform};
pub(in crate::app) use device::{ethercat, jlink, runtime, sampling};
pub(in crate::app) use scope::history;
pub(in crate::app) use tasks::{jobs, progress, update};

pub use jobs::Outcome;
pub use progress::BuildProgress;
pub use project::Action;

use crate::gui;
use crate::{
    navigation::{ConfigPage, Mode, OperationTab},
    notifications::Notifications,
};
use jobs::Jobs;
use std::time::Instant;

pub struct Workbench {
    gui: crate::gui::Context,
    ticker: crate::gui::Ticker,

    pub(crate) simulation: simulation::Simulation,
    pub(crate) configuration: project::ProjectSession,
    pub(crate) build: firmware::BuildState,
    pub(crate) runtime: runtime::RuntimeSession,
    pub(crate) scope: scope::ScopeSession,
    simulation_notifications: Notifications,
    workspace: Option<workspace::Workspace>,
    pub(crate) mode: Mode,
    pub(crate) theme: gui::ThemePreference,
    pub(crate) page: ConfigPage,
    pub(crate) operation_tab: OperationTab,
    pub(crate) pending: Option<Action>,
    after_save: Option<Action>,
    close_confirmed: bool,
    remember_project_on_exit: bool,
    pub(crate) recent_projects: Vec<std::path::PathBuf>,
    pub(crate) notifications: Notifications,
    pub(crate) runtime_notifications: Notifications,
    pub(crate) jobs: Jobs,
    pub(crate) started: Instant,
    frame_rate: frame_rate::FrameRate,
    app_update: update::AppUpdate,
    smoke_seconds: Option<f64>,
    recording_error: Option<String>,
    diagnostics_sampled: Instant,
    recording: crate::store::diagnostics::Recorder,
}

mod frame_rate {
    use std::time::Duration;

    #[derive(Default)]
    pub(super) struct FrameRate {
        last_frame: Option<u64>,
        window_start: Option<Duration>,
        intervals: u32,
        fps: Option<f64>,
    }

    impl FrameRate {
        pub fn observe(&mut self, frame: u64, now: Duration) {
            if self.last_frame == Some(frame) {
                return;
            }
            self.last_frame = Some(frame);
            let Some(start) = self.window_start else {
                self.window_start = Some(now);
                return;
            };
            self.intervals += 1;
            let elapsed = now.saturating_sub(start);
            if elapsed >= Duration::from_secs(1) {
                self.fps = Some(f64::from(self.intervals) / elapsed.as_secs_f64());
                self.window_start = Some(now);
                self.intervals = 0;
            }
        }

        pub fn fps(&self) -> Option<f64> {
            self.fps
        }
    }


}

mod frame {
    use super::{Action, Workbench};
    use crate::{gui, navigation::Mode};
    use std::time::{Duration, Instant};
    impl Workbench {
        fn pump(&mut self, ctx: &gui::Context) {
            self.poll_recording();
            self.sync_watches();
            self.poll_ethercat();
            self.jobs.feed();
            for (mode, outcome) in self.jobs.poll() {
                self.apply(mode, outcome, ctx);
            }
            let mode_was_switching = self.runtime.snapshot.mode_switching;
            self.runtime.snapshot = self.runtime.core.snapshot();
            self.auto_load_symbols(ctx);
            self.runtime.sound.sync_playback(self.runtime.snapshot.sound.as_ref());
            if self.runtime.sound.poll() && self.runtime.snapshot.sound.is_some() {
                self.command(abd_core::AppCommand::StopSound);
            }
            if self.connected() {
                if self.runtime.settings.mode != self.runtime.snapshot.mode
                    || (mode_was_switching && !self.runtime.snapshot.mode_switching)
                {
                    self.runtime.target = self.runtime.snapshot.target;
                    self.runtime.feedforward = Default::default();
                }
                self.runtime.settings.mode = self.runtime.snapshot.mode;
            }
            let now = self.started.elapsed().as_secs_f64();
            for event in self
                .runtime
                .snapshot
                .logs
                .iter()
                .filter(|event| event.sequence > self.runtime.last_runtime_sequence)
            {
                self.runtime_notifications
                    .push(event.level, event.message.clone(), now);
            }
            self.runtime.last_runtime_sequence = self.runtime.snapshot.sequence;
            self.scope.buffer.set_retention(60.0);
            let bridged = self.poll_gui_bridge();
            let jlink = self.runtime.core.drain_samples();
            let ethercat = self.runtime.ethercat.controller.drain_samples();
            let mut samples = if self.native_sampling() {
                if self.runtime.transport == abd_core::TransportKind::Ethercat {
                    ethercat
                } else {
                    jlink
                }
            } else if !bridged.is_empty() {
                bridged
            } else if self.runtime.transport == abd_core::TransportKind::Ethercat {
                ethercat
            } else {
                jlink
            };
            let geom = self.motor_geometry();
            if self.runtime.transport == abd_core::TransportKind::Ethercat {
                abd_core::populate_sample_electrical_angle(
                    &mut self.runtime.ethercat.snapshot.telemetry,
                    &self.runtime.snapshot,
                    geom,
                );
            }
            for sample in &mut samples {
                abd_core::populate_sample_electrical_angle(sample, &self.runtime.snapshot, geom);
            }
            self.scope.history.map_live_samples(&mut samples);
            samples.retain(|sample| self.scope.history.accepts_live_time(sample.time));
            if let Some(sample) = samples.last() {
                self.scope.history.observe_session(sample.session);
                if self
                    .scope
                    .buffer
                    .samples()
                    .back()
                    .is_some_and(|old| old.session != sample.session)
                {
                    self.scope.clear_frozen();
                    self.scope.view.reset_data();
                }
            }
            self.runtime
                .sample_rate_meter
                .observe(&samples, Instant::now());
            self.scope.buffer.push(samples);
            self.poll_calibration_scope();
        }
    }
    impl Drop for Workbench {
        fn drop(&mut self) {
            self.save_workspace();
            if self.smoke_seconds.is_none()
                && let Err(error) = self.runtime.waveform.save()
            {
                eprintln!("无法保存指令波形设置: {error}");
            }

            if self.remember_project_on_exit
                && self.smoke_seconds.is_none()
                && let Err(error) = crate::store::remember_last_project(self.configuration.path.as_deref())
            {
                eprintln!("无法记住上次工程: {error}");
            }
        }
    }
    impl crate::toolkit::App for Workbench {
        fn close_requested(&mut self, _window: crate::toolkit::Window) -> bool {
            if self.close_confirmed {
                return true;
            }
            if self.jobs.is_flashing() || self.runtime.ethercat.snapshot.busy {
                self.message_in(self.mode, "正在执行硬件烧录或传输, 请等待完成后退出", true);
                return false;
            }
            if self.configuration.dirty {
                self.pending = Some(Action::Quit);
                return false;
            }
            true
        }
        fn ui(&mut self, native: &mut crate::toolkit::Ui<'_>) {
            native.set_appearance(self.theme);
            self.gui.attach(native);
            self.frame_rate
                .observe(native.elapsed().as_nanos() as u64, self.started.elapsed());
            let ctx = self.gui.clone();
            self.simulation.poll(&self.configuration.project);
            if !self.simulation.notice.is_empty() {
                let notice = std::mem::take(&mut self.simulation.notice);
                self.message_in(Mode::Simulate, notice, false);
            }
            self.pump(&ctx);
            self.poll_app_update(&ctx);
            let released = native.input().released;
            let before = (self.mode == Mode::Configure
                && !self.connected()
                && !self.busy()
                && native.state.split_drag.is_empty())
            .then(|| self.configuration.project.clone());
            if native.shortcut_pressed(crate::toolkit::Shortcut::command('s')) {
                self.save(&ctx);
            }
            if self.mode != Mode::Configure && native.take_window_key(crate::toolkit::Key::Space) {
                if self.mode == Mode::Operate {
                    if self.runtime.sound.roll.visible || self.operation_tab == crate::navigation::OperationTab::Sound {
                        self.toggle_sound_playback();
                    } else {
                        self.toggle_scope_pause();
                    }
                } else {
                    self.simulation.freeze();
                }
            }
            if native.key_pressed(crate::toolkit::Key::F11) {
                if self.mode == Mode::Simulate {
                    self.simulation.view.fullscreen = !self.simulation.view.fullscreen;
                } else if self.mode == Mode::Operate {
                    self.scope.view.fullscreen = !self.scope.view.fullscreen;
                }
            }
            if native.key_pressed(crate::toolkit::Key::Escape) {
                self.scope.view.fullscreen = false;
                self.simulation.view.fullscreen = false;
            }
            native.set_fullscreen(match self.mode {
                Mode::Simulate => self.simulation.view.fullscreen,
                Mode::Operate => self.scope.view.fullscreen,
                Mode::Configure => false,
            });
            crate::widgets::rotate_outline(&ctx);
            crate::views::form::clear_live_errors(&ctx);
            self.runtime.sound.roll.visible = false;
            native.column().fill().p(8).gap(8).children(|native| {
                let mut ui = gui::Ui::new(native, ctx.clone());
                self.toolbar(&mut ui);
                self.workspace_view(&mut ui);
                self.status_bar(&mut ui);
                self.dialogs(&mut ui);
                crate::notifications::Notifications::toasts(
                    &mut ui,
                    self.started.elapsed().as_secs_f64(),
                    &mut [
                        &mut self.notifications,
                        &mut self.runtime_notifications,
                        &mut self.simulation_notifications,
                    ],
                );
            });
            if let Some(before) = before
                && self.configuration.project != before
            {
                self.project_changed(&before);
                native.request_repaint();
            }
            self.ticker.set_interval(Duration::from_millis(
                if self.simulation.running
                    || self.simulation.pending
                    || self.connected()
                    || self.runtime.ethercat.snapshot.running
                    || self.gui_bridge_active()
                {
                    16
                } else if self.status_bar_animating() {
                    25
                } else if self.busy() {
                    50
                } else {
                    200
                },
            ));
            if self
                .smoke_seconds
                .is_some_and(|s| self.started.elapsed().as_secs_f64() > s)
            {
                self.close_confirmed = true;
                ctx.quit();
            }
            if released {
                ctx.data_mut(|d| d.remove::<abd_core::scope::Signal>(gui::drag::payload_id()));
            }
            ctx.flush(native);
            if ctx.take_quit() {
                native.quit();
            }
        }
    }


}

mod startup {
    use super::{
        Workbench, ethercat, firmware, history, jlink, jobs::Jobs, project, runtime, scope, simulation,
        update, waveform, workspace,
    };
    use crate::gui;
    use crate::{
        navigation::{ConfigPage, Mode, OperationTab},
        notifications::Notifications,
    };
    use abd_core::*;
    use std::time::Instant;

    impl Workbench {
        pub fn new() -> Self {
            Self::from_args(std::env::args().collect())
        }
        
        fn from_args(args: Vec<String>) -> Self {
            let gui = crate::gui::Context::default();
            let ticker = crate::gui::Ticker::new(gui.clone());
            let value = |name: &str| {
                args.windows(2)
                    .find(|pair| pair[0] == name)
                    .map(|pair| pair[1].clone())
            };
            let smoke_seconds = value("--smoke-seconds").and_then(|v| v.parse().ok());

            let restored = if smoke_seconds.is_some() {
                Ok(None)
            } else {
                crate::store::restore_last_project()
            };
            let (mut project, path, restore_error) = match restored {
                Ok(Some((path, project))) => (project, Some(path), None),
                Ok(None) => (Project::reference_new(), None, None),
                Err(error) => (Project::reference_new(), None, Some(error)),
            };
            if cfg!(debug_assertions)
                && smoke_seconds.is_some()
                && args.iter().any(|a| a == "--preview-scope")
            {
                project = Project::reference_example();
            }
            project.ensure_configuration();
            let theme = match value("--theme").as_deref() {
                Some("dark") => gui::ThemePreference::Dark,
                Some("light") => gui::ThemePreference::Light,
                _ => gui::ThemePreference::System,
            };
            let jlink_target = abd_core::jlink::Target::for_mcu(
                project.document()["target"]["mcu"].as_str().unwrap_or(""),
            );
            let recording = crate::store::diagnostics::Recorder::start(
                crate::store::diagnostics::database_path(),
                serde_json::json!({"app_version":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS}),
            );
            crate::crash::set_recording_sink(std::sync::Arc::new(recording.handle("app")));
            let core = CoreHandle::start(Box::new(abd_core::jlink::JlinkDevice::with_target(
                jlink_target,
            )));
            let _ = core.send(AppCommand::SetSessionSink(std::sync::Arc::new(
                recording.handle("jlink"),
            )));
            let sample_rate_hz = crate::store::load_sample_rate_hz();
            let high_speed_sampling = crate::store::load_high_speed_sampling();
            let _ = core.send(AppCommand::SetSampleRate(sample_rate_hz));
            let _ = core.send(AppCommand::SetHighSpeedSampling(high_speed_sampling));
            let history = history::History::new(&core);
            let ethercat = ethercat::Ethercat::default();
            ethercat.controller.set_sample_sink(history.sink());
            ethercat
                .controller
                .set_session_sink(std::sync::Arc::new(recording.handle("ethercat")));
            let _ = core.send(AppCommand::SetCalibrationStore(Box::new(
                crate::store::calibration::LocalCalibrationStore::default(),
            )));
            let mut app = Self {
                gui: gui.clone(),
                ticker,
                configuration: project::ProjectSession::new(project, path, false),
                build: firmware::BuildState::new(),
                runtime: runtime::RuntimeSession {
                    sound: Default::default(),
                    gravity: Default::default(),
                    parameter_editor: Default::default(),
                    torque_loop_stash: None,
                    core,
                    snapshot: RuntimeSnapshot::default(),
                    archived_logs: Default::default(),
                    last_runtime_sequence: 0,
                    ethercat,
                    gui_bridge: super::device::gui_bridge::GuiBridgeState::start(
                        smoke_seconds.is_none(),
                        gui.clone(),
                    ),
                    jlink: jlink::JlinkSetup {
                        target: jlink_target,
                        ..Default::default()
                    },
                    target: 0.0,
                    feedforward: Default::default(),
                    waveform: if smoke_seconds.is_some() {
                        waveform::Editor::default()
                    } else {
                        waveform::Editor::load()
                    },
                    settings: RuntimeSettings::default(),
                    sample_rate_hz,
                    high_speed_sampling,
                    sample_rate_meter: Default::default(),
                    transport: abd_core::TransportKind::Jlink,
                    probe: None,
                    probes: Vec::new(),
                    debug_speed_khz: 4000,
                },
                scope: scope::ScopeSession::new(history),
                simulation: simulation::Simulation::default(),
                simulation_notifications: Notifications::default(),
                workspace: Some(if smoke_seconds.is_some() {
                    workspace::Workspace::default()
                } else {
                    workspace::Workspace::load()
                }),
                mode: if args.iter().any(|a| a == "--operate") {
                    Mode::Operate
                } else {
                    Mode::Configure
                },
                theme,
                page: ConfigPage::Overview,
                operation_tab: OperationTab::Telemetry,
                pending: None,
                after_save: None,
                close_confirmed: false,
                remember_project_on_exit: restore_error.is_none(),
                recent_projects: if smoke_seconds.is_some() {
                    Vec::new()
                } else {
                    crate::store::load_recent_projects()
                },
                notifications: Notifications::default(),
                runtime_notifications: Notifications::default(),
                jobs: Jobs::new(),
                started: Instant::now(),
                frame_rate: Default::default(),
                app_update: update::AppUpdate::new(!cfg!(debug_assertions) && smoke_seconds.is_none()),
                smoke_seconds,
                recording_error: None,
                diagnostics_sampled: Instant::now(),
                recording,
            };
            if let Some(error) = restore_error {
                app.message(format!("未能恢复上次工程. {error}"), true);
            }
            app.simulation.load_project(&app.configuration.project);
            app.simulation.notice.clear();
            app.sync_motor_geometry();
            app.scope.view.units = crate::store::load_display_units();
            app.scope.view.fft_points = crate::store::load_fft_points();
            let page = value("--page").and_then(|v| {
                Section::ALL.into_iter().find(|section| {
                    format!("{section:?}").to_lowercase() == v
                        || (v == "safety" && *section == Section::Fault)
                })
            });
            if let Some(section) = page {
                app.goto_section(section);
            }
            if cfg!(debug_assertions)
                && smoke_seconds.is_some()
                && args.iter().any(|a| a == "--preview-scope")
            {
                app.mode = Mode::Operate;
                let samples: std::collections::VecDeque<_> = (0..8000)
                    .map(|i| {
                        let time = i as f64 / 1000.;
                        let target = if time < 2. {
                            0.
                        } else if time < 5. {
                            60.
                        } else {
                            30.
                        };
                        Sample {
                            time,
                            speed_rpm: target + (time * 29.).sin() * 1.2,
                            iq_a: 1.2 + (time * 2.).sin() * 0.5 + (time * 67.).sin() * 0.03,
                            command_speed_rpm: Some(target),
                            command_iq_a: Some(1.2),
                            command_mode: Some(ControlMode::Current.code()),
                            command_controlword: Some(0x0006),
                            command_sequence: Some(i),
                            command_live: Some(true),
                            bus_v: 48.,
                            position_rad: Some(time * 4.),
                            load_torque_nm: Some(1.2 + (time * 2.).sin() * 0.5),
                            electromagnetic_torque_nm: Some(1.3 + (time * 2.).sin() * 0.5),
                            ..Default::default()
                        }
                    })
                    .collect();
                app.scope.buffer.push(samples.iter().cloned());
                app.scope.frozen = Some(std::sync::Arc::new(samples));
                app.scope.signals = abd_core::scope::Signals::standard();
                app.scope.signals.add(abd_core::scope::Signal::SpeedTarget);
                app.scope.view.set_mode(super::scope::ScopeMode::All);
                app.runtime_notifications
                    .push(EventLevel::Success, "界面预览已加载", 0.);
                app.runtime_notifications
                    .push(EventLevel::Info, "当前显示离线示例数据", 0.);
            }
            app.refresh_firmware_history();
            app.restore_matching_firmware();
            if smoke_seconds.is_none() {
                app.refresh_probes();
            }
            app.build.flash.set_probes(app.runtime.probes.clone());
            app.record_context("app_started");
            app
        }
    }
}
