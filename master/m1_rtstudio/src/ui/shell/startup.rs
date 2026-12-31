use super::*;
use nsh_core::element::timer;

pub(super) struct Startup {
    pub provided: bool,
    pub project: Option<PathBuf>,
    pub profile: Option<PathBuf>,
    pub scope_profile: Option<PathBuf>,
    pub panel: Option<String>,
}

type Reply = Result<Value, String>;

impl Startup {
    fn connect(
        self,
        orch: SharedOrchestrator,
        progress: impl Fn(StartupProgress),
    ) -> Result<(Reply, Reply, Reply), String> {
        let initial_link_profile = if self.project.is_some() {
            None
        } else {
            self.profile.as_deref()
        };
        if !self.provided {
            orch.connect_or_spawn_all(self.project.as_deref(), initial_link_profile, &progress)?;
        }
        progress(StartupProgress::for_stage(StartupStage::LoadingProject));
        Ok(std::thread::scope(|threads| {
            let project = threads.spawn(|| orch.call("rtcode", "project.state", json!({})));
            let generated_scope =
                if !self.provided && (self.scope_profile.is_none() || self.project.is_some()) {
                    orch.call("rtcode", "project.scope_profile", json!({})).ok()
                } else {
                    None
                };
            let link = if !self.provided && initial_link_profile.is_none() {
                orch.call("rtcode", "project.profile", json!({}))
                    .and_then(|profile| {
                        let mut load_params = json!({"profile": profile});
                        if let Some(ref sp) = generated_scope {
                            load_params["scopeProfile"] = sp.clone();
                        }
                        orch.call("rtlink", "device.load_description", load_params)
                    })
                    .or_else(|_| orch.call("rtlink", "device.query", json!({})))
            } else {
                orch.call("rtlink", "device.query", json!({}))
            };
            let scope = if self.provided {
                orch.call("rtscope", "scope.read", json!({}))
            } else if let Some(path) = self.scope_profile {
                orch.call(
                    "rtscope",
                    "scope.configure",
                    json!({"action": "load_profile", "path": path}),
                )
            } else if let Some(profile) = generated_scope {
                orch.call(
                    "rtscope",
                    "scope.configure",
                    json!({"action": "apply_profile", "profile": profile}),
                )
            } else {
                orch.call("rtcode", "project.scope_profile", json!({}))
                    .and_then(|profile| {
                        orch.call(
                            "rtscope",
                            "scope.configure",
                            json!({"action": "apply_profile", "profile": profile}),
                        )
                    })
                    .or_else(|_| orch.call("rtscope", "scope.read", json!({})))
            };
            let code = project
                .join()
                .unwrap_or_else(|_| Err("工程服务启动失败".into()));
            (code, link, scope)
        }))
    }
}

pub(super) fn start_services(ctx: StudioCtx, mut startup: Startup) {
    let panel = startup.panel.take();
    let orch = Arc::clone(&ctx.orch);
    let stage = ctx.startup;
    let progress_sig = ctx.startup_progress;
    let (tx, rx) = std::sync::mpsc::channel::<StartupProgress>();
    spawn(async move {
        while stage.get_untracked() != StartupStage::Ready {
            if let Some(next) = rx.try_iter().last() {
                if next.stage != stage.get_untracked() {
                    stage.set(next.stage);
                }
                if next != progress_sig.get_untracked() {
                    progress_sig.set(next);
                }
            }
            timer(Duration::from_millis(50)).await;
        }
    });
    spawn(async move {
        let result = blocking(move || {
            startup.connect(orch, |update| {
                let _ = tx.send(update);
            })
        })
        .await;
        let healthy = matches!(&result, Ok(Ok((Ok(_), Ok(_), Ok(_)))));
        match result {
            Ok(Ok((code, link, scope))) => {
                match code {
                    Ok(value) => {
                        if ctx.developer_mode.get_untracked()
                            && !value["projectPath"].is_string()
                            && value["presets"]["mcus"]
                                .as_array()
                                .is_some_and(Vec::is_empty)
                        {
                            ctx.show_components.set(true);
                        }
                        ctx.apply_rtcode_payload(value)
                    }
                    Err(reason) => ctx.push_toast("danger", "工程加载失败", reason),
                }
                match link {
                    Ok(value) => ctx.apply_rtlink_payload(value, None),
                    Err(reason) => ctx.push_toast("warning", "通信服务启动失败", reason),
                }
                match scope {
                    Ok(value) => ctx.scope_frame.set(Rc::new(value)),
                    Err(reason) => ctx.push_toast("warning", "示波器启动失败", reason),
                }
            }
            Ok(Err(error)) => ctx.push_toast("danger", "配套工具检查失败", error),
            Err(_) => ctx.push_toast("danger", "服务启动失败", "请检查工具路径"),
        }
        ctx.startup_progress
            .set(StartupProgress::for_stage(StartupStage::Ready));
        ctx.startup.set(StartupStage::Ready);
        if healthy {
            ctx.trigger_auto_discover(Some("startup"));
        }
        if let Some(updates) = crate::ui::extension::current().updates {
            (updates.ready)(healthy);
        }
        super::guide::offer_once(&ctx);
        if let Some(id) = panel
            && let Some(ws) =
                crate::ui::workbench::panels::workspace_of(&ctx.workbench.get_untracked(), &id)
                    .map(str::to_owned)
        {
            let target = ctx.clone();
            set_timeout(Duration::from_millis(60), move || {
                target.focus_or_open_dock_panel(Some(&ws), &id);
            });
        }
        while ctx.code_state.get_untracked()["buildEnv"]["toolchainsPending"] == true {
            timer(Duration::from_millis(400)).await;
            let orch = Arc::clone(&ctx.orch);
            if let Ok(Some(state)) = blocking(move || {
                orch.try_call_nonblocking(
                    "rtcode",
                    "project.state",
                    json!({"ifToolchainsReady":true}),
                )
            })
            .await
                && !state.is_null()
                && state["revision"].as_u64() >= ctx.code_state.get_untracked()["revision"].as_u64()
            {
                ctx.apply_rtcode_payload(state);
            }
        }
    });
}
