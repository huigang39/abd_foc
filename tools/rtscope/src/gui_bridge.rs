use crate::hub::{HubState, normalize_controls_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiChannelSpec {
    pub name: String,
    #[serde(default)]
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuiControlOption {
    pub value: Value,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuiControlWidgetKind {
    Switch,
    Slider,
    Select,
    Number,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuiControlSpec {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    pub kind: GuiControlWidgetKind,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default = "default_off_val")]
    pub off: Value,
    #[serde(default = "default_on_val")]
    pub on: Value,
    #[serde(default)]
    pub options: Vec<GuiControlOption>,
}

fn default_off_val() -> Value {
    json!(false)
}

fn default_on_val() -> Value {
    json!(true)
}

impl GuiControlSpec {
    pub fn from_json(v: &Value) -> Option<Self> {
        let key = v
            .get("key")
            .or_else(|| v.get("id"))
            .and_then(Value::as_str)?
            .trim();
        if key.is_empty() {
            return None;
        }
        let label = v
            .get("label")
            .or_else(|| v.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(key);
        let kind_raw = v
            .get("widget")
            .or_else(|| v.get("kind"))
            .or_else(|| v.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("number")
            .to_ascii_lowercase();
        let kind = match kind_raw.as_str() {
            "switch" | "bool" | "toggle" => GuiControlWidgetKind::Switch,
            "slider" | "range" => GuiControlWidgetKind::Slider,
            "select" | "enum" => GuiControlWidgetKind::Select,
            _ => GuiControlWidgetKind::Number,
        };
        let mut options = Vec::new();
        if let Some(arr) = v.get("options").and_then(Value::as_array) {
            for item in arr {
                if let Some(val) = item.get("value") {
                    let lbl = item
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| value_to_short_text(val));
                    options.push(GuiControlOption {
                        value: val.clone(),
                        label: lbl,
                    });
                }
            }
        }
        Some(Self {
            key: key.to_owned(),
            label: label.to_owned(),
            group: v
                .get("group")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            unit: v
                .get("unit")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            kind,
            value: v.get("value").cloned().filter(|x| !x.is_null()),
            min: v.get("min").and_then(Value::as_f64).filter(|x| x.is_finite()),
            max: v.get("max").and_then(Value::as_f64).filter(|x| x.is_finite()),
            step: v
                .get("step")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x > 0.0),
            off: v.get("off").cloned().unwrap_or_else(|| json!(false)),
            on: v.get("on").cloned().unwrap_or_else(|| json!(true)),
            options,
        })
    }
}

pub fn value_to_short_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        _ => v.to_string(),
    }
}

