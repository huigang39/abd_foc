mod install;
pub mod manifest;
mod network;

use crate::gui;
use manifest::{CURRENT_VERSION, DEFAULT_SOURCE, Release};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub source: String,
    pub automatic: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            source: DEFAULT_SOURCE.into(),
            automatic: true,
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("无法读取更新设置：{e}")),
    };
    if metadata.len() > 16 * 1024 {
        return Err("更新设置文件过大。".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("无法读取更新设置：{e}"))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(bytes)
        .map(Some)
        .map_err(|e| format!("更新设置损坏：{e}"))
}

fn preferences_path() -> PathBuf {
    abd_core::paths::data_directory().join("app-update.json")
}

impl Preferences {
    fn load() -> Result<Self, String> {
        let mut preferences = Self::default();
        if let Some(executable) = std::env::current_exe().ok()
            && let Some(directory) = executable.parent()
            && let Some(bundled) = read_json::<Self>(&directory.join("update-source.json"))?
        {
            preferences = bundled;
        }
        if let Some(saved) = read_json(&preferences_path())? {
            preferences = saved;
        }
        if let Ok(source) = std::env::var("ABD_FOC_UPDATE_URL")
            && !source.trim().is_empty()
        {
            preferences.source = source;
        }
        manifest::validate_url(&preferences.source)?;
        Ok(preferences)
    }

    pub fn save(&self) -> Result<(), String> {
        manifest::validate_url(&self.source)?;
        crate::store::write_atomic(
            &preferences_path(),
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
    }
}

#[derive(Clone)]
pub struct Downloaded {
    pub path: PathBuf,
    pub release: Release,
}

pub enum Status {
    Idle,
    Checking,
    Current,
    Available,
    Downloading(u64),
    Ready,
    Cancelled,
    Error(String),
}

enum Event {
    Checked(Result<Option<Release>, String>),
    Progress(u64),
    Downloaded(Release, Result<PathBuf, String>),
}

struct Task {
    receiver: Receiver<Event>,
    cancelled: Arc<AtomicBool>,
}

pub struct Updater {
    pub preferences: Preferences,
    pub status: Status,
    pub latest: Option<Release>,
    pub downloaded: Option<Downloaded>,
    pub automatic_pending: bool,
    task: Option<Task>,
}

impl Updater {
    pub fn new(automatic_allowed: bool) -> Self {
        let loaded = Preferences::load();
        let automatic_pending = automatic_allowed && loaded.is_ok();
        let (preferences, status) = match loaded {
            Ok(preferences) => (preferences, Status::Idle),
            Err(error) => (Preferences::default(), Status::Error(error)),
        };
        Self {
            preferences,
            status,
            latest: None,
            downloaded: None,
            task: None,
            automatic_pending,
        }
    }

    pub fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn check(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        self.automatic_pending = false;
        self.latest = None;
        self.downloaded = None;
        self.status = Status::Checking;
        let source = self.preferences.source.clone();
        self.spawn(ctx, move |sender, _, _| {
            let _ = sender.send(Event::Checked(network::check(&source)));
        });
    }

    pub fn download(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        let Some(release) = self.latest.clone() else {
            return;
        };
        self.downloaded = None;
        self.status = Status::Downloading(0);
        let directory = abd_core::paths::data_directory().join("updates/packages");
        self.spawn(ctx, move |sender, cancel, ctx| {
            let result = network::download(&release, &directory, &cancel, |bytes| {
                let _ = sender.send(Event::Progress(bytes));
                ctx.request_repaint();
            });
            let _ = sender.send(Event::Downloaded(release, result));
        });
    }

    fn spawn(
        &mut self,
        ctx: &gui::Context,
        work: impl FnOnce(mpsc::Sender<Event>, Arc<AtomicBool>, gui::Context) + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        let context = ctx.clone();
        match std::thread::Builder::new()
            .name("app-update".into())
            .spawn(move || {
                work(sender, cancel, context.clone());
                context.request_repaint();
            }) {
            Ok(_) => {
                self.task = Some(Task {
                    receiver,
                    cancelled,
                })
            }
            Err(e) => self.status = Status::Error(format!("无法启动更新任务：{e}")),
        }
    }

    pub fn cancel(&self) {
        if let Some(task) = &self.task {
            task.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub fn poll(&mut self) {
        while let Some(task) = &self.task {
            let event = match task.receiver.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.task = None;
                    self.status = Status::Error("更新任务意外结束，请重试。".into());
                    break;
                }
            };
            match event {
                Event::Progress(bytes) => self.status = Status::Downloading(bytes),
                Event::Checked(result) => {
                    self.task = None;
                    match result {
                        Ok(Some(release)) => {
                            self.latest = Some(release);
                            self.status = Status::Available;
                        }
                        Ok(None) => self.status = Status::Current,
                        Err(error) => self.status = Status::Error(error),
                    }
                }
                Event::Downloaded(release, result) => {
                    let cancelled = task.cancelled.load(Ordering::Relaxed);
                    self.task = None;
                    self.status = if cancelled {
                        Status::Cancelled
                    } else {
                        match result {
                            Ok(path) => {
                                self.downloaded = Some(Downloaded { path, release });
                                Status::Ready
                            }
                            Err(error) => Status::Error(error),
                        }
                    };
                }
            }
        }
    }

    pub fn install(&mut self) -> Result<(), String> {
        let downloaded = self.downloaded.as_ref().ok_or("请先下载更新。")?;
        if !downloaded
            .release
            .version
            .cmp_precedence(&semver::Version::parse(CURRENT_VERSION).unwrap())
            .is_gt()
        {
            return Err("该安装包不是更新版本。".into());
        }
        install::launch(downloaded)
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn installed() -> bool {
    install::installed_directory().is_some()
}


