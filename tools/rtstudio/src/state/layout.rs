use super::*;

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

pub(crate) fn layout_contains_panel(layout: &DockAreaLayout, target: &str) -> bool {
    node_has_panel(&layout.center, target)
        || layout
            .left
            .as_ref()
            .is_some_and(|r| node_has_panel(&r.layout, target))
        || layout
            .right
            .as_ref()
            .is_some_and(|r| node_has_panel(&r.layout, target))
        || layout
            .bottom
            .as_ref()
            .is_some_and(|r| node_has_panel(&r.layout, target))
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
        let mapped = if req == "scope" {
            crate::workbench::panels::find(wb_doc, "oscilloscope", req).map_or(req, |v| v.workspace)
        } else {
            req
        };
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

                let layout = if requested_preset.is_some() && active_ws == ws_id {
                    from_preset
                } else {
                    persisted_raw
                        .get(&ws_id)
                        .cloned()
                        .and_then(|v| serde_json::from_value::<DockAreaState>(v).ok())
                        .map(|st| restore_dock_layout(&st, ws))
                        .filter(|layout| layout_matches_workspace(layout, ws))
                        .map(|mut layout| {
                            add_new_dock_tabs(&mut layout, ws, &persisted_raw["_knownTabs"][&ws_id]);
                            layout
                        })
                        .unwrap_or(from_preset)
                };
                dock_layouts.insert(ws_id, layout);
            }
            _ => {}
        }
    }

    (active_ws, active_pages, dock_layouts)
}

fn restore_dock_layout(state: &DockAreaState, ws: &Value) -> DockAreaLayout {
    let layout = DockAreaLayout::from_state(state, &mut PanelKeys);
    let (mut center, mut docks) = layout.to_trees();
    for id in ws["retiredPanels"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        center.remove_panel(id);
        for (_, tree, _) in &mut docks {
            tree.remove_panel(id);
        }
    }
    DockAreaLayout::from_trees(&center, docks.iter()
        .filter(|(_, tree, _)| tree.panels().next().is_some())
        .map(|(placement, tree, dock)| (*placement, tree, dock)))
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

fn add_new_dock_tabs(layout: &mut DockAreaLayout, ws: &Value, known: &Value) {
    fn append(node: &mut DockNode, anchor: &str, id: &str) -> bool {
        match node {
            DockNode::Split { children, .. } =>
                children.iter_mut().any(|child| append(child, anchor, id)),
            DockNode::Tabs { panels, .. } if panels.iter().any(|p| p.as_str() == anchor) => {
                panels.push(PanelId::new(id.to_owned()));
                true
            }
            _ => false,
        }
    }
    for panel in ws["panels"].as_array().into_iter().flatten() {
        let (Some(id), Some(anchor)) =
            (panel["id"].as_str(), panel["openOnUpgradeBeside"].as_str()) else { continue };
        let mut nodes = vec![&mut layout.center];
        for r in [&mut layout.bottom, &mut layout.left, &mut layout.right].into_iter().flatten() {
            nodes.push(&mut r.layout);
        }
        if !known.as_array().is_some_and(|seen| seen.iter().any(|p| p == id))
            && !nodes.iter().any(|node| node_has_panel(node, id))
        {
            nodes.into_iter().any(|node| append(node, anchor, id));
        }
    }
}

pub fn persist_dock_layouts(layouts: &BTreeMap<String, DockAreaLayout>, doc: &Value) {
    let mut map = serde_json::Map::new();
    let mut known = json!({});
    for ws in doc["workspaces"].as_array().into_iter().flatten() {
        if let Some(id) = ws["id"].as_str() {
            known[id] = ws["panels"].as_array().into_iter().flatten()
                .filter_map(|panel| panel["id"].as_str()).collect::<Vec<_>>().into();
        }
    }
    map.insert("_knownTabs".to_owned(), known);
    for (ws_id, layout) in layouts {
        if let Ok(val) = serde_json::to_value(layout.to_state(&PanelKeys)) {
            map.insert(ws_id.clone(), val);
        }
    }
    ToolPathsConfig::save_dock_layouts(&Value::Object(map));
}

impl StudioCtx {
    pub fn floating_panel_ids(&self) -> Vec<String> {
        self.floating_panels.get_untracked().into_keys().collect()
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
        if let Some(window) = self.floating_panels.get_untracked().get(panel_id) {
            window.focus();
            return;
        }
        let mut switched = false;
        if let Some(ws) = workspace_opt
            && self.active_workspace.get_untracked() != ws
        {
            self.active_workspace.set(ws.to_owned());
            switched = true;
        }
        let cur_ws = self.active_workspace.get_untracked();
        let layouts = self.dock_layouts.get_untracked();
        let has = layouts
            .get(&cur_ws)
            .is_some_and(|l| layout_contains_panel(l, panel_id));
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
        if switched {
            let _ = set_timeout(Duration::from_millis(25), run_op);
        } else {
            run_op();
        }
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
            persist_dock_layouts(&map, &self.workbench.get_untracked());
            self.dock_layouts.set(map);
        }
    }

    pub(super) fn replace_workbench(&self, loaded: crate::workbench::LoadedWorkbench) {
        let current = self.workbench.get_untracked();
        let doc = loaded.doc;
        if current["workspaces"] != doc["workspaces"] {
            let active = self.active_workspace.get_untracked();
            let (workspace, pages, layouts) =
                initial_workspace_states(&doc, Some(&active), None, None);
            self.active_workspace.set(workspace);
            self.active_pages.set(pages);
            self.dock_layouts.set(layouts);
            self.media_panel.set(String::new());
        }
        if current["uiState"] != doc["uiState"] {
            self.ui_state.set(initial_ui_state(&doc));
        }
        self.workbench_path.set(loaded.workbench_path);
        self.workbench.set(Rc::new(doc));
    }

    pub fn reload_workbench_for_project_path(&self, proj_path_str: &str) {
        let p = Path::new(proj_path_str);
        let wb = sibling_rtstudio_for_project(p);
        if self.is_booting() && self.workbench_path.get_untracked().is_some() {
            return;
        }
        if self.workbench_path.get_untracked() != wb {
            self.replace_workbench(load_workbench(wb.as_deref(), Some(p), None));
        }
    }
}