pub fn extract_profile_controls_and_units(
    profile_doc: &Value,
) -> (Vec<Value>, Vec<GuiChannelSpec>) {
    let mut controls = Vec::new();
    let mut channels = Vec::new();
    let mut seen_ctrl = std::collections::HashSet::new();
    let mut seen_ch = std::collections::HashSet::new();

    if let Some(tx_arr) = profile_doc
        .get("pdo")
        .and_then(|p| p.get("txpdo"))
        .and_then(Value::as_array)
    {
        for entry in tx_arr {
            if let Some(key) = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && seen_ch.insert(key.to_owned())
            {
                let unit = entry
                    .get("unit")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                channels.push(GuiChannelSpec {
                    name: key.to_owned(),
                    unit,
                });
            }
        }
    }

    let candidate_arrays = [
        profile_doc
            .get("pdo")
            .and_then(|p| p.get("rxpdo"))
            .and_then(Value::as_array),
        profile_doc.get("sdo").and_then(Value::as_array),
    ];
    for arr in candidate_arrays.into_iter().flatten() {
        for entry in arr {
            let writable = entry
                .get("writable")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if !writable {
                continue;
            }
            let Some(key) = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if !seen_ctrl.insert(key.to_owned()) {
                continue;
            }
            let label = entry
                .get("label")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(key);
            let group = entry.get("group").and_then(Value::as_str);
            let unit = entry.get("unit").and_then(Value::as_str);
            let dtype = entry
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("f32")
                .to_ascii_lowercase();
            let min = entry.get("min").and_then(Value::as_f64);
            let max = entry.get("max").and_then(Value::as_f64);
            let enums = entry
                .get("enumLabels")
                .or_else(|| entry.get("options"))
                .and_then(Value::as_object);

            let mut item = if dtype == "bool" {
                json!({
                    "key": key,
                    "label": label,
                    "widget": "switch",
                    "off": false,
                    "on": true
                })
            } else if let Some(map) = enums
                && !map.is_empty()
            {
                let mut opts: Vec<(i64, Value, String)> = map
                    .iter()
                    .map(|(k, v)| {
                        let sort_k = k.trim().parse::<i64>().unwrap_or(i64::MAX);
                        let val = if let Ok(i) = k.trim().parse::<i64>() {
                            json!(i)
                        } else if let Ok(f) = k.trim().parse::<f64>() {
                            json!(f)
                        } else {
                            json!(k)
                        };
                        (sort_k, val, v.as_str().unwrap_or(k).to_owned())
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
            } else if let (Some(lo), Some(hi)) = (min, max)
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
                if let Some(lo) = min {
                    obj["min"] = json!(lo);
                }
                if let Some(hi) = max {
                    obj["max"] = json!(hi);
                }
                obj
            };
            if let Some(g) = group {
                item["group"] = json!(g);
            }
            if let Some(u) = unit {
                item["unit"] = json!(u);
                if seen_ch.insert(key.to_owned()) {
                    channels.push(GuiChannelSpec {
                        name: key.to_owned(),
                        unit: u.to_owned(),
                    });
                }
            }
            controls.push(item);
        }
    }
    (controls, channels)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuiWriteCommand {
    pub seq: u64,
    pub key: String,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuiWriteAck {
    pub seq: u64,
    pub key: String,
    pub ok: bool,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiLogEntry {
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum GuiBridgeEvent {
    SessionOpened {
        source: String,
        channels: Vec<GuiChannelSpec>,
        panels: Vec<Vec<String>>,
        controls: Vec<GuiControlSpec>,
        window_seconds: Option<f64>,
        focus_operate: bool,
    },
    SessionClosed,
    RowsBatch {
        columns: Vec<String>,
        rows: Vec<Vec<f64>>,
    },
    ControlsUpdated(Vec<GuiControlSpec>),
    ControlValues(serde_json::Map<String, Value>),
    WriteAck(GuiWriteAck),
    Log(GuiLogEntry),
    Fault(Option<String>),
    Warning(Option<String>),
}

pub fn bridge_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir.join("gui-bridge.json")
}

struct HostInner {
    events: VecDeque<GuiBridgeEvent>,
    pending_writes: VecDeque<GuiWriteCommand>,
    control_keys: Vec<String>,
    text_parser: HubState,
    active: bool,
    source: String,
    session_counter: u64,
}

pub struct GuiBridgeHost {
    port: u16,
    pid: u32,
    registered_file: Option<PathBuf>,
    running: Arc<AtomicBool>,
    next_write_seq: AtomicU64,
    inner: Arc<Mutex<HostInner>>,
}

impl GuiBridgeHost {
    pub fn start(
        register_discovery: bool,
        on_wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| format!("无法绑定 GUI 本地桥接端口: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("读取 GUI 桥接地址失败: {e}"))?
            .port();
        let pid = std::process::id();
        let registered_file = if register_discovery {
            let file = bridge_discovery_file();
            let started_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let doc = json!({
                "app": "rtstudio",
                "pid": pid,
                "port": port,
                "startedUnixMs": started_ms
            });
            if let Ok(bytes) = serde_json::to_vec_pretty(&doc) {
                let _ = fs::write(&file, bytes);
            }
            Some(file)
        } else {
            None
        };

        let running = Arc::new(AtomicBool::new(true));
        let inner = Arc::new(Mutex::new(HostInner {
            events: VecDeque::with_capacity(128),
            pending_writes: VecDeque::with_capacity(32),
            control_keys: Vec::new(),
            text_parser: HubState::new(1024, None, Vec::new()),
            active: false,
            source: String::new(),
            session_counter: 0,
        }));

        let running_bg = Arc::clone(&running);
        let inner_bg = Arc::clone(&inner);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if !running_bg.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else {
                    continue;
                };
                let inner_c = Arc::clone(&inner_bg);
                let wake_c = Arc::clone(&on_wake);
                thread::spawn(move || {
                    handle_host_conn(stream, &inner_c, &*wake_c);
                });
            }
        });

        Ok(Self {
            port,
            pid,
            registered_file,
            running,
            next_write_seq: AtomicU64::new(1),
            inner,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn drain_events(&self) -> Vec<GuiBridgeEvent> {
        let Ok(mut g) = self.inner.lock() else {
            return Vec::new();
        };
        g.events.drain(..).collect()
    }

    pub fn enqueue_write(&self, key: String, value: Value) -> u64 {
        let seq = self.next_write_seq.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut g) = self.inner.lock() {
            if let Some(existing) = g.pending_writes.iter_mut().find(|w| w.key == key) {
                existing.seq = seq;
                existing.value = value;
            } else {
                g.pending_writes.push_back(GuiWriteCommand { seq, key, value });
            }
        }
        seq
    }

    pub fn mark_disconnected(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.active = false;
            g.pending_writes.clear();
        }
    }

    pub fn set_control_keys(&self, keys: Vec<String>) {
        if let Ok(mut g) = self.inner.lock() {
            g.control_keys = keys;
        }
    }
}

impl Drop for GuiBridgeHost {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], self.port)),
            Duration::from_millis(50),
        );
        if let Some(file) = &self.registered_file
            && let Ok(bytes) = fs::read(file)
            && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
            && doc.get("pid").and_then(Value::as_u64) == Some(u64::from(self.pid))
        {
            let _ = fs::remove_file(file);
        }
    }
}

