use super::*;

impl StudioCtx {
    pub(crate) fn device_status_shown(&self) -> bool {
        let doc = self.workbench.get_untracked();
        let active = self.active_workspace.get_untracked();
        let Some(target) = crate::ui::workbench::panels::find(&doc, "device_status", &active)
        else {
            return false;
        };
        match target.tab() {
            Some((key, value)) => self.ui_state.get_untracked()[key] == *value,
            None => {
                target.workspace == active
                    && self
                        .dock_layouts
                        .get_untracked()
                        .get(&active)
                        .is_some_and(|l| layout_has_panel(l, target.id))
            }
        }
    }

    pub fn show_device_status(&self, show: bool) {
        let doc = self.workbench.get_untracked();
        let active = self.active_workspace.get_untracked();
        let Some(target) = crate::ui::workbench::panels::find(&doc, "device_status", &active)
        else {
            return;
        };
        if show {
            self.focus_or_open_dock_panel(Some(target.workspace), target.id);
        }
        if let Some((key, value)) = target.tab() {
            let mut state = self.ui_state.get_untracked();
            if show {
                state[key] = value.clone();
            } else if state[key] == *value {
                state[key] = doc["uiState"][key].clone();
            }
            self.ui_state.set(state);
        } else if !show
            && target.workspace == active
            && let Some(api) = self.dock_ref.api::<DockAreaApi>()
        {
            api.remove_panel(PanelId::new(target.id.to_owned()));
        }
    }

    pub fn execute_action(&self, spec: &Value, current_value: Value, picked_path: Option<String>) {
        if spec.is_null() {
            return;
        }
        let kind = spec["action"].as_str().unwrap_or("");
        match kind {
            "set_ui" | "toggle_ui" => {
                let Some(key) = spec["key"].as_str() else {
                    return;
                };
                let mut cur = self.ui_state.get_untracked();
                if !cur.is_object() {
                    cur = json!({});
                }
                cur[key] = if kind == "toggle_ui" {
                    Value::Bool(cur[key] != true)
                } else {
                    self.with_data_untracked(|dc| {
                        dc.materialize_params(
                            &spec["value"],
                            &current_value,
                            picked_path.as_deref(),
                        )
                    })
                };
                self.ui_state.set(cur);
            }
            "switch_workspace" => {
                if let Some(ws) = spec["workspace"].as_str()
                    && self.workspace_allowed(ws)
                {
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
                    let doc = self.workbench.get_untracked();
                    if panel == "op::connection"
                        && crate::ui::workbench::panels::workspace_of(&doc, panel).is_none()
                    {
                        self.connection_prompt.set(None);
                        self.show_remote_collab.set(false);
                        self.show_connection_settings.set(true);
                        self.guide.hit(&format!("open:{panel}"));
                        return;
                    }
                    let active = self.active_workspace.get_untracked();
                    let stay_in_active = ws_opt.is_some_and(|w| w != active) && {
                        doc["workspaces"]
                            .as_array()
                            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&active)))
                            .is_some_and(|ws| {
                                crate::ui::workbench::panels::dock_panels(&doc, ws)
                                    .iter()
                                    .any(|p| p["id"].as_str() == Some(panel))
                            })
                    };
                    let target_ws = if stay_in_active {
                        Some(active.as_str())
                    } else {
                        ws_opt
                    };
                    self.focus_or_open_dock_panel(target_ws, panel);
                    self.guide.hit(&format!("open:{panel}"));
                }
            }
            "new_scope_panel" => {
                self.open_scope_panel();
            }
            "toggle_panel" => {
                let ws_id = spec["workspace"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| self.active_workspace.get_untracked());
                if let Some(panel) = spec["panel"].as_str() {
                    let is_active_ws = ws_id == self.active_workspace.get_untracked();
                    let has = is_active_ws
                        && self
                            .dock_layouts
                            .get_untracked()
                            .get(&ws_id)
                            .is_some_and(|l| layout_has_panel(l, panel));
                    if has {
                        if let Some(api) = self.dock_ref.api::<DockAreaApi>() {
                            api.remove_panel(PanelId::new(panel.to_owned()));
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
                let next =
                    AppearanceMode::from_action_str(spec["mode"].as_str().unwrap_or("system"));
                self.set_appearance_mode(next);
            }
            "set_display_units" => {
                let next = crate::ui::state::DisplayUnits::from_action_str(
                    spec["unit"].as_str().unwrap_or("rad"),
                );
                self.set_display_units(next);
            }
            "toggle_developer_mode" => self.toggle_developer_mode(),
            "guide" => self.guide_action(spec["step"].as_str().unwrap_or("start")),
            "open_updates" => self.show_updates.set(true),
            "open_components" => {
                if self.developer_mode.get_untracked() {
                    self.show_components.set(true);
                }
            }
            "open_connection_settings" => {
                self.connection_prompt.set(None);
                self.show_remote_collab.set(false);
                self.show_connection_settings.set(true);
            }
            "toggle_connection_settings" => {
                let next = !self.show_connection_settings.get_untracked();
                if next {
                    self.connection_prompt.set(None);
                    self.show_remote_collab.set(false);
                }
                self.show_connection_settings.set(next);
            }
            "open_remote_collab" => {
                self.connection_prompt.set(None);
                self.show_connection_settings.set(false);
                self.show_remote_collab.set(true);
            }
            "toggle_remote_collab" => {
                let next = !self.show_remote_collab.get_untracked();
                if next {
                    self.connection_prompt.set(None);
                    self.show_connection_settings.set(false);
                }
                self.show_remote_collab.set(next);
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
            "invoke" => {
                let service = spec["service"].as_str().unwrap_or("rtcode");
                let method = spec["method"].as_str().unwrap_or("");
                let toast = spec["toast"].as_str();
                let params = self.with_data_untracked(|dc| {
                    dc.materialize_params(&spec["params"], &current_value, picked_path.as_deref())
                });
                match service {
                    "rtcode" if method == "project.build" || method == "project.generate" => {
                        self.generate_or_build(method == "project.build", params["full"] == true)
                    }
                    "rtcode" => self.call_rtcode(method, params, toast),
                    "rtlink" => self.call_rtlink(method, params, toast),
                    "rtscope" => {
                        if method.is_empty() || method == "scope.configure" {
                            self.call_rtscope(params);
                        } else {
                            self.call_rtscope_action(method, params, toast);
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
            "project_generate" => self.generate_or_build(false, false),
            "project_build" => self.generate_or_build(true, spec["full"] == true),
            "capture_screenshot" => crate::ui::shell::capture::take_screenshot(self),
            "toggle_screen_recording" => crate::ui::shell::capture::toggle_recording(self),
            _ => {}
        }
    }
}
