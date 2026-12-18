pub(crate) mod records;
use nsh_base::button;
use nsh_core::{element::scroll, prelude::*};
use rt_shared::device_sn;
use rtstudio_ui::{
    state::StudioCtx,
    theme::pal,
    widgets::{BtnTone, action_btn, editable_input},
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn recent_devices(root: &Path) -> Vec<String> {
    let mut devices = Vec::new();
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let Some(sn) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|t| t.is_dir())
            || !matches!(device_sn::normalize(&sn), Ok(Some(_)))
        {
            continue;
        }
        let logs = entry.path().join("logs/logs.sqlite3");
        if let Ok(time) = logs.metadata().and_then(|m| m.modified()) {
            devices.push((time, sn));
        }
    }
    devices.sort_unstable_by(|a, b| b.cmp(a));
    devices.into_iter().map(|(_, sn)| sn).collect()
}

fn connect(ctx: &StudioCtx, input: &str) {
    let Some(request) = ctx.connection_prompt.get_untracked() else {
        return;
    };
    let Ok(sn) = device_sn::normalize(input) else {
        return;
    };
    ctx.connection_prompt.set(None);
    if ctx.link_fast.get_untracked()["connected"] == true {
        return;
    }
    if request["project"] != ctx.code_state.get_untracked()["projectPath"] {
        ctx.push_toast("warning", "当前工程已切换", "请重新选择设备 SN");
        return;
    }
    let mut params = request["params"].clone();
    if !params.is_object() {
        params = json!({});
    }
    params["deviceSn"] = json!(sn);
    ctx.call_rtlink("conn.connect", params, request["toast"].as_str());
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let ctx = ctx.clone();
    let prompt = ctx.connection_prompt;
    dynamic(move || {
        let Some(request) = prompt.get() else {
            return view().into_element();
        };
        if request["recordsDir"].is_string()
            && (request["records"].is_object() || request["reading"] == true)
        {
            return records::render(&ctx, &request);
        }
        let draft = signal(request["draft"].as_str().unwrap_or_default().to_owned());
        let input = nsh_core::element::element_ref();
        let project = ctx.code_state.get_untracked()["projectName"]
            .as_str()
            .unwrap_or("当前工程")
            .to_owned();
        let root = ctx.link_full.get_untracked()["deviceRoot"]
            .as_str()
            .map(PathBuf::from);
        let enter = ctx.clone();
        let submit = ctx.clone();
        let history = root.as_deref().map(recent_devices).unwrap_or_default();
        on_key("escape", move |_| prompt.set(None));

        let mut card = view()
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
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text("连接关节")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(text(project).text_xs().text_color(pal::TEXT_SECONDARY)),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        text("设备 SN（选填）")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        editable_input(draft, input)
                            .test_id("device-sn-input")
                            .w_full()
                            .h(px(34.))
                            .px_2p5()
                            .rounded_md()
                            .bg(pal::card_bg())
                            .border_1()
                            .border_color(pal::control_border())
                            .text_sm()
                            .text_color(pal::TEXT_PRIMARY)
                            .placeholder("输入设备编号，或留空直接连接")
                            .auto_focus(true)
                            .submit_behavior(nsh_core::element::SubmitBehavior::Submit)
                            .on_submit(move |s: &str| connect(&enter, s)),
                    )
                    .child(dynamic(move || {
                        let value = draft.get();
                        let (hint, color) = match device_sn::normalize(&value) {
                            Err(e) => (e.to_owned(), pal::DANGER),
                            Ok(sn) => (
                                format!(
                                    "记录目录  devices/{}/",
                                    sn.unwrap_or(device_sn::UNASSIGNED)
                                ),
                                pal::TEXT_SECONDARY,
                            ),
                        };
                        text(hint).text_xs().text_color(color).into_element()
                    })),
            );
        if !history.is_empty() {
            card = card.child(
                view()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(text("最近使用").text_xs().text_color(pal::TEXT_SECONDARY))
                    .child(scroll().w_full().max_h(px(150.)).child(dynamic(move || {
                        let value = draft.get();
                        let filter = value.trim().to_lowercase();
                        let mut list = view().flex().flex_col().gap_0p5().w_full();
                        let mut any = false;
                        for sn in history
                            .iter()
                            .filter(|sn| sn.to_lowercase().contains(&filter))
                        {
                            any = true;
                            let selected = value.trim() == sn;
                            let choice = sn.clone();
                            list = list.child(
                                button()
                                    .w_full()
                                    .h(px(29.))
                                    .px_2()
                                    .rounded_md()
                                    .bg(if selected {
                                        pal::MUTED_BG
                                    } else {
                                        pal::HOVER_CLEAR
                                    })
                                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                                    .cursor(Cursor::Pointer)
                                    .on_press(move || {
                                        draft.set(choice.clone());
                                        input.focus();
                                    })
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                text(sn.clone())
                                                    .text_xs()
                                                    .text_color(pal::TEXT_PRIMARY),
                                            )
                                            .child(
                                                text(if selected { "已选择" } else { "选择" })
                                                    .text_xs()
                                                    .text_color(pal::TEXT_FAINT),
                                            ),
                                    ),
                            );
                        }
                        if !any {
                            list = list.child(
                                text("新编号将在连接时加入记录")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            );
                        }
                        list.into_element()
                    }))),
            );
        }
        let buttons = view()
            .flex()
            .flex_row()
            .justify_end()
            .items_center()
            .gap_2()
            .child(records::button_for(&ctx, root, draft))
            .child(action_btn(
                "取消",
                None,
                BtnTone::Outline,
                false,
                move || prompt.set(None),
            ))
            .child(dynamic(move || {
                let value = draft.get();
                let ctx = submit.clone();
                let invalid = device_sn::normalize(&value).is_err();
                action_btn(
                    if value.trim().is_empty() {
                        "不填 SN 连接"
                    } else {
                        "连接"
                    },
                    Some("connection"),
                    BtnTone::Primary,
                    invalid,
                    move || connect(&ctx, &draft.get_untracked()),
                )
            }));
        view()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
            .child(card.child(buttons))
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_choices_are_project_scoped_and_skip_unassigned_sessions() {
        let root = tempfile::tempdir().unwrap();
        for sn in ["设备A-001", device_sn::UNASSIGNED, "设备B-002"] {
            let dir = root.path().join(sn).join("logs");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("logs.sqlite3"), []).unwrap();
        }
        let mut list = recent_devices(root.path());
        list.sort();
        assert_eq!(list, ["设备A-001", "设备B-002"]);
        assert!(recent_devices(&root.path().join("other")).is_empty());
    }
}
