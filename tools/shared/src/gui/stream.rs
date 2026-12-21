use super::{bridge_post_json, probe_gui_health};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiChannelSpec {
    pub name: String,
    #[serde(default)]
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
    source: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Batch<'a> {
    columns: &'a [String],
    rows: &'a [Vec<f64>],
}

impl GuiStreamClient {
    pub fn open(cfg: &GuiStreamConfig, channels: Vec<GuiChannelSpec>) -> Result<Self, String> {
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
            columns: channels.into_iter().map(|ch| ch.name).collect(),
            source: cfg.source.clone(),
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
        let result = if !self.pending_rows.is_empty()
            && (force || self.pending_rows.len() >= 64 || elapsed >= Duration::from_millis(20))
        {
            let result = bridge_post_json(
                self.port,
                "/ingest",
                &Batch {
                    columns: &self.columns,
                    rows: &self.pending_rows,
                },
            );
            self.pending_rows.clear();
            result
        } else if elapsed >= Duration::from_millis(50) {
            bridge_post_json(self.port, "/writes/take", &json!({}))
        } else {
            return Vec::new();
        };
        self.last_flush = Instant::now();
        match result {
            Ok(mut resp) => {
                if let Ok(keys) = serde_json::from_value(resp["controlKeys"].take()) {
                    self.control_keys = keys;
                }
                serde_json::from_value(resp["writes"].take()).unwrap_or_default()
            }
            Err(_) => {
                self.connected = probe_gui_health(self.port);
                Vec::new()
            }
        }
    }

    pub fn send_batch(&mut self, columns: &[String], rows: Vec<Vec<f64>>) -> Vec<GuiWriteCommand> {
        if !self.connected || rows.is_empty() {
            return self.poll_and_flush(true);
        }
        let mut writes = Vec::new();
        if self.columns != columns {
            if !self.pending_rows.is_empty() {
                writes = self.poll_and_flush(true);
                if !self.connected {
                    return writes;
                }
            }
            self.columns = columns.to_vec();
        }
        if self.pending_rows.is_empty() {
            self.pending_rows = rows;
        } else {
            self.pending_rows.extend(rows);
        }
        writes.extend(self.poll_and_flush(true));
        writes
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
        if let Ok(resp) =
            bridge_post_json(self.port, "/controls/values", &json!({"values": values}))
            && let Ok(ks) = serde_json::from_value::<Vec<String>>(resp["controlKeys"].clone())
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
                "source": self.source,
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
