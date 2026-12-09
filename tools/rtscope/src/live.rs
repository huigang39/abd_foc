use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

const LIVE_HTML: &str = include_str!("live.html");

pub struct LiveConfig {
    pub host: String,
    pub port: u16,
    pub tail: Option<PathBuf>,
    pub udp: Option<u16>,
    pub stdin: bool,
    pub demo: bool,
    pub rate_hz: Option<f64>,
    pub window_s: f64,
    pub max_points: usize,
    pub title: String,
    pub panels: Vec<Vec<String>>,
    pub controls: Vec<Value>,
    pub open_browser: bool,
    pub rtlink_mcu: Option<String>,
    pub rtlink_probe: Option<String>,
    pub rtlink_speed_khz: Option<u32>,
    pub rtlink_transport: Option<String>,
    pub rtlink_interface: Option<String>,
    pub rtlink_slave: Option<u16>,
}

pub fn parse_widget_spec(spec: &str) -> Result<Value, String> {
    let raw_parts: Vec<&str> = spec.split(':').map(str::trim).collect();
    if raw_parts.len() < 2 || raw_parts[0].is_empty() {
        return Err(format!(
            "无效的 --widget “{spec}”。格式示例：0x6201:switch:开关名 | 0x6202:slider:0:2:0.05:增益 | 0x6000:select:0=关,1=开:模式"
        ));
    }
    let (key, rest) = if raw_parts.len() >= 3
        && (raw_parts[0].starts_with("0x") || raw_parts[0].starts_with("0X"))
        && raw_parts[1].chars().all(|c| c.is_ascii_digit())
    {
        (format!("{}:{}", raw_parts[0], raw_parts[1]), &raw_parts[2..])
    } else {
        (raw_parts[0].to_owned(), &raw_parts[1..])
    };
    let kind = rest.first().copied().unwrap_or("number").to_ascii_lowercase();
    match kind.as_str() {
        "switch" | "bool" | "toggle" => {
            let (off_val, on_val, label) = if rest.len() >= 3 && rest[1].contains(',') {
                let (a, b) = rest[1].split_once(',').unwrap_or(("0", "1"));
                (parse_json_scalar(a), parse_json_scalar(b), rest[2..].join(":"))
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
                    "slider 控件“{spec}”需要提供 min 和 max，例如 0x6202:slider:0:2:0.05:增益"
                ));
            }
            let min = rest[1]
                .parse::<f64>()
                .map_err(|_| format!("slider 最小值“{}”无效。", rest[1]))?;
            let max = rest[2]
                .parse::<f64>()
                .map_err(|_| format!("slider 最大值“{}”无效。", rest[2]))?;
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
                    "select 控件“{spec}”需要枚举项，例如 0x6000:select:0=关,1=开:模式"
                ));
            }
            let mut options = Vec::new();
            for pair in rest[1].split(|c| c == ',' || c == '|') {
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
        "number" | "num" | "step" => {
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
            "未知控件类型“{other}”（支持：switch、slider、select、number）。"
        )),
    }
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

pub fn normalize_controls_json(doc: &Value) -> Result<Vec<Value>, String> {
    let arr = doc
        .as_array()
        .or_else(|| doc.get("controls").and_then(Value::as_array))
        .ok_or("controls 须为 JSON 数组或包含 controls 数组的对象。")?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(spec) = item.as_str() {
            out.push(parse_widget_spec(spec)?);
            continue;
        }
        let Some(obj) = item.as_object() else {
            return Err("控件项须为对象或字符串描述。".into());
        };
        let key = obj
            .get("key")
            .or_else(|| obj.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("控件项缺少 key 字段。")?;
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
            "widget": widget,
        });
        if let Some(v) = obj.get("value") {
            norm["value"] = v.clone();
        }
        if let Some(min) = obj.get("min").and_then(Value::as_f64) {
            norm["min"] = json!(min);
        }
        if let Some(max) = obj.get("max").and_then(Value::as_f64) {
            norm["max"] = json!(max);
        }
        if let Some(step) = obj.get("step").and_then(Value::as_f64) {
            norm["step"] = json!(step);
        }
        if let Some(on) = obj.get("on") {
            norm["on"] = on.clone();
        }
        if let Some(off) = obj.get("off") {
            norm["off"] = off.clone();
        }
        if let Some(opts) = obj.get("options") {
            let mut list = Vec::new();
            if let Some(o_arr) = opts.as_array() {
                for entry in o_arr {
                    if let Some(s) = entry.as_str() {
                        let (v, l) = s.split_once('=').unwrap_or((s, s));
                        list.push(json!({"value": parse_json_scalar(v), "label": l.trim()}));
                    } else if entry.is_object() {
                        list.push(json!({
                            "value": entry.get("value").cloned().unwrap_or(Value::Null),
                            "label": entry.get("label").and_then(Value::as_str).unwrap_or("")
                        }));
                    }
                }
            } else if let Some(o_map) = opts.as_object() {
                for (k, v) in o_map {
                    list.push(json!({
                        "value": parse_json_scalar(k),
                        "label": v.as_str().unwrap_or(k)
                    }));
                }
            }
            norm["options"] = json!(list);
        }
        out.push(norm);
    }
    Ok(out)
}

