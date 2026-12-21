use rt_shared::terminal::{
    options::{find_option, required_option},
    tr,
};
use serde_json::{Value, json};
use std::path::Path;

pub fn schema() -> Vec<Value> {
    vec![
        json!({"name":"history","description":tr("Read recorded samples offline","只读查询设备和历史波形"),"usage":"rtlink history --devices <project/devices> --query <JSON> --compact"}),
        json!({"name": "records", "description": tr("List device recordings or export a session or calibration", "列出设备记录, 或按编号导出波形 CSV 或校准曲线"), "usage": "rtlink records --dir <project/devices/SN> [--session <id> | --calibration <id>]"}),
        json!({"name": "daemon", "args": ["[--port <port>]", "[--profile <profile.json>]", "[--scope-port <port>]", "[--virtual]"], "description": tr("Run shared background rtlink JSON-RPC daemon for concurrent rtstudio GUI and CLI access (pass --virtual to default to in-memory loopback actuator)", "启动 rtlink 后台通信服务, 工作台和命令行可同时使用该服务 (传入 --virtual 默认启用内存环回虚拟执行器)")}),
        json!({"name": "midi", "args": ["--file <song.mid>"], "description": tr("Inspect MIDI excitation notes and piano-roll vector canvas preview", "解析 MIDI 激励乐曲音符与钢琴卷帘矢量预览帧")}),
    ]
}

pub fn run(command: &str, args: &[String]) -> Option<Result<Value, String>> {
    Some(match command {
        "records" => records(args),
        "history" => (|| {
            let dir = required_option(args, "--devices")?;
            let query = required_option(args, "--query")?;
            crate::daemon::recording_history(Path::new(&dir), &query)
        })(),
        "daemon" => daemon(args),
        "midi" => midi(args),
        _ => return None,
    })
}

fn records(args: &[String]) -> Result<Value, String> {
    let dir = required_option(args, "--dir")?;
    let number = |name: &str| {
        find_option(args, name)
            .map(|s| s.parse::<i64>().map_err(|_| format!("编号无效 {s}")))
            .transpose()
    };
    crate::daemon::recordings(
        std::path::Path::new(&dir),
        number("--session")?,
        number("--calibration")?,
    )
}

fn daemon(args: &[String]) -> Result<Value, String> {
    let port = find_option(args, "--port")
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let scope_port = find_option(args, "--scope-port").and_then(|s| s.parse::<u16>().ok());
    let prof = find_option(args, "--profile");
    if args.iter().any(|a| a == "--virtual") {
        unsafe { std::env::set_var("RTLINK_VIRTUAL", "1") };
    }
    crate::daemon::run_daemon(port, prof.as_deref().map(Path::new), scope_port)
}

fn midi(args: &[String]) -> Result<Value, String> {
    let song = match find_option(args, "--file") {
        Some(p) => actuator_motion::midi::MidiSong::load_file(Path::new(&p))?,
        None => actuator_motion::midi::MidiSong::default(),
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
