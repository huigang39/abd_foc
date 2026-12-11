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

const WEB_HTML: &str = include_str!("web.html");

pub struct WebConfig {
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
    pub theme: Option<String>,
    pub panels: Vec<Vec<String>>,
    pub controls: Vec<Value>,
    pub open_browser: bool,
    pub rtlink_device: Option<String>,
    pub rtlink_elf: Option<String>,
    pub rtlink_profile: Option<String>,
    pub rtlink_udp_tx: Option<String>,
    pub rtlink_probe: Option<String>,
    pub rtlink_speed_khz: Option<u32>,
    pub rtlink_transport: Option<String>,
    pub rtlink_interface: Option<String>,
    pub rtlink_slave: Option<u16>,
    pub rtlink_confirm_core_halt: bool,
}

fn is_widget_kind(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "switch" | "bool" | "toggle" | "slider" | "range" | "select" | "enum" | "number" | "num" | "step" | "input"
    )
}

pub fn parse_widget_spec(spec: &str) -> Result<Value, String> {
    let raw_parts: Vec<&str> = spec.split(':').map(str::trim).collect();
    if raw_parts.len() < 2 || raw_parts[0].is_empty() {
        return Err(format!(
            "无效的 --widget \"{spec}\". 格式示例: g_enable:switch:使能 | g_kp:slider:0:2:0.05:增益 | mode:select:0=关,1=开:模式"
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
                    "slider 控件\"{spec}\"需要提供 min 和 max, 例如 g_kp:slider:0:2:0.05:增益"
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
                    "select 控件\"{spec}\"需要枚举项, 例如 mode:select:0=关,1=开:模式"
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

pub(crate) struct RtlinkBridge {
    pub(crate) defaults: Value,
    pub(crate) confirm_core_halt: bool,
    lock: Mutex<()>,
    pub(crate) cached_params: Mutex<Vec<Value>>,
}

fn is_scalar_type_name(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64" | "f32" | "f64" | "bool"
    )
}

impl RtlinkBridge {
    pub(crate) fn new(defaults: Value, confirm_core_halt: bool) -> Self {
        Self {
            defaults,
            confirm_core_halt,
            lock: Mutex::new(()),
            cached_params: Mutex::new(Vec::new()),
        }
    }

    fn pick_str(&self, override_cfg: &Value, key: &str) -> Option<String> {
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
    }

    fn build_conn_args(&self, override_cfg: &Value, include_profile: bool, include_elf: bool) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(tr) = self.pick_str(override_cfg, "transport") {
            args.push("--transport".into());
            args.push(tr);
        }
        if include_profile
            && let Some(prof) = self.pick_str(override_cfg, "profile")
        {
            args.push("--profile".into());
            args.push(prof);
        }
        if include_elf
            && let Some(elf) = self.pick_str(override_cfg, "elf")
        {
            args.push("--elf".into());
            args.push(elf);
        }
        if let Some(d) = self.pick_str(override_cfg, "device") {
            args.push("--device".into());
            args.push(d);
        }
        if let Some(p) = self.pick_str(override_cfg, "probe") {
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
        if let Some(nic) = self.pick_str(override_cfg, "interface") {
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

    fn exec(
        &self,
        mut sub_args: Vec<String>,
        conn_override: &Value,
        include_profile: bool,
        include_elf: bool,
    ) -> Result<Value, String> {
        let _guard = self.lock.lock().map_err(|_| "rtlink 调用锁异常".to_owned())?;
        let _ = self.confirm_core_halt;
        sub_args.extend(self.build_conn_args(conn_override, include_profile, include_elf));
        sub_args.push("--json".into());
        sub_args.push("--quiet".into());
        let output = std::process::Command::new("rtlink")
            .args(&sub_args)
            .output()
            .map_err(|e| format!("无法启动 rtlink(请确认已安装 rtlink): {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Ok(parsed) = serde_json::from_str::<Value>(stdout.trim()) {
            if parsed.get("ok") == Some(&Value::Bool(false)) {
                return Err(parsed["error"].as_str().unwrap_or("rtlink 执行失败").to_owned());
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

    fn has_profile(&self, conn_override: &Value) -> bool {
        self.pick_str(conn_override, "profile").is_some()
            || std::env::var_os("RTLINK_PROFILE").is_some()
            || std::path::Path::new("rtlink.profile.json").is_file()
    }

    pub(crate) fn has_active_target(&self, conn_override: &Value) -> bool {
        if self.pick_str(conn_override, "device").is_some()
            || self.pick_str(conn_override, "interface").is_some()
            || self.has_profile(conn_override)
        {
            return true;
        }
        let dir = std::env::temp_dir().join("rtlink").join("sessions");
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                if s.ends_with(".json") && s != "gui-bridge.json" {
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn read_items(
        &self,
        keys: &[String],
        conn_override: &Value,
    ) -> Result<serde_json::Map<String, Value>, String> {
        let mut clean_pairs: Vec<(String, String)> = Vec::new();
        for raw in keys {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with("udp:") {
                continue;
            }
            let target = trimmed
                .strip_prefix("mem:")
                .unwrap_or(trimmed)
                .trim()
                .to_owned();
            if !target.is_empty() && !clean_pairs.iter().any(|(orig, _)| orig == trimmed) {
                clean_pairs.push((trimmed.to_owned(), target));
            }
        }
        let mut out = serde_json::Map::new();
        if clean_pairs.is_empty() || !self.has_active_target(conn_override) {
            return Ok(out);
        }

        let extract_val = |item: &Value| -> Option<Value> {
            let v = item.get("value")?;
            if v.is_boolean() || v.is_number() {
                return Some(v.clone());
            }
            if let Some(n) = item.get("rawNumber").filter(|x| x.is_number()) {
                return Some(n.clone());
            }
            if !v.is_null() {
                return Some(v.clone());
            }
            None
        };

        let mut args = vec!["sdo".to_owned(), "read".to_owned()];
        for (_, target) in &clean_pairs {
            args.push("--id".into());
            args.push(target.clone());
        }
        if let Ok(res) = self.exec(args, conn_override, true, true)
            && let Some(arr) = res.get("sdo").and_then(Value::as_array)
        {
            for (idx, (orig_key, target)) in clean_pairs.iter().enumerate() {
                let matched = arr.get(idx).or_else(|| {
                    arr.iter().find(|it| {
                        it.get("id")
                            .and_then(Value::as_str)
                            .is_some_and(|id| id.eq_ignore_ascii_case(orig_key) || id.eq_ignore_ascii_case(target))
                            || it
                                .get("name")
                                .and_then(Value::as_str)
                                .is_some_and(|n| n.eq_ignore_ascii_case(orig_key) || n.eq_ignore_ascii_case(target))
                    })
                });
                if let Some(item) = matched
                    && let Some(val) = extract_val(item)
                {
                    out.insert(orig_key.clone(), val);
                }
            }
            return Ok(out);
        }

        for (orig_key, target) in &clean_pairs {
            if let Ok(res) = self.exec(
                vec!["sdo".into(), "read".into(), "--id".into(), target.clone()],
                conn_override,
                true,
                true,
            ) && let Some(item) = res.get("sdo").and_then(Value::as_array).and_then(|a| a.first())
                && let Some(val) = extract_val(item)
            {
                out.insert(orig_key.clone(), val);
            }
        }
        Ok(out)
    }

    pub(crate) fn fetch_params(&self, conn_override: &Value) -> Result<Value, String> {
        if !self.has_profile(conn_override) {
            return Ok(json!({ "parameters": [] }));
        }
        let mut val = self.exec(vec!["sdo".into(), "list".into()], conn_override, true, true)?;
        let mut arr = val
            .get("sdo")
            .or_else(|| val.get("parameters"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for item in arr.iter_mut() {
            if item.get("minimum").is_none() {
                item["minimum"] = item.get("min").cloned().unwrap_or(Value::Null);
            }
            if item.get("maximum").is_none() {
                item["maximum"] = item.get("max").cloned().unwrap_or(Value::Null);
            }
            if item.get("readOnly").is_none() {
                let writable = item.get("writable").and_then(Value::as_bool).unwrap_or(true);
                item["readOnly"] = json!(!writable);
            }
        }
        if let Ok(mut cache) = self.cached_params.lock() {
            *cache = arr.clone();
        }
        val["parameters"] = Value::Array(arr);
        Ok(val)
    }

    fn matches_cached_param(&self, key: &str) -> Option<String> {
        let guard = self.cached_params.lock().ok()?;
        let found = guard.iter().find(|p| {
            p["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(key))
                || p["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(key))
        })?;
        found["id"].as_str().map(str::to_owned)
    }

    pub(crate) fn write_items(&self, items: &[Value], conn_override: &Value) -> Result<Value, String> {
        if items.is_empty() {
            return Err("缺少要写入的控制项".into());
        }
        let udp_tx = self.pick_str(conn_override, "udpTx");
        let mut udp_payload = serde_json::Map::new();
        let mut sdo_sets: Vec<String> = Vec::new();
        let mut direct_results: Vec<Value> = Vec::new();
        let has_prof = self.has_profile(conn_override);
        let has_elf = self.pick_str(conn_override, "elf").is_some();

        for item in items {
            let raw_key = item["key"].as_str().unwrap_or("").trim();
            if raw_key.is_empty() {
                return Err("控制项 key 不能为空".into());
            }
            let val_str = match &item["value"] {
                Value::String(s) => s.trim().to_owned(),
                Value::Bool(b) => {
                    if *b {
                        "1".into()
                    } else {
                        "0".into()
                    }
                }
                Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            let num_opt = item["value"]
                .as_f64()
                .or_else(|| item["value"].as_bool().map(|b| if b { 1.0 } else { 0.0 }))
                .or_else(|| val_str.parse::<f64>().ok());

            if let Some(udp_key) = raw_key.strip_prefix("udp:") {
                let target = udp_tx.as_deref().ok_or("使用 udp: 通道需要指定 --udp-tx <host:port>")?;
                let _ = target;
                udp_payload.insert(
                    udp_key.trim().to_owned(),
                    num_opt.map(|n| json!(n)).unwrap_or_else(|| json!(val_str)),
                );
                continue;
            }

            if let Some(ms) = raw_key.strip_prefix("mem:") {
                let (addr, ty) = ms.split_once(':').unwrap_or((ms, "f32"));
                let _ = is_scalar_type_name(ty);
                let res = self.exec(
                    vec![
                        "mem-write".into(),
                        "--address".into(),
                        addr.into(),
                        "--type".into(),
                        ty.into(),
                        "--value".into(),
                        val_str,
                    ],
                    conn_override,
                    true,
                    false,
                )?;
                direct_results.push(res);
                continue;
            }

            if let Some(param_id) = self.matches_cached_param(raw_key) {
                sdo_sets.push(format!("{param_id}={val_str}"));
                continue;
            }

            let is_direct_addr_or_index = raw_key.starts_with("0x")
                || raw_key.starts_with("0X")
                || raw_key.starts_with("sdo:");

            if is_direct_addr_or_index {
                sdo_sets.push(format!("{raw_key}={val_str}"));
                continue;
            }

            if udp_tx.is_some() && !has_elf && !has_prof {
                udp_payload.insert(
                    raw_key.to_owned(),
                    num_opt.map(|n| json!(n)).unwrap_or_else(|| json!(val_str)),
                );
                continue;
            }

            if has_prof || has_elf {
                sdo_sets.push(format!("{raw_key}={val_str}"));
                continue;
            }

            return Err(format!(
                "无法写入\"{raw_key}\": 请提供 --elf <固件.elf>, --profile <profile.json>, --udp-tx <host:port> 或使用 0xADDR:type / 0xINDEX:0xSUB:type 格式"
            ));
        }

        if !udp_payload.is_empty()
            && let Some(target) = udp_tx
        {
            let sock = UdpSocket::bind("0.0.0.0:0")
                .map_err(|e| format!("创建 UDP 发送套接字失败: {e}"))?;
            let line = format!("{}\n", Value::Object(udp_payload.clone()));
            sock.send_to(line.as_bytes(), &target)
                .map_err(|e| format!("向 UDP {target} 发送失败: {e}"))?;
            direct_results.push(json!({"udpTx": target, "sent": udp_payload}));
        }

        if !sdo_sets.is_empty() {
            let mut args = vec!["sdo".to_owned(), "write".to_owned()];
            for s in sdo_sets {
                args.push("--set".into());
                args.push(s);
            }
            let val = self.exec(args, conn_override, true, true)?;
            if let Some(applied) = val.get("applied").and_then(Value::as_array)
                && let Ok(mut cache) = self.cached_params.lock()
            {
                for ap in applied {
                    for entry in cache.iter_mut() {
                        if entry["id"] == ap["id"] {
                            entry["value"] = ap["value"].clone();
                        }
                    }
                }
            }
            direct_results.push(val);
        }

        if direct_results.len() == 1 {
            Ok(direct_results.into_iter().next().unwrap())
        } else {
            Ok(json!({ "results": direct_results }))
        }
    }
}

#[derive(Clone)]
pub(crate) struct BatchEvent {
    pub(crate) channels: Option<Vec<String>>,
    pub(crate) rows: Vec<Vec<f64>>,
    pub(crate) clear: bool,
    pub(crate) controls: Option<Vec<Value>>,
    pub(crate) fault: Option<Option<String>>,
    pub(crate) warning: Option<Option<String>>,
}

pub(crate) struct HubState {
    pub(crate) channels: Vec<String>,
    pub(crate) buffer: VecDeque<Vec<f64>>,
    pub(crate) max_points: usize,
    pub(crate) subscribers: Vec<SyncSender<BatchEvent>>,
    pub(crate) pending_rows: Vec<Vec<f64>>,
    pub(crate) channels_dirty: bool,
    pub(crate) started_at: Instant,
    pub(crate) sample_index: u64,
    pub(crate) total_ingested: u64,
    pub(crate) rate_hz: Option<f64>,
    pub(crate) csv_headers: Option<Vec<String>>,
    pub(crate) csv_time_col: Option<usize>,
    pub(crate) controls: Vec<Value>,
    pub(crate) fault: Option<String>,
    pub(crate) warning: Option<String>,
}

impl HubState {
    pub(crate) fn new(max_points: usize, rate_hz: Option<f64>, controls: Vec<Value>) -> Self {
        Self {
            channels: Vec::new(),
            buffer: VecDeque::with_capacity(max_points.min(4096)),
            max_points: max_points.max(100),
            subscribers: Vec::new(),
            pending_rows: Vec::new(),
            channels_dirty: false,
            started_at: Instant::now(),
            sample_index: 0,
            total_ingested: 0,
            rate_hz,
            csv_headers: None,
            csv_time_col: None,
            controls,
            fault: None,
            warning: None,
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
        self.total_ingested = self.total_ingested.wrapping_add(1);
        self.buffer.push_back(row.clone());
        self.pending_rows.push(row);
    }

    pub(crate) fn ingest_line(&mut self, raw: &str) {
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
            fault: None,
            warning: None,
        };
        self.subscribers.retain(|tx| match tx.try_send(event.clone()) {
            Ok(()) => true,
            Err(mpsc::TrySendError::Full(_)) => true,
            Err(mpsc::TrySendError::Disconnected(_)) => false,
        });
    }

    pub(crate) fn clear(&mut self) {
        self.buffer.clear();
        self.pending_rows.clear();
        self.started_at = Instant::now();
        self.sample_index = 0;
        self.total_ingested = 0;
        let event = BatchEvent {
            channels: Some(self.channels.clone()),
            rows: Vec::new(),
            clear: true,
            controls: None,
            fault: None,
            warning: None,
        };
        self.subscribers
            .retain(|tx| tx.try_send(event.clone()).is_ok());
    }

    fn set_fault(&mut self, next: Option<String>) {
        self.fault = next.clone();
        let event = BatchEvent {
            channels: None,
            rows: Vec::new(),
            clear: false,
            controls: None,
            fault: Some(next),
            warning: None,
        };
        self.subscribers
            .retain(|tx| tx.try_send(event.clone()).is_ok());
    }

    fn set_warning(&mut self, next: Option<String>) {
        self.warning = next.clone();
        let event = BatchEvent {
            channels: None,
            rows: Vec::new(),
            clear: false,
            controls: None,
            fault: None,
            warning: Some(next),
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
            fault: None,
            warning: None,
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

pub(crate) fn spawn_tail_reader(path: PathBuf, hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut offset: u64 = 0;
        let mut partial = String::new();
        while running.load(Ordering::Relaxed) {
            if let Ok(mut file) = File::open(&path)
                && let Ok(meta) = file.metadata() {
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
            thread::sleep(Duration::from_millis(20));
        }
    });
}

pub(crate) fn spawn_udp_reader(port: u16, hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) -> Result<(), String> {
    let socket = UdpSocket::bind(("0.0.0.0", port))
        .map_err(|error| format!("无法绑定 UDP 端口 {port}: {error}"))?;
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

pub(crate) fn spawn_stdin_reader(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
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

pub(crate) fn spawn_demo_generator(hub: Arc<Mutex<HubState>>, running: Arc<AtomicBool>) {
    {
        use std::f64::consts::TAU;
        let shift = TAU / 3.0;
        if let Ok(mut guard) = hub.lock() {
            guard.push_sample(
                0.0,
                &[
                    ("phase_a".into(), 0.0),
                    ("phase_b".into(), (-shift).sin()),
                    ("phase_c".into(), shift.sin()),
                ],
            );
        }
    }
    thread::spawn(move || {
        use std::f64::consts::TAU;
        let start = Instant::now();
        let mut prev_t = 0.0_f64;
        let mut theta = 0.0_f64;
        let shift = TAU / 3.0;
        while running.load(Ordering::Relaxed) {
            let t = start.elapsed().as_secs_f64();
            let dt = (t - prev_t).clamp(0.0, 0.05);
            prev_t = t;
            let freq_hz = 1.6 + 0.85 * (t * 0.52).sin();
            let amp = 1.0 + 0.32 * (t * 0.37).sin();
            theta = (theta + TAU * freq_hz * dt) % TAU;
            let phase_a = amp * theta.sin();
            let phase_b = amp * (theta - shift).sin();
            let phase_c = amp * (theta + shift).sin();
            if let Ok(mut guard) = hub.lock() {
                guard.push_sample(
                    t,
                    &[
                        ("phase_a".into(), phase_a),
                        ("phase_b".into(), phase_b),
                        ("phase_c".into(), phase_c),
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
    theme: Option<String>,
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
            let body = WEB_HTML.as_bytes();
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
                    "theme": theme,
                    "windowS": window_s,
                    "panels": *panels,
                    "controls": guard.controls,
                    "rtlink": rtlink.defaults,
                    "channels": guard.channels,
                    "fault": guard.fault,
                    "warning": guard.warning,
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
                        if let Some(fault) = batch.fault {
                            let msg = format!(
                                "event: fault\ndata: {}\n\n",
                                json!({"message": fault})
                            );
                            if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                                break;
                            }
                            continue;
                        }
                        if let Some(warning) = batch.warning {
                            let msg = format!(
                                "event: warning\ndata: {}\n\n",
                                json!({"message": warning})
                            );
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
        ("GET", "/fault") | ("GET", "/warning") => {
            let (fault, warning) = hub
                .lock()
                .ok()
                .map(|g| (g.fault.clone(), g.warning.clone()))
                .unwrap_or((None, None));
            write_json_response(
                &mut stream,
                "200 OK",
                &json!({"ok": true, "fault": fault, "warning": warning}),
            );
        }
        ("POST", "/fault") | ("POST", "/warning") => {
            let mut body = vec![0u8; content_length.min(64 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let parsed = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
            let is_warn = path_only == "/warning"
                || parsed
                    .get("level")
                    .and_then(Value::as_str)
                    .is_some_and(|l| l.eq_ignore_ascii_case("warning") || l.eq_ignore_ascii_case("warn"));
            let next = if parsed.get("clear").and_then(Value::as_bool) == Some(true) {
                Ok(None)
            } else {
                match parsed.get("message").and_then(Value::as_str).map(str::trim) {
                    Some(message) if !message.is_empty() => {
                        Ok(Some(message.chars().take(500).collect::<String>()))
                    }
                    _ => Err("需要 message 或 clear: true"),
                }
            };
            match next {
                Ok(msg_opt) => {
                    if let Ok(mut guard) = hub.lock() {
                        if is_warn {
                            guard.set_warning(msg_opt.clone());
                        } else {
                            guard.set_fault(msg_opt.clone());
                        }
                    }
                    if is_warn {
                        write_json_response(&mut stream, "200 OK", &json!({"ok": true, "warning": msg_opt}));
                    } else {
                        write_json_response(&mut stream, "200 OK", &json!({"ok": true, "fault": msg_opt}));
                    }
                }
                Err(error) => write_json_response(
                    &mut stream,
                    "400 Bad Request",
                    &json!({"ok": false, "error": error}),
                ),
            }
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
                        &json!({"ok": false, "error": format!("JSON 解析失败: {e}")}),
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
            match rtlink.fetch_params(&req) {
                Ok(mut val) => {
                    val["ok"] = json!(true);
                    val["elapsedMs"] = json!(started.elapsed().as_millis() as u64);
                    write_json_response(&mut stream, "200 OK", &val);
                }
                Err(err) => {
                    write_json_response(&mut stream, "200 OK", &json!({"ok": false, "error": err}));
                }
            }
        }
        ("POST", "/rtlink/read") => {
            let mut body = vec![0u8; content_length.min(256 * 1024)];
            if !body.is_empty() && stream.read_exact(&mut body).is_err() {
                return;
            }
            let req = serde_json::from_slice::<Value>(&body).unwrap_or_else(|_| json!({}));
            let conn = req.get("rtlink").unwrap_or(&req);
            if !rtlink.has_active_target(conn) {
                write_json_response(
                    &mut stream,
                    "200 OK",
                    &json!({"ok": true, "connected": false, "values": {}}),
                );
                return;
            }
            let keys: Vec<String> = req
                .get("keys")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            match rtlink.read_items(&keys, conn) {
                Ok(values) => {
                    write_json_response(
                        &mut stream,
                        "200 OK",
                        &json!({"ok": true, "connected": true, "values": values}),
                    );
                }
                Err(err) => {
                    write_json_response(
                        &mut stream,
                        "200 OK",
                        &json!({"ok": false, "connected": true, "error": err}),
                    );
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
            match rtlink.write_items(&items, &req["rtlink"]) {
                Ok(val) => {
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

pub fn run_web(config: WebConfig) -> Result<Value, String> {
    let listener = TcpListener::bind((config.host.as_str(), config.port))
        .map_err(|error| format!("无法监听 {}:{}: {error}", config.host, config.port))?;
    let local_addr = listener
        .local_addr()
        .map_err(|error| format!("获取监听地址失败: {error}"))?;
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

    let rtlink = Arc::new(RtlinkBridge::new(
        json!({
            "device": config.rtlink_device,
            "elf": config.rtlink_elf,
            "profile": config.rtlink_profile,
            "udpTx": config.rtlink_udp_tx,
            "probe": config.rtlink_probe,
            "speedKhz": config.rtlink_speed_khz,
            "transport": config.rtlink_transport,
            "interface": config.rtlink_interface,
            "slave": config.rtlink_slave,
        }),
        config.rtlink_confirm_core_halt,
    ));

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

    if crate::is_zh() {
        eprintln!("rtscope web 已启动: {url}");
        eprintln!("数据源: {}", sources.join(" | "));
        eprintln!("按 Ctrl+C 停止服务");
    } else {
        eprintln!("rtscope web started: {url}");
        eprintln!("Sources: {}", sources.join(" | "));
        eprintln!("Press Ctrl+C to stop");
    }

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
        let theme_conn = config.theme.clone();
        let window_s = config.window_s;
        let panels_conn = Arc::clone(&panels);
        let running_conn = Arc::clone(&running);
        thread::spawn(move || {
            handle_client(
                stream,
                hub_conn,
                rtlink_conn,
                title_conn,
                theme_conn,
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

pub fn run_gui(mut config: WebConfig, explicit_gui_port: Option<u16>) -> Result<Value, String> {
    let mut profile_channels = Vec::new();
    if let Some(prof_path) = config.rtlink_profile.as_deref()
        && let Ok(bytes) = std::fs::read(prof_path)
        && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
    {
        let (prof_ctrls, prof_chans) =
            crate::gui_bridge::extract_profile_controls_and_units(&doc);
        profile_channels = prof_chans;
        let existing_keys: std::collections::HashSet<String> = config
            .controls
            .iter()
            .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_owned))
            .collect();
        for item in prof_ctrls {
            if let Some(k) = item.get("key").and_then(Value::as_str)
                && !existing_keys.contains(k)
            {
                config.controls.push(item);
            }
        }
    }

    let gui_port = crate::gui_bridge::ensure_gui_running(config.open_browser, explicit_gui_port)?;

    let hub = Arc::new(Mutex::new(HubState::new(
        config.max_points,
        config.rate_hz,
        config.controls.clone(),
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
    if sources.is_empty() {
        sources.push("idle".into());
    }

    let source_label = if config.title != "rtscope web" && config.title != "rtscope gui" && !config.title.is_empty() {
        config.title.clone()
    } else {
        format!("rtscope gui ({})", sources.join(" | "))
    };

    let rtlink = Arc::new(RtlinkBridge::new(
        json!({
            "device": config.rtlink_device,
            "elf": config.rtlink_elf,
            "profile": config.rtlink_profile,
            "udpTx": config.rtlink_udp_tx,
            "probe": config.rtlink_probe,
            "speedKhz": config.rtlink_speed_khz,
            "transport": config.rtlink_transport,
            "interface": config.rtlink_interface,
            "slave": config.rtlink_slave,
        }),
        config.rtlink_confirm_core_halt,
    ));

    let _ = crate::gui_bridge::bridge_post_json(
        gui_port,
        "/session/open",
        &json!({
            "source": source_label,
            "channels": profile_channels,
            "panels": config.panels,
            "controls": config.controls,
            "windowSeconds": config.window_s,
            "focusOperate": true
        }),
    )?;

    if crate::is_zh() {
        eprintln!("rtscope gui 已连接 abd_foc 上位机 (127.0.0.1:{gui_port})");
        eprintln!("数据源: {}", sources.join(" | "));
        eprintln!("按 Ctrl+C 停止推流");
    } else {
        eprintln!("rtscope gui connected to abd_foc GUI (127.0.0.1:{gui_port})");
        eprintln!("Sources: {}", sources.join(" | "));
        eprintln!("Press Ctrl+C to stop");
    }

    let mut active_control_keys: Vec<String> = config
        .controls
        .iter()
        .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_owned))
        .collect();
    let mut last_poll = Instant::now();
    let mut last_readback = Instant::now();
    while running.load(Ordering::Relaxed) {
        let (cols, rows, known_channels) = if let Ok(mut g) = hub.lock() {
            let known = g.channels.clone();
            if g.pending_rows.is_empty() {
                (Vec::new(), Vec::new(), known)
            } else {
                let cols = g.channels.clone();
                let mut rows: Vec<Vec<f64>> = g.pending_rows.drain(..).collect();
                let width = cols.len() + 1;
                for r in &mut rows {
                    r.resize(width, f64::NAN);
                }
                (cols, rows, known)
            }
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

        let pending_writes: Vec<crate::gui_bridge::GuiWriteCommand> = if !rows.is_empty() {
            last_poll = Instant::now();
            match crate::gui_bridge::bridge_post_json(
                gui_port,
                "/ingest",
                &json!({
                    "columns": cols,
                    "rows": rows
                }),
            ) {
                Ok(resp) => {
                    if let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone()) {
                        active_control_keys = ks;
                    }
                    serde_json::from_value(resp["writes"].clone()).unwrap_or_default()
                }
                Err(_) => {
                    if !crate::gui_bridge::probe_gui_health(gui_port) {
                        break;
                    }
                    Vec::new()
                }
            }
        } else if last_poll.elapsed() >= Duration::from_millis(60) {
            last_poll = Instant::now();
            match crate::gui_bridge::bridge_post_json(gui_port, "/writes/take", &json!({})) {
                Ok(resp) => {
                    if let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone()) {
                        active_control_keys = ks;
                    }
                    serde_json::from_value(resp["writes"].clone()).unwrap_or_default()
                }
                Err(_) => {
                    if !crate::gui_bridge::probe_gui_health(gui_port) {
                        break;
                    }
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        for cmd in pending_writes {
            let item = json!({
                "key": cmd.key,
                "value": cmd.value
            });
            match rtlink.write_items(&[item], &json!({})) {
                Ok(_) => {
                    let _ = crate::gui_bridge::bridge_post_json(
                        gui_port,
                        "/writes/ack",
                        &json!({
                            "seq": cmd.seq,
                            "key": cmd.key,
                            "ok": true,
                            "value": cmd.value
                        }),
                    );
                }
                Err(err) => {
                    let _ = crate::gui_bridge::bridge_post_json(
                        gui_port,
                        "/writes/ack",
                        &json!({
                            "seq": cmd.seq,
                            "key": cmd.key,
                            "ok": false,
                            "message": err
                        }),
                    );
                }
            }
        }

        if last_readback.elapsed() >= Duration::from_millis(350) {
            last_readback = Instant::now();
            let non_streamed: Vec<String> = active_control_keys
                .iter()
                .filter(|k| !known_channels.iter().any(|ch| ch.eq_ignore_ascii_case(k)))
                .cloned()
                .collect();
            if !non_streamed.is_empty()
                && rtlink.has_active_target(&json!({}))
                && let Ok(vals) = rtlink.read_items(&non_streamed, &json!({}))
                && !vals.is_empty()
            {
                let _ = crate::gui_bridge::bridge_post_json(
                    gui_port,
                    "/controls/values",
                    &json!({"values": vals}),
                );
            }
        }

        thread::sleep(Duration::from_millis(20));
    }

    let _ = crate::gui_bridge::bridge_post_json(gui_port, "/session/close", &json!({}));
    Ok(json!({
        "status": "stopped",
        "guiPort": gui_port,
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
        let sw = parse_widget_spec("g_enable:switch:使能开关").unwrap();
        assert_eq!(sw["key"], "g_enable");
        assert_eq!(sw["widget"], "switch");
        assert_eq!(sw["off"], false);
        assert_eq!(sw["on"], true);
        assert_eq!(sw["label"], "使能开关");

        let sw_addr = parse_widget_spec("0x20000100:u8:switch:0,1:标志开关").unwrap();
        assert_eq!(sw_addr["key"], "0x20000100:u8");
        assert_eq!(sw_addr["off"], 0);
        assert_eq!(sw_addr["on"], 1);
        assert_eq!(sw_addr["label"], "标志开关");

        let sl = parse_widget_spec("g_pid.kp:slider:0:1.5:0.05:比例增益").unwrap();
        assert_eq!(sl["widget"], "slider");
        assert_eq!(sl["min"], 0.0);
        assert_eq!(sl["max"], 1.5);
        assert_eq!(sl["step"], 0.05);
        assert_eq!(sl["label"], "比例增益");

        let sel = parse_widget_spec("ctrl_mode:select:0=关闭,1=闭环,2=开环:控制模式").unwrap();
        assert_eq!(sel["widget"], "select");
        assert_eq!(sel["options"].as_array().unwrap().len(), 3);
        assert_eq!(sel["options"][1]["value"], 1);
        assert_eq!(sel["options"][1]["label"], "闭环");

        let num = parse_widget_spec("sdo:0x2001:0x01:f32:number:0.02:步进参数").unwrap();
        assert_eq!(num["key"], "sdo:0x2001:0x01:f32");
        assert_eq!(num["widget"], "number");
        assert_eq!(num["step"], 0.02);

        let list = normalize_controls_json(&json!({
            "controls": [
                "g_enable:switch:开关",
                {"key": "g_kp", "label": "增益", "widget": "slider", "min": 0.0, "max": 2.0, "step": 0.1},
                {"key": "mode", "label": "模式", "widget": "select", "options": {"0": "关", "1": "开"}}
            ]
        }))
        .unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["widget"], "switch");
        assert_eq!(list[1]["widget"], "slider");
        assert_eq!(list[2]["widget"], "select");
    }
}