struct RtlinkBridge {
    defaults: Value,
    lock: Mutex<()>,
    cached_params: Mutex<Vec<Value>>,
}

impl RtlinkBridge {
    fn build_conn_args(&self, override_cfg: &Value) -> Vec<String> {
        let pick_str = |key: &str| -> Option<String> {
            override_cfg
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    self.defaults
                        .get(key)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                })
        };
        let mut args = Vec::new();
        if let Some(t) = pick_str("transport") {
            args.push("--transport".into());
            args.push(t);
        }
        if let Some(m) = pick_str("mcu") {
            args.push("--mcu".into());
            args.push(m);
        }
        if let Some(p) = pick_str("probe") {
            args.push("--probe".into());
            args.push(p);
        }
        if let Some(s) = override_cfg
            .get("speedKhz")
            .and_then(Value::as_u64)
            .filter(|v| *v > 0)
            .or_else(|| self.defaults.get("speedKhz").and_then(Value::as_u64).filter(|v| *v > 0))
        {
            args.push("--speed-khz".into());
            args.push(s.to_string());
        }
        if let Some(nic) = pick_str("interface") {
            args.push("--interface".into());
            args.push(nic);
        }
        if let Some(sl) = override_cfg
            .get("slave")
            .and_then(Value::as_u64)
            .filter(|v| *v > 0)
            .or_else(|| self.defaults.get("slave").and_then(Value::as_u64).filter(|v| *v > 0))
        {
            args.push("--slave".into());
            args.push(sl.to_string());
        }
        args
    }

    fn exec(&self, mut sub_args: Vec<String>, conn_override: &Value) -> Result<Value, String> {
        let _guard = self.lock.lock().map_err(|_| "rtlink 调用锁异常。".to_owned())?;
        sub_args.extend(self.build_conn_args(conn_override));
        sub_args.push("--json".into());
        sub_args.push("--quiet".into());
        let output = std::process::Command::new("rtlink")
            .args(&sub_args)
            .output()
            .map_err(|e| format!("无法启动 rtlink（请确认已安装 rtlink）：{e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Ok(parsed) = serde_json::from_str::<Value>(stdout.trim()) {
            if parsed.get("ok") == Some(&Value::Bool(false)) {
                return Err(parsed["error"].as_str().unwrap_or("rtlink 执行失败。").to_owned());
            }
            if !output.status.success()
                && let Some(err) = parsed.get("error").and_then(Value::as_str)
            {
                return Err(err.to_owned());
            }
            return Ok(parsed);
        }
        if !output.status.success() {
            let msg = if !stderr.trim().is_empty() {
                stderr.trim().to_owned()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_owned()
            } else {
                format!("rtlink 退出码 {}", output.status)
            };
            return Err(msg);
        }
        Ok(json!({"raw": stdout.trim()}))
    }

    fn resolve_spec(&self, key: &str, instance_opt: Option<u64>) -> Option<String> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
            if trimmed.contains(':') {
                return Some(trimmed.to_owned());
            }
            if let Some(inst) = instance_opt.filter(|i| *i > 0) {
                return Some(format!("{trimmed}:{inst}"));
            }
            return Some(trimmed.to_owned());
        }
        let guard = self.cached_params.lock().ok()?;
        let lower = trimmed.to_lowercase();
        let found = guard
            .iter()
            .find(|p| {
                p["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
                    || format!(
                        "{}.{}",
                        p["group"].as_str().unwrap_or(""),
                        p["name"].as_str().unwrap_or("")
                    )
                    .eq_ignore_ascii_case(trimmed)
            })
            .or_else(|| {
                guard.iter().find(|p| {
                    p["name"]
                        .as_str()
                        .is_some_and(|n| n.to_lowercase().contains(&lower))
                })
            })?;
        let id = found["id"].as_str()?;
        let inst = instance_opt.or_else(|| found["instance"].as_u64()).unwrap_or(0);
        if inst > 0 {
            Some(format!("{id}:{inst}"))
        } else {
            Some(id.to_owned())
        }
    }
}

