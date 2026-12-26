use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static INPUT_MOUNT_GEN: AtomicU64 = AtomicU64::new(1);

fn next_input_mount_key() -> u64 {
    INPUT_MOUNT_GEN.fetch_add(1, Ordering::Relaxed)
}

pub fn editable_input(draft: Signal<String>, field: ElementRef) -> nsh_core::element::Input {
    input()
        .element_ref(&field)
        .value(move || draft.get())
        .on_change(move |s: &str| draft.set(s.to_owned()))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                field.set_selection(0, draft.with_untracked(|s| s.encode_utf16().count()) as u32);
            }
        })
}

fn clamp_num_bounds(
    mut v: f64,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    if let Some(lo) = min {
        if exclusive_min && v <= lo {
            return None;
        }
        if v < lo {
            v = lo;
        }
    }
    if let Some(hi) = max
        && v > hi
    {
        v = hi;
    }
    if v.abs() < 1e-15 {
        v = 0.0;
    }
    Some(v)
}

pub fn num_input_box(
    val: Option<f64>,
    unit: &str,
    min: Option<f64>,
    exclusive_min: bool,
    max: Option<f64>,
    readonly: bool,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let canonical_unit = unit.to_owned();
    let clamped_init = val
        .and_then(|v| clamp_num_bounds(v, min, exclusive_min, max))
        .or(val);
    let (init_txt, init_unit, init_scale) = format_si_scaled(clamped_init, &canonical_unit);
    let draft = signal(init_txt.clone());
    let committed_draft = Rc::new(RefCell::new(init_txt.clone()));
    let disp_unit_sig = signal(init_unit);
    let scale_sig = signal(init_scale);
    let range_tip = format_range_bounds(min, exclusive_min, max);
    let cb_sub = on_commit;

    let mut box_row = view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .gap_1p5()
        .rounded(px(7.0))
        .bg(if readonly {
            pal::MUTED_BG
        } else {
            pal::field_bg()
        })
        .border_1()
        .border_color(if readonly {
            pal::BORDER
        } else {
            pal::FIELD_BORDER
        })
        .when(!readonly, |s| {
            s.hover(|h| h.border_color(pal::BORDER_STRONG))
        });

    if readonly {
        box_row = box_row.child(
            view().flex_1().child(
                text(init_txt)
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            ),
        );
    } else {
        let cu_sub = canonical_unit;
        let cd_esc = Rc::clone(&committed_draft);
        let cd_sub = Rc::clone(&committed_draft);
        let cd_blur = committed_draft;
        let mount_key = signal(0u64);
        let edited = Rc::new(Cell::new(false));
        let placeholder_txt = if range_tip != "-" {
            range_tip
        } else {
            "0".into()
        };

        box_row = box_row.child(dynamic(move || {
            let key = mount_key.get();
            edited.set(false);
            let cu_sub = cu_sub.clone();
            let cd_esc = Rc::clone(&cd_esc);
            let cd_sub = Rc::clone(&cd_sub);
            let cd_blur = Rc::clone(&cd_blur);
            let cb_sub = cb_sub.clone();
            let edited_chg = Rc::clone(&edited);
            let edited_esc = Rc::clone(&edited);
            let edited_sub = Rc::clone(&edited);
            let edited_blur = Rc::clone(&edited);

            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .key(key.to_string())
                .app_class("tabular-nums")
                .flex_1()
                .min_w(px(50.0))
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(placeholder_txt.clone())
                .on_change(move |s: &str| {
                    edited_chg.set(true);
                    draft.set(s.to_owned());
                })
                .on_key_press(move |key_name: &str| {
                    if key_name == "Escape" {
                        draft.set(cd_esc.borrow().clone());
                        if edited_esc.replace(false) {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_submit(move |s: &str| {
                    let was_edited = edited_sub.replace(false);
                    if s.trim() == cd_sub.borrow().as_str() {
                        if was_edited {
                            mount_key.set(next_input_mount_key());
                        }
                        return;
                    }
                    if let Some(raw_parsed) = parse_si_input(s, scale_sig.get_untracked(), &cu_sub)
                        && let Some(parsed) = clamp_num_bounds(raw_parsed, min, exclusive_min, max)
                    {
                        let (next_txt, next_u, next_sc) = format_si_scaled(Some(parsed), &cu_sub);
                        *cd_sub.borrow_mut() = next_txt.clone();
                        draft.set(next_txt);
                        disp_unit_sig.set(next_u);
                        scale_sig.set(next_sc);
                        mount_key.set(next_input_mount_key());
                        cb_sub(parsed);
                    } else {
                        draft.set(cd_sub.borrow().clone());
                        if was_edited {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_blur(move || {
                    if edited_blur.replace(false) {
                        draft.set(cd_blur.borrow().clone());
                        mount_key.set(next_input_mount_key());
                    }
                })
                .into_element()
        }));
    }

    box_row
        .child(
            text(move || SharedString::from(disp_unit_sig.get()))
                .app_class("tabular-nums")
                .text_xs()
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

pub fn text_input_box(
    val: &str,
    placeholder: &str,
    readonly: bool,
    on_commit: impl Fn(String) + Clone + 'static,
) -> nsh_core::element::View {
    let initial = val.to_owned();
    let ph = placeholder.to_owned();
    let draft = signal(initial.clone());
    let committed_draft = Rc::new(RefCell::new(initial.clone()));
    let cb_sub = on_commit;

    let mut box_row = view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .h(px(30.0))
        .px_2p5()
        .rounded(px(7.0))
        .bg(if readonly {
            pal::MUTED_BG
        } else {
            pal::field_bg()
        })
        .border_1()
        .border_color(if readonly {
            pal::BORDER
        } else {
            pal::FIELD_BORDER
        })
        .when(!readonly, |s| {
            s.hover(|h| h.border_color(pal::BORDER_STRONG))
        });

    if readonly {
        box_row = box_row.child(
            text(if initial.is_empty() {
                "-".into()
            } else {
                initial
            })
            .text_xs()
            .text_color(pal::TEXT_SECONDARY),
        );
    } else {
        let mount_key = signal(0u64);
        let edited = Rc::new(Cell::new(false));
        box_row = box_row.child(dynamic(move || {
            let key = mount_key.get();
            edited.set(false);
            let cd_esc = Rc::clone(&committed_draft);
            let cd_sub = Rc::clone(&committed_draft);
            let cd_blur = Rc::clone(&committed_draft);
            let cb_sub = cb_sub.clone();
            let edited_chg = Rc::clone(&edited);
            let edited_esc = Rc::clone(&edited);
            let edited_sub = Rc::clone(&edited);
            let edited_blur = Rc::clone(&edited);
            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .key(key.to_string())
                .w_full()
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .bg(AdaptiveColor::TRANSPARENT)
                .placeholder(ph.clone())
                .on_change(move |s: &str| {
                    edited_chg.set(true);
                    draft.set(s.to_owned());
                })
                .on_key_press(move |key_name: &str| {
                    if key_name == "Escape" {
                        draft.set(cd_esc.borrow().clone());
                        if edited_esc.replace(false) {
                            mount_key.set(next_input_mount_key());
                        }
                    }
                })
                .on_submit(move |s: &str| {
                    let was_edited = edited_sub.replace(false);
                    let next = s.to_owned();
                    if *cd_sub.borrow() != next {
                        *cd_sub.borrow_mut() = next.clone();
                        mount_key.set(next_input_mount_key());
                        cb_sub(next);
                    } else if was_edited {
                        mount_key.set(next_input_mount_key());
                    }
                })
                .on_blur(move || {
                    if edited_blur.replace(false) {
                        draft.set(cd_blur.borrow().clone());
                        mount_key.set(next_input_mount_key());
                    }
                })
                .into_element()
        }));
    }
    box_row
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Command, Core, EventKind, EventPayload, MountItem, PressEvent, ViewKind,
        element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct FieldsProps {}

    #[component]
    fn Fields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .child(text_input_box("初始值", "", false, |_| {}))
            .child(num_input_box(
                Some(-12.345),
                "rad/s",
                None,
                false,
                None,
                false,
                |_| {},
            ))
    }

    #[component]
    fn MonospaceFields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .font_family(pal::FONT_UI)
            .child(text_input_box("0x80000000", "", false, |_| {}).font_family(pal::FONT_MONO))
            .child(text_input_box("0x80002000", "", true, |_| {}).font_family(pal::FONT_MONO))
    }

    #[test]
    fn monospace_input_keeps_the_same_font_while_typing_and_read_only() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<MonospaceFields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let (id, style) = mounted
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Input { id, config } => Some((*id, &config.style)),
                _ => None,
            })
            .unwrap();
        let face = Some(nsh_core::FontFamily::new(pal::FONT_MONO));
        assert_eq!(style.font_family, face);
        assert!(mounted.items.iter().any(|item| matches!(item,
            MountItem::Text { text, .. } if text.text == "0x80002000"
                && text.spans.iter().all(|span| span.style.font_family == face)
        )));
        core.component_event(
            id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "0x80002000".to_owned(),
                count: 1,
            },
        );
        if let Some(update) = core.commit() {
            for item in &update.items {
                if let MountItem::Input { config, .. } = item {
                    assert_eq!(config.style.font_family, face);
                }
            }
        }
    }

    #[test]
    fn double_click_selects_the_current_draft_in_utf16_units() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<Fields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let inputs = mounted
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(inputs.len(), 2);
        for (id, txt) in inputs
            .into_iter()
            .zip(["D:/中文 工程/🧭.json", "-123.456e-07"])
        {
            core.component_event(
                id,
                EventKind::ChangeText,
                &EventPayload::Text {
                    text: txt.to_owned(),
                    count: 1,
                },
            );
            core.commit();
            for clicks in [1, 2] {
                let event = PressEvent {
                    clicks,
                    ..Default::default()
                };
                assert!(core.component_event(id, EventKind::Press, &EventPayload::Press(event)));
                let range = core.commit().and_then(|batch| {
                    batch.items.iter().find_map(|item| match item {
                        MountItem::Command {
                            id: target,
                            command: Command::SetSelection { start, end },
                            ..
                        } if *target == id => Some((*start, *end)),
                        _ => None,
                    })
                });
                assert_eq!(
                    range,
                    (clicks == 2).then_some((0, txt.encode_utf16().count() as u32))
                );
            }
        }
    }

    #[test]
    fn num_input_box_remounts_fresh_native_input_after_edit_commit() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<Fields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let num_id = mounted
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .nth(1)
            .unwrap();

        core.component_event(num_id, EventKind::Blur, &EventPayload::None);
        let untouched = core.commit();
        assert!(
            untouched
                .as_ref()
                .is_none_or(|b| !b.items.iter().any(|item| matches!(
                    item,
                    MountItem::Create {
                        kind: ViewKind::Input,
                        ..
                    }
                ))),
            "blur without edits must not recreate the native input"
        );

        core.component_event(
            num_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "2".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            num_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "2".to_owned(),
                count: 1,
            },
        );
        let batch = core.commit().expect("remount batch after submit");
        let new_id = batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .expect("edited input must remount with a fresh native view");
        assert_ne!(new_id, num_id);
        assert!(batch.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { id, text, .. } if *id == new_id && text == "2"
        )));
    }

    #[test]
    fn inputs_commit_only_on_enter_and_revert_on_blur() {
        thread_local! {
            static NUM_COMMITS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
            static TXT_COMMITS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }
        NUM_COMMITS.with(|c| c.borrow_mut().clear());
        TXT_COMMITS.with(|c| c.borrow_mut().clear());

        #[component]
        fn TrackedFields(_props: FieldsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            view()
                .child(text_input_box("alpha", "", false, |s| {
                    TXT_COMMITS.with(|c| c.borrow_mut().push(s));
                }))
                .child(num_input_box(
                    Some(10.0),
                    "Hz",
                    Some(0.0),
                    false,
                    Some(100.0),
                    false,
                    |n| {
                        NUM_COMMITS.with(|c| c.borrow_mut().push(n));
                    },
                ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.), px(300.)));
        core.mount_root(&Root::new::<TrackedFields>(FieldsProps::default));
        let mounted = core.commit().unwrap();
        let ids: Vec<_> = mounted
            .items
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
        assert_eq!(ids.len(), 2);

        core.component_event(
            ids[0],
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "beta".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(ids[0], EventKind::Blur, &EventPayload::None);
        let txt_blur = core.commit().expect("remount reverted text input");
        assert!(TXT_COMMITS.with(|c| c.borrow().is_empty()));
        assert!(txt_blur.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { text, .. } if text == "alpha"
        )));

        core.component_event(
            ids[1],
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "55".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(ids[1], EventKind::Blur, &EventPayload::None);
        let num_blur = core.commit().expect("remount reverted num input");
        assert!(NUM_COMMITS.with(|c| c.borrow().is_empty()));
        let new_num_id = num_blur
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::Input,
                    ..
                } => Some(*id),
                _ => None,
            })
            .unwrap();
        assert!(num_blur.items.iter().any(|item| matches!(
            item,
            MountItem::InputValue { id, text, .. } if *id == new_num_id && text == "10"
        )));

        core.component_event(
            new_num_id,
            EventKind::ChangeText,
            &EventPayload::Text {
                text: "42".to_owned(),
                count: 1,
            },
        );
        core.commit();
        core.component_event(
            new_num_id,
            EventKind::SubmitEditing,
            &EventPayload::Text {
                text: "42".to_owned(),
                count: 1,
            },
        );
        core.commit();
        assert_eq!(NUM_COMMITS.with(|c| c.borrow().clone()), vec![42.0]);
    }
}
