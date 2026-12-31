use super::*;
use crate::ui::widgets::{empty_state_compact, empty_state_compact_warning, tuning_slider};
use nsh_core::element::blocking;

mod model;
use model::*;

async fn apply_pdo_batch(
    ctx: &StudioCtx,
    session: Session,
    changes: &[Change],
) -> Result<usize, String> {
    if ctx.connection_pending.get_untracked()
        || Session::read(&ctx.link_fast.get_untracked()) != Some(session)
    {
        return Err("连接或控制模式已改变".into());
    }
    let mut map = serde_json::Map::with_capacity(changes.len());
    for change in changes {
        map.insert(change.key.clone(), json!(change.value));
    }
    let params = json!({
        "values": map,
        "expectedSessionId": session.id,
        "expectedMode": session.mode
    });
    let orch = ctx.orch.clone();
    let reply = blocking(move || orch.call("rtlink", "pdo.tune", params))
        .await
        .map_err(|_| "PDO 调参任务异常退出")??;
    ctx.apply_rtlink_payload(reply, None);
    Ok(changes.len())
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
            return Err("设备或模式已切换, 请重新读取 SDO".into());
        }
        let ok = change.confirmed(&reply, session);
        ctx.apply_rtlink_payload(reply, None);
        if !ok {
            return Err(format!("{} 读回值不符, 已停止下发", change.key));
        }
        *confirmed += 1;
    }
    Ok(())
}

