mod actions;
mod engine;
mod export;
mod profile;
pub use profile::*;
mod cursors;
mod frame;
mod ring;
mod samples;
mod tabs;
use cursors::*;
pub use engine::{ScopeEngine, ScopeSampleDelta, daemon_shm_file, run_shm_daemon};
pub use ring::SampleRing;
#[cfg(test)]
mod tests;

use crate::analysis::expr::Expr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const PALETTE: [&str; 8] = [
    "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#8B5CF6", "#EC4899", "#14B8A6", "#6366F1",
];

pub struct RtscopeDaemonState {
    pub ui_revision: u64,
    pub sample_seq: u64,
    pub clear_seq: u64,
    pub profile: Option<ScopeProfile>,
    pub profile_path: Option<PathBuf>,
    pub max_points: usize,
    pub window_s: f64,
    pub fft_points: usize,
    pub viewport_px: usize,
    pub paused: bool,
    pub scale_mode: String,
    pub cursor_a: Option<f64>,
    pub cursor_b: Option<f64>,
    pub next_cursor_is_b: bool,
    pub trigger_mode: String,
    pub trigger_edge: String,
    pub trigger_channel: String,
    pub trigger_level: f64,
    pub single_armed: bool,
    pub single_triggered_at: Option<f64>,
    pub channels: Vec<String>,
    pub visible_channels: Vec<String>,
    pub channel_version: u64,
    pub ingest_channels: Vec<String>,
    pub(super) channel_index: std::collections::HashMap<String, usize>,
    pub(super) cached_ingest_version: u64,
    pub(super) cached_ingest_cols: Vec<usize>,
    pub channel_units: BTreeMap<String, String>,
    pub stream_channel_meta: BTreeMap<String, rt_shared::contracts::SampleChannelMeta>,
    pub ingest_seq: u64,
    pub user_customized_channels: bool,
    pub samples: SampleRing,
    pub shm_writer: Option<rt_shared::shm::ShmSampleRingWriter>,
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
    fn default_tabs() -> Vec<ScopeTab> {
        vec![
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
        ]
    }
    pub fn new(max_points: usize, window_s: f64) -> Self {
        Self {
            ui_revision: 1,
            sample_seq: 0,
            clear_seq: 0,
            profile: None,
            profile_path: None,
            max_points: max_points.max(1000),
            window_s: window_s.max(0.02),
            fft_points: 2048,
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
            channel_version: 0,
            ingest_channels: Vec::new(),
            channel_index: std::collections::HashMap::new(),
            cached_ingest_version: 0,
            cached_ingest_cols: Vec::new(),
            channel_units: BTreeMap::new(),
            stream_channel_meta: BTreeMap::new(),
            ingest_seq: 0,
            user_customized_channels: false,
            samples: SampleRing::new(max_points.max(1000)),
            shm_writer: None,
            tabs: Self::default_tabs(),
            active_tab: "main".into(),
            last_export_path: None,
        }
    }

    pub(super) fn should_skip_background_path(&self, path: &Path) -> bool {
        if let Some(current) = &self.profile_path {
            let norm = |p: &Path| {
                let resolved = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                let raw = resolved.display().to_string();
                let trimmed = raw
                    .trim_start_matches(r"\\?\")
                    .trim_end_matches(['\\', '/']);
                #[cfg(windows)]
                {
                    trimmed.replace('/', "\\").to_ascii_lowercase()
                }
                #[cfg(not(windows))]
                {
                    trimmed.to_owned()
                }
            };
            if norm(current) != norm(path) {
                return true;
            }
        }
        !self.samples.is_empty()
    }

    pub(super) fn should_skip_background_value(&self, raw: &Value) -> bool {
        let Some(current) = &self.profile else {
            return false;
        };
        raw["name"].as_str().unwrap_or_default() != current.name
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

        if self
            .profile
            .as_ref()
            .is_some_and(|previous| previous.name != prof.name)
        {
            self.reset_capture();
            self.channels.clear();
            self.channel_index.clear();
            self.cached_ingest_cols.clear();
            self.cached_ingest_version = 0;
            self.tabs = Self::default_tabs();
            self.active_tab = "main".into();
            self.paused = false;
            self.single_armed = false;
            self.trigger_mode = "auto".into();
            self.trigger_channel.clear();
            self.trigger_edge = "rising".into();
            self.trigger_level = 0.;
            self.profile_path = None;
            self.last_export_path = None;
        } else if self.profile.is_none() && self.samples.is_empty() {
            self.channels.clear();
            self.channel_index.clear();
            self.cached_ingest_cols.clear();
            self.cached_ingest_version = 0;
        }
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
        if self.channels.is_empty() || self.samples.is_empty() {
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
        self.sync_shm_channels();
        Ok(())
    }

    pub fn channel_meta(&self, id: &str, fallback_idx: usize) -> ResolvedChannelMeta {
        if let Some(prof) = &self.profile
            && let Some(found) = prof.channels.iter().find(|c| c.id == id)
        {
            let dashed = found.dashed.unwrap_or_else(|| {
                rt_shared::contracts::is_default_dashed_channel(
                    &found.id,
                    found.group.as_deref(),
                    Some(&found.label),
                )
            });
            return ResolvedChannelMeta {
                id: found.id.clone(),
                label: found.label.clone(),
                group: found.group.clone().unwrap_or_else(|| "通道".to_owned()),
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
                dashed,
                hidden: found.hidden,
            };
        }
        if let Some(meta) = self.stream_channel_meta.get(id) {
            let label = meta
                .label
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(id)
                .to_owned();
            let group = meta
                .group
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("通道")
                .to_owned();
            let unit = if !meta.unit.is_empty() {
                meta.unit.clone()
            } else {
                self.channel_units.get(id).cloned().unwrap_or_default()
            };
            let color = meta
                .color
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(PALETTE[fallback_idx % PALETTE.len()])
                .to_owned();
            let axis_group = meta
                .axis_group
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("generic")
                .to_owned();
            let dashed = meta.dashed.unwrap_or_else(|| {
                rt_shared::contracts::is_default_dashed_channel(
                    id,
                    Some(group.as_str()),
                    Some(label.as_str()),
                )
            });
            return ResolvedChannelMeta {
                id: id.to_owned(),
                label,
                group,
                unit,
                color,
                axis_group,
                default_visible: false,
                dashed,
                hidden: false,
            };
        }
        ResolvedChannelMeta {
            id: id.to_owned(),
            label: id.to_owned(),
            group: "通道".to_owned(),
            unit: self.channel_units.get(id).cloned().unwrap_or_default(),
            color: PALETTE[fallback_idx % PALETTE.len()].to_owned(),
            axis_group: "generic".to_owned(),
            default_visible: false,
            dashed: rt_shared::contracts::is_default_dashed_channel(id, None, None),
            hidden: false,
        }
    }

    pub fn axis_group_title(&self, group: &str) -> String {
        if let Some(prof) = &self.profile
            && let Some(g) = prof.axis_groups.get(group)
        {
            return g.title.clone();
        }
        match group {
            "position" => "位置".to_owned(),
            "velocity" => "速度".to_owned(),
            "torque" => "力矩".to_owned(),
            "state" => "状态".to_owned(),
            _ => "幅值".to_owned(),
        }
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
        if (self.trigger_channel.is_empty()
            || !self.channels.iter().any(|c| c == &self.trigger_channel))
            && let Some(first) = self.visible_channels.first()
        {
            self.trigger_channel = first.clone();
        }
    }
}
mod decimation;
pub use decimation::decimate_minmax;
