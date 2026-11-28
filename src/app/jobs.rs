use super::{BuildProgress, Workbench};
use crate::navigation::Mode;
use eframe::egui;
use rtcore::Project;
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
    Saved(PathBuf, String),
    Loaded(PathBuf, Box<Project>),
    Exported(PathBuf),
    Built {
        hex: PathBuf,
        digest: String,
        usage: Option<codeforge::FlashUsage>,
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
        ctx: &egui::Context,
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
            let _ = self.tx.send(Outcome::Failed(rtcore::diagnostics::message(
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
    pub(super) fn apply(&mut self, mode: Mode, outcome: Outcome, ctx: &egui::Context) {
        match outcome {
            Outcome::SymbolsLoaded(path, symbols) => self.apply_symbols(path, symbols),
            Outcome::EsiLoaded(path, esi) => {
                let count = esi.devices.len();
                super::ethercat::merge_esi(&mut self.ethercat.esi, esi);
                self.ethercat.esi_files.retain(|p| p != &path);
                self.ethercat.esi_files.push(path);
                if self.ethercat.esi_files.len() > 32 {
                    self.ethercat.esi_files.remove(0);
                }
                self.save_ethercat_preferences();
                self.runtime_message(format!("已导入 {count} 个设备型号"), false);
            }
            Outcome::EthercatAdapters(adapters) => {
                self.ethercat.adapters = adapters;
                if !self
                    .ethercat
                    .adapters
                    .iter()
                    .any(|a| a.name == self.ethercat.interface)
                {
                    self.ethercat.interface = self
                        .ethercat
                        .adapters
                        .first()
                        .map(|a| a.name.clone())
                        .unwrap_or_default();
                }
            }
            Outcome::OtaFile(path, hash, bytes, preview) => {
                self.ethercat.remote_name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.ethercat.firmware = Some(path);
                self.ethercat.firmware_hash = hash;
                self.ethercat.firmware_bytes = bytes;
                self.ethercat.firmware_preview = preview;
            }
            Outcome::EnvironmentChecked(checks, toolchains) => {
                self.toolchains = toolchains;
                self.toolchains_scanning = false;
                self.environment_checks = Some(checks);
            }
            Outcome::Saved(path, digest) => {
                self.path = Some(path.clone());
                self.remember_project_on_exit = true;
                self.saved_digest = digest;
                self.dirty = self.project.digest() != self.saved_digest;
                self.message(rtcore::tr!("project.saved", path = path.display()), false);
                if let Some(action) = self.after_save.take() {
                    if self.dirty {
                        self.pending = Some(action);
                    } else {
                        self.perform(action, ctx);
                    }
                }
            }
            Outcome::Loaded(path, project) => {
                self.replace_project(*project, Some(path), false);
                self.message(rtcore::tr!("workbench.project_opened"), false);
            }
            Outcome::Exported(path) => {
                self.message_in(
                    mode,
                    rtcore::tr!("workbench.exported_path", path = path.display()),
                    false,
                );
            }
            Outcome::Built {
                hex,
                digest,
                usage,
                archive_error,
            } => {
                self.refresh_firmware_history();
                if digest == rtstore::firmware::fingerprint(&self.project) {
                    self.flash.file = Some(hex.clone());
                    self.flash.built_digest = Some(digest.clone());
                    self.flash.history = self
                        .firmware_history
                        .iter()
                        .find(|r| {
                            r.hex(&rtstore::firmware::directory()).ok().as_ref() == Some(&hex)
                        })
                        .cloned();
                    self.flash.options.device = rtlink::jlink::Target::for_mcu(
                        self.project.document()["target"]["mcu"]
                            .as_str()
                            .unwrap_or(""),
                    )
                    .device()
                    .into();
                    self.firmware_hex = Some(hex.clone());
                    self.firmware_digest = Some(digest);
                    self.firmware_usage = usage;
                    self.message(
                        rtcore::tr!("build.firmware_ready", path = hex.display()),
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
                self.message(
                    rtcore::tr!("build.firmware_generated", path = dir.display()),
                    false,
                );
            }
            Outcome::Flashed(script) => {
                self.message(
                    rtcore::tr!("build.firmware_flashed", path = script.display()),
                    false,
                );
            }
            Outcome::FlashFile(path) => {
                self.flash.history = None;
                self.flash.file = Some(path);
                self.flash.built_digest = None;
                self.flash.address.clear();
            }
            Outcome::FlashProbes(probes) => {
                self.flash.set_probes(probes);
                if self.flash.probes.is_empty() {
                    self.message("未找到 J-Link，请检查 USB 连接和驱动。", true);
                }
            }
            Outcome::Cancelled => self.after_save = None,
            Outcome::Failed(error) => {
                self.toolchains_scanning = false;
                self.after_save = None;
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
        Outcome::Failed(rtcore::diagnostics::message(
            format!("{title}意外中断。"),
            "请重试；如果仍然失败，请复制技术详情以便排查。",
            detail,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_jobs_keep_their_origin_when_the_other_page_is_visible() {
        for origin in [Mode::Configure, Mode::Operate] {
            let other = if origin == Mode::Configure {
                Mode::Operate
            } else {
                Mode::Configure
            };
            let mut jobs = Jobs::new();
            jobs.spawn(
                origin,
                &egui::Context::default(),
                "测试任务",
                None,
                None,
                || Outcome::Failed("任务失败".into()),
            );
            assert_eq!(jobs.title(origin), Some("测试任务"));
            assert_eq!(jobs.title(other), None);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                let results = jobs.poll();
                if let Some((mode, outcome)) = results.first() {
                    assert_eq!(*mode, origin);
                    assert!(matches!(outcome, Outcome::Failed(_)));
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn panicking_tasks_finish_with_a_recoverable_error() {
        let outcome = run_task("编译", || panic!("broken worker"));
        let Outcome::Failed(message) = outcome else {
            panic!("expected failure")
        };
        assert!(message.contains("编译意外中断"));
        assert!(message.contains("broken worker"));
    }
}