fn apply(
    ctx: &StudioCtx,
    label: String,
    session: Session,
    pdo_changes: Vec<Change>,
    sdo_changes: Vec<Change>,
) {
    if (pdo_changes.is_empty() && sdo_changes.is_empty())
        || ctx.sdo_pending.get_untracked().is_some()
    {
        return;
    }
    ctx.sdo_pending.set(Some(label.clone()));
    let c = ctx.clone();
    ctx.spawn_task(async move {
        let mut confirmed = 0;
        let total = pdo_changes.len() + sdo_changes.len();
        let mut result: Result<(), String> = Ok(());
        if !pdo_changes.is_empty() {
            match apply_pdo_batch(&c, session, &pdo_changes).await {
                Ok(n) => confirmed += n,
                Err(e) => result = Err(e),
            }
        }
        if result.is_ok() && !sdo_changes.is_empty() {
            result = write_group(&c, session, &sdo_changes, &mut confirmed).await;
        }
        c.sdo_pending.set(None);
        match result {
            Ok(()) => {
                let detail = if sdo_changes.is_empty() {
                    format!("{confirmed} 项已通过 PDO 实时下发")
                } else {
                    format!("{confirmed} 项{}", sdo::TEMPORARY_READBACK)
                };
                c.push_toast("success", format!("{label}已更新"), detail);
            }
            Err(error) => c.push_toast(
                "danger",
                format!("{label}下发未完成"),
                format!("已确认 {confirmed}/{total} 项. {error}"),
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
    let dirty = computed(move || draft.get() as f32 != live_value.get());
    let hint = if spec.preview {
        format!(
            "{}  ·  {} {}  ·  工程参考值",
            spec.key,
            format_range_bounds(Some(min), false, Some(max)),
            spec.unit,
        )
    } else if let Some(pdo_name) = spec.pdo {
        format!(
            "RxPDO {pdo_name} ({})  ·  {} {}  ·  点击下发参数实时生效",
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
        .min_h(px(36.0))
        .gap_2()
        .w_full()
        .child(
            view()
                .flex()
                .flex_col()
                .justify_center()
                .w(px(92.))
                .h(px(36.0))
                .overflow_hidden()
                .flex_shrink_0()
                .child(dynamic(move || {
                    let original = live_value.get();
                    let mut label = text(name.clone())
                        .w_full()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM);
                    label = label.text_color(if dirty.get() {
                        pal::ACCENT_BLUE
                    } else {
                        pal::TEXT_PRIMARY
                    });
                    view()
                        .flex()
                        .flex_col()
                        .items_start()
                        .w_full()
                        .child(label)
                        .when(dirty.get(), |v| {
                            v.child(
                                text(format!("原 {original}"))
                                    .w_full()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(10.5))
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
    reload_rev: Signal<u64>,
) -> AnyElement {
    let fast = ctx.link_fast;
    let busy = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let group = group.clone();
    let label = group.label.clone();
    let data = source.data(ctx);
    let preview = matches!(source, Source::Project(_));
    let fast_pdo_gains = computed(move || {
        let f = fast.get();
        if preview || f["pdoTuningSupported"] != true {
            return None;
        }
        let rx = &f["rxpdoValues"];
        if !rx.is_object() {
            return None;
        }
        let mut map = serde_json::Map::new();
        for key in [
            "pd_kp",
            "pd_kd",
            "velocity_kp",
            "velocity_ki",
            "position_kp",
            "torque_kt",
            "torque_ks",
            "torque_kv",
            "torque_limit",
        ] {
            if let Some(v) = rx.get(key) {
                map.insert(key.to_owned(), v.clone());
            }
        }
        Some(Value::Object(map))
    });
    let fields = computed(move || {
        let live_rx = fast_pdo_gains.get();
        data.with(|v| source.gains_with_live_pdo(v, &group, live_rx.as_ref()))
    });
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
                let _ = reload_rev.get();
                let v = live_val.get();
                if !interacting.get_untracked() && draft.get_untracked() as f32 != v {
                    draft.set(f64::from(v));
                }
            });
            editors.push((spec, visual_max, live_val, draft, interacting));
        }

        let pending_changes = {
            let edits_ref = editors.clone();
            computed(move || {
                let mut pdo_list = Vec::new();
                let mut sdo_list = Vec::new();
                for (spec, _, live_val, draft, _) in &edits_ref {
                    let cur = live_val.get();
                    let val = draft.get();
                    let next = val as f32;
                    if !spec.preview && next != cur && (spec.min..=spec.max).contains(&val) {
                        let ch = Change {
                            key: spec.key.clone(),
                            previous: cur,
                            value: next,
                        };
                        if spec.pdo.is_some() {
                            pdo_list.push(ch);
                        } else {
                            sdo_list.push(ch);
                        }
                    }
                }
                (pdo_list, sdo_list)
            })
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
                rows = rows.child(gain_row(
                    spec,
                    *visual_max,
                    *live_val,
                    *draft,
                    *interacting,
                    locked,
                    |_| {},
                ));
            }
            {
                let write = write.clone();
                let label = label.clone();
                rows = rows.child(dynamic(move || {
                    let (pdo_list, sdo_list) = pending_changes.get();
                    let count = pdo_list.len() + sdo_list.len();
                    let (text, tip) = if !preview && busy.get().as_ref() == Some(&label) {
                        ("下发中...".to_owned(), None)
                    } else if !preview && needs_stop.get() {
                        ("需失能后下发".to_owned(), Some("请先失能电机后再下发参数"))
                    } else if !preview && !pdo_ready.get() {
                        (
                            "当前 PDO 不支持调参".to_owned(),
                            Some("当前 PDO 档位未包含调参通道, 请切换至完整或标准 PDO"),
                        )
                    } else if count > 0 {
                        (format!("下发参数 · {count}"), None)
                    } else {
                        ("下发参数".to_owned(), None)
                    };
                    let write = write.clone();
                    let label = label.clone();
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .child(crate::ui::widgets::action_btn_flex_with_tooltip(
                            text,
                            Some("check"),
                            BtnTone::Primary,
                            preview || count == 0 || locked.get(),
                            tip,
                            move || {
                                if let Source::Device(session) = source
                                    && !locked.get_untracked()
                                    && selected.get_untracked() == label
                                {
                                    let (p_ch, s_ch) = pending_changes.get_untracked();
                                    apply(&write, label.clone(), session, p_ch, s_ch);
                                }
                            },
                        ))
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
    let default_groups = Rc::new(Group::parse(settings));
    let full = ctx.link_full;
    let fast = ctx.link_fast;
    let pending = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let groups = computed(move || {
        let f = full.get();
        if fast.get()["connected"] == true && f["connected"] == true {
            let custom = Group::parse(&f["tuningGroups"]);
            if !custom.is_empty() {
                return Rc::new(custom);
            }
        }
        Rc::clone(&default_groups)
    });
    let source = computed(move || Source::resolve(&fast.get(), &full.get()));
    let data_ctx = ctx.clone();
    let indices = computed(move || {
        let Some(src) = source.get() else {
            return Vec::new();
        };
        let active_groups = groups.get();
        src.data(&data_ctx)
            .with(|v| available_groups(v, &active_groups, src))
    });
    let sdo_source = computed(move || full.get()["sdoSource"].as_str().unwrap_or("").to_owned());
    let syncing_mode = computed(move || {
        let f = fast.get();
        let l = full.get();
        if f["connected"] != true && l["connected"] != true {
            return None;
        }
        let mode = f["effectiveMode"]
            .as_f64()
            .or_else(|| MotionMeta::effective_mode(&l).as_f64())?;
        (mode.fract() == 0.).then_some(mode as i64)
    });
    let pdo_supported = computed(move || fast.get()["pdoTuningSupported"] == true);
    let reload_rev = signal(0_u64);
    let c = ctx.clone();
    dynamic(move || {
        let current_groups = groups.get();
        if current_groups.is_empty() {
            return view().into_element();
        }
        let Some(src) = source.get() else {
            if let Some(mode) = syncing_mode.get()
                && current_groups.iter().any(|g| g.matches(mode))
            {
                return section_card(
                    "参数",
                    "",
                    None,
                    empty_state_compact("loader-circle", "正在读取设备参数..."),
                );
            }
            return view().into_element();
        };
        let preview = matches!(src, Source::Project(_));
        let sdo_src = sdo_source.get();
        let read_failed = !preview && sdo_src == "failed";
        let read_pending = !preview && sdo_src == "pending";
        let has_sdo = matches!(sdo_src.as_str(), "firmware" | "coe");
        let visible = indices.get();
        let mode_has_groups = current_groups.iter().any(|g| g.matches(src.mode()));
        if visible.is_empty() && !((read_failed || read_pending) && mode_has_groups) {
            return view().into_element();
        }
        let reader = c.clone();
        let pdo_avail = pdo_supported.get();
        let header =
            (!preview && (has_sdo || read_failed || read_pending || pdo_avail)).then(|| {
                dynamic(move || {
                    let reader = reader.clone();
                    action_btn_flex(
                        "读取",
                        Some("refresh"),
                        BtnTone::Outline,
                        read_pending || pending.get().is_some() || connecting.get(),
                        false,
                        true,
                        move || {
                            if source.get_untracked() != Some(src) {
                                return;
                            }
                            if has_sdo || read_failed {
                                reader.call_rtlink("sdo.read", json!({}), Some("参数已读取"));
                            } else {
                                reader.call_rtlink("device.query", json!({}), Some("PDO 已读取"));
                            }
                            reload_rev.set(reload_rev.get_untracked().wrapping_add(1));
                        },
                    )
                })
                .into_element()
            });
        let mut body = view().flex().flex_col().gap_3().w_full();
        if read_failed {
            body = body.child(empty_state_compact_warning(
                "triangle-alert",
                "读取失败, 请重新读取 SDO",
            ));
        } else if read_pending && visible.is_empty() {
            body = body.child(empty_state_compact("loader-circle", "正在读取设备参数..."));
        } else {
            let tabs = visible
                .iter()
                .map(|&i| {
                    let label = current_groups[i].label.as_str();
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
                body = body.child(group_view(
                    &c,
                    src,
                    &current_groups[i],
                    selected,
                    reload_rev,
                ));
            }
        }
        section_card("参数", "", header, body.into_element())
    })
    .into_element()
}