pub(crate) fn initial_ui_state(doc: &Value) -> Value {
    if doc["uiState"].is_object() {
        doc["uiState"].clone()
    } else {
        json!({})
    }
}

fn layout_matches_workspace(layout: &DockAreaLayout, workspace: &Value) -> bool {
    let Some(panels) = workspace["panels"].as_array() else {
        return false;
    };
    let open = collect_layout_panels(layout);
    !open.is_empty()
        && open
            .iter()
            .all(|id| crate::workbench::panels::resolve(panels, id).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_a_panel_to_a_workspace_preserves_other_tabs_and_sizes() {
        let ws = json!({"retiredPanels":["chat"],"panels":[{"id":"scope"},{"id":"logs"},{"id":"stats"}]});
        let old = build_dock_layout_from_json(&json!({
            "center":{"kind":"tabs","panels":["scope"]},
            "bottom":{"size":247,"root":{"kind":"tabs","panels":["stats","chat","logs"]}}
        }));
        let restored = restore_dock_layout(&old.to_state(&PanelKeys), &ws);
        assert!(layout_matches_workspace(&restored, &ws));
        assert_eq!(collect_layout_panels(&restored), ["scope","stats","logs"]);
        assert_eq!(restored.bottom.unwrap().size, old.bottom.unwrap().size);
        let detached = build_dock_layout_from_json(&json!({
            "center":{"kind":"tabs","panels":["scope"]},
            "right":{"size":342,"root":{"kind":"tabs","panels":["chat"]}}
        }));
        assert!(restore_dock_layout(&detached.to_state(&PanelKeys), &ws).right.is_none());
    }

    #[test]
    fn new_tab_joins_existing_layout_only_once() {
        let ws = json!({"panels":[{"id":"new","openOnUpgradeBeside":"logs"}]});
        let mut layout = build_dock_layout_from_json(
            &json!({"center":{"kind":"tabs","panels":["plot"]},
                "bottom":{"size":208,"root":{"kind":"tabs","panels":["logs","sdo"]}}}));
        let mut closed = layout.clone();
        add_new_dock_tabs(&mut layout, &ws, &Value::Null);
        add_new_dock_tabs(&mut layout, &ws, &Value::Null);
        assert_eq!(collect_layout_panels(&layout), ["plot","logs","sdo","new"]);
        add_new_dock_tabs(&mut closed, &ws, &json!(["logs","new"]));
        assert!(!layout_has_panel(&closed, "new"));
    }

    #[test]
    fn workspace_keeps_intentionally_closed_panels_but_rejects_unknown_panels() {
        let ws = json!({"panels":[{"id":"one"},{"id":"two"}]});
        let layout =
            build_dock_layout_from_json(&json!({"center":{"kind":"tabs","panels":["one"]}}));
        assert!(layout_matches_workspace(&layout, &ws));
        let removed = build_dock_layout_from_json(
            &json!({"center":{"kind":"tabs","panels":["one","stale"]}}),
        );
        assert!(!layout_matches_workspace(&removed, &ws));
    }
}
