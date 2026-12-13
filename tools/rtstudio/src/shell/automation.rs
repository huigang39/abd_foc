use super::*;
mod catalog;
mod control;

type Reply = std::sync::mpsc::Sender<Value>;

pub(super) fn start_automation(ctx: &StudioCtx) {
    type UiCmdItem = (Value, std::sync::mpsc::Sender<Value>);
    let (ui_tx, ui_rx) = std::sync::mpsc::channel::<UiCmdItem>();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 0)) else {
            return;
        };
        if let Ok(addr) = listener.local_addr() {
            let dir = std::env::temp_dir().join("rtstudio");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                dir.join("rtstudio-ui.json"),
                serde_json::to_vec_pretty(&json!({
                    "tool": "rtstudio",
                    "controlVersion":1,
                    "port": addr.port(),
                    "pid": std::process::id()
                }))
                .unwrap_or_default(),
            );
        }
        for stream in listener.incoming().flatten() {
            let tx = ui_tx.clone();
            std::thread::spawn(move || {
                let Ok(mut writer) = stream.try_clone() else {
                    return;
                };
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    let t = line.trim();
                    if t.is_empty() {
                        continue;
                    }
                    let resp = match serde_json::from_str::<Value>(t) {
                        Ok(cmd) => {
                            let timeout = if cmd["wait"] == true {
                                320
                            } else if cmd["cmd"] == "project" || cmd["cmd"] == "set" {
                                30
                            } else {
                                5
                            };
                            let (rtx, rrx) = std::sync::mpsc::channel();
                            if tx.send((cmd, rtx)).is_ok() {
                                rrx.recv_timeout(Duration::from_secs(timeout))
                                    .unwrap_or_else(
                                        |_| json!({"ok": false, "error": "ui thread timeout"}),
                                    )
                            } else {
                                json!({"ok": false, "error": "ui channel closed"})
                            }
                        }
                        Err(e) => json!({"ok": false, "error": e.to_string()}),
                    };
                    if let Ok(s) = serde_json::to_string(&resp)
                        && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
                    {
                        break;
                    }
                }
            });
        }
    });

    let ui_auto_ctx = ctx.clone();
    let _ = set_interval(Duration::from_millis(30), move || {
        while let Ok((cmd, reply_tx)) = ui_rx.try_recv() {
            match control::handle(&ui_auto_ctx, &cmd, &reply_tx) {
                Ok(Some(mut result)) => {
                    result["ok"] = true.into();
                    let _ = reply_tx.send(result);
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = reply_tx.send(json!({"ok":false,"error":e}));
                }
            }
        }
    });
}

fn modal(ui_auto_ctx: &StudioCtx, cmd: &Value) {
    if let Some(v) = cmd["status"].as_bool() {
        ui_auto_ctx.show_device_status(v);
    }
    if let Some(v) = cmd["tools"].as_bool() {
        ui_auto_ctx.show_tools_modal.set(v);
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
    let code = ui_auto_ctx.code_state.get_untracked();
    let lf = ui_auto_ctx.link_full.get_untracked();
    let lfast = ui_auto_ctx.link_fast.get_untracked();

    let notifs: Vec<Value> = ui_auto_ctx
        .notifications
        .get_untracked()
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
    let scope_rows = ui_auto_ctx.scope_buf.borrow().rows.len();
    let mut out = json!({
        "ok": true,
        "booting": ui_auto_ctx.booting.get_untracked(),
        "workbenchPath":ui_auto_ctx.workbench_path.get_untracked(),
        "projectRevision": code["revision"],
        "scopeValueLabels":ui_auto_ctx.scope_value_labels.get_untracked(),
        "scopeViews":ui_auto_ctx.scope_controls.borrow().iter().filter_map(|(id,op)|op(&Value::Null).ok().map(|v|(id.clone(),v))).collect::<BTreeMap<_,_>>(),
        "showToolsModal":ui_auto_ctx.show_tools_modal.get_untracked(),
        "activeWorkspace": ui_auto_ctx.active_workspace.get_untracked(),
        "activePages": ui_auto_ctx.active_pages.get_untracked(),
        "dockPanels": dock_panels,
        "uiState": ui_auto_ctx.ui_state.get_untracked(),
        "activeJob": ui_auto_ctx.active_job.get_untracked(),
        "jobProgress": ui_auto_ctx.job_progress.get_untracked(),
        "showStatusModal": false,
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
        "diagnostics": lfast["diagnostics"],
        "logs": lfast["logs"],
        "scopeSampleRows": scope_rows,
        "scopeUpdates": ui_auto_ctx.scope_gen.get_untracked(),
        "scopePaints":ui_auto_ctx.scope_paints.get(),
        "scopeSeq": ui_auto_ctx.scope_buf.borrow().seq,
        "toolchainsPending": code["buildEnv"]["toolchainsPending"],
        "scopeChannelCount": ui_auto_ctx.scope_buf.borrow().channels.len(),
    });
    out["statusTab"] = json!(ui_auto_ctx.ui_state.get_untracked()["control_tab"] == "status");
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
            .filter(|e| crate::renderer::visible_sdo_entry(e, offline))
            .count()
    );
    out
}
