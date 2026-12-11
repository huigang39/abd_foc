pub(in crate::app) mod jobs {
    use crate::app::{BuildProgress, Workbench};
    use crate::gui;
    use crate::navigation::Mode;
    use abd_core::Project;
    use std::{
        path::PathBuf,
        sync::mpsc::{self, Receiver, Sender},
    };

    pub enum Outcome {
        SymbolsLoaded(PathBuf, abd_core::jlink::symbols::Symbols),
        EsiLoaded(PathBuf, abd_core::ethercat::Esi),
        EthercatAdapters(Vec<abd_core::ethercat::Adapter>),
        OtaFile(
            PathBuf,
            String,
            usize,
            Option<abd_core::ethercat::update::ImageInfo>,
        ),
        Saved(PathBuf, Box<Project>),
        Loaded(PathBuf, Box<Project>),
        LayerPackage(String, serde_json::Value),
        Exported(PathBuf),
        CalibrationLoaded(abd_core::CalibrationBackup),
        HistoryOpened(PathBuf),
        Built {
            hex: PathBuf,
            digest: String,
            usage: Option<rtcode::FlashUsage>,
            archive_error: Option<String>,
        },
        Generated(PathBuf),
        Flashed(PathBuf),
        FlashFile(PathBuf),
        FlashProbes(Vec<u32>),
        EnvironmentChecked(Vec<(String, bool, String)>, Vec<serde_json::Value>),
        EnvironmentPathUpdated(String),
        Cancelled,
        Failed(String),
    }

    struct Active {
        mode: Mode,
        title: &'static str,
        progress: Option<BuildProgress>,
        lines: Option<Receiver<String>>,
    }

    pub struct Jobs {
        tx: Sender<Outcome>,
        rx: Receiver<Outcome>,
        active: Option<Active>,
    }

    impl Jobs {
        pub fn new() -> Self {
            let (tx, rx) = mpsc::channel();
            Self {
                tx,
                rx,
                active: None,
            }
        }

        pub fn busy(&self) -> bool {
            self.active.is_some()
        }

        pub fn is_flashing(&self) -> bool {
            self.active
                .as_ref()
                .is_some_and(|active| active.title == "烧录固件")
        }

        pub fn title(&self, mode: Mode) -> Option<&'static str> {
            self.active
                .as_ref()
                .filter(|active| active.mode == mode)
                .map(|active| active.title)
        }

        pub fn progress(&self) -> Option<&BuildProgress> {
            self.active
                .as_ref()
                .and_then(|active| active.progress.as_ref())
        }

        pub fn spawn(
            &mut self,
            mode: Mode,
            ctx: &gui::Context,
            title: &'static str,
            progress: Option<BuildProgress>,
            lines: Option<Receiver<String>>,
            task: impl FnOnce() -> Outcome + Send + 'static,
        ) {
            if self.busy() {
                return;
            }
            self.active = Some(Active {
                mode,
                title,
                progress,
                lines,
            });
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let repaint = ctx.clone();
            let result = std::thread::Builder::new()
                .name("workbench-job".into())
                .spawn(move || {
                    let _ = tx.send(run_task(title, task));
                    repaint.request_repaint();
                });
            if let Err(error) = result {
                let _ = self.tx.send(Outcome::Failed(abd_core::diagnostics::message(
                    format!("无法开始{title}"),
                    "请关闭不需要的程序后重试",
                    error.to_string(),
                )));
                ctx.request_repaint();
            }
        }

        pub fn feed(&mut self) {
            let Some(active) = self.active.as_mut() else {
                return;
            };
            let (Some(lines), Some(progress)) = (active.lines.as_ref(), active.progress.as_mut())
            else {
                return;
            };
            while let Ok(line) = lines.try_recv() {
                progress.feed(&line);
            }
        }

        pub fn poll(&mut self) -> Vec<(Mode, Outcome)> {
            let mut finished = Vec::new();
            while let Ok(outcome) = self.rx.try_recv() {
                let mode = self
                    .active
                    .take()
                    .map(|active| active.mode)
                    .unwrap_or(Mode::Configure);
                finished.push((mode, outcome));
            }
            finished
        }
    }

    impl Workbench {
        pub(in crate::app) fn apply(&mut self, mode: Mode, outcome: Outcome, ctx: &gui::Context) {
            match outcome {
                Outcome::LayerPackage(layer, package) => self.apply_layer_package(layer, package),
                Outcome::SymbolsLoaded(path, symbols) => self.apply_symbols(path, symbols),
                Outcome::EsiLoaded(path, esi) => {
                    let count = esi.devices.len();
                    crate::app::ethercat::merge_esi(&mut self.runtime.ethercat.esi, esi);
                    self.runtime.ethercat.esi_files.retain(|p| p != &path);
                    self.runtime.ethercat.esi_files.push(path);
                    if self.runtime.ethercat.esi_files.len() > 32 {
                        self.runtime.ethercat.esi_files.remove(0);
                    }
                    self.save_ethercat_preferences();
                    self.runtime_message(format!("已导入 {count} 个设备型号"), false);
                }
                Outcome::EthercatAdapters(adapters) => {
                    self.runtime.ethercat.adapters = adapters;
                    if !self
                        .runtime
                        .ethercat
                        .adapters
                        .iter()
                        .any(|a| a.name == self.runtime.ethercat.interface)
                    {
                        self.runtime.ethercat.interface = self
                            .runtime
                            .ethercat
                            .adapters
                            .first()
                            .map(|a| a.name.clone())
                            .unwrap_or_default();
                    }
                }
                Outcome::OtaFile(path, hash, bytes, preview) => {
                    self.runtime.ethercat.remote_name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    self.runtime.ethercat.firmware = Some(path);
                    self.runtime.ethercat.firmware_hash = hash;
                    self.runtime.ethercat.firmware_bytes = bytes;
                    self.runtime.ethercat.firmware_preview = preview;
                }
                Outcome::EnvironmentChecked(checks, toolchains) => {
                    if let Some(configuration) = self.configuration.project.configuration.as_mut() {
                        rtcode::select_toolchain(&mut configuration.0, &toolchains);
                    }
                    self.build.toolchains = toolchains;
                    self.build.toolchains_scanning = false;
                    self.build.environment_checks = Some(checks);
                }
                Outcome::EnvironmentPathUpdated(message) => {
                    self.message(message, false);
                    self.check_build_environment(ctx, true);
                }
                Outcome::Saved(path, project) => {
                    if self.smoke_seconds.is_none()
                        && let Ok(recent) = crate::store::record_recent_project(&path)
                    {
                        self.recent_projects = recent;
                    }
                    self.configuration.saved(path.clone(), *project);
                    self.remember_project_on_exit = true;
                    self.message(abd_core::tr!("project.saved", path = path.display()), false);
                    if let Some(action) = self.after_save.take() {
                        if self.configuration.dirty {
                            self.pending = Some(action);
                        } else {
                            self.perform(action, ctx);
                        }
                    }
                }
                Outcome::Loaded(path, project) => {
                    self.replace_project(*project, Some(path), false);
                    self.message(abd_core::tr!("workbench.project_opened"), false);
                }
                Outcome::Exported(path) => {
                    self.message_in(
                        mode,
                        abd_core::tr!("workbench.exported_path", path = path.display()),
                        false,
                    );
                }
                Outcome::CalibrationLoaded(backup) => {
                    self.command(abd_core::AppCommand::RestoreCalibration(backup));
                }
                Outcome::HistoryOpened(path) => {
                    match self.scope.history.open(path) {
                        Ok(()) => self.scope.clear_frozen(),
                        Err(error) => self.runtime_message(error, true),
                    }
                }
                Outcome::Built {
                    hex,
                    digest,
                    usage,
                    archive_error,
                } => {
                    self.build.last_error = None;
                    self.refresh_firmware_history();
                    if digest == crate::store::firmware::fingerprint(&self.configuration.project) {
                        self.build.flash.file = Some(hex.clone());
                        self.build.flash.built_digest = Some(digest.clone());
                        self.build.flash.history = self
                            .build
                            .firmware_history
                            .iter()
                            .find(|r| {
                                r.hex(&crate::store::firmware::directory()).ok().as_ref() == Some(&hex)
                            })
                            .cloned();
                        self.build.flash.options.device = abd_core::jlink::Target::for_mcu(
                            self.configuration.project.document()["target"]["mcu"]
                                .as_str()
                                .unwrap_or(""),
                        )
                        .device()
                        .into();
                        self.build.firmware_hex = Some(hex.clone());
                        self.build.symbols = crate::app::firmware::symbol_files(&hex);
                        self.runtime.jlink.symbols_resolved = false;
                        self.build.firmware_digest = Some(digest);
                        self.build.firmware_usage = usage;
                        self.message(
                            abd_core::tr!("build.firmware_ready", path = hex.display()),
                            false,
                        );
                    } else {
                        self.message("编译成功, 可在固件历史中选择. 本工程配置已变化", false);
                    }
                    if let Some(error) = archive_error {
                        self.message(format!("编译成功, 但历史归档失败: {error}"), true);
                    }
                }
                Outcome::Generated(dir) => {
                    self.build.last_error = None;
                    self.message(
                        abd_core::tr!("build.firmware_generated", path = dir.display()),
                        false,
                    );
                }
                Outcome::Flashed(script) => {
                    self.build.last_error = None;
                    self.message(
                        abd_core::tr!("build.firmware_flashed", path = script.display()),
                        false,
                    );
                }
                Outcome::FlashFile(path) => {
                    self.build.flash.history = None;
                    self.build.flash.file = Some(path);
                    self.build.flash.built_digest = None;
                    self.build.flash.address.clear();
                }
                Outcome::FlashProbes(probes) => {
                    self.build.flash.set_probes(probes);
                    if self.build.flash.probes.is_empty() {
                        self.message("未找到 J-Link, 请检查 USB 连接和驱动", true);
                    }
                }
                Outcome::Cancelled => self.after_save = None,
                Outcome::Failed(error) => {
                    self.build.toolchains_scanning = false;
                    self.after_save = None;
                    if mode == Mode::Configure {
                        self.build.last_error = Some(error.clone());
                    }
                    self.message_in(mode, error, true);
                }
            }
        }
    }

    fn run_task(title: &str, task: impl FnOnce() -> Outcome) -> Outcome {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).unwrap_or_else(|payload| {
            let detail = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("未知内部异常");
            Outcome::Failed(abd_core::diagnostics::message(
                format!("{title}意外中断"),
                "请重试; 如果仍然失败, 请复制详情以便排查",
                detail,
            ))
        })
    }


}

