use super::*;

pub(crate) const SEARCH_ITEM_CLASS: &str =
    "group transition-colors duration-100 ease-out focus:bg-[#E4F2C3] dark:focus:bg-[#27321E]";
pub(crate) const SEARCH_POPUP_CLASS: &str =
    "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95";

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
    entries_fn: impl Fn() -> Vec<CommandSearchEntry> + 'static,
    on_pick: impl Fn(String) + 'static,
) -> AnyElement {
    let ph = placeholder.into();
    let ph_trig = ph.clone();
    let open = open_sig.unwrap_or_else(|| signal(false));
    let trigger = dynamic(move || {
        if compact.is_some_and(|narrow| narrow.get()) {
            return view()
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
        }
        search_trigger(search_sig, open, ph_trig.clone(), width_px, shortcut_badge)
    });
    search_menu(
        trigger.into_element(),
        search_sig,
        open,
        ph,
        width_px,
        shortcut_badge,
        entries_fn,
        on_pick,
    )
}

fn search_trigger(
    search_sig: Signal<String>,
    open: Signal<bool>,
    ph_trig: String,
    width_px: f32,
    shortcut_badge: Option<&'static str>,
) -> AnyElement {
    view()
        .focusable(true)
        .role(AccessibilityRole::Button)
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w(px(width_px))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(8.0))
        .cursor(Cursor::Text)
        .bg(pal::field_bg())
        .border(move || px(if open.get() { 1.5 } else { 1.0 }))
        .border_color(move || {
            if open.get() {
                pal::brand_ink()
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(icon_svg("search", 13.0).text_color(pal::TEXT_FAINT))
        .child(
            text(move || {
                let q = search_sig.get();
                if q.is_empty() { ph_trig.clone() } else { q }
            })
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_xs()
            .text_color(move || {
                if search_sig.get().is_empty() {
                    pal::TEXT_FAINT
                } else {
                    pal::TEXT_PRIMARY
                }
            }),
        )
        .child(dynamic(move || {
            if !search_sig.get().is_empty() {
                return button()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .rounded(px(4.0))
                    .cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .on_press(move || search_sig.set(String::new()))
                    .child(icon_svg("x", 11.0).text_color(pal::TEXT_MUTED))
                    .into_element();
            }
            if let Some(kbd) = shortcut_badge {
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
        }))
        .into_element()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_menu(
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
    let entries_memo = computed(entries_fn);

    let items_memo = computed(move || {
        entries_memo
            .get()
            .into_iter()
            .map(|e| {
                let mut item = CommandItem::new(e.id, e.label)
                    .disabled(e.disabled)
                    .checked(e.checked);
                if !e.group.is_empty() {
                    item = item.group(e.group);
                }
                if !e.keywords.is_empty() {
                    item = item.keywords(e.keywords);
                }
                item
            })
            .collect::<Vec<_>>()
    });

    let results = command()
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
        .empty(
            view()
                .py_4()
                .flex()
                .items_center()
                .justify_center()
                .child(text("无匹配项").text_xs().text_color(pal::TEXT_FAINT)),
        )
        .render_group(|g: &CommandGroup| {
            text(g.heading.clone())
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .render_item(move |entry: &CommandEntry| {
            let (ic_opt, hint_txt) = entries_memo.with_untracked(|list| {
                list.iter()
                    .find(|x| x.id == entry.id.as_str())
                    .map(|m| (m.icon, m.hint.clone()))
                    .unwrap_or((None, String::new()))
            });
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
        });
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
                        open.set(false);
                        on_pick(id.to_string());
                    },
                )),
        )
        .into_element()
}

pub(crate) fn searchable_commands(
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
        let mut results = items();
        if !term.is_empty() {
            results.retain(|item| {
                item.label.to_lowercase().contains(&term)
                    || item
                        .keywords
                        .iter()
                        .any(|k| k.to_lowercase().contains(&term))
            });
        }
        results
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
    let commands = component_ref::<nsh_base::Command>();
    let navigate = commands;
    let on_pick = Rc::new(pick);
    let for_enter = on_pick.clone();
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
                    editable_input(query, element_ref())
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
                .when_some(shortcut, |row, kbd| {
                    row.child(
                        view()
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
                            ),
                    )
                }),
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
}
