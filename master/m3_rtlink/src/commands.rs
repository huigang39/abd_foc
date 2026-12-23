use crate::transport::{
    DebugInterface, TransportKind,
    profile::{DeviceProfile, ObjectIo, parse_hex_or_u32},
};
use rt_shared::terminal::{
    options::{find_option, required_option},
    tr,
};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

pub fn schema() -> Vec<Value> {
    vec![
        json!({"name":"history","description":tr("Read recorded samples offline","只读查询设备和历史波形"),"usage":"rtlink history --db <data/abd_foc.sqlite3> --model <model> --query <JSON> --compact"}),
        json!({"name": "records", "description": tr("List device recordings or export a session or calibration", "列出设备记录, 或按编号导出波形 CSV 或校准曲线"), "usage": "rtlink records --db <data/abd_foc.sqlite3> [--model <model> --sn <sn>] [--session <id> | --calibration <id>] [--output-dir <dir>]"}),
        json!({"name": "diagnostics", "args": ["[--profile <profile.json>]", "[--port <daemon_port>]", "[--virtual]", "[--profiling]", "[--events]", "[--domain <all|isr|foreground>]", "[--reset-profiling]", "[--clear-events]"], "description": tr("Read firmware module profiling timings and RAM runtime event logs via daemon, J-Link, or virtual actuator", "通过后台服务, J-Link 或虚拟执行器读取固件模块耗时测量与 RAM 运行事件记录")}),
        json!({"name": "daemon", "args": ["[--port <port>]", "[--profile <profile.json>]", "[--scope-port <port>]", "[--virtual]"], "description": tr("Run shared background rtlink JSON-RPC daemon for concurrent rtstudio GUI and CLI access (pass --virtual to default to in-memory loopback actuator)", "启动 rtlink 后台通信服务, 工作台和命令行可同时使用该服务 (传入 --virtual 默认启用内存环回虚拟执行器)")}),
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
            .map(|s| s.parse::<i64>().map_err(|_| format!("编号无效 {s}")))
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

fn daemon_rpc(port: u16, method: &str, params: Value) -> Result<Value, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("无法连接本地 rtlink 后台服务 (127.0.0.1:{port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    });
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| format!("发送 RPC 请求失败: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| format!("读取 RPC 响应失败: {e}"))?;
    let mut parsed: Value =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("解析 RPC 响应失败: {e}"))?;
    if let Some(err) = parsed.get("error") {
        return Err(err["message"].as_str().unwrap_or("操作失败").to_owned());
    }
    Ok(parsed["result"].take())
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
        return Err(format!(
            "不支持的事件域 {domain}, 请使用 all, isr 或 foreground"
        ));
    }

    if let Some(port_str) = find_option(args, "--port") {
        let port: u16 = port_str
            .parse()
            .map_err(|_| format!("端口号无效: {port_str}"))?;
        if reset_profiling {
            let _ = daemon_rpc(port, "diagnostics.reset_profiling", json!({}))?;
        }
        if clear_events {
            let _ = daemon_rpc(port, "diagnostics.clear_event_log", json!({}))?;
        }
        if reset_mask != 0 {
            std::thread::sleep(Duration::from_millis(350));
        }
        let mut out = json!({
            "kind": "firmware_diagnostics",
            "source": "daemon",
            "port": port,
            "domain": domain,
            "resetProfiling": reset_profiling,
            "clearEvents": clear_events
        });
        if include_profiling {
            let p = daemon_rpc(port, "diagnostics.profiling", json!({}))?;
            out["connected"] = p["connected"].clone();
            out["stale"] = p["stale"].clone();
            out["profiling"] = p["profiling"].clone();
        }
        if include_events {
            let e = daemon_rpc(port, "diagnostics.events", json!({"domain": domain}))?;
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
            return Err(
                "请指定 --profile <profile.json>, --port <daemon_port> 或 --virtual".into(),
            );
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
        let probe = find_option(args, "--probe")
            .or_else(|| find_option(args, "--serial"))
            .map(|s| s.parse::<u32>().map_err(|_| format!("探针序列号无效: {s}")))
            .transpose()?;
        let device = find_option(args, "--device");
        let interface = match find_option(args, "--interface")
            .unwrap_or_else(|| "swd".to_owned())
            .to_ascii_lowercase()
            .as_str()
        {
            "jtag" => DebugInterface::Jtag,
            _ => DebugInterface::Swd,
        };
        let speed_khz = find_option(args, "--speed-khz")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(4_000);
        let io = ObjectIo::open(
            Some(&profile),
            Some(TransportKind::Jlink),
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
        "source": if has_flag("--virtual") { "virtual" } else { "jlink" },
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
    let port = find_option(args, "--port")
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let scope_port = find_option(args, "--scope-port").and_then(|s| s.parse::<u16>().ok());
    let prof = find_option(args, "--profile");
    let virtual_mode = args.iter().any(|a| a == "--virtual");
    crate::daemon::run_daemon_with_options(
        port,
        prof.as_deref().map(Path::new),
        scope_port,
        virtual_mode,
    )
}

fn sound(args: &[String]) -> Result<Value, String> {
    let song = match find_option(args, "--file") {
        Some(p) => rt_shared::sound::MidiSong::load_file(Path::new(&p))?,
        None => rt_shared::sound::MidiSong::default(),
    };
    let track = song
        .tracks
        .first()
        .ok_or_else(|| "MIDI 文件中无可用轨道".to_owned())?;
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
