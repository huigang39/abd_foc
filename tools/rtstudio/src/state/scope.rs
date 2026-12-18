use super::*;

impl StudioCtx {
    pub(crate) fn load_scope_display() -> (bool, PositionView) {
        let doc = std::fs::read(ToolPathsConfig::config_dir().join("scope.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_default();
        (
            doc["showValueLabels"].as_bool().unwrap_or(true),
            PositionView::from_settings(&doc["singleTurn"]),
        )
    }

    pub fn set_scope_value_labels(&self, show: bool) {
        if self.scope_value_labels.get_untracked() != show {
            self.scope_value_labels.set(show);
            self.save_scope_display();
        }
    }

    pub(crate) fn set_single_turn(&self, axis: &str, enabled: bool) {
        let mut view = self.position_view.get_untracked();
        if view.set(axis, enabled) {
            self.position_view.set(view);
            self.save_scope_display();
        }
    }

    fn save_scope_display(&self) {
        let dir = ToolPathsConfig::config_dir();
        let settings = json!({
            "showValueLabels": self.scope_value_labels.get_untracked(),
            "singleTurn": self.position_view.get_untracked()
        });
        if let Err(e) = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(dir.join("scope.json"), settings.to_string()))
        {
            self.push_toast("warning", "未能保存示波器显示设置", e.to_string());
        }
    }

    pub fn reset_scope(&self) {
        self.scope_selections.borrow_mut().clear();
        self.scope_groups.borrow_mut().clear();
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

fn next_scope_id(layout: Option<&DockAreaLayout>, base: &str) -> Option<String> {
    (1..=32)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base}:{n}")
            }
        })
        .find(|id| !layout.is_some_and(|l| layout_has_panel(l, id)))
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
        let panel = next_scope_id(layouts.get(&workspace), &base).ok_or("示波器面板已达上限")?;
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
        assert!(next_scope_id(Some(&layout), "plot").is_none());
        assert_eq!(
            next_scope_id(Some(&layout), "other").as_deref(),
            Some("other")
        );
    }
}
