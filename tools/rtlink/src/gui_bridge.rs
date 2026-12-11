use crate::profile::{DeviceProfile, ObjectEntry};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuiWriteCommand {
    pub seq: u64,
    pub key: String,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub struct GuiStreamConfig {
    pub port: u16,
    pub source: String,
    pub panels: Vec<Vec<String>>,
    pub controls: Vec<Value>,
    pub window_s: f64,
}

pub struct GuiStreamClient {
    port: u16,
    columns: Vec<String>,
    control_keys: Vec<String>,
    pending_rows: Vec<Vec<f64>>,
    last_flush: Instant,
    last_readback: Instant,
    connected: bool,
}

fn is_widget_kind(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "switch"
            | "bool"
            | "toggle"
            | "slider"
            | "range"
            | "select"
            | "enum"
            | "number"
            | "num"
            | "step"
            | "input"
    )
}

fn parse_json_scalar(raw: &str) -> Value {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return json!(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return json!(false);
    }
    if let Ok(n) = t.parse::<i64>() {
        return json!(n);
    }
    if let Ok(f) = t.parse::<f64>()
        && f.is_finite()
    {
        return json!(f);
    }
    json!(t)
}

pub fn parse_widget_spec(spec: &str) -> Result<Value, String> {
    let raw_parts: Vec<&str> = spec.split(':').map(str::trim).collect();
    if raw_parts.len() < 2 || raw_parts[0].is_empty() {
        return Err(format!(
            "无效的 --widget \"{spec}\". 示例: g_enable:switch:0,1:使能 | g_kp:slider:0:10:0.1:增益 | mode:select:0=关,1=开:模式"
        ));
    }
    let split_idx = raw_parts
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, tok)| is_widget_kind(tok).then_some(i))
        .unwrap_or(1);
    let key = raw_parts[..split_idx].join(":");
    let rest = &raw_parts[split_idx..];
    let kind = rest.first().copied().unwrap_or("number").to_ascii_lowercase();
    match kind.as_str() {
        "switch" | "bool" | "toggle" => {
            let (off_val, on_val, label) = if rest.len() >= 3 && rest[1].contains(',') {
                let (a, b) = rest[1].split_once(',').unwrap_or(("0", "1"));
                (
                    parse_json_scalar(a),
                    parse_json_scalar(b),
                    rest[2..].join(":"),
                )
            } else {
                (
                    json!(false),
                    json!(true),
                    if rest.len() >= 2 {
                        rest[1..].join(":")
                    } else {
                        key.clone()
                    },
                )
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "switch",
                "off": off_val,
                "on": on_val
            }))
        }
        "slider" | "range" => {
            if rest.len() < 3 {
                return Err(format!(
                    "slider 控件\"{spec}\"需要提供 min 和 max, 例如 g_kp:slider:0:10:0.1:增益"
                ));
            }
            let min = rest[1]
                .parse::<f64>()
                .map_err(|_| format!("slider 最小值\"{}\"无效", rest[1]))?;
            let max = rest[2]
                .parse::<f64>()
                .map_err(|_| format!("slider 最大值\"{}\"无效", rest[2]))?;
            let (step, label) = if rest.len() >= 4 {
                if let Ok(st) = rest[3].parse::<f64>() {
                    (
                        st,
                        if rest.len() >= 5 {
                            rest[4..].join(":")
                        } else {
                            key.clone()
                        },
                    )
                } else {
                    (((max - min).abs() / 100.0).max(0.001), rest[3..].join(":"))
                }
            } else {
                (((max - min).abs() / 100.0).max(0.001), key.clone())
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "slider",
                "min": min,
                "max": max,
                "step": step
            }))
        }
        "select" | "enum" => {
            if rest.len() < 2 || rest[1].is_empty() {
                return Err(format!(
                    "select 控件\"{spec}\"需要提供枚举项, 例如 mode:select:0=关,1=开:模式"
                ));
            }
            let mut options = Vec::new();
            for pair in rest[1].split([',', '|']) {
                let pair = pair.trim();
                if pair.is_empty() {
                    continue;
                }
                let (v, l) = pair.split_once('=').unwrap_or((pair, pair));
                options.push(json!({
                    "value": parse_json_scalar(v.trim()),
                    "label": l.trim()
                }));
            }
            let label = if rest.len() >= 3 {
                rest[2..].join(":")
            } else {
                key.clone()
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "select",
                "options": options
            }))
        }
        "number" | "num" | "step" | "input" => {
            let (step, label) = if rest.len() >= 2 {
                if let Ok(st) = rest[1].parse::<f64>() {
                    (
                        st,
                        if rest.len() >= 3 {
                            rest[2..].join(":")
                        } else {
                            key.clone()
                        },
                    )
                } else {
                    (0.1, rest[1..].join(":"))
                }
            } else {
                (0.1, key.clone())
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "number",
                "step": step
            }))
        }
        other => Err(format!(
            "未知控件类型\"{other}\"(支持: switch, slider, select, number)"
        )),
    }
}

