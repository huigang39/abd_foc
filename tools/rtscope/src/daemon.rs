use crate::{expr::Expr, fft::spectrum};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

const PALETTE: [&str; 8] = [
    "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#8B5CF6", "#EC4899", "#14B8A6", "#6366F1",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisGroupDef {
    pub title: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelProfileDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub axis_group: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub default_visible: bool,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerProfileDef {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub edge: Option<String>,
    #[serde(default)]
    pub level: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetTabDef {
    pub id: String,
    pub title: String,
    pub kind: String, // "time" | "fft"
    #[serde(default)]
    pub removable: bool,
    #[serde(default)]
    pub open_on_demand: bool,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub window_seconds: Option<f64>,
    #[serde(default)]
    pub scale_mode: Option<String>,
    #[serde(default)]
    pub trigger: Option<TriggerProfileDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelParamDef {
    pub param_key: String,
    pub default: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSeriesDef {
    pub id: String,
    pub label: String,
    pub color: String,
    pub style: String, // "line" | "scatter"
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub expr: Option<String>,
    #[serde(default)]
    pub source: Option<String>, // "measured_scatter"
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelProfileDef {
    pub id: String,
    pub tab_title: String,
    pub x_label: String,
    pub y_label: String,
    pub x_domain: [f64; 3],
    #[serde(default)]
    pub parameters: BTreeMap<String, ModelParamDef>,
    #[serde(default)]
    pub series: Vec<ModelSeriesDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeCustomDef {
    #[serde(default)]
    pub channels: Vec<ChannelProfileDef>,
    #[serde(default)]
    pub preset_tabs: Vec<PresetTabDef>,
    #[serde(default)]
    pub models: Vec<ModelProfileDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeProfile {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub axis_groups: BTreeMap<String, AxisGroupDef>,
    #[serde(default)]
    pub channels: Vec<ChannelProfileDef>,
    #[serde(default)]
    pub preset_tabs: Vec<PresetTabDef>,
    #[serde(default)]
    pub models: Vec<ModelProfileDef>,
    #[serde(default)]
    pub custom: ScopeCustomDef,
}

impl ScopeProfile {
    pub fn normalized(mut self) -> Self {
        for ch in std::mem::take(&mut self.custom.channels) {
            if let Some(pos) = self.channels.iter().position(|c| c.id == ch.id) {
                self.channels[pos] = ch;
            } else {
                self.channels.push(ch);
            }
        }
        for tab in std::mem::take(&mut self.custom.preset_tabs) {
            if let Some(pos) = self.preset_tabs.iter().position(|t| t.id == tab.id) {
                self.preset_tabs[pos] = tab;
            } else {
                self.preset_tabs.push(tab);
            }
        }
        for model in std::mem::take(&mut self.custom.models) {
            if let Some(pos) = self.models.iter().position(|m| m.id == model.id) {
                self.models[pos] = model;
            } else {
                self.models.push(model);
            }
        }
        self
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedChannelMeta {
    pub id: String,
    pub label: String,
    pub group: String,
    pub unit: String,
    pub color: String,
    pub axis_group: String,
    pub default_visible: bool,
    pub dashed: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub enum ScopeTabKind {
    LiveTimeDomain {
        channels: Vec<String>,
        removable: bool,
    },
    FftSpectrum {
        channels: Vec<String>,
        removable: bool,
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
    pub ui_revision: u64,
    pub sample_seq: u64,
    pub clear_seq: u64,
    pub profile: Option<ScopeProfile>,
    pub profile_path: Option<PathBuf>,
    pub max_points: usize,
    pub window_s: f64,
    pub viewport_px: usize,
    pub paused: bool,
    pub scale_mode: String, // "dual" | "normalized" | "single"
    pub cursor_a: Option<f64>,
    pub cursor_b: Option<f64>,
    pub next_cursor_is_b: bool,
    pub trigger_mode: String, // "auto" | "normal" | "single"
    pub trigger_edge: String, // "rising" | "falling"
    pub trigger_channel: String,
    pub trigger_level: f64,
    pub single_armed: bool,
    pub single_triggered_at: Option<f64>,
    pub channels: Vec<String>,
    pub visible_channels: Vec<String>,
    pub user_customized_channels: bool,
    pub samples: VecDeque<Vec<f64>>, // row[0] = t_s, row[1 + i] = channels[i]
    pub tabs: Vec<ScopeTab>,
    pub active_tab: String,
    pub last_export_path: Option<String>,
}

impl Default for RtscopeDaemonState {
    fn default() -> Self {
        Self::new(200_000, 2.0)
    }
}

impl RtscopeDaemonState {
    pub fn new(max_points: usize, window_s: f64) -> Self {
        let mut state = Self {
            ui_revision: 1,
            sample_seq: 0,
            clear_seq: 0,
            profile: None,
            profile_path: None,
            max_points: max_points.max(1000),
            window_s: window_s.max(0.02),
            viewport_px: 960,
            paused: false,
            scale_mode: "dual".into(),
            cursor_a: None,
            cursor_b: None,
            next_cursor_is_b: false,
            trigger_mode: "auto".into(),
            trigger_edge: "rising".into(),
            trigger_channel: String::new(),
            trigger_level: 0.0,
            single_armed: false,
            single_triggered_at: None,
            channels: Vec::new(),
            visible_channels: Vec::new(),
            user_customized_channels: false,
            samples: VecDeque::with_capacity(4096),
            tabs: vec![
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
                        removable: false,
                    },
                },
            ],
            active_tab: "main".into(),
            last_export_path: None,
        };
        let default_profile = Path::new("projects/YITA_100P/YITA_100P.rtscope.json");
        if default_profile.is_file() {
            let _ = state.load_profile_from_path(default_profile);
        }
        state
    }

    pub fn load_profile_from_path(&mut self, path: &Path) -> Result<(), String> {
        let bytes =
            fs::read(path).map_err(|e| format!("无法读取示波器描述包 {}: {e}", path.display()))?;
        let val: Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("解析示波器描述包失败 ({}): {e}", path.display()))?;
        self.apply_profile_value(&val)?;
        self.profile_path = Some(path.to_path_buf());
        Ok(())
    }

    pub fn apply_profile_value(&mut self, raw: &Value) -> Result<(), String> {
        let parsed: ScopeProfile = serde_json::from_value(raw.clone())
            .map_err(|e| format!("rtscope-profile 格式无效: {e}"))?;
        let prof = parsed.normalized();

        let mut new_tabs = Vec::new();
        for pt in &prof.preset_tabs {
            if pt.open_on_demand {
                continue;
            }
            if pt.id == "main" {
                if let Some(w) = pt.window_seconds {
                    self.window_s = w.max(0.02);
                }
                if let Some(sm) = &pt.scale_mode {
                    self.scale_mode = sm.clone();
                }
                if let Some(trig) = &pt.trigger {
                    if let Some(m) = &trig.mode {
                        self.trigger_mode = m.clone();
                    }
                    if let Some(ch) = &trig.channel {
                        self.trigger_channel = ch.clone();
                    }
                    if let Some(edge) = &trig.edge {
                        self.trigger_edge = edge.clone();
                    }
                    if let Some(lvl) = trig.level {
                        self.trigger_level = lvl;
                    }
                }
            }
            let kind = if pt.kind == "fft" {
                ScopeTabKind::FftSpectrum {
                    channels: pt.channels.clone(),
                    removable: pt.removable,
                }
            } else {
                ScopeTabKind::LiveTimeDomain {
                    channels: pt.channels.clone(),
                    removable: pt.removable,
                }
            };
            new_tabs.push(ScopeTab {
                id: pt.id.clone(),
                title: pt.title.clone(),
                kind,
            });
        }
        if !new_tabs.is_empty() {
            self.tabs = new_tabs;
            if !self.tabs.iter().any(|t| t.id == self.active_tab) {
                self.active_tab = self.tabs[0].id.clone();
            }
        }
        if self.channels.is_empty() {
            for ch in &prof.channels {
                if !ch.id.is_empty() && !self.channels.contains(&ch.id) {
                    self.channels.push(ch.id.clone());
                }
            }
        }
        self.profile = Some(prof);
        self.user_customized_channels = false;
        self.refresh_default_visible_channels();
        self.ui_revision += 1;
        Ok(())
    }

    pub fn channel_meta(&self, id: &str, fallback_idx: usize) -> ResolvedChannelMeta {
        if let Some(prof) = &self.profile
            && let Some(found) = prof.channels.iter().find(|c| c.id == id)
        {
            return ResolvedChannelMeta {
                id: found.id.clone(),
                label: found.label.clone(),
                group: found
                    .group
                    .clone()
                    .unwrap_or_else(|| "通道".to_owned()),
                unit: found.unit.clone(),
                color: found
                    .color
                    .clone()
                    .unwrap_or_else(|| PALETTE[fallback_idx % PALETTE.len()].to_owned()),
                axis_group: found
                    .axis_group
                    .clone()
                    .unwrap_or_else(|| "generic".to_owned()),
                default_visible: found.default_visible,
                dashed: found.dashed,
                hidden: found.hidden,
            };
        }
        ResolvedChannelMeta {
            id: id.to_owned(),
            label: id.to_owned(),
            group: "通道".to_owned(),
            unit: String::new(),
            color: PALETTE[fallback_idx % PALETTE.len()].to_owned(),
            axis_group: "generic".to_owned(),
            default_visible: false,
            dashed: false,
            hidden: false,
        }
    }

    pub fn axis_group_title(&self, group: &str) -> String {
        if let Some(prof) = &self.profile
            && let Some(g) = prof.axis_groups.get(group)
        {
            return g.title.clone();
        }
        "幅值".to_owned()
    }

    fn is_hidden_channel(&self, id: &str, idx: usize) -> bool {
        self.channel_meta(id, idx).hidden
    }

    fn refresh_default_visible_channels(&mut self) {
        if self.user_customized_channels {
            return;
        }
        let mut from_profile = Vec::new();
        if let Some(prof) = &self.profile {
            for ch_def in &prof.channels {
                if !ch_def.hidden
                    && ch_def.default_visible
                    && self.channels.iter().any(|c| c == &ch_def.id)
                {
                    from_profile.push(ch_def.id.clone());
                }
            }
        }
        if !from_profile.is_empty() {
            self.visible_channels = from_profile;
        } else {
            self.visible_channels = self
                .channels
                .iter()
                .enumerate()
                .filter(|(i, c)| !self.is_hidden_channel(c, *i))
                .take(3)
                .map(|(_, c)| c.clone())
                .collect();
        }
        if self.trigger_channel.is_empty()
            || !self.channels.iter().any(|c| c == &self.trigger_channel)
        {
            if let Some(first) = self.visible_channels.first() {
                self.trigger_channel = first.clone();
            }
        }
    }

    pub fn ingest(&mut self, t_s: f64, ch_names: &[String], values: &[f64]) {
        if self.paused || ch_names.is_empty() {
            return;
        }
        let was_empty = self.samples.is_empty();
        let mut added_channel = false;
        for name in ch_names {
            if !self.channels.iter().any(|c| c == name) {
                self.channels.push(name.clone());
                added_channel = true;
            }
        }
        if added_channel {
            self.refresh_default_visible_channels();
            self.ui_revision += 1;
        } else if was_empty {
            self.ui_revision += 1;
        }
        let prev_trig_val = self.latest_value_of(&self.trigger_channel);

        let mut row = vec![f64::NAN; 1 + self.channels.len()];
        row[0] = t_s;
        for (i, name) in ch_names.iter().enumerate() {
            if let Some(col) = self.channels.iter().position(|c| c == name)
                && let Some(&val) = values.get(i)
            {
                row[1 + col] = val;
            }
        }
        if added_channel {
            for existing in &mut self.samples {
                if existing.len() < row.len() {
                    existing.resize(row.len(), f64::NAN);
                }
            }
        }
        if self.samples.len() >= self.max_points {
            self.samples.pop_front();
        }
        self.samples.push_back(row);
        self.sample_seq = self.sample_seq.wrapping_add(1);

        // Single-shot trigger detection & post-trigger auto-freeze
        if self.trigger_mode == "single" && self.single_armed {
            if let Some(t_hit) = self.single_triggered_at {
                if t_s >= t_hit + self.window_s * 0.65 {
                    self.paused = true;
                    self.single_armed = false;
                    self.ui_revision += 1;
                }
            } else if let (Some(y0), Some(y1)) =
                (prev_trig_val, self.latest_value_of(&self.trigger_channel))
            {
                let crossed = if self.trigger_edge == "falling" {
                    y0 > self.trigger_level && y1 <= self.trigger_level
                } else {
                    y0 < self.trigger_level && y1 >= self.trigger_level
                };
                if crossed {
                    self.single_triggered_at = Some(t_s);
                }
            }
        }
    }

    fn latest_value_of(&self, ch_name: &str) -> Option<f64> {
        if ch_name.is_empty() {
            return None;
        }
        let col = self.channels.iter().position(|c| c == ch_name)?;
        self.samples
            .iter()
            .rev()
            .take(8)
            .find_map(|r| r.get(1 + col).copied().filter(|v| v.is_finite()))
    }

    fn find_recent_trigger_crossing(&self, ch_name: &str, latest_t: f64) -> Option<f64> {
        let col = self.channels.iter().position(|c| c == ch_name)?;
        let search_floor = (latest_t - self.window_s * 2.5).max(0.0);
        let rising = self.trigger_edge != "falling";
        let lvl = self.trigger_level;
        let start_idx = self.samples.partition_point(|r| r[0] < search_floor);

        let mut prev: Option<(f64, f64)> = None;
        let mut last_crossing: Option<f64> = None;
        for row in self.samples.range(start_idx..) {
            let Some(y) = row.get(1 + col).copied().filter(|v| v.is_finite()) else {
                continue;
            };
            let t = row[0];
            if let Some((t0, y0)) = prev {
                let crossed = if rising {
                    y0 < lvl && y >= lvl
                } else {
                    y0 > lvl && y <= lvl
                };
                if crossed {
                    let frac = ((lvl - y0) / (y - y0).abs().max(1e-12)).clamp(0.0, 1.0);
                    let t_cross = t0 + frac * (t - t0);
                    if t_cross <= latest_t - self.window_s * 0.25 || last_crossing.is_none() {
                        last_crossing = Some(t_cross);
                    }
                }
            }
            prev = Some((t, y));
        }
        last_crossing
    }

    /// Opens a preset tab from `.rtscope.json` by `tab_id` (or an ad-hoc live tab with explicit title/channels).
    pub fn open_tab(
        &mut self,
        tab_id: String,
        title_override: Option<String>,
        channels_override: Option<Vec<String>>,
    ) {
        let preset = self
            .profile
            .as_ref()
            .and_then(|p| p.preset_tabs.iter().find(|t| t.id == tab_id))
            .cloned();

        let title = title_override
            .filter(|s| !s.is_empty())
            .or_else(|| preset.as_ref().map(|p| p.title.clone()))
            .unwrap_or_else(|| tab_id.clone());
        let channels = channels_override
            .filter(|c| !c.is_empty())
            .or_else(|| preset.as_ref().map(|p| p.channels.clone()))
            .unwrap_or_default();
        let removable = preset.as_ref().map(|p| p.removable).unwrap_or(true);
        if let Some(p) = &preset {
            if let Some(w) = p.window_seconds {
                self.window_s = w.max(0.02);
            }
            if let Some(sm) = &p.scale_mode {
                self.scale_mode = sm.clone();
            }
        }

        let kind = if preset.as_ref().is_some_and(|p| p.kind == "fft") {
            ScopeTabKind::FftSpectrum {
                channels,
                removable,
            }
        } else {
            ScopeTabKind::LiveTimeDomain {
                channels,
                removable,
            }
        };

        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = kind;
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind,
            });
        }
        self.active_tab = tab_id;
        self.ui_revision += 1;
    }

    /// Evaluates a declarative mathematical expression model from `.rtscope.json` (`models[]`)
    /// using safe `Expr::parse` + optional `measured_scatter` points! Zero hardcoded motor formulas.
    pub fn open_model(
        &mut self,
        model_id: &str,
        tab_id_override: Option<&str>,
        committed: bool,
        param_values: &BTreeMap<String, f64>,
        measured_scatter: &[[f64; 2]],
    ) -> Result<(), String> {
        let model = self
            .profile
            .as_ref()
            .and_then(|p| p.models.iter().find(|m| m.id == model_id))
            .cloned()
            .ok_or_else(|| format!("当前 .rtscope.json 未定义模型 '{model_id}'"))?;

        let mut vars = BTreeMap::new();
        for (var_name, p_def) in &model.parameters {
            let v = param_values
                .get(&p_def.param_key)
                .or_else(|| param_values.get(var_name))
                .copied()
                .unwrap_or(p_def.default);
            vars.insert(var_name.clone(), v);
        }

        let x_min = model.x_domain[0];
        let x_max = model.x_domain[1];
        let count = (model.x_domain[2].round() as usize).clamp(2, 4096);

        let mut evaluated_series = Vec::new();
        for s_def in &model.series {
            if s_def.source.as_deref() == Some("measured_scatter") {
                if !measured_scatter.is_empty() {
                    evaluated_series.push(StaticSeries {
                        id: s_def.id.clone(),
                        label: s_def.label.clone(),
                        color: s_def.color.clone(),
                        style: s_def.style.clone(),
                        dashed: s_def.dashed,
                        points: measured_scatter.to_vec(),
                    });
                }
            } else if let Some(formula) = &s_def.expr {
                let ast = Expr::parse(formula)?;
                let mut pts = Vec::with_capacity(count);
                for i in 0..count {
                    let frac = (i as f64) / ((count - 1) as f64);
                    let x = x_min + frac * (x_max - x_min);
                    pts.push([x, ast.eval(x, &vars)]);
                }
                evaluated_series.push(StaticSeries {
                    id: s_def.id.clone(),
                    label: s_def.label.clone(),
                    color: s_def.color.clone(),
                    style: s_def.style.clone(),
                    dashed: s_def.dashed,
                    points: pts,
                });
            }
        }

        let tab_id = tab_id_override
            .filter(|s| !s.is_empty())
            .unwrap_or(model_id)
            .to_owned();
        let title = if committed {
            format!("{} (已写入)", model.tab_title)
        } else {
            format!("{} (待确认)", model.tab_title)
        };

        let kind = ScopeTabKind::ResultModel {
            x_label: model.x_label,
            y_label: model.y_label,
            committed,
            series: evaluated_series,
        };

        if let Some(existing) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            existing.title = title;
            existing.kind = kind;
        } else {
            self.tabs.push(ScopeTab {
                id: tab_id.clone(),
                title,
                kind,
            });
        }
        self.active_tab = tab_id;
        self.ui_revision += 1;
        Ok(())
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

    fn compute_dynamic_frame(&self) -> (Value, Vec<Value>, Vec<Value>, Value, Value, String) {
        let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let eff_trig_ch = if !self.trigger_channel.is_empty() {
            self.trigger_channel.clone()
        } else {
            self.visible_channels.first().cloned().unwrap_or_default()
        };

        let (t_min, t_max, trigger_marker) = if self.trigger_mode == "single" {
            if let Some(t_hit) = self.single_triggered_at {
                let lo = (t_hit - self.window_s * 0.30).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_hit,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": if self.paused { "captured" } else { "capturing" }
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": if self.single_armed { "armed" } else { "idle" }
                    }),
                )
            }
        } else if self.trigger_mode == "normal" && !eff_trig_ch.is_empty() {
            if let Some(t_cross) = self.find_recent_trigger_crossing(&eff_trig_ch, latest_t) {
                let lo = (t_cross - self.window_s * 0.25).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_cross,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": "trig"
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": "wait"
                    }),
                )
            }
        } else {
            let lo = (latest_t - self.window_s).max(0.0);
            (lo, latest_t.max(lo + 1e-3), Value::Null)
        };

        let max_buckets = (self.viewport_px / 2).clamp(160, 1800);
        let fallback_visible: Vec<String> = if !self.visible_channels.is_empty() {
            self.visible_channels.clone()
        } else {
            self.channels
                .iter()
                .enumerate()
                .filter(|(i, c)| !self.is_hidden_channel(c, *i))
                .take(3)
                .map(|(_, c)| c.clone())
                .collect()
        };

        let mut chip_items = Vec::new();
        for (idx, ch_name) in self.channels.iter().enumerate() {
            if self.is_hidden_channel(ch_name, idx) {
                continue;
            }
            let meta = self.channel_meta(ch_name, idx);
            let latest = self.latest_value_of(ch_name);
            let visible = fallback_visible.iter().any(|v| v == ch_name);
            let live_text = latest.map(|v| {
                if meta.unit.is_empty() {
                    format_compact_num(v)
                } else {
                    format!("{}{}", format_compact_num(v), meta.unit)
                }
            });
            let val_only = latest.map(format_compact_num);
            chip_items.push(json!({
                "id": meta.id,
                "label": meta.label,
                "unit": meta.unit,
                "color": meta.color,
                "colorIndex": idx,
                "axisGroup": meta.axis_group,
                "active": visible,
                "latest": latest,
                "valueText": val_only,
                "liveText": live_text
            }));
        }

        let active_tab_obj = self
            .tabs
            .iter()
            .find(|t| t.id == self.active_tab)
            .or_else(|| self.tabs.first());

        let mut cursor_readout = Value::Null;
        let plot_payload = if let Some(tab) = active_tab_obj {
            match &tab.kind {
                ScopeTabKind::LiveTimeDomain { channels, .. } => {
                    let selected = if channels.is_empty() {
                        &fallback_visible
                    } else {
                        channels
                    };
                    let mut left_group: Option<String> = None;
                    let mut right_group: Option<String> = None;
                    if self.scale_mode == "dual" {
                        for ch_name in selected {
                            if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                                let g = self.channel_meta(ch_name, col).axis_group;
                                if left_group.is_none() {
                                    left_group = Some(g);
                                } else if left_group.as_deref() != Some(g.as_str())
                                    && right_group.is_none()
                                {
                                    right_group = Some(g);
                                }
                            }
                        }
                    }

                    let mut series_json = Vec::new();
                    let mut raw_for_cursors: Vec<(ResolvedChannelMeta, Vec<[f64; 2]>)> = Vec::new();
                    let win_start_idx = self.samples.partition_point(|r| r[0] < t_min);
                    let win_end_idx = self.samples.partition_point(|r| r[0] <= t_max + 1e-6);
                    let ov_stride = (self.samples.len() / 192).max(1);
                    for ch_name in selected {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let meta = self.channel_meta(ch_name, col);
                            let raw: Vec<[f64; 2]> = self
                                .samples
                                .range(win_start_idx..win_end_idx)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some([r[0], y])
                                })
                                .collect();
                            let raw_min =
                                raw.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                            let raw_max =
                                raw.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                            let latest_val = raw.last().map(|p| p[1]);

                            let (plot_pts, y_axis) =
                                if self.scale_mode == "normalized" && !raw.is_empty() {
                                    let mid = (raw_min + raw_max) * 0.5;
                                    let half = ((raw_max - raw_min) * 0.5).max(1e-6);
                                    let norm: Vec<[f64; 2]> = raw
                                        .iter()
                                        .map(|&[t, y]| {
                                            [t, ((y - mid) / half * 85.0).clamp(-100.0, 100.0)]
                                        })
                                        .collect();
                                    (decimate_minmax(&norm, max_buckets), "left")
                                } else {
                                    let axis = if self.scale_mode == "dual"
                                        && left_group.is_some()
                                        && left_group.as_deref() != Some(meta.axis_group.as_str())
                                    {
                                        "right"
                                    } else {
                                        "left"
                                    };
                                    (decimate_minmax(&raw, max_buckets), axis)
                                };

                            let overview_pts: Vec<[f64; 2]> = self
                                .samples
                                .iter()
                                .step_by(ov_stride)
                                .filter_map(|r| {
                                    let y = r.get(1 + col).copied()?;
                                    y.is_finite().then_some([r[0], y])
                                })
                                .collect();

                            let display_lbl = if meta.unit.is_empty() {
                                meta.label.clone()
                            } else {
                                format!("{} ({})", meta.label, meta.unit)
                            };
                            series_json.push(json!({
                                "id": ch_name,
                                "label": display_lbl,
                                "shortLabel": meta.label,
                                "unit": meta.unit,
                                "color": meta.color,
                                "colorIndex": col,
                                "yAxis": y_axis,
                                "style": "line",
                                "dashed": meta.dashed,
                                "latest": latest_val,
                                "rawMin": raw_min.is_finite().then_some(raw_min),
                                "rawMax": raw_max.is_finite().then_some(raw_max),
                                "points": plot_pts,
                                "overview": overview_pts
                            }));
                            raw_for_cursors.push((meta, raw));
                        }
                    }

                    let y_label = if self.scale_mode == "normalized" {
                        "归一化幅值 (%)".to_owned()
                    } else if let Some(lg) = &left_group {
                        self.axis_group_title(lg)
                    } else {
                        "幅值".to_owned()
                    };
                    let y2_label = if self.scale_mode == "dual" {
                        right_group.as_deref().map(|rg| self.axis_group_title(rg))
                    } else {
                        None
                    };

                    cursor_readout =
                        build_cursor_readout(self.cursor_a, self.cursor_b, &raw_for_cursors);

                    json!({
                        "tabId": tab.id,
                        "xLabel": "时间 (s)",
                        "yLabel": y_label,
                        "y2Label": y2_label,
                        "xMin": t_min,
                        "xMax": t_max,
                        "scaleMode": self.scale_mode,
                        "triggerMarker": trigger_marker,
                        "cursorA": self.cursor_a,
                        "cursorB": self.cursor_b,
                        "cursorsEnabled": self.cursor_a.is_some() || self.cursor_b.is_some(),
                        "cursorReadout": cursor_readout,
                        "series": series_json
                    })
                }
                ScopeTabKind::FftSpectrum { channels, .. } => {
                    let selected = if channels.is_empty() {
                        &fallback_visible
                    } else {
                        channels
                    };
                    let rate_hz = self.estimated_rate_hz();
                    let mut series_json = Vec::new();
                    for ch_name in selected.iter().take(4) {
                        if let Some(col) = self.channels.iter().position(|c| c == ch_name) {
                            let meta = self.channel_meta(ch_name, col);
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
                                    "label": format!("{} 频谱", meta.label),
                                    "shortLabel": meta.label,
                                    "unit": meta.unit,
                                    "color": meta.color,
                                    "yAxis": "left",
                                    "style": "line",
                                    "dashed": false,
                                    "points": decimate_minmax(&pts, max_buckets)
                                }));
                            }
                        }
                    }
                    json!({
                        "tabId": tab.id,
                        "xLabel": "频率 (Hz)",
                        "yLabel": "频谱幅值",
                        "series": series_json
                    })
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
                                "shortLabel": s.label,
                                "color": s.color,
                                "yAxis": "left",
                                "style": s.style,
                                "dashed": s.dashed,
                                "points": s.points
                            })
                        })
                        .collect();
                    json!({
                        "tabId": tab.id,
                        "committed": committed,
                        "xLabel": x_label,
                        "yLabel": y_label,
                        "series": series_json
                    })
                }
            }
        } else {
            json!({ "xLabel": "X", "yLabel": "Y", "series": [] })
        };

        let mut stat_rows = Vec::new();
        let mut sparklines = serde_json::Map::new();
        let stat_start_idx = self.samples.partition_point(|r| r[0] < t_min);
        for (col, ch_name) in self.channels.iter().enumerate() {
            let meta = self.channel_meta(ch_name, col);
            let win_pts: Vec<[f64; 2]> = self
                .samples
                .range(stat_start_idx..)
                .filter_map(|r| {
                    let v = r.get(1 + col).copied()?;
                    v.is_finite().then_some([r[0], v])
                })
                .collect();
            if !win_pts.is_empty() {
                let n = win_pts.len() as f64;
                let sum: f64 = win_pts.iter().map(|p| p[1]).sum();
                let mean = sum / n;
                let latest = win_pts.last().map(|p| p[1]).unwrap_or(mean);
                let min = win_pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                let max = win_pts
                    .iter()
                    .map(|p| p[1])
                    .fold(f64::NEG_INFINITY, f64::max);
                let dec = decimate_minmax(&win_pts, 44);
                sparklines.insert(
                    ch_name.clone(),
                    json!({
                        "color": meta.color,
                        "colorIndex": col,
                        "mean": mean,
                        "latest": latest,
                        "min": min,
                        "max": max,
                        "points": dec
                    }),
                );

                if !self.is_hidden_channel(ch_name, col) {
                    let rms = (win_pts.iter().map(|p| p[1] * p[1]).sum::<f64>() / n).sqrt();
                    let title_with_unit = if meta.unit.is_empty() {
                        meta.label
                    } else {
                        format!("{} ({})", meta.label, meta.unit)
                    };
                    stat_rows.push(json!({
                        "id": ch_name,
                        "cells": [
                            title_with_unit,
                            format!("{latest:.4}"),
                            format!("{mean:.4}"),
                            format!("{rms:.4}"),
                            format!("{:.4}", max - min),
                            format!("{max:.4}"),
                            format!("{min:.4}")
                        ]
                    }));
                }
            } else {
                sparklines.insert(
                    ch_name.clone(),
                    json!({
                        "color": meta.color,
                        "colorIndex": col,
                        "points": []
                    }),
                );
            }
        }

        (
            plot_payload,
            chip_items,
            stat_rows,
            Value::Object(sparklines),
            cursor_readout,
            eff_trig_ch,
        )
    }

    pub fn build_scope_frame(&self) -> Value {
        let (plot_payload, chip_items, stat_rows, sparklines, cursor_readout, eff_trig_ch) =
            self.compute_dynamic_frame();

        let rate = self.estimated_rate_hz();
        let tab_items: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                let (kind_str, removable) = match &t.kind {
                    ScopeTabKind::LiveTimeDomain { removable, .. } => ("time", *removable),
                    ScopeTabKind::FftSpectrum { removable, .. } => ("fft", *removable),
                    ScopeTabKind::ResultModel { .. } => ("model", true),
                };
                json!({
                    "id": t.id,
                    "title": t.title,
                    "kind": kind_str,
                    "closable": removable
                })
            })
            .collect();

        let trig_channels: Vec<Value> = self
            .channels
            .iter()
            .enumerate()
            .filter(|(i, c)| !self.is_hidden_channel(c, *i))
            .map(|(i, c)| {
                let meta = self.channel_meta(c, i);
                json!({
                    "value": meta.id,
                    "label": meta.label,
                    "unit": meta.unit
                })
            })
            .collect();

        let cursor_summary = if cursor_readout.is_null() {
            Value::Null
        } else {
            let (head, sub) = format_cursor_banner_texts(&cursor_readout);
            json!({
                "headline": head,
                "details": sub,
                "raw": cursor_readout
            })
        };

        json!({
            "tool": "rtscope",
            "revision": self.ui_revision,
            "profileName": self.profile.as_ref().map(|p| p.name.as_str()).unwrap_or(""),
            "paused": self.paused,
            "singleArmed": self.single_armed,
            "sampleCount": self.samples.len(),
            "estimatedRateHz": rate,
            "activeTab": self.active_tab,
            "tabs": tab_items,
            "windowS": self.window_s,
            "scaleMode": self.scale_mode,
            "trigger": {
                "mode": self.trigger_mode,
                "channel": eff_trig_ch,
                "edge": self.trigger_edge,
                "level": self.trigger_level,
                "options": trig_channels
            },
            "hasCursors": self.cursor_a.is_some() || self.cursor_b.is_some(),
            "cursorSummary": cursor_summary,
            "userCustomizedChannels": self.user_customized_channels,
            "visibleChannels": self.visible_channels,
            "channelChips": chip_items,
            "statsRows": stat_rows,
            "sparklines": sparklines,
            "plot": plot_payload
        })
    }

    pub fn apply_scope_action(&mut self, params: &Value) -> Result<Value, String> {
        let action = params["action"]
            .as_str()
            .or_else(|| params["id"].as_str())
            .unwrap_or("");
        let value = params.get("value").cloned().unwrap_or(Value::Null);

        if action == "viewport_px" || action == "scope.viewport_px" {
            if let Some(px) = value.as_u64().or_else(|| params["px"].as_u64()) {
                self.viewport_px = (px as usize).clamp(240, 4096);
            }
        } else if action == "wheel_zoom" || action == "plot.wheel_dy" {
            if let Some(dy) = value.as_f64().or_else(|| params["dy"].as_f64()) {
                let factor = if dy < 0.0 { 0.8 } else { 1.25 };
                self.window_s = (self.window_s * factor).max(0.02);
                self.ui_revision += 1;
            }
        } else if action == "place_cursor" || action == "scope.place_cursor" {
            let payload = if value.is_object() { &value } else { params };
            let x_opt = payload.get("x").and_then(Value::as_f64).or_else(|| {
                let ratio = payload.get("ratio").and_then(Value::as_f64)?.clamp(0.0, 1.0);
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(self.window_s);
                let lo = (latest_t - self.window_s).max(0.0);
                let hi = latest_t.max(lo + 1e-3);
                Some(lo + ratio * (hi - lo))
            });
            if let Some(x) = x_opt {
                match payload.get("slot").and_then(Value::as_str) {
                    Some("a") => self.cursor_a = Some(x),
                    Some("b") => self.cursor_b = Some(x),
                    _ => {
                        if !self.next_cursor_is_b {
                            self.cursor_a = Some(x);
                            self.next_cursor_is_b = true;
                        } else {
                            self.cursor_b = Some(x);
                            self.next_cursor_is_b = false;
                        }
                    }
                }
                self.ui_revision += 1;
            }
        } else if action == "select_tab" || action == "scope.active_tab" {
            if let Some(tab_id) = value.as_str().or_else(|| params["tabId"].as_str()) {
                self.active_tab = tab_id.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "close_tab" || action == "scope.close_tab" {
            if let Some(tab_id) = value.as_str().or_else(|| params["tabId"].as_str()) {
                self.close_tab(tab_id);
                self.ui_revision += 1;
            }
        } else if action == "toggle_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str()) {
                self.toggle_channel_visibility(ch);
                self.ui_revision += 1;
            }
        } else if let Some(ch) = action.strip_prefix("scope.toggle_channel:") {
            self.toggle_channel_visibility(ch);
            self.ui_revision += 1;
        } else if action == "solo_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str())
                && self.channels.iter().any(|c| c == ch)
            {
                self.user_customized_channels = true;
                self.visible_channels = vec![ch.to_owned()];
                self.trigger_channel = ch.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "reset_channels" || action == "scope.reset_channels" {
            self.user_customized_channels = false;
            self.refresh_default_visible_channels();
            self.ui_revision += 1;
        } else if action == "toggle_pause" || action == "scope.toggle_pause" {
            self.paused = !self.paused;
            if !self.paused
                && self.single_triggered_at.is_some()
                && self.trigger_mode == "single"
            {
                self.trigger_mode = "auto".into();
                self.single_triggered_at = None;
                self.single_armed = false;
            }
            self.ui_revision += 1;
        } else if action == "arm_single" || action == "scope.arm_single" {
            self.trigger_mode = "single".into();
            self.single_armed = true;
            self.single_triggered_at = None;
            self.paused = false;
            if self.trigger_channel.is_empty()
                && let Some(first) = self.visible_channels.first()
            {
                self.trigger_channel = first.clone();
            }
            self.ui_revision += 1;
        } else if action == "clear" || action == "scope.clear" {
            self.samples.clear();
            self.clear_seq = self.clear_seq.wrapping_add(1);
            self.cursor_a = None;
            self.cursor_b = None;
            self.single_triggered_at = None;
            self.ui_revision += 1;
        } else if action == "set_window_s" || action == "scope.window_s" {
            if let Some(w) = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.parse::<f64>().ok()))
                .or_else(|| params["windowS"].as_f64())
            {
                self.window_s = w.max(0.02);
                self.ui_revision += 1;
            }
        } else if action == "set_scale_mode" || action == "scope.scale_mode" {
            if let Some(m) = value.as_str().or_else(|| params["scaleMode"].as_str())
                && matches!(m, "dual" | "normalized" | "single")
            {
                self.scale_mode = m.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_mode" || action == "scope.trigger_mode" {
            if let Some(m) = value.as_str().or_else(|| params["mode"].as_str())
                && matches!(m, "auto" | "normal" | "single")
            {
                self.trigger_mode = m.to_owned();
                if m == "single" {
                    self.single_armed = true;
                    self.single_triggered_at = None;
                    self.paused = false;
                } else {
                    self.single_armed = false;
                    self.single_triggered_at = None;
                }
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_edge" || action == "scope.trigger_edge" {
            if let Some(e) = value.as_str().or_else(|| params["edge"].as_str())
                && matches!(e, "rising" | "falling")
            {
                self.trigger_edge = e.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_channel" || action == "scope.trigger_channel" {
            if let Some(ch) = value.as_str().or_else(|| params["channel"].as_str()) {
                self.trigger_channel = ch.to_owned();
                self.ui_revision += 1;
            }
        } else if action == "set_trigger_level" || action == "scope.trigger_level" {
            if let Some(lvl) = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
                .or_else(|| params["level"].as_f64())
            {
                self.trigger_level = lvl;
                self.ui_revision += 1;
            }
        } else if action == "trigger_auto_level" || action == "scope.trigger_auto_level" {
            let ch = if !self.trigger_channel.is_empty() {
                self.trigger_channel.clone()
            } else {
                self.visible_channels.first().cloned().unwrap_or_default()
            };
            if let Some(col) = self.channels.iter().position(|c| c == &ch) {
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
                let floor_t = (latest_t - self.window_s).max(0.0);
                let vals: Vec<f64> = self
                    .samples
                    .iter()
                    .filter(|r| r[0] >= floor_t)
                    .filter_map(|r| r.get(1 + col).copied().filter(|v| v.is_finite()))
                    .collect();
                if !vals.is_empty() {
                    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
                    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    self.trigger_level = ((lo + hi) * 0.5 * 1000.0).round() / 1000.0;
                    self.ui_revision += 1;
                }
            }
        } else if action == "toggle_cursors" || action == "scope.cursors_toggle" {
            if self.cursor_a.is_some() || self.cursor_b.is_some() {
                self.cursor_a = None;
                self.cursor_b = None;
                self.next_cursor_is_b = false;
            } else {
                let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(self.window_s);
                let lo = (latest_t - self.window_s).max(0.0);
                let span = (latest_t - lo).max(self.window_s * 0.5).max(0.1);
                self.cursor_a = Some(lo + span * 0.28);
                self.cursor_b = Some(lo + span * 0.72);
                self.next_cursor_is_b = false;
            }
            self.ui_revision += 1;
        } else if action == "clear_cursors" || action == "scope.cursors_clear" {
            self.cursor_a = None;
            self.cursor_b = None;
            self.next_cursor_is_b = false;
            self.ui_revision += 1;
        } else if action == "export_csv" || action == "scope.export_csv" {
            let p = value.as_str().or_else(|| params["path"].as_str());
            let exported = self.export_csv(p)?;
            return Ok(json!({
                "exportedPath": exported.display().to_string(),
                "frame": self.build_scope_frame()
            }));
        }

        Ok(self.build_scope_frame())
    }

    fn toggle_channel_visibility(&mut self, ch: &str) {
        if !self.user_customized_channels && self.visible_channels.is_empty() {
            self.refresh_default_visible_channels();
        }
        self.user_customized_channels = true;
        if let Some(pos) = self.visible_channels.iter().position(|c| c == ch) {
            if self.visible_channels.len() > 1 {
                self.visible_channels.remove(pos);
            }
        } else if self.channels.iter().any(|c| c == ch) {
            self.visible_channels.push(ch.to_owned());
        } else {
            // Dynamically register channel if toggled from PDO list before first sample arrives!
            self.channels.push(ch.to_owned());
            self.visible_channels.push(ch.to_owned());
        }
        if (self.trigger_channel.is_empty()
            || !self.visible_channels.contains(&self.trigger_channel))
            && let Some(first) = self.visible_channels.first()
        {
            self.trigger_channel = first.clone();
        }
    }

    fn close_tab(&mut self, tab_id: &str) {
        self.tabs.retain(|t| {
            t.id != tab_id
                || matches!(
                    t.kind,
                    ScopeTabKind::LiveTimeDomain {
                        removable: false,
                        ..
                    } | ScopeTabKind::FftSpectrum {
                        removable: false,
                        ..
                    }
                )
        });
        if !self.tabs.iter().any(|t| t.id == self.active_tab) {
            self.active_tab = self
                .tabs
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "main".into());
        }
    }
}

