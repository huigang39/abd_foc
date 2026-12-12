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
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

static NEXT_RPC_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPathsConfig {
    pub rtcode: Option<String>,
    pub rtlink: Option<String>,
    pub rtscope: Option<String>,
}

impl ToolPathsConfig {
    pub fn config_dir() -> PathBuf {
        let base = if cfg!(target_os = "macos") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|h| h.join("Library").join("Application Support"))
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("APPDATA"))
                .map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .map(|h| h.join(".config"))
                })
        };

        let dir = base
            .unwrap_or_else(std::env::temp_dir)
            .join("rtstudio");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn config_file() -> PathBuf {
        Self::config_dir().join("tools.json")
    }

    pub fn load() -> Self {
        fs::read(Self::config_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(Self::config_file(), bytes).map_err(|e| e.to_string())
    }

    pub fn dock_layouts_file() -> PathBuf {
        Self::config_dir().join("dock_layouts.json")
    }

    pub fn load_dock_layouts() -> Value {
        fs::read(Self::dock_layouts_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| json!({}))
    }

    pub fn save_dock_layouts(doc: &Value) {
        if let Ok(bytes) = serde_json::to_vec_pretty(doc) {
            let _ = fs::write(Self::dock_layouts_file(), bytes);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveredTools {
    pub rtcode_bin: Option<PathBuf>,
    pub rtlink_bin: Option<PathBuf>,
    pub rtscope_bin: Option<PathBuf>,
    pub rtcode_port: Option<u16>,
    pub rtlink_port: Option<u16>,
    pub rtscope_port: Option<u16>,
}

struct LiveRpcStream {
    port: u16,
    writer: TcpStream,
    reader: BufReader<TcpStream>,
}

impl LiveRpcStream {
    fn connect(port: u16) -> Result<Self, String> {
        let writer = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(450),
        )
        .map_err(|e| format!("连接本地端口 127.0.0.1:{port} 失败: {e}"))?;
        let _ = writer.set_nodelay(true);
        let _ = writer.set_read_timeout(Some(Duration::from_secs(300)));
        let _ = writer.set_write_timeout(Some(Duration::from_secs(10)));
        let reader_stream = writer
            .try_clone()
            .map_err(|e| format!("克隆本地 RPC 套接字失败: {e}"))?;
        Ok(Self {
            port,
            writer,
            reader: BufReader::new(reader_stream),
        })
    }

    fn send_request(&mut self, encoded: &str) -> Result<String, String> {
        writeln!(self.writer, "{encoded}").map_err(|e| e.to_string())?;
        self.writer.flush().map_err(|e| e.to_string())?;
        let mut resp_line = String::new();
        let n = self
            .reader
            .read_line(&mut resp_line)
            .map_err(|e| format!("读取 RPC 响应失败: {e}"))?;
        if n == 0 {
            return Err("连接已关闭 (EOF)".into());
        }
        Ok(resp_line)
    }
}

#[derive(Default)]
struct ProviderEndpoint {
    port: Option<u16>,
    discovery_file: Option<PathBuf>,
    live: Option<LiveRpcStream>,
}

impl ProviderEndpoint {
    fn new(discovery_file: Option<PathBuf>) -> Self {
        Self {
            port: None,
            discovery_file,
            live: None,
        }
    }

    fn set_port(&mut self, port: Option<u16>) {
        if self.port != port {
            self.live = None;
            self.port = port;
        }
    }

    fn reset(&mut self) {
        self.port = None;
        self.live = None;
    }

    fn call(&mut self, provider_name: &str, method: &str, params: Value) -> Result<Value, String> {
        if self.port.is_none()
            && let Some(ref disc) = self.discovery_file
            && let Some(p) = probe_discovery_port(disc)
        {
            self.port = Some(p);
        }
        let mut port = self
            .port
            .ok_or_else(|| format!("{provider_name} 服务尚未连接"))?;

        let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let encoded = serde_json::to_string(&req).map_err(|e| e.to_string())?;

        // First attempt on existing persistent TCP keep-alive socket
        if let Some(ref mut stream) = self.live {
            if stream.port == port {
                if let Ok(resp_line) = stream.send_request(&encoded) {
                    return parse_rpc_response(&resp_line);
                }
            }
            self.live = None;
        }

        // Re-probe shared daemon discovery file if port changed after daemon restart
        if let Some(ref disc) = self.discovery_file
            && let Some(fresh_port) = read_discovery_port_raw(disc)
            && fresh_port != port
            && rpc_call_port(fresh_port, "ping", json!({})).is_ok()
        {
            port = fresh_port;
            self.port = Some(fresh_port);
        }

        let mut fresh = LiveRpcStream::connect(port)?;
        let resp_line = fresh.send_request(&encoded)?;
        self.live = Some(fresh);
        parse_rpc_response(&resp_line)
    }
}

pub struct CliOrchestrator {
    config: RwLock<ToolPathsConfig>,
    discovered: RwLock<DiscoveredTools>,
    rtcode_ep: Mutex<ProviderEndpoint>,
    rtlink_ep: Mutex<ProviderEndpoint>,
    rtscope_ep: Mutex<ProviderEndpoint>,
    children: Mutex<Vec<Child>>,
    lifecycle_lock: Mutex<()>,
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
                std::env::temp_dir().join("rtlink/sessions/rtlink-daemon.json"),
            ))),
            rtscope_ep: Mutex::new(ProviderEndpoint::new(Some(
                std::env::temp_dir().join("rtscope/rtscope-daemon.json"),
            ))),
            children: Mutex::new(Vec::new()),
            lifecycle_lock: Mutex::new(()),
        }
    }

    pub fn start(initial_project: Option<&Path>, initial_profile: Option<&Path>) -> Self {
        let orch = Self::empty();
        orch.connect_or_spawn_all(initial_project, initial_profile);
        orch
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

    pub fn set_tool_path(&self, tool_name: &str, custom_path: Option<String>) -> Result<(), String> {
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
        let mut owned_any = false;
        if let Ok(mut ep) = self.rtlink_ep.lock() {
            if let Some(port) = ep.port {
                owned_any = true;
                let _ = rpc_call_port(port, "conn.disconnect", json!({}));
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
            let _ = fs::remove_file(std::env::temp_dir().join("rtlink/sessions/rtlink-daemon.json"));
            let _ = fs::remove_file(std::env::temp_dir().join("rtscope/rtscope-daemon.json"));
        }
    }

    pub fn reconnect(&self) {
        let _guard = self
            .lifecycle_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.shutdown();
        if let Ok(mut ep) = self.rtlink_ep.lock() {
            ep.reset();
        }
        if let Ok(mut ep) = self.rtscope_ep.lock() {
            ep.reset();
        }
        self.connect_or_spawn_all_inner(None, None);
    }

    pub fn connect_from(&self, other: Self) {
        let disc = other.discovered();
        let cfg = other.config();
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = cfg;
        *self.discovered.write().unwrap_or_else(|e| e.into_inner()) = disc.clone();
        self.rtcode_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(disc.rtcode_port);
        self.rtlink_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(disc.rtlink_port);
        self.rtscope_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(disc.rtscope_port);
        // Clear transferred endpoints on `other` BEFORE `other` drops so `Drop` is a pure no-op!
        if let Ok(mut ep) = other.rtcode_ep.lock() {
            ep.reset();
        }
        if let Ok(mut ep) = other.rtlink_ep.lock() {
            ep.reset();
        }
        if let Ok(mut ep) = other.rtscope_ep.lock() {
            ep.reset();
        }
        let mut incoming_kids = other
            .children
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut my_kids = self.children.lock().unwrap_or_else(|e| e.into_inner());
        for mut old in my_kids.drain(..) {
            let _ = old.kill();
            let _ = old.wait();
        }
        my_kids.append(&mut incoming_kids);
    }

    fn connect_or_spawn_all(
        &self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
    ) {
        let _guard = self
            .lifecycle_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.connect_or_spawn_all_inner(initial_project, initial_profile);
    }

    fn connect_or_spawn_all_inner(
        &self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
    ) {
        let scope_disc = std::env::temp_dir().join("rtscope/rtscope-daemon.json");
        let link_disc = std::env::temp_dir().join("rtlink/sessions/rtlink-daemon.json");

        let cfg = self.config();
        let rebuilt_siblings = if cfg.rtcode.is_none() || cfg.rtlink.is_none() || cfg.rtscope.is_none()
        {
            ensure_workspace_siblings_fresh(&[&scope_disc, &link_disc])
        } else {
            false
        };

        let rtcode_bin = resolve_binary("rtcode", cfg.rtcode.as_deref());
        let rtlink_bin = resolve_binary("rtlink", cfg.rtlink.as_deref());
        let rtscope_bin = resolve_binary("rtscope", cfg.rtscope.as_deref());

        let mut rtscope_port = None;
        let mut rtlink_port = None;
        let mut rtcode_port = None;

        // 1. Always start a clean rtscope + rtlink pair for this workbench session (shutting down any orphan daemons first)
        if !rebuilt_siblings {
            shutdown_discovery_daemon(&link_disc);
            shutdown_discovery_daemon(&scope_disc);
            std::thread::sleep(Duration::from_millis(60));
        }

        if let Some(ref bin) = rtscope_bin
            && let Some((port, Some(child))) =
                spawn_daemon_for_port(bin, &["daemon", "--port", "0"], true)
        {
            rtscope_port = Some(port);
            self.children
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(child);
        }

        // 2. Spawn clean disconnected rtlink daemon linked to rtscope (while publishing rtlink-daemon.json so CLI tools can attach!)
        if let Some(ref bin) = rtlink_bin {
            let mut args = vec!["daemon".to_owned(), "--port".to_owned(), "0".to_owned()];
            if let Some(sp) = rtscope_port {
                args.push("--scope-port".into());
                args.push(sp.to_string());
            }
            if let Some(prof) = initial_profile {
                args.push("--profile".into());
                args.push(prof.display().to_string());
            }
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Some((port, Some(child))) = spawn_daemon_for_port(bin, &arg_refs, true) {
                rtlink_port = Some(port);
                self.children
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(child);
            }
        }

        // 3. Spawn per-workspace rtcode serve process
        if let Some(ref bin) = rtcode_bin {
            let mut args = vec!["serve".to_owned(), "--port".to_owned(), "0".to_owned()];
            if let Some(proj) = initial_project {
                args.push("--project".into());
                args.push(proj.display().to_string());
            }
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Some((port, Some(child))) = spawn_daemon_for_port(bin, &arg_refs, true) {
                rtcode_port = Some(port);
                self.children
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(child);
            }
        }

        self.rtscope_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(rtscope_port);
        self.rtlink_ep
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_port(rtlink_port);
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

    pub fn call(&self, provider: &str, method: &str, params: Value) -> Result<Value, String> {
        let ep_mutex = match provider {
            "rtcode" => &self.rtcode_ep,
            "rtlink" => &self.rtlink_ep,
            "rtscope" => &self.rtscope_ep,
            _ => return Err(format!("未知服务提供者: {provider}")),
        };
        let mut ep = ep_mutex.lock().unwrap_or_else(|e| e.into_inner());
        let res = ep.call(provider, method, params);
        // Sync updated port if auto-reconnected to a restarted daemon
        let cur_port = ep.port;
        drop(ep);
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

    /// Non-waiting RPC helper: skips if an RPC on `provider` is already in flight,
    /// preventing background timer pileups during heavy operations.
    pub fn try_call_nonblocking(&self, provider: &str, method: &str, params: Value) -> Option<Value> {
        let ep_mutex = match provider {
            "rtcode" => &self.rtcode_ep,
            "rtlink" => &self.rtlink_ep,
            "rtscope" => &self.rtscope_ep,
            _ => return None,
        };
        let mut ep = ep_mutex.try_lock().ok()?;
        ep.call(provider, method, params).ok()
    }
}

pub type SharedOrchestrator = Arc<CliOrchestrator>;

const EXPECTED_PROTOCOL_VERSION: u64 = 5;

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn resolve_binary(tool: &str, configured: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let p = expand_tilde(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let bin_name = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_owned()
    };

    let mut candidates: Vec<PathBuf> = Vec::new();

    // 1. Direct sibling of current executable when running inside `<workspace>/target/<profile>/`
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(&bin_name);
        if sibling.is_file() {
            if dir
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|p| matches!(p, "debug" | "release"))
            {
                return Some(sibling);
            }
            candidates.push(sibling);
        }
        for anc in dir.ancestors().take(4) {
            for profile in ["release", "debug"] {
                let candidate = anc.join("target").join(profile).join(&bin_name);
                if candidate.is_file() && !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
    }

    // 2. Active working directory workspace target dirs
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors().take(3) {
            for profile in ["release", "debug"] {
                let candidate = anc.join("target").join(profile).join(&bin_name);
                if candidate.is_file() && !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
    }

    // 3. Cargo bin directory ($CARGO_HOME/bin or $HOME/.cargo/bin)
    if let Some(cargo_home) = std::env::var_os("CARGO_HOME").map(PathBuf::from) {
        let candidate = cargo_home.join("bin").join(&bin_name);
        if candidate.is_file() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let candidate = home.join(".cargo").join("bin").join(&bin_name);
        if candidate.is_file() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }

    // Pick the most recently built executable so `cargo run -p rtstudio` never attaches
    // to an older stale `target/debug/rtlink` when `~/.cargo/bin/rtlink` or `target/release/rtlink` is newer.
    if let Some(newest) = candidates
        .into_iter()
        .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
    {
        return Some(newest);
    }

    // 4. System PATH fallback
    let status = Command::new(&bin_name)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if status.is_ok_and(|s| s.success()) {
        return Some(PathBuf::from(bin_name));
    }
    None
}

fn read_discovery_port_raw(path: &Path) -> Option<u16> {
    let bytes = fs::read(path).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    u16::try_from(doc["port"].as_u64()?).ok()
}

fn latest_mtime_recursive(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest: Option<std::time::SystemTime> = None;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let m = if p.is_dir() {
            latest_mtime_recursive(&p)
        } else {
            entry.metadata().ok().and_then(|md| md.modified().ok())
        };
        if let Some(ts) = m
            && newest.is_none_or(|cur| ts > cur)
        {
            newest = Some(ts);
        }
    }
    newest
}

fn shutdown_discovery_daemon(path: &Path) {
    let mut old_pid: Option<u32> = None;
    if let Ok(bytes) = fs::read(path)
        && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
    {
        old_pid = doc["pid"].as_u64().and_then(|p| u32::try_from(p).ok());
        if let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok()) {
            let _ = rpc_call_port(port, "conn.disconnect", json!({}));
            let _ = rpc_call_port(port, "server.shutdown", json!({}));
        }
    }
    let _ = fs::remove_file(path);
    #[cfg(windows)]
    if let Some(pid) = old_pid
        && pid != std::process::id()
    {
        use std::os::windows::process::CommandExt;
        std::thread::sleep(Duration::from_millis(80));
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    let _ = old_pid;
}

/// When `rtstudio` is launched via `cargo run` (`target/{debug,release}/rtstudio`), root `default-members`
/// only compiles `rtstudio` by default. Automatically detect missing or stale sibling CLI binaries in the
/// same target profile directory, shut down any old daemons holding file locks, and rebuild stale siblings.
fn ensure_workspace_siblings_fresh(discovery_files: &[&Path]) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(profile_dir) = exe.parent() else {
        return false;
    };
    let Some(profile) = profile_dir.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if !matches!(profile, "debug" | "release") {
        return false;
    }
    let Some(target_dir) = profile_dir.parent() else {
        return false;
    };
    if target_dir.file_name().and_then(|s| s.to_str()) != Some("target") {
        return false;
    }
    let Some(ws_root) = target_dir.parent() else {
        return false;
    };
    let manifest = ws_root.join("Cargo.toml");
    if !manifest.is_file() || !ws_root.join("tools").is_dir() {
        return false;
    }

    let schema_mtime = fs::metadata(ws_root.join("configuration/schema.json"))
        .and_then(|m| m.modified())
        .ok();
    let mut stale_pkgs: Vec<&str> = Vec::new();

    for tool in ["rtcode", "rtlink", "rtscope"] {
        let bin_name = if cfg!(windows) {
            format!("{tool}.exe")
        } else {
            tool.to_owned()
        };
        let bin_path = profile_dir.join(bin_name);
        let bin_mtime = fs::metadata(&bin_path).and_then(|m| m.modified()).ok();
        let src_mtime = latest_mtime_recursive(&ws_root.join("tools").join(tool).join("src"));
        let cargo_mtime = fs::metadata(ws_root.join("tools").join(tool).join("Cargo.toml"))
            .and_then(|m| m.modified())
            .ok();

        let is_stale = match bin_mtime {
            None => true,
            Some(bm) => {
                src_mtime.is_some_and(|sm| sm > bm)
                    || cargo_mtime.is_some_and(|cm| cm > bm)
                    || (tool == "rtcode" && schema_mtime.is_some_and(|scm| scm > bm))
            }
        };
        if is_stale {
            stale_pkgs.push(tool);
        }
    }

    if stale_pkgs.is_empty() {
        return false;
    }

    for disc in discovery_files {
        shutdown_discovery_daemon(disc);
    }
    std::thread::sleep(Duration::from_millis(90));

    let cargo_bin = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cargo"));
    let mut cmd = Command::new(cargo_bin);
    cmd.arg("build")
        .arg("--manifest-path")
        .arg(&manifest);
    if profile == "release" {
        cmd.arg("--release");
    }
    for pkg in &stale_pkgs {
        cmd.arg("-p").arg(pkg);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.status().is_ok_and(|s| s.success())
}

fn probe_discovery_port(path: &Path) -> Option<u16> {
    let port = read_discovery_port_raw(path)?;
    match rpc_call_port(port, "daemon.info", json!({})) {
        Ok(info) => {
            let ver = info["protocolVersion"].as_u64().unwrap_or(0);
            if ver >= EXPECTED_PROTOCOL_VERSION {
                Some(port)
            } else {
                // Outdated background daemon from an earlier build: shut it down cleanly
                // so we respawn the current compatible binary.
                let _ = rpc_call_port(port, "server.shutdown", json!({}));
                let _ = fs::remove_file(path);
                std::thread::sleep(Duration::from_millis(80));
                None
            }
        }
        Err(_) => {
            // Either the daemon exited leaving a stale discovery file, or it is an older daemon
            // that predates `daemon.info`: attempt graceful shutdown and clean up the discovery file!
            let _ = rpc_call_port(port, "server.shutdown", json!({}));
            let _ = fs::remove_file(path);
            std::thread::sleep(Duration::from_millis(80));
            None
        }
    }
}

fn spawn_daemon_for_port(
    bin: &Path,
    args: &[&str],
    keep_handle: bool,
) -> Option<(u16, Option<Child>)> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        let _ = child.kill();
        return None;
    }
    let ready: Value = serde_json::from_str(line.trim()).ok()?;
    let port = u16::try_from(ready["port"].as_u64()?).ok()?;
    // Drain remaining stdout in background so pipe never blocks
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).unwrap_or(0) > 0 {
            sink.clear();
        }
    });
    Some((port, keep_handle.then_some(child)))
}

fn parse_rpc_response(resp_line: &str) -> Result<Value, String> {
    let parsed: Value =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("解析 RPC JSON 失败: {e}"))?;
    if let Some(err) = parsed.get("error") {
        let msg = err["message"].as_str().unwrap_or("操作失败");
        return Err(msg.to_owned());
    }
    Ok(parsed.get("result").cloned().unwrap_or(Value::Null))
}

pub fn rpc_call_port(port: u16, method: &str, params: Value) -> Result<Value, String> {
    let mut stream = LiveRpcStream::connect(port)?;
    let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    });
    let encoded = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    let resp_line = stream.send_request(&encoded)?;
    parse_rpc_response(&resp_line)
}
