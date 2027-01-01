use super::*;
use std::collections::BTreeMap;

pub const SEARCH_ITEM_CLASS: &str =
    "group transition-colors duration-100 ease-out focus:bg-[#E6FAEA] dark:focus:bg-[#0F2B15]";
pub const SEARCH_POPUP_CLASS: &str = crate::ui::theme::POPOVER_CLASS;
pub const SEARCH_HISTORY_GROUP: &str = "最近搜索";

const HISTORY_ID_PREFIX: &str = "__search_history__:";
const MAX_HISTORY_ITEMS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryItem {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[cfg(test)]
thread_local! {
    static TEST_SEARCH_HISTORY: RefCell<BTreeMap<String, Vec<SearchHistoryItem>>> =
        const { RefCell::new(BTreeMap::new()) };
}

#[cfg(not(test))]
static APP_SEARCH_HISTORY: std::sync::Mutex<Option<BTreeMap<String, Vec<SearchHistoryItem>>>> =
    std::sync::Mutex::new(None);

#[cfg(not(test))]
fn search_history_file() -> std::path::PathBuf {
    crate::ui::cli_client::StudioPaths::config_dir().join("search_history.json")
}

#[cfg(not(test))]
fn load_history_map_from_disk() -> BTreeMap<String, Vec<SearchHistoryItem>> {
    std::fs::read(search_history_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[cfg(not(test))]
fn save_history_map_to_disk(map: &BTreeMap<String, Vec<SearchHistoryItem>>) {
    let path = search_history_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(bytes) = serde_json::to_vec_pretty(map) else {
        return;
    };
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, &bytes).is_ok() {
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::write(&path, &bytes);
        }
    } else {
        let _ = std::fs::write(&path, &bytes);
    }
}

fn with_search_history_map<R>(
    mutate: bool,
    f: impl FnOnce(&mut BTreeMap<String, Vec<SearchHistoryItem>>) -> R,
) -> R {
    #[cfg(test)]
    {
        let _ = mutate;
        TEST_SEARCH_HISTORY.with(|cell| f(&mut cell.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        let mut guard = APP_SEARCH_HISTORY
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let map = guard.get_or_insert_with(load_history_map_from_disk);
        let out = f(map);
        if mutate {
            save_history_map_to_disk(map);
        }
        out
    }
}

pub fn load_search_history(key: &str) -> Vec<SearchHistoryItem> {
    if key.is_empty() {
        return Vec::new();
    }
    with_search_history_map(false, |map| map.get(key).cloned().unwrap_or_default())
}

pub fn record_search_history(key: &str, item: SearchHistoryItem) -> Vec<SearchHistoryItem> {
    if key.is_empty() {
        return Vec::new();
    }
    let trimmed = item.text.trim();
    if trimmed.is_empty() {
        return load_search_history(key);
    }
    let clean_text = trimmed.to_owned();
    let incoming_hint = item.hint.filter(|s| !s.trim().is_empty());
    with_search_history_map(true, |map| {
        let list = map.entry(key.to_owned()).or_default();
        let (target_id, hint) = if let Some(pos) = list
            .iter()
            .position(|existing| existing.text.eq_ignore_ascii_case(&clean_text))
        {
            let prev = list.remove(pos);
            (
                item.target_id.or(prev.target_id),
                incoming_hint.or(prev.hint),
            )
        } else {
            (item.target_id, incoming_hint)
        };
        list.insert(
            0,
            SearchHistoryItem {
                text: clean_text,
                target_id,
                hint,
            },
        );
        list.truncate(MAX_HISTORY_ITEMS);
        list.clone()
    })
}

pub fn clear_search_history(key: &str) {
    if key.is_empty() {
        return;
    }
    with_search_history_map(true, |map| {
        map.remove(key);
    });
}

fn record_query_if_non_empty(
    history_key: Option<&'static str>,
    history_sig: Signal<Vec<SearchHistoryItem>>,
    raw_query: &str,
) {
    let Some(key) = history_key else {
        return;
    };
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return;
    }
    let updated = record_search_history(
        key,
        SearchHistoryItem {
            text: trimmed.to_owned(),
            target_id: None,
            hint: None,
        },
    );
    history_sig.set(updated);
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandSearchEntry {
    pub id: String,
    pub label: String,
    pub group: String,
    pub icon: Option<&'static str>,
    pub hint: String,
    pub keywords: Vec<String>,
    pub disabled: bool,
    pub checked: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn command_search_box(
    search_sig: Signal<String>,
    placeholder: impl Into<String>,
    width_px: f32,
    shortcut_badge: Option<&'static str>,
    open_sig: Option<Signal<bool>>,
    compact: Option<Signal<bool>>,
    history_key: Option<&'static str>,
    record_free_text: bool,
    entries_fn: impl Fn() -> Vec<CommandSearchEntry> + 'static,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    let ph = placeholder.into();
    let open = open_sig.unwrap_or_else(|| signal(false));
    let entries_memo = computed(entries_fn);
    let on_pick: Rc<dyn Fn(String)> = Rc::new(on_pick);

    if let Some(narrow) = compact {
        return dynamic(move || {
            let ph_cur = ph.clone();
            let on_pick_cur = Rc::clone(&on_pick);
            if narrow.get() {
                let trigger = view()
                    .focusable(true)
                    .role(AccessibilityRole::Button)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(30.0))
                    .rounded_md()
                    .cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .child(icon_svg("search", 15.0).text_color(pal::TEXT_SECONDARY))
                    .into_element();
                return search_menu_from_memo(
                    trigger,
                    search_sig,
                    open,
                    ph_cur,
                    width_px.clamp(296.0, 520.0),
                    None,
                    true,
                    shortcut_badge,
                    history_key,
                    entries_memo,
                    move |picked| on_pick_cur(picked),
                );
            }
            inline_command_search_box(
                search_sig,
                open,
                ph_cur,
                width_px,
                shortcut_badge,
                history_key,
                record_free_text,
                entries_memo,
                on_pick_cur,
            )
        })
        .into_element();
    }

    inline_command_search_box(
        search_sig,
        open,
        ph,
        width_px,
        shortcut_badge,
        history_key,
        record_free_text,
        entries_memo,
        on_pick,
    )
}

fn history_group_header(
    heading: SharedString,
    history_key: Option<&'static str>,
    history_sig: Signal<Vec<SearchHistoryItem>>,
) -> AnyElement {
    if heading.as_str() != SEARCH_HISTORY_GROUP || history_key.is_none() {
        return text(heading)
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED)
            .into_element();
    }
    let downed = stored(false);
    let do_clear = move || {
        if let Some(key) = history_key {
            clear_search_history(key);
            history_sig.set(Vec::new());
        }
    };
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            text(heading)
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            view()
                .role(AccessibilityRole::Button)
                .focusable(false)
                .px_1p5()
                .py_0p5()
                .rounded(px(4.0))
                .cursor(Cursor::Pointer)
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .on(EventKind::PressDown, move |_: &EventPayload| {
                    downed.replace(true);
                    do_clear();
                })
                .on_press(move || {
                    if !downed.replace(false) {
                        do_clear();
                    }
                })
                .child(
                    text("清空")
                        .text_size(px(10.5))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(pal::TEXT_FAINT),
                ),
        )
        .into_element()
}

fn build_search_command_list(
    entries_memo: Memo<Vec<CommandSearchEntry>>,
    history_key: Option<&'static str>,
    history_sig: Signal<Vec<SearchHistoryItem>>,
    popup_w: impl Fn() -> f32 + Copy + 'static,
) -> nsh_base::CommandElement {
    command()
        .separator(true)
        .list_style(|s| s.w_full().max_h(px(268.0)))
        .group_style(|s| {
            s.px(px(8.0))
                .pt(px(6.0))
                .pb(px(3.0))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .separator_style(|s| s.h(px(1.0)).my(px(4.0)).bg(pal::BORDER))
        .item_class(SEARCH_ITEM_CLASS)
        .item_style(|s| {
            s.flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .px(px(8.0))
                .py(px(6.0))
                .gap(px(8.0))
                .rounded(px(6.5))
                .cursor(Cursor::Pointer)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .empty(empty_state_compact("search", "无匹配项"))
        .render_group(move |g: &CommandGroup| {
            history_group_header(g.heading.clone(), history_key, history_sig)
        })
        .render_item(move |entry: &CommandEntry| {
            let (ic_opt, hint_txt) =
                if let Some(idx_s) = entry.id.as_str().strip_prefix(HISTORY_ID_PREFIX) {
                    let hint = history_sig.with_untracked(|list| {
                        idx_s
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| list.get(i))
                            .and_then(|h| h.hint.clone())
                            .unwrap_or_default()
                    });
                    (Some("history"), hint)
                } else {
                    entries_memo.with_untracked(|list| {
                        list.iter()
                            .find(|x| x.id == entry.id.as_str())
                            .map(|m| (m.icon, m.hint.clone()))
                            .unwrap_or((None, String::new()))
                    })
                };
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_2()
                        .when_some(ic_opt, |r, ic| {
                            r.child(icon_svg(ic, 13.5).text_color(if entry.disabled {
                                pal::TEXT_FAINT
                            } else if ic == "history" {
                                pal::TEXT_MUTED
                            } else {
                                pal::TEXT_SECONDARY
                            }))
                        })
                        .child(
                            text(entry.label.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .text_color(if entry.disabled {
                                    pal::TEXT_FAINT
                                } else {
                                    pal::TEXT_PRIMARY
                                }),
                        ),
                )
                .when(!hint_txt.is_empty(), |r| {
                    r.child(
                        text(hint_txt)
                            .max_w(move || px((popup_w() * 0.42).max(48.0)))
                            .min_w(px(0.0))
                            .truncate()
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_FAINT),
                    )
                })
                .child(
                    view()
                        .w(px(15.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(entry.checked, |r| {
                            r.child(icon_svg("check", 12.0).text_color(pal::brand_ink()))
                        }),
                )
        })
}

fn filter_history_command_items(
    history: &[SearchHistoryItem],
    term: &str,
    limit: usize,
) -> Vec<CommandItem> {
    history
        .iter()
        .enumerate()
        .filter(|(_, h)| {
            term.is_empty()
                || h.text.to_lowercase().contains(term)
                || h.hint
                    .as_deref()
                    .is_some_and(|hint| hint.to_lowercase().contains(term))
        })
        .take(limit)
        .map(|(idx, h)| {
            CommandItem::new(format!("{HISTORY_ID_PREFIX}{idx}"), h.text.clone())
                .group(SEARCH_HISTORY_GROUP)
        })
        .collect()
}

fn filter_candidate_command_items(entries: &[CommandSearchEntry], term: &str) -> Vec<CommandItem> {
    entries
        .iter()
        .filter(|e| {
            term.is_empty()
                || e.label.to_lowercase().contains(term)
                || e.keywords.iter().any(|k| k.to_lowercase().contains(term))
        })
        .map(|e| {
            let mut item = CommandItem::new(e.id.clone(), e.label.clone())
                .disabled(e.disabled)
                .checked(e.checked);
            if !e.group.is_empty() {
                item = item.group(e.group.clone());
            }
            if !e.keywords.is_empty() {
                item = item.keywords(e.keywords.clone());
            }
            item
        })
        .collect()
}

fn handle_command_or_history_pick(
    id: &str,
    search_sig: Signal<String>,
    open: Signal<bool>,
    history_key: Option<&'static str>,
    history_sig: Signal<Vec<SearchHistoryItem>>,
    entries_memo: Memo<Vec<CommandSearchEntry>>,
    edited_flag: Option<&Rc<Cell<bool>>>,
    on_pick: &dyn Fn(String),
) {
    if let Some(flag) = edited_flag {
        flag.set(false);
    }
    if let Some(idx_s) = id.strip_prefix(HISTORY_ID_PREFIX) {
        let picked_hist = history_sig.with_untracked(|list| {
            idx_s
                .parse::<usize>()
                .ok()
                .and_then(|i| list.get(i).cloned())
        });
        if let Some(hist) = picked_hist {
            if let Some(key) = history_key {
                history_sig.set(record_search_history(key, hist.clone()));
            }
            let valid_target = hist.target_id.as_deref().filter(|tid| {
                entries_memo.with_untracked(|list| {
                    list.iter().any(|entry| entry.id == *tid && !entry.disabled)
                })
            });
            open.set(false);
            if let Some(tid) = valid_target {
                on_pick(tid.to_owned());
            } else {
                search_sig.set(hist.text);
            }
        }
        return;
    }

    if let Some(key) = history_key {
        let item = entries_memo.with_untracked(|list| {
            list.iter()
                .find(|entry| entry.id == id)
                .map(|entry| SearchHistoryItem {
                    text: entry.label.clone(),
                    target_id: Some(entry.id.clone()),
                    hint: (!entry.hint.is_empty()).then(|| entry.hint.clone()),
                })
        });
        if let Some(item) = item {
            history_sig.set(record_search_history(key, item));
        }
    }
    open.set(false);
    on_pick(id.to_owned());
}

#[allow(clippy::too_many_arguments)]
fn inline_command_search_box(
    search_sig: Signal<String>,
    open: Signal<bool>,
    placeholder: String,
    width_px: f32,
    shortcut_badge: Option<&'static str>,
    history_key: Option<&'static str>,
    record_free_text: bool,
    entries_memo: Memo<Vec<CommandSearchEntry>>,
    on_pick: Rc<dyn Fn(String)>,
) -> AnyElement {
    let anchor_ref = element_ref();
    let input_ref = element_ref();
    let focused = signal(false);
    let edited_in_focus = Rc::new(Cell::new(false));
    let measured_w = signal(if width_px > 1.0 { width_px } else { 296.0 });
    let history_sig = signal(history_key.map(load_search_history).unwrap_or_default());
    let popup_w = move || measured_w.get().clamp(296.0, 540.0);

    let was_open = stored(false);
    effect(move || {
        let now = open.get();
        let prev = was_open.replace(now);
        if now && !prev {
            if let Some(key) = history_key {
                let latest = load_search_history(key);
                if history_sig.get_untracked() != latest {
                    history_sig.set(latest);
                }
            }
            if !focused.get_untracked() {
                input_ref.focus();
            }
        }
    });

    let matches = computed(move || {
        let term = search_sig.get().trim().to_lowercase();
        let mut out = if history_key.is_some() {
            let limit = if term.is_empty() { 6 } else { 3 };
            history_sig.with(|hist| filter_history_command_items(hist, &term, limit))
        } else {
            Vec::new()
        };
        entries_memo.with(|entries| {
            out.extend(filter_candidate_command_items(entries, &term));
        });
        out
    });
    let choices = computed(move || {
        matches.with(|items| {
            items
                .iter()
                .filter(|i| !i.disabled)
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        })
    });

    let selected = signal(None::<SharedString>);
    let commands = component_ref::<nsh_base::Command>();
    let navigate = commands;

    let edited_for_pick = Rc::clone(&edited_in_focus);
    let on_pick_cb = Rc::clone(&on_pick);
    let pick_by_id: Rc<dyn Fn(&SharedString)> = Rc::new(move |id: &SharedString| {
        handle_command_or_history_pick(
            id.as_str(),
            search_sig,
            open,
            history_key,
            history_sig,
            entries_memo,
            Some(&edited_for_pick),
            on_pick_cb.as_ref(),
        );
    });

    let edited_for_dismiss = Rc::clone(&edited_in_focus);
    let dismiss_popup: Rc<dyn Fn()> = Rc::new(move || {
        if record_free_text {
            if edited_for_dismiss.replace(false) {
                record_query_if_non_empty(history_key, history_sig, &search_sig.get_untracked());
            }
        } else if !search_sig.get_untracked().is_empty() {
            edited_for_dismiss.set(false);
            search_sig.set(String::new());
        }
        open.set(false);
    });

    let pick_for_enter = Rc::clone(&pick_by_id);
    let edited_for_enter = Rc::clone(&edited_in_focus);
    let edited_for_esc = Rc::clone(&edited_in_focus);
    let dismiss_for_tab = Rc::clone(&dismiss_popup);
    effect(move || {
        if !focused.get() {
            return;
        }
        let is_open = open.get();
        let keys = KeyOptions {
            when: nsh_core::keymap::When::Always,
            for_focus: true,
            repeat: true,
            ..Default::default()
        };
        if is_open {
            for (key, step) in [
                ("up", -1isize),
                ("down", 1),
                ("pageup", -10),
                ("pagedown", 10),
            ] {
                let nav = navigate;
                on_key_with(key, keys, move |_| {
                    let ids = choices.get_untracked();
                    if ids.is_empty() {
                        return;
                    }
                    let current = selected.get_untracked();
                    let next = match ids.iter().position(|id| Some(id) == current.as_ref()) {
                        Some(pos) if step.abs() == 1 => {
                            (pos as isize + step).rem_euclid(ids.len() as isize) as usize
                        }
                        Some(pos) => pos.saturating_add_signed(step).min(ids.len() - 1),
                        None if step < 0 => ids.len() - 1,
                        None => 0,
                    };
                    if let Some(api) = nav.api::<nsh_base::CommandApi>() {
                        api.highlight(ids[next].to_string());
                    }
                });
            }

            let pick_enter = Rc::clone(&pick_for_enter);
            let edited_enter = Rc::clone(&edited_for_enter);
            on_key_with(
                "enter",
                KeyOptions {
                    repeat: false,
                    ..keys
                },
                move |_| {
                    let ids = choices.get_untracked();
                    if let Some(id) = selected
                        .get_untracked()
                        .as_ref()
                        .filter(|id| ids.contains(id))
                        .or_else(|| ids.first())
                    {
                        pick_enter(id);
                    } else {
                        if record_free_text && edited_enter.replace(false) {
                            record_query_if_non_empty(
                                history_key,
                                history_sig,
                                &search_sig.get_untracked(),
                            );
                        }
                        open.set(false);
                    }
                },
            );

            let edited_esc = Rc::clone(&edited_for_esc);
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..Default::default()
                },
                move |_| {
                    if !record_free_text && !search_sig.get_untracked().is_empty() {
                        edited_esc.set(false);
                        search_sig.set(String::new());
                    } else {
                        if record_free_text && edited_esc.replace(false) {
                            record_query_if_non_empty(
                                history_key,
                                history_sig,
                                &search_sig.get_untracked(),
                            );
                        }
                        open.set(false);
                    }
                },
            );

            for tab_key in ["tab", "shift+tab"] {
                let close_tab = Rc::clone(&dismiss_for_tab);
                on_key_with(
                    tab_key,
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        repeat: false,
                        pass_through: true,
                        ..Default::default()
                    },
                    move |_| close_tab(),
                );
            }
        } else {
            for arrow in ["down", "up"] {
                on_key_with(
                    arrow,
                    KeyOptions {
                        repeat: false,
                        ..keys
                    },
                    move |_| open.set(true),
                );
            }
            let edited_enter = Rc::clone(&edited_for_enter);
            on_key_with(
                "enter",
                KeyOptions {
                    repeat: false,
                    ..keys
                },
                move |_| {
                    if record_free_text && edited_enter.replace(false) {
                        record_query_if_non_empty(
                            history_key,
                            history_sig,
                            &search_sig.get_untracked(),
                        );
                    }
                },
            );
            let edited_esc = Rc::clone(&edited_for_esc);
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..Default::default()
                },
                move |_| {
                    if !search_sig.get_untracked().is_empty() {
                        edited_esc.set(false);
                        search_sig.set(String::new());
                    }
                },
            );
        }
    });

    let edited_blur = Rc::clone(&edited_in_focus);
    let edited_chg = Rc::clone(&edited_in_focus);
    let edited_clr = Rc::clone(&edited_in_focus);

    let mut bar = view()
        .element_ref(&anchor_ref)
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(8.0))
        .bg(pal::field_bg())
        .border(move || {
            px(if focused.get() || open.get() {
                1.5
            } else {
                1.0
            })
        })
        .border_color(move || {
            if focused.get() || open.get() {
                pal::brand_ink()
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| {
            h.border_color(move || {
                if focused.get() || open.get() {
                    pal::brand_ink()
                } else {
                    pal::BORDER_STRONG
                }
            })
        })
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0;
                if w > 1.0 && (w - measured_w.get_untracked()).abs() >= 1.0 {
                    measured_w.set(w);
                }
            },
        );
    bar = if width_px > 0.0 {
        bar.w(px(width_px))
    } else {
        bar.w_full()
    };

    let bar = bar
        .child(
            view()
                .flex()
                .items_center()
                .justify_center()
                .cursor(Cursor::Text)
                .on_press(move || {
                    input_ref.focus();
                    open.set(true);
                })
                .child(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT)),
        )
        .child(
            editable_input(search_sig, input_ref)
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(placeholder)
                .on_focus(move || {
                    focused.set(true);
                    open.set(true);
                })
                .on_blur(move || {
                    focused.set(false);
                    if record_free_text && edited_blur.replace(false) {
                        record_query_if_non_empty(
                            history_key,
                            history_sig,
                            &search_sig.get_untracked(),
                        );
                    } else {
                        edited_blur.set(false);
                    }
                })
                .on_change(move |_: &str| {
                    edited_chg.set(true);
                    if !open.get_untracked() {
                        open.set(true);
                    }
                })
                .on_press(move |_: &PressEvent| {
                    if !open.get_untracked() {
                        open.set(true);
                    }
                }),
        )
        .child(dynamic(move || {
            if !search_sig.get().is_empty() {
                let edited_clr = Rc::clone(&edited_clr);
                let downed = stored(false);
                let clear_now = move || {
                    edited_clr.set(false);
                    search_sig.set(String::new());
                    if focused.get_untracked() || open.get_untracked() {
                        input_ref.focus();
                    }
                };
                let clear_tap = clear_now.clone();
                return view()
                    .role(AccessibilityRole::Button)
                    .focusable(false)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .rounded(px(4.0))
                    .cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .on(EventKind::PressDown, move |_: &EventPayload| {
                        downed.replace(true);
                        clear_now();
                    })
                    .on_press(move || {
                        if !downed.replace(false) {
                            clear_tap();
                        }
                    })
                    .child(icon_svg("x", 11.0).text_color(pal::TEXT_MUTED))
                    .into_element();
            }
            if let Some(kbd) = shortcut_badge {
                return view()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(4.5))
                    .cursor(Cursor::Text)
                    .bg(pal::MUTED_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .on_press(move || {
                        input_ref.focus();
                        open.set(true);
                    })
                    .child(
                        text(kbd.to_owned())
                            .text_size(px(10.5))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    )
                    .into_element();
            }
            view().into_element()
        }));

    let pick_for_overlay = Rc::clone(&pick_by_id);
    let dismiss_outside = Rc::clone(&dismiss_popup);
    let dismiss_cancel = Rc::clone(&dismiss_popup);
    let dropdown = when(
        move || open.get(),
        move || {
            let pick_sel = Rc::clone(&pick_for_overlay);
            let dismiss_out = Rc::clone(&dismiss_outside);
            let dismiss_can = Rc::clone(&dismiss_cancel);
            let results =
                build_search_command_list(entries_memo, history_key, history_sig, popup_w);
            overlay()
                .anchor(&anchor_ref)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(5.0))
                .margin(px(8.0))
                .on_press_outside(move |_: &Point<Points>| dismiss_out())
                .on_cancel(move || dismiss_can())
                .child(
                    view()
                        .app_class(SEARCH_POPUP_CLASS)
                        .flex()
                        .flex_col()
                        .w(move || px(popup_w()))
                        .rounded(px(10.0))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .p(px(5.0))
                        .overflow_hidden()
                        .child(
                            results
                                .component_ref(&commands)
                                .searchable(false)
                                .items(move || matches.get())
                                .on_highlight_change(move |value: &Option<SharedString>| {
                                    selected.set(value.clone())
                                })
                                .on_select(move |id: &SharedString| pick_sel(id))
                                .on_cancel(move || open.set(false)),
                        ),
                )
        },
    );

    let mut root = view().flex().flex_row().items_center();
    root = if width_px > 0.0 {
        root.w(px(width_px))
    } else {
        root.w_full()
    };
    root.child(bar).child(dropdown).into_element()
}

