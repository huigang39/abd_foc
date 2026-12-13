use super::*;

const EXPECTED_PROTOCOL_VERSION: u64 = 5;

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

pub(super) fn resolve_binary(tool: &str, configured: Option<&str>) -> Option<PathBuf> {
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

pub(super) fn build_missing_tools(config: &ToolPathsConfig) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(profile_dir) = exe.parent() else {
        return;
    };
    let Some(profile) = profile_dir.file_name().and_then(|s| s.to_str()) else {
        return;
    };
    if !matches!(profile, "debug" | "release") {
        return;
    }
    let Some(target_dir) = profile_dir.parent() else {
        return;
    };
    if target_dir.file_name().and_then(|s| s.to_str()) != Some("target") {
        return;
    }
    let Some(ws_root) = target_dir.parent() else {
        return;
    };
    let manifest = ws_root.join("Cargo.toml");
    if !manifest.is_file() || !ws_root.join("tools").is_dir() {
        return;
    }

    let mut missing = Vec::new();
    for (tool, custom) in [
        ("rtcode", &config.rtcode),
        ("rtlink", &config.rtlink),
        ("rtscope", &config.rtscope),
    ] {
        if custom.is_none()
            && !profile_dir
                .join(format!("{tool}{}", std::env::consts::EXE_SUFFIX))
                .is_file()
        {
            missing.push(tool);
        }
    }
    if missing.is_empty() {
        return;
    }
    let cargo_bin = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cargo"));
    let mut cmd = Command::new(cargo_bin);
    cmd.arg("build").arg("--manifest-path").arg(&manifest);
    if profile == "release" {
        cmd.arg("--release");
    }
    for pkg in &missing {
        cmd.arg("-p").arg(pkg);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.status();
}

pub(super) fn probe_discovery_port(path: &Path) -> Option<u16> {
    let port = read_discovery_port_raw(path)?;
    match rpc_call_port(port, "daemon.info", json!({})) {
        Ok(info) => {
            let ver = info["protocolVersion"].as_u64().unwrap_or(0);
            if ver >= EXPECTED_PROTOCOL_VERSION {
                Some(port)
            } else {
                let _ = rpc_call_port(port, "server.shutdown", json!({}));
                let _ = fs::remove_file(path);
                std::thread::sleep(Duration::from_millis(80));
                None
            }
        }
        Err(_) => {
            let _ = rpc_call_port(port, "server.shutdown", json!({}));
            let _ = fs::remove_file(path);
            std::thread::sleep(Duration::from_millis(80));
            None
        }
    }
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
    let stdout = child.stdout.take()?;
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        let _ = child.kill();
        return None;
    }
    let ready: Value = serde_json::from_str(line.trim()).ok()?;
    let port = u16::try_from(ready["port"].as_u64()?).ok()?;
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).unwrap_or(0) > 0 {
            sink.clear();
        }
    });
    Some((port, child))
}
