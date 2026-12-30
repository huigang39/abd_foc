use super::*;
use nsh_core::{
    element::{blocking, pick_paths},
    file_dialog::OpenDialog,
};
use serde_json::Value;

pub(crate) async fn pick_export_folder(
    title: &str,
    default_dir: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let mut dialog = OpenDialog::folders().title(title);
    if let Some(dir) = default_dir.filter(|p| p.is_dir()) {
        dialog = dialog.directory(dir);
    }
    pick_paths(dialog)
        .await
        .map(|paths| paths.and_then(|mut list| list.drain(..).next()))
        .map_err(|e| rt_shared::diagnostics::with_detail("未能打开目录选择对话框", e.to_string()))
}

pub(crate) fn read(
    db_path: &Path,
    model: Option<&str>,
    sn: Option<&str>,
    export: Option<(&str, i64)>,
    output_dir: Option<&Path>,
) -> Result<Value, String> {
    let (session_id, calibration_id) = match export {
        Some(("--session", id)) => (Some(id), None),
        Some(("--calibration", id)) => (None, Some(id)),
        Some((other, _)) => return Err(format!("不支持的记录导出参数: {other}")),
        None => (None, None),
    };
    rtlink::daemon::recordings_to(
        db_path,
        model.filter(|s| !s.is_empty()),
        sn.filter(|s| !s.is_empty()),
        session_id,
        calibration_id,
        output_dir,
    )
}

fn has_sessions(db_path: &Path, model: &str, unit_sn: &str) -> bool {
    if !db_path.is_file() || model.trim().is_empty() {
        return false;
    }
    let Ok(db) = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    let _ = db.busy_timeout(Duration::from_millis(600));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");
    db.query_row(
        "SELECT 1 FROM sessions WHERE model = ?1 AND unit_sn = ?2 LIMIT 1",
        params![model, unit_sn],
        |_| Ok(()),
    )
    .is_ok()
}

