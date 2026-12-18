use super::*;

pub(crate) type ScopeGroupMap = BTreeMap<String, (Vec<u32>, bool)>;
pub(crate) type ScopeSelectionMap = BTreeMap<String, ScopeSelection>;

fn is_persisted_scope_id(panel_id: &str) -> bool {
    let base = panel_id.split_once("::sub").map_or(panel_id, |(root, _)| root);
    let tail = base.rsplit_once("::").map_or(base, |(_, after)| after);
    match tail.split_once(':') {
        Some((_, suffix)) => !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()),
        None => true,
    }
}

fn parse_scope_settings(doc: &Value) -> (bool, PositionView, ScopeSelectionMap, ScopeGroupMap) {
    let show_labels = doc["showValueLabels"].as_bool().unwrap_or(true);
    let pos_view = PositionView::from_settings(&doc["singleTurn"]);
    let mut selections = BTreeMap::new();
    if let Some(map) = doc["selections"].as_object() {
        for (id, entry) in map {
            if !is_persisted_scope_id(id) || !entry.is_object() {
                continue;
            }
            let channels: Vec<String> = entry["channels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let hidden: std::collections::BTreeSet<String> = entry["hidden"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let window = entry["window"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.02);
            let scale_mode = entry["scaleMode"]
                .as_str()
                .filter(|m| matches!(*m, "single" | "dual" | "normalized"))
                .map(str::to_owned);
            let trigger = entry.get("trigger").cloned().unwrap_or(Value::Null);
            selections.insert(
                id.clone(),
                ScopeSelection {
                    channels,
                    hidden,
                    from: None,
                    window,
                    time_view: ScopeTimeView::default(),
                    scale_mode,
                    trigger,
                },
            );
        }
    }
    let mut groups = BTreeMap::new();
    if let Some(map) = doc["groups"].as_object() {
        for (id, entry) in map {
            if !is_persisted_scope_id(id) || !entry.is_object() {
                continue;
            }
            let mut children: Vec<u32> = entry["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
                .filter(|&n| n > 0)
                .collect();
            let mut seen = std::collections::BTreeSet::new();
            children.retain(|n| seen.insert(*n));
            let stacked = entry["stacked"].as_bool().unwrap_or(true);
            groups.insert(id.clone(), (children, stacked));
        }
    }
    (show_labels, pos_view, selections, groups)
}

fn serialize_scope_settings(
    show_labels: bool,
    pos_view: PositionView,
    selections: &ScopeSelectionMap,
    groups: &ScopeGroupMap,
) -> Value {
    let mut sel_map = serde_json::Map::new();
    for (id, sel) in selections {
        if !is_persisted_scope_id(id) {
            continue;
        }
        let mut obj = serde_json::Map::new();
        obj.insert("channels".into(), json!(sel.channels));
        if !sel.hidden.is_empty() {
            obj.insert("hidden".into(), json!(sel.hidden));
        }
        if let Some(w) = sel.window.filter(|v| v.is_finite() && *v >= 0.02) {
            obj.insert("window".into(), json!(w));
        }
        if let Some(ref m) = sel.scale_mode {
            obj.insert("scaleMode".into(), json!(m));
        }
        if sel.trigger.is_object() {
            obj.insert("trigger".into(), sel.trigger.clone());
        }
        sel_map.insert(id.clone(), Value::Object(obj));
    }
    let mut grp_map = serde_json::Map::new();
    for (id, (children, stacked)) in groups {
        if !is_persisted_scope_id(id) {
            continue;
        }
        if children.is_empty() && *stacked {
            continue;
        }
        grp_map.insert(
            id.clone(),
            json!({
                "children": children,
                "stacked": stacked
            }),
        );
    }
    json!({
        "showValueLabels": show_labels,
        "singleTurn": pos_view,
        "selections": sel_map,
        "groups": grp_map
    })
}

impl StudioCtx {
    pub(crate) fn load_scope_settings(
    ) -> (bool, PositionView, ScopeSelectionMap, ScopeGroupMap) {
        let doc = std::fs::read(ToolPathsConfig::config_dir().join("scope.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_default();
        parse_scope_settings(&doc)
    }

    pub fn set_scope_value_labels(&self, show: bool) {
        if self.scope_value_labels.get_untracked() != show {
            self.scope_value_labels.set(show);
            self.save_scope_state();
        }
    }

    pub(crate) fn set_single_turn(&self, axis: &str, enabled: bool) {
        let mut view = self.position_view.get_untracked();
        if view.set(axis, enabled) {
            self.position_view.set(view);
            self.save_scope_state();
        }
    }

    pub(crate) fn save_scope_state(&self) {
        let dir = ToolPathsConfig::config_dir();
        let path = dir.join("scope.json");
        let settings = serialize_scope_settings(
            self.scope_value_labels.get_untracked(),
            self.position_view.get_untracked(),
            &self.scope_selections.borrow(),
            &self.scope_groups.borrow(),
        );
        let payload = settings.to_string();
        if std::fs::read_to_string(&path).ok().as_deref() == Some(payload.as_str()) {
            return;
        }
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, payload)) {
            self.push_toast("warning", "未能保存示波器显示设置", e.to_string());
        }
    }

    pub fn reset_scope(&self) {
        {
            let mut selections = self.scope_selections.borrow_mut();
            selections.retain(|id, _| is_persisted_scope_id(id));
            for sel in selections.values_mut() {
                sel.from = None;
                sel.time_view = ScopeTimeView::default();
            }
        }
        self.scope_spectra.borrow_mut().clear();
        self.scope_buf.borrow_mut().reset();
        self.scope_metadata.update(|v| *v = v.wrapping_add(1));
        self.scope_gen.update(|v| *v = v.wrapping_add(1));
    }

    pub fn call_rtscope(&self, mut action_params: Value) {
        if matches!(
            action_params["action"].as_str(),
            Some("export_csv" | "scope.export_csv")
        ) && !action_params["value"].is_string()
            && !action_params["path"].is_string()
            && let Some(dir) = self.link_fast.get_untracked()["sessionDir"].as_str()
        {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::path::Path::new(dir)
                .join(rt_shared::device_sn::SCOPE_DIR)
                .join(format!("scope-{stamp}.csv"));
            action_params["path"] = json!(path);
        }
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            let res = blocking(move || orch.call("rtscope", "scope.action", action_params)).await;
            match res {
                Ok(Ok(out)) => {
                    if let Some(csv) = out["exportedPath"]
                        .as_str()
                        .or_else(|| out["exportedCsv"].as_str())
                    {
                        ctx.push_toast("success", "已导出 CSV 波形数据", csv);
                    }
                    if !out["frame"].is_null() {
                        ctx.scope_frame.set(Rc::new(out["frame"].clone()));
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
        self.spawn_task(async move {
            let res = blocking(move || orch.call("rtscope", &m, params)).await;
            match res {
                Ok(Ok(out)) => {
                    if out.get("tabs").is_some() || out.get("channels").is_some() {
                        ctx.scope_frame.set(Rc::new(out));
                    } else if !out["frame"].is_null() {
                        ctx.scope_frame.set(Rc::new(out["frame"].clone()));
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
}

mod presets;
mod spectrum;
pub(crate) use spectrum::{Band, SpectrumView, SpectrumViews};
pub(crate) use presets::{ScopeSelection, ScopeTimeView, ScopeViewMode};
use presets::{WorkflowScope, active_workflow_scope};

fn next_scope_id(
    layout: Option<&DockAreaLayout>,
    floating: &std::collections::BTreeSet<String>,
    base: &str,
) -> Option<String> {
    (1..=32)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base}:{n}")
            }
        })
        .find(|id| !floating.contains(id) && !layout.is_some_and(|l| layout_contains_panel(l, id)))
}

impl StudioCtx {
    pub fn scope_target(&self) -> Option<(String, String)> {
        let doc = self.workbench.get_untracked();
        let active = self.active_workspace.get_untracked();
        let target = crate::workbench::panels::find(&doc, "oscilloscope", &active)?;
        Some((target.workspace.to_owned(), target.id.to_owned()))
    }

    pub fn spawn_new_scope_panel(&self) -> Result<String, String> {
        let (workspace, base) = self.scope_target().ok_or("工作台未配置示波器")?;
        let layouts = self.dock_layouts.get_untracked();
        let floating: std::collections::BTreeSet<String> = self
            .floating_panels
            .get_untracked()
            .into_keys()
            .collect();
        let panel = next_scope_id(layouts.get(&workspace), &floating, &base)
            .ok_or("示波器面板已达上限")?;
        self.scope_spectra.borrow_mut().remove(&panel);
        if let Some((children, _)) = self.scope_groups.borrow_mut().remove(&panel) {
            for child in children {
                let id = format!("{panel}::sub{child}");
                self.scope_selections.borrow_mut().remove(&id);
                self.scope_spectra.borrow_mut().remove(&id);
            }
        }
        self.scope_selections
            .borrow_mut()
            .insert(panel.clone(), ScopeSelection::default());
        self.media_panel.set(panel.clone());
        self.focus_or_open_dock_panel(Some(&workspace), &panel);
        Ok(panel)
    }

    pub(crate) fn open_scope_panel(&self) {
        if let Err(e) = self.spawn_new_scope_panel() {
            self.push_toast("warning", "无法新建示波器", e);
        }
    }

    pub(crate) fn bind_workflow_scopes(&self) {
        let fast = self.link_fast;
        let metadata = self.scope_metadata;
        let samples = Rc::clone(&self.scope_buf);
        let workflow = computed(move || {
            let _ = metadata.get();
            active_workflow_scope(&fast.get(), &samples.borrow())
        });
        let target = self.clone();
        let previous = std::cell::Cell::new(None::<WorkflowScope>);
        effect(move || {
            let next = workflow.get();
            let last = previous.replace(next.clone());
            if next == last {
                return;
            }
            let Some((workspace, base)) = target.scope_target() else {
                return;
            };
            if let Some(old) = last.as_ref().filter(|x| x.running)
                && fast.get_untracked()["connected"] == true
                && let Some(handle) = target
                    .scope_controls
                    .borrow()
                    .get(&format!("{base}:{}", old.id))
                    .cloned()
            {
                if let Ok(state) = handle(&json!({"op":"pause"}))
                    && state["view"] == "follow"
                {
                    let _ = handle(&json!({"op":"all"}));
                }
            }
            let Some(run) = next else {
                return;
            };
            if !run.running && last.is_some_and(|old| old.id == run.id) {
                return;
            }
            let panel = format!("{base}:{}", run.id);
            let from = if run.running {
                let buf = target.scope_buf.borrow();
                buf.rows.back().map(|row| (buf.epoch, row[0] + 1e-6))
            } else {
                None
            };
            let mut selection = run.selection;
            selection.from = from;
            let handle = target.scope_controls.borrow().get(&panel).cloned();
            if let Some(handle) = handle {
                let _ = handle(&json!({
                    "op":"workflow", "channels": selection.channels, "seconds": selection.window,
                    "scaleMode": selection.scale_mode,"trigger":selection.trigger, "start":from.map(|v|v.1)
                }));
            }
            target
                .scope_selections
                .borrow_mut()
                .insert(panel.clone(), selection);
            target.media_panel.set(panel.clone());
            target.focus_or_open_dock_panel(Some(&workspace), &panel);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_the_next_scope_does_not_replace_an_existing_view_at_capacity() {
        let mut ids: Vec<_> = (2..=32).map(|n| format!("plot:{n}")).collect();
        ids.push("plot".to_owned());
        let layout = build_dock_layout_from_json(&json!({"center":{"kind":"tabs","panels":ids}}));
        let empty = std::collections::BTreeSet::new();
        assert!(next_scope_id(Some(&layout), &empty, "plot").is_none());
        assert_eq!(
            next_scope_id(Some(&layout), &empty, "other").as_deref(),
            Some("other")
        );
        let floating = std::collections::BTreeSet::from(["other".to_owned()]);
        assert_eq!(
            next_scope_id(Some(&layout), &floating, "other").as_deref(),
            Some("other:2")
        );
    }

    #[test]
    fn scope_settings_round_trip_user_channels_and_skip_workflow_scopes() {
        let mut selections = BTreeMap::new();
        selections.insert(
            "op::scope".into(),
            ScopeSelection {
                channels: vec!["output_position_rad".into(), "iq_a".into()],
                hidden: std::collections::BTreeSet::from(["iq_a".into()]),
                from: Some((2, 1.5)),
                window: Some(5.0),
                time_view: ScopeTimeView::default(),
                scale_mode: Some("single".into()),
                trigger: json!({"mode": "normal", "channel": "iq_a", "edge": "falling", "level": 1.2}),
            },
        );
        selections.insert(
            "op::scope::sub1".into(),
            ScopeSelection {
                channels: vec!["load_torque_nm".into()],
                ..Default::default()
            },
        );
        selections.insert(
            "op::scope:electrical_zero".into(),
            ScopeSelection {
                channels: vec!["electrical_angle_rad".into()],
                ..Default::default()
            },
        );
        let mut groups = BTreeMap::new();
        groups.insert("op::scope".into(), (vec![1], false));
        groups.insert("op::scope:electrical_zero".into(), (vec![1], true));

        let saved = serialize_scope_settings(false, PositionView::default(), &selections, &groups);
        let (labels, _, restored_sel, restored_grp) = parse_scope_settings(&saved);
        assert!(!labels);
        assert_eq!(
            restored_sel["op::scope"].channels,
            vec!["output_position_rad", "iq_a"]
        );
        assert!(restored_sel["op::scope"].hidden.contains("iq_a"));
        assert_eq!(restored_sel["op::scope"].window, Some(5.0));
        assert_eq!(restored_sel["op::scope"].scale_mode.as_deref(), Some("single"));
        assert_eq!(restored_sel["op::scope::sub1"].channels, vec!["load_torque_nm"]);
        assert!(!restored_sel.contains_key("op::scope:electrical_zero"));
        assert_eq!(restored_grp.get("op::scope"), Some(&(vec![1], false)));
        assert!(!restored_grp.contains_key("op::scope:electrical_zero"));
    }
}