pub(in crate::app) mod progress {
    use std::collections::BTreeMap;

    pub struct BuildProgress {
        pub stages: BTreeMap<String, (usize, usize)>,
        pub label: String,
        pub active: String,
        pub title: &'static str,
        allowed_stages: &'static [&'static str],
    }

    impl BuildProgress {
        pub fn for_generate() -> Self {
            Self {
                stages: Default::default(),
                label: "准备生成源码".into(),
                active: String::new(),
                title: abd_core::tr!("build.generate_firmware"),
                allowed_stages: &["源码", "封存"],
            }
        }

        pub fn for_compile() -> Self {
            Self {
                stages: Default::default(),
                label: "准备编译固件".into(),
                active: String::new(),
                title: abd_core::tr!("build.compile_firmware"),
                allowed_stages: &["源码", "cm7", "cm4", "rv32", "cm33", "封存"],
            }
        }

        pub fn for_flash() -> Self {
            Self {
                stages: Default::default(),
                label: "准备固件".into(),
                active: String::new(),
                title: "烧录固件",
                allowed_stages: &[
                    "准备",
                    "连接",
                    "下载",
                    "比较",
                    "擦除",
                    "写入",
                    "校验",
                    "读回校验",
                    "复位",
                    "完成",
                ],
            }
        }

        pub fn feed(&mut self, message: &str) {
            let Some(first_line) = message.lines().map(str::trim).find(|line| !line.is_empty()) else {
                return;
            };
            let Some(rest) = first_line.strip_prefix('[') else {
                return;
            };
            let Some((head, detail)) = rest.split_once(']') else {
                return;
            };
            let mut tokens = head.split_whitespace();
            let (Some(stage), counter) = (tokens.next(), tokens.next()) else {
                return;
            };
            if !self.allowed_stages.contains(&stage) {
                return;
            }
            self.active = stage.to_owned();
            let clean_detail = detail.trim();
            self.label = if matches!(stage, "cm7" | "cm4" | "rv32" | "cm33") {
                format!("{}: {}", stage.to_uppercase(), clean_detail)
            } else {
                clean_detail.to_owned()
            };
            match counter {
                Some("链接") => {
                    self.stages.insert(stage.to_owned(), (0, 0));
                }
                Some(counter) => {
                    if let Some((done, total)) = counter.split_once('/')
                        && let (Ok(done), Ok(total)) = (done.parse::<usize>(), total.parse::<usize>())
                    {
                        self.stages
                            .insert(stage.to_owned(), (done.min(total), total));
                    }
                }
                None => {
                    self.stages.insert(stage.to_owned(), (0, 0));
                }
            }
        }

        pub fn fraction(&self) -> Option<f32> {
            self.counter()
                .map(|(done, total)| done.min(total) as f32 / total as f32)
        }

        pub fn counter(&self) -> Option<(usize, usize)> {
            self.stages
                .get(&self.active)
                .copied()
                .filter(|(_, total)| *total > 0)
        }
    }
}

