use super::*;
use crate::ui::workbench::resolve_selection;
use std::sync::mpsc::Sender;

type ProjectRequestResult = (
    Value,
    Option<crate::ui::workbench::LoadedWorkbench>,
    Option<Value>,
    Option<Value>,
);

fn execute_project_request(
    orch: &SharedOrchestrator,
    method: &str,
    mut params: Value,
    opening: bool,
    sync: bool,
    was_unsaved: bool,
) -> Result<ProjectRequestResult, String> {
    let wb = if opening {
        let path = params["path"].as_str().ok_or("请选择工程文件")?;
        let loaded = resolve_selection(Path::new(path))?;
        params = json!({"path":loaded.project_path,"syncProfiles":false,"allowMissingSdk":true});
        Some(loaded)
    } else {
        None
    };
    let mut state = orch.call("rtcode", method, params)?;
    if state["state"].is_object() {
        state = state["state"].take();
    }
    if was_unsaved && let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
        let mut load_params = json!({"profile": prof, "background": true});
        if let Ok(sp) = orch.call("rtcode", "project.scope_profile", json!({})) {
            load_params["scopeProfile"] = sp;
        }
        let _ = orch.call("rtlink", "device.load_description", load_params);
    }
    let (link, scope) = if sync {
        sync_profiles(orch)
    } else {
        (None, None)
    };
    Ok((state, wb, link, scope))
}

fn sync_profiles(orch: &SharedOrchestrator) -> (Option<Value>, Option<Value>) {
    let sprof = orch.call("rtcode", "project.scope_profile", json!({})).ok();
    if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
        let mut load_params = json!({"profile": prof});
        if let Some(ref sp) = sprof {
            load_params["scopeProfile"] = sp.clone();
        }
        let _ = orch.call("rtlink", "device.load_description", load_params);
    }
    let link = orch.call("rtlink", "device.query", json!({})).ok();
    let keep_external_scope = link.as_ref().is_some_and(|l| {
        let state = l.get("state").unwrap_or(l);
        (state["connected"] == true && state["deviceCapabilities"]["isExternal"] == true)
            || state["transport"] == "serial"
    });
    if !keep_external_scope && let Some(sprof) = sprof {
        let _ = orch.call(
            "rtscope",
            "scope.configure",
            json!({"action": "apply_profile", "profile": sprof}),
        );
    }
    let scope = orch.call("rtscope", "scope.read", json!({})).ok();
    (link, scope)
}

impl StudioCtx {
    fn sync_rebuild_notice(&self, configuration_changed: bool) {
        let pending = configuration_changed || self.firmware_changed.get_untracked();
        if pending == self.rebuild_pending.get_untracked() {
            return;
        }
        self.rebuild_pending.set(pending);
        if pending {
            self.push_keyed_toast(REBUILD_NOTICE_KEY, "warning", REBUILD_NOTICE, "");
        } else {
            self.resolve_keyed_notification(REBUILD_NOTICE_KEY);
        }
    }

    fn reset_rebuild_notice(&self) {
        self.firmware_changed.set(false);
        self.sync_rebuild_notice(false);
    }

    pub fn mark_firmware_changed(&self) {
        self.firmware_changed.set(true);
        self.rebuild_pending.set(true);
        self.push_keyed_toast(
            REBUILD_NOTICE_KEY,
            "warning",
            "源码库被修改",
            "请重新构建固件",
        );
    }

    fn apply_profiles(&self, link: Option<Value>, scope: Option<Value>, reset: bool) {
        if let Some(link) = link {
            self.apply_rtlink_payload(link, None);
        }
        if let Some(scope) = scope {
            if reset {
                self.reset_scope();
            }
            self.scope_frame.set(Rc::new(scope));
        }
    }

    pub fn apply_rtcode_payload(&self, mut raw: Value) {
        let next = if raw["state"].is_object() {
            raw["state"].take()
        } else {
            raw
        };
        let prev_path = self.code_state.get_untracked()["projectPath"].clone();
        if prev_path != next["projectPath"] {
            self.fault_expanded.set(Default::default());
        }
        if let Some(path) = next["projectPath"].as_str()
            && prev_path != path
        {
            self.reload_workbench_for_project_path(path);
        }
        if let Some(pending) = next["rebuildPending"].as_bool() {
            self.sync_rebuild_notice(pending);
        }
        self.code_state.set(Rc::new(next));
    }

