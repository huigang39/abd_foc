use super::*;

pub(super) fn render_button_spec(ctx: &StudioCtx, spec: &Value) -> AnyElement {
    render_button_spec_with_pad(ctx, spec, false)
}

pub(super) fn render_button_spec_compact(ctx: &StudioCtx, spec: &Value) -> AnyElement {
    render_button_spec_with_pad(ctx, spec, true)
}

fn render_button_spec_with_pad(ctx: &StudioCtx, spec: &Value, compact_pad: bool) -> AnyElement {
    if let Some(cond) = spec.get("when").filter(|v| v.is_object()).cloned() {
        let mut stripped = spec.clone();
        if let Some(obj) = stripped.as_object_mut() {
            obj.remove("when");
        }
        let needs_fast = when_needs_fast_link(&cond);
        let c_vis = ctx.clone();
        let is_visible = computed(move || {
            with_tracked_data(&c_vis, needs_fast, false, |dc| dc.eval_when(&cond))
        });
        let c = ctx.clone();
        return dynamic(move || {
            if is_visible.get() {
                render_button_spec_with_pad(&c, &stripped, compact_pad)
            } else {
                view().into_element()
            }
        })
        .into_element();
    }
    let button = render_button_spec_opts(ctx, spec, false, compact_pad);
    let action = &spec["onClick"];
    if action["action"] == "open_panel"
        && let Some(panel) = action["panel"].as_str()
        && let Some(anchor) = ctx.guide.anchor(&format!("open:{panel}"))
    {
        return view()
            .flex_shrink_0()
            .element_ref(&anchor)
            .child(button)
            .into_element();
    }
    button
}

pub(super) fn render_button_spec_opts(
    ctx: &StudioCtx,
    spec: &Value,
    flex_fill: bool,
    compact_pad: bool,
) -> AnyElement {
    let raw_lbl = spec["label"].as_str().unwrap_or("").to_owned();
    let icon = spec["icon"].as_str();
    let base_tone = parse_btn_tone(spec["tone"].as_str());
    let tone_path = spec["tonePath"].as_str().map(str::to_owned);
    let active_when_path = spec["activeWhenPath"].as_str().map(str::to_owned);
    let on_active_click = spec.get("onActiveClick").cloned();
    let active_lbl = spec["activeLabel"].as_str().map(str::to_owned);
    let active_icon = spec["activeIcon"].as_str().map(str::to_owned);
    let active_tone = spec["activeTone"].as_str().map(|s| parse_btn_tone(Some(s)));
    let on_click = spec["onClick"].clone();
    let err_disable_path = spec["disableWhenErrorsPath"].as_str().map(str::to_owned);
    let dis_when = spec.get("disabledWhen").filter(|v| !v.is_null()).cloned();

    let job_method = match on_click["action"].as_str() {
        Some("project_build") => Some("project.build"),
        Some("project_generate") => Some("project.generate"),
        Some("invoke") if on_click["method"] == "update.transfer" => Some("update.transfer"),
        _ => None,
    };
    if job_method.is_some()
        || err_disable_path.is_some()
        || dis_when.is_some()
        || tone_path.is_some()
        || active_when_path.is_some()
    {
        let c_memo = ctx.clone();
        let track_fast = tone_path.as_deref().is_some_and(path_needs_fast_link)
            || active_when_path
                .as_deref()
                .is_some_and(path_needs_fast_link)
            || dis_when
                .as_ref()
                .and_then(|d| d["path"].as_str())
                .is_some_and(path_needs_fast_link);
        let btn_state_memo = computed(move || {
            with_tracked_data(&c_memo, track_fast, false, |dc| {
                let err_dis = err_disable_path
                    .as_deref()
                    .is_some_and(|ep| dc.resolve(ep).as_u64().unwrap_or(0) > 0);
                let cond_dis = dis_when.as_ref().is_some_and(|cond| dc.eval_when(cond));
                let disabled = err_dis || cond_dis;
                let dt = tone_path
                    .as_deref()
                    .and_then(|tp| dc.resolve(tp).as_str().map(str::to_owned))
                    .map(|s| parse_btn_tone(Some(&s)))
                    .unwrap_or(base_tone);
                let act = active_when_path
                    .as_deref()
                    .is_some_and(|ap| dc.resolve(ap).as_bool() == Some(true));
                (disabled, dt, act)
            })
        });
        let c = ctx.clone();
        let ic = icon.map(str::to_owned);
        let fixed_w = (!flex_fill)
            .then(|| {
                active_lbl.as_deref().map(|al| {
                    estimate_action_btn_width(
                        &[&raw_lbl, al],
                        icon.is_some() || active_icon.is_some(),
                        compact_pad,
                    )
                })
            })
            .flatten();
        return dynamic(move || {
            let (is_disabled, dyn_tone, is_active) = btn_state_memo.get();
            let job = job_method.and_then(|_| c.active_job.get());
            let running = job_method
                .is_some_and(|method| c.job_progress.get().is_some_and(|p| p.method == method));
            let eff_lbl = if running
                && !matches!(
                    job_method,
                    Some("project.build" | "project.generate" | "update.transfer")
                ) {
                job.clone().unwrap_or_else(|| raw_lbl.clone())
            } else if is_active {
                active_lbl.clone().unwrap_or_else(|| raw_lbl.clone())
            } else {
                raw_lbl.clone()
            };
            let eff_ic = if is_active {
                active_icon.as_deref().or(ic.as_deref())
            } else {
                ic.as_deref()
            };
            let eff_tone = if is_active {
                active_tone.unwrap_or(dyn_tone)
            } else {
                dyn_tone
            };
            let c_act = c.clone();
            let act_cp = if is_active {
                on_active_click.as_ref().unwrap_or(&on_click)
            } else {
                &on_click
            }
            .clone();
            if let Some(w) = fixed_w {
                action_btn_fixed_opts(
                    w,
                    eff_lbl,
                    eff_ic,
                    eff_tone,
                    is_disabled || job.is_some(),
                    compact_pad,
                    None,
                    move || c_act.execute_action(&act_cp, Value::Null, None),
                )
            } else {
                action_btn_flex(
                    eff_lbl,
                    eff_ic,
                    eff_tone,
                    is_disabled || job.is_some(),
                    flex_fill,
                    compact_pad,
                    move || c_act.execute_action(&act_cp, Value::Null, None),
                )
            }
        })
        .into_element();
    }

    let c = ctx.clone();
    action_btn_flex(
        raw_lbl,
        icon,
        base_tone,
        false,
        flex_fill,
        compact_pad,
        move || {
            c.execute_action(&on_click, Value::Null, None);
        },
    )
}

