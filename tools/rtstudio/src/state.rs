use crate::{
    cli_client::{SharedOrchestrator, ToolPathsConfig},
    data_bind::DataContext,
    workbench::{build_dock_layout_from_json, load_workbench, sibling_rtstudio_for_project},
};
use nsh_base::{
    ToastManager, ToastOptions, ToastStackState, ToastTransitionStatus,
    dock::{
        DockArea, DockAreaApi, DockAreaLayout, DockAreaState, DockNode, DockPlacement, PanelId,
        PanelKeys,
    },
};
use nsh_core::{
    element::{blocking, desktop, pick_paths},
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
    time::now as nsh_now,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_CLIENT_SCOPE_ROWS: usize = 200_000;

#[derive(Clone, Debug, Default)]
pub struct ScopeSampleBuffer {
    pub channels: Vec<String>,
    pub channel_defs: Vec<Value>,
    pub default_visible: Vec<String>,
    pub axis_groups: Value,
    pub seq: u64,
    pub clear_seq: u64,
    /// Each row has `[t_s, ch_0, ch_1, ...]`.
    pub rows: VecDeque<Vec<f64>>,
}

impl ScopeSampleBuffer {
    pub fn ingest_delta(&mut self, delta: &Value) -> bool {
        let mut changed = false;
        let incoming_clear = delta["clearSeq"].as_u64().unwrap_or(self.clear_seq);
        let reset = delta["reset"].as_bool() == Some(true) || incoming_clear != self.clear_seq;

        if let Some(chs) = delta["channels"].as_array() {
            let next_chs: Vec<String> = chs
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            if next_chs != self.channels {
                self.channels = next_chs;
                self.rows.clear();
                changed = true;
            }
        }
        if let Some(defs) = delta["channelDefs"].as_array() {
            self.channel_defs = defs.clone();
            changed = true;
        }
        if let Some(dv) = delta["defaultVisible"].as_array() {
            self.default_visible = dv
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            changed = true;
        }
        if !delta["axisGroups"].is_null() {
            self.axis_groups = delta["axisGroups"].clone();
            changed = true;
        }

        if reset {
            self.rows.clear();
            self.clear_seq = incoming_clear;
            changed = true;
        }

        if let Some(new_rows) = delta["rows"].as_array()
            && !new_rows.is_empty()
        {
            let expected_len = self.channels.len() + 1;
            for r in new_rows {
                if let Some(arr) = r.as_array() {
                    let mut vec = Vec::with_capacity(expected_len.max(arr.len()));
                    for x in arr {
                        vec.push(x.as_f64().unwrap_or(f64::NAN));
                    }
                    if vec.len() < expected_len {
                        vec.resize(expected_len, f64::NAN);
                    }
                    if let Some(prev) = self.rows.back()
                        && prev.first().copied().unwrap_or(0.0) > vec.first().copied().unwrap_or(0.0) + 0.5
                    {
                        // Time reset (e.g. reconnect)
                        self.rows.clear();
                    }
                    self.rows.push_back(vec);
                }
            }
            while self.rows.len() > MAX_CLIENT_SCOPE_ROWS {
                self.rows.pop_front();
            }
            changed = true;
        }

        if let Some(s) = delta["seq"].as_u64() {
            self.seq = s;
        }
        changed
    }

    /// Wall-time-anchored bucket average + latest lookup over `self.rows` (zero frame-to-frame subsampling aliasing!).
    pub fn latest_and_sparkline(
        &self,
        channel_id: &str,
        window_s: f64,
        max_pts: usize,
    ) -> Option<(f64, Vec<[f64; 2]>)> {
        let col = self.channels.iter().position(|c| c == channel_id)? + 1;
        let len = self.rows.len();
        if len == 0 {
            return None;
        }
        let last_row = self.rows.back()?;
        let latest_t = *last_row.first()?;
        let latest_val = last_row.get(col).copied().unwrap_or(f64::NAN);
        let win = window_s.max(0.2);
        let lo_t = latest_t - win;
        let start_idx = self
            .rows
            .partition_point(|r| r.first().copied().unwrap_or(0.0) < lo_t)
            .min(len);
        let span = len.saturating_sub(start_idx);
        let cap = max_pts.max(16);
        let mut pts = Vec::with_capacity(cap + 2);
        if span <= cap {
            for i in start_idx..len {
                let r = &self.rows[i];
                let t = r[0];
                let y = r.get(col).copied().unwrap_or(f64::NAN);
                if t.is_finite() && y.is_finite() {
                    pts.push([t, y]);
                }
            }
        } else {
            // Anchor buckets to fixed wall-time intervals `bin_dt` so historical buckets NEVER shift or alias as new samples arrive!
            let bin_dt = (win / cap as f64).max(1e-4);
            let mut cur_bin: Option<i64> = None;
            let mut sum_t = 0.0_f64;
            let mut sum_y = 0.0_f64;
            let mut cnt = 0u32;
            for i in start_idx..len {
                let r = &self.rows[i];
                let t = r[0];
                let y = r.get(col).copied().unwrap_or(f64::NAN);
                if !t.is_finite() || !y.is_finite() {
                    continue;
                }
                let b_id = (t / bin_dt).floor() as i64;
                if cur_bin != Some(b_id) {
                    if cnt > 0 {
                        let inv = 1.0 / f64::from(cnt);
                        pts.push([sum_t * inv, sum_y * inv]);
                    }
                    cur_bin = Some(b_id);
                    sum_t = t;
                    sum_y = y;
                    cnt = 1;
                } else {
                    sum_t += t;
                    sum_y += y;
                    cnt += 1;
                }
            }
            if cnt > 0 {
                let inv = 1.0 / f64::from(cnt);
                pts.push([sum_t * inv, sum_y * inv]);
            }
        }
        Some((latest_val, pts))
    }
}

pub fn collect_layout_panels(layout: &DockAreaLayout) -> Vec<String> {
    let mut out = Vec::new();
    collect_node_panels(&layout.center, &mut out);
    if let Some(r) = layout.left.as_ref().filter(|r| r.open != Some(false)) {
        collect_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.right.as_ref().filter(|r| r.open != Some(false)) {
        collect_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.bottom.as_ref().filter(|r| r.open != Some(false)) {
        collect_node_panels(&r.layout, &mut out);
    }
    out
}

fn collect_node_panels(node: &DockNode, out: &mut Vec<String>) {
    match node {
        DockNode::Tabs { panels, .. } => {
            for p in panels {
                let s = p.as_str().to_owned();
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        DockNode::Split { children, .. } => {
            for c in children {
                collect_node_panels(c, out);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToastItem {
    pub id: u64,
    pub key: Option<String>,
    pub tone: String,
    pub title: String,
    pub detail: String,
    pub progress: Option<f32>,
    pub created_at: Instant,
}

impl ToastItem {
    pub fn age_label(&self) -> String {
        let secs = self.created_at.elapsed().as_secs();
        if secs < 5 {
            "刚刚".into()
        } else if secs < 60 {
            format!("{secs} 秒前")
        } else if secs < 3600 {
            format!("{} 分钟前", secs / 60)
        } else {
            format!("{} 小时前", secs / 3600)
        }
    }
}

pub fn layout_has_panel(layout: &DockAreaLayout, target: &str) -> bool {
    node_has_panel(&layout.center, target)
        || layout
            .left
            .as_ref()
            .is_some_and(|r| r.open != Some(false) && node_has_panel(&r.layout, target))
        || layout
            .right
            .as_ref()
            .is_some_and(|r| r.open != Some(false) && node_has_panel(&r.layout, target))
        || layout
            .bottom
            .as_ref()
            .is_some_and(|r| r.open != Some(false) && node_has_panel(&r.layout, target))
}

fn node_has_panel(node: &DockNode, target: &str) -> bool {
    match node {
        DockNode::Tabs { panels, .. } => panels.iter().any(|p| p.as_str() == target),
        DockNode::Split { children, .. } => children.iter().any(|c| node_has_panel(c, target)),
    }
}

pub fn initial_workspace_states(
    wb_doc: &Value,
    requested_mode: Option<&str>,
    requested_preset: Option<&str>,
    requested_panel: Option<&str>,
) -> (
    String,
    BTreeMap<String, String>,
    BTreeMap<String, DockAreaLayout>,
) {
    let workspaces = wb_doc["workspaces"].as_array().cloned().unwrap_or_default();
    let mut active_ws = workspaces
        .first()
        .and_then(|w| w["id"].as_str())
        .unwrap_or("configure")
        .to_owned();

    if let Some(req) = requested_mode {
        let mapped = if req == "scope" { "operate" } else { req };
        if workspaces.iter().any(|w| w["id"].as_str() == Some(mapped)) {
            active_ws = mapped.to_owned();
        }
    }

    let persisted_raw = ToolPathsConfig::load_dock_layouts();
    let mut active_pages = BTreeMap::new();
    let mut dock_layouts = BTreeMap::new();

    for ws in &workspaces {
        let ws_id = ws["id"].as_str().unwrap_or("").to_owned();
        if ws_id.is_empty() {
            continue;
        }
        match ws["kind"].as_str().unwrap_or("sidebar_pages") {
            "sidebar_pages" => {
                let mut def_page = ws["defaultPage"]
                    .as_str()
                    .or_else(|| {
                        ws["pages"]
                            .as_array()
                            .and_then(|a| a.first())
                            .and_then(|p| p["id"].as_str())
                    })
                    .unwrap_or("overview")
                    .to_owned();
                if let Some(req_p) = requested_panel {
                    let clean_p = req_p.strip_prefix("cfg::").unwrap_or(req_p);
                    if ws["pages"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|p| p["id"].as_str() == Some(clean_p)))
                    {
                        def_page = clean_p.to_owned();
                    }
                }
                active_pages.insert(ws_id, def_page);
            }
            "dock_area" => {
                let default_preset_id = ws["defaultPreset"].as_str().unwrap_or("standard");
                let chosen_preset_id = if active_ws == ws_id {
                    requested_preset.unwrap_or(default_preset_id)
                } else {
                    default_preset_id
                };

                let from_preset = find_dock_preset_layout(ws, chosen_preset_id)
                    .or_else(|| find_dock_preset_layout(ws, default_preset_id))
                    .unwrap_or_else(|| default_fallback_dock_layout(ws));

                let mut layout = if requested_preset.is_some() && active_ws == ws_id {
                    from_preset.clone()
                } else {
                    persisted_raw
                        .get(&ws_id)
                        .cloned()
                        .and_then(|v| serde_json::from_value::<DockAreaState>(v).ok())
                        .map(|st| DockAreaLayout::from_state(&st, &mut PanelKeys).normalized())
                        .filter(|l| {
                            ws["panels"].as_array().is_some_and(|arr| {
                                arr.iter()
                                    .filter_map(|p| p["id"].as_str())
                                    .any(|pid| layout_has_panel(l, pid))
                            })
                        })
                        .unwrap_or_else(|| from_preset.clone())
                };
                if layout_has_panel(&from_preset, "op::midi")
                    && !layout_has_panel(&layout, "op::midi")
                {
                    fn insert_midi_tab(node: &mut DockNode) -> bool {
                        match node {
                            DockNode::Tabs { panels, .. } => {
                                let pos = panels
                                    .iter()
                                    .position(|p| p.as_str() == "op::sdo")
                                    .map(|i| i + 1)
                                    .unwrap_or(panels.len());
                                panels.insert(pos, PanelId::new("op::midi"));
                                true
                            }
                            DockNode::Split { children, .. } => {
                                children.iter_mut().rev().any(insert_midi_tab)
                            }
                        }
                    }
                    let _ = insert_midi_tab(&mut layout.center);
                }
                dock_layouts.insert(ws_id, layout);
            }
            _ => {}
        }
    }

    (active_ws, active_pages, dock_layouts)
}

pub fn find_dock_preset_layout(ws_spec: &Value, preset_id: &str) -> Option<DockAreaLayout> {
    let presets = ws_spec["presets"].as_array()?;
    let found = presets
        .iter()
        .find(|p| p["id"].as_str() == Some(preset_id))?;
    Some(build_dock_layout_from_json(&found["layout"]))
}

fn default_fallback_dock_layout(ws_spec: &Value) -> DockAreaLayout {
    let mut tabs = nsh_base::dock::DockLayout::tabs();
    if let Some(panels) = ws_spec["panels"].as_array() {
        for p in panels.iter().filter_map(|x| x["id"].as_str()) {
            tabs = tabs.panel(p.to_owned());
        }
    }
    DockAreaLayout::new(tabs).normalized()
}

pub fn persist_dock_layouts(layouts: &BTreeMap<String, DockAreaLayout>) {
    let mut map = serde_json::Map::new();
    for (ws_id, layout) in layouts {
        if let Ok(val) = serde_json::to_value(layout.to_state(&PanelKeys)) {
            map.insert(ws_id.clone(), val);
        }
    }
    ToolPathsConfig::save_dock_layouts(&Value::Object(map));
}

#[derive(Clone)]
pub struct StudioCtx {
    pub orch: SharedOrchestrator,
    pub booting: Signal<bool>,

    // Declarative `.rtstudio.json` workbench document & dynamic UI states
    pub workbench: Signal<Value>,
    pub workbench_path: Signal<Option<PathBuf>>,
    pub active_workspace: Signal<String>,
    pub active_pages: Signal<BTreeMap<String, String>>,
    pub ui_state: Signal<Value>,
    pub appearance_pref: Signal<Appearance>,

    // Pure domain states from backend services
    pub code_state: Signal<Value>,
    pub link_full: Signal<Value>,
    pub link_fast: Signal<Value>,
    pub scope_frame: Signal<Value>,
    pub scope_buf: Rc<RefCell<ScopeSampleBuffer>>,
    pub scope_gen: Signal<u64>,
    pub scope_toggle_req: Signal<Option<(u64, String)>>,
    pub active_scope_channels: Signal<Vec<String>>,

    // Generic table filter states & background job indicator
    pub active_job: Signal<Option<String>>,
    pub pdo_group: Signal<String>,
    pub pdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_layer: Signal<String>,
    pub sdo_group: Signal<String>,
    pub sdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_search: Signal<String>,
    pub sdo_writable_only: Signal<bool>,
    pub table_search: Signal<String>,
    pub show_exit_modal: Signal<bool>,
    pub show_tools_modal: Signal<bool>,
    pub show_status_modal: Signal<bool>,

    // Controlled `DockArea` layouts keyed by workspace id
    pub dock_layouts: Signal<BTreeMap<String, DockAreaLayout>>,
    pub dock_ref: ComponentRef<DockArea>,

    // NSH Gallery Toasts (`nsh_base::ToastManager` + `ToastStackState`) & Notification Center
    pub notifications: Signal<Vec<ToastItem>>,
    pub toast_manager: Rc<RefCell<ToastManager<u64, ()>>>,
    pub toast_contents: Signal<BTreeMap<u64, ToastItem>>,
    pub keyed_toast_ids: Rc<RefCell<BTreeMap<String, u64>>>,
    pub lingering_timeouts: Rc<RefCell<BTreeMap<u64, Duration>>>,
    pub visible_toasts: Signal<Vec<(u64, ToastTransitionStatus)>>,
    pub toast_stack_state: ToastStackState,
    pub next_toast_id: Rc<RefCell<u64>>,
    pub unread_count: Signal<u32>,
}

impl StudioCtx {
    pub fn with_data_untracked<R>(&self, f: impl FnOnce(&DataContext<'_>) -> R) -> R {
        let wb = self.workbench.get_untracked();
        let code = self.code_state.get_untracked();
        let lf = self.link_full.get_untracked();
        let lfast = self.link_fast.get_untracked();
        let sc = self.scope_frame.get_untracked();
        let ui = self.ui_state.get_untracked();
        let dc = DataContext {
            code: &code,
            link_full: &lf,
            link_fast: &lfast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };
        f(&dc)
    }

    fn default_toast_timeout(tone: &str) -> Option<Duration> {
        match tone {
            "loading" => None,
            "danger" | "error" => Some(Duration::from_millis(6500)),
            "warning" | "warn" => Some(Duration::from_millis(5500)),
            _ => Some(Duration::from_millis(4800)),
        }
    }

    fn record_notification_item(&self, item: &ToastItem) {
        if item.tone == "loading" {
            return;
        }
        let mut hist = self.notifications.get_untracked();
        if let Some(ref k) = item.key
            && let Some(existing) = hist.iter_mut().find(|n| n.key.as_deref() == Some(k.as_str()))
        {
            *existing = item.clone();
        } else {
            hist.insert(0, item.clone());
            hist.truncate(40);
        }
        self.notifications.set(hist);
        self.unread_count
            .set(self.unread_count.get_untracked().saturating_add(1));
    }

    pub fn sync_visible_toasts(&self) {
        let next: Vec<(u64, ToastTransitionStatus)> = self
            .toast_manager
            .borrow()
            .visible(3)
            .map(|(id, _, st)| (*id, st))
            .collect();
        if self.visible_toasts.get_untracked() != next {
            self.visible_toasts.set(next);
        }
    }

    pub fn advance_toasts(&self, paused: bool) {
        const TICK: Duration = Duration::from_millis(50);
        if !paused {
            let mut expired = Vec::new();
            {
                let mut ling = self.lingering_timeouts.borrow_mut();
                for (&id, left) in ling.iter_mut() {
                    if *left > TICK {
                        *left -= TICK;
                    } else {
                        expired.push(id);
                    }
                }
                for id in &expired {
                    ling.remove(id);
                }
            }
            if !expired.is_empty() {
                let ts = nsh_now();
                let mut mgr = self.toast_manager.borrow_mut();
                for id in expired {
                    mgr.dismiss(&id, ts);
                }
            }
        }

        let adv = self.toast_manager.borrow_mut().advance(nsh_now(), paused);
        if !adv.removed.is_empty() {
            let mut contents = self.toast_contents.get_untracked();
            let mut keyed = self.keyed_toast_ids.borrow_mut();
            let mut ling = self.lingering_timeouts.borrow_mut();
            for (gone_id, _) in adv.removed {
                if let Some(removed_item) = contents.remove(&gone_id)
                    && let Some(ref k) = removed_item.key
                    && keyed.get(k) == Some(&gone_id)
                {
                    keyed.remove(k);
                }
                ling.remove(&gone_id);
            }
            self.toast_contents.set(contents);
        }
        if adv.changed {
            self.sync_visible_toasts();
        }
    }

    pub fn push_toast(&self, tone: &str, title: impl Into<String>, detail: impl Into<String>) {
        let _ = self.push_toast_inner(None, tone, title.into(), detail.into(), None);
    }

    pub fn push_keyed_toast(
        &self,
        key: &str,
        tone: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> u64 {
        self.push_toast_inner(Some(key.to_owned()), tone, title.into(), detail.into(), None)
    }

    fn push_toast_inner(
        &self,
        key: Option<String>,
        tone: &str,
        title: String,
        detail: String,
        progress: Option<f32>,
    ) -> u64 {
        let existing_id = key
            .as_ref()
            .and_then(|k| self.keyed_toast_ids.borrow().get(k).copied());
        let id = existing_id.unwrap_or_else(|| {
            let mut n = self.next_toast_id.borrow_mut();
            *n += 1;
            *n
        });
        if let Some(ref k) = key {
            self.keyed_toast_ids.borrow_mut().insert(k.clone(), id);
        }
        self.lingering_timeouts.borrow_mut().remove(&id);

        let item = ToastItem {
            id,
            key,
            tone: tone.to_owned(),
            title,
            detail,
            progress,
            created_at: Instant::now(),
        };
        self.record_notification_item(&item);

        let mut contents = self.toast_contents.get_untracked();
        contents.insert(id, item);
        self.toast_contents.set(contents);

        let opts = ToastOptions::timeout(Self::default_toast_timeout(tone));
        self.toast_manager
            .borrow_mut()
            .push(id, (), opts, nsh_now());
        self.sync_visible_toasts();
        id
    }

    /// Updates a keyed toast (e.g. a `"loading"` build/flash/save toast) IN PLACE into its final
    /// `"success"` / `"danger"` result without remounting, matching NSH Gallery `updateToast`!
    pub fn finish_keyed_toast(
        &self,
        key: &str,
        tone: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let title_s = title.into();
        let detail_s = detail.into();
        let active_id = self.keyed_toast_ids.borrow().get(key).copied().filter(|id| {
            self.toast_manager
                .borrow()
                .iter()
                .any(|(eid, _, st)| *eid == *id && st != ToastTransitionStatus::Ending)
        });

        if let Some(id) = active_id {
            let updated = ToastItem {
                id,
                key: Some(key.to_owned()),
                tone: tone.to_owned(),
                title: title_s,
                detail: detail_s,
                progress: None,
                created_at: Instant::now(),
            };
            self.record_notification_item(&updated);
            let mut contents = self.toast_contents.get_untracked();
            contents.insert(id, updated);
            self.toast_contents.set(contents);

            if let Some(dur) = Self::default_toast_timeout(tone) {
                self.lingering_timeouts.borrow_mut().insert(id, dur);
            }
        } else {
            let _ = self.push_toast_inner(Some(key.to_owned()), tone, title_s, detail_s, None);
        }
    }

    pub fn dismiss_toast(&self, id: u64) {
        self.lingering_timeouts.borrow_mut().remove(&id);
        if self.toast_manager.borrow_mut().dismiss(&id, nsh_now()) {
            self.sync_visible_toasts();
        }
    }

    pub fn dismiss_newest_toast(&self) {
        let newest = self
            .visible_toasts
            .get_untracked()
            .into_iter()
            .rev()
            .find(|(_, st)| *st != ToastTransitionStatus::Ending)
            .map(|(id, _)| id);
        if let Some(id) = newest {
            self.dismiss_toast(id);
        }
    }

    pub fn dismiss_all_toasts(&self) {
        self.lingering_timeouts.borrow_mut().clear();
        if !self
            .toast_manager
            .borrow_mut()
            .dismiss_all(nsh_now())
            .is_empty()
        {
            self.sync_visible_toasts();
        }
    }

    pub fn dismiss_notification(&self, id: u64) {
        let mut list = self.notifications.get_untracked();
        list.retain(|n| n.id != id);
        self.notifications.set(list);
    }

    pub fn clear_notifications(&self) {
        self.notifications.set(Vec::new());
        self.unread_count.set(0);
    }

    pub fn navigate_page(&self, workspace_opt: Option<&str>, page_id: &str) {
        let clean_page = page_id.strip_prefix("cfg::").unwrap_or(page_id);
        let ws_id = workspace_opt
            .map(str::to_owned)
            .unwrap_or_else(|| self.active_workspace.get_untracked());
        if self.active_workspace.get_untracked() != ws_id {
            self.active_workspace.set(ws_id.clone());
        }
        let mut pages = self.active_pages.get_untracked();
        pages.insert(ws_id, clean_page.to_owned());
        self.active_pages.set(pages);
    }

    pub fn focus_or_open_dock_panel(&self, workspace_opt: Option<&str>, panel_id: &str) {
        if let Some(ws) = workspace_opt
            && self.active_workspace.get_untracked() != ws
        {
            self.active_workspace.set(ws.to_owned());
        }
        let cur_ws = self.active_workspace.get_untracked();
        let layouts = self.dock_layouts.get_untracked();
        let has = layouts
            .get(&cur_ws)
            .is_some_and(|l| layout_has_panel(l, panel_id));
        let pid = PanelId::new(panel_id.to_owned());

        let dock_ref = self.dock_ref.clone();
        let run_op = move || {
            if let Some(api) = dock_ref.api::<DockAreaApi>() {
                if has {
                    api.select_panel(pid);
                } else {
                    api.add_panel(pid, Some(DockPlacement::Center), None);
                }
            }
        };
        // If we just switched workspace, give DockArea one tick to mount before calling its ref API
        if workspace_opt.is_some() {
            let _ = set_timeout(Duration::from_millis(25), run_op);
        } else {
            run_op();
        }
    }

    pub fn spawn_new_scope_panel(&self) -> String {
        let target_ws = "operate";
        let switched = self.active_workspace.get_untracked() != target_ws;
        if switched {
            self.active_workspace.set(target_ws.to_owned());
        }
        let layouts = self.dock_layouts.get_untracked();
        let cur_layout = layouts.get(target_ws);
        let next_id = if cur_layout.is_some_and(|l| !layout_has_panel(l, "op::scope")) {
            "op::scope".to_owned()
        } else {
            let mut chosen = "op::scope:2".to_owned();
            for n in 2..=32 {
                let cand = format!("op::scope:{n}");
                if !cur_layout.is_some_and(|l| layout_has_panel(l, &cand)) {
                    chosen = cand;
                    break;
                }
            }
            chosen
        };

        let pid = PanelId::new(next_id.clone());
        let dock_ref = self.dock_ref.clone();
        let run_op = move || {
            if let Some(api) = dock_ref.api::<DockAreaApi>() {
                api.add_panel(pid, Some(DockPlacement::Center), None);
            }
        };
        if switched {
            let _ = set_timeout(Duration::from_millis(25), run_op);
        } else {
            run_op();
        }
        next_id
    }

    pub fn apply_dock_preset(&self, ws_id: &str, preset_id: &str) {
        let wb = self.workbench.get_untracked();
        let Some(ws_spec) = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(ws_id)))
        else {
            return;
        };
        if let Some(next_layout) = find_dock_preset_layout(ws_spec, preset_id) {
            let mut map = self.dock_layouts.get_untracked();
            map.insert(ws_id.to_owned(), next_layout);
            persist_dock_layouts(&map);
            self.dock_layouts.set(map);
        }
    }

    pub fn reload_workbench_for_project_path(&self, proj_path_str: &str) {
        let p = Path::new(proj_path_str);
        if let Some(wb_file) = sibling_rtstudio_for_project(p)
            && self.workbench_path.get_untracked().as_deref() != Some(wb_file.as_path())
        {
            let loaded = load_workbench(Some(&wb_file), Some(p), None);
            self.workbench_path.set(loaded.workbench_path);
            self.workbench.set(loaded.doc);
        }
    }

    /// Executes any declarative action object from `.rtstudio.json`!
    pub fn execute_action(
        &self,
        spec: &Value,
        current_value: Value,
        picked_path: Option<String>,
    ) {
        if spec.is_null() {
            return;
        }
        let kind = spec["action"].as_str().unwrap_or("");
        match kind {
            "set_ui" => {
                let Some(key) = spec["key"].as_str() else {
                    return;
                };
                let val = self.with_data_untracked(|dc| {
                    dc.materialize_params(&spec["value"], &current_value, picked_path.as_deref())
                });
                let mut cur = self.ui_state.get_untracked();
                if !cur.is_object() {
                    cur = json!({});
                }
                cur[key] = val;
                self.ui_state.set(cur);
            }
            "switch_workspace" => {
                if let Some(ws) = spec["workspace"].as_str() {
                    self.active_workspace.set(ws.to_owned());
                }
            }
            "navigate" => {
                let ws_opt = spec["workspace"].as_str();
                if let Some(pg) = spec["page"].as_str() {
                    self.navigate_page(ws_opt, pg);
                }
            }
            "open_panel" => {
                let ws_opt = spec["workspace"].as_str();
                if let Some(panel) = spec["panel"].as_str() {
                    self.focus_or_open_dock_panel(ws_opt, panel);
                }
            }
            "new_scope_panel" => {
                let _ = self.spawn_new_scope_panel();
            }
            "toggle_panel" => {
                let ws_id = spec["workspace"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_workspace.get_untracked());
                if let Some(panel) = spec["panel"].as_str() {
                    let has = self
                        .dock_layouts
                        .get_untracked()
                        .get(&ws_id)
                        .is_some_and(|l| layout_has_panel(l, panel));
                    if has {
                        if let Some(api) = self.dock_ref.api::<DockAreaApi>() {
                            api.close_panel(PanelId::new(panel.to_owned()));
                        }
                    } else {
                        self.focus_or_open_dock_panel(Some(&ws_id), panel);
                    }
                }
            }
            "apply_preset" => {
                let ws_id = spec["workspace"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_workspace.get_untracked());
                if let Some(preset) = spec["preset"].as_str() {
                    self.apply_dock_preset(&ws_id, preset);
                }
            }
            "set_appearance" => {
                let next = match spec["mode"].as_str().unwrap_or("system") {
                    "light" => Appearance::Light,
                    "dark" => Appearance::Dark,
                    _ => Appearance::System,
                };
                self.appearance_pref.set(next);
                set_color_scheme(next);
            }
            "open_tools_modal" => {
                self.show_tools_modal.set(true);
            }
            "open_status_modal" => {
                self.show_status_modal.set(true);
            }
            "batch" => {
                if let Some(steps) = spec["steps"].as_array() {
                    for step in steps {
                        self.execute_action(step, current_value.clone(), picked_path.clone());
                    }
                }
            }
            "pick_path" => {
                let is_folder = spec["kind"].as_str() == Some("folder");
                let title = spec["title"].as_str().unwrap_or("选择路径").to_owned();
                let exts: Vec<String> = spec["extensions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                let then_spec = spec["then"].clone();
                let ctx = self.clone();
                spawn(async move {
                    let dialog = if is_folder {
                        OpenDialog::folders().title(&title)
                    } else if !exts.is_empty() {
                        let ext_refs: Vec<&str> = exts.iter().map(String::as_str).collect();
                        OpenDialog::files()
                            .title(&title)
                            .filter(FileFilter::new(&title, ext_refs))
                    } else {
                        OpenDialog::files().title(&title)
                    };
                    if let Ok(Some(paths)) = pick_paths(dialog).await
                        && let Some(chosen) = paths.into_iter().next()
                    {
                        ctx.execute_action(
                            &then_spec,
                            current_value,
                            Some(chosen.display().to_string()),
                        );
                    }
                });
            }
            "rpc" => {
                let service = spec["service"].as_str().unwrap_or("rtcode");
                let method = spec["method"].as_str().unwrap_or("");
                let toast = spec["toast"].as_str();
                let params = self.with_data_untracked(|dc| {
                    dc.materialize_params(&spec["params"], &current_value, picked_path.as_deref())
                });
                match service {
                    "rtcode" => self.call_rtcode(method, params, toast),
                    "rtlink" => self.call_rtlink(method, params, toast),
                    "rtscope" => {
                        if method.is_empty() || method == "scope.action" {
                            self.call_rtscope(params);
                        } else {
                            self.call_rtscope_rpc(method, params, toast);
                        }
                    }
                    _ => {}
                }
            }
            "project_new" => self.new_project(),
            "project_open" => self.open_project_dialog(),
            "project_save" => self.save_project(false),
            "project_generate" => self.generate_or_build(false),
            "project_build" => self.generate_or_build(true),
            _ => {}
        }
    }

    pub fn apply_rtcode_payload(&self, raw: Value) {
        let next_state = if raw.get("state").is_some_and(Value::is_object) {
            raw["state"].clone()
        } else {
            raw
        };
        if let Some(p_str) = next_state["projectPath"].as_str() {
            self.reload_workbench_for_project_path(p_str);
        }
        self.code_state.set(next_state);
    }

    pub fn apply_rtlink_payload(&self, raw: Value, ok_msg: Option<String>) {
        let mut had_non_success_notice = false;
        if let Some(notice) = raw.get("notice").filter(|v| v.is_object()) {
            let tone = notice["tone"].as_str().unwrap_or("warning");
            let title = notice["title"].as_str().unwrap_or("通信提示");
            let detail = notice["detail"].as_str().unwrap_or("");
            if tone != "success" {
                had_non_success_notice = true;
            }
            self.push_toast(tone, title, detail);
        }

        let state_obj = if raw.get("state").is_some_and(Value::is_object) {
            &raw["state"]
        } else {
            &raw
        };

        if state_obj.get("revision").is_some() || state_obj.get("connected").is_some() {
            let fast_patch = json!({
                "revision": state_obj["revision"],
                "fullRevision": state_obj["fullRevision"],
                "connected": state_obj["connected"],
                "enabled": state_obj["enabled"],
                "actualSampleHz": state_obj["actualSampleHz"],
                "transport": state_obj["transport"],
                "statusSummary": state_obj["statusSummary"],
                "diagnostics": state_obj["diagnostics"],
                "connectionSummary": state_obj["connectionSummary"],
                "effectiveMode": state_obj["effectiveMode"],
                "txpdoValues": state_obj["txpdoValues"],
                "rxpdoValues": state_obj["rxpdoValues"],
                "workflows": state_obj["workflows"],
                "logs": state_obj["logs"]
            });
            if self.link_fast.get_untracked() != fast_patch {
                self.link_fast.set(fast_patch);
            }

            if state_obj.get("sdoEntries").is_some() {
                self.link_full.set(state_obj.clone());
            } else if state_obj.get("excitation").is_some() {
                // Only update `link_full` when structural/slow `excitation` state changed —
                // NEVER touch `link_full` on fast `rxpdo.target` / `txpdoValues` updates so
                // slider dragging & 16 Hz telemetry never rebuild structural views!
                let mut merged = self.link_full.get_untracked();
                if merged.is_object() && merged["excitation"] != state_obj["excitation"] {
                    merged["excitation"] = state_obj["excitation"].clone();
                    if !state_obj["fullRevision"].is_null() {
                        merged["fullRevision"] = state_obj["fullRevision"].clone();
                    }
                    self.link_full.set(merged);
                }
            }
        }

        if !had_non_success_notice
            && let Some(msg) = ok_msg
        {
            let detail = raw["message"].as_str().unwrap_or("");
            self.push_toast("success", msg, detail);
        }
    }

    pub fn call_rtcode(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        let sync_profiles = matches!(m.as_str(), "project.new" | "project.open")
            || (m == "project.mutate"
                && matches!(
                    params["op"].as_str(),
                    Some(
                        "open_workspace_project"
                            | "apply_actuator_preset"
                            | "apply_board_preset"
                            | "set_mcu"
                    )
                ));
        spawn(async move {
            let res = blocking(move || {
                let st = orch.call("rtcode", &m, params)?;
                let (lk, sc) = if sync_profiles {
                    if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
                        let _ = orch.call("rtlink", "profile.apply", json!({"profile": prof}));
                    }
                    if let Ok(sprof) = orch.call("rtcode", "project.scope_profile", json!({})) {
                        let _ =
                            orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
                    }
                    (
                        orch.call("rtlink", "state.get", json!({})).ok(),
                        orch.call("rtscope", "scope.frame", json!({})).ok(),
                    )
                } else {
                    (None, None)
                };
                Ok::<_, String>((st, lk, sc))
            })
            .await;
            match res {
                Ok(Ok((next_state, lk, sc))) => {
                    ctx.apply_rtcode_payload(next_state);
                    if let Some(l) = lk {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = sc {
                        ctx.scope_buf.borrow_mut().seq = 0;
                        ctx.scope_frame.set(s);
                    }
                    if let Some(msg) = ok_msg {
                        ctx.push_toast("success", msg, "");
                    }
                }
                Ok(Err(e)) => ctx.push_toast("danger", "配置操作失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn save_project(&self, quit_after: bool) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        ctx.active_job.set(Some("正在保存工程…".into()));
        ctx.push_keyed_toast("job:save", "loading", "正在保存工程…", "");
        spawn(async move {
            let res = blocking(move || {
                let saved = orch.call("rtcode", "project.save", json!({}))?;
                if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
                    let _ = orch.call("rtlink", "profile.apply", json!({"profile": prof}));
                }
                if let Ok(sprof) = orch.call("rtcode", "project.scope_profile", json!({})) {
                    let _ = orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
                }
                let link = orch.call("rtlink", "state.get", json!({})).ok();
                let scope = orch.call("rtscope", "scope.frame", json!({})).ok();
                Ok::<_, String>((saved, link, scope))
            })
            .await;

            ctx.active_job.set(None);
            match res {
                Ok(Ok((next_code, next_link, next_scope))) => {
                    let pname = next_code["projectName"]
                        .as_str()
                        .unwrap_or("当前工程")
                        .to_owned();
                    ctx.apply_rtcode_payload(next_code);
                    if let Some(l) = next_link {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = next_scope {
                        ctx.scope_frame.set(s);
                    }
                    ctx.finish_keyed_toast(
                        "job:save",
                        "success",
                        "工程与配套 JSON 已保存",
                        pname,
                    );
                    if quit_after {
                        ctx.shutdown_and_quit();
                    }
                }
                Ok(Err(e)) => ctx.finish_keyed_toast("job:save", "danger", "保存失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn new_project(&self) {
        self.call_rtcode("project.new", json!({}), Some("已创建新工程"));
    }

    pub fn open_project_dialog(&self) {
        let ctx = self.clone();
        spawn(async move {
            let picked = pick_paths(
                OpenDialog::files()
                    .title("打开工程或工作台文件 (.rtcode.json / .rtstudio.json / .json)")
                    .filter(FileFilter::new("JSON", ["json"])),
            )
            .await;
            let Ok(Some(files)) = picked else {
                return;
            };
            let Some(chosen) = files.into_iter().next() else {
                return;
            };

            let is_wb = chosen
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".rtstudio.json"));

            let target_proj = if is_wb {
                let loaded = load_workbench(Some(&chosen), None, None);
                let proj = loaded.project_path.clone();
                ctx.workbench_path.set(loaded.workbench_path);
                ctx.workbench.set(loaded.doc);
                proj.unwrap_or(chosen)
            } else {
                ctx.reload_workbench_for_project_path(&chosen.display().to_string());
                chosen
            };

            let path_str = target_proj.display().to_string();
            let orch = Arc::clone(&ctx.orch);
            let res = blocking(move || {
                let st = orch.call("rtcode", "project.open", json!({"path": path_str}))?;
                if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
                    let _ = orch.call("rtlink", "profile.apply", json!({"profile": prof}));
                }
                if let Ok(sprof) = orch.call("rtcode", "project.scope_profile", json!({})) {
                    let _ = orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
                }
                let link = orch.call("rtlink", "state.get", json!({})).ok();
                let scope = orch.call("rtscope", "scope.frame", json!({})).ok();
                Ok::<_, String>((st, link, scope))
            })
            .await;

            match res {
                Ok(Ok((st, lk, sc))) => {
                    ctx.apply_rtcode_payload(st);
                    let pname = ctx.code_state.get_untracked()["projectName"]
                        .as_str()
                        .unwrap_or("工程")
                        .to_owned();
                    if let Some(l) = lk {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = sc {
                        ctx.scope_buf.borrow_mut().seq = 0;
                        ctx.scope_frame.set(s);
                    }
                    ctx.push_toast("success", format!("已打开工程 {pname}"), "");
                }
                Ok(Err(e)) => ctx.push_toast("danger", "打开工程失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn generate_or_build(&self, compile: bool) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let method = if compile {
            "project.build"
        } else {
            "project.generate"
        };
        let job_label = if compile {
            "正在编译固件…"
        } else {
            "正在生成源码…"
        };
        ctx.active_job.set(Some(job_label.into()));
        ctx.push_keyed_toast("job:build", "loading", job_label, "");
        spawn(async move {
            let res = blocking(move || {
                let out = orch.call("rtcode", method, json!({}))?;
                let next_st = orch.call("rtcode", "project.state", json!({}))?;
                if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
                    let _ = orch.call("rtlink", "profile.apply", json!({"profile": prof}));
                }
                if let Ok(sprof) = orch.call("rtcode", "project.scope_profile", json!({})) {
                    let _ = orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
                }
                let link = orch.call("rtlink", "state.get", json!({})).ok();
                let scope = orch.call("rtscope", "scope.frame", json!({})).ok();
                Ok::<_, String>((out, next_st, link, scope))
            })
            .await;

            ctx.active_job.set(None);
            match res {
                Ok(Ok((out, st, lk, sc))) => {
                    ctx.apply_rtcode_payload(st);
                    if let Some(l) = lk {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = sc {
                        ctx.scope_buf.borrow_mut().seq = 0;
                        ctx.scope_frame.set(s);
                    }
                    let msg = out["title"]
                        .as_str()
                        .or_else(|| out["message"].as_str())
                        .unwrap_or(if compile { "固件编译完成" } else { "代码生成完成" });
                    ctx.finish_keyed_toast(
                        "job:build",
                        "success",
                        msg,
                        out["outputDir"].as_str().unwrap_or(""),
                    );
                }
                Ok(Err(e)) => {
                    if let Ok(Ok(st)) = {
                        let o2 = Arc::clone(&ctx.orch);
                        blocking(move || o2.call("rtcode", "project.state", json!({}))).await
                    } {
                        ctx.apply_rtcode_payload(st);
                    }
                    ctx.finish_keyed_toast(
                        "job:build",
                        "danger",
                        if compile { "编译失败" } else { "生成失败" },
                        e,
                    );
                }
                Err(_) => {}
            }
        });
    }

    pub fn call_rtlink(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        let is_flash = m == "conn.flash";
        if is_flash {
            ctx.active_job.set(Some("正在烧录固件…".into()));
            ctx.push_keyed_toast("job:flash", "loading", "正在烧录固件…", "");
        }
        spawn(async move {
            let res = blocking(move || orch.call("rtlink", &m, params)).await;
            if is_flash {
                ctx.active_job.set(None);
            }
            match res {
                Ok(Ok(payload)) => {
                    if is_flash {
                        ctx.apply_rtlink_payload(payload, None);
                        ctx.finish_keyed_toast(
                            "job:flash",
                            "success",
                            ok_msg.as_deref().unwrap_or("固件烧录完成"),
                            "",
                        );
                    } else {
                        ctx.apply_rtlink_payload(payload, ok_msg);
                    }
                }
                Ok(Err(e)) => {
                    if is_flash {
                        ctx.finish_keyed_toast("job:flash", "danger", "固件烧录失败", e);
                    } else {
                        ctx.push_toast("danger", "通信操作失败", e);
                    }
                }
                Err(_) => {}
            }
        });
    }

    pub fn call_rtscope(&self, action_params: Value) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        spawn(async move {
            let res =
                blocking(move || orch.call("rtscope", "scope.action", action_params)).await;
            match res {
                Ok(Ok(out)) => {
                    if let Some(csv) = out["exportedCsv"].as_str() {
                        ctx.push_toast("success", "已导出 CSV 波形数据", csv);
                    }
                    if !out["frame"].is_null() {
                        ctx.scope_frame.set(out["frame"].clone());
                    }
                }
                Ok(Err(e)) => ctx.push_toast("danger", "示波器操作失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn call_rtscope_rpc(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        spawn(async move {
            let res = blocking(move || orch.call("rtscope", &m, params)).await;
            match res {
                Ok(Ok(out)) => {
                    if out.get("tabs").is_some() || out.get("channels").is_some() {
                        ctx.scope_frame.set(out);
                    } else if !out["frame"].is_null() {
                        ctx.scope_frame.set(out["frame"].clone());
                    }
                    if let Some(msg) = ok_msg {
                        ctx.push_toast("success", msg, "");
                    }
                }
                Ok(Err(e)) => ctx.push_toast("danger", "示波器操作失败", e),
                Err(_) => {}
            }
        });
    }

    pub fn shutdown_and_quit(&self) {
        self.orch.shutdown();
        desktop::quit();
    }
}
