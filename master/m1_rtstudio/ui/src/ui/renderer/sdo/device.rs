use super::*;
use crate::ui::{
    state::sdo::{SdoAction, grouped_label},
    widgets::sdo_num_input_box,
};

pub(super) fn render_device_table(
    ctx: &StudioCtx,
    block: &Value,
    compact: Signal<bool>,
    source: Memo<String>,
) -> AnyElement {
    let offline = computed(move || source.get() == "offline");
    let pending_source = computed(move || source.get() == "pending");
    let fast = ctx.link_fast;
    let enabled = computed(move || {
        let state = fast.get();
        !offline.get()
            && (state["enabled"] == true
                || state["disableAvailable"] == true
                || state["workflows"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|wf| wf["phase"] == "running")))
    });
    let link_entries_path = block["entriesPath"]
        .as_str()
        .unwrap_or("$link/sdoEntries")
        .to_owned();
    let workspace = block["navigationWorkspace"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let search_ph = block["searchPlaceholder"]
        .as_str()
        .unwrap_or("搜索参数 / 索引...")
        .to_owned();
    let c = ctx.clone();
    let cached_entries: Rc<RefCell<Rc<Vec<Value>>>> = Rc::new(RefCell::new(Rc::new(Vec::new())));
    let cached_for_memo = Rc::clone(&cached_entries);
    let entries = computed(move || {
        let cur_src = source.get();
        let is_off = cur_src == "offline";
        let is_coe = cur_src == "coe";
        let is_device = cur_src == "device";
        with_tracked_data(&c, false, false, |dc| {
            if cur_src == "pending" {
                let prev = cached_for_memo.borrow().clone();
                if !prev.is_empty() {
                    return prev;
                }
            }
            let external_offline = is_off && dc.link_full["deviceCapabilities"]["isJoint"] == false;
            let entries_path = if (is_off && !external_offline)
                || (cur_src == "pending" && dc.rows(&link_entries_path).is_empty())
            {
                "$code/sdoPreview"
            } else {
                link_entries_path.as_str()
            };
            let mut rows = dc.rows(entries_path).to_vec();
            if is_coe || is_device || external_offline {
                rows.retain(|entry| visible_sdo_entry(entry, is_off));
            } else {
                let workbench = c.workbench.get();
                order_entries(&mut rows, &dc.code["sdoPreview"], &workbench, &workspace);
                rows.retain(|entry| visible_sdo_entry(entry, is_off));
                if !rows.is_empty() {
                    layout_entries(&mut rows, &workbench, &workspace, dc.code, |when| {
                        dc.eval_when(when)
                    });
                }
            }
            let rc = Rc::new(rows);
            if !rc.is_empty() {
                *cached_for_memo.borrow_mut() = Rc::clone(&rc);
            }
            rc
        })
    });
    let group = ctx.sdo_group;
    let layer = ctx.sdo_layer;
    let query = ctx.sdo_search;
    let active = selected_page(entries, group);
    let c_sdo_pick = ctx.clone();
    let search = view()
        .flex_1()
        .min_w(px(0.))
        .h(px(30.))
        .child(command_search_box(
            query,
            search_ph,
            0.0,
            None,
            None,
            None,
            Some("sdo"),
            true,
            move || {
                let arr = entries.get();
                let mut out = Vec::with_capacity(arr.len());
                for e in arr.iter() {
                    let grp = module(e).1.to_owned();
                    if let Some(inline) = e["inlineSdoEntries"]
                        .as_array()
                        .filter(|items| !items.is_empty())
                    {
                        for sub in inline {
                            let id = sub["id"].as_str().unwrap_or("").to_owned();
                            let lbl = sub["label"].as_str().unwrap_or(&id).to_owned();
                            let sec = heading(sub).to_owned();
                            let idx_s = sub["index"].as_str().unwrap_or("").to_owned();
                            let fault_id = sub["faultId"].as_str().unwrap_or("");
                            let heading = if sec.is_empty() || sec == grp {
                                grp.clone()
                            } else {
                                format!("{grp} · {sec}")
                            };
                            out.push(CommandSearchEntry {
                                id: format!("{grp}||{lbl}||{fault_id}"),
                                label: lbl,
                                group: heading,
                                icon: Some("sdo"),
                                hint: idx_s.clone(),
                                keywords: vec![id, grp.clone(), sec, idx_s],
                                disabled: false,
                                checked: false,
                            });
                        }
                        continue;
                    }
                    let id = e["id"].as_str().unwrap_or("").to_owned();
                    let lbl = e["label"].as_str().unwrap_or(&id).to_owned();
                    let sec = heading(e).to_owned();
                    let idx_s = e["index"].as_str().unwrap_or("").to_owned();
                    let heading = if sec.is_empty() || sec == grp {
                        grp.clone()
                    } else {
                        format!("{grp} · {sec}")
                    };
                    out.push(CommandSearchEntry {
                        id: format!("{grp}||{lbl}"),
                        label: lbl,
                        group: heading,
                        icon: Some("sdo"),
                        hint: idx_s.clone(),
                        keywords: vec![id, grp, sec, idx_s],
                        disabled: false,
                        checked: false,
                    });
                }
                out
            },
            move |picked| {
                let mut parts = picked.splitn(3, "||");
                if let (Some(grp), Some(lbl)) = (parts.next(), parts.next()) {
                    if let Some(fault_id) = parts.next().filter(|s| !s.is_empty()) {
                        let mut expanded = c_sdo_pick.fault_expanded.get_untracked();
                        expanded.insert(fault_id.to_owned());
                        c_sdo_pick.fault_expanded.set(expanded);
                    }
                    c_sdo_pick.sdo_layer.set("全部".into());
                    c_sdo_pick.sdo_group.set(grp.to_owned());
                    c_sdo_pick.sdo_search.set(lbl.to_owned());
                }
            },
        ));
    let c_tpl = ctx.clone();
    let cr = ctx.clone();
    let cw = ctx.clone();
    let cs = ctx.clone();
    let ct = ctx.clone();
    let selected_template: Signal<Option<String>> = signal(None);
    let header = page_header_bar()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w(move || px(if compact.get() { 140. } else { 275. }))
                .child(sidebar_toggle_btn(ctx, "sdo", "模块栏"))
                .child(dynamic(move || {
                    if compact.get() {
                        return view().into_element();
                    }
                    let name = active.get();
                    let icon = entries
                        .get()
                        .iter()
                        .find(|e| module(e).1 == name)
                        .map(|e| module(e).2.to_owned())
                        .unwrap_or_else(|| "sdo".into());
                    let label = if name == "全部" {
                        "全部参数".into()
                    } else {
                        name
                    };
                    view()
                        .w(px(156.0))
                        .flex_shrink_0()
                        .overflow_hidden()
                        .child(page_header_title(&icon, label))
                        .into_element()
                }))
                .child(search),
        )
        .child(dynamic(move || {
            if offline.get() {
                return view().into_element();
            }
            let sdo_pending = cr.sdo_pending;
            let conn_pending = cr.connection_pending;
            let c_tpl = c_tpl.clone();
            let cr = cr.clone();
            let cw = cw.clone();
            let cs = cs.clone();
            let ct = ct.clone();
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .flex_shrink_0()
                .child(dynamic(move || {
                    let c_tpl = c_tpl.clone();
                    let cur_src = source.get();
                    if cur_src != "firmware" {
                        return view().into_element();
                    }
                    let lf = c_tpl.link_full.get();
                    let has_writable = lf["sdoEntries"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(is_live_entry));
                    if !has_writable {
                        return view().into_element();
                    }
                    let code = c_tpl.code_state.get();
                    let cur_mcu = code["configuration"]["target"]["mcu"]
                        .as_str()
                        .unwrap_or_default()
                        .to_ascii_uppercase();
                    let mut opts: Vec<Value> = code["presets"]["workspaceProjects"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|row| {
                            let row_mcu = row["note"]
                                .as_str()
                                .unwrap_or_default()
                                .to_ascii_uppercase();
                            cur_mcu.is_empty()
                                || row_mcu.is_empty()
                                || row_mcu.starts_with(&cur_mcu)
                                || cur_mcu.starts_with(&row_mcu)
                        })
                        .filter_map(|row| {
                            let path = row["path"].as_str().filter(|s| !s.is_empty())?;
                            let label = row["label"]
                                .as_str()
                                .or_else(|| row["value"].as_str())
                                .unwrap_or(path);
                            let upper = label.to_ascii_uppercase();
                            let group = row["group"].as_str().unwrap_or_default();
                            let family = if upper.starts_with("NEO") || group == "FFTAI" {
                                "NEO"
                            } else if upper.starts_with("YITA") || group == "YITA" {
                                "YITA"
                            } else {
                                group
                            };
                            Some(json!({"value": path, "label": label, "note": family}))
                        })
                        .collect();
                    opts.sort_by(|a, b| {
                        let lhs = a["label"].as_str().unwrap_or_default();
                        let rhs = b["label"].as_str().unwrap_or_default();
                        let key = |s: &str| {
                            let mut parts: Vec<(u8, u64, String)> = Vec::new();
                            let bytes = s.as_bytes();
                            let mut i = 0;
                            while i < bytes.len() {
                                if bytes[i].is_ascii_digit() {
                                    let start = i;
                                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                                        i += 1;
                                    }
                                    let n = s[start..i].parse::<u64>().unwrap_or(0);
                                    parts.push((1, n, String::new()));
                                } else {
                                    let start = i;
                                    while i < bytes.len() && !bytes[i].is_ascii_digit() {
                                        i += 1;
                                    }
                                    parts.push((0, 0, s[start..i].to_ascii_lowercase()));
                                }
                            }
                            parts
                        };
                        key(lhs).cmp(&key(rhs))
                    });
                    if opts.is_empty() {
                        return view().into_element();
                    }
                    let busy =
                        sdo_pending.get().is_some() || conn_pending.get() || pending_source.get();
                    let selected = selected_template
                        .get()
                        .map(Value::String)
                        .unwrap_or(Value::Null);
                    let opts_commit = opts.clone();
                    view()
                        .w(px(248.0))
                        .flex_shrink_0()
                        .child(crate::ui::widgets::dropdown_with_commit(
                            &selected,
                            &opts,
                            "预设模板",
                            248.0,
                            busy,
                            move |val| {
                                let Some(path) = val.as_str().filter(|s| !s.is_empty()) else {
                                    return;
                                };
                                let label = opts_commit
                                    .iter()
                                    .find(|o| o["value"].as_str() == Some(path))
                                    .and_then(|o| o["label"].as_str())
                                    .unwrap_or(path)
                                    .to_owned();
                                selected_template.set(Some(path.to_owned()));
                                c_tpl.apply_sdo_template(path.to_owned(), label);
                            },
                        ))
                        .into_element()
                }))
                .child(dynamic(move || {
                    let cr = cr.clone();
                    let busy =
                        sdo_pending.get().is_some() || conn_pending.get() || pending_source.get();
                    action_btn(
                        "读取",
                        Some("upload"),
                        BtnTone::Outline,
                        busy,
                        move || SdoAction::Read.send(&cr, json!({})),
                    )
                }))
                .child(dynamic(move || {
                    let cw = cw.clone();
                    let busy =
                        sdo_pending.get().is_some() || conn_pending.get() || pending_source.get();
                    let is_enabled = enabled.get();
                    let drafts = cw.sdo_drafts.get();
                    let has_drafts = !drafts.is_empty();
                    let lf = cw.link_full.get();
                    let rows_opt = lf["sdoEntries"].as_array();
                    let has_writable = rows_opt.is_some_and(|rows| rows.iter().any(is_live_entry));
                    let draft_needs_disabled = is_enabled
                        && has_drafts
                        && rows_opt.is_some_and(|rows| {
                            rows.iter().any(|row| {
                                row["requiresDisabled"] == true
                                    && row["id"]
                                        .as_str()
                                        .is_some_and(|key| drafts.contains_key(key))
                            })
                        });
                    let tip = if draft_needs_disabled {
                        Some("包含需停机修改的参数, 请先失能后再写入 RAM".to_owned())
                    } else if has_drafts {
                        Some(format!(
                            "将 {} 项修改写入设备 RAM (掉电不保存)",
                            drafts.len()
                        ))
                    } else if has_writable {
                        Some("修改下方参数后点击写入设备 RAM".to_owned())
                    } else {
                        None
                    };
                    view()
                        .child(action_btn(
                            "写入",
                            Some("download"),
                            if has_drafts && !draft_needs_disabled && !busy {
                                BtnTone::Primary
                            } else {
                                BtnTone::Outline
                            },
                            !has_writable || busy || !has_drafts || draft_needs_disabled,
                            move || SdoAction::Write.send(&cw, json!({})),
                        ))
                        .when_some(tip, |v, tip_txt| {
                            v.tooltip(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::control_border())
                                    .child(text(tip_txt).text_xs().text_color(pal::TEXT_PRIMARY)),
                            )
                        })
                        .into_element()
                }))
                .child(dynamic(move || {
                    let cs = cs.clone();
                    let cur_src = source.get();
                    let default_can_store = matches!(cur_src.as_str(), "firmware" | "coe");
                    let is_device = cur_src == "device";
                    let busy =
                        sdo_pending.get().is_some() || conn_pending.get() || pending_source.get();
                    let is_enabled = enabled.get();
                    let lf = cs.link_full.get();
                    let can_store = default_can_store
                        || (is_device && lf["deviceCapabilities"]["canStoreSdo"] == true);
                    let drafts = cs.sdo_drafts.get();
                    let draft_count = drafts.len();
                    let pending_flash = lf["sdoEntries"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["modified"] == true));
                    let has_unsaved = pending_flash || draft_count > 0;
                    let tip = if is_enabled {
                        Some("请先失能后再保存至 Flash".to_owned())
                    } else if can_store && draft_count > 0 {
                        Some(format!("将 {draft_count} 项修改直接写入并保存至设备 Flash"))
                    } else if can_store {
                        Some("将参数持久化保存至设备 Flash".to_owned())
                    } else {
                        None
                    };
                    view()
                        .child(action_btn(
                            "保存",
                            Some("save"),
                            if has_unsaved && !is_enabled && can_store && !busy {
                                BtnTone::Primary
                            } else {
                                BtnTone::Outline
                            },
                            !can_store || busy || is_enabled,
                            move || SdoAction::Save.send(&cs, json!({})),
                        ))
                        .when_some(tip, |v, tip_txt| {
                            v.tooltip(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::control_border())
                                    .child(text(tip_txt).text_xs().text_color(pal::TEXT_PRIMARY)),
                            )
                        })
                        .into_element()
                }))
                .child(dynamic(move || {
                    let ct = ct.clone();
                    let cur_src = source.get();
                    let default_can_store = matches!(cur_src.as_str(), "firmware" | "coe");
                    let is_device = cur_src == "device";
                    let busy =
                        sdo_pending.get().is_some() || conn_pending.get() || pending_source.get();
                    let is_enabled = enabled.get();
                    let can_restore = default_can_store
                        || (is_device
                            && ct.link_full.get()["deviceCapabilities"]["canRestoreSdo"] == true);
                    view()
                        .child(action_btn(
                            "重置",
                            Some("rotate-ccw"),
                            BtnTone::Outline,
                            !can_restore || busy || is_enabled,
                            move || SdoAction::Reset.send(&ct, json!({})),
                        ))
                        .when(is_enabled, |v| {
                            v.tooltip(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::control_border())
                                    .child(
                                        text("请先失能后再重置默认参数")
                                            .text_xs()
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                            )
                        })
                        .into_element()
                }))
                .into_element()
        }));
    view()
        .flex()
        .flex_col()
        .size_full()
        .bg(pal::app_bg())
        .child(header)
        .child(grouped_body(
            ctx,
            entries,
            active,
            group,
            layer,
            query,
            compact,
            Display::Device {
                offline,
                pending: pending_source,
                enabled,
            },
        ))
        .into_element()
}

