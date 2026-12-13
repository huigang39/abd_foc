use super::*;
use crate::workbench::resolve_selection;
use std::sync::mpsc::Sender;

fn sync_profiles(orch: &SharedOrchestrator) -> (Option<Value>, Option<Value>) {
    if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
        let _ = orch.call("rtlink", "profile.apply", json!({"profile": prof}));
    }
    if let Ok(sprof) = orch.call("rtcode", "project.scope_profile", json!({})) {
        let _ = orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
    }
    let link = orch.call("rtlink", "state.get", json!({})).ok();
    let scope = orch.call("rtscope", "scope.frame", json!({})).ok();
    (link, scope)
}

impl StudioCtx {
    pub fn apply_rtcode_payload(&self, mut raw: Value) {
        let next = if raw["state"].is_object() {
            raw["state"].take()
        } else {
            raw
        };
        if let Some(path) = next["projectPath"].as_str()
            && self.code_state.get_untracked()["projectPath"] != path
        {
            self.reload_workbench_for_project_path(path);
        }
        self.code_state.set(Rc::new(next));
    }

    pub fn call_rtcode(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        self.request_project(method, params, toast_msg, false, None);
    }

    pub fn save_project(&self, quit_after: bool) {
        self.request_project("project.save", json!({}), None, quit_after, None);
    }

    pub fn new_project(&self) {
        self.call_rtcode("project.new", json!({}), Some("已创建新工程"));
    }

    pub fn open_project_dialog(&self) {
        let ctx = self.clone();
        self.spawn_task(async move {
            let mut dialog = OpenDialog::files().title("打开工程");
            #[cfg(windows)]
            {
                dialog = dialog.filter(FileFilter::new(
                    "工程和工作台",
                    ["rtcode.json", "rtstudio.json"],
                ));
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

    pub(crate) fn request_project(
        &self,
        method: &str,
        mut params: Value,
        toast: Option<&str>,
        quit_after: bool,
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
        let opening = method == "project.open";
        let saving = method == "project.save";
        let job = match method.as_str() {
            "project.open" => Some(("job:open", "正在打开工程…", "打开工程失败")),
            "project.save" => Some(("job:save", "正在保存工程…", "保存失败")),
            "project.new" => Some(("job:new", "正在创建工程…", "创建工程失败")),
            _ => None,
        };
        if let Some((key, title, _)) = job {
            if self.active_job.get_untracked().is_some() || self.booting.get_untracked() {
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
        let sync = job.is_some()
            || (method == "project.mutate"
                && matches!(
                    params["op"].as_str(),
                    Some(
                        "open_workspace_project"
                            | "apply_actuator_preset"
                            | "apply_board_preset"
                            | "set_mcu"
                    )
                ));
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            let result = blocking(move || {
                let wb = if opening {
                    let path = params["path"].as_str().ok_or("请选择工程文件")?;
                    let loaded = resolve_selection(Path::new(path))?;
                    params = json!({"path":loaded.project_path,"syncProfiles":false});
                    Some(loaded)
                } else {
                    None
                };
                let mut state = orch.call("rtcode", &method, params)?;
                if state["state"].is_object() {
                    state = state["state"].take();
                }
                let (link, scope) = if sync { sync_profiles(&orch) } else { (None, None) };
                Ok::<_, String>((state, wb, link, scope))
            }).await.unwrap_or_else(|_| Err("工程任务异常退出".into()));
            if job.is_some() {
                ctx.active_job.set(None);
            }
            let response = match result {
                Ok((st, wb, link, scope)) => {
                    let name = st["projectName"].as_str().unwrap_or("当前工程").to_owned();
                    if let Some(loaded) = wb {
                        ctx.workbench_path.set(loaded.workbench_path);
                        ctx.workbench.set(Rc::new(loaded.doc));
                        ctx.code_state.set(Rc::new(st));
                    } else if st["projectName"].is_string() {
                        ctx.apply_rtcode_payload(st);
                    }
                    if let Some(l) = link {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = scope {
                        if !saving {
                            ctx.reset_scope();
                        }
                        ctx.scope_frame.set(Rc::new(s));
                    }
                    let message = if opening {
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
                    if let Some((key, _, failure)) = job {
                        ctx.finish_keyed_toast(key, "danger", failure, &e);
                    } else {
                        ctx.push_toast("danger", "配置操作失败", &e);
                    }
                    json!({"ok":false,"error":e})
                }
            };
            let quit = quit_after && response["ok"] == true;
            if let Some(tx) = reply {
                let _ = tx.send(response);
            }
            if quit {
                ctx.shutdown_and_quit();
            }
        });
    }

    pub(crate) fn workspace_project_path(&self, name: &str) -> Option<PathBuf> {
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
        let Some(updates) = ctx.start_job(method, "job:build", job_label) else {
            return;
        };
        self.spawn_task(async move {
            let res = blocking(move || {
                let mut out = orch.run_job(method, json!({}), &updates)?;
                let next_st = if out["state"].is_object() {
                    out["state"].take()
                } else {
                    orch.call("rtcode", "project.state", json!({}))?
                };
                let _ = updates.send(crate::cli_client::JobUpdate {
                    percent: 99,
                    detail: "同步通信与示波器配置".into(),
                });
                let (link, scope) = sync_profiles(&orch);
                Ok::<_, String>((out, next_st, link, scope))
            })
            .await
            .unwrap_or_else(|_| Err("构建任务异常退出".into()));

            match res {
                Ok((out, st, lk, sc)) => {
                    ctx.apply_rtcode_payload(st);
                    if let Some(l) = lk {
                        ctx.apply_rtlink_payload(l, None);
                    }
                    if let Some(s) = sc {
                        ctx.reset_scope();
                        ctx.scope_frame.set(Rc::new(s));
                    }
                    let msg = out["title"]
                        .as_str()
                        .or_else(|| out["message"].as_str())
                        .unwrap_or(if compile {
                            "固件编译完成"
                        } else {
                            "代码生成完成"
                        });
                    ctx.finish_job(
                        "job:build",
                        "success",
                        msg,
                        out["outputDir"].as_str().unwrap_or(""),
                    );
                }
                Err(e) => {
                    ctx.finish_job(
                        "job:build",
                        "danger",
                        if compile {
                            "编译失败"
                        } else {
                            "生成失败"
                        },
                        e,
                    );
                    let o2 = Arc::clone(&ctx.orch);
                    if let Ok(Ok(st)) =
                        blocking(move || o2.call("rtcode", "project.state", json!({}))).await
                    {
                        ctx.apply_rtcode_payload(st);
                    }
                }
            }
        });
    }
}
