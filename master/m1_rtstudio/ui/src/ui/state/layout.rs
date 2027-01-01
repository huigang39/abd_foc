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

pub fn collect_active_layout_panels(layout: &DockAreaLayout) -> Vec<String> {
    let mut out = Vec::new();
    collect_active_node_panels(&layout.center, &mut out);
    if let Some(r) = layout.left.as_ref().filter(|r| r.open != Some(false)) {
        collect_active_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.right.as_ref().filter(|r| r.open != Some(false)) {
        collect_active_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.bottom.as_ref().filter(|r| r.open != Some(false)) {
        collect_active_node_panels(&r.layout, &mut out);
    }
    out
}

fn collect_active_node_panels(node: &DockNode, out: &mut Vec<String>) {
    match node {
        DockNode::Tabs {
            panels,
            active_index,
            ..
        } => {
            if let Some(p) = panels.get(*active_index).or_else(|| panels.first()) {
                let s = p.as_str();
                if !is_history_scope_id(s) && !out.iter().any(|e| e == s) {
                    out.push(s.to_owned());
                }
            }
        }
        DockNode::Split { children, .. } => {
            for c in children {
                collect_active_node_panels(c, out);
            }
        }
    }
}

fn activate_panel_in_node(node: &mut DockNode, target: &str) -> bool {
    match node {
        DockNode::Tabs {
            panels,
            active_index,
            ..
        } => {
            if let Some(idx) = panels.iter().position(|p| p.as_str() == target)
                && *active_index != idx
            {
                *active_index = idx;
                return true;
            }
            false
        }
        DockNode::Split { children, .. } => {
            let mut changed = false;
            for c in children {
                changed |= activate_panel_in_node(c, target);
            }
            changed
        }
    }
}

fn activate_panel_in_layout(layout: &mut DockAreaLayout, target: &str) -> bool {
    let mut changed = activate_panel_in_node(&mut layout.center, target);
    for side in [&mut layout.left, &mut layout.right, &mut layout.bottom]
        .into_iter()
        .flatten()
    {
        if activate_panel_in_node(&mut side.layout, target) {
            if side.open == Some(false) {
                side.open = Some(true);
            }
            changed = true;
        }
    }
    changed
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

fn collect_all_layout_panels(layout: &DockAreaLayout) -> Vec<String> {
    let mut out = Vec::new();
    collect_node_panels(&layout.center, &mut out);
    if let Some(r) = layout.left.as_ref() {
        collect_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.right.as_ref() {
        collect_node_panels(&r.layout, &mut out);
    }
    if let Some(r) = layout.bottom.as_ref() {
        collect_node_panels(&r.layout, &mut out);
    }
    out
}

pub fn strip_transient_panels(
    layout: &DockAreaLayout,
    ws_panels: Option<&[Value]>,
) -> DockAreaLayout {
    let transient: Vec<String> = collect_all_layout_panels(layout)
        .into_iter()
        .filter(|id| match ws_panels {
            Some(panels) => crate::ui::workbench::panels::is_transient(panels, id),
            None => crate::ui::workbench::panels::is_transient_id(id),
        })
        .collect();
    if transient.is_empty() {
        return layout.clone();
    }
    let (mut center, mut docks) = layout.to_trees();
    for id in &transient {
        center.remove_panel(id);
        for (_, tree, _) in &mut docks {
            tree.remove_panel(id);
        }
    }
    DockAreaLayout::from_trees(
        &center,
        docks
            .iter()
            .filter(|(_, tree, _)| tree.panels().next().is_some())
            .map(|(placement, tree, dock)| (*placement, tree, dock)),
    )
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

pub fn layout_contains_panel(layout: &DockAreaLayout, target: &str) -> bool {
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
    initial_workspace_states_for_mode(
        wb_doc,
        requested_mode,
        requested_preset,
        requested_panel,
        false,
    )
}

pub fn initial_workspace_states_for_mode(
    wb_doc: &Value,
    requested_mode: Option<&str>,
    requested_preset: Option<&str>,
    requested_panel: Option<&str>,
    developer_mode: bool,
) -> (
    String,
    BTreeMap<String, String>,
    BTreeMap<String, DockAreaLayout>,
) {
    initial_workspace_states_with_persistence(
        wb_doc,
        requested_mode,
        requested_preset,
        requested_panel,
        developer_mode,
        true,
    )
}

pub fn initial_workspace_states_with_persistence(
    wb_doc: &Value,
    requested_mode: Option<&str>,
    requested_preset: Option<&str>,
    requested_panel: Option<&str>,
    developer_mode: bool,
    use_persisted: bool,
) -> (
    String,
    BTreeMap<String, String>,
    BTreeMap<String, DockAreaLayout>,
) {
    let persisted_view = if use_persisted {
        Some(WorkspaceViewState::load())
    } else {
        None
    };
    initial_workspace_states_with_view(
        wb_doc,
        requested_mode,
        requested_preset,
        requested_panel,
        developer_mode,
        use_persisted,
        persisted_view.as_ref(),
    )
}

pub fn initial_workspace_states_with_view(
    wb_doc: &Value,
    requested_mode: Option<&str>,
    requested_preset: Option<&str>,
    requested_panel: Option<&str>,
    developer_mode: bool,
    use_persisted: bool,
    persisted_view: Option<&WorkspaceViewState>,
) -> (
    String,
    BTreeMap<String, String>,
    BTreeMap<String, DockAreaLayout>,
) {
    let workspaces = wb_doc["workspaces"].as_array().cloned().unwrap_or_default();
    let allowed = |w: &Value| developer_mode || w["developerOnly"] != true;
    let mut active_ws = workspaces
        .iter()
        .find(|w| allowed(w))
        .or_else(|| workspaces.first())
        .and_then(|w| w["id"].as_str())
        .unwrap_or("operate")
        .to_owned();

    if let Some(req) = requested_mode {
        let mapped = if req == "scope" {
            crate::ui::workbench::panels::find(wb_doc, "oscilloscope", req)
                .map_or(req, |v| v.workspace)
        } else {
            req
        };
        if workspaces
            .iter()
            .any(|w| w["id"].as_str() == Some(mapped) && allowed(w))
        {
            active_ws = mapped.to_owned();
        }
    }

    let persisted_raw = if use_persisted {
        StudioPaths::load_dock_layouts()
    } else {
        json!({})
    };
    if requested_mode.is_none()
        && let Some(saved_ws) = persisted_view.and_then(|v| v.active_workspace.as_deref())
        && workspaces
            .iter()
            .any(|w| w["id"].as_str() == Some(saved_ws) && allowed(w))
    {
        active_ws = saved_ws.to_owned();
    }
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
                if let Some(req_p) = requested_panel
                    && ws["pages"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|p| p["id"].as_str() == Some(req_p)))
                {
                    def_page = req_p.to_owned();
                } else if requested_panel.is_none()
                    && let Some(saved_p) = persisted_view
                        .and_then(|v| v.active_pages.get(&ws_id))
                        .map(String::as_str)
                    && ws["pages"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|p| p["id"].as_str() == Some(saved_p)))
                {
                    def_page = saved_p.to_owned();
                }
                active_pages.insert(ws_id.clone(), def_page);
                if let Some(preset_id) = ws["defaultPreset"].as_str()
                    && let Some(layout) = find_dock_preset_layout(ws, preset_id)
                {
                    dock_layouts.insert(ws_id, layout);
                }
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
                        .map(|st| {
                            let layout = DockAreaLayout::from_state(&st, &mut PanelKeys);
                            strip_transient_panels(
                                &layout,
                                ws["panels"].as_array().map(Vec::as_slice),
                            )
                        })
                        .filter(|layout| layout_matches_workspace(layout, ws))
                        .unwrap_or(from_preset)
                };
                dock_layouts.insert(ws_id, layout);
            }
            _ => {
                if let Some(preset_id) = ws["defaultPreset"].as_str()
                    && let Some(layout) = find_dock_preset_layout(ws, preset_id)
                {
                    dock_layouts.insert(ws_id, layout);
                }
            }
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
        let cleaned = strip_transient_panels(layout, None);
        if let Ok(val) = serde_json::to_value(cleaned.to_state(&PanelKeys)) {
            map.insert(ws_id.clone(), val);
        }
    }
    StudioPaths::save_dock_layouts(&Value::Object(map));
}

