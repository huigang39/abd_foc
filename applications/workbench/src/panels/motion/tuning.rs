use super::*;
use nsh_core::element::blocking;
use rtstudio_ui::widgets::tuning_slider;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

mod model;
use model::*;

#[derive(Default)]
struct PdoSender {
    pending: RefCell<BTreeMap<String, f32>>,
    in_flight: Cell<bool>,
}

impl PdoSender {
    fn send(self: &Rc<Self>, ctx: &StudioCtx, session: Session, key: String, value: f32) {
        self.pending.borrow_mut().insert(key, value);
        if self.in_flight.get() {
            return;
        }
        self.in_flight.set(true);
        let sender = Rc::clone(self);
        let c = ctx.clone();
        ctx.spawn_task(async move {
            loop {
                let batch = std::mem::take(&mut *sender.pending.borrow_mut());
                if batch.is_empty() {
                    break;
                }
                if c.connection_pending.get_untracked()
                    || Session::read(&c.link_fast.get_untracked()) != Some(session)
                {
                    sender.pending.borrow_mut().clear();
                    break;
                }
                let mut map = serde_json::Map::with_capacity(batch.len());
                for (k, v) in batch {
                    map.insert(k, json!(v));
                }
                let params = json!({
                    "values": map,
                    "expectedSessionId": session.id,
                    "expectedMode": session.mode
                });
                let orch = c.orch.clone();
                let res = blocking(move || orch.call("rtlink", "control.tune", params)).await;
                match res {
                    Ok(Ok(reply)) => c.apply_rtlink_payload(reply, None),
                    Ok(Err(err)) => {
                        sender.pending.borrow_mut().clear();
                        c.push_toast("danger", "PDO 调参失败", err);
                        break;
                    }
                    Err(_) => {
                        sender.pending.borrow_mut().clear();
                        break;
                    }
                }
            }
            sender.in_flight.set(false);
        });
    }
}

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

#[derive(Clone, PartialEq)]
struct GainSpec {
    key: String,
    pdo: Option<&'static str>,
    label: String,
    unit: String,
    min: f64,
    max: f64,
    disabled_only: bool,
    preview: bool,
}

impl From<&Gain> for GainSpec {
    fn from(g: &Gain) -> Self {
        Self {
            key: g.key.clone(),
            pdo: g.pdo,
            label: g.label.clone(),
            unit: g.unit.clone(),
            min: g.min,
            max: g.max,
            disabled_only: g.disabled_only,
            preview: g.preview,
        }
    }
}