type Entries = Memo<Rc<Vec<Value>>>;

fn selected_page(entries: Entries, group: Signal<String>) -> Memo<String> {
    computed(move || {
        let selected = group.get();
        if selected == "全部" {
            return selected;
        }
        let rows = entries.get();
        rows.iter()
            .find(|e| {
                module(e).1 == selected
                    || heading(e) == selected
                    || e["inlineSdoEntries"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(|sub| heading(sub) == selected))
            })
            .map(|e| module(e).1.to_owned())
            .unwrap_or_else(|| "全部".to_owned())
    })
}

#[derive(Clone, Copy)]
enum Display {
    Device {
        offline: Memo<bool>,
        pending: Memo<bool>,
        enabled: Memo<bool>,
    },
    Backup {
        calibration: bool,
    },
    Snapshot,
}

impl Display {
    fn sidebar_area(self) -> &'static str {
        match self {
            Self::Device { .. } => "sdo",
            Self::Backup { .. } => "backup",
            Self::Snapshot => "sdo_snapshot",
        }
    }
}

pub fn render_sdo_snapshot_table(
    ctx: &StudioCtx,
    entries: Memo<Rc<Vec<Value>>>,
    group: Signal<String>,
    query: Signal<String>,
    header_extra: Option<AnyElement>,
) -> AnyElement {
    let layer = signal("全部".to_owned());
    let compact = signal(false);
    let active = selected_page(entries, group);
    let search = view()
        .flex_1()
        .min_w(px(140.))
        .h(px(30.))
        .child(command_search_box(
            query,
            "搜索参数名, 模块或索引...",
            0.0,
            None,
            None,
            None,
            Some("sdo_snapshot"),
            true,
            move || {
                let arr = entries.get();
                let mut out = Vec::with_capacity(arr.len());
                for e in arr.iter() {
                    let grp = module(e).1.to_owned();
                    let id = e["id"].as_str().unwrap_or("").to_owned();
                    let lbl = e["label"].as_str().unwrap_or(&id).to_owned();
                    let sec = heading(e).to_owned();
                    let idx_s = e["index"].as_str().unwrap_or("").to_owned();
                    let val_s = e["value"].as_str().unwrap_or("").to_owned();
                    let section_head = if sec.is_empty() || sec == grp {
                        grp.clone()
                    } else {
                        format!("{grp} · {sec}")
                    };
                    out.push(CommandSearchEntry {
                        id: format!("{grp}||{lbl}"),
                        label: lbl,
                        group: section_head,
                        icon: Some("sdo"),
                        hint: idx_s.clone(),
                        keywords: vec![id, grp, sec, idx_s, val_s],
                        disabled: false,
                        checked: false,
                    });
                }
                out
            },
            move |picked| {
                let mut parts = picked.splitn(2, "||");
                if let (Some(grp), Some(lbl)) = (parts.next(), parts.next()) {
                    layer.set("全部".into());
                    group.set(grp.to_owned());
                    query.set(lbl.to_owned());
                }
            },
        ));

    let mut header = page_header_bar().child(
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .flex_1()
            .min_w(px(250.))
            .child(sidebar_toggle_btn(ctx, "sdo_snapshot", "模块栏"))
            .child(
                view()
                    .w(px(156.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .child(dynamic(move || {
                        let name = active.get();
                        let icon = entries
                            .get()
                            .iter()
                            .find(|e| module(e).1 == name)
                            .map(|e| module(e).2.to_owned())
                            .unwrap_or_else(|| "sdo".into());
                        let label = if name == "全部" {
                            "全部参数".into()
                        } else {
                            name
                        };
                        page_header_title(&icon, label)
                    })),
            )
            .child(search),
    );
    if let Some(extra) = header_extra {
        header = header.child(extra);
    }

    let c = ctx.clone();
    view()
        .flex()
        .flex_col()
        .size_full()
        .min_w(px(0.))
        .min_h(px(0.))
        .bg(pal::app_bg())
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let narrow = bounds.size.width.0 < 980.;
                if narrow != compact.get_untracked() {
                    compact.set(narrow);
                }
            },
        )
        .child(header)
        .child(grouped_body(
            &c,
            entries,
            active,
            group,
            layer,
            query,
            compact,
            Display::Snapshot,
        ))
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn grouped_body(
    ctx: &StudioCtx,
    entries: Entries,
    active: Memo<String>,
    group: Signal<String>,
    layer: Signal<String>,
    query: Signal<String>,
    compact: Signal<bool>,
    display: Display,
) -> AnyElement {
    let is_backup = matches!(display, Display::Backup { .. });
    let stored = matches!(display, Display::Backup { .. } | Display::Snapshot);
    let calibration = match display {
        Display::Backup { calibration } => calibration,
        Display::Device { .. } | Display::Snapshot => false,
    };
    let nav = computed(move || match display {
        Display::Backup { .. } => backup::backup_navigation(&entries.get(), calibration),
        Display::Device { .. } | Display::Snapshot => navigation(&entries.get()),
    });
    let sidebar_area = display.sidebar_area();
    let toc = PageTocRegistry::new();
    let toc_cards = toc.clone();
    let top_anchor = nsh_core::element::element_ref();
    let top_on_nav = top_anchor.clone();
    let c_nav = ctx.clone();
    let c_tbl = ctx.clone();
    let c_toc = ctx.clone();
    view()
        .flex()
        .flex_row()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .overflow_hidden()
        .child(collapsible_sidebar_shell(
            ctx,
            sidebar_area,
            move |c| {
                let w = c.responsive().sidebar_width;
                if compact.get() && !is_backup {
                    (w * 0.72).clamp(160.0, 210.0).round()
                } else {
                    w
                }
            },
            move |visually_collapsed| {
                let top_on_nav = top_on_nav.clone();
                view().child(dynamic(move || {
                    let top_on_select = top_on_nav.clone();
                    settings_navigation(
                        &c_nav,
                        "",
                        if is_backup { "backup" } else { "sdo" },
                        &nav.get(),
                        active,
                        visually_collapsed.get(),
                        move |page| {
                            let switched = group.get_untracked() != page;
                            layer.set("全部".into());
                            group.set(page);
                            query.set(String::new());
                            if switched {
                                top_on_select.reveal(
                                    nsh_core::element::RevealOptions::default().animated(false),
                                );
                            }
                        },
                    )
                }))
            },
        ))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .h_full()
                .child(
                    scroll().flex_1().min_w(px(0.)).h_full().child(
                        view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .w_full()
                            .child(view().element_ref(&top_anchor).w_full().h(px(0.)))
                            .child(dynamic(move || {
                                let _ = c_tbl.sdo_draft_reset_rev.get();
                                let is_compact = compact.get();
                                let rows = entries.get();
                                let selected = active.get();
                                let category = layer.get();
                                let q = query.get().trim().to_ascii_lowercase();
                                let (offline, read_only, motor_enabled) = match display {
                                    Display::Device {
                                        offline,
                                        pending,
                                        enabled,
                                    } => {
                                        let off = offline.get();
                                        (off, off || pending.get(), enabled.get())
                                    }
                                    Display::Backup { .. } | Display::Snapshot => {
                                        (false, false, false)
                                    }
                                };
                                let mut buckets: Vec<(&str, &str, Vec<&Value>)> = Vec::new();
                                if calibration && q.is_empty() {
                                    for (title, _) in backup::CALIBRATIONS {
                                        if selected == "全部" || selected == title {
                                            buckets.push((title, title, Vec::new()));
                                        }
                                    }
                                }
                                for e in rows
                                    .iter()
                                    .filter(|e| matches_filter(e, &category, &selected, &q))
                                {
                                    let page = module(e).1;
                                    let title = heading(e);
                                    if let Some(bucket) =
                                        buckets.iter_mut().find(|b| b.0 == page && b.1 == title)
                                    {
                                        bucket.2.push(e);
                                    } else {
                                        buckets.push((page, title, vec![e]));
                                    }
                                }
                                if buckets.is_empty() {
                                    if !stored && rows.is_empty() && offline {
                                        return empty_state_with_hint(
                                            "sdo",
                                            "暂无可预览的 SDO 参数",
                                            "连接设备或打开工程后将在此显示参数",
                                        );
                                    }
                                    let msg = if is_backup {
                                        "无匹配记录"
                                    } else if rows.is_empty() {
                                        if matches!(display, Display::Snapshot) {
                                            "暂无参数快照"
                                        } else {
                                            "无可调参数"
                                        }
                                    } else {
                                        "无匹配参数"
                                    };
                                    return empty_state("sdo", msg);
                                }
                                let mut col = view()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .max_w(px(1680.))
                                    .gap_2p5()
                                    .p(px(if is_compact { 8. } else { 10. }));
                                let shared_label_width = stored.then(|| {
                                    buckets
                                        .iter()
                                        .flat_map(|(_, title, items)| {
                                            items.iter().map(move |entry| {
                                                let raw =
                                                    entry["label"].as_str().unwrap_or("未识别记录");
                                                label_text_width(grouped_label(title, raw))
                                            })
                                        })
                                        .fold(0.0_f32, f32::max)
                                });
                                for (idx, (_, title, items)) in buckets.into_iter().enumerate() {
                                    provide_context(toc_cards.for_block(idx as u32));
                                    let mut body = view().flex().flex_col().gap_2().w_full();
                                    let mut table = Vec::with_capacity(items.len());
                                    let mut reference_only = offline;
                                    let header_right = (!stored)
                                        .then(|| {
                                            items.iter().find_map(|entry| {
                                                let block = entry.get("projectBlock")?;
                                                (block["kind"] == "data_table")
                                                    .then(|| block["detailCardsPath"].as_str())
                                                    .flatten()
                                                    .map(|path| {
                                                        render_table_details_toggle(&c_tbl, path)
                                                    })
                                            })
                                        })
                                        .flatten();
                                    if calibration && title == backup::SUMMARY {
                                        col = col.child(section_card(
                                            title.to_owned(),
                                            "",
                                            None,
                                            backup::summary(&items),
                                        ));
                                        continue;
                                    }
                                    if items.is_empty() {
                                        body = body.child(empty_state_compact("sdo", "无记录"));
                                    }
                                    for &entry in &items {
                                        if stored {
                                            table.push(backup_row(entry));
                                        } else if let Some(block) = entry.get("projectBlock") {
                                            if block["kind"] == "data_table"
                                                && block["detailCardsPath"].is_string()
                                            {
                                                let by_index = entry["inlineSdoEntries"]
                                                    .as_array()
                                                    .into_iter()
                                                    .flatten()
                                                    .filter_map(|row| {
                                                        let index = row["index"]
                                                            .as_str()
                                                            .map(str::to_owned)
                                                            .or_else(|| {
                                                                row["sdoId"]
                                                                    .as_u64()
                                                                    .map(|id| format!("0x{id:04X}"))
                                                            })?;
                                                        Some((index, row.clone()))
                                                    })
                                                    .collect();
                                                body = body.child(render_sdo_data_table_block(
                                                    &c_tbl,
                                                    block,
                                                    SdoInlineTable {
                                                        by_index: Rc::new(by_index),
                                                        offline: read_only,
                                                        motor_enabled,
                                                        compact: is_compact,
                                                        query: q.clone(),
                                                    },
                                                ));
                                            } else {
                                                body = body.child(render_block(&c_tbl, block));
                                            }
                                        } else if let Some(field) = entry.get("projectSelection") {
                                            body = body.child(render_schema_descriptor_control(
                                                &c_tbl, field, false,
                                            ));
                                        } else if let Some(field) = entry.get("projectSchema") {
                                            append_schema_rows(&mut table, &c_tbl, [field], false);
                                            if field["disabled"] != true {
                                                reference_only = false;
                                            }
                                        } else if let Some(field) = entry.get("projectField") {
                                            let label = field["label"].as_str().unwrap_or_default();
                                            let label = c_tbl
                                                .with_data_untracked(|dc| dc.interpolate(label));
                                            let index = entry["index"].as_str().map(str::to_owned);
                                            table.push(template_parameter_row(
                                                &c_tbl, field, label, index, false,
                                            ));
                                            reference_only = false;
                                        } else if entry["type"] == "curve" {
                                            if let Some(render_curve) =
                                                crate::ui::extension::current().sdo_curve_renderer
                                            {
                                                body = body.child(render_curve(
                                                    &c_tbl,
                                                    entry,
                                                    read_only,
                                                    motor_enabled,
                                                ));
                                            }
                                            reference_only = false;
                                        } else {
                                            table.push(parameter_row(
                                                &c_tbl,
                                                entry,
                                                read_only,
                                                motor_enabled,
                                            ));
                                        }
                                    }
                                    if !table.is_empty() {
                                        for row in &mut table {
                                            let short = grouped_label(title, &row.name);
                                            if short != row.name {
                                                row.name = short.to_owned();
                                            }
                                        }
                                        if !stored {
                                            sort_rows_by_sdo_index(&mut table);
                                        }
                                        reference_only &= table.iter().all(|r| r.index.is_some());
                                        let value_heading = match display {
                                            Display::Backup { .. } => "保存值",
                                            Display::Snapshot => "数值",
                                            Display::Device { .. } if reference_only => "参考值",
                                            Display::Device { .. } => "数值",
                                        };
                                        body = body.child(parameter_table_sized(
                                            table,
                                            if stored {
                                                ParameterColumns::Stored {
                                                    compact: is_compact,
                                                }
                                            } else {
                                                ParameterColumns::Indexed {
                                                    compact: is_compact,
                                                }
                                            },
                                            value_heading,
                                            shared_label_width,
                                            None,
                                        ));
                                    }
                                    let toc_group = items
                                        .iter()
                                        .find_map(|entry| entry["tocGroup"].as_str())
                                        .map(str::to_owned);
                                    let toc_title = items
                                        .iter()
                                        .find_map(|entry| entry["tocTitle"].as_str())
                                        .map(str::to_owned);
                                    let card_title = title.to_owned();
                                    col = col.child(section_card_with_toc(
                                        move || card_title.clone(),
                                        toc_group,
                                        toc_title,
                                        header_right,
                                        body.into_element(),
                                        || true,
                                    ));
                                }
                                col.into_element()
                            })),
                    ),
                )
                .child(dynamic(move || {
                    if compact.get() {
                        return view().into_element();
                    }
                    render_page_toc_rail_responsive(
                        toc.clone(),
                        Some(c_toc.viewport_width),
                        None,
                        Some(c_toc.nav_collapsed),
                    )
                })),
        )
        .into_element()
}

