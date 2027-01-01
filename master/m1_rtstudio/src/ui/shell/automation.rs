use super::*;
mod catalog;
mod control;
mod floating;
pub use floating::detach as detach_panel;

type Reply = std::sync::mpsc::Sender<Value>;

pub(super) fn start_automation(ctx: &StudioCtx) {
    type UiCmdItem = (Value, std::sync::mpsc::Sender<Value>);
    let (ui_tx, ui_rx) = std::sync::mpsc::channel::<UiCmdItem>();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = std::sync::Arc::clone(&stop);
    let mut shm_path = crate::ui::cli_client::ui_shm_file();
    if rt_shared::shm::ShmCommandClient::open(&shm_path)
        .is_ok_and(|c| c.is_alive() && c.server_pid() != std::process::id())
    {
        shm_path = shm_path.with_file_name(format!("rtstudio-ui-{}.shm", std::process::id()));
    }
    if let Ok(th) = std::thread::Builder::new()
        .name("rtstudio-ui-shm".into())
        .spawn(move || {
            let Ok(server) = rt_shared::shm::ShmCommandServer::create(&shm_path) else {
                return;
            };
            server.serve_raw(&stop_thread, |raw, _progress| {
                let Ok(mut cmd) = serde_json::from_slice::<Value>(raw) else {
                    let err = json!({"ok": false, "error": "invalid json"});
                    return Ok(serde_json::to_vec(&err).unwrap_or_default());
                };
                if cmd.get("cmd").is_none()
                    && let Some(act) = cmd["action"].as_str().map(str::to_owned)
                {
                    let mut merged = cmd["params"].as_object().cloned().unwrap_or_default();
                    merged.insert("cmd".into(), Value::String(act));
                    cmd = Value::Object(merged);
                }
                let timeout = if cmd["wait"] == true {
                    320
                } else if cmd["cmd"] == "project" || cmd["cmd"] == "set" || cmd["cmd"] == "invoke" {
                    30
                } else {
                    5
                };
                let (rtx, rrx) = std::sync::mpsc::channel();
                let resp = if ui_tx.send((cmd, rtx)).is_ok() {
                    rrx.recv_timeout(Duration::from_secs(timeout))
                        .unwrap_or_else(|_| json!({"ok": false, "error": "ui thread timeout"}))
                } else {
                    json!({"ok": false, "error": "ui channel closed"})
                };
                Ok(serde_json::to_vec(&resp).unwrap_or_default())
            });
            server.shutdown();
            let _ = std::fs::remove_file(&shm_path);
        })
    {
        ctx.orch.register_ui_shm(stop, th);
    }

    let ui_auto_ctx = ctx.clone();
    set_interval(Duration::from_millis(8), move || {
        while let Ok((cmd, reply_tx)) = ui_rx.try_recv() {
            dispatch_local(&ui_auto_ctx, &cmd, reply_tx);
        }
    });
}

pub fn dispatch_local(ctx: &StudioCtx, cmd: &Value, reply: Reply) {
    match control::handle(ctx, cmd, &reply) {
        Ok(Some(mut result)) => {
            result["ok"] = true.into();
            let _ = reply.send(result);
        }
        Ok(None) => {}
        Err(e) => {
            let _ = reply.send(json!({"ok":false,"error":e}));
        }
    }
}

