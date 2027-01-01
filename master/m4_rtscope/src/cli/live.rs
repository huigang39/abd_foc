use super::args::*;
use crate::{
    controls::ControlLink,
    input::{HubState, LiveConfig, Sources, table::infer_unit},
};
use rt_shared::{
    contracts::{SAMPLE_BATCH_SCHEMA_VERSION, SampleChannelMeta},
    gui::{
        extract_profile_controls_and_units, find_rtstudio_executable, normalize_controls_json,
        parse_widget_spec,
    },
    shm::ShmCommandClient,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

fn config(args: &[String], tui: bool, input: bool) -> Result<LiveConfig, String> {
    let tail = find_option(args, "--tail").map(PathBuf::from);
    let udp = port(args, "--udp")?;
    let demo = has_flag(args, "--demo");
    let stdin = has_flag(args, "--stdin")
        || (tui
            && !input
            && tail.is_none()
            && udp.is_none()
            && !demo
            && !io::stdin().is_terminal());
    if tui && stdin && !io::stdout().is_terminal() {
        return Err(crate::tr(
            "rtscope tui requires an interactive terminal",
            "rtscope tui 需要交互式终端窗口",
        )
        .into());
    }
    let sources = Sources {
        tail,
        udp,
        demo,
        stdin,
    };
    let rate_hz = positive(args, "--rate-hz")?;
    let window_s = positive(args, "--window-s")?.unwrap_or(if tui && demo { 3. } else { 10. });
    let max_points = find_option(args, "--max-points")
        .map(|v| parse_u32(&v, "--max-points"))
        .transpose()?
        .unwrap_or(20_000) as usize;
    let title = find_option(args, "--title").unwrap_or_else(|| {
        if tui {
            crate::tr("rtscope TUI", "rtscope 终端示波器").to_owned()
        } else {
            String::new()
        }
    });
    let panels: Vec<Vec<String>> = collect_options(args, "--panel")
        .into_iter()
        .map(|spec| {
            spec.split(',')
                .map(|s| s.split(':').next().unwrap_or(s).trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|list| !list.is_empty())
        .collect();
    let mut controls = Vec::new();
    if let Some(ctrl_path) = find_option(args, "--controls") {
        let text = std::fs::read_to_string(&ctrl_path).map_err(|e| {
            crate::tr_format!(
                "Failed to read --controls file \"{ctrl_path}\": {e}",
                "无法读取 --controls 文件 \"{ctrl_path}\": {e}"
            )
        })?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| {
            crate::tr_format!(
                "Invalid --controls JSON: {e}",
                "--controls JSON 格式错误: {e}"
            )
        })?;
        controls.extend(normalize_controls_json(&parsed)?);
    }
    for spec in collect_options(args, "--widget") {
        controls.push(parse_widget_spec(&spec)?);
    }

    let speed_khz = find_option(args, "--speed-khz")
        .map(|v| parse_u32(&v, "--speed-khz"))
        .transpose()?;
    let option = |key: &str| {
        find_option(args, key)
            .map(|v| v.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let link = ControlLink {
        device: option("--device"),
        profile: option("--profile"),
        elf: option("--elf"),
        probe: option("--probe").or_else(|| option("--serial")),
        speed_khz: speed_khz.filter(|v| *v > 0),
        interface: option("--interface"),
        transport: option("--transport"),
        slave: port(args, "--slave")?.filter(|v| *v > 0),
        udp_tx: option("--udp-tx"),
    };
    Ok(LiveConfig {
        sources,
        rate_hz,
        window_s,
        max_points,
        title,
        panels,
        controls,
        link,
    })
}

fn try_connect_daemon(shm_path: &Path) -> Option<ShmCommandClient> {
    let client = ShmCommandClient::open(shm_path).ok()?;
    let reply = client
        .call_action("ping", &Value::Null, Duration::from_millis(500))
        .ok()?;
    (reply["tool"].as_str() == Some("rtscope")).then_some(client)
}

fn extract_studio_passthrough(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (key, inline) = arg
            .split_once('=')
            .map(|(k, v)| (k, Some(v)))
            .unwrap_or((arg, None));
        if matches!(
            key,
            "--project" | "--profile" | "--workbench" | "--preset" | "--smoke-seconds"
        ) {
            if let Some(val) = inline {
                if !val.is_empty() {
                    out.push(format!("{key}={val}"));
                }
            } else if let Some(next) = iter.next()
                && !next.is_empty()
                && !next.starts_with("--")
            {
                out.push(key.to_owned());
                out.push(next.clone());
            }
        }
    }
    out
}

fn wait_for_daemon(shm_path: &Path, timeout: Duration) -> Result<ShmCommandClient, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(client) = try_connect_daemon(shm_path) {
            return Ok(client);
        }
        if Instant::now() >= deadline {
            return Err(crate::tr(
                "Timed out waiting for rtscope shared-memory service",
                "等待 rtscope 共享内存服务就绪超时",
            )
            .into());
        }
        thread::sleep(Duration::from_millis(80));
    }
}

pub(super) fn run_gui_command(args: &[String]) -> Result<Value, String> {
    let has_live_source = has_flag(args, "--demo")
        || has_flag(args, "--stdin")
        || find_option(args, "--tail").is_some()
        || find_option(args, "--udp").is_some();
    if crate::terminal::studio_arguments(args) || !has_live_source {
        return crate::terminal::launch_studio(find_rtstudio_executable(), "operate", args);
    }

    let cfg = config(args, false, false)?;
    let shm_path = find_option(args, "--shm")
        .map(PathBuf::from)
        .unwrap_or_else(crate::daemon::daemon_shm_file);
    let open_studio = !has_flag(args, "--no-open");

    if open_studio {
        let already_alive = try_connect_daemon(&shm_path).is_some();
        let passthrough = extract_studio_passthrough(args);
        let launched =
            crate::terminal::launch_studio(find_rtstudio_executable(), "operate", &passthrough);
        if !already_alive {
            launched?;
        }
    }

    let client = wait_for_daemon(&shm_path, Duration::from_secs(10))?;

    let mut profile_units = BTreeMap::new();
    if let Some(prof_path) = cfg.link.profile.as_deref()
        && let Ok(bytes) = std::fs::read(prof_path)
        && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
    {
        let (_, prof_chans) = extract_profile_controls_and_units(&doc);
        for ch in prof_chans {
            if !ch.unit.is_empty() {
                profile_units.insert(ch.name, ch.unit);
            }
        }
    }

    if find_option(args, "--window-s").is_some() {
        let _ = client.call_action(
            "scope.configure",
            &json!({"action": "set_window_s", "value": cfg.window_s, "quiet": true}),
            Duration::from_secs(2),
        );
    }

    let hub = Arc::new(Mutex::new(HubState::stream(cfg.max_points, cfg.rate_hz)));
    let readers = cfg.sources.start(&hub)?;
    let sources = readers.names.clone();
    if crate::is_zh() {
        eprintln!(
            "rtscope gui 已连接 rtscope 共享内存服务 ({})",
            shm_path.display()
        );
        eprintln!("数据源: {}", sources.join(" | "));
        eprintln!("按 Ctrl+C 停止推流");
    } else {
        eprintln!(
            "rtscope gui connected to rtscope shared-memory service ({})",
            shm_path.display()
        );
        eprintln!("Sources: {}", sources.join(" | "));
        eprintln!("Press Ctrl+C to stop");
    }

    let mut known_channels: Vec<String> = Vec::new();
    let mut channel_meta: Vec<SampleChannelMeta> = Vec::new();
    let mut channel_version = 0u64;
    let mut meta_dirty = false;
    let mut batch_seq = 0u64;
    let mut flat_rows = Vec::with_capacity(4096);
    let mut last_io = Instant::now();

    loop {
        let stride = {
            let mut state = hub.lock().map_err(|_| {
                crate::tr(
                    "Internal sample buffer state error; please restart",
                    "采样缓冲区内部状态异常, 请重启后重试",
                )
                .to_owned()
            })?;
            if state.channels != known_channels {
                known_channels.clone_from(&state.channels);
                channel_version = channel_version.wrapping_add(1).max(1);
                channel_meta = known_channels
                    .iter()
                    .map(|name| {
                        SampleChannelMeta::named(
                            name.clone(),
                            profile_units
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| infer_unit(name).to_owned()),
                        )
                    })
                    .collect();
                meta_dirty = true;
            }
            state.take_flat_rows(&mut flat_rows)
        };

        if !flat_rows.is_empty() && stride >= 2 {
            batch_seq = batch_seq.wrapping_add(1).max(1);
            let mut payload = json!({
                "schemaVersion": SAMPLE_BATCH_SCHEMA_VERSION,
                "channelVersion": channel_version.max(1),
                "seq": batch_seq,
                "rowStride": stride,
                "rowsB64": rt_shared::f64_b64::encode_f64s(&flat_rows),
            });
            if meta_dirty {
                payload["channels"] = json!(channel_meta);
            }
            if client
                .call_action("scope.ingest", &payload, Duration::from_secs(2))
                .is_err()
            {
                break;
            }
            meta_dirty = false;
            last_io = Instant::now();
        } else {
            if last_io.elapsed() >= Duration::from_millis(500) {
                if !client.is_alive() {
                    break;
                }
                last_io = Instant::now();
            }
            thread::sleep(Duration::from_millis(12));
        }
    }

    Ok(json!({
        "status": "stopped",
        "shmPath": shm_path.display().to_string(),
        "sources": sources
    }))
}

pub(super) fn run_tui(args: &[String]) -> Result<Value, String> {
    let input = find_option(args, "--input").map(PathBuf::from);
    crate::tui::run_tui(config(args, true, input.is_some())?, input)
}

pub(super) fn run_daemon_command(args: &[String]) -> Result<Value, String> {
    let shm_path = find_option(args, "--shm")
        .map(PathBuf::from)
        .unwrap_or_else(crate::daemon::daemon_shm_file);
    crate::daemon::run_shm_daemon(shm_path, positive(args, "--window-s")?.unwrap_or(10.), true)
}