fn format_compact_num(v: f64) -> String {
    let a = v.abs();
    if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

fn format_cursor_banner_texts(readout: &Value) -> (String, String) {
    let xa = readout["xA"]
        .as_f64()
        .map(|v| format!("A: {v:.4}s"))
        .unwrap_or_default();
    let xb = readout["xB"]
        .as_f64()
        .map(|v| format!("B: {v:.4}s"))
        .unwrap_or_default();
    let dt = readout["dx"]
        .as_f64()
        .map(|d| {
            let f_txt = readout["freqHz"]
                .as_f64()
                .map(|f| format!(" ({f:.2} Hz)"))
                .unwrap_or_default();
            format!("Δt: {d:+.4}s{f_txt}")
        })
        .unwrap_or_default();
    let head = [xa, xb, dt]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("   ");

    let mut parts = Vec::new();
    if let Some(deltas) = readout["deltas"].as_array() {
        for d in deltas {
            let lbl = d["label"].as_str().unwrap_or("");
            let unit = d["unit"].as_str().unwrap_or("");
            if let Some(dy) = d["dy"].as_f64() {
                parts.push(format!("{lbl}: Δ={dy:+.3}{unit}"));
            } else if let Some(ya) = d["yA"].as_f64() {
                parts.push(format!("{lbl}: {ya:.3}{unit}"));
            }
        }
    }
    (head, parts.join("   ·   "))
}

fn interpolate_at_x(points: &[[f64; 2]], x: f64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    if x <= points[0][0] {
        return Some(points[0][1]);
    }
    let last = points[points.len() - 1];
    if x >= last[0] {
        return Some(last[1]);
    }
    let idx = points.partition_point(|p| p[0] < x);
    if idx == 0 {
        return Some(points[0][1]);
    }
    let p0 = points[idx - 1];
    let p1 = points[idx.min(points.len() - 1)];
    let span = (p1[0] - p0[0]).abs();
    if span < 1e-12 {
        Some(p1[1])
    } else {
        let t = ((x - p0[0]) / (p1[0] - p0[0])).clamp(0.0, 1.0);
        Some(p0[1] + t * (p1[1] - p0[1]))
    }
}

fn build_cursor_readout(
    cursor_a: Option<f64>,
    cursor_b: Option<f64>,
    series: &[(ResolvedChannelMeta, Vec<[f64; 2]>)],
) -> Value {
    if cursor_a.is_none() && cursor_b.is_none() {
        return Value::Null;
    }
    let dx = match (cursor_a, cursor_b) {
        (Some(a), Some(b)) => Some(b - a),
        _ => None,
    };
    let freq_hz = dx.and_then(|d| (d.abs() > 1e-9).then_some(1.0 / d.abs()));

    let mut deltas = Vec::new();
    for (meta, pts) in series {
        let ya = cursor_a.and_then(|a| interpolate_at_x(pts, a));
        let yb = cursor_b.and_then(|b| interpolate_at_x(pts, b));
        let dy = match (ya, yb) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        };
        deltas.push(json!({
            "id": meta.id,
            "label": meta.label,
            "unit": meta.unit,
            "color": meta.color,
            "yA": ya,
            "yB": yb,
            "dy": dy
        }));
    }
    json!({
        "xA": cursor_a,
        "xB": cursor_b,
        "dx": dx,
        "freqHz": freq_hz,
        "deltas": deltas
    })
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
            "protocolVersion": 5,
            "profileName": state.profile.as_ref().map(|p| p.name.as_str()),
            "samples": state.samples.len(),
            "channels": state.channels
        })),
        "scope.frame" | "scope.state" => Ok(state.build_scope_frame()),
        "scope.action" => state.apply_scope_action(params),
        "scope.load_profile" => match params["path"].as_str() {
            Some(p) => state
                .load_profile_from_path(Path::new(p))
                .map(|()| state.build_scope_frame()),
            None => Err("缺少 path 参数".into()),
        },
        "scope.apply_profile" => state
            .apply_profile_value(&params["profile"])
            .map(|()| state.build_scope_frame()),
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
        "scope.ingest_batch" => {
            let chs: Vec<String> = params["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(rows) = params["rows"].as_array() {
                let mut vals_buf = Vec::with_capacity(chs.len());
                for r in rows {
                    if let Some(arr) = r.as_array()
                        && let Some(t) = arr.first().and_then(Value::as_f64)
                    {
                        vals_buf.clear();
                        for v in arr.iter().skip(1) {
                            vals_buf.push(v.as_f64().unwrap_or(f64::NAN));
                        }
                        state.ingest(t, &chs, &vals_buf);
                    }
                }
            }
            Ok(json!({"ok": true, "seq": state.sample_seq}))
        }
        "scope.poll_samples" => {
            let since = params["sinceSeq"].as_u64().unwrap_or(0);
            let max_rows = params["maxRows"].as_u64().unwrap_or(8192) as usize;
            let include_meta = params["includeMeta"].as_bool().unwrap_or(true);
            let available = state.samples.len();
            let delta = (state.sample_seq.saturating_sub(since)) as usize;
            let take_n = delta.min(available).min(max_rows);
            let start_idx = available.saturating_sub(take_n);
            let rows: Vec<&Vec<f64>> = state.samples.range(start_idx..).collect();

            if include_meta {
                let mut ch_defs = Vec::new();
                for (idx, ch_name) in state.channels.iter().enumerate() {
                    let meta = state.channel_meta(ch_name, idx);
                    ch_defs.push(json!({
                        "id": meta.id,
                        "label": meta.label,
                        "group": meta.group,
                        "unit": meta.unit,
                        "color": meta.color,
                        "colorIndex": idx,
                        "axisGroup": meta.axis_group,
                        "dashed": meta.dashed,
                        "hidden": state.is_hidden_channel(ch_name, idx)
                    }));
                }
                let axis_groups = state
                    .profile
                    .as_ref()
                    .map(|p| json!(p.axis_groups))
                    .unwrap_or_else(|| json!({}));
                Ok(json!({
                    "seq": state.sample_seq,
                    "clearSeq": state.clear_seq,
                    "uiRevision": state.ui_revision,
                    "channels": state.channels,
                    "channelDefs": ch_defs,
                    "axisGroups": axis_groups,
                    "defaultVisible": state.visible_channels,
                    "defaultWindowS": state.window_s,
                    "defaultScaleMode": state.scale_mode,
                    "rows": rows
                }))
            } else {
                Ok(json!({
                    "seq": state.sample_seq,
                    "clearSeq": state.clear_seq,
                    "uiRevision": state.ui_revision,
                    "channels": state.channels,
                    "rows": rows
                }))
            }
        }
        "scope.open_tab" | "scope.open_live_tab" => {
            let tab_id = params["tabId"].as_str().unwrap_or("live-cal").to_owned();
            let title_opt = params["title"].as_str().map(str::to_owned);
            let chs_opt: Option<Vec<String>> = params["channels"].as_array().map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
            state.open_tab(tab_id, title_opt, chs_opt);
            Ok(state.build_scope_frame())
        }
        "scope.open_model" => {
            let model_id = params["modelId"].as_str().unwrap_or("");
            let tab_id = params["tabId"].as_str();
            let committed = params["committed"].as_bool().unwrap_or(false);
            let mut pvals = BTreeMap::new();
            if let Some(obj) = params["params"]
                .as_object()
                .or_else(|| params["sdoValues"].as_object())
            {
                for (k, v) in obj {
                    if let Some(f) = v.as_f64() {
                        pvals.insert(k.clone(), f);
                    }
                }
            }
            let scatter: Vec<[f64; 2]> = params["measuredScatter"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|pt| {
                            let pair = pt.as_array()?;
                            Some([pair.first()?.as_f64()?, pair.get(1)?.as_f64()?])
                        })
                        .collect()
                })
                .unwrap_or_default();
            state
                .open_model(model_id, tab_id, committed, &pvals, &scatter)
                .map(|()| state.build_scope_frame())
        }
        _ => Err(format!("未知 rtscope RPC 方法: {method}")),
    };

    match result {
        Ok(val) => json!({"jsonrpc": "2.0", "id": id, "result": val}),
        Err(err) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}})
        }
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
        json!({"tool": "rtscope", "ready": true, "port": actual_port})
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
        if let Ok(s) = serde_json::to_string(&resp)
            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_yita_scope_profile(state: &mut RtscopeDaemonState) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let path = root.join("projects/YITA_100P/YITA_100P.rtscope.json");
        state
            .load_profile_from_path(&path)
            .expect("load YITA_100P.rtscope.json");
    }

    #[test]
    fn evaluates_rtscope_profile_models_via_safe_math_expr_and_emits_pure_frame() {
        let mut state = RtscopeDaemonState::new(5000, 2.0);
        load_yita_scope_profile(&mut state);

        for i in 0..2000 {
            let t = (i as f64) * 0.001;
            state.ingest(
                t,
                &["output_speed_rad_s".into(), "iq_a".into()],
                &[(t * 4.0).sin() * 5.0, (t * 4.0).sin() * 0.3],
            );
        }
        state.open_tab("live-friction_id".into(), None, None);
        assert_eq!(state.active_tab, "live-friction_id");

        let mut params = BTreeMap::new();
        params.insert("cal.friction_coulomb_pos_a".into(), 0.22);
        params.insert("cal.friction_coulomb_neg_a".into(), -0.20);
        params.insert("cal.friction_viscous_a_per_rad_s".into(), 0.03);
        let scatter = vec![[-6.0, -0.39], [-2.0, -0.27], [2.0, 0.29], [6.0, 0.41]];
        state
            .open_model("model-friction_id", None, true, &params, &scatter)
            .expect("evaluate friction expr model");

        let frame = state.build_scope_frame();
        assert_eq!(frame["tool"], "rtscope");
        assert_eq!(frame["plot"]["tabId"], "model-friction_id");
        let series = frame["plot"]["series"].as_array().unwrap();
        assert_eq!(series.len(), 2);
        assert_eq!(series[0]["style"], "scatter");
        assert_eq!(series[1]["style"], "line");
    }

    #[test]
    fn dual_axis_and_profile_default_visibility_prevent_dc_offset_squashing() {
        let mut state = RtscopeDaemonState::new(4000, 2.0);
        load_yita_scope_profile(&mut state);

        for i in 0..400 {
            let t = (i as f64) * 0.005;
            state.ingest(
                t,
                &[
                    "bus_voltage_v".into(),
                    "inverter_temp_c".into(),
                    "iq_a".into(),
                    "rx_iq_a".into(),
                    "output_speed_rad_s".into(),
                    "statusword".into(),
                ],
                &[
                    48.0,
                    34.2,
                    (t * 6.0).sin() * 0.25,
                    0.25,
                    (t * 6.0).sin() * 5.0,
                    567.0,
                ],
            );
        }

        let frame = state.build_scope_frame();
        let plot = &frame["plot"];
        let series = plot["series"].as_array().unwrap();
        assert_eq!(series.len(), 3);
        assert_eq!(series[0]["id"], "output_speed_rad_s");
        assert_eq!(series[0]["yAxis"], "left");
        assert_eq!(series[1]["id"], "iq_a");
        assert_eq!(series[1]["yAxis"], "right");
        assert_eq!(series[2]["id"], "rx_iq_a");
        assert_eq!(series[2]["yAxis"], "right");
        assert_eq!(plot["yLabel"], "速度 (rad/s)");
        assert_eq!(plot["y2Label"], "电流 (A)");

        let frame2 = state
            .apply_scope_action(&json!({"action": "toggle_channel", "channel": "bus_voltage_v"}))
            .unwrap();
        assert_eq!(frame2["plot"]["series"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn single_shot_trigger_and_dual_cursors_compute_exact_deltas() {
        let mut state = RtscopeDaemonState::new(4000, 1.0);
        load_yita_scope_profile(&mut state);
        state.window_s = 1.0;
        state.trigger_channel = "iq_a".into();
        state.trigger_level = 0.5;
        let _ = state
            .apply_scope_action(&json!({"action": "arm_single"}))
            .unwrap();
        assert!(state.single_armed);
        assert!(!state.paused);

        for i in 0..300 {
            let t = (i as f64) * 0.01;
            let iq = if t < 0.50 { 0.0 } else { 1.2 };
            state.ingest(t, &["iq_a".into()], &[iq]);
        }
        assert!(state.paused);
        assert!(!state.single_armed);
        assert!(state.single_triggered_at.is_some());

        let _ = state
            .apply_scope_action(&json!({"action": "place_cursor", "x": 0.40, "slot": "a"}))
            .unwrap();
        let frame = state
            .apply_scope_action(&json!({"action": "place_cursor", "x": 0.65, "slot": "b"}))
            .unwrap();
        let readout = &frame["plot"]["cursorReadout"];
        let dx = readout["dx"].as_f64().unwrap();
        let freq = readout["freqHz"].as_f64().unwrap();
        let dy = readout["deltas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == "iq_a")
            .and_then(|d| d["dy"].as_f64())
            .unwrap();
        assert!((dx - 0.25).abs() < 1e-6);
        assert!((freq - 4.0).abs() < 1e-6);
        assert!((dy - 1.2).abs() < 1e-6);
    }
}
