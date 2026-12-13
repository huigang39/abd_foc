use super::*;
pub fn write_rtlink_profile(
    output_dir: &Path,
    project: &Value,
    elf_relative: Option<&str>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let safe_name =
        crate::rtscope_profile::safe_stem_name(project["name"].as_str().unwrap_or("project"));
    let path = output_dir.join(format!("{safe_name}.rtlink.json"));
    let mut profile = build_rtlink_profile(project, elf_relative);

    if let Ok(existing_bytes) = std::fs::read(&path)
        && let Ok(existing_doc) = serde_json::from_slice::<Value>(&existing_bytes)
        && existing_doc.get("custom").is_some_and(Value::is_object)
    {
        profile["custom"] = existing_doc["custom"].clone();
    }

    let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn write_rtstudio_profile(output_dir: &Path, project: &Value) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let name = project["name"].as_str().unwrap_or("project");
    let safe_name = crate::rtscope_profile::safe_stem_name(name);
    let path = output_dir.join(format!("{safe_name}.rtstudio.json"));

    let mut doc = json!({
        "schema": "rtstudio-workbench/v1",
        "name": name,
        "extends": "../../configuration/templates/joint-module.rtstudio.json",
        "project": format!("{safe_name}.rtcode.json"),
        "rtlinkProfile": format!("{safe_name}.rtlink.json"),
        "rtscopeProfile": format!("{safe_name}.rtscope.json"),
        "overrides": {},
        "custom": {}
    });

    if let Ok(existing_bytes) = std::fs::read(&path)
        && let Ok(existing_doc) = serde_json::from_slice::<Value>(&existing_bytes)
    {
        if let Some(ext) = existing_doc.get("extends").and_then(Value::as_str)
            && !ext.is_empty()
        {
            doc["extends"] = json!(ext);
        }
        if existing_doc.get("overrides").is_some_and(Value::is_object) {
            doc["overrides"] = existing_doc["overrides"].clone();
        }
        if existing_doc.get("custom").is_some_and(Value::is_object) {
            doc["custom"] = existing_doc["custom"].clone();
        }
    }

    let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn write_companion_profiles_and_notify(
    output_dir: &Path,
    project: &Value,
    elf_relative: Option<&str>,
) -> Result<(PathBuf, PathBuf), String> {
    let _ = write_rtstudio_profile(output_dir, project);
    let scope_path = crate::rtscope_profile::write_rtscope_profile(output_dir, project)?;
    let link_path = write_rtlink_profile(output_dir, project, elf_relative)?;
    notify_local_daemons(Some(&link_path), None, Some(&scope_path), None);
    Ok((link_path, scope_path))
}

fn send_daemon_rpc(disc_file: &Path, method: &str, params: Value) {
    let Ok(bytes) = std::fs::read(disc_file) else {
        return;
    };
    let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
        return;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(80),
    ) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
    let msg = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    });
    if writeln!(stream, "{msg}").is_ok() && stream.flush().is_ok() {
        let mut reader = BufReader::new(stream);
        let mut ack = String::new();
        let _ = reader.read_line(&mut ack);
    }
}

pub fn notify_local_daemons(
    rtlink_path: Option<&Path>,
    rtlink_inline: Option<&Value>,
    rtscope_path: Option<&Path>,
    rtscope_inline: Option<&Value>,
) {
    if cfg!(test) {
        return;
    }
    let scope_disc = std::env::temp_dir()
        .join("rtscope")
        .join("rtscope-daemon.json");
    if let Some(p) = rtscope_path.filter(|p| p.is_file()) {
        send_daemon_rpc(
            &scope_disc,
            "scope.load_profile",
            json!({ "path": p.display().to_string() }),
        );
    } else if let Some(inline) = rtscope_inline {
        send_daemon_rpc(
            &scope_disc,
            "scope.apply_profile",
            json!({ "profile": inline }),
        );
    }

    let link_disc = std::env::temp_dir()
        .join("rtlink")
        .join("sessions")
        .join("rtlink-daemon.json");
    if let Some(p) = rtlink_path.filter(|p| p.is_file()) {
        send_daemon_rpc(
            &link_disc,
            "profile.load",
            json!({ "path": p.display().to_string() }),
        );
    } else if let Some(inline) = rtlink_inline {
        send_daemon_rpc(&link_disc, "profile.apply", json!({ "profile": inline }));
    }
}