    pub fn call_rtcode(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        self.request_project(method, params, toast_msg, None, None);
    }

    pub fn save_project(&self, quit_after: bool) {
        self.save_project_then(quit_after.then_some(PendingUnsavedAction::Quit));
    }

    pub fn save_project_then(&self, after_save: Option<PendingUnsavedAction>) {
        self.request_project("project.save", json!({}), None, after_save, None);
    }

    pub fn run_unsaved_action(&self, action: PendingUnsavedAction) {
        match action {
            PendingUnsavedAction::Quit => self.shutdown_and_quit(),
            PendingUnsavedAction::OpenWorkspace(stem) => {
                self.call_rtcode(
                    "project.mutate",
                    json!({"op": "open_workspace_project", "stem": stem}),
                    None,
                );
            }
            PendingUnsavedAction::OpenPath(path) => {
                self.call_rtcode("project.open", json!({"path": path}), None);
            }
            PendingUnsavedAction::OpenDialog => self.open_project_dialog_now(),
            PendingUnsavedAction::NewProject => {
                self.call_rtcode("project.new", json!({}), None);
            }
        }
    }

    pub fn confirm_or_run_unsaved_action(&self, action: PendingUnsavedAction) {
        if self.has_unsaved_changes() {
            self.pending_unsaved_action.set(Some(action));
            return;
        }
        self.run_unsaved_action(action);
    }

    pub fn new_project(&self) {
        self.confirm_or_run_unsaved_action(PendingUnsavedAction::NewProject);
    }

    pub fn open_project_dialog(&self) {
        self.confirm_or_run_unsaved_action(PendingUnsavedAction::OpenDialog);
    }

    fn open_project_dialog_now(&self) {
        let ctx = self.clone();
        self.spawn_task(async move {
            let mut dialog = OpenDialog::files().title("打开工程");
            #[cfg(windows)]
            {
                dialog = dialog.filter(FileFilter::new("RTCode 工程", ["rtcode.json"]));
            }
            dialog = dialog.filter(FileFilter::new("所有 JSON 文件", ["json"]));
            if let Some(dir) = ctx.code_state.get_untracked()["projectPath"]
                .as_str()
                .and_then(|p| Path::new(p).parent())
                .and_then(Path::parent)
                && dir.file_name().is_some_and(|s| s == "projects")
            {
                dialog = dialog.directory(dir);
            }
            match pick_paths(dialog).await {
                Ok(Some(files)) => {
                    if let Some(path) = files.first() {
                        ctx.call_rtcode("project.open", json!({"path":path}), None);
                    }
                }
                Ok(None) => {}
                Err(e) => ctx.push_toast("danger", "无法选择工程", e),
            }
        });
    }
}

pub struct DeferredProjectEdit {
    pub method: String,
    pub params: Value,
    pub key: String,
    pub sync: bool,
    pub toast: Option<String>,
    pub after_save: Option<PendingUnsavedAction>,
    pub reply: Option<Sender<Value>>,
}

fn is_project_switching_job(job: &str) -> bool {
    matches!(job, "正在打开工程..." | "正在创建工程...")
}

fn mutation_requires_sync(method: &str, params: &Value) -> bool {
    method == "project.mutate"
        && params["op"].as_str().is_some_and(|op| {
            op == "open_workspace_project"
                || crate::ui::extension::current()
                    .sync_operations
                    .contains(&op)
        })
}

impl StudioCtx {
    pub fn discard_deferred_project_edits(&self) {
        let dropped: Vec<_> = self.deferred_project_edits.borrow_mut().drain(..).collect();
        if dropped.is_empty() {
            return;
        }
        self.finish_keyed_toast(
            "config:deferred",
            "warning",
            "工程已切换",
            "暂存的配置修改已取消",
        );
        for item in dropped {
            if let Some(tx) = item.reply {
                let _ = tx.send(json!({"ok":false,"error":"工程已切换, 暂存的配置修改已取消"}));
            }
        }
    }

