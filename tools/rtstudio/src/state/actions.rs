use super::*;

impl StudioCtx {
    pub fn show_device_status(&self, show: bool) {
        let mut state = self.ui_state.get_untracked();
        if show {
            self.focus_or_open_dock_panel(Some("operate"), "op::control");
            state["control_tab"] = json!("status");
        } else if state["control_tab"] == "status" {
            state["control_tab"] = json!("motion");
        }
        self.ui_state.set(state);
    }

    pub fn execute_action(&self, spec: &Value, current_value: Value, picked_path: Option<String>) {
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
                self.show_device_status(true);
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
                self.spawn_task(async move {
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
                    "rtcode" if method == "project.build" || method == "project.generate" => {
                        self.generate_or_build(method == "project.build")
                    }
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
            "project_open" => {
                if let Some(path) = picked_path.as_deref().or_else(|| spec["path"].as_str()) {
                    self.call_rtcode("project.open", json!({"path":path}), None);
                } else {
                    self.open_project_dialog();
                }
            }
            "project_save" => self.save_project(false),
            "project_generate" => self.generate_or_build(false),
            "project_build" => self.generate_or_build(true),
            _ => {}
        }
    }
}
