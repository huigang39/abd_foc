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
                for (new_pid, after_pid) in
                    [("op::gravity", "op::sdo"), ("op::midi", "op::gravity")]
                {
                    if layout_has_panel(&from_preset, new_pid)
                        && !layout_has_panel(&layout, new_pid)
                    {
                        fn insert_center_tab(
                            node: &mut DockNode,
                            new_pid: &'static str,
                            after_pid: &str,
                        ) -> bool {
                            match node {
                                DockNode::Tabs { panels, .. } => {
                                    let pos = panels
                                        .iter()
                                        .position(|p| p.as_str() == after_pid)
                                        .or_else(|| {
                                            panels.iter().position(|p| p.as_str() == "op::sdo")
                                        })
                                        .map(|i| i + 1)
                                        .unwrap_or(panels.len());
                                    panels.insert(pos, PanelId::new(new_pid));
                                    true
                                }
                                DockNode::Split { children, .. } => children
                                    .iter_mut()
                                    .rev()
                                    .any(|c| insert_center_tab(c, new_pid, after_pid)),
                            }
                        }
                        let _ = insert_center_tab(&mut layout.center, new_pid, after_pid);
                    }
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

impl StudioCtx {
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

        self.scope_selections
            .borrow_mut()
            .insert(next_id.clone(), ScopeSelection::default());
        self.media_panel.set(next_id.clone());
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
            self.workbench.set(Rc::new(loaded.doc));
        }
    }
}

fn collect_active_media(node: &DockNode, ids: &mut Vec<String>) {
    match node {
        DockNode::Tabs {
            panels,
            active_index,
            ..
        } => {
            if let Some(id) = panels.get(*active_index).map(|p| p.as_str())
                && (id == "op::midi" || id == "op::scope" || id.starts_with("op::scope:"))
            {
                ids.push(id.to_owned());
            }
        }
        DockNode::Split { children, .. } => {
            for child in children {
                collect_active_media(child, ids);
            }
        }
    }
}

impl StudioCtx {
    pub(crate) fn active_scope(&self) -> Option<String> {
        let layouts = self.dock_layouts.get();
        let layout = layouts.get("operate")?;
        let mut ids = Vec::new();
        collect_active_media(&layout.center, &mut ids);
        for region in [&layout.left, &layout.right, &layout.bottom]
            .into_iter()
            .flatten()
        {
            if region.open != Some(false) {
                collect_active_media(&region.layout, &mut ids);
            }
        }
        let preferred = self.media_panel.get();
        ids.retain(|id| id.starts_with("op::scope"));
        ids.iter()
            .find(|id| **id == preferred)
            .cloned()
            .or_else(|| ids.into_iter().next())
    }

    pub(crate) fn bind_playback_key(&self) {
        let ctx = self.clone();
        effect(move || {
            if ctx.show_exit_modal.get()
                || ctx.show_tools_modal.get()
                || ctx.notification_detail.get().is_some()
            {
                return;
            }
            let docks = ctx.dock_layouts.get();
            let Some(layout) = docks.get(&ctx.active_workspace.get()) else {
                return;
            };
            let mut ids = Vec::new();
            collect_active_media(&layout.center, &mut ids);
            for region in [&layout.left, &layout.right, &layout.bottom]
                .into_iter()
                .flatten()
            {
                if region.open != Some(false) {
                    collect_active_media(&region.layout, &mut ids);
                }
            }
            let preferred = ctx.media_panel.get();
            let Some(panel) = ids
                .iter()
                .find(|id| **id == preferred)
                .or_else(|| ids.first())
                .cloned()
            else {
                return;
            };
            let target = ctx.clone();
            on_key_with(
                "space",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    over_focused: nsh_core::keymap::OverFocused::Pointer,
                    ..Default::default()
                },
                move |_| {
                    if panel == "op::midi" {
                        let state = target.link_fast.get_untracked();
                        if state["connected"] == true && state["midi"]["playing"] == true {
                            target.call_rtlink("midi.toggle_play", json!({}), None);
                        }
                    } else if let Some(command) =
                        target.scope_controls.borrow().get(&panel).cloned()
                    {
                        let _ = command(&json!({"op":"toggle_pause"}));
                    }
                },
            );
        });
    }
}