pub fn normalize_controls_json(doc: &Value) -> Result<Vec<Value>, String> {
    let arr = doc
        .as_array()
        .or_else(|| doc.get("controls").and_then(Value::as_array))
        .ok_or("controls 须为 JSON 数组或包含 controls 数组的对象")?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(spec) = item.as_str() {
            out.push(parse_widget_spec(spec)?);
            continue;
        }
        let Some(obj) = item.as_object() else {
            return Err("控件项须为对象或字符串描述".into());
        };
        let key = obj
            .get("key")
            .or_else(|| obj.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("控件项缺少 key 字段")?;
        let label = obj
            .get("label")
            .or_else(|| obj.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(key);
        let raw_widget = obj
            .get("widget")
            .or_else(|| obj.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("number")
            .to_ascii_lowercase();
        let widget = match raw_widget.as_str() {
            "switch" | "bool" | "toggle" => "switch",
            "slider" | "range" => "slider",
            "select" | "enum" => "select",
            _ => "number",
        };
        let mut norm = json!({
            "key": key,
            "label": label,
            "widget": widget
        });
        for field in ["value", "min", "max", "step", "on", "off", "group", "unit", "options"] {
            if let Some(v) = obj.get(field) {
                norm[field] = v.clone();
            }
        }
        out.push(norm);
    }
    Ok(out)
}

fn entry_to_control(entry: &ObjectEntry) -> Option<Value> {
    if !entry.writable {
        return None;
    }
    let key = entry.key();
    let label = entry.display_name();
    let dtype = entry.data_type.to_ascii_lowercase();
    let mut item = if dtype == "bool" {
        json!({
            "key": key,
            "label": label,
            "widget": "switch",
            "off": false,
            "on": true
        })
    } else if !entry.enum_labels.is_empty() {
        let mut opts: Vec<(i64, Value, String)> = entry
            .enum_labels
            .iter()
            .map(|(k, v)| {
                let sort_k = k.trim().parse::<i64>().unwrap_or(i64::MAX);
                (sort_k, parse_json_scalar(k), v.clone())
            })
            .collect();
        opts.sort_by_key(|x| x.0);
        let options: Vec<Value> = opts
            .into_iter()
            .map(|(_, v, l)| json!({"value": v, "label": l}))
            .collect();
        json!({
            "key": key,
            "label": label,
            "widget": "select",
            "options": options
        })
    } else if let (Some(lo), Some(hi)) = (entry.min, entry.max)
        && hi > lo
    {
        let is_int = matches!(
            dtype.as_str(),
            "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64"
        );
        let step = if is_int {
            1.0
        } else {
            ((hi - lo) / 200.0).max(1e-4)
        };
        json!({
            "key": key,
            "label": label,
            "widget": "slider",
            "min": lo,
            "max": hi,
            "step": step
        })
    } else {
        let is_int = matches!(
            dtype.as_str(),
            "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64"
        );
        let mut obj = json!({
            "key": key,
            "label": label,
            "widget": "number",
            "step": if is_int { 1.0 } else { 0.1 }
        });
        if let Some(lo) = entry.min {
            obj["min"] = json!(lo);
        }
        if let Some(hi) = entry.max {
            obj["max"] = json!(hi);
        }
        obj
    };
    if let Some(g) = &entry.group {
        item["group"] = json!(g);
    }
    if let Some(u) = &entry.unit {
        item["unit"] = json!(u);
    }
    Some(item)
}

pub fn controls_from_profile(profile: &DeviceProfile) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for entry in profile.pdo.rxpdo.iter().chain(profile.sdo.iter()) {
        let key = entry.key().to_owned();
        if seen.insert(key)
            && let Some(ctrl) = entry_to_control(entry)
        {
            out.push(ctrl);
        }
    }
    out
}

pub fn bridge_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir.join("gui-bridge.json")
}

