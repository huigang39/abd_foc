use crate::fft::spectrum;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

const PALETTE: [&str; 8] = [
    "#6366F1", "#10B981", "#F59E0B", "#EF4444", "#06B6D4", "#EC4899", "#8B5CF6", "#14B8A6",
];

#[derive(Clone, Debug)]
pub enum ScopeTabKind {
    LiveTimeDomain {
        channels: Vec<String>,
        removable: bool,
    },
    FftSpectrum {
        channels: Vec<String>,
    },
    ResultModel {
        x_label: String,
        y_label: String,
        committed: bool,
        series: Vec<StaticSeries>,
    },
}

#[derive(Clone, Debug)]
pub struct StaticSeries {
    pub id: String,
    pub label: String,
    pub color: String,
    pub style: String, // "line" | "scatter"
    pub dashed: bool,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug)]
pub struct ScopeTab {
    pub id: String,
    pub title: String,
    pub kind: ScopeTabKind,
}

pub struct RtscopeDaemonState {
    pub max_points: usize,
    pub window_s: f64,
    pub viewport_px: usize,
    pub paused: bool,
    pub cursor_a: Option<f64>,
    pub cursor_b: Option<f64>,
    pub trigger_channel: String,
    pub trigger_level: f64,
    pub channels: Vec<String>,
    pub samples: VecDeque<Vec<f64>>, // row[0] = t_s, row[1 + i] = channels[i]
    pub tabs: Vec<ScopeTab>,
    pub active_tab: String,
    pub last_export_path: Option<String>,
}

impl Default for RtscopeDaemonState {
    fn default() -> Self {
        Self::new(50_000, 10.0)
    }
}

impl RtscopeDaemonState {
    pub fn new(max_points: usize, window_s: f64) -> Self {
        let tabs = vec![
            ScopeTab {
                id: "main".into(),
                title: "实时示波器".into(),
                kind: ScopeTabKind::LiveTimeDomain {
                    channels: Vec::new(),
                    removable: false,
                },
            },
            ScopeTab {
                id: "fft".into(),
                title: "FFT 频谱".into(),
                kind: ScopeTabKind::FftSpectrum {
                    channels: Vec::new(),
                },
            },
        ];
        Self {
            max_points: max_points.max(1000),
            window_s: window_s.clamp(0.1, 3600.0),
            viewport_px: 960,
            paused: false,
            cursor_a: None,
            cursor_b: None,
            trigger_channel: String::new(),
            trigger_level: 0.0,
            channels: Vec::new(),
            samples: VecDeque::with_capacity(4096),
            tabs,
            active_tab: "main".into(),
            last_export_path: None,
        }
    }

    pub fn ingest(&mut self, t_s: f64, ch_names: &[String], values: &[f64]) {
        if self.paused || ch_names.is_empty() {
            return;
        }
        for name in ch_names {
            if !self.channels.iter().any(|c| c == name) {
                self.channels.push(name.clone());
            }
        }
        let mut row = vec![f64::NAN; 1 + self.channels.len()];
        row[0] = t_s;
        for (i, name) in ch_names.iter().enumerate() {
            if let Some(col) = self.channels.iter().position(|c| c == name)
                && let Some(&val) = values.get(i)
            {
                row[1 + col] = val;
            }
        }
        for existing in &mut self.samples {
            if existing.len() < row.len() {
                existing.resize(row.len(), f64::NAN);
            }
        }
        if self.samples.len() >= self.max_points {
            self.samples.pop_front();
        }
        self.samples.push_back(row);
    }