pub fn search_filter_box(
    query: Signal<String>,
    placeholder: impl Into<String>,
    height_px: f32,
    history_key: &'static str,
    focused_sig: Option<Signal<bool>>,
) -> AnyElement {
    let placeholder = placeholder.into();
    let anchor_ref = element_ref();
    let input_ref = element_ref();
    let open = signal(false);
    let focused = signal(false);
    let edited_in_focus = Rc::new(Cell::new(false));
    let measured_w = signal(220.0_f32);
    let history_sig = signal(load_search_history(history_key));
    let popup_w = move || measured_w.get().clamp(180.0, 420.0);

    effect(move || {
        let f = focused.get();
        if let Some(ext) = focused_sig {
            ext.set(f);
        }
    });

    let was_open = stored(false);
    effect(move || {
        let now = open.get();
        let prev = was_open.replace(now);
        if now && !prev {
            let latest = load_search_history(history_key);
            if history_sig.get_untracked() != latest {
                history_sig.set(latest);
            }
        }
    });

    let matches = computed(move || {
        let term = query.get().trim().to_lowercase();
        history_sig.with(|hist| filter_history_command_items(hist, &term, MAX_HISTORY_ITEMS))
    });
    let choices = computed(move || {
        matches.with(|items| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>())
    });
    let popup_visible = computed(move || open.get() && !matches.with(Vec::is_empty));

    let selected = signal(None::<SharedString>);
    let commands = component_ref::<nsh_base::Command>();
    let navigate = commands;

    let edited_for_pick = Rc::clone(&edited_in_focus);
    let pick_history: Rc<dyn Fn(&SharedString)> = Rc::new(move |id: &SharedString| {
        if let Some(idx_s) = id.as_str().strip_prefix(HISTORY_ID_PREFIX) {
            let picked = history_sig.with_untracked(|list| {
                idx_s
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| list.get(i).cloned())
            });
            if let Some(hist) = picked {
                edited_for_pick.set(false);
                history_sig.set(record_search_history(history_key, hist.clone()));
                query.set(hist.text);
                open.set(false);
            }
        }
    });

    let pick_for_enter = Rc::clone(&pick_history);
    let edited_for_enter = Rc::clone(&edited_in_focus);
    let edited_for_esc = Rc::clone(&edited_in_focus);
    effect(move || {
        if !focused.get() {
            return;
        }
        let showing = popup_visible.get();
        let keys = KeyOptions {
            when: nsh_core::keymap::When::Always,
            for_focus: true,
            repeat: true,
            ..Default::default()
        };
        if showing {
            for (key, step) in [("up", -1isize), ("down", 1)] {
                let nav = navigate;
                on_key_with(key, keys, move |_| {
                    let ids = choices.get_untracked();
                    if ids.is_empty() {
                        return;
                    }
                    let current = selected.get_untracked();
                    let next = match ids.iter().position(|id| Some(id) == current.as_ref()) {
                        Some(pos) => (pos as isize + step).rem_euclid(ids.len() as isize) as usize,
                        None if step < 0 => ids.len() - 1,
                        None => 0,
                    };
                    if let Some(api) = nav.api::<nsh_base::CommandApi>() {
                        api.highlight(ids[next].to_string());
                    }
                });
            }

            let pick_enter = Rc::clone(&pick_for_enter);
            let edited_enter = Rc::clone(&edited_for_enter);
            on_key_with(
                "enter",
                KeyOptions {
                    repeat: false,
                    ..keys
                },
                move |_| {
                    let ids = choices.get_untracked();
                    if let Some(id) = selected
                        .get_untracked()
                        .as_ref()
                        .filter(|id| ids.contains(id))
                    {
                        pick_enter(id);
                    } else {
                        if edited_enter.replace(false) {
                            record_query_if_non_empty(
                                Some(history_key),
                                history_sig,
                                &query.get_untracked(),
                            );
                        }
                        open.set(false);
                    }
                },
            );

            let edited_esc = Rc::clone(&edited_for_esc);
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..Default::default()
                },
                move |_| {
                    if edited_esc.replace(false) {
                        record_query_if_non_empty(
                            Some(history_key),
                            history_sig,
                            &query.get_untracked(),
                        );
                    }
                    open.set(false);
                },
            );

            for tab_key in ["tab", "shift+tab"] {
                on_key_with(
                    tab_key,
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        repeat: false,
                        pass_through: true,
                        ..Default::default()
                    },
                    move |_| open.set(false),
                );
            }
        } else {
            for arrow in ["down", "up"] {
                on_key_with(
                    arrow,
                    KeyOptions {
                        repeat: false,
                        ..keys
                    },
                    move |_| {
                        if !history_sig.with_untracked(Vec::is_empty) {
                            open.set(true);
                        }
                    },
                );
            }
            let edited_enter = Rc::clone(&edited_for_enter);
            on_key_with(
                "enter",
                KeyOptions {
                    repeat: false,
                    ..keys
                },
                move |_| {
                    if edited_enter.replace(false) {
                        record_query_if_non_empty(
                            Some(history_key),
                            history_sig,
                            &query.get_untracked(),
                        );
                    }
                },
            );
            let edited_esc = Rc::clone(&edited_for_esc);
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    over_focused: nsh_core::keymap::OverFocused::Always,
                    ..Default::default()
                },
                move |_| {
                    if !query.get_untracked().is_empty() {
                        edited_esc.set(false);
                        query.set(String::new());
                    }
                },
            );
        }
    });

    let edited_blur = Rc::clone(&edited_in_focus);
    let edited_chg = Rc::clone(&edited_in_focus);
    let edited_clr = Rc::clone(&edited_in_focus);
    let empty_entries = computed(Vec::<CommandSearchEntry>::new);

    let bar = view()
        .element_ref(&anchor_ref)
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(height_px))
        .px_2()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(pal::field_bg())
        .border(move || px(if focused.get() { 1.5 } else { 1.0 }))
        .border_color(move || {
            if focused.get() {
                pal::brand_ink()
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| {
            h.border_color(move || {
                if focused.get() {
                    pal::brand_ink()
                } else {
                    pal::BORDER_STRONG
                }
            })
        })
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0;
                if w > 1.0 && (w - measured_w.get_untracked()).abs() >= 1.0 {
                    measured_w.set(w);
                }
            },
        )
        .child(
            view()
                .flex()
                .items_center()
                .justify_center()
                .cursor(Cursor::Text)
                .on_press(move || {
                    input_ref.focus();
                    open.set(true);
                })
                .child(icon_svg("search", 12.5).text_color(pal::TEXT_FAINT)),
        )
        .child(
            editable_input(query, input_ref)
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(placeholder)
                .on_focus(move || {
                    focused.set(true);
                    selected.set(None);
                    open.set(true);
                })
                .on_blur(move || {
                    focused.set(false);
                    if edited_blur.replace(false) {
                        record_query_if_non_empty(
                            Some(history_key),
                            history_sig,
                            &query.get_untracked(),
                        );
                    }
                })
                .on_change(move |_: &str| {
                    edited_chg.set(true);
                    selected.set(None);
                    if !open.get_untracked() {
                        open.set(true);
                    }
                })
                .on_press(move |_: &PressEvent| {
                    if !open.get_untracked() {
                        selected.set(None);
                        open.set(true);
                    }
                }),
        )
        .child(dynamic(move || {
            if query.get().is_empty() {
                return view().into_element();
            }
            let edited_clr = Rc::clone(&edited_clr);
            let downed = stored(false);
            let clear_now = move || {
                edited_clr.set(false);
                query.set(String::new());
                if focused.get_untracked() {
                    input_ref.focus();
                }
            };
            let clear_tap = clear_now.clone();
            view()
                .role(AccessibilityRole::Button)
                .focusable(false)
                .flex()
                .items_center()
                .justify_center()
                .size(px(15.0))
                .rounded(px(4.0))
                .cursor(Cursor::Pointer)
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .on(EventKind::PressDown, move |_: &EventPayload| {
                    downed.replace(true);
                    clear_now();
                })
                .on_press(move || {
                    if !downed.replace(false) {
                        clear_tap();
                    }
                })
                .child(icon_svg("x", 10.5).text_color(pal::TEXT_MUTED))
                .into_element()
        }));

    let pick_for_overlay = Rc::clone(&pick_history);
    let dropdown = when(
        move || popup_visible.get(),
        move || {
            let pick_sel = Rc::clone(&pick_for_overlay);
            let results =
                build_search_command_list(empty_entries, Some(history_key), history_sig, popup_w);
            overlay()
                .anchor(&anchor_ref)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(4.0))
                .margin(px(8.0))
                .on_press_outside(move |_: &Point<Points>| open.set(false))
                .on_cancel(move || open.set(false))
                .child(
                    view()
                        .app_class(SEARCH_POPUP_CLASS)
                        .flex()
                        .flex_col()
                        .w(move || px(popup_w()))
                        .rounded(px(10.0))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .p(px(5.0))
                        .overflow_hidden()
                        .child(
                            results
                                .component_ref(&commands)
                                .searchable(false)
                                .items(move || matches.get())
                                .on_highlight_change(move |value: &Option<SharedString>| {
                                    selected.set(value.clone())
                                })
                                .on_select(move |id: &SharedString| pick_sel(id))
                                .on_cancel(move || open.set(false)),
                        ),
                )
        },
    );

    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .child(bar)
        .child(dropdown)
        .into_element()
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn search_menu(
    trigger: AnyElement,
    search_sig: Signal<String>,
    open: Signal<bool>,
    ph_cmd: String,
    width_px: f32,
    shortcut_badge: Option<&'static str>,
    entries_fn: impl Fn() -> Vec<CommandSearchEntry> + 'static,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    search_menu_sized(
        trigger,
        search_sig,
        open,
        ph_cmd,
        width_px.clamp(296., 520.),
        None,
        true,
        shortcut_badge,
        entries_fn,
        on_pick,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_menu_sized(
    trigger: AnyElement,
    search_sig: Signal<String>,
    open: Signal<bool>,
    ph_cmd: String,
    fallback_width: f32,
    trigger_width: Option<Signal<f32>>,
    enforce_min_wide: bool,
    shortcut_badge: Option<&'static str>,
    entries_fn: impl Fn() -> Vec<CommandSearchEntry> + 'static,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    let entries_memo = computed(entries_fn);
    search_menu_from_memo(
        trigger,
        search_sig,
        open,
        ph_cmd,
        fallback_width,
        trigger_width,
        enforce_min_wide,
        shortcut_badge,
        None,
        entries_memo,
        on_pick,
    )
}

#[allow(clippy::too_many_arguments)]
fn search_menu_from_memo(
    trigger: AnyElement,
    search_sig: Signal<String>,
    open: Signal<bool>,
    ph_cmd: String,
    fallback_width: f32,
    trigger_width: Option<Signal<f32>>,
    enforce_min_wide: bool,
    shortcut_badge: Option<&'static str>,
    history_key: Option<&'static str>,
    entries_memo: Memo<Vec<CommandSearchEntry>>,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    let popup_w = move || {
        let measured = trigger_width.map(|sig| sig.get()).unwrap_or(0.0);
        let base = if measured > 1.0 {
            measured
        } else {
            fallback_width
        };
        if enforce_min_wide {
            base.clamp(296., 520.)
        } else {
            base.clamp(120., 520.)
        }
    };
    let history_sig = signal(history_key.map(load_search_history).unwrap_or_default());
    let was_open = stored(false);
    effect(move || {
        let now = open.get();
        let prev = was_open.replace(now);
        if now
            && !prev
            && let Some(key) = history_key
        {
            let latest = load_search_history(key);
            if history_sig.get_untracked() != latest {
                history_sig.set(latest);
            }
        }
    });

    let items_memo = computed(move || {
        let mut out = if history_key.is_some() {
            history_sig.with(|hist| {
                hist.iter()
                    .enumerate()
                    .take(6)
                    .map(|(idx, h)| {
                        let mut item =
                            CommandItem::new(format!("{HISTORY_ID_PREFIX}{idx}"), h.text.clone())
                                .group(SEARCH_HISTORY_GROUP);
                        if let Some(hint) = h.hint.as_ref().filter(|s| !s.is_empty()) {
                            item = item.keywords([hint.clone()]);
                        }
                        item
                    })
                    .collect::<Vec<_>>()
            })
        } else {
            Vec::new()
        };
        entries_memo.with(|entries| {
            out.extend(entries.iter().map(|e| {
                let mut item = CommandItem::new(e.id.clone(), e.label.clone())
                    .disabled(e.disabled)
                    .checked(e.checked);
                if !e.group.is_empty() {
                    item = item.group(e.group.clone());
                }
                if !e.keywords.is_empty() {
                    item = item.keywords(e.keywords.clone());
                }
                item
            }));
        });
        out
    });

    let results = build_search_command_list(entries_memo, history_key, history_sig, popup_w);
    popover()
        .open(move || open.get())
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(5.0))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, reason) = ev {
                if *reason == nsh_base::OpenChangeReason::Cancel
                    && !search_sig.get_untracked().is_empty()
                {
                    search_sig.set(String::new());
                } else {
                    open.set(*next);
                }
            }
        })
        .trigger(trigger)
        .child(
            view()
                .app_class(SEARCH_POPUP_CLASS)
                .flex()
                .flex_col()
                .w(move || px(popup_w()))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .p(px(5.0))
                .overflow_hidden()
                .child(searchable_commands(
                    search_sig,
                    open,
                    ph_cmd,
                    shortcut_badge,
                    move || items_memo.get(),
                    results,
                    move |id| {
                        handle_command_or_history_pick(
                            id.as_str(),
                            search_sig,
                            open,
                            history_key,
                            history_sig,
                            entries_memo,
                            None,
                            &on_pick,
                        );
                    },
                )),
        )
        .into_element()
}