pub(in crate::app) mod messages {
    use crate::app::Workbench;
    use crate::navigation::Mode;
    use abd_core::{EventLevel, SessionEvent, SessionSink};

    impl Workbench {
        pub fn message(&mut self, message: impl Into<String>, error: bool) {
            self.message_in(Mode::Configure, message, error);
        }

        pub fn runtime_message(&mut self, message: impl Into<String>, error: bool) {
            self.message_in(Mode::Operate, message, error);
        }

        pub(in crate::app) fn message_in(&mut self, mode: Mode, message: impl Into<String>, error: bool) {
            let message = abd_core::diagnostics::ascii_punctuation(&message.into());
            let level = if error {
                EventLevel::Error
            } else {
                EventLevel::Success
            };
            self.recording.handle("app").event(SessionEvent::new(
                "notification",
                level,
                message.clone(),
                serde_json::json!({"workspace":format!("{mode:?}")}),
            ));
            let notifications = match mode {
                Mode::Configure => &mut self.notifications,
                Mode::Simulate => &mut self.simulation_notifications,
                Mode::Operate => &mut self.runtime_notifications,
            };
            notifications.push(level, message, self.started.elapsed().as_secs_f64());
        }
    }
}

pub(in crate::app) mod diagnostics {
    use crate::app::Workbench;
    use abd_core::{EventLevel, SessionEvent, SessionSink};
    use serde_json::json;