fn write_http_json(stream: &mut TcpStream, status: &str, value: &Value) {
    let body = value.to_string();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn parse_control_list(v: &Value) -> Vec<GuiControlSpec> {
    if let Ok(norm) = normalize_controls_json(v) {
        norm.iter().filter_map(GuiControlSpec::from_json).collect()
    } else if let Some(arr) = v.as_array() {
        arr.iter().filter_map(GuiControlSpec::from_json).collect()
    } else {
        Vec::new()
    }
}

fn handle_host_conn(mut stream: TcpStream, inner: &Arc<Mutex<HostInner>>, wake: &(dyn Fn() + Send + Sync)) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse::<usize>().unwrap_or(0);
        }
    }

    let mut body = vec![0u8; content_length.min(4 * 1024 * 1024)];
    if !body.is_empty() && reader.read_exact(&mut body).is_err() {
        return;
    }

    match (method, path) {
        ("GET", "/health") => {
            let (active, source) = inner
                .lock()
                .map(|g| (g.active, g.source.clone()))
                .unwrap_or((false, String::new()));
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({
                    "ok": true,
                    "app": "rtstudio",
                    "pid": std::process::id(),
                    "active": active,
                    "source": source
                }),
            );
        }
        ("POST", "/session/open") => {
            let doc = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let source = doc
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("rtlink")
                .to_owned();
            let mut channels = Vec::new();
            if let Some(arr) = doc.get("channels").and_then(Value::as_array) {
                for ch in arr {
                    if let Some(s) = ch.as_str() {
                        channels.push(GuiChannelSpec {
                            name: s.to_owned(),
                            unit: String::new(),
                        });
                    } else if let Some(name) = ch.get("name").and_then(Value::as_str) {
                        let unit = ch
                            .get("unit")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        channels.push(GuiChannelSpec {
                            name: name.to_owned(),
                            unit,
                        });
                    }
                }
            }
            let panels: Vec<Vec<String>> = doc
                .get("panels")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| p.as_array())
                        .map(|list| {
                            list.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect::<Vec<_>>()
                        })
                        .filter(|list| !list.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let controls = doc
                .get("controls")
                .map(parse_control_list)
                .unwrap_or_default();
            let window_seconds = doc
                .get("windowSeconds")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0);
            let focus_operate = doc
                .get("focusOperate")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let mut session_id = 1;
            if let Ok(mut g) = inner.lock() {
                g.session_counter = g.session_counter.wrapping_add(1).max(1);
                session_id = g.session_counter;
                g.active = true;
                g.source = source.clone();
                g.control_keys = controls.iter().map(|c| c.key.clone()).collect();
                g.text_parser = HubState::new(1024, None, Vec::new());
                g.events.push_back(GuiBridgeEvent::SessionOpened {
                    source,
                    channels,
                    panels,
                    controls,
                    window_seconds,
                    focus_operate,
                });
            }
            wake();
            write_http_json(&mut stream, "200 OK", &json!({"ok": true, "session": session_id}));
        }
        ("POST", "/session/close") => {
            if let Ok(mut g) = inner.lock() {
                g.active = false;
                g.events.push_back(GuiBridgeEvent::SessionClosed);
            }
            wake();
            write_http_json(&mut stream, "200 OK", &json!({"ok": true}));
        }
        ("POST", "/ingest") => {
            let mut ingested = 0usize;
            let mut writes: Vec<GuiWriteCommand> = Vec::new();
            if let Ok(doc) = serde_json::from_slice::<Value>(&body)
                && doc.is_object()
                && (doc.get("columns").is_some() || doc.get("samples").is_some())
            {
                if let (Some(cols_v), Some(rows_v)) = (
                    doc.get("columns").and_then(Value::as_array),
                    doc.get("rows").and_then(Value::as_array),
                ) {
                    let columns: Vec<String> = cols_v
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let mut rows = Vec::with_capacity(rows_v.len());
                    for r in rows_v {
                        if let Some(arr) = r.as_array()
                            && !arr.is_empty()
                        {
                            let vals: Vec<f64> = arr
                                .iter()
                                .map(|x| x.as_f64().unwrap_or(f64::NAN))
                                .collect();
                            rows.push(vals);
                        }
                    }
                    ingested = rows.len();
                    if let Ok(mut g) = inner.lock() {
                        if !g.active {
                            g.active = true;
                        }
                        if !rows.is_empty() {
                            g.events
                                .push_back(GuiBridgeEvent::RowsBatch { columns, rows });
                        }
                        writes = g.pending_writes.drain(..).collect();
                    }
                } else if let Some(samples_v) = doc.get("samples").and_then(Value::as_array) {
                    let mut columns: Vec<String> = Vec::new();
                    let mut rows: Vec<Vec<f64>> = Vec::with_capacity(samples_v.len());
                    for s in samples_v {
                        let Some(t) = s
                            .get("t")
                            .or_else(|| s.get("time_s"))
                            .and_then(Value::as_f64)
                            .filter(|v| v.is_finite())
                        else {
                            continue;
                        };
                        let Some(vals_obj) = s.get("values").and_then(Value::as_object) else {
                            continue;
                        };
                        let mut row = vec![f64::NAN; columns.len() + 1];
                        row[0] = t;
                        for (k, v) in vals_obj {
                            let Some(num) = v.as_f64().filter(|x| x.is_finite()) else {
                                continue;
                            };
                            let pos = if let Some(idx) = columns.iter().position(|c| c == k) {
                                idx
                            } else {
                                columns.push(k.clone());
                                row.push(f64::NAN);
                                columns.len() - 1
                            };
                            if pos + 1 < row.len() {
                                row[pos + 1] = num;
                            }
                        }
                        rows.push(row);
                    }
                    let width = columns.len() + 1;
                    for r in &mut rows {
                        r.resize(width, f64::NAN);
                    }
                    ingested = rows.len();
                    if let Ok(mut g) = inner.lock() {
                        if !g.active {
                            g.active = true;
                        }
                        if !rows.is_empty() {
                            g.events
                                .push_back(GuiBridgeEvent::RowsBatch { columns, rows });
                        }
                        writes = g.pending_writes.drain(..).collect();
                    }
                }
            } else {
                let text = String::from_utf8_lossy(&body);
                if let Ok(mut g) = inner.lock() {
                    for line in text.lines() {
                        g.text_parser.ingest_line(line);
                    }
                    let rows: Vec<Vec<f64>> = g.text_parser.pending_rows.drain(..).collect();
                    ingested = rows.len();
                    if !rows.is_empty() {
                        if !g.active {
                            g.active = true;
                        }
                        let columns = g.text_parser.channels.clone();
                        g.events
                            .push_back(GuiBridgeEvent::RowsBatch { columns, rows });
                    }
                    writes = g.pending_writes.drain(..).collect();
                }
            }
            if ingested > 0 {
                wake();
            }
            let control_keys = inner
                .lock()
                .map(|g| g.control_keys.clone())
                .unwrap_or_default();
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({
                    "ok": true,
                    "ingested": ingested,
                    "writes": writes,
                    "controlKeys": control_keys
                }),
            );
        }
        ("POST", "/controls") => {
            let doc = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!([]));
            let controls = parse_control_list(&doc);
            let count = controls.len();
            if let Ok(mut g) = inner.lock() {
                g.control_keys = controls.iter().map(|c| c.key.clone()).collect();
                g.events
                    .push_back(GuiBridgeEvent::ControlsUpdated(controls));
            }
            wake();
            write_http_json(&mut stream, "200 OK", &json!({"ok": true, "count": count}));
        }
        ("POST", "/controls/values") => {
            let doc = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            if let Some(map) = doc
                .get("values")
                .and_then(Value::as_object)
                .or_else(|| doc.as_object())
                .cloned()
                && !map.is_empty()
            {
                if let Ok(mut g) = inner.lock() {
                    g.events.push_back(GuiBridgeEvent::ControlValues(map));
                }
                wake();
            }
            let control_keys = inner
                .lock()
                .map(|g| g.control_keys.clone())
                .unwrap_or_default();
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({"ok": true, "controlKeys": control_keys}),
            );
        }
        ("POST", "/writes/take") | ("GET", "/writes/take") => {
            let (writes, control_keys): (Vec<GuiWriteCommand>, Vec<String>) = inner
                .lock()
                .map(|mut g| (g.pending_writes.drain(..).collect(), g.control_keys.clone()))
                .unwrap_or_default();
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({"ok": true, "writes": writes, "controlKeys": control_keys}),
            );
        }
        ("POST", "/writes/ack") => {
            if let Ok(ack) = serde_json::from_slice::<GuiWriteAck>(&body) {
                if let Ok(mut g) = inner.lock() {
                    g.events.push_back(GuiBridgeEvent::WriteAck(ack));
                }
                wake();
                write_http_json(&mut stream, "200 OK", &json!({"ok": true}));
            } else {
                write_http_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({"ok": false, "error": "invalid write ack"}),
                );
            }
        }
        ("POST", "/log") => {
            let doc = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let message = doc
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            if !message.is_empty() {
                let level = doc
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("info")
                    .to_owned();
                let source = doc
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("rtlink")
                    .to_owned();
                if let Ok(mut g) = inner.lock() {
                    g.events.push_back(GuiBridgeEvent::Log(GuiLogEntry {
                        level,
                        source,
                        message,
                    }));
                }
                wake();
            }
            write_http_json(&mut stream, "200 OK", &json!({"ok": true}));
        }
        ("POST", "/fault") | ("POST", "/warning") => {
            let is_warn = path == "/warning";
            let doc = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let clear = doc.get("clear").and_then(Value::as_bool) == Some(true);
            let msg = if clear {
                None
            } else {
                doc.get("message")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            if let Ok(mut g) = inner.lock() {
                if is_warn {
                    g.events.push_back(GuiBridgeEvent::Warning(msg.clone()));
                } else {
                    g.events.push_back(GuiBridgeEvent::Fault(msg.clone()));
                }
            }
            wake();
            write_http_json(&mut stream, "200 OK", &json!({"ok": true, "message": msg}));
        }
        _ => {
            write_http_json(
                &mut stream,
                "404 Not Found",
                &json!({"ok": false, "error": "not found"}),
            );
        }
    }
}

