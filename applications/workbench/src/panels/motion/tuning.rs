use super::*;
use nsh_core::element::blocking;
use rtstudio_ui::widgets::tuning_slider;

mod model;
use model::*;

async fn write_group(
    ctx: &StudioCtx,
    session: Session,
    changes: &[Change],
    confirmed: &mut usize,
) -> Result<(), String> {
    for change in changes {
        if ctx.connection_pending.get_untracked()
            || Session::read(&ctx.link_fast.get_untracked()) != Some(session)
        {
            return Err("连接或控制模式已改变".into());
        }
        let params = change.request(session);
        let orch = ctx.orch.clone();
        let reply = blocking(move || orch.call("rtlink", "sdo.write", params))
            .await
            .map_err(|_| "SDO 通信任务异常退出")??;
        if Session::read(&ctx.link_fast.get_untracked()) != Some(session)
            || Session::read(&reply) != Some(session)
        {
            return Err("设备或模式已切换，请重新读取 SDO".into());
        }
        let ok = change.confirmed(&reply, session);
        ctx.apply_rtlink_payload(reply, None);
        if !ok {
            return Err(format!("{} 读回值不符，已停止下发", change.key));
        }
        *confirmed += 1;
    }
    Ok(())
}

fn apply(ctx: &StudioCtx, label: String, session: Session, changes: Vec<Change>) {
    if changes.is_empty() || ctx.sdo_pending.get_untracked().is_some() {
        return;
    }
    ctx.sdo_pending.set(Some(label.clone()));
    let c = ctx.clone();
    ctx.spawn_task(async move {
        let mut confirmed = 0;
        let result = write_group(&c, session, &changes, &mut confirmed).await;
        c.sdo_pending.set(None);
        match result {
            Ok(()) => c.push_toast(
                "success",
                format!("{label}已更新"),
                format!("{confirmed} 项{}", sdo::TEMPORARY_READBACK),
            ),
            Err(error) => c.push_toast(
                "danger",
                format!("{label}下发未完成"),
                format!("已确认 {confirmed}/{} 项。{error}", changes.len()),
            ),
        }
    });
}

fn gain_row(gain: &Gain, draft: Signal<f64>, locked: Memo<bool>) -> AnyElement {
    let name = gain.label.clone();
    let original = gain.value;
    let min = gain.min;
    let max = gain.max;
    let span = gain.visual_max();
    let dirty = computed(move || draft.get() as f32 != original);
    let interacting = signal(false);
    let hint = if gain.preview {
        format!(
            "{}  ·  {} {}  ·  工程参考值",
            gain.key,
            format_range_bounds(Some(min), false, Some(max)),
            gain.unit,
        )
    } else {
        format!(
            "{}  ·  {} {}",
            gain.key,
            format_range_bounds(Some(min), false, Some(max)),
            gain.unit,
        )
    };
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(
            view()
                .flex()
                .flex_col()
                .w(px(92.))
                .flex_shrink_0()
                .child(dynamic(move || {
                    let mut label = text(name.clone()).text_xs().font_weight(FontWeight::MEDIUM);
                    label = label.text_color(if dirty.get() {
                        pal::ACCENT_BLUE
                    } else {
                        pal::TEXT_PRIMARY
                    });
                    view()
                        .flex()
                        .flex_col()
                        .items_start()
                        .child(label)
                        .when(dirty.get(), |v| {
                            v.child(
                                text(format!("原 {original}"))
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED),
                            )
                        })
                        .into_element()
                }))
                .tooltip(
                    view()
                        .p_2()
                        .rounded_md()
                        .bg(pal::POPOVER_BG)
                        .child(text(hint).text_xs().text_color(pal::TEXT_PRIMARY)),
                ),
        )
        .child(view().flex_1().min_w(px(0.)).child(dynamic(move || {
            tuning_slider(draft, interacting, min, max, span, locked.get(), |_| {})
        })))
        .into_element()
}