#[derive(Clone)]
struct BatchEvent {
    channels: Option<Vec<String>>,
    rows: Vec<Vec<f64>>,
    clear: bool,
    controls: Option<Vec<Value>>,
}

struct HubState {
    channels: Vec<String>,
    buffer: VecDeque<Vec<f64>>,
    max_points: usize,
    subscribers: Vec<SyncSender<BatchEvent>>,
    pending_rows: Vec<Vec<f64>>,
    channels_dirty: bool,
    started_at: Instant,
    sample_index: u64,
    rate_hz: Option<f64>,
    csv_headers: Option<Vec<String>>,
    csv_time_col: Option<usize>,
    controls: Vec<Value>,
}

impl HubState {
    fn new(max_points: usize, rate_hz: Option<f64>, controls: Vec<Value>) -> Self {
        Self {
            channels: Vec::new(),
            buffer: VecDeque::with_capacity(max_points.min(4096)),
            max_points: max_points.max(100),
            subscribers: Vec::new(),
            pending_rows: Vec::new(),
            channels_dirty: false,
            started_at: Instant::now(),
            sample_index: 0,
            rate_hz,
            csv_headers: None,
            csv_time_col: None,
            controls,
        }
    }

    fn ensure_channel(&mut self, name: &str) -> usize {
        if let Some(idx) = self.channels.iter().position(|c| c == name) {
            return idx;
        }
        self.channels.push(name.to_owned());
        self.channels_dirty = true;
        self.channels.len() - 1
    }

    fn next_time(&mut self) -> f64 {
        let idx = self.sample_index;
        self.sample_index += 1;
        if let Some(rate) = self.rate_hz
            && rate.is_finite()
            && rate > 0.0
        {
            idx as f64 / rate
        } else {
            self.started_at.elapsed().as_secs_f64()
        }
    }

    fn push_sample(&mut self, time_s: f64, pairs: &[(String, f64)]) {
        if pairs.is_empty() || !time_s.is_finite() {
            return;
        }
        let mut indices = Vec::with_capacity(pairs.len());
        for (name, val) in pairs {
            if val.is_finite() {
                let idx = self.ensure_channel(name);
                indices.push((idx, *val));
            }
        }
        if indices.is_empty() {
            return;
        }
        let width = self.channels.len() + 1;
        let mut row = vec![f64::NAN; width];
        row[0] = time_s;
        for (idx, val) in indices {
            if idx + 1 < row.len() {
                row[idx + 1] = val;
            }
        }
        if self.buffer.len() >= self.max_points {
            self.buffer.pop_front();
        }
        self.buffer.push_back(row.clone());
        self.pending_rows.push(row);
    }