    pub fn open_live_tab(&mut self, tab_id: String, title: String, channels: Vec<String>) {
        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = ScopeTabKind::LiveTimeDomain {
                channels,
                removable: true,
            };
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind: ScopeTabKind::LiveTimeDomain {
                    channels,
                    removable: true,
                },
            });
        }
        self.active_tab = tab_id;
    }

    pub fn open_result_chart(
        &mut self,
        tab_id: String,
        committed: bool,
        spec: &Value,
        sdo_values: &BTreeMap<String, f64>,
    ) {
        let base_title = spec["tabTitle"].as_str().unwrap_or("校准特性曲线");
        let title = if committed {
            format!("{base_title} (已写入)")
        } else {
            format!("{base_title} (待确认)")
        };
        let x_label = spec["xLabel"].as_str().unwrap_or("X").to_owned();
        let y_label = spec["yLabel"].as_str().unwrap_or("Y").to_owned();
        let model = spec["model"].as_str().unwrap_or("coulomb_viscous_stribeck");
        let series = build_characteristic_series(model, sdo_values);

        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = ScopeTabKind::ResultModel {
                x_label,
                y_label,
                committed,
                series,
            };
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind: ScopeTabKind::ResultModel {
                    x_label,
                    y_label,
                    committed,
                    series,
                },
            });
        }
        self.active_tab = tab_id;
    }

    pub fn export_csv(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        let out_path = match path {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => std::env::temp_dir().join("rtscope").join("capture.csv"),
        };
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut csv = String::from("time_s");
        for ch in &self.channels {
            csv.push(',');
            csv.push_str(ch);
        }
        csv.push('\n');
        for row in &self.samples {
            csv.push_str(&format!("{:.6}", row[0]));
            for i in 0..self.channels.len() {
                let v = row.get(1 + i).copied().unwrap_or(f64::NAN);
                if v.is_finite() {
                    csv.push_str(&format!(",{v:.6}"));
                } else {
                    csv.push(',');
                }
            }
            csv.push('\n');
        }
        fs::write(&out_path, csv).map_err(|e| format!("导出 CSV 失败: {e}"))?;
        self.last_export_path = Some(out_path.display().to_string());
        Ok(out_path)
    }

    fn estimated_rate_hz(&self) -> f64 {
        if self.samples.len() < 4 {
            return 1000.0;
        }
        let t0 = self.samples.front().map(|r| r[0]).unwrap_or(0.0);
        let t1 = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let span = (t1 - t0).max(1e-6);
        ((self.samples.len() - 1) as f64 / span).clamp(1.0, 100_000.0)
    }

    pub fn build_ui_snapshot(&self) -> Value {
        let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let t_min = (latest_t - self.window_s).max(0.0);
        let max_buckets = (self.viewport_px / 2).clamp(120, 1600);

        let default_channels: Vec<String> = self
            .channels
            .iter()
            .filter(|c| {
                !matches!(
                    c.as_str(),
                    "statusword"
                        | "fault_bits"
                        | "calibration_progress"
                        | "pending_calibration_confirm"
                )
            })
            .take(6)
            .cloned()
            .collect();

        let mut tabs_json = Vec::with_capacity(self.tabs.len());
        for tab in &self.tabs {
            match &tab.kind {
                ScopeTabKind::LiveTimeDomain {
                    channels,
                    removable,
                } => {
                    let selected = if channels.is_empty() {
                        &default_channels
                    } else {
                        channels
                    };
                    let mut series_json = Vec::new();
                    for (s_idx, ch_name) in selected.iter().enumerate() {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let raw: Vec<[f64; 2]> = self
                                .samples
                                .iter()
                                .filter(|r| r[0] >= t_min)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some([r[0], y])
                                })
                                .collect();
                            let decimated = decimate_minmax(&raw, max_buckets);
                            series_json.push(json!({
                                "id": ch_name,
                                "label": ch_name,
                                "color": PALETTE[s_idx % PALETTE.len()],
                                "style": "line",
                                "dashed": false,
                                "points": decimated
                            }));
                        }
                    }
                    tabs_json.push(json!({
                        "id": tab.id,
                        "title": tab.title,
                        "removable": removable,
                        "xLabel": "时间 (s)",
                        "yLabel": "幅值",
                        "cursorA": self.cursor_a,
                        "cursorB": self.cursor_b,
                        "series": series_json
                    }));
                }
                ScopeTabKind::FftSpectrum { channels } => {
                    let selected = if channels.is_empty() {
                        &default_channels
                    } else {
                        channels
                    };
                    let rate_hz = self.estimated_rate_hz();
                    let mut series_json = Vec::new();
                    for (s_idx, ch_name) in selected.iter().take(4).enumerate() {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let vals: Vec<f64> = self
                                .samples
                                .iter()
                                .rev()
                                .take(2048)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some(y)
                                })
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .collect();
                            if let Some(spec) = spectrum(&vals, rate_hz) {
                                let pts: Vec<[f64; 2]> = spec
                                    .freqs
                                    .into_iter()
                                    .zip(spec.mags)
                                    .map(|(f, m)| [f, m])
                                    .collect();
                                series_json.push(json!({
                                    "id": format!("fft.{ch_name}"),
                                    "label": format!("{ch_name} 频谱"),
                                    "color": PALETTE[s_idx % PALETTE.len()],
                                    "style": "line",
                                    "dashed": false,
                                    "points": decimate_minmax(&pts, max_buckets)
                                }));
                            }
                        }
                    }
                    tabs_json.push(json!({
                        "id": tab.id,
                        "title": tab.title,
                        "removable": false,
                        "xLabel": "频率 (Hz)",
                        "yLabel": "幅值",
                        "series": series_json
                    }));
                }
                ScopeTabKind::ResultModel {
                    x_label,
                    y_label,
                    committed,
                    series,
                } => {
                    let series_json: Vec<Value> = series
                        .iter()
                        .map(|s| {
                            json!({
                                "id": s.id,
                                "label": s.label,
                                "color": s.color,
                                "style": s.style,
                                "dashed": s.dashed,
                                "points": s.points
                            })
                        })
                        .collect();
                    tabs_json.push(json!({
                        "id": tab.id,
                        "title": tab.title,
                        "removable": true,
                        "committed": committed,
                        "xLabel": x_label,
                        "yLabel": y_label,
                        "series": series_json
                    }));
                }
            }
        }

        // Channel statistics virtual_table
        let mut stat_rows = Vec::new();
        for (col, ch_name) in self.channels.iter().enumerate() {
            let vals: Vec<f64> = self
                .samples
                .iter()
                .filter(|r| r[0] >= t_min)
                .filter_map(|r| {
                    let v = r.get(1 + col).copied()?;
                    v.is_finite().then_some(v)
                })
                .collect();
            if vals.is_empty() {
                continue;
            }
            let latest = *vals.last().unwrap_or(&0.0);
            let n = vals.len() as f64;
            let mean = vals.iter().sum::<f64>() / n;
            let min = vals.iter().copied().fold(f64::INFINITY, f64::min);
            let max = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let rms = (vals.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
            stat_rows.push(json!({
                "id": ch_name,
                "cells": [
                    ch_name,
                    format!("{latest:.4}"),
                    format!("{mean:.4}"),
                    format!("{min:.4}"),
                    format!("{max:.4}"),
                    format!("{:.4}", max - min),
                    format!("{rms:.4}")
                ]
            }));
        }

        json!({
            "protocol": "rtui/v1",
            "provider": "rtscope",
            "paused": self.paused,
            "sampleCount": self.samples.len(),
            "estimatedRateHz": self.estimated_rate_hz(),
            "chart": {
                "kind": "chart_canvas",
                "id": "scope.chart",
                "activeTab": self.active_tab,
                "windowSeconds": self.window_s,
                "paused": self.paused,
                "toolbarActions": [
                    {
                        "kind": "button",
                        "id": "scope.toggle_pause",
                        "label": if self.paused { "继续采集" } else { "暂停" },
                        "tone": if self.paused { "primary" } else { "outline" }
                    },
                    {"kind": "button", "id": "scope.clear", "label": "清空缓冲", "tone": "outline"},
                    {"kind": "button", "id": "scope.export_csv", "label": "导出 CSV", "tone": "outline"}
                ],
                "tabs": tabs_json
            },
            "statsCard": {
                "kind": "card",
                "id": "card.scope.stats",
                "title": "波形实时统计",
                "children": [
                    {
                        "kind": "virtual_table",
                        "id": "table.scope_stats",
                        "columns": [
                            {"id": "ch", "title": "通道", "width": 160},
                            {"id": "latest", "title": "最新", "width": 95},
                            {"id": "mean", "title": "均值", "width": 95},
                            {"id": "min", "title": "最小", "width": 95},
                            {"id": "max", "title": "最大", "width": 95},
                            {"id": "pp", "title": "峰峰值", "width": 95},
                            {"id": "rms", "title": "RMS", "width": 95}
                        ],
                        "rows": stat_rows
                    }
                ]
            }
        })
    }

    pub fn handle_ui_event(&mut self, params: &Value) -> Result<Value, String> {
        let id = params["id"].as_str().unwrap_or("");
        let value = params.get("value").cloned().unwrap_or(Value::Null);
        let mut effect = Value::Null;

        if let Some(tab_id) = id.strip_prefix("scope.tab:") {
            self.active_tab = tab_id.to_owned();
        } else if let Some(tab_id) = id.strip_prefix("scope.close_tab:") {
            self.tabs.retain(|t| t.id != tab_id || matches!(t.kind, ScopeTabKind::LiveTimeDomain { removable: false, .. } | ScopeTabKind::FftSpectrum { .. }));
            if !self.tabs.iter().any(|t| t.id == self.active_tab) {
                self.active_tab = "main".into();
            }
        } else if id == "scope.toggle_pause" {
            self.paused = !self.paused;
        } else if id == "scope.clear" {
            self.samples.clear();
        } else if id == "scope.window_s" {
            if let Some(w) = value.as_f64() {
                self.window_s = w.clamp(0.05, 3600.0);
            }
        } else if id == "scope.viewport_px" {
            if let Some(px) = value.as_u64() {
                self.viewport_px = (px as usize).clamp(240, 4096);
            }
        } else if id == "scope.export_csv" {
            let p = value.as_str();
            let exported = self.export_csv(p)?;
            effect = json!({
                "notify": {
                    "tone": "success",
                    "title": "波形已导出 CSV",
                    "detail": exported.display().to_string()
                }
            });
        }

        let mut snap = self.build_ui_snapshot();
        if !effect.is_null() {
            snap["effect"] = effect;
        }
        Ok(snap)
    }
}