    impl Workbench {
        pub(in crate::app) fn recording_source(&self) -> &'static str {
            match self.runtime.transport {
                abd_core::TransportKind::Jlink => "jlink",
                abd_core::TransportKind::Ethercat => "ethercat",
                abd_core::TransportKind::CanFd => "canfd",
            }
        }

        pub(in crate::app) fn record_context(&self, reason: &str) {
            self.recording.handle("app").event(SessionEvent::new(
                "context", EventLevel::Info, reason,
                json!({
                    "project":self.configuration.project,"project_path":self.configuration.path,"transport":self.recording_source(),
                    "selected_firmware":self.build.firmware_hex,"selected_firmware_fingerprint":self.build.firmware_digest,
                    "sample_rate_hz":self.runtime.sample_rate_hz,"probe":self.runtime.probe,"debug_speed_khz":self.runtime.debug_speed_khz,
                    "jlink_target":format!("{:?}",self.runtime.jlink.target),
                    "display_units":self.scope.view.units,"runtime_mode":self.runtime.settings.mode,
                    "ethercat":{"interface":self.runtime.ethercat.interface,"slave":self.runtime.ethercat.selected,
                        "cycle_us":self.runtime.ethercat.cycle_us,"dc":self.runtime.ethercat.dc},
                }),
            ));
        }

