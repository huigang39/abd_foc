mod config;
pub use config::{
    AppearanceMode, DisplayUnits, StudioPaths, StudioPreferences, WorkspaceViewState,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

pub fn ui_shm_file() -> PathBuf {
    if let Some(custom) = std::env::var_os("RTSTUDIO_UI_SHM_FILE").filter(|s| !s.is_empty()) {
        return PathBuf::from(custom);
    }
    let dir = std::env::temp_dir().join("rtstudio");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtstudio-ui.shm")
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobUpdate {
    pub percent: u8,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartupStage {
    StartingServices,
    LoadingProject,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StartupProgress {
    pub stage: StartupStage,
    pub detail: String,
    pub percent: u8,
}

impl StartupProgress {
    pub(crate) fn for_stage(stage: StartupStage) -> Self {
        let (percent, detail) = match stage {
            StartupStage::StartingServices => (35, "正在初始化进程内工程, 通信与示波器引擎..."),
            StartupStage::LoadingProject => (80, "正在加载工程配置与设备状态..."),
            StartupStage::Ready => (100, "就绪"),
        };
        Self {
            stage,
            detail: detail.into(),
            percent,
        }
    }
}

pub(crate) enum FastLinkPoll {
    Unchanged { full_revision: u64 },
    Updated(Value),
}

#[cfg(feature = "rtcode")]
struct CodeBackend(rtcode::service::RtcodeEngine);

#[cfg(feature = "rtcode")]
impl CodeBackend {
    fn start(initial_project: Option<&Path>) -> Result<Self, String> {
        let root = rtcode::commands::resolve_root(&[])?;
        rtcode::service::RtcodeEngine::new_studio(root, initial_project).map(Self)
    }

    fn execute(&self, method: &str, params: &Value) -> Result<Value, String> {
        self.0.execute(method, params)
    }

    fn execute_with_progress(
        &self,
        method: &str,
        params: &Value,
        cb: &(dyn Fn(u8, &str) + Send + Sync),
    ) -> Result<Value, String> {
        self.0.execute_with_progress(method, params, cb)
    }

    fn shutdown(&self) {}
}

#[cfg(not(feature = "rtcode"))]
use std::time::Duration;

#[cfg(not(feature = "rtcode"))]
enum CodeBackend {
    External {
        child: Mutex<Option<std::process::Child>>,
        client: rt_shared::shm::ShmCommandClient,
        shm_path: PathBuf,
    },
    Standalone,
}

#[cfg(not(feature = "rtcode"))]
fn find_external_rtcode_binary() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "rtcode.exe"
    } else {
        "rtcode"
    };
    if let Ok(cur) = std::env::current_exe()
        && let Some(dir) = cur.parent()
    {
        let sibling = dir.join(exe_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(exe_name))
        .find(|candidate| candidate.is_file())
}

#[cfg(not(feature = "rtcode"))]
impl CodeBackend {
    fn start(initial_project: Option<&Path>) -> Result<Self, String> {
        let Some(bin) = find_external_rtcode_binary() else {
            return Ok(Self::Standalone);
        };
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let nonce = SEQ.fetch_add(1, Ordering::Relaxed);
        let shm_path = std::env::temp_dir().join(format!(
            "rtstudio-rtcode-{}-{nonce}.shm",
            std::process::id()
        ));
        let _ = fs::remove_file(&shm_path);
        let mut cmd = std::process::Command::new(bin);
        cmd.arg("shm-worker").arg("--shm").arg(&shm_path);
        if let Some(proj) = initial_project {
            cmd.arg("--project").arg(proj);
        }
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let Ok(mut child) = cmd.spawn() else {
            return Ok(Self::Standalone);
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline {
            if let Ok(client) = rt_shared::shm::ShmCommandClient::open(&shm_path)
                && client.is_alive()
            {
                return Ok(Self::External {
                    child: Mutex::new(Some(child)),
                    client,
                    shm_path,
                });
            }
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(&shm_path);
        Ok(Self::Standalone)
    }

    fn execute(&self, method: &str, params: &Value) -> Result<Value, String> {
        match self {
            Self::External { client, .. } => {
                client.call_action(method, params, Duration::from_secs(30))
            }
            Self::Standalone => match method {
                "server.info" => Ok(serde_json::json!({
                    "tool": "rtcode",
                    "available": false,
                    "version": env!("CARGO_PKG_VERSION"),
                })),
                "project.state" => Ok(serde_json::json!({
                    "tool": "rtcode",
                    "available": false,
                    "revision": 0,
                    "dirty": false,
                    "presets": { "mcus": [], "boards": [], "actuators": [] },
                    "workspaceProjects": [],
                    "buildEnv": { "toolchainsPending": false },
                })),
                _ => Err("当前独立版 rtstudio 未内置 rtcode 固件工程引擎".to_owned()),
            },
        }
    }

    fn execute_with_progress(
        &self,
        method: &str,
        params: &Value,
        cb: &(dyn Fn(u8, &str) + Send + Sync),
    ) -> Result<Value, String> {
        match self {
            Self::External { client, .. } => {
                let mut forward = |pct: u8, detail: &str| cb(pct, detail);
                client.call_action_with_progress(
                    method,
                    params,
                    Duration::from_secs(600),
                    Some(&mut forward),
                )
            }
            Self::Standalone => Err("当前独立版 rtstudio 未内置 rtcode 固件工程引擎".to_owned()),
        }
    }

    fn shutdown(&self) {
        if let Self::External {
            child,
            client,
            shm_path,
        } = self
        {
            let _ = client.call_action(
                "server.shutdown",
                &serde_json::json!({}),
                Duration::from_millis(500),
            );
            if let Ok(mut guard) = child.lock()
                && let Some(mut proc) = guard.take()
            {
                let _ = proc.kill();
                let _ = proc.wait();
            }
            let _ = fs::remove_file(shm_path);
        }
    }
}

struct HostedEngines {
    code: CodeBackend,
    scope: Arc<rtscope::daemon::ScopeEngine>,
    link: rtlink::daemon::LinkEngine,
    shm_stop: Arc<AtomicBool>,
    shm_threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

fn shm_owned_by_other_live_process(path: &Path) -> bool {
    rt_shared::shm::ShmCommandClient::open(path)
        .is_ok_and(|c| c.is_alive() && c.server_pid() != std::process::id())
}

struct CompanionScopeShmSink {
    scope: Arc<rtscope::daemon::ScopeEngine>,
    link: rtlink::daemon::LinkEngine,
}

impl CompanionScopeShmSink {
    fn reject_external_write_if_busy(&self) -> Result<(), String> {
        if self.link.has_active_stream() {
            Err("工作台当前已连接设备, 拒绝外部进程覆盖实时示波器采样流".into())
        } else {
            Ok(())
        }
    }

    fn execute_external_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        if action == "scope.ingest" {
            self.reject_external_write_if_busy()?;
        } else if action == "scope.configure" && self.link.has_active_stream() {
            let sub_action = params["action"].as_str().unwrap_or("");
            let is_external_rtlink_reset = (sub_action == "clear" && params["quiet"] == true)
                || sub_action == "open_model"
                || (params["background"] != true
                    && (params.get("path").is_some() || params.get("profile").is_some()));
            if is_external_rtlink_reset {
                return Err("工作台当前已连接设备, 拒绝外部进程重置实时示波器配置".into());
            }
        }
        self.scope.execute(action, params)
    }
}

impl rt_shared::shm::SampleSink for CompanionScopeShmSink {
    fn ingest_rows(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[rt_shared::contracts::SampleChannelMeta]>,
        row_stride: usize,
        flat_rows: &[f64],
    ) -> Result<(), String> {
        self.reject_external_write_if_busy()?;
        rt_shared::shm::SampleSink::ingest_rows(
            self.scope.as_ref(),
            channel_version,
            seq,
            channels,
            row_stride,
            flat_rows,
        )
    }

    fn dispatch_action(&self, action: &str, params: Value) {
        let _ = self.execute_external_action(action, &params);
    }
}

impl HostedEngines {
    fn start(
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
        expose_companion_shm: bool,
    ) -> Result<Self, String> {
        let code = CodeBackend::start(initial_project)?;
        let scope = Arc::new(rtscope::daemon::ScopeEngine::new(16_777_216, 10.0));
        let sink: Arc<dyn rt_shared::shm::SampleSink> = Arc::clone(&scope) as _;
        let link = rtlink::daemon::LinkEngine::start(
            rtlink::daemon::LinkEngineOptions {
                profile_path: initial_profile.map(Path::to_path_buf),
                ephemeral_prefs: !expose_companion_shm,
                ..Default::default()
            },
            Some(sink),
        );

        let shm_stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        if expose_companion_shm {
            let scope_shm = rtscope::daemon::daemon_shm_file();
            if !shm_owned_by_other_live_process(&scope_shm)
                && let Ok(server) = rt_shared::shm::ShmCommandServer::create(&scope_shm)
            {
                let stop = Arc::clone(&shm_stop);
                let guarded_scope = CompanionScopeShmSink {
                    scope: Arc::clone(&scope),
                    link: link.clone(),
                };
                if let Ok(th) = std::thread::Builder::new()
                    .name("rtstudio-scope-shm".into())
                    .spawn(move || {
                        server.serve_actions_with_samples(
                            &stop,
                            &guarded_scope,
                            |action, params, _| {
                                guarded_scope.execute_external_action(action, params)
                            },
                        );
                        server.shutdown();
                        let _ = fs::remove_file(&scope_shm);
                    })
                {
                    threads.push(th);
                }
            }

            let link_shm = rtlink::daemon::daemon_shm_file();
            if !shm_owned_by_other_live_process(&link_shm)
                && let Ok(server) = rt_shared::shm::ShmCommandServer::create(&link_shm)
            {
                let stop = Arc::clone(&shm_stop);
                let link_ref = link.clone();
                if let Ok(th) = std::thread::Builder::new()
                    .name("rtstudio-link-shm".into())
                    .spawn(move || {
                        server.serve_actions(&stop, |action, params, progress| {
                            link_ref.execute_with_progress(action, params, progress)
                        });
                        server.shutdown();
                        let _ = fs::remove_file(&link_shm);
                    })
                {
                    threads.push(th);
                }
            }
        }

        Ok(Self {
            code,
            scope,
            link,
            shm_stop,
            shm_threads: Mutex::new(threads),
        })
    }

    fn shutdown(&self) {
        self.shm_stop.store(true, Ordering::Release);
        self.code.shutdown();
        self.link.shutdown();
        self.scope.shutdown();
        if let Ok(mut handles) = self.shm_threads.lock() {
            for th in handles.drain(..) {
                let _ = th.join();
            }
        }
    }
}

pub struct CliOrchestrator {
    engines: RwLock<Option<Arc<HostedEngines>>>,
    last_fast_snapshot: Mutex<Option<Arc<Value>>>,
    last_clear_seq: AtomicU64,
    ui_shm_stop: Mutex<Option<Arc<AtomicBool>>>,
    ui_shm_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Drop for CliOrchestrator {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CliOrchestrator {
    pub fn empty() -> Self {
        Self {
            engines: RwLock::new(None),
            last_fast_snapshot: Mutex::new(None),
            last_clear_seq: AtomicU64::new(0),
            ui_shm_stop: Mutex::new(None),
            ui_shm_thread: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(initial_project: Option<&Path>, initial_profile: Option<&Path>) -> Self {
        let hosted = Arc::new(
            HostedEngines::start(initial_project, initial_profile, false).expect("HostedEngines"),
        );
        let orch = Self::empty();
        *orch.engines.write().unwrap() = Some(hosted);
        orch
    }

    pub(crate) fn register_ui_shm(
        &self,
        stop: Arc<AtomicBool>,
        handle: std::thread::JoinHandle<()>,
    ) {
        if let Ok(mut guard) = self.ui_shm_stop.lock() {
            *guard = Some(stop);
        }
        if let Ok(mut guard) = self.ui_shm_thread.lock() {
            *guard = Some(handle);
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut stop_guard) = self.ui_shm_stop.lock()
            && let Some(stop) = stop_guard.take()
        {
            stop.store(true, Ordering::Release);
        }
        if let Ok(mut th_guard) = self.ui_shm_thread.lock()
            && let Some(th) = th_guard.take()
        {
            let _ = th.join();
        }
        let prev = self
            .engines
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Ok(mut fast) = self.last_fast_snapshot.lock() {
            *fast = None;
        }
        self.last_clear_seq.store(0, Ordering::Release);
        if let Some(hosted) = prev {
            hosted.shutdown();
        }
    }

    pub(crate) fn connect_or_spawn_all(
        &self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
        progress: impl Fn(StartupProgress),
    ) -> Result<(), String> {
        progress(StartupProgress::for_stage(StartupStage::StartingServices));
        let next = Arc::new(HostedEngines::start(
            initial_project,
            initial_profile,
            true,
        )?);
        let prev = self
            .engines
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .replace(next);
        if let Ok(mut fast) = self.last_fast_snapshot.lock() {
            *fast = None;
        }
        self.last_clear_seq.store(0, Ordering::Release);
        if let Some(old) = prev {
            old.shutdown();
        }
        Ok(())
    }

    fn hosted(&self) -> Result<Arc<HostedEngines>, String> {
        self.engines
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| "工作台引擎尚未初始化".to_owned())
    }

    pub fn call(&self, provider: &str, method: &str, params: Value) -> Result<Value, String> {
        let hosted = self.hosted()?;
        match provider {
            "rtcode" => hosted.code.execute(method, &params),
            "rtlink" => hosted.link.execute(method, &params),
            "rtscope" => hosted.scope.execute(method, &params),
            _ => Err(format!("未知服务提供者: {provider}")),
        }
    }

    pub fn run_job(
        &self,
        method: &str,
        params: Value,
        updates: &std::sync::mpsc::Sender<JobUpdate>,
    ) -> Result<Value, String> {
        let hosted = self.hosted()?;
        let cb = |percent: u8, detail: &str| {
            let _ = updates.send(JobUpdate {
                percent,
                detail: detail.to_owned(),
            });
        };
        match method {
            "project.generate" | "project.build" => hosted
                .code
                .execute_with_progress(method, &params, &cb)
                .map_err(|err| {
                    crate::ui::terminal::build_diagnostics::message(
                        &err,
                        crate::ui::terminal::Lang::Zh,
                    )
                }),
            "update.transfer" | "device.erase_backup" => {
                hosted.link.execute_with_progress(method, &params, &cb)
            }
            _ => Err("此操作不支持进度通知".into()),
        }
    }

    pub(crate) fn poll_fast_link(&self) -> Option<FastLinkPoll> {
        let hosted = self.hosted().ok()?;
        let snap = hosted.link.poll_fast_snapshot().ok()?;
        let mut prev_guard = self.last_fast_snapshot.lock().ok()?;
        if prev_guard
            .as_ref()
            .is_some_and(|prev| Arc::ptr_eq(prev, &snap))
        {
            return Some(FastLinkPoll::Unchanged {
                full_revision: snap["fullRevision"].as_u64().unwrap_or(0),
            });
        }
        *prev_guard = Some(Arc::clone(&snap));
        Some(FastLinkPoll::Updated((*snap).clone()))
    }

    pub(crate) fn poll_samples(
        &self,
        since: u64,
        revision: Option<u64>,
    ) -> Option<crate::ui::state::SampleDelta> {
        let hosted = self.hosted().ok()?;
        let seen_clear = (since > 0).then(|| self.last_clear_seq.load(Ordering::Acquire));
        let delta = hosted
            .scope
            .read_samples_delta(since, seen_clear, revision, 65_536)
            .ok()?;
        self.last_clear_seq
            .store(delta.clear_seq, Ordering::Release);
        Some(crate::ui::state::SampleDelta::from_engine(delta))
    }

    pub fn try_call_nonblocking(
        &self,
        provider: &str,
        method: &str,
        params: Value,
    ) -> Option<Value> {
        self.call(provider, method, params).ok()
    }
}

pub type SharedOrchestrator = Arc<CliOrchestrator>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn in_process_orchestrator_connects_rtcode_rtlink_and_rtscope_directly_in_memory() {
        let hosted = Arc::new(HostedEngines::start(None, None, false).unwrap());
        let orch = CliOrchestrator::empty();
        *orch.engines.write().unwrap() = Some(hosted);

        let code_info = orch.call("rtcode", "server.info", json!({})).unwrap();
        assert_eq!(code_info["tool"], "rtcode");

        let link_info = orch.call("rtlink", "daemon.info", json!({})).unwrap();
        assert_eq!(link_info["tool"], "rtlink");

        let scope_info = orch.call("rtscope", "daemon.info", json!({})).unwrap();
        assert_eq!(scope_info["tool"], "rtscope");

        let first_poll = orch.poll_fast_link().unwrap();
        assert!(matches!(first_poll, FastLinkPoll::Updated(_)));
        let mut saw_unchanged = false;
        for _ in 0..8 {
            if matches!(
                orch.poll_fast_link().unwrap(),
                FastLinkPoll::Unchanged { .. }
            ) {
                saw_unchanged = true;
                break;
            }
        }
        assert!(saw_unchanged);

        orch.shutdown();
    }

    #[test]
    fn companion_scope_shm_blocks_external_hijack_while_in_process_link_is_connected() {
        use rt_shared::contracts::SampleChannelMeta;
        use rt_shared::shm::SampleSink;

        let hosted = Arc::new(HostedEngines::start(None, None, false).unwrap());
        let guard = CompanionScopeShmSink {
            scope: Arc::clone(&hosted.scope),
            link: hosted.link.clone(),
        };

        let ext_ch = [SampleChannelMeta {
            name: "ext_v".into(),
            unit: "V".into(),
        }];
        assert!(
            guard
                .ingest_rows(1, 1, Some(&ext_ch), 2, &[0.01, 3.3])
                .is_ok()
        );

        hosted
            .link
            .execute("device.configure", &json!({"transport": "virtual"}))
            .unwrap();
        hosted
            .link
            .execute("device.connect", &json!({"deviceSn": "GUARD-SIL-01"}))
            .unwrap();
        assert!(hosted.link.has_active_stream());

        assert!(
            guard
                .ingest_rows(1, 2, Some(&ext_ch), 2, &[0.02, 5.0])
                .is_err()
        );
        assert!(
            guard
                .execute_external_action(
                    "scope.ingest",
                    &json!({"t": 0.02, "channels": ["ext_v"], "values": [5.0]}),
                )
                .is_err()
        );
        assert!(
            guard
                .execute_external_action(
                    "scope.configure",
                    &json!({"action": "clear", "quiet": true}),
                )
                .is_err()
        );
        assert!(
            guard
                .execute_external_action("scope.read", &json!({"summaryOnly": true}))
                .is_ok()
        );

        hosted.shutdown();
    }
}
