pub(crate) mod records;
use crate::ui::{
    state::StudioCtx,
    theme::pal,
    widgets::{BtnTone, action_btn, editable_input},
};
use nsh_core::{
    element::{blocking, scroll},
    prelude::*,
};
use rt_shared::device_sn;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecentDevice {
    unit_sn: String,
    label: Option<String>,
    mcu_uid: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct IdentifyInfo {
    pub(super) mcu_uid: Option<String>,
    pub(super) unit_sn: Option<String>,
    pub(super) label: Option<String>,
    pub(super) known: bool,
    pub(super) other_model: Option<String>,
    pub(super) other_label: Option<String>,
    pub(super) other_unit_sn: Option<String>,
    pub(super) model: Option<String>,
    pub(super) target_name: Option<String>,
}

impl IdentifyInfo {
    fn from_value(v: &Value) -> Self {
        let opt_str = |key: &str| {
            v[key]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Self {
            mcu_uid: opt_str("mcuUid"),
            unit_sn: opt_str("unitSn"),
            label: opt_str("label"),
            known: v["known"] == true,
            other_model: opt_str("otherModel"),
            other_label: opt_str("otherLabel"),
            other_unit_sn: opt_str("otherUnitSn"),
            model: opt_str("model"),
            target_name: opt_str("targetName"),
        }
    }

    pub(super) fn effective_unit_sn(&self) -> Option<&str> {
        self.unit_sn.as_deref().or(self.mcu_uid.as_deref())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum IdentifyState {
    Probing,
    Done(IdentifyInfo),
}

fn recent_devices(db_path: &Path, model: &str) -> Vec<RecentDevice> {
    if !db_path.is_file() || model.trim().is_empty() {
        return Vec::new();
    }
    let Ok(db) = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return Vec::new();
    };
    let _ = db.busy_timeout(Duration::from_millis(600));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");

    let mut meta_by_unit: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    let mut uid_order: Vec<String> = Vec::new();
    let uid_rows: Vec<(String, String, String)> = if let Ok(mut stmt) = db.prepare(
        "SELECT unit_sn, mcu_uid, label FROM device_uids
         WHERE model = ?1
         ORDER BY updated_at DESC",
    ) {
        stmt.query_map(params![model], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .ok()
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    } else {
        Vec::new()
    };

    for (sn, uid, raw_label) in uid_rows {
        if let Ok(Some(clean)) = device_sn::normalize(&sn) {
            let key = clean.to_owned();
            let label = device_sn::normalize(&raw_label)
                .ok()
                .flatten()
                .map(str::to_owned);
            if !meta_by_unit.contains_key(&key) {
                uid_order.push(key.clone());
                meta_by_unit.insert(key, (uid, label));
            }
        }
    }

    let make_entry = |key: String, meta: &BTreeMap<String, (String, Option<String>)>| {
        let (mcu_uid, label) = match meta.get(&key) {
            Some((uid, lbl)) => (Some(uid.clone()), lbl.clone()),
            None => (device_sn::is_uid_key(&key).then(|| key.clone()), None),
        };
        RecentDevice {
            unit_sn: key,
            label,
            mcu_uid,
        }
    };

    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT unit_sn FROM sessions
         WHERE model = ?1 AND unit_sn != ?2
         GROUP BY unit_sn
         ORDER BY MAX(id) DESC",
    ) && let Ok(rows) = stmt.query_map(params![model, device_sn::UNASSIGNED], |r| {
        r.get::<_, String>(0)
    }) {
        for sn in rows.flatten() {
            if let Ok(Some(clean)) = device_sn::normalize(&sn) {
                let key = clean.to_owned();
                if seen.insert(key.clone()) {
                    result.push(make_entry(key, &meta_by_unit));
                }
            }
        }
    }

    for key in uid_order {
        if seen.insert(key.clone()) {
            result.push(make_entry(key, &meta_by_unit));
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT unit_sn FROM units
         WHERE model = ?1 AND unit_sn != ?2 AND deleted_at IS NULL
         ORDER BY updated_at DESC",
    ) && let Ok(rows) = stmt.query_map(params![model, device_sn::UNASSIGNED], |r| {
        r.get::<_, String>(0)
    }) {
        for sn in rows.flatten() {
            if let Ok(Some(clean)) = device_sn::normalize(&sn) {
                let key = clean.to_owned();
                if seen.insert(key.clone()) {
                    result.push(make_entry(key, &meta_by_unit));
                }
            }
        }
    }
    result
}

fn connect(ctx: &StudioCtx, input: &str, id_state: &IdentifyState) {
    let Some(request) = ctx.connection_prompt.get_untracked() else {
        return;
    };
    let Ok(normalized) = device_sn::normalize(input) else {
        return;
    };
    ctx.connection_prompt.set(None);
    if ctx.link_fast.get_untracked()["connected"] == true {
        return;
    }
    let project_bound = ctx.link_full.get_untracked()["deviceProjectBound"] != false;
    if project_bound && request["project"] != ctx.code_state.get_untracked()["projectPath"] {
        ctx.push_toast("warning", "当前工程已切换", "请重新连接设备");
        return;
    }
    let mut params = request["params"].clone();
    if !params.is_object() {
        params = json!({});
    }
    match id_state {
        IdentifyState::Done(info) if info.mcu_uid.is_some() => {
            let target_sn = info
                .effective_unit_sn()
                .or(info.mcu_uid.as_deref())
                .unwrap_or_default();
            params["deviceSn"] = json!(target_sn);
            params["deviceLabel"] = json!(normalized);
            params["useUid"] = json!(true);
        }
        IdentifyState::Probing => {
            params["deviceSn"] = json!(normalized);
            params["deviceLabel"] = json!(normalized);
            params["useUid"] = json!(true);
        }
        IdentifyState::Done(_) => {
            params["deviceSn"] = json!(normalized);
        }
    }
    ctx.call_rtlink("device.connect", params, request["toast"].as_str());
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let ctx = ctx.clone();
    let prompt = ctx.connection_prompt;
    dynamic(move || {
        let Some(request) = prompt.get() else {
            return view().into_element();
        };
        if request["recordsDb"].is_string()
            && (request["records"].is_object() || request["reading"] == true)
        {
            return records::render(&ctx, &request);
        }
        let cached_identified = request.get("identified").filter(|v| v.is_object()).cloned();
        let initial_identify = match &cached_identified {
            Some(v) => IdentifyState::Done(IdentifyInfo::from_value(v)),
            None if ctx.link_full.get_untracked()["transport"] == "serial" => {
                IdentifyState::Done(IdentifyInfo::default())
            }
            None => IdentifyState::Probing,
        };
        let initial_draft = request["draft"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| match &initial_identify {
                IdentifyState::Done(info) => info.label.clone(),
                IdentifyState::Probing => None,
            })
            .unwrap_or_default();
        let draft = signal(initial_draft.clone());
        let user_edited = signal(
            request["draft"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
        );
        let filter_query = signal(String::new());
        let input = nsh_core::element::element_ref();
        let link_full = ctx.link_full.get_untracked();
        let unscanned_ethercat = link_full["transport"] == "ethercat"
            && link_full["connection"]["slaves"]
                .as_array()
                .is_none_or(Vec::is_empty);
        let project_bound = link_full["deviceProjectBound"] != false;
        let initial_target_label = if unscanned_ethercat {
            "EtherCAT 从站 (识别中...)".to_owned()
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
        let records_db = link_full["recordsDb"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                crate::panels::database::store::resolve_records_db_from_code_state(
                    &ctx.code_state.get_untracked(),
                )
            });
        let initial_model_key = link_full["deviceModel"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                ctx.code_state.get_untracked()["projectName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("New FOC")
                    .to_owned()
            });

        let identified_raw = signal(cached_identified);
        let identify = signal(initial_identify);

        if matches!(identify.get_untracked(), IdentifyState::Probing) {
            let orch = Arc::clone(&ctx.orch);
            let expected_project = request["project"].clone();
            ctx.spawn_task(async move {
                let res = blocking(move || orch.call("rtlink", "device.identify", json!({})))
                    .await
                    .ok()
                    .and_then(Result::ok);
                let still_open = prompt
                    .get_untracked()
                    .is_some_and(|p| p["project"] == expected_project);
                if !still_open {
                    return;
                }
                let info = match res {
                    Some(raw) => {
                        let parsed = IdentifyInfo::from_value(&raw);
                        identified_raw.set(Some(raw));
                        parsed
                    }
                    None => IdentifyInfo::default(),
                };
                if let Some(lbl) = &info.label
                    && !user_edited.get_untracked()
                    && draft.get_untracked().trim().is_empty()
                {
                    draft.set(lbl.clone());
                }
                identify.set(IdentifyState::Done(info));
            });
        }

        let model_fallback = initial_model_key;
        let active_model = computed(move || {
            if let IdentifyState::Done(info) = identify.get()
                && let Some(model) = info.model
            {
                return model;
            }
            model_fallback.clone()
        });

        let target_fallback = initial_target_label;
        let active_target = computed(move || {
            if let IdentifyState::Done(info) = identify.get()
                && let Some(name) = info.target_name
            {
                return name;
            }
            if unscanned_ethercat && matches!(identify.get(), IdentifyState::Done(_)) {
                return "EtherCAT 从站 (连接时自动识别)".to_owned();
            }
            target_fallback.clone()
        });

        let db_for_history = records_db.clone();
        let history_memo = computed(move || {
            let model = active_model.get();
            db_for_history
                .as_deref()
                .map(|db| recent_devices(db, &model))
                .unwrap_or_default()
        });

        let enter = ctx.clone();
        let dbl_ctx = ctx.clone();
        let submit = ctx.clone();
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

        let card = view()
            .flex()
            .flex_col()
            .w(px(500.))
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
                    .gap_2()
                    .child(
                        text("连接设备")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        text(move || SharedString::from(active_target.get()))
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    ),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        text(move || match identify.get() {
                            IdentifyState::Done(info) if info.mcu_uid.is_none() => {
                                SharedString::from("设备 SN (选填)")
                            }
                            _ => SharedString::from("编号标记 (选填)"),
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        view()
                            .app_class("transition-colors duration-150 ease-out")
                            .flex()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .h(px(34.))
                            .px_2p5()
                            .gap_2()
                            .rounded_md()
                            .bg(pal::card_bg())
                            .border_1()
                            .border_color(pal::control_border())
                            .hover(|h| h.border_color(pal::BORDER_STRONG))
                            .child(
                                editable_input(draft, input)
                                    .on_change(move |s: &str| {
                                        user_edited.set(true);
                                        draft.set(s.to_owned());
                                        filter_query.set(s.to_owned());
                                    })
                                    .test_id("device-sn-input")
                                    .flex_1()
                                    .min_w(px(60.))
                                    .bg(AdaptiveColor::TRANSPARENT)
                                    .text_sm()
                                    .text_color(pal::TEXT_PRIMARY)
                                    .placeholder("可选编号标记 (留空按 UID 区分)")
                                    .auto_focus(true)
                                    .submit_behavior(nsh_core::element::SubmitBehavior::Submit)
                                    .on_submit(move |s: &str| {
                                        connect(&enter, s, &identify.get_untracked())
                                    }),
                            )
                            .child(dynamic(move || match identify.get() {
                                IdentifyState::Probing => text("识别 UID...")
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT)
                                    .flex_shrink_0()
                                    .into_element(),
                                IdentifyState::Done(info) => match info.mcu_uid {
                                    Some(uid) => text(device_sn::format_uid_badge(&uid, 24))
                                        .app_class("tabular-nums")
                                        .text_xs()
                                        .text_color(pal::TEXT_FAINT)
                                        .flex_shrink_0()
                                        .into_element(),
                                    None => view().into_element(),
                                },
                            })),
                    )
                    .child(view().min_h(px(16.0)).flex().items_center().child(dynamic(
                        move || {
                            let value = draft.get();
                            match device_sn::normalize(&value) {
                                Err(e) => text(e.to_owned())
                                    .text_xs()
                                    .text_color(pal::DANGER)
                                    .into_element(),
                                Ok(_) => view().into_element(),
                            }
                        },
                    ))),
            )
            .child(dynamic(move || {
                let mut history = history_memo.get();
                if history.is_empty() {
                    return view().into_element();
                }
                let id_state = identify.get();
                let id_info = match &id_state {
                    IdentifyState::Done(info) => info.clone(),
                    IdentifyState::Probing => IdentifyInfo::default(),
                };
                let uid_mode = id_info.mcu_uid.is_some();
                let target_unit = id_info.effective_unit_sn().map(str::to_owned);
                if uid_mode
                    && let Some(pos) = history.iter().position(|d| {
                        target_unit.as_deref() == Some(d.unit_sn.as_str())
                            || (id_info.mcu_uid.is_some() && id_info.mcu_uid == d.mcu_uid)
                    })
                    && pos > 0
                {
                    let matched = history.remove(pos);
                    history.insert(0, matched);
                }
                let value = draft.get();
                let filter = filter_query.get().trim().to_lowercase();
                let mut list = view().flex().flex_col().gap_0p5().w_full();
                for item in history.iter().filter(|d| {
                    uid_mode
                        || filter.is_empty()
                        || d.unit_sn.to_lowercase().contains(&filter)
                        || d.label
                            .as_deref()
                            .is_some_and(|l| l.to_lowercase().contains(&filter))
                        || d.mcu_uid
                            .as_deref()
                            .is_some_and(|u| u.to_lowercase().contains(&filter))
                }) {
                    let is_current_uid = uid_mode
                        && (target_unit.as_deref() == Some(item.unit_sn.as_str())
                            || (id_info.mcu_uid.is_some() && id_info.mcu_uid == item.mcu_uid));
                    let selected = if uid_mode {
                        is_current_uid
                    } else {
                        value.trim() == item.unit_sn
                            || item.label.as_deref().is_some_and(|l| l == value.trim())
                    };
                    let title = device_sn::format_sample_title(
                        &item.unit_sn,
                        item.label.as_deref(),
                        item.mcu_uid.as_deref(),
                    );
                    let mut right = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0();
                    if item.label.is_some()
                        && let Some(uid) = &item.mcu_uid
                    {
                        right = right.child(
                            text(device_sn::format_uid_badge(uid, 18))
                                .app_class("tabular-nums")
                                .text_xs()
                                .text_color(if is_current_uid {
                                    pal::SUCCESS
                                } else {
                                    pal::TEXT_FAINT
                                }),
                        );
                    }
                    let status_label = if uid_mode {
                        if is_current_uid {
                            "当前设备"
                        } else if item.label.is_none() && item.mcu_uid.is_some() {
                            "未设编号"
                        } else if item.mcu_uid.is_none() {
                            "填入标记"
                        } else {
                            ""
                        }
                    } else if selected {
                        "已选择"
                    } else {
                        "选择"
                    };
                    if !status_label.is_empty() {
                        right = right.child(
                            text(status_label)
                                .min_w(px(48.0))
                                .text_right()
                                .text_xs()
                                .text_color(if is_current_uid {
                                    pal::SUCCESS
                                } else {
                                    pal::TEXT_FAINT
                                }),
                        );
                    }

                    let interactive = !uid_mode || is_current_uid || item.mcu_uid.is_none();
                    let row_key = item.unit_sn.clone();
                    let click_fill = if uid_mode {
                        item.label.clone().unwrap_or_else(|| {
                            if item.mcu_uid.is_none() {
                                item.unit_sn.clone()
                            } else {
                                String::new()
                            }
                        })
                    } else {
                        item.unit_sn.clone()
                    };
                    let dbl = dbl_ctx.clone();
                    let last_click = Rc::clone(&last_click);
                    let row = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .w_full()
                        .h(px(29.))
                        .px_2()
                        .rounded_md()
                        .bg(if selected {
                            pal::MUTED_BG
                        } else {
                            pal::HOVER_CLEAR
                        })
                        .when(interactive, |v| {
                            v.hover(|h| h.bg(pal::HOVER_SURFACE))
                                .cursor(Cursor::Pointer)
                                .on_press(move |e: &PressEvent| {
                                    let now = Instant::now();
                                    let double = {
                                        let prev = last_click.borrow();
                                        let same_item =
                                            prev.as_ref().is_none_or(|(k, _)| k == &row_key);
                                        (e.clicks >= 2 && same_item)
                                            || prev.as_ref().is_some_and(|(k, at)| {
                                                k == &row_key
                                                    && now.duration_since(*at)
                                                        <= Duration::from_millis(400)
                                            })
                                    };
                                    if uid_mode {
                                        if is_current_uid {
                                            if double {
                                                *last_click.borrow_mut() = None;
                                                connect(
                                                    &dbl,
                                                    &draft.get_untracked(),
                                                    &identify.get_untracked(),
                                                );
                                            } else {
                                                *last_click.borrow_mut() =
                                                    Some((row_key.clone(), now));
                                                input.focus();
                                            }
                                        } else if !click_fill.is_empty() {
                                            user_edited.set(true);
                                            draft.set(click_fill.clone());
                                            input.focus();
                                        }
                                    } else {
                                        user_edited.set(true);
                                        if double {
                                            *last_click.borrow_mut() = None;
                                            draft.set(click_fill.clone());
                                            connect(&dbl, &click_fill, &identify.get_untracked());
                                        } else {
                                            *last_click.borrow_mut() = Some((row_key.clone(), now));
                                            draft.set(click_fill.clone());
                                            input.focus();
                                        }
                                    }
                                })
                        })
                        .child(
                            text(title)
                                .min_w(px(0.))
                                .truncate()
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(right);
                    list = list.child(row);
                }
                view()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        text(if uid_mode {
                            "已记录样品"
                        } else {
                            "最近使用"
                        })
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(scroll().w_full().max_h(px(150.)).child(list))
                    .into_element()
            }));

        let buttons = view()
            .flex()
            .flex_row()
            .justify_end()
            .items_center()
            .gap_2()
            .child(records::button_for(
                &ctx,
                records_db,
                active_model,
                draft,
                identify,
                identified_raw,
            ))
            .child(action_btn(
                "取消",
                None,
                BtnTone::Outline,
                false,
                move || prompt.set(None),
            ))
            .child({
                let submit_w = crate::ui::widgets::estimate_action_btn_width(
                    &["确认连接", "连接", "不填 SN 连接"],
                    true,
                    false,
                );
                dynamic(move || {
                    let value = draft.get();
                    let ctx = submit.clone();
                    let invalid = device_sn::normalize(&value).is_err();
                    let id_state = identify.get();
                    let label = match &id_state {
                        IdentifyState::Done(info) if info.mcu_uid.is_some() => "确认连接",
                        IdentifyState::Probing => "连接",
                        IdentifyState::Done(_) if value.trim().is_empty() => "不填 SN 连接",
                        IdentifyState::Done(_) => "连接",
                    };
                    crate::ui::widgets::action_btn_fixed(
                        submit_w,
                        label,
                        Some("connection"),
                        BtnTone::Primary,
                        invalid,
                        move || connect(&ctx, &draft.get_untracked(), &identify.get_untracked()),
                    )
                })
            });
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
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct PromptUidTestProps {
        labeled: bool,
    }

    #[test]
    fn quick_choices_are_project_scoped_and_include_uid_bindings() {
        let root = tempfile::tempdir().unwrap();
        let db_path = root.path().join(device_sn::DB_FILE);
        let db = Connection::open(&db_path).unwrap();
        db.execute_batch(
            "CREATE TABLE sessions (id INTEGER PRIMARY KEY, model TEXT NOT NULL COLLATE NOCASE, unit_sn TEXT NOT NULL);",
        )
        .unwrap();
        for (idx, sn) in [
            "0102030405060708090A0B0C",
            device_sn::UNASSIGNED,
            "设备B-002",
        ]
        .into_iter()
        .enumerate()
        {
            db.execute(
                "INSERT INTO sessions VALUES (?1, 'M1', ?2)",
                params![idx as i64 + 1, sn],
            )
            .unwrap();
        }
        db.execute("INSERT INTO sessions VALUES (99, 'M2', '设备C-003')", [])
            .unwrap();
        let list = recent_devices(&db_path, "M1");
        assert_eq!(
            list,
            vec![
                RecentDevice {
                    unit_sn: "设备B-002".into(),
                    label: None,
                    mcu_uid: None,
                },
                RecentDevice {
                    unit_sn: "0102030405060708090A0B0C".into(),
                    label: None,
                    mcu_uid: Some("0102030405060708090A0B0C".into()),
                },
            ]
        );
        assert!(recent_devices(&db_path, "other").is_empty());
        assert!(recent_devices(&root.path().join("missing.sqlite3"), "M1").is_empty());

        db.execute_batch(
            "CREATE TABLE device_uids (
                mcu_uid TEXT NOT NULL,
                model TEXT NOT NULL COLLATE NOCASE,
                unit_sn TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                transport TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL,
                PRIMARY KEY (mcu_uid, model)
            ) WITHOUT ROWID;",
        )
        .unwrap();
        db.execute(
            "INSERT INTO device_uids VALUES ('0102030405060708090A0B0C', 'M1', '0102030405060708090A0B0C', '4', 'jlink', '2026-12-23T23:00:00+08:00')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO device_uids VALUES ('AABBCCDDEEFF001122334455', 'M1', 'AABBCCDDEEFF001122334455', '', 'ethercat', '2026-12-23T23:05:00+08:00')",
            [],
        )
        .unwrap();
        let with_uids = recent_devices(&db_path, "M1");
        assert_eq!(
            with_uids,
            vec![
                RecentDevice {
                    unit_sn: "设备B-002".into(),
                    label: None,
                    mcu_uid: None,
                },
                RecentDevice {
                    unit_sn: "0102030405060708090A0B0C".into(),
                    label: Some("4".into()),
                    mcu_uid: Some("0102030405060708090A0B0C".into()),
                },
                RecentDevice {
                    unit_sn: "AABBCCDDEEFF001122334455".into(),
                    label: None,
                    mcu_uid: Some("AABBCCDDEEFF001122334455".into()),
                },
            ]
        );
    }

    #[test]
    fn prompt_renders_uid_in_label_row_for_labeled_and_unlabeled_samples() {
        crate::install();

        #[component]
        fn PromptUidTest(props: PromptUidTestProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(doc, true);
            ctx.link_full.set(Rc::new(json!({
                "transport": "jlink",
                "deviceModel": "NEO_75H_LD",
                "deviceProjectBound": true
            })));
            let identified = if props.labeled {
                json!({
                    "mcuUid": "0102030405060708090A0B0C",
                    "unitSn": "0102030405060708090A0B0C",
                    "label": "4",
                    "known": true,
                    "model": "NEO_75H_LD",
                    "targetName": "NEO_75H_LD"
                })
            } else {
                json!({
                    "mcuUid": "0102030405060708090A0B0C",
                    "unitSn": "0102030405060708090A0B0C",
                    "label": null,
                    "known": false,
                    "model": "NEO_75H_LD",
                    "targetName": "NEO_75H_LD"
                })
            };
            ctx.connection_prompt.set(Some(json!({
                "identified": identified
            })));
            render(&ctx)
        }

        let collect_texts = |labeled: bool| {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(1000.0), px(700.0)));
            let root = Root::new::<PromptUidTest>(move || PromptUidTestProps { labeled });
            core.mount_root(&root);
            let batch = core.commit().expect("prompt mounted");
            batch
                .items
                .iter()
                .filter_map(|item| match item {
                    MountItem::Text { text, .. } => Some(text.text.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        let labeled_texts = collect_texts(true);
        assert!(
            labeled_texts.iter().any(|t| t == "编号标记 (选填)"),
            "{labeled_texts:?}"
        );
        assert!(
            labeled_texts
                .iter()
                .any(|t| t == "UID 0102030405060708090A0B0C"),
            "{labeled_texts:?}"
        );
        assert!(
            !labeled_texts.iter().any(|t| t.contains("已识别样品")),
            "{labeled_texts:?}"
        );
        assert!(
            labeled_texts.iter().any(|t| t == "确认连接"),
            "{labeled_texts:?}"
        );

        let unlabeled_texts = collect_texts(false);
        assert!(
            unlabeled_texts
                .iter()
                .any(|t| t == "UID 0102030405060708090A0B0C"),
            "{unlabeled_texts:?}"
        );
        assert!(
            !unlabeled_texts.iter().any(|t| t.contains("新样品")),
            "{unlabeled_texts:?}"
        );
        assert!(
            unlabeled_texts.iter().any(|t| t == "确认连接"),
            "{unlabeled_texts:?}"
        );
    }
}