fn request(
    ctx: &StudioCtx,
    db_path: PathBuf,
    model: String,
    sn: String,
    export: Option<(&'static str, i64)>,
    output_dir: Option<PathBuf>,
) {
    let mut pending = ctx.connection_prompt.get_untracked();
    if let Some(ref p) = pending {
        if p["reading"] == true {
            return;
        }
    } else if export.is_none() {
        return;
    }
    if let Some(ref mut p) = pending {
        p["reading"] = json!(true);
        p["recordsDb"] = json!(db_path);
        p["recordsModel"] = json!(model);
        p["recordsSn"] = json!(sn);
        ctx.connection_prompt.set(Some(p.clone()));
    }
    let owner = ctx.clone();
    ctx.spawn_task(async move {
        let result = blocking(move || {
            read(
                &db_path,
                Some(&model),
                Some(&sn),
                export,
                output_dir.as_deref(),
            )
        })
        .await
        .unwrap_or_else(|_| Err("读取任务未完成".into()));
        let current = pending
            .as_ref()
            .is_some_and(|p| owner.connection_prompt.get_untracked().as_ref() == Some(p));
        if let Some(ref mut p) = pending {
            p["reading"] = json!(false);
        }
        match result {
            Ok(doc) if export.is_some() => {
                owner.push_toast(
                    "success",
                    "已导出设备记录",
                    doc["exportedPath"].as_str().unwrap_or(""),
                );
            }
            Ok(doc) => {
                if let Some(ref mut p) = pending {
                    p["records"] = doc;
                }
            }
            Err(e) => owner.push_toast("danger", "设备记录操作失败", e),
        }
        if current && let Some(p) = pending {
            owner.connection_prompt.set(Some(p));
        }
    });
}

fn export_with_dialog(
    ctx: &StudioCtx,
    db_path: PathBuf,
    model: String,
    sn: String,
    flag: &'static str,
    id: i64,
    curve: bool,
) {
    let owner = ctx.clone();
    let title = if curve {
        "选择校准曲线导出文件夹"
    } else {
        "选择 CSV 导出文件夹"
    };
    let default_dir = db_path.parent().map(Path::to_path_buf);
    ctx.spawn_task(async move {
        match pick_export_folder(title, default_dir.as_deref()).await {
            Ok(Some(out_dir)) => {
                request(&owner, db_path, model, sn, Some((flag, id)), Some(out_dir))
            }
            Ok(None) => {}
            Err(err) => owner.push_toast("danger", "无法选择导出文件夹", err),
        }
    });
}

pub(super) fn button_for(
    ctx: &StudioCtx,
    db_path: Option<PathBuf>,
    model: Memo<String>,
    draft: Signal<String>,
    identify: Signal<IdentifyState>,
    identified: Signal<Option<Value>>,
) -> AnyElement {
    let ctx = ctx.clone();
    dynamic(move || {
        let value = draft.get();
        let model = model.get();
        let id_state = identify.get();
        let Some(db) = db_path.as_ref() else {
            return view().into_element();
        };
        let (unit_sn, title) = match id_state {
            IdentifyState::Done(ref info) if info.mcu_uid.is_some() => {
                let uid = info.mcu_uid.as_deref().unwrap_or_default();
                let sn = info.effective_unit_sn().unwrap_or(uid).to_owned();
                let label = device_sn::normalize(&value)
                    .ok()
                    .flatten()
                    .or(info.label.as_deref());
                let title = device_sn::format_sample_title(&sn, label, Some(uid));
                (sn, title)
            }
            _ => {
                let Ok(sn) = device_sn::normalize(&value) else {
                    return view().into_element();
                };
                let sn = sn.unwrap_or(device_sn::UNASSIGNED).to_owned();
                let title = device_sn::format_sample_title(&sn, None, None);
                (sn, title)
            }
        };
        if !has_sessions(db, &model, &unit_sn) {
            return view().into_element();
        }
        let ctx = ctx.clone();
        let db = db.clone();
        action_btn("查看记录", None, BtnTone::Ghost, false, move || {
            let cached = identified.get_untracked();
            ctx.connection_prompt.update(|prompt| {
                if let Some(p) = prompt {
                    p["draft"] = json!(value);
                    p["recordsTitle"] = json!(title);
                    if let Some(id_val) = cached.clone() {
                        p["identified"] = id_val;
                    }
                }
            });
            request(&ctx, db.clone(), model.clone(), unit_sn.clone(), None, None)
        })
    })
    .into_element()
}

pub(super) fn render(ctx: &StudioCtx, state: &Value) -> AnyElement {
    let db_path = PathBuf::from(state["recordsDb"].as_str().unwrap_or_default());
    let model = state["recordsModel"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let sn = state["recordsSn"]
        .as_str()
        .unwrap_or(device_sn::UNASSIGNED)
        .to_owned();
    let title = state["recordsTitle"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| device_sn::format_sample_title(&sn, None, None));
    let busy = state["reading"] == true;
    let prompt_ctx = ctx.clone();
    let mut list = view().flex().flex_col().gap_2().w_full();
    let mut count = 0;
    for (key, label, flag) in [
        ("calibrations", "校准", "--calibration"),
        ("sessions", "示波器", "--session"),
    ] {
        let Some(items) = state["records"][key].as_array() else {
            continue;
        };
        for item in items {
            let Some(id) = item["id"].as_i64() else {
                continue;
            };
            let n = item["samples"].as_i64().unwrap_or(0);
            let curve = key == "calibrations";
            if !curve && n == 0 {
                continue;
            }
            let kind = item["title"]
                .as_str()
                .filter(|title| !title.trim().is_empty())
                .or_else(|| item["workflow"].as_str())
                .unwrap_or(label);
            let date = item[if curve { "recordedAt" } else { "startedAt" }]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(19)
                .collect::<String>()
                .replace('T', " ");
            let ctx = ctx.clone();
            let db_path = db_path.clone();
            let model = model.clone();
            let sn = sn.clone();
            let note =
                if item["recordingError"].is_string() || (!curve && item["endedAt"].is_null()) {
                    " · 记录不完整"
                } else {
                    ""
                };
            count += 1;
            list = list.child(
                view()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .py_1()
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                text(kind.to_owned())
                                    .text_sm()
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(
                                text(format!("{date} · {n} 点{note}"))
                                    .text_xs()
                                    .text_color(pal::TEXT_SECONDARY),
                            ),
                    )
                    .child(action_btn(
                        if curve { "导出曲线" } else { "导出 CSV" },
                        None,
                        BtnTone::Outline,
                        busy,
                        move || {
                            export_with_dialog(
                                &ctx,
                                db_path.clone(),
                                model.clone(),
                                sn.clone(),
                                flag,
                                id,
                                curve,
                            )
                        },
                    )),
            );
        }
    }
    if count == 0 && !busy {
        list = list.child(crate::ui::widgets::empty_state_compact(
            "archive",
            "暂无可导出的校准或示波器记录",
        ));
    }
    let back = move || {
        let _ = prompt_ctx.step_back_connection_records();
    };
    let header = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3p5()
        .py_2p5()
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .min_w(px(0.0))
                .child(
                    icon_svg("archive", 15.0)
                        .flex_shrink_0()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    text(format!("设备记录 · {title}"))
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .into_element();
    let body = scroll()
        .w_full()
        .max_h(px(296.0))
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_3p5()
                .py_2p5()
                .child(list),
        )
        .into_element();
    let footer = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3p5()
        .py_2()
        .border_t_1()
        .border_color(pal::BORDER)
        .child(
            text(if busy { "正在处理..." } else { "" })
                .text_xs()
                .text_color(pal::TEXT_SECONDARY),
        )
        .child(action_btn("返回", None, BtnTone::Outline, false, back))
        .into_element();
    popover_shell(header, body, footer)
}