pub(super) fn render_action_row_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut row = view().flex().flex_row().flex_wrap().items_center().gap_2();
    if let Some(btns) = block["buttons"].as_array() {
        for b in btns {
            row = row.child(render_button_spec(ctx, b));
        }
    }
    row.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct FlashButtonProps {}

    #[component]
    fn FlashButtonFixture(_props: FlashButtonProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let _ = ctx.start_job("update.transfer", "job:flash", "正在烧录固件...");
        render_button_spec(
            &ctx,
            &json!({
                "label": "烧录固件",
                "icon": "download",
                "tone": "primary",
                "onClick": {
                    "action": "invoke",
                    "service": "rtlink",
                    "method": "update.transfer",
                    "params": {}
                }
            }),
        )
    }

    #[test]
    fn flash_button_keeps_label_unchanged_while_flashing() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(320.0), px(80.0)));
        core.mount_root(&Root::new::<FlashButtonFixture>(FlashButtonProps::default));
        let batch = core.commit().unwrap();
        let texts: Vec<&str> = batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            texts.contains(&"烧录固件"),
            "expected static flash label, got {texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t.contains("正在烧录")),
            "flash button label should not change while flashing: {texts:?}"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ActionStabilityProps {}

    #[component]
    fn ActionStabilityFixture(
        _props: ActionStabilityProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let _ = ctx.start_job("project.generate", "job:gen", "正在生成源码...");
        let c_toggle = ctx.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(view().test_id("toggle-edit-flash").on_press(move || {
                c_toggle.ui_state.set(Rc::new(json!({"edit_flash": true})));
            }))
            .child(render_button_spec(
                &ctx,
                &json!({
                    "label": "仅生成源码",
                    "icon": "code",
                    "tone": "outline",
                    "onClick": {"action": "project_generate"}
                }),
            ))
            .child(render_button_spec(
                &ctx,
                &json!({
                    "label": "编辑分区",
                    "icon": "sliders",
                    "tone": "ghost",
                    "activeWhenPath": "$ui/edit_flash",
                    "activeLabel": "收起",
                    "activeIcon": "check",
                    "onClick": {"action": "toggle_ui", "key": "edit_flash"}
                }),
            ))
            .child(text("尾标").text_xs())
    }

    #[test]
    fn generate_and_active_label_buttons_keep_stable_width() {
        use nsh_core::{EventKind, EventPayload, PressEvent};
        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.0), px(80.0)));
        core.mount_root(&Root::new::<ActionStabilityFixture>(
            ActionStabilityProps::default,
        ));
        let mut items = core.commit().unwrap().items;
        let texts: Vec<&str> = items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"仅生成源码"), "got {texts:?}");
        assert!(
            !texts.iter().any(|t| t.contains("正在生成")),
            "generate button should keep static label while running: {texts:?}"
        );

        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("toggle-edit-flash") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();
        let tail_x = |core: &Core<ApproxTextEngine>, items: &[MountItem]| {
            let id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == "尾标" && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap();
            core.measure(id).unwrap().page.x.0
        };
        let before = tail_x(&core, &items);
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            items.extend(batch.items);
        }
        let after = tail_x(&core, &items);
        assert!(
            (before - after).abs() < 0.5,
            "activeLabel toggle shifted trailing element from {before} to {after}"
        );
    }
}
