use super::*;
use nsh_core::element::timer;

type Response = Result<Option<Value>, String>;

fn project(ctx: &StudioCtx, cmd: &Value, tx: &Reply) -> Response {
    let op = cmd["op"].as_str().ok_or("请指定工程操作")?;
    if let Some(job) = ctx.active_job.get_untracked() {
        return Err(format!("当前任务尚未完成, {job}"));
    }
    if matches!(op, "open" | "new")
        && ctx.code_state.get_untracked()["dirty"] == true
        && cmd["discard"] != true
    {
        return Err(
            "当前工程有未保存的修改, 请先运行 rtstudio project save, 或指定 --discard 放弃修改"
                .into(),
        );
    }
    let (method, params) = match op {
        "open" => {
            let input = cmd["path"].as_str().ok_or("缺少工程路径")?;
            let path = ctx
                .workspace_project_path(input)
                .unwrap_or_else(|| PathBuf::from(input));
            ("project.open", json!({"path":path}))
        }
        "new" => ("project.new", json!({})),
        "save" => ("project.save", json!({})),
        "set" => {
            let ptr = cmd["path"]
                .as_str()
                .filter(|p| p.starts_with('/'))
                .ok_or("请用 / 开头的路径指定工程字段")?;
            let state = ctx.code_state.get_untracked();
            let current = state["configuration"]
                .pointer(ptr)
                .ok_or_else(|| format!("找不到工程字段 {ptr}"))?;
            let value = cmd.get("value").ok_or("缺少参数值")?;
            if !current.is_null()
                && std::mem::discriminant(current) != std::mem::discriminant(value)
            {
                return Err(format!("字段 {ptr} 的数据类型不匹配, 当前值为 {current}"));
            }
            (
                "project.mutate",
                json!({"op":"set_pointer","pointer":ptr,"value":value}),
            )
        }
        "build" | "generate" => {
            ctx.generate_or_build(op == "build", false);
            if cmd["wait"] == true {
                *ctx.job_reply.borrow_mut() = Some(tx.clone());
                return Ok(None);
            }
            return Ok(Some(
                json!({"status":"started","message":ctx.active_job.get_untracked()}),
            ));
        }
        _ => return Err(format!("未知工程操作 {op}")),
    };
    ctx.request_project(method, params, None, false, Some(tx.clone()));
    Ok(None)
}

fn scope(ctx: &StudioCtx, cmd: &Value, tx: &Reply) -> Response {
    if cmd["op"] == "turn" {
        let axis = cmd["axis"]
            .as_str()
            .filter(|id| {
                crate::ui::extension::current()
                    .axes
                    .iter()
                    .any(|axis| axis.id == *id)
            })
            .ok_or("请指定有效的轴")?;
        let enabled = cmd["value"].as_bool().ok_or("请指定 single 或 multi")?;
        ctx.set_single_turn(axis, enabled);
        return Ok(Some(
            json!({"singleTurn":ctx.position_view.get_untracked()}),
        ));
    }
    if cmd["op"] == "labels" {
        let show = cmd["value"].as_bool().ok_or("请指定 on 或 off")?;
        ctx.set_scope_value_labels(show);
        return Ok(Some(
            json!({"scopeValueLabels":show,"message":if show{"已显示右侧数值标签"}else{"已隐藏右侧数值标签"}}),
        ));
    }
    if cmd["op"] == "new" {
        let panel = ctx.spawn_new_scope_panel()?;
        return Ok(Some(
            json!({"panel":panel,"message":format!("已打开 {panel}")}),
        ));
    }
    let (workspace, base) = ctx.scope_target().ok_or("工作台未配置示波器")?;
    let id = cmd["panel"].as_str().unwrap_or(&base);
    let root = id.split_once("::sub").map_or(id, |(root, _)| root);
    let panel = if ctx.floating_panels.get_untracked().contains_key(root) {
        id.to_owned()
    } else {
        let dest = catalog::navigate(ctx, &json!({"panel":root,"workspace":workspace}))?;
        let resolved = dest["target"]["id"].as_str().ok_or("示波器未设置 ID")?;
        format!("{resolved}{}", &id[root.len()..])
    };
    let view = ctx.clone();
    let tx = tx.clone();
    let cmd = cmd.clone();
    ctx.spawn_task(async move {
        for _ in 0..90 {
            timer(Duration::from_millis(25)).await;
            let handle = view.scope_controls.borrow().get(&panel).cloned();
            if let Some(handle) = handle {
                let result = match handle(&cmd) {
                    Ok(state) => json!({
                        "ok":true, "scope":state, "panel":panel,
                        "scopeValueLabels":view.scope_value_labels.get_untracked(),
                        "singleTurn":view.position_view.get_untracked()
                    }),
                    Err(e) => json!({"ok":false,"error":e}),
                };
                let _ = tx.send(result);
                return;
            }
        }
        let _ = tx.send(json!({"ok":false,"error":format!("示波器 {panel} 尚未就绪")}));
    });
    Ok(None)
}

