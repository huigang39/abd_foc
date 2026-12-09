use super::{BuildProgress, Workbench};
use crate::gui;
use crate::navigation::Mode;
use abd_core::Project;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};

pub enum Outcome {
    SymbolsLoaded(PathBuf, rtlink::jlink::symbols::Symbols),
    EsiLoaded(PathBuf, rtlink::ethercat::Esi),
    EthercatAdapters(Vec<rtlink::ethercat::Adapter>),
    OtaFile(
        PathBuf,
        String,
        usize,
        Option<rtlink::ethercat::update::ImageInfo>,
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
                format!("无法开始{title}。"),
                "请关闭不需要的程序后重试。",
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
    pub(super) fn apply(&mut self, mode: Mode, outcome: Outcome, ctx: &gui::Context) {
        match outcome {
            Outcome::LayerPackage(layer, package) => self.apply_layer_package(layer, package),
            Outcome::SymbolsLoaded(path, symbols) => self.apply_symbols(path, symbols),
            Outcome::EsiLoaded(path, esi) => {
                let count = esi.devices.len();
                super::ethercat::merge_esi(&mut self.runtime.ethercat.esi, esi);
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
                    self.build.flash.options.device = rtlink::jlink::Target::for_mcu(
                        self.configuration.project.document()["target"]["mcu"]
                            .as_str()
                            .unwrap_or(""),
                    )
                    .device()
                    .into();
                    self.build.firmware_hex = Some(hex.clone());
                    self.build.symbols = super::firmware::symbol_files(&hex);
                    self.runtime.jlink.symbols_resolved = false;
                    self.build.firmware_digest = Some(digest);
                    self.build.firmware_usage = usage;
                    self.message(
                        abd_core::tr!("build.firmware_ready", path = hex.display()),
                        false,
                    );
                } else {
                    self.message("编译成功，可在固件历史中选择。本工程配置已变化。", false);
                }
                if let Some(error) = archive_error {
                    self.message(format!("编译成功，但历史归档失败：{error}"), true);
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
                    self.message("未找到 J-Link，请检查 USB 连接和驱动。", true);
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
            format!("{title}意外中断。"),
            "请重试；如果仍然失败，请复制详情以便排查。",
            detail,
        ))
    })
}


