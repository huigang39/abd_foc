use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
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
    pub fn config_file() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("rtstudio");
        let _ = fs::create_dir_all(&base);
        base.join("tools.json")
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

pub struct CliOrchestrator {
    pub config: ToolPathsConfig,
    pub discovered: DiscoveredTools,
    children: Vec<Child>,
}

impl Drop for CliOrchestrator {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CliOrchestrator {
    pub fn empty() -> Self {
        Self {
            config: ToolPathsConfig::load(),
            discovered: DiscoveredTools::default(),
            children: Vec::new(),
        }
    }

    pub fn shutdown(&mut self) {
        // Only terminate per-window `rtcode serve` child; shared `rtlink` and `rtscope` daemons
        // remain shared across sessions.
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.children.clear();
    }

    pub fn start(initial_project: Option<&Path>, initial_profile: Option<&Path>) -> Self {
        let config = ToolPathsConfig::load();
        let rtcode_bin = resolve_binary("rtcode", config.rtcode.as_deref());
        let rtlink_bin = resolve_binary("rtlink", config.rtlink.as_deref());
        let rtscope_bin = resolve_binary("rtscope", config.rtscope.as_deref());

        let mut orch = Self {
            config,
            discovered: DiscoveredTools {
                rtcode_bin,
                rtlink_bin,
                rtscope_bin,
                rtcode_port: None,
                rtlink_port: None,
                rtscope_port: None,
            },
            children: Vec::new(),
        };
        orch.connect_or_spawn_all(initial_project, initial_profile);
        orch
    }

    pub fn reconnect(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.children.clear();
        self.discovered.rtcode_bin = resolve_binary("rtcode", self.config.rtcode.as_deref());
        self.discovered.rtlink_bin = resolve_binary("rtlink", self.config.rtlink.as_deref());
        self.discovered.rtscope_bin = resolve_binary("rtscope", self.config.rtscope.as_deref());
        self.discovered.rtcode_port = None;
        self.discovered.rtlink_port = None;
        self.discovered.rtscope_port = None;
        self.connect_or_spawn_all(None, None);
    }

    fn connect_or_spawn_all(
        &mut self,
        initial_project: Option<&Path>,
        initial_profile: Option<&Path>,
    ) {
        // 1. Attach to existing shared rtscope daemon or spawn a new one
        if let Some(port) = probe_discovery_port(&std::env::temp_dir().join("rtscope/rtscope-daemon.json")) {
            self.discovered.rtscope_port = Some(port);
        } else if let Some(bin) = self.discovered.rtscope_bin.clone()
            && let Some((port, _child)) = spawn_daemon_for_port(&bin, &["daemon", "--port", "0"], false)
        {
            self.discovered.rtscope_port = Some(port);
        }

        // 2. Attach to existing shared rtlink daemon or spawn a new one linked to rtscope
        if let Some(port) = probe_discovery_port(&std::env::temp_dir().join("rtlink/sessions/rtlink-daemon.json")) {
            self.discovered.rtlink_port = Some(port);
            if let Some(prof) = initial_profile {
                let _ = rpc_call_port(
                    port,
                    "profile.load",
                    json!({"path": prof.display().to_string()}),
                );
            }
        } else if let Some(bin) = self.discovered.rtlink_bin.clone() {
            let mut args = vec!["daemon".to_owned(), "--port".to_owned(), "0".to_owned()];
            if let Some(sp) = self.discovered.rtscope_port {
                args.push("--scope-port".into());
                args.push(sp.to_string());
            }
            if let Some(prof) = initial_profile {
                args.push("--profile".into());
                args.push(prof.display().to_string());
            }
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Some((port, _child)) = spawn_daemon_for_port(&bin, &arg_refs, false) {
                self.discovered.rtlink_port = Some(port);
            }
        }

        // 3. Spawn per-workspace rtcode serve process
        if let Some(bin) = self.discovered.rtcode_bin.clone() {
            let mut args = vec!["serve".to_owned(), "--port".to_owned(), "0".to_owned()];
            if let Some(proj) = initial_project {
                args.push("--project".into());
                args.push(proj.display().to_string());
            }
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Some((port, Some(child))) = spawn_daemon_for_port(&bin, &arg_refs, true) {
                self.discovered.rtcode_port = Some(port);
                self.children.push(child);

                // Automatically sync active project's runtime profile into rtlink if no explicit profile was passed
                if initial_profile.is_none()
                    && let Some(link_port) = self.discovered.rtlink_port
                    && let Ok(snap) = rpc_call_port(port, "ui.snapshot", json!({}))
                    && let Some(proj_path) = snap["projectPath"].as_str()
                {
                    let out_prof = std::env::temp_dir().join("rtstudio-auto.rtlink.json");
                    if let Ok(prof_val) = rpc_call_port(port, "project.profile", json!({}))
                        && let Ok(bytes) = serde_json::to_vec_pretty(&prof_val)
                        && fs::write(&out_prof, bytes).is_ok()
                    {
                        let _ = std::fs::metadata(proj_path);
                        let _ = rpc_call_port(
                            link_port,
                            "profile.load",
                            json!({"path": out_prof.display().to_string()}),
                        );
                    }
                }
            }
        }
    }

    pub fn call(&self, provider: &str, method: &str, params: Value) -> Result<Value, String> {
        let port = match provider {
            "rtcode" => self.discovered.rtcode_port,
            "rtlink" => self.discovered.rtlink_port,
            "rtscope" => self.discovered.rtscope_port,
            _ => None,
        }
        .ok_or_else(|| format!("{provider} 服务尚未连接"))?;
        rpc_call_port(port, method, params)
    }
}

pub type SharedOrchestrator = Arc<Mutex<CliOrchestrator>>;

fn resolve_binary(tool: &str, configured: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let bin_name = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_owned()
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(&bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
        for anc in dir.ancestors().take(4) {
            for profile in ["release", "debug"] {
                let candidate = anc.join("target").join(profile).join(&bin_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors().take(3) {
            for profile in ["debug", "release"] {
                let candidate = anc.join("target").join(profile).join(&bin_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    // Probe system PATH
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

fn probe_discovery_port(path: &Path) -> Option<u16> {
    let bytes = fs::read(path).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    let port = u16::try_from(doc["port"].as_u64()?).ok()?;
    if rpc_call_port(port, "ping", json!({})).is_ok() {
        Some(port)
    } else {
        None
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

pub fn rpc_call_port(port: u16, method: &str, params: Value) -> Result<Value, String> {
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(450),
    )
    .map_err(|e| format!("连接本地端口 127.0.0.1:{port} 失败: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    });
    let encoded = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    writeln!(stream, "{encoded}").map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| format!("读取 RPC 响应失败: {e}"))?;
    let parsed: Value =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("解析 RPC JSON 失败: {e}"))?;
    if let Some(err) = parsed.get("error") {
        let msg = err["message"].as_str().unwrap_or("操作失败");
        return Err(msg.to_owned());
    }
    Ok(parsed.get("result").cloned().unwrap_or(Value::Null))
}