    pub fn flush_deferred_project_edits(&self) {
        if self.active_job.get_untracked().is_some() {
            return;
        }
        let batch: Vec<_> = self.deferred_project_edits.borrow_mut().drain(..).collect();
        if batch.is_empty() {
            return;
        }
        let count = batch.len();
        self.pending_edits.update(|pending| *pending += count);
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            let mut results = Vec::with_capacity(count);
            let mut applied_any = false;
            let mut need_sync = false;
            let mut last_state: Option<Value> = None;
            let mut last_wb = None;
            let mut last_link: Option<Value> = None;
            let mut last_scope: Option<Value> = None;
            let mut after_save: Option<PendingUnsavedAction> = None;

            let executed = blocking(move || {
                let mut outcomes = Vec::with_capacity(batch.len());
                let mut any_ok = false;
                for item in batch {
                    let res = execute_project_request(
                        &orch,
                        &item.method,
                        item.params,
                        false,
                        item.sync,
                        false,
                    );
                    if res.is_ok() {
                        any_ok = true;
                    }
                    outcomes.push((item.key, item.toast, item.after_save, item.reply, res));
                }
                let fallback = if !any_ok {
                    orch.call("rtcode", "project.state", json!({}))
                        .ok()
                        .map(|st| {
                            let (link, scope) = sync_profiles(&orch);
                            (st, link, scope)
                        })
                } else {
                    None
                };
                (outcomes, fallback)
            })
            .await;

            ctx.pending_edits
                .update(|pending| *pending = pending.saturating_sub(count));

            match executed {
                Ok((outcomes, fallback)) => {
                    let mut failed = 0usize;
                    for (key, toast, want_after, reply, res) in outcomes {
                        match res {
                            Ok((st, wb, link, scope)) => {
                                applied_any = true;
                                ctx.resolve_errors(&key);
                                if wb.is_some() {
                                    last_wb = wb;
                                }
                                if link.is_some() {
                                    last_link = link;
                                    need_sync = true;
                                }
                                if scope.is_some() {
                                    last_scope = scope;
                                    need_sync = true;
                                }
                                if st["projectName"].is_string() {
                                    last_state = Some(st);
                                }
                                if want_after.is_some() {
                                    after_save = want_after;
                                }
                                results.push((reply, Ok(toast.unwrap_or_default())));
                            }
                            Err(e) => {
                                failed += 1;
                                ctx.push_keyed_toast(&key, "danger", "配置操作失败", &e);
                                results.push((reply, Err(e)));
                            }
                        }
                    }
                    if let Some(loaded) = last_wb {
                        ctx.fault_expanded.set(Default::default());
                        ctx.replace_workbench(loaded);
                        if let Some(st) = last_state {
                            ctx.code_state.set(Rc::new(st));
                        }
                    } else if let Some(st) = last_state {
                        ctx.apply_rtcode_payload(st);
                    } else if let Some((st, link, scope)) = fallback {
                        ctx.apply_rtcode_payload(st);
                        ctx.apply_profiles(link, scope, true);
                    }
                    if need_sync {
                        ctx.apply_profiles(last_link, last_scope, true);
                    }
                    if applied_any && failed == 0 {
                        ctx.finish_keyed_toast(
                            "config:deferred",
                            "success",
                            "已应用暂存的配置修改",
                            format!("已保留并应用 {count} 项配置更改"),
                        );
                    } else if applied_any {
                        ctx.finish_keyed_toast(
                            "config:deferred",
                            "warning",
                            "部分暂存配置已应用",
                            format!("成功 {} 项, 失败 {failed} 项", count - failed),
                        );
                    } else {
                        ctx.finish_keyed_toast(
                            "config:deferred",
                            "danger",
                            "暂存的配置修改未通过校验",
                            format!("{failed} 项配置修改失败"),
                        );
                    }
                    let state = ctx.code_state.get_untracked();
                    for (reply, res) in results {
                        if let Some(tx) = reply {
                            let resp = match res {
                                Ok(message) => json!({
                                    "ok":true, "projectName":state["projectName"],
                                    "projectPath":state["projectPath"], "dirty":state["dirty"],
                                    "message":message
                                }),
                                Err(e) => json!({"ok":false,"error":e}),
                            };
                            let _ = tx.send(resp);
                        }
                    }
                    if applied_any
                        && failed == 0
                        && let Some(action) = after_save
                    {
                        ctx.run_unsaved_action(action);
                        return;
                    }
                }
                Err(_) => {
                    ctx.finish_keyed_toast("config:deferred", "danger", "配置任务异常退出", "");
                }
            }
            ctx.flush_deferred_project_edits();
        });
    }

    pub fn request_project(
        &self,
        method: &str,
        mut params: Value,
        toast: Option<&str>,
        after_save: Option<PendingUnsavedAction>,
        reply: Option<Sender<Value>>,
    ) {
        let mut method = method.to_owned();
        if method == "project.mutate"
            && params["op"] == "open_workspace_project"
            && let Some(path) =
                self.workspace_project_path(params["stem"].as_str().unwrap_or_default())
        {
            method = "project.open".into();
            params = json!({"path":path});
        }
        let importing = method.starts_with("components.");
        let edit =
            (method == "project.mutate" && !importing).then(|| Self::configuration_key(&params));
        if let Some(edit_key) = &edit {
            if let Some(active) = self.active_job.get_untracked() {
                if is_project_switching_job(&active) {
                    let msg = "请等待当前任务完成后再修改配置";
                    self.push_toast("warning", msg, "");
                    if let Some(tx) = reply {
                        let _ = tx.send(json!({"ok":false,"error":msg}));
                    }
                    return;
                }
                if self.indexed_field {
                    params["indexedField"] = json!(true);
                }
                let sync = mutation_requires_sync(&method, &params);
                self.deferred_project_edits
                    .borrow_mut()
                    .push_back(DeferredProjectEdit {
                        method,
                        params,
                        key: edit_key.clone(),
                        sync,
                        toast: toast.map(str::to_owned),
                        after_save,
                        reply,
                    });
                self.push_keyed_toast(
                    "config:deferred",
                    "info",
                    "已暂存配置修改",
                    "当前任务完成后将自动应用, 不会覆盖你的修改",
                );
                return;
            }
            if self.indexed_field {
                params["indexedField"] = json!(true);
            }
            self.pending_edits.update(|count| *count += 1);
        }
        let opening = method == "project.open";
        let saving = method == "project.save";
        let job = match method.as_str() {
            _ if importing => Some(match method.as_str() {
                "components.check" => ("job:import", "正在检查组件更新...", "检查更新失败"),
                "components.update" => ("job:import", "正在下载并校验组件...", "更新失败"),
                "components.switch" => ("job:import", "正在验证并切换组件...", "切换版本失败"),
                _ => ("job:import", "正在导入并校验...", "导入失败"),
            }),
            "project.open" => Some(("job:open", "正在打开工程...", "打开工程失败")),
            "project.save" => Some(("job:save", "正在保存工程...", "保存失败")),
            "project.new" => Some(("job:new", "正在创建工程...", "创建工程失败")),
            _ => None,
        };
        if let Some((key, title, _)) = job {
            if self.active_job.get_untracked().is_some() || self.is_booting() {
                let msg = "请等待当前任务完成后再操作工程";
                self.push_toast("warning", msg, "");
                if let Some(tx) = reply {
                    let _ = tx.send(json!({"ok":false,"error":msg}));
                }
                return;
            }
            self.active_job.set(Some(title.into()));
            self.push_keyed_toast(
                key,
                "loading",
                title,
                params["path"].as_str().unwrap_or_default(),
            );
        }
        let ok_msg = toast.map(str::to_owned);
        let was_unsaved = saving && self.code_state.get_untracked()["projectPath"].is_null();
        let sync =
            (job.is_some() && !saving && !importing) || mutation_requires_sync(&method, &params);
        let wait_edits = saving || opening || method == "project.new";
        let started = Instant::now();
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            if wait_edits && !ctx.edits_ready(started).await {
                if job.is_some() {
                    ctx.active_job.set(None);
                    ctx.flush_deferred_project_edits();
                }
                if let Some((key, _, fail_title)) = job {
                    ctx.push_keyed_toast(key, "danger", fail_title, "刚才的配置修改未通过校验");
                }
                if let Some(tx) = reply {
                    let _ = tx.send(json!({"ok":false,"error":"刚才的配置修改未通过校验"}));
                }
                return;
            }
            let creating = method == "project.new";
            let result = blocking(move || {
                execute_project_request(&orch, &method, params, opening, sync, was_unsaved)
            })
            .await
            .unwrap_or_else(|_| Err("工程任务异常退出".into()));
            if job.is_some() {
                ctx.active_job.set(None);
                if opening || creating {
                    ctx.discard_deferred_project_edits();
                } else {
                    ctx.flush_deferred_project_edits();
                }
            }
            if edit.is_some() {
                ctx.pending_edits.update(|count| *count -= 1);
            }
            let response = match result {
                Ok((st, wb, link, scope)) => {
                    if let Some(key) = &edit {
                        ctx.resolve_errors(key);
                    } else if opening || (job.is_some() && !saving && !importing) {
                        ctx.reset_rebuild_notice();
                    }
                    let imported = importing.then(|| st["lastBuildStatus"].as_str().unwrap_or("导入完成").to_owned());
                    let name = st["projectName"].as_str().unwrap_or("当前工程").to_owned();
                    let stale = edit.is_some()
                        && st["revision"].as_u64() < ctx.code_state.get_untracked()["revision"].as_u64();
                    if let Some(loaded) = wb {
                        ctx.fault_expanded.set(Default::default());
                        ctx.replace_workbench(loaded);
                        ctx.code_state.set(Rc::new(st));
                    } else if !stale && st["projectName"].is_string() {
                        ctx.apply_rtcode_payload(st);
                    }
                    if !stale {
                        ctx.apply_profiles(link, scope, !saving);
                    }
                    let message = if let Some(message) = imported {
                        message
                    } else if opening {
                        format!("已打开工程 {name}")
                    } else if saving {
                        "工程与配套 JSON 已保存".to_owned()
                    } else if job.is_some() {
                        "已创建新工程".to_owned()
                    } else {
                        ok_msg.unwrap_or_default()
                    };
                    if let Some((key, _, _)) = job {
                        ctx.finish_keyed_toast(key, "success", &message, if saving { &name } else { "" });
                    } else if !message.is_empty() {
                        ctx.push_toast("success", &message, "");
                    }
                    let state = ctx.code_state.get_untracked();
                    json!({
                        "ok":true, "projectName":state["projectName"],
                        "projectPath":state["projectPath"], "dirty":state["dirty"], "message":message
                    })
                }
                Err(e) => {
                    if opening && e.contains("组件管理") && ctx.developer_mode.get_untracked() {
                        ctx.show_components.set(true);
                    }
                    if let Some((key, _, failure)) = job {
                        ctx.finish_keyed_toast(key, "danger", failure, &e);
                    } else if let Some(key) = edit {
                        ctx.push_keyed_toast(&key, "danger", "配置操作失败", &e);
                    } else {
                        ctx.push_toast("danger", "配置操作失败", &e);
                    }
                    json!({"ok":false,"error":e})
                }
            };
            let run_after = if response["ok"] == true {
                after_save
            } else {
                None
            };
            if let Some(tx) = reply {
                let _ = tx.send(response);
            }
            if let Some(action) = run_after {
                ctx.run_unsaved_action(action);
            }
        });
    }

    pub fn workspace_project_path(&self, name: &str) -> Option<PathBuf> {
        self.code_state.get_untracked()["presets"]["workspaceProjects"]
            .as_array()?
            .iter()
            .find(|item| {
                item["value"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })?["path"]
            .as_str()
            .map(PathBuf::from)
    }

    pub fn configuration_key(params: &Value) -> String {
        let operation = params["op"].as_str().unwrap_or_default();
        let field = params["pointer"].as_str().unwrap_or_default();
        format!("config:{operation}:{field}")
    }

    pub(super) async fn edits_ready(&self, since: Instant) -> bool {
        while self.pending_edits.get_untracked() > 0 {
            nsh_core::element::timer(Duration::from_millis(10)).await;
        }
        !self.notifications.get_untracked().iter().any(|item| {
            item.active_error()
                && item.created_at >= since
                && item
                    .key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("config:"))
        })
    }

    pub fn generate_or_build(&self, compile: bool, full: bool) {
        if compile && self.code_state.get_untracked()["platformMissing"] == true {
            if self.developer_mode.get_untracked() {
                self.show_components.set(true);
            }
            self.push_toast("warning", "请先安装工程所需的 SDK", "");
            return;
        }
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let method = if compile {
            "project.build"
        } else {
            "project.generate"
        };
        let job_label = if compile && full {
            "正在全量编译..."
        } else if compile {
            "正在增量编译..."
        } else {
            "正在生成源码..."
        };
        let key = if compile { "job:build" } else { "job:generate" };
        let started = Instant::now();
        let Some(updates) = ctx.start_job(method, key, job_label) else {
            return;
        };
        self.spawn_task(async move {
            if !ctx.edits_ready(started).await {
                ctx.finish_job(key, "danger", "构建已取消", "刚才的配置修改未通过校验");
                return;
            }
            let res = blocking(move || {
                let mut out = orch.run_job(method, json!({"full": full}), &updates)?;
                let next_st = if out["state"].is_object() {
                    out["state"].take()
                } else {
                    orch.call("rtcode", "project.state", json!({}))?
                };
                let _ = updates.send(crate::ui::cli_client::JobUpdate {
                    percent: 99,
                    detail: "同步通信与示波器配置".into(),
                });
                let (link, scope) = sync_profiles(&orch);
                Ok::<_, String>((out, next_st, link, scope))
            })
            .await
            .unwrap_or_else(|_| Err("构建任务异常退出".into()));

            match res {
                Ok((out, st, link, scope)) => {
                    if compile {
                        ctx.reset_rebuild_notice();
                    }
                    if ctx.deferred_project_edits.borrow().is_empty() {
                        ctx.apply_rtcode_payload(st);
                        ctx.apply_profiles(link, scope, true);
                    }
                    let msg = out["title"]
                        .as_str()
                        .or_else(|| out["message"].as_str())
                        .unwrap_or(if compile {
                            "固件编译完成"
                        } else {
                            "代码生成完成"
                        });
                    ctx.finish_job(key, "success", msg, out["outputDir"].as_str().unwrap_or(""));
                }
                Err(e) => {
                    let title =
                        if ctx.code_state.get_untracked()["buildEnv"]["environmentError"] == e {
                            "构建环境检查未通过"
                        } else if compile {
                            "编译失败"
                        } else {
                            "生成失败"
                        };
                    let had_deferred = !ctx.deferred_project_edits.borrow().is_empty();
                    ctx.finish_job(key, "danger", title, e);
                    if !had_deferred {
                        let o2 = Arc::clone(&ctx.orch);
                        if let Ok(Ok(st)) =
                            blocking(move || o2.call("rtcode", "project.state", json!({}))).await
                        {
                            ctx.apply_rtcode_payload(st);
                        }
                    }
                }
            }
        });
    }
}

