use super::*;
use crate::ui::{
    shell::dispatch_local,
    theme::pal,
    widgets::{BtnTone, action_btn},
};
use std::time::Instant;
pub(super) mod history;
mod plan;
mod preview;
#[cfg(test)]
mod tests;
mod workbench;

const LIMIT: Duration = Duration::from_secs(90);

pub(super) fn tools() -> [Value; 4] {
    [
        workbench::tool(),
        json!({"type":"function","name":"studio_history",
        "description":"Read this project's persisted ABD-FOC SQLite waveforms offline. Prefer browse for open-ended recording requests. It asks the user to choose from real recordings and channel groups, then plots the selection. Pass sn if known and leave other fields empty for browse. Honor listOnly, and use userPreference to continue custom requests without repeating the picker. Do not reopen an existing window. List devices, sessions (newest first, 24 per page), channels for a session. Use samples for stats and up to 96 evenly selected original rows (null if missing, unsuitable for spectra). Use plot to DISPLAY full original rows in a separate interactive history scope without switching pages. It returns window id, stats and markers relative to the first displayed sample, never ASCII art. For plot only, session=0 selects latest nonempty recording, negative startS and endS=0 select the last N seconds. Otherwise startS inclusive/endS exclusive are seconds since first sample. Limit 6 channels and 200k decoded rows. Use exact sn (_unassigned when blank), session and channel ids. calibrations lists recorded runs and export IDs (session=0 for all). Offset is zero-based for lists. Use empty strings, [], 0 for unused fields.",
        "inputSchema":{"type":"object","additionalProperties":false,
        "required":["action","sn","session","channels","startS","endS","offset"],
        "properties":{"action":{"type":"string","enum":["browse","devices","sessions","calibrations","channels","samples","plot"]},
          "sn":{"type":"string"},"session":{"type":"integer"},"channels":{"type":"array","items":{"type":"string"}},
          "startS":{"type":"number"},"endS":{"type":"number"},"offset":{"type":"integer"}}}}),
        json!({"type":"function","name":"studio_ui",
        "description":"Operate the current ABD-FOC window. Use views/channels to find ids, float_panel with target=panel id shows a dock in its own native window without leaving chat. close_float returns it to its original group. open navigates to target=id. Read current status, PDO, last logs, SDO (target=name/index filter), scope_summary. sdo_search uses target. For scope_* use target=scope panel id or empty for main. value is on/off, seconds, FFT points or channel id as appropriate. Empty strings for unused fields.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["action","target","value"],
          "properties":{"action":{"type":"string","enum":["status","views","open","float_panel","close_float","channels","pdo","logs","sdo","sdo_search","scope_summary","scope_status","scope_follow","scope_all","scope_pause","scope_resume","scope_window","scope_points","scope_fft","scope_labels","scope_add_channel","scope_new"]},
            "target":{"type":"string"},"value":{"type":"string"}}}}),
        json!({"type":"function","name":"studio_device",
        "description":"Propose ONE action the user explicitly requested. All writes and device actions require individual confirmation. sdo_refresh is a pure read and runs directly. connect opens the normal SN dialog. sdo_tune is temporary only, sdo_stage changes one staged value, sdo_save persists ALL staged SDO values. Use exact index e.g. 0x9303 and numeric value in the SDO's native units. enable sets neutral first. neutral uses current position in position mode. jog is timed CSV only, value in rad/s, durationMs 100..60000, requires already enabled and zero commands, then disables. build compiles current project. flash programs only its verified build and parameters through selected J-Link while disconnected. Pass empty index and zeros where unused.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["action","index","value","durationMs"],
          "properties":{"action":{"type":"string","enum":["connect","disconnect","sdo_refresh","sdo_tune","sdo_stage","sdo_save","enable","disable","neutral","jog","build","flash"]},
            "index":{"type":"string"},"value":{"type":"number"},"durationMs":{"type":"integer"}}}}),
    ]
}

