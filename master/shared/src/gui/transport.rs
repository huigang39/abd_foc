use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn bridge_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir.join("gui-bridge.json")
}

pub fn bridge_post_json(port: u16, path: &str, body: &impl Serialize) -> Result<Value, String> {
    post_json("127.0.0.1", port, path, body)
}

pub fn post_json(
    host: &str,
    port: u16,
    path: &str,
    body: &impl Serialize,
) -> Result<Value, String> {
    if host.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
        || path.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
    {
        return Err("无效的 GUI 请求地址或路径".into());
    }
    let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let mut stream = if host == "127.0.0.1" {
        TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(500),
        )
    } else {
        TcpStream::connect((host, port))
    }
    .map_err(|e| format!("无法连接 GUI ({host}:{port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let header = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|()| stream.write_all(&payload))
        .map_err(|e| format!("发送 GUI 请求失败: {e}"))?;
    let mut resp = String::new();
    stream
        .take(4 * 1024 * 1024)
        .read_to_string(&mut resp)
        .map_err(|e| format!("读取 GUI 响应失败: {e}"))?;
    let (headers, text) = resp.split_once("\r\n\r\n").ok_or("无效的 GUI 响应")?;
    let doc =
        serde_json::from_str::<Value>(text).map_err(|e| format!("解析 GUI 响应 JSON 失败: {e}"))?;
    let status = headers
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok());
    if !matches!(status, Some(200..=299)) || doc["ok"] == false {
        return Err(doc["error"].as_str().unwrap_or("GUI 拒绝了请求").to_owned());
    }
    Ok(doc)
}

pub fn probe_gui_health(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(250),
    ) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let req =
        format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    if stream.take(64 * 1024).read_to_string(&mut resp).is_err() {
        return false;
    }
    let body_text = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<Value>(body_text)
        .ok()
        .is_some_and(|v| v.get("ok") == Some(&json!(true)))
}

pub fn discover_gui_port() -> Option<u16> {
    let file = bridge_discovery_file();
    let bytes = fs::read(file).ok()?;
    let doc = serde_json::from_slice::<Value>(&bytes).ok()?;
    let port = u16::try_from(doc.get("port")?.as_u64()?).ok()?;
    if probe_gui_health(port) {
        Some(port)
    } else {
        None
    }
}

pub fn find_rtstudio_executable() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "rtstudio.exe"
    } else {
        "rtstudio"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
        for anc in dir.ancestors().take(4) {
            let rel = anc.join("target").join("release").join(bin_name);
            if rel.is_file() {
                return Some(rel);
            }
            let dbg = anc.join("target").join("debug").join(bin_name);
            if dbg.is_file() {
                return Some(dbg);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors().take(3) {
            let rel = anc.join("target").join("release").join(bin_name);
            if rel.is_file() {
                return Some(rel);
            }
            let dbg = anc.join("target").join("debug").join(bin_name);
            if dbg.is_file() {
                return Some(dbg);
            }
        }
    }
    Some(PathBuf::from(bin_name))
}

pub fn ensure_gui_running(
    open_if_missing: bool,
    explicit_port: Option<u16>,
) -> Result<u16, String> {
    if let Some(p) = explicit_port {
        if probe_gui_health(p) {
            return Ok(p);
        }
        return Err(format!(
            "无法连接指定的 rtstudio GUI 端口 127.0.0.1:{p}, 请确认工作台已启动"
        ));
    }
    if let Some(p) = discover_gui_port() {
        return Ok(p);
    }
    if !open_if_missing {
        return Err(
            "未检测到正在运行的 RTStudio 工作台(请先打开 rtstudio, 或去掉 --no-open 自动启动)"
                .into(),
        );
    }
    let exe = find_rtstudio_executable().ok_or_else(|| "未找到 rtstudio 可执行程序".to_owned())?;
    Command::new(&exe)
        .arg("--operate")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("自动启动 rtstudio ({}) 失败: {e}", exe.display()))?;

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(120));
        if let Some(p) = discover_gui_port() {
            return Ok(p);
        }
    }
    Err("已启动 rtstudio, 但等待 GUI 本地桥接服务就绪超时".into())
}
