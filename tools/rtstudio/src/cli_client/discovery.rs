use super::*;

const RTSCOPE_PROTOCOL_VERSION: u64 = 5;
pub(super) const RTLINK_DISCOVERY: &str = "rtlink/sessions/rtlink-daemon.json";
pub(super) const RTSCOPE_DISCOVERY: &str = "rtscope/rtscope-daemon.json";

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

pub(super) fn resolve_binary(
    tool: &str,
    configured: Option<&str>,
    runtime: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(custom) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let p = expand_tilde(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let bin_name = format!("{tool}{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = runtime
        && configured.is_none_or(|s| s.trim().is_empty())
    {
        return Some(dir.join(bin_name));
    }
    let exe = std::env::current_exe().ok();
    let directory = exe.as_deref().and_then(Path::parent);
    let mut candidates = Vec::new();

    if let Some(dir) = directory {
        let sibling = dir.join(&bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let cwd = std::env::current_dir().ok();
    for (start, depth) in [(directory, 4), (cwd.as_deref(), 3)] {
        let Some(start) = start else {
            continue;
        };
        for root in start.ancestors().take(depth) {
            for profile in ["release", "debug"] {
                let candidate = root.join("target").join(profile).join(&bin_name);
                if !candidates.contains(&candidate) && candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }
    for root in [
        std::env::var_os("CARGO_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cargo")),
    ]
    .into_iter()
    .flatten()
    {
        let candidate = root.join("bin").join(&bin_name);
        if !candidates.contains(&candidate) && candidate.is_file() {
            candidates.push(candidate);
        }
    }

    if let Some(newest) = candidates
        .into_iter()
        .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
    {
        return Some(newest);
    }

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

pub(super) fn read_discovery_port_raw(path: &Path) -> Option<u16> {
    let bytes = fs::read(path).ok()?;
    let doc: Value = serde_json::from_slice(&bytes).ok()?;
    u16::try_from(doc["port"].as_u64()?).ok()
}

pub(super) fn shutdown_discovery_daemon(path: &Path) {
    let Some(port) = read_discovery_port_raw(path) else {
        return;
    };
    if let Ok(info) = rpc_call_port(port, "daemon.info", json!({}))
        && matches!(info["tool"].as_str(), Some("rtlink" | "rtscope"))
    {
        if info["tool"] == "rtlink" {
            let _ = rpc_call_port(port, "conn.disconnect", json!({}));
        }
        let _ = rpc_call_port(port, "server.shutdown", json!({}));
    }
    if read_discovery_port_raw(path) == Some(port) {
        let _ = fs::remove_file(path);
    }
}

pub(super) fn probe_discovery_port(path: &Path) -> Option<u16> {
    let port = read_discovery_port_raw(path)?;
    if rpc_call_port(port, "daemon.info", json!({})).is_ok_and(|info| {
        let minimum = if info["tool"] == "rtlink" {
            crate::extension::current().link_protocol
        } else {
            RTSCOPE_PROTOCOL_VERSION
        };
        info["protocolVersion"]
            .as_u64()
            .is_some_and(|ver| ver >= minimum)
    }) {
        return Some(port);
    }
    let _ = rpc_call_port(port, "server.shutdown", json!({}));
    let _ = fs::remove_file(path);
    std::thread::sleep(Duration::from_millis(80));
    None
}

pub(super) fn spawn_daemon_for_port(bin: &Path, args: &[&str]) -> Option<(u16, Child)> {
    let mut cmd = Command::new(bin);
    if args.first() == Some(&"serve") {
        cmd.env("RTSTUDIO_MANAGED", "1");
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let cleanup = |mut proc: Child| {
        let _ = proc.kill();
        let _ = proc.wait();
    };
    let Some(stdout) = child.stdout.take() else {
        cleanup(child);
        return None;
    };
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    if reader.read_line(&mut line).ok().unwrap_or(0) == 0 {
        cleanup(child);
        return None;
    }
    let Ok(ready) = serde_json::from_str::<Value>(line.trim()) else {
        cleanup(child);
        return None;
    };
    let Some(port) = ready["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
        cleanup(child);
        return None;
    };
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).unwrap_or(0) > 0 {
            sink.clear();
        }
    });
    Some((port, child))
}