fn gain_row(
    spec: &GainSpec,
    visual_max: f64,
    live_value: Memo<f32>,
    draft: Signal<f64>,
    interacting: Signal<bool>,
    locked: Memo<bool>,
    on_live_change: impl Fn(f64) + Clone + 'static,
) -> AnyElement {
    let name = spec.label.clone();
    let min = spec.min;
    let max = spec.max;
    let span = visual_max;
    let is_pdo = spec.pdo.is_some();
    let dirty = computed(move || !is_pdo && draft.get() as f32 != live_value.get());
    let hint = if spec.preview {
        format!(
            "{}  ·  {} {}  ·  工程参考值",
            spec.key,
            format_range_bounds(Some(min), false, Some(max)),
            spec.unit,
        )
    } else if let Some(pdo_name) = spec.pdo {
        format!(
            "RxPDO {pdo_name} ({})  ·  {} {}  ·  拖动实时写入 RAM",
            spec.key,
            format_range_bounds(Some(min), false, Some(max)),
            spec.unit,
        )
    } else {
        format!(
            "{}  ·  {} {}",
            spec.key,
            format_range_bounds(Some(min), false, Some(max)),
            spec.unit,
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
                    let original = live_value.get();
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
            let on_change = on_live_change.clone();
            tuning_slider(draft, interacting, min, max, span, locked.get(), on_change)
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
    let specs = computed(move || fields.get().iter().map(GainSpec::from).collect::<Vec<_>>());
    let c = ctx.clone();
    dynamic(move || {
        let current_specs = specs.get();
        if current_specs.is_empty() {
            return view().into_element();
        }
        let initial_fields = fields.get_untracked();
        let all_pdo = !preview && current_specs.iter().all(|s| s.pdo.is_some());
        let disabled_only = !preview && current_specs.iter().any(|s| s.disabled_only);
        let needs_stop = computed(move || disabled_only && fast.get()["enabled"] == true);
        let pdo_ready = computed(move || !all_pdo || fast.get()["pdoTuningSupported"] == true);
        let locked = computed(move || {
            preview
                || busy.get().is_some()
                || connecting.get()
                || needs_stop.get()
                || !pdo_ready.get()
        });
        let sender = Rc::new(PdoSender::default());
        let mut editors = Vec::new();
        for (idx, spec) in current_specs.into_iter().enumerate() {
            let init_gain = initial_fields.get(idx);
            let init_val = init_gain.map_or(0.0, |g| g.value);
            let visual_max = init_gain.map_or(spec.max, Gain::visual_max);
            let draft = signal(f64::from(init_val));
            let interacting = signal(false);
            let key_for_live = spec.key.clone();
            let live_val = computed(move || {
                fields
                    .get()
                    .iter()
                    .find(|g| g.key == key_for_live)
                    .map_or(init_val, |g| g.value)
            });
            effect(move || {
                let v = live_val.get();
                if !interacting.get_untracked() && draft.get_untracked() as f32 != v {
                    draft.set(f64::from(v));
                }
            });
            editors.push((spec, visual_max, live_val, draft, interacting));
        }

        let sdo_changes = if all_pdo {
            None
        } else {
            let edits_ref = editors.clone();
            Some(computed(move || {
                edits_ref
                    .iter()
                    .filter(|(spec, _, _, _, _)| spec.pdo.is_none())
                    .filter_map(|(spec, _, live_val, draft, _)| {
                        let cur = live_val.get();
                        let val = draft.get();
                        let next = val as f32;
                        (!spec.preview
                            && next != cur
                            && (spec.min..=spec.max).contains(&val))
                        .then(|| Change {
                            key: spec.key.clone(),
                            previous: cur,
                            value: next,
                        })
                    })
                    .collect::<Vec<_>>()
            }))
        };

        let row_editors = editors;
        let write = c.clone();
        let label = label.clone();
        dynamic(move || {
            if selected.get() != label {
                return view().into_element();
            }
            let mut rows = view().flex().flex_col().gap_2().w_full();
            for (spec, visual_max, live_val, draft, interacting) in &row_editors {
                let key = spec.key.clone();
                let pdo_key = spec.pdo;
                let min = spec.min;
                let max = spec.max;
                let sender_cb = Rc::clone(&sender);
                let ctx_cb = write.clone();
                let on_live_change = move |val: f64| {
                    if let Source::Device(session) = source
                        && pdo_key.is_some()
                        && !locked.get_untracked()
                        && val.is_finite()
                        && (min..=max).contains(&val)
                    {
                        sender_cb.send(&ctx_cb, session, key.clone(), val as f32);
                    }
                };
                rows = rows.child(gain_row(
                    spec,
                    *visual_max,
                    *live_val,
                    *draft,
                    *interacting,
                    locked,
                    on_live_change,
                ));
            }
            if let Some(changes) = sdo_changes {
                let write = write.clone();
                let label = label.clone();
                rows = rows.child(dynamic(move || {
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
                }));
            } else if !preview {
                rows = rows.child(dynamic(move || {
                    let msg = if needs_stop.get() {
                        Some("需失能后调整")
                    } else if !pdo_ready.get() {
                        Some("当前精简 PDO 档位未启用在线调参")
                    } else {
                        None
                    };
                    let Some(msg) = msg else {
                        return view().into_element();
                    };
                    text(msg)
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                }));
            }
            rows.into_element()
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
    let has_firmware_sdo = computed(move || full.get()["sdoSource"] == "firmware");
    let pdo_supported = computed(move || fast.get()["pdoTuningSupported"] == true);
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
        let has_sdo = has_firmware_sdo.get();
        let pdo_avail = pdo_supported.get();
        let header = (!preview && (has_sdo || pdo_avail)).then(|| {
            dynamic(move || {
                let reader = reader.clone();
                action_btn_flex(
                    "读取",
                    Some("refresh"),
                    BtnTone::Outline,
                    pending.get().is_some() || connecting.get(),
                    false,
                    true,
                    move || {
                        if source.get_untracked() != Some(src) {
                            return;
                        }
                        if has_sdo {
                            reader.call_rtlink("sdo.refresh", json!({}), Some("PDO 参数已读取"));
                        } else {
                            reader.call_rtlink("state.get", json!({}), Some("PDO 参数已读取"));
                        }
                    },
                )
            })
            .into_element()
        });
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
        section_card("参数", "", header, body.into_element())
    })
    .into_element()
}