        pub(in crate::app) fn poll_recording(&mut self) {
            let status = self.recording.status();
            let error = status.error.clone().or_else(|| self.scope.history.recording_error());
            if error.is_some() && matches!(self.runtime.snapshot.state, abd_core::DeviceState::Enabled | abd_core::DeviceState::Calibrating) {
                self.command(abd_core::AppCommand::Disable);
            }
            if error != self.recording_error {
                self.recording_error = error.clone();
                if let Some(error) = error {
                    self.runtime_message(error, true);
                }
            }
            if self.diagnostics_sampled.elapsed() >= std::time::Duration::from_secs(5) {
                self.diagnostics_sampled = std::time::Instant::now();
                let snapshot = &self.runtime.snapshot;
                let history = self.scope.history.meta().map(|meta| json!({
                    "path":meta.path,"samples":meta.count,"start":meta.start,"end":meta.end,
                }));
                let visible_channels: Vec<_> = self.scope.signals.items().iter()
                    .filter(|signal| !self.scope.view.hidden.contains(&signal.style_key()))
                    .map(abd_core::scope::Signal::csv_name)
                    .collect();
                self.recording.handle("app").event(SessionEvent::new(
                    "ui_health", EventLevel::Info, "运行状态",
                    json!({
                        "fps":self.frame_rate.fps(),"elapsed_s":self.started.elapsed().as_secs_f64(),
                        "state":format!("{:?}",snapshot.state),"mode":snapshot.mode,
                        "fault":snapshot.fault,"speed_rpm":snapshot.telemetry.speed_rpm,
                        "current_a":snapshot.telemetry.iq_a,"bus_v":snapshot.telemetry.bus_v,
                        "position_rad":snapshot.telemetry.position_rad,
                        "motor_c":snapshot.telemetry.motor_temperature_c,
                        "inverter_c":snapshot.telemetry.inverter_temperature_c,
                        "database_samples":status.samples,"database_events":status.events,
                        "database_dropped":status.dropped,"database_pending":status.pending,
                        "database_buffer_bytes":status.buffer_bytes,"database_peak_buffer_bytes":status.peak_buffer_bytes,
                        "database_last_write_us":status.last_write_us,"database_max_write_us":status.max_write_us,
                        "recording_error":self.recording_error,
                        "history":history,"selected_channels":self.scope.signals.items().len(),
                        "visible_channels":visible_channels.len(),"visible_channel_names":visible_channels,
                        "scope_paused":self.scope.frozen.is_some(),
                    }),
                ));
            }
        }

        pub(in crate::app) fn recording_menu(&mut self, ui: &mut crate::gui::Ui) {
            if ui.native.menu_item("运行记录").icon(crate::toolkit::IconName::FolderOpen).clicked()
                && let Some(path) = self.recording.path.parent()
            {
                #[cfg(windows)]
                let result = std::process::Command::new("explorer.exe").arg(path).spawn();
                #[cfg(target_os = "macos")]
                let result = std::process::Command::new("open").arg(path).spawn();
                #[cfg(all(not(windows), not(target_os = "macos")))]
                let result = std::process::Command::new("xdg-open").arg(path).spawn();
                if let Err(error) = result {
                    self.runtime_message(format!("无法打开运行记录目录: {error}"), true);
                }
            }
        }
    }
}

pub(in crate::app) mod update {
    use crate::app::{Action, Workbench};
    use crate::gui;
    use crate::{
        updates::{self, Preferences, Status, Updater},
        widgets as w,
    };

    pub(in crate::app) struct AppUpdate {
        pub service: Updater,
        pub visible: bool,
        source: String,
        automatic: bool,
        installed: bool,
    }

