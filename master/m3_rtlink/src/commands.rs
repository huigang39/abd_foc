use crate::transport::{
    DebugInterface, TransportKind,
    profile::{DeviceProfile, ObjectIo, parse_hex_or_u32},
};
use rt_shared::terminal::{
    options::{find_option, required_option},
    tr, tr_format,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn schema() -> Vec<Value> {
    vec![
        json!({"name":"history","description":tr("Read recorded samples offline","只读查询设备和历史波形"),"usage":"rtlink history --db <data/abd_foc.sqlite3> --model <model> --query <JSON> --compact"}),
        json!({"name": "records", "description": tr("List device recordings or export a session or calibration", "列出设备记录, 或按编号导出波形 CSV 或校准曲线"), "usage": "rtlink records --db <data/abd_foc.sqlite3> [--model <model> --sn <sn>] [--session <id> | --calibration <id>] [--output-dir <dir>]"}),
        json!({"name": "diagnostics", "args": ["[--profile <profile.json>]", "[--shm <daemon_shm>]", "[--virtual]", "[--profiling]", "[--events]", "[--domain <all|isr|foreground>]", "[--reset-profiling]", "[--clear-events]"], "description": tr("Read firmware module profiling timings and RAM runtime event logs via shared-memory service, J-Link, or virtual actuator", "通过共享内存后台服务, J-Link 或虚拟执行器读取固件模块耗时测量与 RAM 运行事件记录")}),
        json!({"name": "daemon", "args": ["[--shm <path>]", "[--profile <profile.json>]", "[--scope-shm <path>]", "[--virtual]"], "description": tr("Run shared-memory background rtlink service for concurrent CLI and automation access (pass --virtual to default to in-memory loopback actuator)", "启动基于共享内存的 rtlink 后台通信服务 (传入 --virtual 默认启用内存环回虚拟执行器)")}),
        json!({"name": "remote", "args": ["<status|host|join|leave|stop|takeover|cloud-list>", "[--ticket <rtlink1:...|6-digit-code>]", "[--readonly]", "[--no-watchdog]", "[--shm <daemon_shm>]"], "description": tr("Manage serverless P2P one-click remote collaborative debugging and RTCloud short-code sessions", "管理 P2P 一键连接码异地远程联调与 RTCloud 云端短码协同会话")}),
        json!({"name": "sound", "args": ["--file <song.mid>"], "description": tr("Inspect MIDI excitation notes and piano-roll vector canvas preview", "解析 MIDI 激励乐曲音符与钢琴卷帘矢量预览帧")}),
    ]
}

pub fn run(command: &str, args: &[String]) -> Option<Result<Value, String>> {
    Some(match command {
        "records" => records(args),
        "history" => (|| {
            let db = required_option(args, "--db")?;
            let model = required_option(args, "--model")?;
            let query = required_option(args, "--query")?;
            crate::daemon::recording_history(Path::new(&db), &model, &query)
        })(),
        "diagnostics" => diagnostics(args),
        "daemon" => daemon(args),
        "remote" => remote_cmd(args),
        "sound" => sound(args),
        _ => return None,
    })
}

fn records(args: &[String]) -> Result<Value, String> {
    let db = required_option(args, "--db")?;
    let model = find_option(args, "--model");
    let sn = find_option(args, "--sn");
    let output_dir = find_option(args, "--output-dir").map(std::path::PathBuf::from);
    let number = |name: &str| {
        find_option(args, name)
            .map(|s| {
                s.parse::<i64>()
                    .map_err(|_| tr_format!("Invalid ID {}", "编号无效 {}", s))
            })
            .transpose()
    };
    crate::daemon::recordings_to(
        std::path::Path::new(&db),
        model.as_deref(),
        sn.as_deref(),
        number("--session")?,
        number("--calibration")?,
        output_dir.as_deref(),
    )
}

fn daemon_call(shm_path: &Path, action: &str, params: Value) -> Result<Value, String> {
    let client = rt_shared::shm::ShmCommandClient::open(shm_path).map_err(|e| {
        tr_format!(
            "Cannot connect to local rtlink shared-memory service ({}): {}",
            "无法连接本地 rtlink 共享内存服务 ({}): {}",
            shm_path.display(),
            e
        )
    })?;
    client.call_action(action, &params, Duration::from_secs(5))
}

fn diagnostics(args: &[String]) -> Result<Value, String> {
    let has_flag = |flag: &str| args.iter().any(|a| a == flag);
    let want_profiling = has_flag("--profiling");
    let want_events = has_flag("--events");
    let include_profiling = want_profiling || !want_events;
    let include_events = want_events || !want_profiling;
    let reset_profiling = has_flag("--reset-profiling");
    let clear_events = has_flag("--clear-events");
    let reset_mask = u32::from(reset_profiling) | (u32::from(clear_events) << 1);
    let domain = find_option(args, "--domain").unwrap_or_else(|| "all".to_owned());
    if !matches!(domain.as_str(), "all" | "isr" | "foreground") {
        return Err(tr_format!(
            "Unsupported event domain {}, expected all, isr, or foreground",
            "不支持的事件域 {}, 请使用 all, isr 或 foreground",
            domain
        ));
    }

    if let Some(shm_raw) = find_option(args, "--shm") {
        let shm_path = PathBuf::from(&shm_raw);
        if reset_profiling {
            let _ = daemon_call(&shm_path, "diagnostics.reset_profiling", json!({}))?;
        }
        if clear_events {
            let _ = daemon_call(&shm_path, "diagnostics.clear_event_log", json!({}))?;
        }
        if reset_mask != 0 {
            std::thread::sleep(Duration::from_millis(350));
        }
        let mut out = json!({
            "kind": "firmware_diagnostics",
            "source": "daemon",
            "shmPath": shm_raw,
            "domain": domain,
            "resetProfiling": reset_profiling,
            "clearEvents": clear_events
        });
        if include_profiling {
            let p = daemon_call(&shm_path, "diagnostics.profiling", json!({}))?;
            out["connected"] = p["connected"].clone();
            out["stale"] = p["stale"].clone();
            out["profiling"] = p["profiling"].clone();
        }
        if include_events {
            let e = daemon_call(&shm_path, "diagnostics.events", json!({"domain": domain}))?;
            out["connected"] = e["connected"].clone();
            out["stale"] = e["stale"].clone();
            out["eventLog"] = e["eventLog"].clone();
        }
        return Ok(out);
    }

    let profile = match find_option(args, "--profile") {
        Some(path) => DeviceProfile::load_from_path(Path::new(&path))?,
        None if has_flag("--virtual") => DeviceProfile {
            name: "virtual".to_owned(),
            diagnostics: json!({"sdoMailboxAddress": "0x38000800"}),
            ..Default::default()
        },
        None => {
            return Err(tr(
                "Specify --profile <profile.json>, --shm <daemon_shm>, or --virtual",
                "请指定 --profile <profile.json>, --shm <daemon_shm> 或 --virtual",
            )
            .into());
        }
    };

    let mut frame = if has_flag("--virtual") {
        let mbox_addr = profile.mailbox_base_address().unwrap_or(0x3800_0100);
        let params_addr = profile.diagnostics["sdoMailboxAddress"]
            .as_str()
            .or(profile.connection.sdo_mailbox_address.as_deref())
            .and_then(|s| parse_hex_or_u32(s, "sdoMailboxAddress").ok())
            .unwrap_or(0x3800_0800);
        let dev = crate::daemon::VirtualActuator::new(mbox_addr, params_addr);
        for _ in 0..8 {
            dev.step();
        }
        crate::daemon::poll_complete_once(
            &profile,
            reset_mask,
            |addr, out| dev.read(addr, out),
            |addr, data| dev.write(addr, data),
            || dev.step(),
        )?
    } else {
        let probe = match find_option(args, "--probe").or_else(|| find_option(args, "--serial")) {
            Some(s) => Some(s.parse::<u32>().map_err(|_| {
                tr_format!(
                    "Invalid debugger serial number: {}",
                    "探针序列号无效: {}",
                    s
                )
            })?),
            None => profile.connection.probe,
        };
        let device = find_option(args, "--device")
            .or_else(|| profile.connection.device.clone())
            .filter(|s| !s.trim().is_empty());
        let interface = match find_option(args, "--interface").as_deref() {
            Some(s) if s.eq_ignore_ascii_case("jtag") => DebugInterface::Jtag,
            Some(_) => DebugInterface::Swd,
            None => profile.connection.interface.unwrap_or(DebugInterface::Swd),
        };
        let speed_khz = find_option(args, "--speed-khz")
            .and_then(|s| s.parse::<u32>().ok())
            .or(profile.connection.speed_khz)
            .unwrap_or(4_000);
        let io = ObjectIo::open(
            Some(&profile),
            Some(TransportKind::Debugger),
            probe,
            device,
            interface,
            speed_khz,
            None,
            None,
            1,
            &[],
        )?;
        crate::daemon::poll_complete_once(
            &profile,
            reset_mask,
            |addr, out| io.read_raw_memory(addr, out),
            |addr, data| io.write_raw_memory(addr, data, "rtlink-diag"),
            || {},
        )?
    };

    if matches!(domain.as_str(), "isr" | "foreground")
        && let Some(ev_log) = frame.event_log.as_mut()
    {
        ev_log.events.retain(|e| e.domain == domain);
    }

    let mut out = json!({
        "kind": "firmware_diagnostics",
        "source": if has_flag("--virtual") { "virtual" } else { "debugger" },
        "connected": true,
        "stale": false,
        "boot": frame.boot,
        "domain": domain,
        "resetProfiling": reset_profiling,
        "clearEvents": clear_events,
        "timing": frame.timing,
        "cpu": frame.cpu
    });
    if include_profiling {
        out["profiling"] = json!(frame.profiling);
    }
    if include_events {
        out["eventLog"] = json!(frame.event_log);
    }
    Ok(out)
}

fn daemon(args: &[String]) -> Result<Value, String> {
    let command_shm_path = find_option(args, "--shm").map(PathBuf::from);
    let scope_shm_path = find_option(args, "--scope-shm").map(PathBuf::from);
    let profile_path = find_option(args, "--profile").map(PathBuf::from);
    let prefs_path_override = find_option(args, "--prefs-path").map(PathBuf::from);
    let virtual_mode = args.iter().any(|a| a == "--virtual");
    crate::daemon::run_shm_daemon(
        crate::daemon::LinkEngineOptions {
            profile_path,
            scope_shm_path,
            virtual_mode,
            ephemeral_prefs: false,
            prefs_path_override,
            command_shm_path,
            telemetry_shm_path: None,
        },
        true,
    )
}

fn remote_cmd(args: &[String]) -> Result<Value, String> {
    let sub = args.get(1).map(String::as_str).unwrap_or("status");
    let shm_path = find_option(args, "--shm")
        .map(PathBuf::from)
        .unwrap_or_else(crate::daemon::daemon_shm_file);
    let has_flag = |flag: &str| args.iter().any(|a| a == flag);
    let db_path = find_option(args, "--db");
    match sub {
        "status" => daemon_call(&shm_path, "remote.status", json!({})),
        "cloud-list" | "list" => daemon_call(
            &shm_path,
            "remote.cloud_sessions",
            json!({"dbPath": db_path}),
        ),
        "host" => daemon_call(
            &shm_path,
            "remote.host_start",
            json!({
                "permission": if has_flag("--readonly") { "readonly" } else { "control" },
                "watchdogEnabled": !has_flag("--no-watchdog"),
                "publishCloud": !has_flag("--no-cloud"),
                "localOnly": has_flag("--local-only"),
                "dbPath": db_path,
            }),
        ),
        "join" => {
            let ticket = find_option(args, "--ticket")
                .or_else(|| find_option(args, "--code"))
                .or_else(|| args.get(2).filter(|s| !s.starts_with('-')).cloned())
                .ok_or_else(|| {
                    tr(
                        "Pass an rtlink1: connection ticket or 6-digit session code via --ticket",
                        "请通过 --ticket 传入 rtlink1: 连接码或 6 位联调短码",
                    )
                    .to_owned()
                })?;
            let client = rt_shared::shm::ShmCommandClient::open(&shm_path).map_err(|e| {
                tr_format!(
                    "Cannot connect to local rtlink shared-memory service ({}): {}",
                    "无法连接本地 rtlink 共享内存服务 ({}): {}",
                    shm_path.display(),
                    e
                )
            })?;
            client.call_action(
                "remote.join",
                &json!({
                    "ticket": ticket,
                    "clientLabel": find_option(args, "--label"),
                    "localOnly": has_flag("--local-only"),
                    "dbPath": db_path,
                }),
                Duration::from_secs(20),
            )
        }
        "takeover" => daemon_call(&shm_path, "remote.takeover_stop", json!({})),
        "leave" => daemon_call(&shm_path, "remote.leave", json!({})),
        "stop" => daemon_call(&shm_path, "remote.stop", json!({})),
        other => Err(tr_format!(
            "Unknown remote subcommand {}. Expected: status, host, join, takeover, leave, stop, cloud-list",
            "不支持的 remote 子命令 {}, 可选: status, host, join, takeover, leave, stop, cloud-list",
            other
        )),
    }
}

fn sound(args: &[String]) -> Result<Value, String> {
    let song = match find_option(args, "--file") {
        Some(p) => rt_shared::sound::MidiSong::load_file(Path::new(&p))?,
        None => rt_shared::sound::MidiSong::default(),
    };
    let track = song.tracks.first().ok_or_else(|| {
        tr(
            "No playable track found in MIDI file",
            "MIDI 文件中无可用轨道",
        )
        .to_owned()
    })?;
    Ok(json!({
        "title": format!("{} · {}", song.name, track.title),
        "durationS": track.duration_s,
        "noteCount": track.notes.len(),
        "trackCount": song.tracks.len(),
        "canvas": track.build_piano_roll_canvas(0.0, false)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_virtual_command_returns_profiling_and_events() {
        let args: Vec<String> = vec![
            "diagnostics".into(),
            "--virtual".into(),
            "--profiling".into(),
            "--events".into(),
        ];
        let doc = run("diagnostics", &args).unwrap().unwrap();
        assert_eq!(doc["kind"], "firmware_diagnostics");
        assert_eq!(doc["source"], "virtual");
        assert_eq!(doc["profiling"]["modules"].as_array().unwrap().len(), 16);
        assert!(doc["eventLog"]["fgCount"].as_u64().unwrap() >= 1);

        let reset_args: Vec<String> = vec![
            "diagnostics".into(),
            "--virtual".into(),
            "--reset-profiling".into(),
            "--clear-events".into(),
        ];
        let after = run("diagnostics", &reset_args).unwrap().unwrap();
        assert_eq!(after["resetProfiling"], true);
        assert_eq!(after["clearEvents"], true);
        assert_eq!(after["eventLog"]["fgCount"], 0);
    }
}