pub fn bridge_post_json(port: u16, path: &str, body: &Value) -> Result<Value, String> {
    let payload = body.to_string();
    let mut stream = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(500),
    )
    .map_err(|e| format!("无法连接 rtstudio GUI 本地端口 127.0.0.1:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送请求至 rtstudio GUI 失败: {e}"))?;
    let mut resp = String::new();
    stream
        .read_to_string(&mut resp)
        .map_err(|e| format!("读取 rtstudio GUI 响应失败: {e}"))?;
    let body_text = resp.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<Value>(body_text)
        .map_err(|e| format!("解析 rtstudio GUI 响应 JSON 失败: {e}"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_accepts_session_ingest_and_roundtrips_writes() {
        let host = GuiBridgeHost::start(false, Arc::new(|| {})).expect("start host");
        let port = host.port();
        assert!(probe_gui_health(port));

        let open_resp = bridge_post_json(
            port,
            "/session/open",
            &json!({
                "source": "rtlink:test",
                "channels": [{"name": "iq", "unit": "A"}, {"name": "speed", "unit": "rpm"}],
                "panels": [["iq"], ["speed"]],
                "controls": [
                    "g_enable:switch:0,1:使能",
                    "g_kp:slider:0:10:0.1:比例增益"
                ],
                "windowSeconds": 5.0
            }),
        )
        .expect("open session");
        assert_eq!(open_resp["ok"], json!(true));

        let seq1 = host.enqueue_write("g_kp".into(), json!(1.5));
        let seq2 = host.enqueue_write("g_kp".into(), json!(2.4));
        assert!(seq2 > seq1);
        host.enqueue_write("g_enable".into(), json!(1));

        let ingest_resp = bridge_post_json(
            port,
            "/ingest",
            &json!({
                "columns": ["iq", "speed"],
                "rows": [
                    [0.01, 1.25, 300.0],
                    [0.02, 1.30, 310.0]
                ]
            }),
        )
        .expect("ingest rows");
        assert_eq!(ingest_resp["ingested"], json!(2));
        let writes: Vec<GuiWriteCommand> =
            serde_json::from_value(ingest_resp["writes"].clone()).expect("parse writes");
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].key, "g_kp");
        assert_eq!(writes[0].value, json!(2.4));
        assert_eq!(writes[1].key, "g_enable");
        assert_eq!(writes[1].value, json!(1));

        bridge_post_json(
            port,
            "/writes/ack",
            &json!({
                "seq": writes[0].seq,
                "key": "g_kp",
                "ok": true,
                "value": 2.4
            }),
        )
        .expect("ack");

        let events = host.drain_events();
        assert_eq!(events.len(), 3);
        assert!(matches!(&events[0], GuiBridgeEvent::SessionOpened { controls, .. } if controls.len() == 2));
        assert!(matches!(&events[1], GuiBridgeEvent::RowsBatch { rows, .. } if rows.len() == 2));
        assert!(matches!(&events[2], GuiBridgeEvent::WriteAck(ack) if ack.ok && ack.key == "g_kp"));
    }

    #[test]
    fn extracts_typed_widgets_from_profile_json() {
        let prof = json!({
            "pdo": {
                "txpdo": [{"id": "iq", "name": "iq", "unit": "A"}],
                "rxpdo": [{"id": "iq_ref", "label": "电流给定", "type": "f32", "min": -5.0, "max": 5.0, "unit": "A"}]
            },
            "sdo": [
                {"id": "enable", "label": "使能", "type": "bool"},
                {"id": "mode", "label": "模式", "type": "u8", "enumLabels": {"0": "电流环", "1": "速度环"}}
            ]
        });
        let (ctrls, chans) = extract_profile_controls_and_units(&prof);
        assert_eq!(ctrls.len(), 3);
        assert_eq!(ctrls[0]["widget"], json!("slider"));
        assert_eq!(ctrls[1]["widget"], json!("switch"));
        assert_eq!(ctrls[2]["widget"], json!("select"));
        assert!(chans.iter().any(|c| c.name == "iq" && c.unit == "A"));
    }
}