fn modal(ui_auto_ctx: &StudioCtx, cmd: &Value) {
    if let Some(v) = cmd["status"].as_bool() {
        ui_auto_ctx.show_device_status(v);
    }
    if let Some(v) = cmd["connectionSettings"].as_bool() {
        if v {
            ui_auto_ctx.connection_prompt.set(None);
        }
        ui_auto_ctx.show_connection_settings.set(v);
    }
    if let Some(v) = cmd["connectionPrompt"].as_bool() {
        if v {
            ui_auto_ctx.show_connection_settings.set(false);
            ui_auto_ctx.show_remote_collab.set(false);
            if ui_auto_ctx.connection_prompt.get_untracked().is_none() {
                ui_auto_ctx.connection_prompt.set(Some(json!({
                    "params": {},
                    "project": ui_auto_ctx.code_state.get_untracked()["projectPath"]
                })));
            }
        } else {
            ui_auto_ctx.connection_prompt.set(None);
        }
    }
    if let Some(id) = cmd["notificationId"].as_u64() {
        let found = ui_auto_ctx
            .notifications
            .get_untracked()
            .into_iter()
            .find(|item| item.id == id);
        ui_auto_ctx.notification_detail.set(found);
    }
    if let Some(q) = cmd["sdoSearch"].as_str() {
        ui_auto_ctx.sdo_search.set(q.into());
    }
    if let Some(g) = cmd["sdoGroup"].as_str() {
        ui_auto_ctx.sdo_group.set(g.to_owned());
    }
    if let Some(l) = cmd["sdoLayer"].as_str() {
        ui_auto_ctx.sdo_layer.set(l.to_owned());
    }
    if let Some(g) = cmd["pdoGroup"].as_str() {
        ui_auto_ctx.pdo_group.set(g.to_owned());
    }
}

