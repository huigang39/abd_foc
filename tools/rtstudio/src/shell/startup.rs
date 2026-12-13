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
    fn connect(self, orch: SharedOrchestrator) -> (Reply, Reply, Reply) {
        if !self.provided {
            orch.connect_or_spawn_all(self.project.as_deref(), self.profile.as_deref());
        }
        std::thread::scope(|threads| {
            let project = threads.spawn(|| orch.call("rtcode", "project.state", json!({})));
            let link = if !self.provided && self.profile.is_none() {
                orch.call("rtcode", "project.profile", json!({}))
                    .and_then(|profile| {
                        orch.call("rtlink", "profile.apply", json!({"profile":profile}))
                    })
            } else {
                orch.call("rtlink", "state.get", json!({}))
            };
            let scope = if self.provided {
                orch.call("rtscope", "scope.frame", json!({}))
            } else if let Some(path) = self.scope_profile {
                orch.call("rtscope", "scope.load_profile", json!({"path": path}))
            } else {
                orch.call("rtcode", "project.scope_profile", json!({}))
                    .and_then(|profile| {
                        orch.call("rtscope", "scope.apply_profile", json!({"profile":profile}))
                    })
            };
            let code = project
                .join()
                .unwrap_or_else(|_| Err("工程服务启动失败".into()));
            (code, link, scope)
        })
    }
}

pub(super) fn start_services(ctx: StudioCtx, mut startup: Startup) {
    let panel = startup.panel.take();
    let orch = Arc::clone(&ctx.orch);
    spawn(async move {
        let result = blocking(move || startup.connect(orch)).await;
        if let Ok((code, link, scope)) = result {
            match code {
                Ok(value) => ctx.apply_rtcode_payload(value),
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
        } else {
            ctx.push_toast("danger", "服务启动失败", "请检查工具路径");
        }
        ctx.booting.set(false);
        if let Some(id) = panel.filter(|id| id.starts_with("op::")) {
            let target = ctx.clone();
            let _ = set_timeout(Duration::from_millis(60), move || {
                target.focus_or_open_dock_panel(None, &id);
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