pub(super) struct Request {
    operation: Operation,
    reply: mpsc::Sender<Value>,
    cancel: Arc<AtomicBool>,
    created: Instant,
}
#[derive(serde::Deserialize, Debug)]
#[serde(
    deny_unknown_fields,
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum Operation {
    #[serde(rename = "studio_workbench")]
    Workbench { name: String, arguments: String },
    #[serde(rename = "studio_history")]
    History(Value),
    #[serde(rename = "studio_ui")]
    View {
        action: String,
        target: String,
        value: String,
    },
    #[serde(rename = "studio_device")]
    Device {
        action: String,
        index: String,
        value: f64,
        duration_ms: u64,
    },
}
pub(super) struct Pending {
    request: Request,
    plan: plan::Plan,
}
impl Request {
    fn seconds_left(&self, now: Instant) -> u64 {
        if self.cancel.load(Ordering::Acquire) {
            return 0;
        }
        let left = LIMIT.saturating_sub(now.saturating_duration_since(self.created));
        left.as_secs() + u64::from(left.subsec_nanos() != 0)
    }

    fn valid(&self) -> bool {
        self.seconds_left(Instant::now()) > 0
    }
    fn reject(&self, reason: &str) {
        let _ = self.reply.send(json!({"ok":false,"error":reason}));
    }
}

pub(super) fn request(
    job: &Job,
    name: &str,
    args: &Value,
    mut alive: impl FnMut() -> bool,
) -> Result<String, String> {
    let operation: Operation =
        serde_json::from_value(json!({(name):args})).map_err(|_| "工作台操作格式无效")?;
    let reply = match operation {
        Operation::History(args) if args["action"] == "browse" => {
            let data = history::browse(job, &args, &mut alive)?;
            json!({"ok":true, "data":data})
        }
        op => exchange(job, op, &mut alive)?,
    };
    let data = reply.to_string();
    if data.len() > 48 * 1024 {
        return Err(
            "返回内容过大, 请按字段或分页读取. 已发出的操作请核对状态, 不要重复执行".into(),
        );
    }
    Ok(data)
}

fn exchange(
    job: &Job,
    operation: Operation,
    alive: &mut dyn FnMut() -> bool,
) -> Result<Value, String> {
    if job.cancel.load(Ordering::Acquire) {
        return Err("本轮已取消".into());
    }
    let (reply, rx) = mpsc::channel();
    let start = Instant::now();
    job.events
        .send(Event::Control(Request {
            operation,
            reply,
            cancel: job.cancel.clone(),
            created: start,
        }))
        .map_err(|_| "工作台窗口已关闭")?;
    loop {
        if job.cancel.load(Ordering::Acquire) {
            return Err("已停止等待, 已执行的动作请在工作台核对".into());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(v) if v["ok"] == true => return Ok(v),
            Ok(v) => {
                return Err(v["error"]
                    .as_str()
                    .unwrap_or("操作失败")
                    .chars()
                    .take(500)
                    .collect());
            }
            Err(mpsc::RecvTimeoutError::Timeout)
                if alive() && start.elapsed() < Duration::from_secs(450) => {}
            _ => {
                job.cancel.store(true, Ordering::Release);
                return Err("无法取得操作结果, 请人工核对, 禁止重新下发".into());
            }
        }
    }
}

fn ui_command(action: &str, target: &str, value: &str) -> Result<Value, String> {
    if target.len() > 120 || value.len() > 120 {
        return Err("界面操作字段过长".into());
    }
    Ok(match action {
        "views" | "channels" => json!({"cmd":"list","group":action}),
        "float_panel" | "close_float" if !target.is_empty() => {
            json!({"cmd":"action","spec":{"action":action,"panel":target}})
        }
        "open" if !target.is_empty() => json!({"cmd":"navigate","target":target}),
        "sdo_search" => json!({"cmd":"modal","sdoSearch":target}),
        "scope_new" => json!({"cmd":"scope","op":"new"}),
        _ => {
            let op = action.strip_prefix("scope_").ok_or("不支持此界面操作")?;
            let mut cmd = json!({"cmd":"scope","op":op});
            if !target.is_empty() {
                if !target.starts_with("op::scope") {
                    return Err("请选择示波器面板".into());
                }
                cmd["panel"] = target.into();
            }
            match op {
                "status" | "follow" | "all" | "pause" | "resume" => {}
                "add_channel" => cmd["channel"] = value.into(),
                "fft" | "labels" => {
                    cmd["value"] = match value {
                        "on" | "true" => true.into(),
                        "off" | "false" => false.into(),
                        _ => return Err("需要 on 或 off".into()),
                    }
                }
                "points" => cmd["value"] = value.parse::<u64>().map_err(|_| "FFT 点数无效")?.into(),
                "window" => {
                    cmd["value"] = value
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.005)
                        .ok_or("时间窗口无效")?
                        .into()
                }
                _ => return Err("不支持此示波器操作".into()),
            }
            cmd
        }
    })
}