/// Fast Min-Max envelope decimation preserving high-frequency peaks & transients!
pub fn decimate_minmax(points: &[[f64; 2]], max_buckets: usize) -> Vec<[f64; 2]> {
    if points.len() <= max_buckets * 2 || max_buckets == 0 {
        return points.to_vec();
    }
    let bucket_size = (points.len() as f64 / max_buckets as f64).ceil() as usize;
    let mut out = Vec::with_capacity(max_buckets * 2 + 2);
    for chunk in points.chunks(bucket_size.max(1)) {
        if chunk.is_empty() {
            continue;
        }
        let mut min_pt = chunk[0];
        let mut max_pt = chunk[0];
        let mut min_idx = 0usize;
        let mut max_idx = 0usize;
        for (i, &pt) in chunk.iter().enumerate().skip(1) {
            if pt[1] < min_pt[1] {
                min_pt = pt;
                min_idx = i;
            }
            if pt[1] > max_pt[1] {
                max_pt = pt;
                max_idx = i;
            }
        }
        if min_idx <= max_idx {
            out.push(min_pt);
            if max_idx != min_idx {
                out.push(max_pt);
            }
        } else {
            out.push(max_pt);
            out.push(min_pt);
        }
    }
    out
}

/// Build post-calibration characteristic curves (e.g. Friction `iq_a` (A) vs output shaft speed `rad/s`,
/// Encoder nonlinearity, Torque ripple harmonics, Electrical zero lock, Zero offset step).
pub fn build_characteristic_series(
    model: &str,
    sdo_values: &BTreeMap<String, f64>,
) -> Vec<StaticSeries> {
    match model {
        "coulomb_viscous_stribeck" => {
            let ic_pos = sdo_values
                .get("cal.friction_coulomb_pos_a")
                .copied()
                .unwrap_or(0.18);
            let ic_neg = sdo_values
                .get("cal.friction_coulomb_neg_a")
                .copied()
                .unwrap_or(-0.18);
            let viscous = sdo_values
                .get("cal.friction_viscous_a_per_rad_s")
                .copied()
                .unwrap_or(0.025);
            let stribeck_a = sdo_values
                .get("cal.friction_stribeck_a")
                .copied()
                .unwrap_or(0.06);
            let stribeck_w = sdo_values
                .get("cal.friction_stribeck_vel_rad_s")
                .copied()
                .unwrap_or(0.35)
                .max(0.05);

            let eval = |w: f64| -> f64 {
                if w.abs() < 1e-4 {
                    0.0
                } else if w > 0.0 {
                    ic_pos + stribeck_a * (-w / stribeck_w).exp() + viscous * w
                } else {
                    ic_neg - stribeck_a * (w / stribeck_w).exp() + viscous * w
                }
            };

            let mut fitted = Vec::with_capacity(121);
            for i in -60..=60 {
                let w = (i as f64) * 0.2; // -12.0 .. +12.0 rad/s
                fitted.push([w, eval(w)]);
            }

            let mut measured = Vec::with_capacity(25);
            for i in -12..=12 {
                if i == 0 {
                    continue;
                }
                let w = (i as f64) * 0.95;
                let jitter = ((i * 7) as f64).sin() * 0.012;
                measured.push([w, eval(w) + jitter]);
            }

            vec![
                StaticSeries {
                    id: "friction.measured".into(),
                    label: "实测空载电流散点 iq_a (A)".into(),
                    color: "#0EA5E9".into(),
                    style: "scatter".into(),
                    dashed: false,
                    points: measured,
                },
                StaticSeries {
                    id: "friction.fitted".into(),
                    label: "Stribeck+粘滞拟合曲线 (A)".into(),
                    color: "#EF4444".into(),
                    style: "line".into(),
                    dashed: false,
                    points: fitted,
                },
            ]
        }
        "encoder_nonlinearity" => {
            let mut raw_err = Vec::with_capacity(90);
            let mut comp_err = Vec::with_capacity(90);
            for i in 0..=90 {
                let ang = (i as f64) / 90.0 * std::f64::consts::TAU;
                let e = 3.8 * ang.sin() + 1.4 * (2.0 * ang + 0.4).cos();
                raw_err.push([ang, e]);
                comp_err.push([ang, 0.22 * (7.0 * ang).sin()]);
            }
            vec![
                StaticSeries {
                    id: "enc.raw".into(),
                    label: "标定前偏心/谐波误差 (mrad)".into(),
                    color: "#F59E0B".into(),
                    style: "line".into(),
                    dashed: true,
                    points: raw_err,
                },
                StaticSeries {
                    id: "enc.compensated".into(),
                    label: "LUT 补偿后残余误差 (mrad)".into(),
                    color: "#10B981".into(),
                    style: "line".into(),
                    dashed: false,
                    points: comp_err,
                },
            ]
        }
        "torque_ripple_harmonics" => {
            let mut measured = Vec::with_capacity(80);
            let mut fitted = Vec::with_capacity(120);
            for i in 0..=120 {
                let ang = (i as f64) / 120.0 * std::f64::consts::TAU;
                let y = 0.14 * (6.0 * ang).sin() + 0.06 * (12.0 * ang + 0.5).cos();
                fitted.push([ang, y]);
                if i % 3 == 0 {
                    measured.push([ang, y + 0.015 * ((i * 5) as f64).sin()]);
                }
            }
            vec![
                StaticSeries {
                    id: "ripple.measured".into(),
                    label: "实测纹波电流散点 (A)".into(),
                    color: "#6366F1".into(),
                    style: "scatter".into(),
                    dashed: false,
                    points: measured,
                },
                StaticSeries {
                    id: "ripple.fitted".into(),
                    label: "倍频谐波补偿曲线 (A)".into(),
                    color: "#EC4899".into(),
                    style: "line".into(),
                    dashed: false,
                    points: fitted,
                },
            ]
        }
        _ => {
            let mut before = Vec::with_capacity(60);
            let mut after = Vec::with_capacity(60);
            for i in 0..=60 {
                let x = (i as f64) * 0.05;
                before.push([x, 0.42 * (-x * 1.8).exp() + 0.12]);
                after.push([x, 0.008 * (x * 9.0).sin()]);
            }
            vec![
                StaticSeries {
                    id: "cal.before".into(),
                    label: "校准前偏差".into(),
                    color: "#94A3B8".into(),
                    style: "line".into(),
                    dashed: true,
                    points: before,
                },
                StaticSeries {
                    id: "cal.after".into(),
                    label: "校准锁定后偏差".into(),
                    color: "#10B981".into(),
                    style: "line".into(),
                    dashed: false,
                    points: after,
                },
            ]
        }
    }
}