    impl AppUpdate {
        pub fn new(automatic_allowed: bool) -> Self {
            let service = Updater::new(automatic_allowed);
            Self {
                source: service.preferences.source.clone(),
                automatic: service.preferences.automatic,
                service,
                visible: false,
                installed: updates::installed(),
            }
        }
    }

    impl Workbench {
        pub(in crate::app) fn poll_app_update(&mut self, ctx: &gui::Context) {
            let had_update = self.app_update.service.latest.is_some();
            self.app_update.service.poll();
            if !had_update && let Some(release) = &self.app_update.service.latest {
                self.message_in(
                    self.mode,
                    format!(
                        "发现 ABD-FOC {}, 可在\"帮助 → 检查更新\"中下载",
                        release.version
                    ),
                    false,
                );
            }
            if self.app_update.service.automatic_pending
                && self.started.elapsed().as_secs() >= 5
                && self.app_update_blocker().is_none()
            {
                self.app_update.service.automatic_pending = false;
                if self.app_update.service.preferences.automatic {
                    self.app_update.service.check(ctx);
                }
            }
        }

        pub(in crate::app) fn app_update_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
            let label = if self.app_update.service.latest.is_some() {
                "应用更新 · 有新版本"
            } else {
                "应用更新"
            };
            if ui.native.menu_item(label).icon(crate::toolkit::IconName::Download).clicked() {
                self.app_update.visible = true;
                if self.app_update.service.latest.is_none() && !self.app_update.service.busy() {
                    self.app_update.service.check(ctx);
                }
            }

        }