fn invoke(ctx: &StudioCtx, cmd: &Value, tx: &Reply) -> Response {
    let service = cmd["service"].as_str().ok_or("请指定服务")?;
    let method = cmd["method"].as_str().ok_or("请指定方法")?;
    let params = &cmd["params"];
    match (service, method) {
        (
            "rtcode",
            "project.open" | "project.save" | "project.new" | "project.build" | "project.generate",
        ) => {
            let op = method.trim_start_matches("project.");
            return project(ctx, &json!({"op":op,"path":params["path"],"wait":true}), tx);
        }
        ("rtcode", "project.mutate") if params["op"] == "open_workspace_project" => {
            return project(ctx, &json!({"op":"open","path":params["stem"]}), tx);
        }
        (
            "rtcode",
            "project.mutate" | "components.import" | "components.check" | "components.update",
        ) => {
            if ctx.active_job.get_untracked().is_some() {
                return Err("当前工程任务尚未完成".into());
            }
            ctx.request_project(method, params.clone(), None, false, Some(tx.clone()));
            return Ok(None);
        }
        ("rtlink", "update.transfer") => {
            if ctx.active_job.get_untracked().is_some() {
                return Err("当前任务尚未完成".into());
            }
            ctx.call_rtlink(method, params.clone(), None);
            *ctx.job_reply.borrow_mut() = Some(tx.clone());
            return Ok(None);
        }
        ("rtcode" | "rtlink" | "rtscope", _) => {}
        _ => return Err(format!("未知服务 {service}")),
    }
    let orch = Arc::clone(&ctx.orch);
    let view = ctx.clone();
    let tx = tx.clone();
    let (svc, method, params) = (service.to_owned(), method.to_owned(), params.clone());
    let is_link = svc == "rtlink";
    let is_scope = svc == "rtscope";
    let ack_only = is_scope && cmd["ackOnly"] == true;
    ctx.spawn_task(async move {
        let result = blocking(move || orch.call(&svc, &method, params))
            .await
            .unwrap_or_else(|_| Err("工作台服务异常退出".into()));
        let response = match result {
            Ok(data) => {
                let failed = data["ok"] == false
                    || matches!(data["notice"]["tone"].as_str(), Some("danger" | "error"));
                if failed {
                    let reason = data["notice"]["detail"]
                        .as_str()
                        .or_else(|| data["notice"]["title"].as_str())
                        .or_else(|| data["message"].as_str())
                        .unwrap_or("操作失败");
                    json!({"ok":false,"error":reason})
                } else {
                    json!({"ok":true,"result":data})
                }
            }
            Err(e) => json!({"ok":false,"error":e}),
        };
        if response["ok"] == true {
            let out = &response["result"];
            if is_link && (out["state"]["connected"].is_boolean() || out["connected"].is_boolean())
            {
                view.apply_rtlink_payload(out.clone(), None);
            } else if is_scope && out["frame"].is_object() {
                view.scope_frame.set(Rc::new(out["frame"].clone()));
            } else if is_scope && out["tabs"].is_array() {
                view.scope_frame.set(Rc::new(out.clone()));
            }
        }
        if ack_only && response["ok"] == true {
            let _ = tx.send(json!({"ok": true, "message":"示波器已更新"}));
        } else {
            let _ = tx.send(response);
        }
    });
    Ok(None)
}

fn validate_action(spec: &Value) -> Result<(), String> {
    match spec["action"].as_str().unwrap_or_default() {
        "invoke" => {
            if !matches!(
                spec["service"].as_str().unwrap_or("rtcode"),
                "rtcode" | "rtlink" | "rtscope"
            ) || spec["method"].as_str().is_none_or(str::is_empty)
            {
                return Err("请指定服务和方法".into());
            }
        }
        "batch" => {
            for step in spec["steps"].as_array().ok_or("组合操作缺少 steps")? {
                validate_action(step)?;
            }
        }
        "set_ui"
        | "toggle_ui"
        | "switch_workspace"
        | "navigate"
        | "open_panel"
        | "new_scope_panel"
        | "toggle_panel"
        | "apply_preset"
        | "set_appearance"
        | "set_display_units"
        | "toggle_developer_mode"
        | "guide"
        | "open_updates"
        | "open_components"
        | "open_connection_settings"
        | "toggle_connection_settings"
        | "pick_path"
        | "project_new"
        | "project_open"
        | "project_save"
        | "project_generate"
        | "project_build"
        | "capture_screenshot"
        | "toggle_screen_recording" => {}
        _ => return Err("未知工作台动作, 请检查 action 字段".into()),
    }
    Ok(())
}

