mod profile;
pub use profile::*;
mod cursors;
mod frame;
mod samples;
mod tabs;
use cursors::*;
mod rpc;
pub use rpc::{daemon_discovery_file, handle_rpc_request, run_daemon};
#[cfg(test)]
mod tests;

use crate::expr::Expr;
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
    pub user_customized_channels: bool,
    pub samples: VecDeque<Vec<f64>>,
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
}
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
