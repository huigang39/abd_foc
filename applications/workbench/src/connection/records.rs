use super::*;
use nsh_core::element::blocking;
use serde_json::Value;

pub(crate) fn read(bin: &Path, dir: &Path, export: Option<(&str, i64)>) -> Result<Value, String> {
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("records").arg("--dir").arg(dir).arg("--compact");
    if let Some((flag, id)) = export {
        cmd.arg(flag).arg(id.to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|e| e.to_string())?;
    let doc: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| "无法读取设备记录，请检查 RTLink 版本")?;
    if !output.status.success() || doc["ok"] == false {
        return Err(doc["error"].as_str().unwrap_or("读取失败").to_owned());
    }
    Ok(doc)
}

fn request(ctx: &StudioCtx, dir: PathBuf, export: Option<(&'static str, i64)>) {
    let Some(bin) = ctx.orch.discovered().rtlink_bin else {
        ctx.push_toast("warning", "找不到 RTLink", "请检查工具路径");
        return;
    };
    let Some(mut pending) = ctx.connection_prompt.get_untracked() else {
        return;
    };
    if pending["reading"] == true {
        return;
    }
    pending["reading"] = json!(true);
    pending["recordsDir"] = json!(dir);
    ctx.connection_prompt.set(Some(pending.clone()));
    let owner = ctx.clone();
    ctx.spawn_task(async move {
        let result = blocking(move || read(&bin, &dir, export))
            .await
            .unwrap_or_else(|_| Err("读取任务未完成".into()));
        let current = owner.connection_prompt.get_untracked().as_ref() == Some(&pending);
        pending["reading"] = json!(false);
        match result {
            Ok(doc) if export.is_some() => {
                owner.push_toast(
                    "success",
                    "已导出设备记录",
                    doc["exportedPath"].as_str().unwrap_or(""),
                );
            }
            Ok(doc) => pending["records"] = doc,
            Err(e) => owner.push_toast("danger", "设备记录操作失败", e),
        }
        if current {
            owner.connection_prompt.set(Some(pending));
        }
    });
}

pub(super) fn button_for(
    ctx: &StudioCtx,
    root: Option<PathBuf>,
    draft: Signal<String>,
) -> AnyElement {
    let ctx = ctx.clone();
    dynamic(move || {
        let value = draft.get();
        let (Some(root), Ok(sn)) = (root.as_ref(), device_sn::normalize(&value)) else {
            return view().into_element();
        };
        let dir = root.join(sn.unwrap_or(device_sn::UNASSIGNED));
        if !dir.join("logs/logs.sqlite3").is_file() {
            return view().into_element();
        }
        let ctx = ctx.clone();
        action_btn("查看记录", None, BtnTone::Ghost, false, move || {
            ctx.connection_prompt.update(|prompt| {
                if let Some(p) = prompt {
                    p["draft"] = json!(value);
                }
            });
            request(&ctx, dir.clone(), None)
        })
    })
    .into_element()
}

pub(super) fn render(ctx: &StudioCtx, state: &Value) -> AnyElement {
    let dir = PathBuf::from(state["recordsDir"].as_str().unwrap_or_default());
    let sn = dir.file_name().unwrap_or_default().to_string_lossy();
    let busy = state["reading"] == true;
    let prompt = ctx.connection_prompt;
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
            let missing_curve = curve && !item["title"].is_string();
            let date = item[if curve { "recordedAt" } else { "startedAt" }]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(19)
                .collect::<String>()
                .replace('T', " ");
            let ctx = ctx.clone();
            let dir = dir.clone();
            let note = if missing_curve {
                " · 缺少曲线配置"
            } else if item["recordingError"].is_string() || (!curve && item["endedAt"].is_null()) {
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
                        busy || missing_curve,
                        move || request(&ctx, dir.clone(), Some((flag, id))),
                    )),
            );
        }
    }
    if count == 0 && !busy {
        list = list.child(
            text("暂无可导出的校准或示波器记录")
                .text_sm()
                .text_color(pal::TEXT_SECONDARY),
        );
    }
    let back = move || {
        prompt.update(|p| {
            if let Some(p) = p {
                p["records"] = Value::Null;
                p["recordsDir"] = Value::Null;
                p["reading"] = Value::Null;
            }
        })
    };
    on_key("escape", move |_| back());
    view()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
        .child(
            view()
                .flex()
                .flex_col()
                .w(px(450.))
                .p_4()
                .gap_3()
                .rounded_xl()
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::BORDER_STRONG)
                .child(
                    text(format!("设备记录 · {sn}"))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(scroll().w_full().max_h(px(305.)).child(list))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(if busy {
                                "正在处理…"
                            } else {
                                "导出文件保存在 calibration 或 scope 目录"
                            })
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(action_btn("返回", None, BtnTone::Outline, false, back)),
                ),
        )
        .into_element()
}