#[cfg(all(test, feature = "rtcode"))]
mod tests {
    use super::*;
    use crate::ui::cli_client::CliOrchestrator;

    #[test]
    fn saving_project_does_not_interrupt_active_command_dispatch() {
        let dir = crate::project_profiles::yita_dir();
        let proj = dir.join("YITA_100P_C.rtcode.json");
        let prof = dir.join("YITA_100P_C.rtlink.json");
        let orch: SharedOrchestrator =
            Arc::new(CliOrchestrator::for_test(Some(&proj), Some(&prof)));

        orch.call(
            "rtlink",
            "device.configure",
            json!({"transport": "virtual"}),
        )
        .unwrap();
        let connected = orch
            .call("rtlink", "device.connect", json!({"deviceSn": "SAVE-E2E"}))
            .unwrap();
        assert_eq!(connected["connected"], true);

        orch.call("rtlink", "device.enable", json!({})).unwrap();
        orch.call(
            "rtlink",
            "waveform.set",
            json!({"channel": "target", "patch": {"amplitude": 1.2, "frequencyHz": 2.0}}),
        )
        .unwrap();
        let started = orch
            .call("rtlink", "waveform.toggle", json!({"running": true}))
            .unwrap();
        assert_eq!(started["waveforms"]["running"], true);

        let (st, wb, link, scope) =
            execute_project_request(&orch, "project.save", json!({}), false, false, false).unwrap();
        assert_eq!(st["dirty"], false);
        assert!(wb.is_none());
        assert!(link.is_none());
        assert!(scope.is_none());

        let after_save = orch
            .call("rtlink", "device.query", json!({"view": "fast"}))
            .unwrap();
        assert_eq!(after_save["connected"], true);
        assert_eq!(after_save["waveforms"]["running"], true);
        assert_eq!(after_save["rxpdoValues"]["controlword"], 15);

        orch.call("rtlink", "waveform.toggle", json!({"running": false}))
            .unwrap();
        orch.call(
            "rtlink",
            "pdo.write",
            json!({
                "writes": {"rxpdo.target": 2.5, "rxpdo.velocity_ff": 0.0, "rxpdo.torque_ff": 0.0},
                "rampDurationS": 30.0
            }),
        )
        .unwrap();
        let ramping = orch
            .call("rtlink", "device.query", json!({"view": "fast"}))
            .unwrap();
        assert_eq!(ramping["manualRamp"]["running"], true);

        let save_target = tempfile::tempdir().unwrap();
        let save_as = save_target.path().join("YITA_100P_C.rtcode.json");
        let (st2, _, _, _) = execute_project_request(
            &orch,
            "project.save",
            json!({"path": save_as}),
            false,
            false,
            true,
        )
        .unwrap();
        assert_eq!(st2["dirty"], false);

        let after_first_save = orch
            .call("rtlink", "device.query", json!({"view": "fast"}))
            .unwrap();
        assert_eq!(after_first_save["manualRamp"]["running"], true);
        assert_eq!(after_first_save["rxpdoValues"]["controlword"], 15);

        orch.call("rtlink", "device.disconnect", json!({})).unwrap();
        orch.shutdown();
    }