pub fn searchable_commands(
    query: Signal<String>,
    open: Signal<bool>,
    placeholder: String,
    shortcut: Option<&'static str>,
    items: impl Fn() -> Vec<CommandItem> + 'static,
    list: nsh_base::CommandElement,
    pick: impl Fn(&SharedString) + 'static,
) -> AnyElement {
    let matches = computed(move || {
        let term = query.get().trim().to_lowercase();
        let mut candidates = items();
        if !term.is_empty() {
            candidates.retain(|item| {
                item.label.to_lowercase().contains(&term)
                    || item
                        .keywords
                        .iter()
                        .any(|k| k.to_lowercase().contains(&term))
            });
        }
        candidates
    });
    let choices = computed(move || {
        matches.with(|items| {
            items
                .iter()
                .filter(|i| !i.disabled)
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        })
    });
    let selected = signal(None::<SharedString>);
    let focused = signal(false);
    let input_ref = element_ref();
    let commands = component_ref::<nsh_base::Command>();
    let navigate = commands;
    let on_pick: Rc<dyn Fn(&SharedString)> = Rc::new(pick);
    let for_enter = Rc::clone(&on_pick);
    let accept = Rc::new(move || {
        let ids = choices.get_untracked();
        if let Some(id) = selected
            .get_untracked()
            .as_ref()
            .filter(|id| ids.contains(id))
            .or_else(|| ids.first())
        {
            for_enter(id);
        }
    });
    let by_key = accept.clone();
    effect(move || {
        if !open.get() || !focused.get() {
            return;
        }
        let keys = KeyOptions {
            when: nsh_core::keymap::When::Always,
            for_focus: true,
            repeat: true,
            ..Default::default()
        };
        for (key, step) in [
            ("up", -1isize),
            ("down", 1),
            ("pageup", -10),
            ("pagedown", 10),
        ] {
            let nav = navigate;
            on_key_with(key, keys, move |_| {
                let ids = choices.get_untracked();
                if ids.is_empty() {
                    return;
                }
                let current = selected.get_untracked();
                let next = match ids.iter().position(|id| Some(id) == current.as_ref()) {
                    Some(pos) if step.abs() == 1 => {
                        (pos as isize + step).rem_euclid(ids.len() as isize) as usize
                    }
                    Some(pos) => pos.saturating_add_signed(step).min(ids.len() - 1),
                    None if step < 0 => ids.len() - 1,
                    None => 0,
                };
                if let Some(api) = nav.api::<nsh_base::CommandApi>() {
                    api.highlight(ids[next].to_string());
                }
            });
        }
        let key_press = by_key.clone();
        on_key_with(
            "enter",
            KeyOptions {
                repeat: false,
                ..keys
            },
            move |_| key_press(),
        );
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| {
                if query.get_untracked().is_empty() {
                    open.set(false);
                } else {
                    query.set(String::new());
                }
            },
        );
    });
    view()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .h(px(32.0))
                .px(px(9.0))
                .mb(px(5.0))
                .gap(px(7.0))
                .rounded(px(7.5))
                .bg(pal::field_bg())
                .border(px(1.5))
                .border_color(pal::brand_ink())
                .child(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT))
                .child(
                    editable_input(query, input_ref)
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .bg(AdaptiveColor::TRANSPARENT)
                        .auto_focus(true)
                        .placeholder(placeholder)
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false)),
                )
                .child(dynamic(move || {
                    if !query.get().is_empty() {
                        let downed = stored(false);
                        let clear_now = move || {
                            query.set(String::new());
                            input_ref.focus();
                        };
                        let clear_tap = clear_now;
                        return view()
                            .role(AccessibilityRole::Button)
                            .focusable(false)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .rounded(px(4.0))
                            .cursor(Cursor::Pointer)
                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                            .on(EventKind::PressDown, move |_: &EventPayload| {
                                downed.replace(true);
                                clear_now();
                            })
                            .on_press(move || {
                                if !downed.replace(false) {
                                    clear_tap();
                                }
                            })
                            .child(icon_svg("x", 11.0).text_color(pal::TEXT_MUTED))
                            .into_element();
                    }
                    if let Some(kbd) = shortcut {
                        return view()
                            .px_1p5()
                            .py_0p5()
                            .rounded(px(4.5))
                            .bg(pal::MUTED_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(
                                text(kbd.to_owned())
                                    .text_size(px(10.5))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED),
                            )
                            .into_element();
                    }
                    view().into_element()
                })),
        )
        .child(
            list.component_ref(&commands)
                .searchable(false)
                .items(move || matches.get())
                .on_highlight_change(move |value: &Option<SharedString>| {
                    selected.set(value.clone())
                })
                .on_select(move |id: &SharedString| on_pick(id))
                .on_cancel(move || open.set(false)),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct LongHintMenuProps {}

    #[component]
    fn LongHintMenu(_props: LongHintMenuProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let query = signal(String::new());
        let open = signal(true);
        view().w_full().h_full().child(search_menu(
            view().w(px(280.)).h(px(30.)).into_element(),
            query,
            open,
            "搜索选项...".into(),
            280.,
            None,
            || {
                vec![CommandSearchEntry {
                    id: "nic0".into(),
                    label: "以太网 · Realtek Gaming 2.5GbE Family Controller".into(),
                    group: String::new(),
                    icon: None,
                    hint: r"\Device\NPF_{0ECAD68B-4DD4-4544-A307-B68E62D45222}".into(),
                    keywords: vec![],
                    disabled: false,
                    checked: false,
                }]
            },
            |_| {},
        ))
    }

    #[test]
    fn long_hint_does_not_squash_option_label() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.), px(320.)));
        core.mount_root(&Root::new::<LongHintMenu>(LongHintMenuProps::default));
        let mount = core.commit().unwrap();
        let mut label_w = None;
        let mut hint_w = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            let bounds = core.measure(*id).unwrap();
            if text.text.contains("Realtek") {
                label_w = Some(bounds.frame.size.width.0);
            } else if text.text.contains(r"\Device\NPF_") {
                hint_w = Some(bounds.frame.size.width.0);
            }
        }
        let label_w = label_w.expect("label should be mounted");
        let hint_w = hint_w.expect("hint should be mounted");
        assert!(
            label_w >= 80.,
            "label was squashed to {label_w}px (hint={hint_w}px)"
        );
        assert!(hint_w <= 130., "hint overflowed to {hint_w}px");
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct InlineCommandBoxProps {}

    #[component]
    fn InlineCommandBox(_props: InlineCommandBoxProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let query = signal(String::new());
        let open = signal(true);
        view().w_full().h_full().child(command_search_box(
            query,
            "搜索参数名, 模块或索引...",
            0.0,
            None,
            Some(open),
            None,
            Some("test_inline_sdo"),
            true,
            || {
                vec![CommandSearchEntry {
                    id: "执行器||极对数".into(),
                    label: "极对数".into(),
                    group: "执行器 · 电机参数".into(),
                    icon: Some("sdo"),
                    hint: "0x1101".into(),
                    keywords: vec!["0x1101".into()],
                    disabled: false,
                    checked: false,
                }]
            },
            |_| {},
        ))
    }

    #[test]
    fn inline_command_search_box_mounts_single_input_and_shows_history() {
        clear_search_history("test_inline_sdo");
        record_search_history(
            "test_inline_sdo",
            SearchHistoryItem {
                text: "相电阻".into(),
                target_id: Some("执行器||相电阻".into()),
                hint: Some("0x1102".into()),
            },
        );
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(400.)));
        core.mount_root(&Root::new::<InlineCommandBox>(
            InlineCommandBoxProps::default,
        ));
        let mount = core.commit().unwrap();

        let input_count = mount
            .items
            .iter()
            .filter(|item| matches!(item, MountItem::Input { .. }))
            .count();
        assert_eq!(
            input_count, 1,
            "expected exactly 1 inline input when dropdown is open, got {input_count}"
        );

        let texts: Vec<&str> = mount
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"最近搜索"), "missing history group header");
        assert!(texts.contains(&"清空"), "missing history clear action");
        assert!(texts.contains(&"相电阻"), "missing history entry");
        assert!(texts.contains(&"极对数"), "missing candidate entry");
    }

    #[test]
    fn search_history_deduplicates_preserves_metadata_and_clears() {
        let key = "test_dedup_key";
        clear_search_history(key);
        record_search_history(
            key,
            SearchHistoryItem {
                text: "极对数".into(),
                target_id: Some("执行器||极对数".into()),
                hint: Some("0x1101".into()),
            },
        );
        record_search_history(
            key,
            SearchHistoryItem {
                text: "电流".into(),
                target_id: None,
                hint: None,
            },
        );
        let after = record_search_history(
            key,
            SearchHistoryItem {
                text: " 极对数 ".into(),
                target_id: None,
                hint: None,
            },
        );
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].text, "极对数");
        assert_eq!(after[0].target_id.as_deref(), Some("执行器||极对数"));
        assert_eq!(after[0].hint.as_deref(), Some("0x1101"));
        assert_eq!(after[1].text, "电流");

        clear_search_history(key);
        assert!(load_search_history(key).is_empty());
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct FilterBoxProps {}

    #[component]
    fn FilterBoxHost(_props: FilterBoxProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let query = signal(String::new());
        view().w_full().h_full().child(search_filter_box(
            query,
            "搜索来源或消息",
            28.0,
            "test_logs",
            None,
        ))
    }

    #[test]
    fn search_filter_box_keeps_popup_closed_without_focus_and_mounts_single_input() {
        clear_search_history("test_logs");
        record_search_history(
            "test_logs",
            SearchHistoryItem {
                text: "timeout".into(),
                target_id: None,
                hint: None,
            },
        );
        let mut core = Core::new(ApproxTextEngine, Size::new(px(360.), px(200.)));
        core.mount_root(&Root::new::<FilterBoxHost>(FilterBoxProps::default));
        let mount = core.commit().unwrap();
        let input_count = mount
            .items
            .iter()
            .filter(|item| matches!(item, MountItem::Input { .. }))
            .count();
        assert_eq!(input_count, 1);
    }
}