    fn ingest_line(&mut self, raw: &str) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            return;
        }
        if line.starts_with('{') && line.ends_with('}') {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(line) {
                let mut time_opt = None;
                let mut pairs = Vec::new();
                for (key, value) in &map {
                    let Some(num) = value.as_f64() else {
                        continue;
                    };
                    if !num.is_finite() {
                        continue;
                    }
                    if is_time_column(key) && time_opt.is_none() {
                        time_opt = Some(num);
                    } else {
                        pairs.push((key.clone(), num));
                    }
                }
                if !pairs.is_empty() {
                    let t = time_opt.unwrap_or_else(|| self.next_time());
                    self.push_sample(t, &pairs);
                }
            }
            return;
        }

        if line.contains('=') || (line.contains(':') && !line.starts_with('[')) {
            let mut time_opt = None;
            let mut pairs = Vec::new();
            for token in line.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                let token = token.trim();
                if token.is_empty() {
                    continue;
                }
                let split = token.split_once('=').or_else(|| token.split_once(':'));
                let Some((k, v)) = split else {
                    continue;
                };
                let key = k.trim().trim_matches('"');
                let Ok(num) = v.trim().parse::<f64>() else {
                    continue;
                };
                if key.is_empty() || !num.is_finite() {
                    continue;
                }
                if is_time_column(key) && time_opt.is_none() {
                    time_opt = Some(num);
                } else {
                    pairs.push((key.to_owned(), num));
                }
            }
            if !pairs.is_empty() {
                let t = time_opt.unwrap_or_else(|| self.next_time());
                self.push_sample(t, &pairs);
                return;
            }
        }

        let delimiter = if line.contains(',') {
            ','
        } else if line.contains('\t') {
            '\t'
        } else {
            ' '
        };
        let fields: Vec<&str> = if delimiter == ' ' {
            line.split_whitespace().collect()
        } else {
            line.split(delimiter).map(str::trim).collect()
        };
        if fields.is_empty() {
            return;
        }

        let numeric_count = fields
            .iter()
            .filter(|f| f.parse::<f64>().ok().is_some_and(f64::is_finite))
            .count();

        if numeric_count == 0 {
            let headers: Vec<String> = fields
                .iter()
                .map(|s| s.trim_matches('"').to_owned())
                .collect();
            let time_col = headers.iter().position(|h| is_time_column(h));
            self.csv_time_col = time_col;
            self.csv_headers = Some(headers);
            return;
        }

        let parsed: Vec<Option<f64>> = fields
            .iter()
            .map(|f| f.parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect();

        if let Some(headers) = self.csv_headers.clone() {
            let time_s = self
                .csv_time_col
                .and_then(|idx| parsed.get(idx).copied().flatten())
                .unwrap_or_else(|| self.next_time());
            let mut pairs = Vec::new();
            for (idx, val) in parsed.iter().enumerate() {
                if Some(idx) == self.csv_time_col {
                    continue;
                }
                let Some(num) = *val else {
                    continue;
                };
                let name = headers
                    .get(idx)
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("ch{}", idx + 1));
                pairs.push((name, num));
            }
            if !pairs.is_empty() {
                self.push_sample(time_s, &pairs);
            }
        } else {
            let time_s = self.next_time();
            let mut pairs = Vec::new();
            for (idx, val) in parsed.iter().enumerate() {
                if let Some(num) = *val {
                    pairs.push((format!("ch{}", idx + 1), num));
                }
            }
            if !pairs.is_empty() {
                self.push_sample(time_s, &pairs);
            }
        }
    }

    fn flush_to_subscribers(&mut self) {
        if self.pending_rows.is_empty() && !self.channels_dirty {
            return;
        }
        let event = BatchEvent {
            channels: if self.channels_dirty {
                self.channels_dirty = false;
                Some(self.channels.clone())
            } else {
                None
            },
            rows: std::mem::take(&mut self.pending_rows),
            clear: false,
            controls: None,
        };
        self.subscribers.retain(|tx| match tx.try_send(event.clone()) {
            Ok(()) => true,
            Err(mpsc::TrySendError::Full(_)) => true,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        });
    }

    fn clear(&mut self) {
        self.buffer.clear();
        self.pending_rows.clear();
        self.started_at = Instant::now();
        self.sample_index = 0;
        let event = BatchEvent {
            channels: Some(self.channels.clone()),
            rows: Vec::new(),
            clear: true,
            controls: None,
        };
        self.subscribers
            .retain(|tx| tx.try_send(event.clone()).is_ok());
    }

    fn set_controls(&mut self, next: Vec<Value>) {
        self.controls = next.clone();
        let event = BatchEvent {
            channels: None,
            rows: Vec::new(),
            clear: false,
            controls: Some(next),
        };
        self.subscribers
            .retain(|tx| tx.try_send(event.clone()).is_ok());
    }
}

fn is_time_column(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "time_s" | "time" | "t" | "t_s" | "timestamp" | "timestamp_s" | "sec" | "seconds"
    )
}

fn row_to_json(row: &[f64]) -> Value {
    Value::Array(
        row.iter()
            .map(|v| {
                if v.is_finite() {
                    json!(v)
                } else {
                    Value::Null
                }
            })
            .collect(),
    )
}

fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn spawn_tail_reader(path: PathBuf, hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut offset: u64 = 0;
        let mut partial = String::new();
        while running.load(Ordering::Relaxed) {
            match File::open(&path) {
                Ok(mut file) => {
                    if let Ok(meta) = file.metadata() {
                        let len = meta.len();
                        if len < offset {
                            offset = 0;
                            partial.clear();
                            if let Ok(mut guard) = hub.lock() {
                                guard.csv_headers = None;
                                guard.csv_time_col = None;
                                guard.clear();
                            }
                        }
                        if len > offset && file.seek(SeekFrom::Start(offset)).is_ok() {
                            let mut chunk = String::new();
                            if let Ok(n) = file.read_to_string(&mut chunk)
                                && n > 0
                            {
                                offset += n as u64;
                                partial.push_str(&chunk);
                                let mut consumed = 0;
                                if let Ok(mut guard) = hub.lock() {
                                    while let Some(pos) = partial[consumed..].find('\n') {
                                        let line = &partial[consumed..consumed + pos];
                                        guard.ingest_line(line);
                                        consumed += pos + 1;
                                    }
                                }
                                if consumed > 0 {
                                    partial.drain(..consumed);
                                }
                            }
                        }
                    }
                }
                Err(_) => {}
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
}

fn spawn_udp_reader(port: u16, hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) -> Result<(), String> {
    let socket = UdpSocket::bind(("0.0.0.0", port))
        .map_err(|error| format!("无法绑定 UDP 端口 {port}：{error}"))?;
    let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));
    thread::spawn(move || {
        let mut buf = [0u8; 65535];
        while running.load(Ordering::Relaxed) {
            if let Ok((len, _)) = socket.recv_from(&mut buf)
                && let Ok(text) = std::str::from_utf8(&buf[..len])
                && let Ok(mut guard) = hub.lock()
            {
                for line in text.lines() {
                    guard.ingest_line(line);
                }
            }
        }
    });
    Ok(())
}

fn spawn_stdin_reader(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let stdin = std::io::stdin();
        let reader = BufReader::new(stdin.lock());
        for line in reader.lines() {
            if !running.load(Ordering::Relaxed) {
                break;
            }
            let Ok(text) = line else {
                break;
            };
            if let Ok(mut guard) = hub.lock() {
                guard.ingest_line(&text);
            }
        }
    });
}

