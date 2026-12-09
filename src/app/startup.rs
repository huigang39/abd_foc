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
        let jlink_target = rtlink::jlink::Target::for_mcu(
            project.document()["target"]["mcu"].as_str().unwrap_or(""),
        );
        let recording = crate::store::diagnostics::Recorder::start(
            crate::store::diagnostics::database_path(),
            serde_json::json!({"app_version":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS}),
        );
        crate::crash::set_recording_sink(std::sync::Arc::new(recording.handle("app")));
        let core = CoreHandle::start(Box::new(rtlink::jlink::JlinkDevice::with_target(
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
            gui,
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
                transport: rtlink::TransportKind::Jlink,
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
            mode: Mode::Configure,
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
            app.message(format!("未能恢复上次工程。{error}"), true);
        }
        app.simulation.load_project(&app.configuration.project);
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