fn panel_placement(doc: &Value, ws_spec: Option<&Value>, panel_id: &str) -> DockPlacement {
    let parse = |s: &str| match s {
        "left" => DockPlacement::Left,
        "right" => DockPlacement::Right,
        "bottom" => DockPlacement::Bottom,
        _ => DockPlacement::Center,
    };
    if let Some(ws) = ws_spec {
        if let Some(p) = crate::ui::workbench::panels::dock_panels(doc, ws)
            .iter()
            .find(|p| p["id"].as_str() == Some(panel_id))
            .and_then(|p| p["placement"].as_str())
        {
            return parse(p);
        }
        if let Some(def) = ws["defaultDockPlacement"].as_str() {
            return parse(def);
        }
        if ws["kind"].as_str() != Some("dock_area") {
            if is_history_scope_id(panel_id) {
                return DockPlacement::Bottom;
            }
            return DockPlacement::Right;
        }
    }
    DockPlacement::Center
}

impl StudioCtx {
    pub fn persist_workspace_dock_layouts(&self, layouts: &BTreeMap<String, DockAreaLayout>) {
        if self.headless {
            return;
        }
        let wb = self.workbench.get_untracked();
        let filtered: BTreeMap<String, DockAreaLayout> = layouts
            .iter()
            .filter(|(ws_id, _)| {
                wb["workspaces"]
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|w| w["id"].as_str() == Some(ws_id.as_str()))
                    })
                    .is_some_and(|w| {
                        w["persistLayout"] != false
                            && (w["kind"] == "dock_area" || w["persistLayout"] == true)
                    })
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        persist_dock_layouts(&filtered);
    }

    pub fn floating_panel_ids(&self) -> Vec<String> {
        self.floating_panels.get_untracked().into_keys().collect()
    }

    pub fn navigate_page(&self, workspace_opt: Option<&str>, page_id: &str) {
        let ws_id = workspace_opt
            .map(str::to_owned)
            .unwrap_or_else(|| self.active_workspace.get_untracked());
        if !self.workspace_allowed(&ws_id) {
            return;
        }
        if self.active_workspace.get_untracked() != ws_id {
            self.active_workspace.set(ws_id.clone());
        }
        let mut collapsed = self.nav_collapsed.get_untracked();
        if !collapsed.is_empty() {
            let wb = self.workbench.get_untracked();
            if let Some(title) = wb["workspaces"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|w| w["id"].as_str() == Some(ws_id.as_str()))
                .and_then(|w| w["groups"].as_array())
                .into_iter()
                .flatten()
                .find(|g| {
                    g["items"].as_array().is_some_and(|items| {
                        items.iter().any(|it| it["id"].as_str() == Some(page_id))
                    })
                })
                .and_then(|g| g["title"].as_str())
                .filter(|t| !t.is_empty())
                && collapsed.remove(&format!("page:{title}"))
            {
                self.nav_collapsed.set(collapsed);
            }
        }
        let mut pages = self.active_pages.get_untracked();
        pages.insert(ws_id, page_id.to_owned());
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
        let wb = self.workbench.get_untracked();
        let ws_spec = wb["workspaces"].as_array().and_then(|arr| {
            arr.iter()
                .find(|w| w["id"].as_str() == Some(cur_ws.as_str()))
        });
        let placement = panel_placement(&wb, ws_spec, panel_id);
        let pid = PanelId::new(panel_id.to_owned());
        let size = match placement {
            DockPlacement::Left | DockPlacement::Right => Some(px(420.0)),
            DockPlacement::Bottom => {
                if is_history_scope_id(panel_id) {
                    Some(px(420.0))
                } else {
                    Some(px(220.0))
                }
            }
            DockPlacement::Center => None,
        };

        let dock_ref = self.dock_ref;
        if has && (switched || dock_ref.api::<DockAreaApi>().is_none()) {
            let mut map = self.dock_layouts.get_untracked();
            if let Some(layout) = map.get_mut(&cur_ws)
                && activate_panel_in_layout(layout, panel_id)
            {
                self.dock_layouts.set(map);
            }
        }
        let run_op = move || {
            if let Some(api) = dock_ref.api::<DockAreaApi>() {
                if has {
                    api.select_panel(pid);
                } else {
                    api.add_panel(pid, Some(placement), size);
                }
            }
        };
        if switched {
            set_timeout(Duration::from_millis(25), run_op);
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
            self.persist_workspace_dock_layouts(&map);
            self.dock_layouts.set(map);
        }
    }

    pub(super) fn replace_workbench(&self, loaded: crate::ui::workbench::LoadedWorkbench) {
        let current = self.workbench.get_untracked();
        let doc = loaded.doc;
        if current["workspaces"] != doc["workspaces"] {
            let active = self.active_workspace.get_untracked();
            let (workspace, pages, mut layouts) = initial_workspace_states_for_mode(
                &doc,
                Some(&active),
                None,
                None,
                self.developer_mode.get_untracked(),
            );
            let existing = self.dock_layouts.get_untracked();
            for ws in doc["workspaces"].as_array().into_iter().flatten() {
                if ws["kind"] != "dock_area"
                    && let Some(id) = ws["id"].as_str()
                    && let Some(prev) = existing.get(id)
                {
                    layouts.insert(id.to_owned(), prev.clone());
                }
            }
            self.active_workspace.set(workspace);
            self.active_pages.set(pages);
            self.dock_layouts.set(layouts);
            self.media_panel.set(String::new());
        }
        if current["uiState"] != doc["uiState"] {
            self.ui_state.set(Rc::new(initial_ui_state(&doc)));
        }
        self.workbench_path.set(loaded.workbench_path);
        self.workbench.set(Rc::new(doc));
    }

    pub fn reload_workbench_for_project_path(&self, proj_path_str: &str) {
        let p = Path::new(proj_path_str);
        let wb = sibling_workbench_for_project(p);
        if self.is_booting() && self.workbench_path.get_untracked().is_some() {
            return;
        }
        if self.workbench_path.get_untracked() != wb {
            self.replace_workbench(load_workbench(wb.as_deref(), Some(p), None));
        }
    }
}