    #[test]
    fn config_edits_during_build_are_deferred_and_replayed_in_order() {
        use nsh_core::{ApproxTextEngine, Core, Size, element::Root, prelude::*};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct DeferredEditProbeProps {}

        #[component]
        fn DeferredEditProbe(
            _props: DeferredEditProbeProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({}), true);
            ctx.active_job.set(Some("正在增量编译...".into()));

            ctx.request_project(
                "project.mutate",
                json!({"op": "set_pointer", "pointer": "/algorithms/torque/torqueLimitNm", "value": 1.2}),
                None,
                None,
                None,
            );
            ctx.request_project(
                "project.mutate",
                json!({"op": "set_pointer", "pointer": "/algorithms/torque/torqueLimitNm", "value": 2.4}),
                None,
                None,
                None,
            );

            assert_eq!(ctx.pending_edits.get_untracked(), 0);
            let queued = ctx.deferred_project_edits.borrow();
            assert_eq!(queued.len(), 2);
            assert_eq!(queued[0].params["value"], 1.2);
            assert_eq!(queued[1].params["value"], 2.4);
            drop(queued);
            assert!(
                !ctx.notifications
                    .get_untracked()
                    .iter()
                    .any(|n| n.title.contains("请等待当前任务完成后再修改配置")),
                "build-time edits must queue instead of warning and dropping"
            );
            assert!(
                ctx.notifications
                    .get_untracked()
                    .iter()
                    .any(|n| n.key.as_deref() == Some("config:deferred"))
            );

            ctx.active_job.set(Some("正在打开工程...".into()));
            let (tx, rx) = std::sync::mpsc::channel();
            ctx.request_project(
                "project.mutate",
                json!({"op": "set_pointer", "pointer": "/name", "value": "SHOULD_BLOCK"}),
                None,
                None,
                Some(tx),
            );
            let blocked = rx.recv().unwrap();
            assert_eq!(blocked["ok"], false);
            assert_eq!(ctx.deferred_project_edits.borrow().len(), 2);

            ctx.discard_deferred_project_edits();
            assert!(ctx.deferred_project_edits.borrow().is_empty());
            view()
        }

        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(300.0)));
        core.mount_root(&Root::new::<DeferredEditProbe>(
            DeferredEditProbeProps::default,
        ));
        let _ = core.commit();
    }
}