pub fn bridge_post_json(port: u16, path: &str, body: &Value) -> Result<Value, String> {
    let payload = body.to_string();
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(500),
    )
    .map_err(|e| format!("无法连接 abd_foc GUI 本地端口 127.0.0.1:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送请求至 abd_foc GUI 失败: {e}"))?;
    let mut resp = String::new();
    stream
        .read_to_string(&mut resp)
        .map_err(|e| format!("读取 abd_foc GUI 响应失败: {e}"))?;
    let body_text = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<Value>(body_text)
        .map_err(|e| format!("解析 abd_foc GUI 响应 JSON 失败: {e}"))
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
    let req = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    if stream.read_to_string(&mut resp).is_err() {
        return false;
    }
    let body_text = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<Value>(body_text)
        .ok()
        .is_some_and(|v| v.get("ok") == Some(&json!(true)))
}

pub fn discover_gui_port() -> Option<u16> {
    let bytes = fs::read(bridge_discovery_file()).ok()?;
    let doc = serde_json::from_slice::<Value>(&bytes).ok()?;
    let port = u16::try_from(doc.get("port")?.as_u64()?).ok()?;
    if probe_gui_health(port) {
        Some(port)
    } else {
        None
    }
}

pub fn find_rtstudio_executable() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "rtstudio.exe" } else { "rtstudio" };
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