pub fn initial_ui_state(doc: &Value) -> Value {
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
            .all(|id| crate::ui::workbench::panels::resolve(panels, id).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn strip_transient_panels_removes_workflow_scopes_and_keeps_numbered_scopes() {
        let ws_panels = vec![
            json!({"id":"op::scope","blocks":[{"kind":"oscilloscope"}]}),
            json!({"id":"op::control"}),
        ];
        let mut layout = build_dock_layout_from_json(&json!({
            "left": { "size": 300, "root": { "kind": "tabs", "panels": ["op::control"] } },
            "center": { "kind": "tabs", "panels": ["op::scope", "op::scope:2", "op::scope:electrical_zero"] },
            "right": { "size": 300, "root": { "kind": "tabs", "panels": ["op::scope:friction_id"] } }
        }));
        if let DockNode::Tabs { active_index, .. } = &mut layout.center {
            *active_index = 2;
        }
        let cleaned = strip_transient_panels(&layout, Some(&ws_panels));
        assert!(layout_has_panel(&cleaned, "op::scope"));
        assert!(layout_has_panel(&cleaned, "op::scope:2"));
        assert!(layout_has_panel(&cleaned, "op::control"));
        assert!(!layout_contains_panel(
            &cleaned,
            "op::scope:electrical_zero"
        ));
        assert!(!layout_contains_panel(&cleaned, "op::scope:friction_id"));
        assert!(cleaned.right.is_none());
        fn first_tabs(node: &DockNode) -> Option<(&[PanelId], usize)> {
            match node {
                DockNode::Tabs {
                    panels,
                    active_index,
                    ..
                } => Some((panels, *active_index)),
                DockNode::Split { children, .. } => children.iter().find_map(first_tabs),
            }
        }
        let (panels, active_index) = first_tabs(&cleaned.center).expect("tabs in center");
        assert_eq!(panels.len(), 2);
        assert!(active_index < panels.len());

        let cleaned_for_save = strip_transient_panels(&layout, None);
        assert!(layout_has_panel(&cleaned_for_save, "op::scope"));
        assert!(layout_has_panel(&cleaned_for_save, "op::scope:2"));
        assert!(!layout_contains_panel(
            &cleaned_for_save,
            "op::scope:electrical_zero"
        ));
        assert!(!layout_contains_panel(
            &cleaned_for_save,
            "op::scope:friction_id"
        ));
        assert!(cleaned_for_save.right.is_none());
    }

    #[test]
    fn persisted_view_state_restores_workspace_and_pages_respecting_developer_mode() {
        let wb = json!({
            "workspaces": [
                {
                    "id": "operate",
                    "kind": "dock_area",
                    "defaultPreset": "standard",
                    "presets": [{"id": "standard", "layout": {"center": {"kind": "tabs", "panels": ["op::scope"]}}}]
                },
                {
                    "id": "configure",
                    "kind": "sidebar_pages",
                    "developerOnly": true,
                    "defaultPage": "overview",
                    "pages": [{"id": "overview"}, {"id": "delivery"}]
                }
            ]
        });
        let mut pages = BTreeMap::new();
        pages.insert("configure".into(), "delivery".into());
        let saved = WorkspaceViewState {
            active_workspace: Some("configure".into()),
            active_pages: pages,
            ..WorkspaceViewState::default()
        };

        let (ws_user, pages_user, _) =
            initial_workspace_states_with_view(&wb, None, None, None, false, false, Some(&saved));
        assert_eq!(ws_user, "operate");
        assert_eq!(
            pages_user.get("configure").map(String::as_str),
            Some("delivery")
        );

        let (ws_dev, pages_dev, _) =
            initial_workspace_states_with_view(&wb, None, None, None, true, false, Some(&saved));
        assert_eq!(ws_dev, "configure");
        assert_eq!(
            pages_dev.get("configure").map(String::as_str),
            Some("delivery")
        );
    }
}