fn view_request(
    ctx: &StudioCtx,
    action: &str,
    target: &str,
    value: &str,
    reply: mpsc::Sender<Value>,
) -> Result<(), String> {
    let fast = ctx.link_fast.get_untracked();
    let result = match action {
        "status" => {
            json!({"workspace":ctx.active_workspace.get_untracked(),"pages":ctx.active_pages.get_untracked(),
            "floatingPanels":ctx.floating_panel_ids(),
            "connected":fast["connected"],"enabled":fast["enabled"],"mode":fast["effectiveMode"],
            "unit":fast["targetUnit"],"max":fast["targetMax"],"jog":fast["jogActive"],
            "job":ctx.active_job.get_untracked(),"dirty":ctx.code_state.get_untracked()["dirty"]})
        }
        "pdo" if fast["connected"] == true => {
            json!({"feedback":fast["txpdoValues"],"command":fast["hostCommandValues"]})
        }
        "pdo" => return Err("尚未连接设备".into()),
        "sdo" => {
            let full = ctx.link_full.get_untracked();
            let rows = plan::entries(&fast, &full)?
                .iter()
                .filter(|e| {
                    ["label", "index", "group", "id"].iter().any(|k| {
                        e[*k]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&target.to_lowercase()))
                    })
                })
                .take(32)
                .map(|e| {
                    json!({"name":e["label"],"index":e["index"],"group":e["group"],
                "unit":e["unit"],"staged":e["value"],"active":e["activeValue"],
                "min":e["min"],"max":e["max"],"writable":e["writable"]})
                })
                .collect::<Vec<_>>();
            json!({"entries":rows,"limit":32})
        }
        "logs" | "scope_summary" => {
            let data = data::capture(ctx, if action == "logs" { "logs" } else { "scope" })?;
            json!({"summary":data.body.chars().take(8000).collect::<String>()})
        }
        _ => {
            let cmd = ui_command(action, target, value)?;
            dispatch_local(ctx, &cmd, reply);
            return Ok(());
        }
    };
    let _ = reply.send(json!({"ok":true,"data":result}));
    Ok(())
}

fn read_history(ctx: &StudioCtx, args: &Value, req: &Request) -> Result<(), String> {
    let reply = req.reply.clone();
    history_query(ctx, args, req.cancel.clone(), move |result| {
        let response = match result {
            Ok(data) => json!({"ok":true,"data":data}),
            Err(error) => json!({"ok":false,"error":error}),
        };
        let _ = reply.send(response);
    })
}

