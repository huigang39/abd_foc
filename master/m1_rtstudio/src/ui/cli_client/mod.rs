mod config;
mod discovery;
mod rpc;
mod workspace;
pub use config::{
    AppearanceMode, DiscoveredTools, StudioPreferences, ToolPathsConfig, WorkspaceViewState,
};
use discovery::*;
pub use rpc::JobUpdate;
use rpc::ProviderEndpoint;
pub use rpc::rpc_call_port;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU16, AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartupStage {
    CheckingTools,
    WaitingForCargo,
    BuildingTools,
    StartingServices,
    LoadingProject,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StartupProgress {
    pub stage: StartupStage,
    pub detail: String,
    pub percent: u8,
    pub compiled: usize,
    pub recent_lines: Vec<String>,
}

impl StartupProgress {
    pub(crate) fn for_stage(stage: StartupStage) -> Self {
        let (percent, detail) = match stage {
            StartupStage::CheckingTools => (5, "正在检查配套工具状态..."),
            StartupStage::WaitingForCargo => (10, "正在等待 Cargo 释放文件锁..."),
            StartupStage::BuildingTools => (12, "正在准备编译配套工具..."),
            StartupStage::StartingServices => {
                (92, "正在启动 rtcode / rtlink / rtscope 后台服务...")
            }
            StartupStage::LoadingProject => (96, "正在加载工程配置与设备状态..."),
            StartupStage::Ready => (100, "就绪"),
        };
        Self {
            stage,
            detail: detail.into(),
            percent,
            compiled: 0,
            recent_lines: Vec::new(),
        }
    }
}

pub struct CliOrchestrator {
    config: RwLock<ToolPathsConfig>,
    discovered: RwLock<DiscoveredTools>,
    rtcode_ep: Mutex<ProviderEndpoint>,
    rtlink_ep: Mutex<ProviderEndpoint>,
    rtscope_ep: Mutex<ProviderEndpoint>,
    rtlink_port: AtomicU16,
    children: Mutex<Vec<Child>>,
    runtime_dir: Mutex<Option<tempfile::TempDir>>,
}

impl Drop for CliOrchestrator {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CliOrchestrator {
    pub fn empty() -> Self {
        Self {
            config: RwLock::new(ToolPathsConfig::load()),
            discovered: RwLock::new(DiscoveredTools::default()),
            rtcode_ep: Mutex::new(ProviderEndpoint::new(None)),
            rtlink_ep: Mutex::new(ProviderEndpoint::new(Some(
                std::env::temp_dir().join(RTLINK_DISCOVERY),
            ))),
            rtscope_ep: Mutex::new(ProviderEndpoint::new(Some(
                std::env::temp_dir().join(RTSCOPE_DISCOVERY),
            ))),
            rtlink_port: AtomicU16::new(0),
            children: Mutex::new(Vec::new()),
            runtime_dir: Mutex::new(None),
        }
    }

    pub fn config(&self) -> ToolPathsConfig {
        self.config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn discovered(&self) -> DiscoveredTools {
        self.discovered
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_tool_path(
        &self,
        tool_name: &str,
        custom_path: Option<String>,
    ) -> Result<(), String> {
        let mut cfg = self.config.write().unwrap_or_else(|e| e.into_inner());
        match tool_name {
            "rtcode" => cfg.rtcode = custom_path,
            "rtlink" => cfg.rtlink = custom_path,
            "rtscope" => cfg.rtscope = custom_path,
            _ => {}
        }
        cfg.save()
    }

    pub fn shutdown(&self) {
        let mut runtime = self.runtime_dir.lock().unwrap_or_else(|e| e.into_inner());
        self.shutdown_inner();
        *runtime = None;
    }

    fn shutdown_inner(&self) {
        let mut owned_any = false;
        let atomic_link_port = self.rtlink_port.swap(0, Ordering::AcqRel);
        if atomic_link_port != 0 {
            owned_any = true;
            let _ = rpc_call_port(atomic_link_port, "device.disconnect", json!({}));
            std::thread::sleep(Duration::from_millis(45));
            let _ = rpc_call_port(atomic_link_port, "server.shutdown", json!({}));
        }
        if let Ok(mut ep) = self.rtlink_ep.try_lock() {
            if let Some(port) = ep.port
                && port != atomic_link_port
            {
                owned_any = true;
                let _ = rpc_call_port(port, "device.disconnect", json!({}));
                std::thread::sleep(Duration::from_millis(45));
                let _ = rpc_call_port(port, "server.shutdown", json!({}));
            }
            ep.reset();
        }
        if let Ok(mut ep) = self.rtscope_ep.lock() {
            if let Some(port) = ep.port {
                owned_any = true;
                let _ = rpc_call_port(port, "server.shutdown", json!({}));
            }
            ep.reset();
        }
        if let Ok(mut ep) = self.rtcode_ep.lock() {
            if ep.port.is_some() {
                owned_any = true;
            }
            ep.reset();
        }
        if let Ok(mut kids) = self.children.lock() {
            if !kids.is_empty() {
                owned_any = true;
            }
            for child in kids.iter_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            kids.clear();
        }
        if owned_any {
            let _ = fs::remove_file(std::env::temp_dir().join(RTLINK_DISCOVERY));
            let _ = fs::remove_file(std::env::temp_dir().join(RTSCOPE_DISCOVERY));
        }
    }

    pub fn reconnect(&self) -> Result<(), String> {
        let mut runtime = self.runtime_dir.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = self.config();
        let next = workspace::prepare(&cfg, |_| {})?;
        self.shutdown_inner();
        *runtime = next;
        self.connect_or_spawn_all_inner(
            None,
            None,
            cfg,
            runtime.as_ref().map(tempfile::TempDir::path),
        );
        Ok(())
    }

    fn spawn_tool(&self, binary: Option<&Path>, args: &[String]) -> Option<u16> {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        let (port, child) = spawn_daemon_for_port(binary?, &args)?;
        self.children
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(child);
        Some(port)
    }

    pub(crate) fn connect_or_spawn_all(
        &self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
        progress: impl Fn(StartupProgress),
    ) -> Result<(), String> {
        let mut runtime = self.runtime_dir.lock().unwrap_or_else(|e| e.into_inner());
        let cfg = self.config();
        *runtime = workspace::prepare(&cfg, &progress)?;
        progress(StartupProgress::for_stage(StartupStage::StartingServices));
        self.connect_or_spawn_all_inner(
            initial_project,
            initial_profile,
            cfg,
            runtime.as_ref().map(tempfile::TempDir::path),
        );
        Ok(())
    }

    fn connect_or_spawn_all_inner(
        &self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
        cfg: ToolPathsConfig,
        runtime: Option<&Path>,
    ) {
        let scope_disc = std::env::temp_dir().join(RTSCOPE_DISCOVERY);
        let link_disc = std::env::temp_dir().join(RTLINK_DISCOVERY);

        let rtcode_bin = resolve_binary("rtcode", cfg.rtcode.as_deref(), runtime);
        let rtlink_bin = resolve_binary("rtlink", cfg.rtlink.as_deref(), runtime);
        let rtscope_bin = resolve_binary("rtscope", cfg.rtscope.as_deref(), runtime);

        let (rtcode_port, rtscope_port, rtlink_port) = std::thread::scope(|scope| {
            let code = scope.spawn(|| {
                let mut args = vec!["serve".to_owned(), "--port".to_owned(), "0".to_owned()];
                if let Some(path) = initial_project {
                    args.extend(["--project".to_owned(), path.display().to_string()]);
                }
                self.spawn_tool(rtcode_bin.as_deref(), &args)
            });
            shutdown_discovery_daemon(&link_disc);
            shutdown_discovery_daemon(&scope_disc);
            let scope_port = self.spawn_tool(
                rtscope_bin.as_deref(),
                &["daemon".into(), "--port".into(), "0".into()],
            );
            let mut args = vec!["daemon".to_owned(), "--port".to_owned(), "0".to_owned()];
            if let Some(port) = scope_port {
                args.extend(["--scope-port".to_owned(), port.to_string()]);
            }
            if let Some(path) = initial_profile {
                args.extend(["--profile".to_owned(), path.display().to_string()]);
            }
            let link_port = self.spawn_tool(rtlink_bin.as_deref(), &args);
            (code.join().unwrap_or_default(), scope_port, link_port)
        });

        self.rtscope_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(rtscope_port);
        self.rtlink_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(rtlink_port);
        self.rtlink_port
            .store(rtlink_port.unwrap_or(0), Ordering::Release);
        self.rtcode_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(rtcode_port);

        let new_disc = DiscoveredTools {
            rtcode_bin,
            rtlink_bin,
            rtscope_bin,
            rtcode_port,
            rtlink_port,
            rtscope_port,
        };
        *self.discovered.write().unwrap_or_else(|e| e.into_inner()) = new_disc;
    }

    fn endpoint(&self, provider: &str) -> Option<&Mutex<ProviderEndpoint>> {
        match provider {
            "rtcode" => Some(&self.rtcode_ep),
            "rtlink" => Some(&self.rtlink_ep),
            "rtscope" => Some(&self.rtscope_ep),
            _ => None,
        }
    }

    pub fn call(&self, provider: &str, method: &str, params: Value) -> Result<Value, String> {
        if provider == "rtlink"
            && (method.starts_with("sdo.")
                || matches!(
                    method,
                    "device.disable" | "device.disconnect" | "device.clear_fault"
                ))
        {
            let port = self.rtlink_port.load(Ordering::Acquire);
            if port != 0 {
                return rpc_call_port(port, method, params);
            }
        }
        let mut ep = self
            .endpoint(provider)
            .ok_or_else(|| format!("未知服务提供者: {provider}"))?
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let res = ep.call(provider, method, params);
        let cur_port = ep.port;
        drop(ep);
        if provider == "rtlink" {
            self.rtlink_port
                .store(cur_port.unwrap_or(0), Ordering::Release);
        }
        if let Ok(mut d) = self.discovered.try_write() {
            match provider {
                "rtcode" => d.rtcode_port = cur_port,
                "rtlink" => d.rtlink_port = cur_port,
                "rtscope" => d.rtscope_port = cur_port,
                _ => {}
            }
        }
        res
    }

    pub(crate) fn poll_samples(
        &self,
        since: u64,
        revision: Option<u64>,
    ) -> Option<crate::ui::state::SampleDelta> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Response {
            result: crate::ui::state::SampleDelta,
        }
        let params = json!({
            "view": "samples",
            "sinceSeq": since,
            "knownRevision": revision,
            "format": "b64",
            "maxRows": 32768
        });
        let line = self
            .rtscope_ep
            .try_lock()
            .ok()?
            .request("rtscope", "scope.read", params)
            .ok()?;
        let response: Response = serde_json::from_str(&line).ok()?;
        Some(response.result)
    }

    pub fn try_call_nonblocking(
        &self,
        provider: &str,
        method: &str,
        params: Value,
    ) -> Option<Value> {
        self.endpoint(provider)?
            .try_lock()
            .ok()?
            .call(provider, method, params)
            .ok()
    }
}

pub type SharedOrchestrator = Arc<CliOrchestrator>;
