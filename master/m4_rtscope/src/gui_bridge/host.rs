use super::{
    GuiBridgeEvent, GuiChannelSpec, GuiLogEntry, GuiWriteAck, widgets::parse_control_list,
};
use crate::input::HubState;
use rt_shared::gui::{GuiWriteCommand, bridge_discovery_file};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    io::{BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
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
            text_parser: HubState::stream(1024, None),
            active: false,
            source: String::new(),
            session_counter: 0,
        }));

        let running_bg = Arc::clone(&running);
        let inner_bg = Arc::clone(&inner);
        let active_clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        thread::spawn(move || {
            for stream in listener.incoming() {
                if !running_bg.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else {
                    continue;
                };
                if active_clients.load(Ordering::Acquire) >= 32 {
                    drop(stream);
                    continue;
                }
                active_clients.fetch_add(1, Ordering::AcqRel);
                let clients = Arc::clone(&active_clients);
                let inner_c = Arc::clone(&inner_bg);
                let wake_c = Arc::clone(&on_wake);
                thread::spawn(move || {
                    struct Guard(Arc<std::sync::atomic::AtomicUsize>);
                    impl Drop for Guard {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::AcqRel);
                        }
                    }
                    let _g = Guard(clients);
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
                g.pending_writes
                    .push_back(GuiWriteCommand { seq, key, value });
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

fn push_bridge_event(events: &mut VecDeque<GuiBridgeEvent>, ev: GuiBridgeEvent) {
    const MAX_BRIDGE_EVENTS: usize = 4096;
    if events.len() >= MAX_BRIDGE_EVENTS {
        events.pop_front();
    }
    events.push_back(ev);
}

fn write_http_json(stream: &mut TcpStream, status: &str, value: &Value) {
    let body = value.to_string();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn handle_host_conn(
    mut stream: TcpStream,
    inner: &Arc<Mutex<HostInner>>,
    wake: &(dyn Fn() + Send + Sync),
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    if rt_shared::fs_util::read_bounded_line(&mut reader, &mut request_line, 16 * 1024).unwrap_or(0)
        == 0
    {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let path = raw_path.split('?').next().unwrap_or(raw_path);

    let mut content_length = 0usize;
    let mut header_count = 0usize;
    loop {
        let mut line = String::new();
        let Ok(n) = rt_shared::fs_util::read_bounded_line(&mut reader, &mut line, 16 * 1024) else {
            return;
        };
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        header_count += 1;
        if header_count > 64 {
            write_http_json(
                &mut stream,
                "431 Request Header Fields Too Large",
                &json!({"ok":false,"error":"too many headers"}),
            );
            return;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse::<usize>().unwrap_or(0);
        }
    }

    if content_length > 4 * 1024 * 1024 {
        write_http_json(
            &mut stream,
            "413 Payload Too Large",
            &json!({"ok":false,"error":"payload too large"}),
        );
        return;
    }
    let mut body = vec![0u8; content_length];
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
                .unwrap_or("stream")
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
                g.pending_writes.clear();
                g.source = source.clone();
                g.control_keys = controls.iter().map(|c| c.key.clone()).collect();
                g.text_parser = HubState::stream(1024, None);
                push_bridge_event(
                    &mut g.events,
                    GuiBridgeEvent::SessionOpened {
                        source,
                        channels,
                        panels,
                        controls,
                        window_seconds,
                        focus_operate,
                    },
                );
            }
            wake();
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({"ok": true, "session": session_id}),
            );
        }
        ("POST", "/session/close") => {
            if let Ok(mut g) = inner.lock() {
                g.active = false;
                g.pending_writes.clear();
                g.control_keys.clear();
                push_bridge_event(&mut g.events, GuiBridgeEvent::SessionClosed);
            }
            wake();
            write_http_json(&mut stream, "200 OK", &json!({"ok": true}));
        }
        ("POST", "/ingest") => {
            let (ingested, writes, control_keys) = {
                let Ok(mut state) = inner.lock() else {
                    write_http_json(
                        &mut stream,
                        "500 Internal Server Error",
                        &json!({"ok":false,"error":"bridge unavailable"}),
                    );
                    return;
                };
                let batch = match super::batch::Batch::decode(&body, &mut state.text_parser) {
                    Ok(batch) => batch,
                    Err(message) => {
                        drop(state);
                        write_http_json(
                            &mut stream,
                            "400 Bad Request",
                            &json!({"ok":false,"error":message}),
                        );
                        return;
                    }
                };
                let count = batch.rows.len();
                if count > 0 {
                    state.active = true;
                    push_bridge_event(
                        &mut state.events,
                        GuiBridgeEvent::RowsBatch {
                            columns: batch.columns,
                            rows: batch.rows,
                        },
                    );
                }
                (
                    count,
                    state.pending_writes.drain(..).collect::<Vec<_>>(),
                    state.control_keys.clone(),
                )
            };
            if ingested > 0 {
                wake();
            }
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
            let message = rt_shared::diagnostics::log_message(
                doc.get("message").and_then(Value::as_str).unwrap_or(""),
            );
            if !message.is_empty() {
                let level = doc
                    .get("level")
                    .and_then(Value::as_str)
                    .unwrap_or("info")
                    .to_owned();
                let source = doc
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("stream")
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