fn spawn_demo_generator(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let start = Instant::now();
        let mut phase = 0.0_f64;
        while running.load(Ordering::Relaxed) {
            let t = start.elapsed().as_secs_f64();
            let cmd_torque = 1.8 * (t * 1.4).sin() + 0.4 * (t * 4.2).sin();
            let load_torque = cmd_torque * 0.96
                + 0.08 * (t * 28.0).sin()
                + 0.03 * (phase * 7.0).cos();
            let iq = load_torque * 2.4 + 0.12 * (t * 53.0).sin();
            let speed = 120.0 * (t * 0.7).cos() + 8.0 * (t * 6.0).sin();
            phase += 0.05;
            if let Ok(mut guard) = hub.lock() {
                guard.push_sample(
                    t,
                    &[
                        ("command_torque_nm".into(), cmd_torque),
                        ("load_torque_nm".into(), load_torque),
                        ("iq_a".into(), iq),
                        ("speed_rpm".into(), speed),
                    ],
                );
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
}

fn write_json_response(stream: &mut TcpStream, status: &str, value: &Value) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{\"ok\":false}".into());
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_client(
    mut stream: TcpStream,
    hub: Arc<Mutex<HubState>>,
    rtlink: Arc<RtlinkBridge>,
    title: String,
    window_s: f64,
    panels: Arc<Vec<Vec<String>>>,
    running: Arc<AtomicBool>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut header_buf = Vec::with_capacity(1024);
    let mut byte = [0u8; 1];
    while header_buf.len() < 16384 {
        match stream.read(&mut byte) {
            Ok(0) => return,
            Ok(_) => {
                header_buf.push(byte[0]);
                if header_buf.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    let header_str = String::from_utf8_lossy(&header_buf);
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");
    let path_only = path.split('?').next().unwrap_or(path);

    let mut content_length: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }

    match (method, path_only) {
        ("GET", "/") | ("GET", "/index.html") => {
            let body = LIVE_HTML.as_bytes();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
        }
        ("GET", "/events") => {
            let _ = stream.set_read_timeout(None);
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let headers = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nAccess-Control-Allow-Origin: *\r\n\r\n";
            if stream.write_all(headers.as_bytes()).is_err() {
                return;
            }
            let (tx, rx) = mpsc::sync_channel::<BatchEvent>(128);
            let init_payload = {
                let Ok(mut guard) = hub.lock() else {
                    return;
                };
                guard.subscribers.push(tx);
                let rows: Vec<Value> = guard.buffer.iter().map(|r| row_to_json(r)).collect();
                json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "title": title,
                    "windowS": window_s,
                    "panels": *panels,
                    "controls": guard.controls,
                    "rtlink": rtlink.defaults,
                    "channels": guard.channels,
                    "rows": rows
                })
            };
            let init_msg = format!("event: init\ndata: {init_payload}\n\n");
            if stream.write_all(init_msg.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }
            while running.load(Ordering::Relaxed) {
                match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(batch) => {
                        if let Some(ctrls) = batch.controls {
                            let msg = format!("event: controls\ndata: {}\n\n", json!(ctrls));
                            if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                                break;
                            }
                            continue;
                        }
                        if batch.clear {
                            let msg = format!(
                                "event: clear\ndata: {}\n\n",
                                json!({"channels": batch.channels.unwrap_or_default()})
                            );
                            if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                                break;
                            }
                            continue;
                        }
                        let rows: Vec<Value> = batch.rows.iter().map(|r| row_to_json(r)).collect();
                        let payload = if let Some(ch) = batch.channels {
                            json!({"c": ch, "r": rows})
                        } else {
                            json!({"r": rows})
                        };
                        let msg = format!("event: data\ndata: {payload}\n\n");
                        if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }
        ("POST", "/ingest") => {
            let mut body = vec![0u8; content_length.min(4 * 1024 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let text = String::from_utf8_lossy(&body);
            let mut count = 0usize;
            if let Ok(mut guard) = hub.lock() {
                for line in text.lines() {
                    let before = guard.pending_rows.len();
                    guard.ingest_line(line);
                    if guard.pending_rows.len() > before {
                        count += 1;
                    }
                }
            }
            let resp_body = format!("{{\"ok\":true,\"ingested\":{count}}}");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            let _ = stream.write_all(resp.as_bytes());
        }
        ("POST", "/clear") => {
            if let Ok(mut guard) = hub.lock() {
                guard.clear();
            }
            write_json_response(&mut stream, "200 OK", &json!({"ok": true}));
        }
        ("GET", "/controls") => {
            let ctrls = hub.lock().map(|g| g.controls.clone()).unwrap_or_default();
            write_json_response(&mut stream, "200 OK", &json!({"ok": true, "controls": ctrls}));
        }
        ("POST", "/controls") => {
            let mut body = vec![0u8; content_length.min(512 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let parsed = match serde_json::from_slice::<Value>(&body) {
                Ok(v) => v,
                Err(e) => {
                    write_json_response(
                        &mut stream,
                        "200 OK",
                        &json!({"ok": false, "error": format!("JSON 解析失败：{e}")}),
                    );
                    return;
                }
            };
            match normalize_controls_json(&parsed) {
                Ok(list) => {
                    let count = list.len();
                    if let Ok(mut guard) = hub.lock() {
                        guard.set_controls(list);
                    }
                    write_json_response(&mut stream, "200 OK", &json!({"ok": true, "count": count}));
                }
                Err(err) => {
                    write_json_response(&mut stream, "200 OK", &json!({"ok": false, "error": err}));
                }
            }
        }
        ("POST", "/rtlink/params") => {
            let mut body = vec![0u8; content_length.min(256 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let req = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let started = Instant::now();
            match rtlink.exec(vec!["params".into(), "list".into()], &req) {
                Ok(mut val) => {
                    if let Some(arr) = val.get("parameters").and_then(Value::as_array)
                        && let Ok(mut cache) = rtlink.cached_params.lock()
                    {
                        *cache = arr.clone();
                    }
                    val["ok"] = json!(true);
                    val["elapsedMs"] = json!(started.elapsed().as_millis() as u64);
                    write_json_response(&mut stream, "200 OK", &val);
                }
                Err(err) => {
                    write_json_response(&mut stream, "200 OK", &json!({"ok": false, "error": err}));
                }
            }
        }
        ("POST", "/rtlink/set") => {
            let mut body = vec![0u8; content_length.min(512 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let req = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let started = Instant::now();
            let items = req["items"].as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                write_json_response(
                    &mut stream,
                    "200 OK",
                    &json!({"ok": false, "error": "缺少要写入的参数项。"}),
                );
                return;
            }
            let mut args = vec!["params".to_owned(), "set".to_owned()];
            for item in &items {
                let raw_key = item["key"].as_str().unwrap_or("");
                let inst = item["instance"].as_u64();
                let Some(spec) = rtlink.resolve_spec(raw_key, inst) else {
                    write_json_response(
                        &mut stream,
                        "200 OK",
                        &json!({"ok": false, "error": format!("未识别参数“{raw_key}”（请先读取参数表或输入 0xHEX ID）。")}),
                    );
                    return;
                };
                let val_str = match &item["value"] {
                    Value::String(s) => s.trim().to_owned(),
                    Value::Bool(b) => b.to_string(),
                    Value::Number(n) => n.to_string(),
                    other => other.to_string(),
                };
                args.push("--set".into());
                args.push(format!("{spec}={val_str}"));
            }
            if req["save"].as_bool() == Some(true) {
                args.push("--save".into());
            }
            match rtlink.exec(args, &req["rtlink"]) {
                Ok(val) => {
                    if let Some(applied) = val.get("applied").and_then(Value::as_array)
                        && let Ok(mut cache) = rtlink.cached_params.lock()
                    {
                        for ap in applied {
                            for entry in cache.iter_mut() {
                                if entry["id"] == ap["id"] && entry["instance"] == ap["instance"] {
                                    entry["value"] = ap["value"].clone();
                                    entry["modifiedFromSaved"] = json!(entry["value"] != entry["saved"]);
                                }
                            }
                        }
                    }
                    write_json_response(
                        &mut stream,
                        "200 OK",
                        &json!({
                            "ok": true,
                            "elapsedMs": started.elapsed().as_millis() as u64,
                            "result": val
                        }),
                    );
                }
                Err(err) => {
                    write_json_response(&mut stream, "200 OK", &json!({"ok": false, "error": err}));
                }
            }
        }
        ("OPTIONS", _) => {
            let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
        }
        _ => {
            let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
            let _ = stream.write_all(resp.as_bytes());
        }
    }
}

pub fn run_live(config: LiveConfig) -> Result<Value, String> {
    let listener = TcpListener::bind((config.host.as_str(), config.port))
        .map_err(|error| format!("无法监听 {}:{}：{error}", config.host, config.port))?;
    let local_addr = listener
        .local_addr()
        .map_err(|error| format!("获取监听地址失败：{error}"))?;
    let browse_host = if config.host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        config.host.as_str()
    };
    let url = format!("http://{browse_host}:{}", local_addr.port());

    let hub = Arc::new(Mutex::new(HubState::new(
        config.max_points,
        config.rate_hz,
        config.controls,
    )));
    let running = Arc::new(AtomicBool::new(true));

    let mut sources = Vec::new();
    if let Some(path) = config.tail.clone() {
        sources.push(format!("tail:{}", path.display()));
        spawn_tail_reader(path, Arc::clone(&hub), Arc::clone(&running));
    }
    if let Some(udp_port) = config.udp {
        sources.push(format!("udp:0.0.0.0:{udp_port}"));
        spawn_udp_reader(udp_port, Arc::clone(&hub), Arc::clone(&running))?;
    }
    if config.stdin {
        sources.push("stdin".into());
        spawn_stdin_reader(Arc::clone(&hub), Arc::clone(&running));
    }
    if config.demo {
        sources.push("demo(200Hz)".into());
        spawn_demo_generator(Arc::clone(&hub), Arc::clone(&running));
    }
    sources.push(format!("http-post:{url}/ingest"));

    let rtlink = Arc::new(RtlinkBridge {
        defaults: json!({
            "mcu": config.rtlink_mcu,
            "probe": config.rtlink_probe,
            "speedKhz": config.rtlink_speed_khz,
            "transport": config.rtlink_transport.unwrap_or_else(|| "jlink".into()),
            "interface": config.rtlink_interface,
            "slave": config.rtlink_slave,
        }),
        lock: Mutex::new(()),
        cached_params: Mutex::new(Vec::new()),
    });

    {
        let hub_flush = Arc::clone(&hub);
        let running_flush = Arc::clone(&running);
        thread::spawn(move || {
            while running_flush.load(Ordering::Relaxed) {
                if let Ok(mut guard) = hub_flush.lock() {
                    guard.flush_to_subscribers();
                }
                thread::sleep(Duration::from_millis(25));
            }
        });
    }

    eprintln!("rtscope live 已启动：{url}");
    eprintln!("数据源：{}", sources.join(" | "));
    eprintln!("按 Ctrl+C 停止服务。");

    if config.open_browser {
        open_url(&url);
    }

    let panels = Arc::new(config.panels);
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        let hub_conn = Arc::clone(&hub);
        let rtlink_conn = Arc::clone(&rtlink);
        let title_conn = config.title.clone();
        let window_s = config.window_s;
        let panels_conn = Arc::clone(&panels);
        let running_conn = Arc::clone(&running);
        thread::spawn(move || {
            handle_client(
                stream,
                hub_conn,
                rtlink_conn,
                title_conn,
                window_s,
                panels_conn,
                running_conn,
            );
        });
    }

    running.store(false, Ordering::Relaxed);
    Ok(json!({
        "status": "stopped",
        "url": url,
        "sources": sources
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingests_json_kv_and_csv_lines() {
        let mut hub = HubState::new(100, Some(100.0), Vec::new());
        hub.ingest_line("{\"time_s\": 0.5, \"iq_a\": 1.25, \"speed_rpm\": 300}");
        hub.ingest_line("iq_a=1.50 speed_rpm=320");
        assert_eq!(hub.channels, vec!["iq_a", "speed_rpm"]);
        assert_eq!(hub.buffer.len(), 2);
        assert!((hub.buffer[0][0] - 0.5).abs() < 1e-9);
        assert!((hub.buffer[0][1] - 1.25).abs() < 1e-9);
        assert!((hub.buffer[1][2] - 320.0).abs() < 1e-9);

        let mut csv_hub = HubState::new(100, None, Vec::new());
        csv_hub.ingest_line("time_s,load_torque_nm,iq_a");
        csv_hub.ingest_line("0.01,0.42,1.10");
        csv_hub.ingest_line("0.02,0.48,1.20");
        assert_eq!(csv_hub.channels, vec!["load_torque_nm", "iq_a"]);
        assert_eq!(csv_hub.buffer.len(), 2);
        assert!((csv_hub.buffer[1][0] - 0.02).abs() < 1e-9);
        assert!((csv_hub.buffer[1][1] - 0.48).abs() < 1e-9);
    }

    #[test]
    fn parses_typed_widget_specs_and_json_controls() {
        let sw = parse_widget_spec("0x6201:switch:摩擦补偿开关").unwrap();
        assert_eq!(sw["key"], "0x6201");
        assert_eq!(sw["widget"], "switch");
        assert_eq!(sw["off"], false);
        assert_eq!(sw["on"], true);
        assert_eq!(sw["label"], "摩擦补偿开关");

        let sw_num = parse_widget_spec("0x6201:0:switch:0,1:实例开关").unwrap();
        assert_eq!(sw_num["key"], "0x6201:0");
        assert_eq!(sw_num["off"], 0);
        assert_eq!(sw_num["on"], 1);
        assert_eq!(sw_num["label"], "实例开关");

        let sl = parse_widget_spec("0x6202:slider:0:1.5:0.05:摩擦增益").unwrap();
        assert_eq!(sl["widget"], "slider");
        assert_eq!(sl["min"], 0.0);
        assert_eq!(sl["max"], 1.5);
        assert_eq!(sl["step"], 0.05);
        assert_eq!(sl["label"], "摩擦增益");

        let sel = parse_widget_spec("0x6000:select:0=关闭,1=力矩,2=速度:控制模式").unwrap();
        assert_eq!(sel["widget"], "select");
        assert_eq!(sel["options"].as_array().unwrap().len(), 3);
        assert_eq!(sel["options"][1]["value"], 1);
        assert_eq!(sel["options"][1]["label"], "力矩");

        let num = parse_widget_spec("0x6205:number:0.02:过渡速度").unwrap();
        assert_eq!(num["widget"], "number");
        assert_eq!(num["step"], 0.02);

        let list = normalize_controls_json(&json!({
            "controls": [
                "0x6201:switch:开关",
                {"key": "0x6202", "label": "增益", "widget": "slider", "min": 0.0, "max": 2.0, "step": 0.1},
                {"key": "0x6000", "label": "模式", "widget": "select", "options": {"0": "关", "1": "开"}}
            ]
        }))
        .unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["widget"], "switch");
        assert_eq!(list[1]["widget"], "slider");
        assert_eq!(list[2]["widget"], "select");
    }
}