fn group_view(
    ctx: &StudioCtx,
    source: Source,
    group: &Group,
    selected: Signal<String>,
) -> AnyElement {
    let fast = ctx.link_fast;
    let busy = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let group = group.clone();
    let label = group.label.clone();
    let data = source.data(ctx);
    let preview = matches!(source, Source::Project(_));
    let fields = computed(move || data.with(|v| source.gains(v, &group)));
    let c = ctx.clone();
    dynamic(move || {
        let fields = fields.get();
        if fields.is_empty() {
            return view().into_element();
        }
        let disabled_only = !preview && fields.iter().any(|g| g.disabled_only);
        let needs_stop = computed(move || disabled_only && fast.get()["enabled"] == true);
        let locked = computed(move || {
            preview || busy.get().is_some() || connecting.get() || needs_stop.get()
        });
        let mut editors = Vec::new();
        for gain in fields {
            let draft = signal(f64::from(gain.value));
            editors.push((gain, draft));
        }
        let row_fields = editors.clone();
        let changes = computed(move || {
            editors
                .iter()
                .filter_map(|(g, draft)| g.change(draft.get()))
                .collect::<Vec<_>>()
        });
        let write = c.clone();
        let label = label.clone();
        dynamic(move || {
            if selected.get() != label {
                return view().into_element();
            }
            let mut rows = view().flex().flex_col().gap_2().w_full();
            for (gain, draft) in &row_fields {
                rows = rows.child(gain_row(gain, *draft, locked));
            }
            let write = write.clone();
            let label = label.clone();
            rows.child(dynamic(move || {
                let count = changes.get().len();
                let text = if !preview && busy.get().as_ref() == Some(&label) {
                    "读回中…".to_owned()
                } else if needs_stop.get() {
                    "需失能后下发".to_owned()
                } else if count > 0 {
                    format!("下发参数 · {count}")
                } else {
                    "下发参数".to_owned()
                };
                let write = write.clone();
                let label = label.clone();
                view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .child(action_btn_flex(
                        text,
                        None,
                        BtnTone::Primary,
                        count == 0 || locked.get(),
                        true,
                        true,
                        move || {
                            if let Source::Device(session) = source
                                && !locked.get_untracked()
                                && selected.get_untracked() == label
                            {
                                apply(&write, label.clone(), session, changes.get_untracked());
                            }
                        },
                    ))
                    .into_element()
            }))
            .into_element()
        })
        .into_element()
    })
    .into_element()
}

impl Source {
    fn data(self, ctx: &StudioCtx) -> Signal<Rc<Value>> {
        match self {
            Self::Project(_) => ctx.code_state,
            Self::Device(_) => ctx.link_full,
        }
    }
}

pub(super) fn panel(ctx: &StudioCtx, settings: &Value) -> AnyElement {
    let groups = Group::parse(settings);
    if groups.is_empty() {
        return view().into_element();
    }
    let available = groups.clone();
    let full = ctx.link_full;
    let fast = ctx.link_fast;
    let pending = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let source = computed(move || Source::resolve(&fast.get(), &full.get()));
    let data_ctx = ctx.clone();
    let indices = computed(move || {
        let Some(src) = source.get() else {
            return Vec::new();
        };
        src.data(&data_ctx)
            .with(|v| available_groups(v, &available, src))
    });
    let failed = computed(move || full.get()["sdoSource"] == "failed");
    let c = ctx.clone();
    dynamic(move || {
        let Some(src) = source.get() else {
            return view().into_element();
        };
        let preview = matches!(src, Source::Project(_));
        let read_failed = !preview && failed.get();
        let visible = indices.get();
        if visible.is_empty() && !(read_failed && groups.iter().any(|g| g.matches(src.mode()))) {
            return view().into_element();
        }
        let reader = c.clone();
        let header = dynamic(move || {
            let reader = reader.clone();
            action_btn_flex(
                "读取",
                Some("refresh"),
                BtnTone::Outline,
                preview || pending.get().is_some() || connecting.get(),
                false,
                true,
                move || {
                    if !preview && source.get_untracked() == Some(src) {
                        rtstudio_ui::state::sdo::SdoAction::Read.send(&reader, json!({}));
                    }
                },
            )
        })
        .into_element();
        let mut body = view().flex().flex_col().gap_3().w_full();
        if read_failed {
            body = body.child(
                text("读取失败，请重新读取 SDO")
                    .text_xs()
                    .text_color(pal::DANGER),
            );
        } else {
            let tabs = visible
                .iter()
                .map(|&i| {
                    let label = groups[i].label.as_str();
                    (label, label)
                })
                .collect::<Vec<_>>();
            let selected = signal(tabs[0].0.to_owned());
            body = body.child(tabs_bar_reactive(
                move || selected.get(),
                &tabs,
                false,
                true,
                move |key| selected.set(key),
            ));
            for i in visible {
                body = body.child(group_view(&c, src, &groups[i], selected));
            }
        }
        section_card("参数", "", Some(header), body.into_element())
    })
    .into_element()
}