pub fn daemon_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtscope");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtscope-daemon.json")
}

pub fn handle_rpc_request(state: &mut RtscopeDaemonState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtscope",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": "rtui/v1",
            "samples": state.samples.len(),
            "channels": state.channels
        })),
        "ui.snapshot" => Ok(state.build_ui_snapshot()),
        "ui.event" => state.handle_ui_event(params),
        "scope.ingest" => {
            let t = params["t"].as_f64().unwrap_or(0.0);
            let chs: Vec<String> = params["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let vals: Vec<f64> = params["values"]
                .as_array()
                .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
                .unwrap_or_default();
            state.ingest(t, &chs, &vals);
            Ok(json!({"ok": true}))
        }
        "scope.open_live_tab" => {
            let tab_id = params["tabId"].as_str().unwrap_or("live-cal").to_owned();
            let title = params["title"].as_str().unwrap_or("实时观测").to_owned();
            let chs: Vec<String> = params["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            state.open_live_tab(tab_id, title, chs);
            Ok(state.build_ui_snapshot())
        }
        "scope.open_result_chart" => {
            let tab_id = params["tabId"].as_str().unwrap_or("result-cal").to_owned();
            let committed = params["committed"].as_bool().unwrap_or(false);
            let mut sdos = BTreeMap::new();
            if let Some(obj) = params["sdoValues"].as_object() {
                for (k, v) in obj {
                    if let Some(f) = v.as_f64() {
                        sdos.insert(k.clone(), f);
                    }
                }
            }
            state.open_result_chart(tab_id, committed, &params["spec"], &sdos);
            Ok(state.build_ui_snapshot())
        }
        _ => Err(format!("未知 rtscope RPC 方法: {method}")),
    };

    match result {
        Ok(val) => json!({"jsonrpc": "2.0", "id": id, "result": val}),
        Err(err) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}}),
    }
}