fn history_query(
    ctx: &StudioCtx,
    args: &Value,
    cancel: Arc<AtomicBool>,
    finish: impl FnOnce(Result<Value, String>) + 'static,
) -> Result<(), String> {
    let query = serde_json::to_string(args).map_err(|_| "查询格式无效")?;
    if !args.is_object() || query.len() > 4096 {
        return Err("历史查询参数无效".into());
    }
    let current = ctx.code_state;
    let code_snapshot = current.get_untracked();
    let link_full = ctx.link_full.get_untracked();
    let project = code_snapshot["projectPath"].clone();
    let db_path = link_full["recordsDb"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::panels::shelf::store::resolve_records_db_from_code_state(&code_snapshot))
        .ok_or("请先打开工程")?;
    let model = link_full["deviceModel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            code_snapshot["projectName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .ok_or("未确定当前设备型号")?;
    let bin = ctx.orch.discovered().rtlink_bin.ok_or("未找到 RTLink")?;
    let plot = args["action"] == "plot";
    let owner = ctx.clone();
    ctx.spawn_task(async move {
        let result = blocking(move || -> Result<Value, String> {
            let mut cmd = std::process::Command::new(bin);
            hidden(&mut cmd);
            let output = cmd
                .arg("history")
                .arg("--db")
                .arg(db_path)
                .arg("--model")
                .arg(model)
                .arg("--query")
                .arg(query)
                .arg("--compact")
                .output()
                .map_err(|_| "无法启动 RTLink")?;
            let limit = if plot { 40 * 1024 * 1024 } else { 48 * 1024 };
            if output.stdout.len() > limit {
                return Err("结果过大, 请缩小查询范围".into());
            }
            let data: Value = serde_json::from_slice(&output.stdout)
                .map_err(|_| "历史查询不可用, 请检查 RTLink 版本")?;
            if !output.status.success() || data["ok"] == false {
                return Err(data["error"]
                    .as_str()
                    .unwrap_or("查询失败")
                    .chars()
                    .take(240)
                    .collect());
            }
            Ok(data)
        })
        .await;
        let response = if cancel.load(Ordering::Acquire)
            || current.get_untracked()["projectPath"] != project
        {
            Err("已取消或切换工程".into())
        } else {
            match result {
                Ok(Ok(data)) if plot => owner.show_history_plot(data),
                Ok(result) => result,
                Err(_) => Err("历史查询未完成".into()),
            }
        };
        finish(response);
    });
    Ok(())
}

pub(super) fn receive(ctx: &StudioCtx, chat: Chat, req: Request) {
    if !req.valid() {
        return req.reject("操作已过期");
    }
    if let Operation::Workbench { name, arguments } = &req.operation {
        match workbench::direct(ctx, name, arguments, &req) {
            Ok(true) => return,
            Err(e) => return req.reject(&e),
            Ok(false) => {}
        }
    }
    match &req.operation {
        Operation::History(args) => {
            if let Err(e) = read_history(ctx, args, &req) {
                req.reject(&e)
            }
        }
        Operation::View {
            action,
            target,
            value,
        } => {
            if let Err(e) = view_request(ctx, action, target, value, req.reply.clone()) {
                req.reject(&e);
            }
        }
        Operation::Device { .. } | Operation::Workbench { .. } => {
            match plan::prepare(ctx, &req.operation) {
                Err(e) => req.reject(&e),
                Ok(plan) if plan.command["method"] == "sdo.read" => {
                    execute(ctx, &req, plan);
                }
                Ok(plan) => {
                    if chat.approval.get_untracked().is_some() {
                        return req.reject("另一项请求正在等待确认");
                    }
                    let seconds = req.seconds_left(Instant::now());
                    if seconds == 0 {
                        return req.reject("确认已过期, 未执行");
                    }
                    chat.approval_seconds.set(seconds);
                    chat.status.set("等待操作确认".into());
                    chat.approval
                        .set(Some(Rc::new(Pending { request: req, plan })));
                }
            }
        }
    }
}

pub(super) fn tick_approval(chat: Chat) {
    let Some(p) = chat.approval.get_untracked() else {
        return;
    };
    let seconds = p.request.seconds_left(Instant::now());
    if seconds == 0 {
        chat.approval.set(None);
        p.request.reject("确认已过期, 未执行");
    } else if seconds != chat.approval_seconds.get_untracked() {
        chat.approval_seconds.set(seconds);
    }
}

fn consume(p: &Rc<Pending>, slot: &mut Option<Rc<Pending>>, approve: bool) -> bool {
    if !slot.as_ref().is_some_and(|live| Rc::ptr_eq(live, p)) {
        return false;
    }
    slot.take();
    if !approve || !p.request.valid() {
        p.request
            .reject("用户拒绝或确认已过期, 未执行. 停止本项操作, 不要自动重试");
        return false;
    }
    true
}

fn decide(ctx: &StudioCtx, chat: Chat, p: &Rc<Pending>, approve: bool) {
    let mut permitted = false;
    chat.approval
        .update(|live| permitted = consume(p, live, approve));
    if !permitted {
        return;
    }
    let req = &p.request;
    let Ok(now) = plan::prepare(ctx, &req.operation) else {
        return req.reject("操作条件已改变, 未执行");
    };
    if now != p.plan || !req.valid() {
        return req.reject("设备, 工程或目标值已改变, 未执行");
    }
    chat.status.set(format!("正在执行\"{}\"", now.title));
    let title = &now.title;
    chat.history
        .update(|h| h.push(Message::new("ABD-FOC", format!("已确认\"{title}\""))));
    execute(ctx, req, now);
}

fn execute(ctx: &StudioCtx, req: &Request, now: plan::Plan) {
    if !req.valid() {
        return req.reject("请求已过期");
    }
    let reply = req.reply.clone();
    if now.command["cmd"] == "export" {
        workbench::export(ctx, &now.command, reply);
        return;
    }
    if now.command["cmd"] == "connection_prompt" {
        ctx.call_rtlink("device.toggle", json!({}), None);
        let _=reply.send(json!({"ok":true,"message":"已请求连接, 请在设备编号窗口完成选择. 请查询状态, 不能视为已连接."}));
        return;
    }
    let method = now.command["method"].as_str().unwrap_or("");
    let sdo = method.starts_with("sdo.");
    let disconnect = method == "device.disconnect";
    if sdo {
        ctx.sdo_pending.set(Some("AI 助手".into()));
    }
    if disconnect {
        ctx.connection_pending.set(true);
    }
    let (tx, rx) = mpsc::channel();
    dispatch_local(ctx, &now.command, tx);
    let current = ctx.clone();
    ctx.spawn_task(async move {
        let result = loop {
            match rx.try_recv() {
                Ok(v) => break v,
                Err(mpsc::TryRecvError::Empty) => {
                    nsh_core::element::timer(Duration::from_millis(40)).await
                }
                Err(_) => break json!({"ok":false,"error":"执行结果未知, 请人工核对"}),
            }
        };
        if sdo {
            current.sdo_pending.set(None);
        }
        if disconnect {
            current.connection_pending.set(false);
        }
        let response = plan::report(&now.command, &result);
        let _ = reply.send(response);
    });
}

fn countdown(seconds: Signal<u64>) -> AnyElement {
    text(move || format!("仅本次有效, 剩余 {} 秒", seconds.get()))
        .text_xs()
        .text_color(move || {
            if seconds.get() <= 10 {
                pal::WARNING
            } else {
                pal::TEXT_MUTED
            }
        })
        .into_element()
}

pub(super) fn dialog(ctx: StudioCtx, chat: Chat, p: Rc<Pending>) -> AnyElement {
    let deny = ctx.clone();
    let no = p.clone();
    let confirm = p.clone();
    let expanded = p.plan.preview.is_some();
    view()
        .absolute()
        .top(px(58.))
        .right(px(16.))
        .w(px(if expanded { 960. } else { 464. }))
        .when(expanded, |v| v.h(relative(0.78)))
        .max_w(relative(0.92))
        .max_h(relative(0.85))
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(pal::WARNING_BORDER)
        .bg(pal::card_bg())
        .app_class("shadow-lg")
        .child(
            text("AI 助手 · 操作确认")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::WARNING),
        )
        .child(
            text(p.plan.title.clone())
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        )
        .child(
            nsh_core::element::scroll()
                .w_full()
                .min_h(px(0.))
                .max_h(relative(if expanded { 0.15 } else { 0.48 }))
                .child(
                    text(p.plan.detail.clone())
                        .text_sm()
                        .line_height(px(21.))
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .when_some(p.plan.preview.as_ref(), |v, data| {
            v.child(preview::render(data))
        })
        .child(countdown(chat.approval_seconds))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_shrink_0()
                .justify_end()
                .gap_2()
                .child(action_btn(
                    "拒绝",
                    None,
                    BtnTone::Outline,
                    false,
                    move || decide(&deny, chat, &no, false),
                ))
                .child(action_btn(
                    "确认执行",
                    None,
                    BtnTone::Danger,
                    false,
                    move || decide(&ctx, chat, &confirm, true),
                )),
        )
        .into_element()
}