pub(super) fn handle(ctx: &StudioCtx, cmd: &Value, tx: &Reply) -> Response {
    let kind = cmd["cmd"].as_str().unwrap_or("inspect");
    if let Some(pid) = cmd["pid"].as_u64()
        && pid != std::process::id() as u64
    {
        return Err("工作台实例已变化, 请重新执行命令".into());
    }
    if ctx.is_booting() && !matches!(kind, "inspect" | "modal") {
        return Err("工作台正在加载工程, 请稍后重试".into());
    }
    let response = match kind {
        "inspect" => inspect(ctx),
        "invoke" => return invoke(ctx, cmd, tx),
        "quit" => {
            if ctx.active_job.get_untracked().is_some() {
                return Err("请等待当前任务完成后退出".into());
            }
            if ctx.code_state.get_untracked()["dirty"] == true {
                return Err("请先保存工程, 再退出工作台".into());
            }
            let owner = ctx.clone();
            set_timeout(Duration::from_millis(75), move || {
                if owner.active_job.get_untracked().is_none()
                    && owner.code_state.get_untracked()["dirty"] != true
                {
                    owner.shutdown_and_quit();
                }
            });
            json!({"message":"正在退出工作台"})
        }
        "list" => catalog::list(ctx, cmd["group"].as_str().unwrap_or("views"))?,
        "navigate" => catalog::navigate(ctx, cmd)?,
        "project" => return project(ctx, cmd, tx),
        "scope" => return scope(ctx, cmd, tx),
        "get" => {
            let path = cmd["path"].as_str().ok_or("请指定字段路径")?;
            let value = ctx.with_data_untracked(|dc| dc.resolve(path));
            if value.is_null()
                && path.starts_with('/')
                && ctx.code_state.get_untracked()["configuration"]
                    .pointer(path)
                    .is_none()
            {
                return Err(format!("找不到工程字段 {path}"));
            }
            json!({"path":path,"value":value})
        }
        "modal" => {
            if let Some(id) = cmd["notificationId"].as_u64()
                && id != 0
                && !ctx.notifications.get_untracked().iter().any(|n| n.id == id)
            {
                return Err("找不到这条通知".into());
            }
            if cmd["panel"].is_string() {
                catalog::navigate(ctx, cmd)?;
            } else {
                let kind = if cmd["sdoSearch"].is_string()
                    || cmd["sdoGroup"].is_string()
                    || cmd["sdoLayer"].is_string()
                {
                    Some("sdo_table")
                } else if cmd["pdoGroup"].is_string() {
                    Some("pdo_table")
                } else {
                    None
                };
                if let Some(kind) = kind {
                    let doc = ctx.workbench.get_untracked();
                    let active = ctx.active_workspace.get_untracked();
                    let target = crate::ui::workbench::panels::find(&doc, kind, &active)
                        .ok_or_else(|| format!("工作台未配置 {kind} 面板"))?;
                    ctx.focus_or_open_dock_panel(Some(target.workspace), target.id);
                }
            }
            modal(ctx, cmd);
            json!({"message":"已更新工作台显示"})
        }
        "action" => {
            let spec = &cmd["spec"];
            if matches!(spec["action"].as_str(), Some("float_panel" | "close_float")) {
                return floating::handle(ctx, spec).map(Some);
            }
            if validate_action(spec).is_err()
                && let Some(handler) = crate::ui::extension::current().custom_action
            {
                return handler(ctx, spec).map(Some);
            }
            validate_action(spec)?;
            let val = cmd.get("value").cloned().unwrap_or(Value::Null);
            let picked = cmd["picked"].as_str().map(str::to_owned);
            ctx.execute_action(spec, val, picked);
            json!({"status":"dispatched","message":"已发送工作台操作"})
        }
        _ => return Err(format!("未知工作台命令 {kind}")),
    };
    Ok(Some(response))
}