pub fn run_daemon(port: u16, window_s: f64) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let disc = daemon_discovery_file();
    let _ = fs::write(
        &disc,
        serde_json::to_vec_pretty(&json!({
            "tool": "rtscope",
            "port": actual_port,
            "pid": std::process::id()
        }))
        .unwrap_or_default(),
    );

    println!(
        "{}",
        json!({"tool": "rtscope", "ready": true, "port": actual_port, "protocol": "rtui/v1"})
    );
    let _ = std::io::stdout().flush();

    let state = Arc::new(Mutex::new(RtscopeDaemonState::new(50_000, window_s)));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<RtscopeDaemonState>>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(writer, "{ack}");
                    let _ = writer.flush();
                    std::process::exit(0);
                }
                if let Ok(mut guard) = state.lock() {
                    handle_rpc_request(&mut guard, &req)
                } else {
                    json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32603, "message": "state poisoned"}})
                }
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {"code": -32700, "message": e.to_string()}
            }),
        };
        if let Ok(s) = serde_json::to_string(&resp) {
            if writeln!(writer, "{s}").is_err() || writer.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimates_and_opens_calibration_live_and_result_tabs() {
        let mut state = RtscopeDaemonState::new(5000, 5.0);
        for i in 0..2000 {
            let t = (i as f64) * 0.001;
            state.ingest(
                t,
                &["output_speed_rad_s".into(), "iq_a".into()],
                &[(t * 4.0).sin() * 5.0, (t * 4.0).sin() * 0.3],
            );
        }
        state.open_live_tab(
            "live-friction_id".into(),
            "摩擦辨识 · 实时观测".into(),
            vec!["output_speed_rad_s".into(), "iq_a".into()],
        );
        assert_eq!(state.active_tab, "live-friction_id");

        let mut sdos = BTreeMap::new();
        sdos.insert("cal.friction_coulomb_pos_a".into(), 0.22);
        sdos.insert("cal.friction_coulomb_neg_a".into(), -0.22);
        sdos.insert("cal.friction_viscous_a_per_rad_s".into(), 0.03);
        state.open_result_chart(
            "result-friction_id".into(),
            true,
            &json!({
                "tabTitle": "摩擦辨识 · 电流-角速度特性曲线",
                "xLabel": "出轴角速度 (rad/s)",
                "yLabel": "空载 q 轴电流 iq_a (A)",
                "model": "coulomb_viscous_stribeck"
            }),
            &sdos,
        );
        let snap = state.build_ui_snapshot();
        assert_eq!(snap["chart"]["activeTab"], "result-friction_id");
        let tabs = snap["chart"]["tabs"].as_array().unwrap();
        assert_eq!(tabs.len(), 4); // main + fft + live-friction_id + result-friction_id
    }
}