        fn app_update_blocker(&self) -> Option<&'static str> {
            install_blocker(
                self.connected()
                    || self.runtime.ethercat.snapshot.connected
                    || self.runtime.ethercat.snapshot.running,
                self.busy(),
                self.simulation.running || self.simulation.pending,
            )
        }

        pub(in crate::app) fn install_app_update(&mut self, ctx: &gui::Context) {
            if let Some(reason) = self.app_update_blocker() {
                self.app_update.visible = true;
                self.message_in(self.mode, reason, false);
                return;
            }
            match self.app_update.service.install() {
                Ok(()) => {
                    self.save_workspace();
                    self.close_confirmed = true;
                    ctx.quit();
                }
                Err(error) => {
                    self.app_update.service.downloaded = None;
                    self.app_update.service.status = Status::Error(error);
                    self.app_update.visible = true;
                }
            }
        }

        pub(in crate::app) fn app_update_window(&mut self, ui: &mut gui::Ui) {
            let context = ui.ctx().clone();
            let ctx = &context;
            if !self.app_update.visible {
                return;
            }
            let blocker = self.app_update_blocker();
            let confirm_pending = self.pending.is_some();
            let panel = &mut self.app_update;
            let mut install = false;
            let busy = panel.service.busy();
            let downloaded = panel.service.downloaded.is_some();
            let downloading = matches!(panel.service.status, Status::Downloading(_));
            let available = panel.service.latest.is_some();
            let installed = panel.installed;
            let mut action = 0;
            let dismissed = w::dialog_with_actions(ui, "app-update", "应用更新", 600.0, |ui| {
                let theme = ui.native.theme();
                ui.container(crate::toolkit::Style::row().w_fill().gap(12).items_center(), false, |ui| {
                    ui.container(crate::toolkit::Style::row().w(48).h(48).items_center().justify_center().rounded(10).bg(theme.accent.alpha(0.12)), false, |ui| {
                        ui.native.icon(crate::toolkit::IconName::Download).size(24).text_color(theme.accent);
                    });
                    ui.container(crate::toolkit::Style::column().gap(4), false, |ui| {
                        ui.native.text("ABD-FOC").text_size(20).font_semibold();
                        let version = panel.service.latest.as_ref().map_or_else(
                            || format!("v{}", updates::manifest::CURRENT_VERSION),
                            |release| format!("v{} → v{}", updates::manifest::CURRENT_VERSION, release.version));
                        ui.native.text(version).muted();
                    });
                });
                ui.container(crate::toolkit::Style::column().w_fill().p(14).gap(8).rounded(8).bg(theme.muted.alpha(0.55)), false, |ui| {
                    match &panel.service.status {
                        Status::Idle => { ui.native.text("等待检查"); }
                        Status::Checking => { ui.horizontal(|ui| { ui.spinner(); ui.native.text("正在检查更新"); }); }
                        Status::Current => { ui.native.text("已是最新版本").text_color(theme.success); }
                        Status::Available => { ui.native.text("有可用更新").text_color(theme.accent); }
                        Status::Downloading(bytes) => {
                            let total = panel.service.latest.as_ref().map_or(1, |r| r.artifact.size).max(1);
                            ui.native.text(format!("下载中  {:.1} / {:.1} MB", *bytes as f64 / 1_048_576.0, total as f64 / 1_048_576.0));
                            ui.add(gui::ProgressBar::new((*bytes as f64 / total as f64) as f32).show_percentage());
                        }
                        Status::Ready => { ui.native.text("可以安装").text_color(theme.success); }
                        Status::Cancelled => { ui.native.text("已取消下载"); }
                        Status::Error(error) => {
                            ui.native.text("检查更新失败").text_color(theme.danger).font_semibold();
                            w::Disclosure::new("错误详情").id_salt("app-update-error").show(ui, |ui| { ui.label(error); });
                        }
                    }
                    if let Some(release) = &panel.service.latest
                        && !release.notes.is_empty() {
                            gui::ScrollArea::vertical().id_salt("app-update-notes").max_height(160.0).show(ui, |ui| { ui.label(&release.notes); });
                        }
                });
                w::Disclosure::new("更新设置").id_salt("update-preferences").show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        w::field(ui, "启动时检查更新", |ui| { ui.native.toggle(&mut panel.automatic, ""); });
                        w::text(ui, "更新地址", &mut panel.source);
                        ui.horizontal_actions(|ui| {
                            if w::secondary(ui, "保存设置").clicked() {
                                let settings = Preferences { source: panel.source.trim().to_owned(), automatic: panel.automatic };
                                match settings.save() {
                                    Ok(()) => {
                                        panel.service.preferences = settings;
                                        panel.service.latest = None;
                                        panel.service.downloaded = None;
                                        panel.service.status = Status::Idle;
                                    }
                                    Err(error) => panel.service.status = Status::Error(error),
                                }
                            }
                        });
                    });
                });
                if downloaded && let Some(reason) = blocker { ui.native.text(reason).text_color(theme.warning); }
            }, |ui| {
                if w::secondary(ui, "关闭").clicked() { w::close_dialog(ui, "app-update"); action = 1; }
                if downloading {
                    if w::secondary(ui, "取消下载").clicked() { action = 2; }
                } else if downloaded {
                    if ui.native.button(if installed { "安装并重启" } else { "退出并安装" }).primary()
                        .disabled(blocker.is_some() || confirm_pending || !cfg!(all(windows, target_arch = "x86_64"))).clicked() { action = 3; }
                } else if available {
                    if ui.native.button("下载更新").icon(crate::toolkit::IconName::Download).primary().disabled(busy).clicked() { action = 4; }
                } else if ui.native.button("检查更新").icon(crate::toolkit::IconName::Refresh).primary().disabled(busy).clicked() { action = 5; }
            });
            match action {
                2 => panel.service.cancel(),
                3 => install = true,
                4 => panel.service.download(ctx),
                5 => panel.service.check(ctx),
                _ => {}
            }

            panel.visible = !dismissed && action != 1;
            if install {
                self.configuration.refresh_dirty();
                self.request_action(Action::InstallUpdate, ctx);
            }
        }
    }

    fn install_blocker(connected: bool, busy: bool, simulation: bool) -> Option<&'static str> {
        if connected {
            Some("请先失能并断开设备, 再安装更新")
        } else if busy {
            Some("请等待当前任务完成后再安装更新")
        } else if simulation {
            Some("请先停止仿真, 再安装更新")
        } else {
            None
        }
    }


}