fn sdo_enum_options(
    map: &serde_json::Map<String, Value>,
    notes: Option<&serde_json::Map<String, Value>>,
    min: Option<f64>,
    max: Option<f64>,
) -> Vec<Value> {
    let mut entries: Vec<(&String, &Value)> = map.iter().collect();
    entries.sort_by(
        |(ka, _), (kb, _)| match (ka.parse::<i64>(), kb.parse::<i64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            _ => ka.cmp(kb),
        },
    );
    entries
        .into_iter()
        .map(|(k, v)| {
            let val_v = k
                .parse::<i64>()
                .map(|i| json!(i))
                .unwrap_or_else(|_| json!(k));
            let out_of_range = val_v
                .as_f64()
                .is_some_and(|n| min.is_some_and(|lo| n < lo) || max.is_some_and(|hi| n > hi));
            let note = notes
                .and_then(|n| n.get(k))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let mut opt = json!({
                "value": val_v,
                "label": v.as_str().unwrap_or(k),
                "disabled": out_of_range
            });
            if !note.is_empty() {
                opt["note"] = json!(note);
            }
            opt
        })
        .collect()
}

fn sdo_value_note<'a>(value: &Value, notes: Option<&'a serde_json::Map<String, Value>>) -> &'a str {
    let Some(notes) = notes else {
        return "";
    };
    let key = value
        .as_i64()
        .map(|i| i.to_string())
        .or_else(|| value.as_u64().map(|u| u.to_string()))
        .or_else(|| {
            value
                .as_f64()
                .filter(|f| f.is_finite() && f.fract() == 0.0)
                .map(|f| (f as i64).to_string())
        })
        .or_else(|| value.as_str().map(str::to_owned));
    key.and_then(|k| notes.get(&k))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
}