pub fn ensure_gui_running(open_if_missing: bool, explicit_port: Option<u16>) -> Result<u16, String> {
    if let Some(p) = explicit_port {
        if probe_gui_health(p) {
            return Ok(p);
        }
        return Err(format!(
            "无法连接指定的 rtstudio GUI 端口 127.0.0.1:{p}, 请确认上位机已启动"
        ));
    }
    if let Some(p) = discover_gui_port() {
        return Ok(p);
    }
    if !open_if_missing {
        return Err(
            "未检测到正在运行的 rtstudio GUI 上位机(请先打开 rtstudio, 或去掉 --no-open 自动启动)"
                .into(),
        );
    }
    let exe = find_rtstudio_executable()
        .ok_or_else(|| "未找到 rtstudio 可执行程序".to_owned())?;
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

impl GuiStreamClient {
    pub fn open(
        cfg: &GuiStreamConfig,
        headers: &[String],
        profile: Option<&DeviceProfile>,
    ) -> Result<Self, String> {
        let channels: Vec<Value> = headers
            .iter()
            .map(|h| {
                let unit = profile
                    .and_then(|p| p.find_any(h))
                    .and_then(|e| e.unit.as_deref())
                    .unwrap_or("");
                json!({
                    "name": h,
                    "unit": unit
                })
            })
            .collect();
        let _ = bridge_post_json(
            cfg.port,
            "/session/open",
            &json!({
                "source": cfg.source,
                "channels": channels,
                "panels": cfg.panels,
                "controls": cfg.controls,
                "windowSeconds": cfg.window_s,
                "focusOperate": true
            }),
        )?;
        let control_keys: Vec<String> = cfg
            .controls
            .iter()
            .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_owned))
            .collect();
        Ok(Self {
            port: cfg.port,
            columns: headers.to_vec(),
            control_keys,
            pending_rows: Vec::with_capacity(64),
            last_flush: Instant::now(),
            last_readback: Instant::now(),
            connected: true,
        })
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn push_row(&mut self, t_s: f64, values: &[f64]) {
        if !self.connected {
            return;
        }
        let mut row = Vec::with_capacity(self.columns.len() + 1);
        row.push(t_s);
        row.extend_from_slice(&values[..values.len().min(self.columns.len())]);
        while row.len() < self.columns.len() + 1 {
            row.push(f64::NAN);
        }
        self.pending_rows.push(row);
    }

    pub fn poll_and_flush(&mut self, force: bool) -> Vec<GuiWriteCommand> {
        if !self.connected {
            return Vec::new();
        }
        let elapsed = self.last_flush.elapsed();
        if !self.pending_rows.is_empty()
            && (force || self.pending_rows.len() >= 64 || elapsed >= Duration::from_millis(20))
        {
            let rows = std::mem::take(&mut self.pending_rows);
            self.last_flush = Instant::now();
            match bridge_post_json(
                self.port,
                "/ingest",
                &json!({
                    "columns": self.columns,
                    "rows": rows
                }),
            ) {
                Ok(resp) => {
                    if let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone()) {
                        self.control_keys = ks;
                    }
                    return serde_json::from_value(resp["writes"].clone()).unwrap_or_default();
                }
                Err(_) => {
                    if !probe_gui_health(self.port) {
                        self.connected = false;
                    }
                    return Vec::new();
                }
            }
        }
        if elapsed >= Duration::from_millis(50) {
            self.last_flush = Instant::now();
            match bridge_post_json(self.port, "/writes/take", &json!({})) {
                Ok(resp) => {
                    if let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone()) {
                        self.control_keys = ks;
                    }
                    return serde_json::from_value(resp["writes"].clone()).unwrap_or_default();
                }
                Err(_) => {
                    if !probe_gui_health(self.port) {
                        self.connected = false;
                    }
                }
            }
        }
        Vec::new()
    }

    pub fn take_due_readback_keys(&mut self) -> Vec<String> {
        if !self.connected || self.last_readback.elapsed() < Duration::from_millis(250) {
            return Vec::new();
        }
        self.last_readback = Instant::now();
        self.control_keys
            .iter()
            .filter(|k| {
                !k.trim().is_empty()
                    && !self
                        .columns
                        .iter()
                        .any(|col| col.eq_ignore_ascii_case(k.trim()))
            })
            .cloned()
            .collect()
    }

    pub fn push_control_values(&mut self, values: serde_json::Map<String, Value>) {
        if !self.connected || values.is_empty() {
            return;
        }
        if let Ok(resp) = bridge_post_json(
            self.port,
            "/controls/values",
            &json!({"values": values}),
        ) && let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone())
        {
            self.control_keys = ks;
        }
    }

    pub fn ack_write(&self, seq: u64, key: &str, result: Result<Value, String>) {
        if !self.connected {
            return;
        }
        let payload = match result {
            Ok(v) => json!({
                "seq": seq,
                "key": key,
                "ok": true,
                "value": v
            }),
            Err(err) => json!({
                "seq": seq,
                "key": key,
                "ok": false,
                "message": err
            }),
        };
        let _ = bridge_post_json(self.port, "/writes/ack", &payload);
    }

    pub fn push_log(&self, level: &str, message: &str) {
        if !self.connected || message.trim().is_empty() {
            return;
        }
        let _ = bridge_post_json(
            self.port,
            "/log",
            &json!({
                "level": level,
                "source": "rtlink",
                "message": message
            }),
        );
    }

    pub fn close(&mut self) {
        if !self.connected {
            return;
        }
        let _ = self.poll_and_flush(true);
        let _ = bridge_post_json(self.port, "/session/close", &json!({}));
        self.connected = false;
    }
}