fn inspect(ui_auto_ctx: &StudioCtx) -> Value {
    let style = crate::ui::theme::live::current();
    let code = ui_auto_ctx.code_state.get_untracked();
    let lf = ui_auto_ctx.link_full.get_untracked();
    let lfast = ui_auto_ctx.link_fast.get_untracked();

    let history = ui_auto_ctx.notifications.get_untracked();
    let visible = ui_auto_ctx.toast_contents.get_untracked();
    let status_notice_id = status::status_notice(&history, &visible).map(|(_, item)| item.id);
    let notifs: Vec<Value> = history
        .iter()
        .take(10)
        .map(|n| {
            json!({
                "id": n.id,
                "tone": n.tone,
                "title": n.title,
                "detail": n.detail
            })
        })
        .collect();
    let dock_panels: BTreeMap<String, Vec<String>> = ui_auto_ctx
        .dock_layouts
        .get_untracked()
        .iter()
        .map(|(k, l)| (k.clone(), collect_layout_panels(l)))
        .collect();
    let scope_rows = ui_auto_ctx.scope_buf.borrow().len();
    let mut out = json!({
        "ok": true,
        "booting": ui_auto_ctx.is_booting(),
        "startupStage": ui_auto_ctx.startup.get_untracked(),
        "workbenchPath":ui_auto_ctx.workbench_path.get_untracked(),
        "projectRevision": code["revision"],
        "scopeValueLabels":ui_auto_ctx.scope_value_labels.get_untracked(),
        "singleTurn":ui_auto_ctx.position_view.get_untracked(),
        "scopeViews":ui_auto_ctx.scope_controls.borrow().iter().filter_map(|(id,op)|op(&Value::Null).ok().map(|v|(id.clone(),v))).collect::<BTreeMap<_,_>>(),
        "showConnectionSettings":ui_auto_ctx.show_connection_settings.get_untracked(),
        "activeWorkspace": ui_auto_ctx.active_workspace.get_untracked(),
        "activePages": ui_auto_ctx.active_pages.get_untracked(),
        "dockPanels": dock_panels,
        "uiState": ui_auto_ctx.ui_state.get_untracked().as_ref(),
        "activeJob": ui_auto_ctx.active_job.get_untracked(),
        "jobProgress": ui_auto_ctx.job_progress.get_untracked(),
        "notifications": notifs,
        "sdoSearch":ui_auto_ctx.sdo_search.get_untracked(),
        "notificationId":ui_auto_ctx.notification_detail.get_untracked().map(|item|item.id),
        "projectName": code["projectName"],
        "projectPath": code["projectPath"],
        "dirty": code["dirty"],
        "lastBuildStatus": code["lastBuildStatus"],
        "validation": code["validation"],
        "flashPlan": code["flashPlan"],
        "linkConnected": lfast["connected"],
        "linkEnabled": lfast["enabled"],
        "actualSampleHz": lfast["actualSampleHz"],
        "linkStatus": lfast["statusSummary"],
        "linkConnection": lf["connection"],
        "txpdoValues": lfast["txpdoValues"],
        "rxpdoValues": lfast["rxpdoValues"],
        "workflows": lfast["workflows"],
        "diagnostics": *ui_auto_ctx.device_diagnostics.get_untracked(),
        "logs": lfast["logs"],
        "scopeSampleRows": scope_rows,
        "scopeUpdates": ui_auto_ctx.scope_gen.get_untracked(),
        "scopePaints":ui_auto_ctx.scope_paints.get(),
        "scopeSeq": ui_auto_ctx.scope_buf.borrow().seq,
        "toolchainsPending": code["buildEnv"]["toolchainsPending"],
        "scopeChannelCount": ui_auto_ctx.scope_buf.borrow().channels.len(),
    });
    out["developerMode"] = json!(ui_auto_ctx.developer_mode.get_untracked());
    out["showDeveloperPrompt"] = json!(ui_auto_ctx.show_developer_prompt.get_untracked());
    out["appearance"] = json!(ui_auto_ctx.appearance_pref.get_untracked());
    out["linkTransport"] = lfast["transport"].clone();
    out["faultBits"] = lfast["txpdoValues"]["fault_bits"].clone();
    out["faultWords"] = lfast["statusSummary"]["faultWords"].clone();
    out["errorCode"] = lfast["txpdoValues"]["error_code"].clone();
    out["scopeChannels"] = json!(ui_auto_ctx.scope_buf.borrow().channels.clone());
    out["floatingPanels"] = json!(ui_auto_ctx.floating_panel_ids());
    (crate::ui::extension::current().snapshot)(ui_auto_ctx, &lfast, &mut out);
    out["presentation"] = json!({
        "preview": ui_auto_ctx.preview_design.get_untracked().is_some(),
        "gap": style.layout.gap,
        "rowPadding": style.layout.row_padding,
        "columnMinWidth": style.layout.column_min_width,
        "rebuildPending": ui_auto_ctx.rebuild_pending.get_untracked(),
        "pageColumns": ui_auto_ctx.page_columns.get()
    });
    out["guideStep"] = json!(ui_auto_ctx.guide.step.get_untracked().map(|step| step + 1));
    out["guideTarget"] = ui_auto_ctx.guide.snapshot();
    out["statusNoticeId"] = json!(status_notice_id);
    out["visibleToastIds"] = json!(
        ui_auto_ctx
            .visible_toasts
            .get_untracked()
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>()
    );
    out["showConnectionPrompt"] = json!(ui_auto_ctx.connection_prompt.get_untracked().is_some());
    out["screenRecording"] = match ui_auto_ctx.screen_recording.get_untracked() {
        capture::ScreenRecordingPhase::Idle => json!("idle"),
        capture::ScreenRecordingPhase::Recording { .. } => json!("recording"),
        capture::ScreenRecordingPhase::Saving => json!("saving"),
    };
    for key in ["deviceSn", "sessionDir", "recording", "recordingError"] {
        out[key] = lfast[key].clone();
    }
    out["statusTab"] = json!(ui_auto_ctx.device_status_shown());
    let offline = lfast["connected"] != true || lf["connected"] != true;
    let entries = if offline {
        &code["sdoPreview"]
    } else {
        &lf["sdoEntries"]
    };
    out["sdoSource"] = if offline {
        json!("offline")
    } else {
        lf["sdoSource"].clone()
    };
    out["sdoReadOnly"] = json!(offline);
    out["sdoGroup"] = json!(ui_auto_ctx.sdo_group.get_untracked());
    out["sdoCount"] = json!(
        entries
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| crate::ui::state::sdo::visible_sdo_entry(e, offline))
            .count()
    );
    out["sdoLoaded"] =
        json!(!offline && lf["sdoEntries"].as_array().is_some_and(|a| !a.is_empty()));
    out["sdoModifiedCount"] = json!(
        entries
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["modified"] == true)
            .count()
    );
    out
}