pub(in crate::ui::renderer) fn parameter_row(
    c_tbl: &StudioCtx,
    entry: &Value,
    offline: bool,
    motor_enabled: bool,
) -> ParameterRow {
    let key = entry["id"].as_str().unwrap_or("").to_owned();
    let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
    let unit = entry["unit"].as_str().unwrap_or("").to_owned();
    let min = entry["min"].as_f64();
    let excl = entry["exclusiveMin"].as_bool().unwrap_or(false);
    let max = entry["max"].as_f64();
    let opts_obj = entry["options"].as_object();
    let notes_obj = entry["optionNotes"].as_object();
    let has_enum = opts_obj.is_some_and(|m| !m.is_empty());
    let range_txt = if has_enum {
        "-".into()
    } else {
        format_range_bounds(min, excl, max)
    };
    let cur_val = &entry["value"];
    let eff_val = if offline {
        cur_val.clone()
    } else {
        c_tbl
            .sdo_drafts
            .with_untracked(|m| m.get(&key).cloned())
            .unwrap_or_else(|| cur_val.clone())
    };
    let locked = motor_enabled && entry["requiresDisabled"] == true;
    let editable = !offline && is_live_entry(entry) && !locked;

    let val_cell = if offline {
        let mut label = if entry["readback"] == true {
            "—".to_owned()
        } else {
            format_enum_or_value(cur_val, Some(&entry["options"]))
        };
        if entry["readback"] != true && !unit.is_empty() && cur_val.is_number() && !has_enum {
            label.push(' ');
            label.push_str(&unit);
        }
        let note = if entry["readback"] != true && has_enum {
            sdo_value_note(cur_val, notes_obj)
        } else {
            ""
        };
        if note.is_empty() {
            text(label)
                .app_class("tabular-nums")
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .into_element()
        } else {
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .child(
                    text(label)
                        .app_class("tabular-nums")
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(note.to_owned())
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_right()
                        .text_size(px(11.))
                        .text_color(pal::TEXT_FAINT),
                )
                .into_element()
        }
    } else if editable {
        if let Some(map) = opts_obj.filter(|m| !m.is_empty()) {
            let dd_opts = sdo_enum_options(map, notes_obj, min, max);
            let c_read = c_tbl.clone();
            let k_read = key.clone();
            let base_val = cur_val.clone();
            let entry_draft = entry.clone();
            dynamic(move || {
                let active_val = c_read
                    .sdo_drafts
                    .with(|m| m.get(&k_read).cloned())
                    .unwrap_or_else(|| base_val.clone());
                let c_wr = c_read.clone();
                let entry_wr = entry_draft.clone();
                choice_or_dropdown_select(&active_val, &dd_opts, "-", 0.0, false, move |v| {
                    c_wr.set_sdo_draft(&entry_wr, Some(v));
                })
            })
            .into_element()
        } else {
            let c_wr = c_tbl.clone();
            let c_dirty = c_tbl.clone();
            let k_dirty = key.clone();
            let entry_draft = entry.clone();
            let is_int = entry["integer"] == true
                || matches!(
                    entry["type"].as_str(),
                    Some("i8" | "u8" | "i16" | "u16" | "i32" | "u32")
                );
            let num_v = eff_val
                .as_f64()
                .or_else(|| eff_val.as_bool().map(|b| if b { 1.0 } else { 0.0 }));
            sdo_num_input_box(
                num_v,
                &unit,
                min,
                excl,
                max,
                is_int,
                false,
                move || c_dirty.sdo_drafts.with(|m| m.contains_key(&k_dirty)),
                move |n| {
                    let next = if is_int {
                        json!(n.round() as i64)
                    } else {
                        json!(n)
                    };
                    c_wr.set_sdo_draft(&entry_draft, Some(next));
                },
            )
        }
    } else if let Some(map) = opts_obj.filter(|m| !m.is_empty()) {
        let dd_opts = sdo_enum_options(map, notes_obj, min, max);
        choice_or_dropdown_select(&eff_val, &dd_opts, "-", 0.0, true, |_| {})
    } else if let Some(num_v) = eff_val.as_f64() {
        num_input_box(Some(num_v), &unit, min, excl, max, true, |_| {})
    } else {
        let clean_disp = format_enum_or_value(&eff_val, Some(&entry["options"]));
        view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(30.0))
            .px_2p5()
            .rounded(px(7.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .child(text(clean_disp).text_xs().text_color(pal::TEXT_SECONDARY))
            .into_element()
    };

    ParameterRow {
        index: Some(
            entry["index"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("-")
                .to_owned(),
        ),
        name: lbl,
        field: val_cell,
        range: range_txt,
        disabled: locked,
        span_range: false,
    }
}

mod backup;
use backup::backup_row;
pub use backup::render_backup_table;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observer_sdo_enum_options_keep_binary_options_and_disable_out_of_range() {
        let map = json!({"1": "磁链", "2": "滑模"})
            .as_object()
            .unwrap()
            .clone();

        let both = sdo_enum_options(&map, None, Some(1.0), Some(2.0));
        assert_eq!(
            both,
            vec![
                json!({"value": 1, "label": "磁链", "disabled": false}),
                json!({"value": 2, "label": "滑模", "disabled": false}),
            ]
        );

        let flux_only = sdo_enum_options(&map, None, Some(1.0), Some(1.0));
        assert_eq!(
            flux_only,
            vec![
                json!({"value": 1, "label": "磁链", "disabled": false}),
                json!({"value": 2, "label": "滑模", "disabled": true}),
            ]
        );
    }

    #[test]
    fn sdo_enum_options_attaches_option_notes_for_divider_dropdowns() {
        let map = json!({"1": "1", "2": "2"}).as_object().unwrap().clone();
        let notes = json!({"1": "20 kHz", "2": "10 kHz"})
            .as_object()
            .unwrap()
            .clone();
        assert_eq!(
            sdo_enum_options(&map, Some(&notes), Some(1.0), Some(65536.0)),
            vec![
                json!({"value": 1, "label": "1", "note": "20 kHz", "disabled": false}),
                json!({"value": 2, "label": "2", "note": "10 kHz", "disabled": false}),
            ]
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct SdoRebootScrollProps {}

    #[component]
    fn SdoRebootScrollFixture(
        _props: SdoRebootScrollProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), false);
        let mut collapsed = ctx.nav_collapsed.get_untracked();
        collapsed.insert(StudioCtx::sidebar_collapsed_key("sdo"));
        ctx.nav_collapsed.set(collapsed);
        ctx.link_fast.set(Rc::new(json!({"connected": true})));
        ctx.link_full.set(Rc::new(json!({
            "connected": true,
            "sdoSource": "firmware",
            "sdoEntries": [
                {"id": "sdo.1101", "sdoId": 0x1101, "index": "0x1101", "label": "极对数", "group": "电机参数", "type": "i32", "value": 10, "unit": "对", "writable": true, "preview": false}
            ]
        })));
        let c_step = ctx.clone();
        let step = signal(0u8);
        view()
            .size_full()
            .child(view().test_id("step-reboot").on_press(move || {
                let next = step.get_untracked() + 1;
                step.set(next);
                match next {
                    1 => {
                        c_step.link_full.set(Rc::new(json!({
                            "connected": true,
                            "sdoSource": "pending",
                            "sdoEntries": []
                        })));
                    }
                    _ => {
                        c_step.link_full.set(Rc::new(json!({
                            "connected": true,
                            "sdoSource": "firmware",
                            "sdoEntries": [
                                {"id": "sdo.1101", "sdoId": 0x1101, "index": "0x1101", "label": "极对数", "group": "电机参数", "type": "i32", "value": 12, "unit": "对", "writable": true, "preview": false}
                            ]
                        })));
                    }
                }
            }))
            .child(super::super::render_sdo_table_block(&ctx, &json!({})))
    }

    #[test]
    fn sdo_table_preserves_scroll_node_across_reboot_and_skips_collapsed_mount_spring() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, ViewKind,
            element::Root,
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(720.0), px(560.0)));
        core.mount_root(&Root::new::<SdoRebootScrollFixture>(
            SdoRebootScrollProps::default,
        ));
        let mut all_items = core.commit().unwrap().items;
        let has_mount_spring = all_items
            .iter()
            .any(|item| format!("{item:?}").contains("ease-spring-[460,40]"));
        assert!(
            !has_mount_spring,
            "collapsed sidebar must not mount with ease-spring-[460,40] transition"
        );

        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        let driver = all_items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("step-reboot") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();
        let main_scroll = all_items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Scroll,
                    ..
                } => Some(*id),
                _ => None,
            })
            .find(|&id| {
                core.measure(id)
                    .is_some_and(|b| b.frame.size.height.0 > 400.0)
            })
            .expect("expected main vertical SDO scroll container");

        for _ in 0..2 {
            assert!(core.component_event(
                driver,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            let _ = core.commit();
            assert!(
                core.measure(main_scroll)
                    .is_some_and(|b| b.frame.size.height.0 > 400.0),
                "main SDO vertical scroll container must stay mounted across pending -> firmware reboot reload"
            );
        }
        let updated_12 = all_items
            .iter()
            .chain(core.commit().iter().flat_map(|b| &b.items))
            .count();
        let _ = updated_12;
    }

    #[test]
    fn sdo_header_separates_ram_write_and_flash_save_and_stages_live_edits_when_enabled() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, ViewKind, element::Root,
        };
        use std::collections::BTreeMap;

        thread_local! {
            static DRAFTS: RefCell<BTreeMap<String, Value>> = const { RefCell::new(BTreeMap::new()) };
        }
        DRAFTS.with(|d| d.borrow_mut().clear());

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct SdoWriteSaveProps {}

        #[component]
        fn SdoWriteSaveFixture(_props: SdoWriteSaveProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({}), false);
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "enabled": true
            })));
            ctx.link_full.set(Rc::new(json!({
                "connected": true,
                "sdoSource": "firmware",
                "sdoEntries": [
                    {
                        "id": "sdo.4402",
                        "sdoId": 0x4402,
                        "index": "0x4402",
                        "label": "Kp",
                        "group": "速度环",
                        "type": "f32",
                        "value": 2.0,
                        "min": 0.0,
                        "max": 1000.0,
                        "unit": "A/(rad/s)",
                        "writable": true,
                        "requiresDisabled": false,
                        "modified": false,
                        "preview": false
                    },
                    {
                        "id": "sdo.1101",
                        "sdoId": 0x1101,
                        "index": "0x1101",
                        "label": "极对数",
                        "group": "电机参数",
                        "type": "f32",
                        "integer": true,
                        "value": 10.0,
                        "min": 1.0,
                        "max": 65535.0,
                        "unit": "对",
                        "writable": true,
                        "requiresDisabled": true,
                        "modified": false,
                        "preview": false
                    }
                ]
            })));
            let drafts_sig = ctx.sdo_drafts;
            effect(move || {
                DRAFTS.with(|d| *d.borrow_mut() = drafts_sig.get());
            });
            super::super::render_sdo_table_block(&ctx, &json!({}))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(640.0)));
        core.mount_root(&Root::new::<SdoWriteSaveFixture>(
            SdoWriteSaveProps::default,
        ));
        let mut items = core.commit().unwrap().items;
        if let Some(more) = core.commit() {
            items.extend(more.items);
        }

        let texts: Vec<String> = items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.to_string()),
                _ => None,
            })
            .collect();
        for expected in ["读取", "写入", "保存", "重置"] {
            assert!(
                texts.iter().any(|t| t == expected),
                "missing SDO header button `{expected}` in {texts:?}"
            );
        }

        let inputs: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(inputs.len(), 2, "expected search input + 1 live SDO input");
        let kp_input = inputs[1];

        core.component_event(
            kp_input,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "4.5".to_owned(),
                count: 1,
            },
        );
        let edit_batch = core.commit();
        assert_eq!(
            DRAFTS.with(|d| d.borrow().get("sdo.4402").cloned()),
            Some(json!(4.5))
        );
        assert!(
            edit_batch
                .as_ref()
                .is_none_or(|b| !b.items.iter().any(|item| matches!(
                    item,
                    MountItem::Create {
                        kind: ViewKind::Input,
                        ..
                    }
                ))),
            "staging SDO draft while typing must not recreate the active Input node"
        );
    }
}
