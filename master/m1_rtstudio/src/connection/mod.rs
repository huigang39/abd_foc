pub(crate) mod records;
use crate::ui::{
    state::StudioCtx,
    theme::pal,
    widgets::{BtnTone, action_btn, editable_input},
};
use nsh_core::{element::scroll, prelude::*};
use rt_shared::device_sn;
use serde_json::json;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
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
    let project_bound = ctx.link_full.get_untracked()["deviceProjectBound"] != false;
    if project_bound && request["project"] != ctx.code_state.get_untracked()["projectPath"] {
        ctx.push_toast("warning", "当前工程已切换", "请重新选择设备 SN");
        return;
    }
    let mut params = request["params"].clone();
    if !params.is_object() {
        params = json!({});
    }
    params["deviceSn"] = json!(sn);
    ctx.call_rtlink("device.connect", params, request["toast"].as_str());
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
        let filter_query = signal(String::new());
        let input = nsh_core::element::element_ref();
        let link_full = ctx.link_full.get_untracked();
        let unscanned_ethercat = link_full["transport"] == "ethercat"
            && link_full["connection"]["slaves"]
                .as_array()
                .is_none_or(Vec::is_empty);
        let project_bound = link_full["deviceProjectBound"] != false;
        let target_label = if unscanned_ethercat {
            "EtherCAT 从站 (连接时自动识别)".to_owned()
        } else if !project_bound {
            link_full["deviceTargetName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| link_full["deviceCapabilities"]["label"].as_str())
                .unwrap_or("外部设备")
                .to_owned()
        } else if link_full["transport"] == "serial" {
            link_full["deviceCapabilities"]["label"]
                .as_str()
                .unwrap_or("串口设备")
                .to_owned()
        } else {
            ctx.code_state.get_untracked()["projectName"]
                .as_str()
                .unwrap_or("当前工程")
                .to_owned()
        };
        let root = link_full["deviceRoot"].as_str().map(PathBuf::from);
        let enter = ctx.clone();
        let dbl_ctx = ctx.clone();
        let submit = ctx.clone();
        let history = root.as_deref().map(recent_devices).unwrap_or_default();
        let last_click: Rc<RefCell<Option<(String, Instant)>>> = Rc::new(RefCell::new(None));
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| prompt.set(None),
        );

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
                        text("连接设备")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(text(target_label).text_xs().text_color(pal::TEXT_SECONDARY)),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        text("设备 SN (选填)")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        editable_input(draft, input)
                            .on_change(move |s: &str| {
                                draft.set(s.to_owned());
                                filter_query.set(s.to_owned());
                            })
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
                            .placeholder("设备 SN (选填)")
                            .auto_focus(true)
                            .submit_behavior(nsh_core::element::SubmitBehavior::Submit)
                            .on_submit(move |s: &str| connect(&enter, s)),
                    )
                    .child(dynamic(move || {
                        let value = draft.get();
                        match device_sn::normalize(&value) {
                            Err(e) => text(e.to_owned())
                                .text_xs()
                                .text_color(pal::DANGER)
                                .into_element(),
                            Ok(_) => view().into_element(),
                        }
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
                        let filter = filter_query.get().trim().to_lowercase();
                        let mut list = view().flex().flex_col().gap_0p5().w_full();
                        for sn in history
                            .iter()
                            .filter(|sn| sn.to_lowercase().contains(&filter))
                        {
                            let selected = value.trim() == sn;
                            let choice = sn.clone();
                            let dbl = dbl_ctx.clone();
                            let last_click = Rc::clone(&last_click);
                            list = list.child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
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
                                    .on_press(move |e: &PressEvent| {
                                        let now = Instant::now();
                                        let double = {
                                            let prev = last_click.borrow();
                                            let same_item = prev
                                                .as_ref()
                                                .is_none_or(|(item, _)| item == &choice);
                                            (e.clicks >= 2 && same_item)
                                                || prev.as_ref().is_some_and(|(item, at)| {
                                                    item == &choice
                                                        && now.duration_since(*at)
                                                            <= Duration::from_millis(400)
                                                })
                                        };
                                        if double {
                                            *last_click.borrow_mut() = None;
                                            draft.set(choice.clone());
                                            connect(&dbl, &choice);
                                        } else {
                                            *last_click.borrow_mut() = Some((choice.clone(), now));
                                            draft.set(choice.clone());
                                            input.focus();
                                        }
                                    })
                                    .child(text(sn.clone()).text_xs().text_color(pal::TEXT_PRIMARY))
                                    .child(
                                        text(if selected { "已选择" } else { "选择" })
                                            .text_xs()
                                            .text_color(pal::TEXT_FAINT),
                                    ),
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
