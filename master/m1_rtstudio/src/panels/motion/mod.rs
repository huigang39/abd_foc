use super::*;
use crate::ui::{
    canvas_plot::{
        TrajectoryPreviewCurve, WavePreviewCurve, paint_multi_waveform_preview_canvas,
        paint_trajectory_preview_canvas,
    },
    format::format_range_bounds,
    state::{live_switch, sdo},
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, Segment, action_btn, action_btn_flex, choice_bar_reactive,
        dropdown_select_plain_with_commit, readonly_dropdown, section_card, segment_tabs,
        tabs_bar_reactive, toggle_reactive, value_slider_box_opts,
        value_slider_box_with_commit_mode,
    },
};
use nsh_base::button;
use nsh_core::element::canvas;

mod manual;
mod model;
mod switches;
mod trajectory;
mod tuning;
mod waveform;
use model::MotionMeta;
pub(crate) use trajectory::fast_snapshot as trajectory_fast_snapshot;

pub(super) fn render(ctx: &StudioCtx, block: &Value) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_3()
        .child(command_card(ctx, switches::configs(block)))
        .child(tuning::panel(ctx, &block["tuning"]))
        .into_element()
}

fn reset_command(ctx: &StudioCtx, selected_mode: Option<Value>) {
    let state = ctx.link_fast.get_untracked();
    if let Some(ref next) = selected_mode
        && crate::ui::widgets::values_loose_eq(next, &state["effectiveMode"])
    {
        return;
    }
    ctx.call_rtlink(
        "pdo.zero",
        json!({"expectedMode":state["effectiveMode"], "deviceSessionId":state["deviceSessionId"],
               "mode":selected_mode}),
        None,
    );
}

fn command_card(ctx: &StudioCtx, switches: Vec<Value>) -> AnyElement {
    let input_mode = ctx.motion_input_mode;
    let wave_ch = ctx.motion_wave_channel;
    let draft = manual::Draft::new();
    let wave_draft = waveform::WaveformDraft::new();
    let traj_draft = trajectory::TrajectoryDraft::new();
    let preview_w = signal(240.0_f32);

    let fast = ctx.link_fast;
    let full = ctx.link_full;
    let reset = computed(move || {
        let state = fast.get();
        (
            state["connected"] == true,
            state["deviceSessionId"].as_i64(),
            state["effectiveMode"].as_i64(),
            state["motionResetRevision"].as_u64(),
            state["commandShaft"]
                .as_str()
                .unwrap_or("output")
                .to_owned(),
        )
    });
    let last_shaft = std::cell::RefCell::new(
        fast.get_untracked()["commandShaft"]
            .as_str()
            .unwrap_or("output")
            .to_owned(),
    );
    effect(move || {
        let (connected, _, _, _, shaft) = reset.get();
        let shaft_changed = {
            let mut prev = last_shaft.borrow_mut();
            let changed = *prev != shaft;
            *prev = shaft;
            changed
        };
        if connected || shaft_changed {
            draft.sync(&fast.get_untracked()["rxpdoValues"]);
        }
    });
    {
        let live_cmd_key = computed(move || {
            let s = fast.get();
            let rx = &s["rxpdoValues"];
            let bits = |k: &str| rx[k].as_f64().filter(|v| v.is_finite()).map(f64::to_bits);
            let ramp_run = s["manualRamp"]["running"] == true;
            let ramp_bits = ramp_run
                .then(|| s["manualRamp"]["durationS"].as_f64())
                .flatten()
                .filter(|v| v.is_finite())
                .map(f64::to_bits);
            (
                s["connected"] == true,
                s["waveforms"]["running"] == true || s["trajectory"]["running"] == true,
                [
                    bits("target"),
                    bits("velocity_ff"),
                    bits("torque_ff"),
                    bits("id_target"),
                ],
                ramp_bits,
            )
        });
        let init_fast = fast.get_untracked();
        let init_rx = &init_fast["rxpdoValues"];
        let prev_cmd = std::cell::RefCell::new([
            init_rx["target"].as_f64().filter(|v| v.is_finite()),
            init_rx["velocity_ff"].as_f64().filter(|v| v.is_finite()),
            init_rx["torque_ff"].as_f64().filter(|v| v.is_finite()),
            Some(
                init_rx["id_target"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0),
            ),
        ]);
        let prev_ramp = std::cell::RefCell::new(None::<f64>);
        effect(move || {
            let (is_conn, exc_running, _, _) = live_cmd_key.get();
            if !is_conn {
                *prev_cmd.borrow_mut() = [None, None, None, None];
                *prev_ramp.borrow_mut() = None;
                return;
            }
            let s = fast.get_untracked();
            let active_ramp_s = (s["manualRamp"]["running"] == true)
                .then(|| s["manualRamp"]["durationS"].as_f64())
                .flatten();
            draft.sync_live_change(
                &mut prev_cmd.borrow_mut(),
                &mut prev_ramp.borrow_mut(),
                exc_running,
                &s["rxpdoValues"],
                active_ramp_s,
            );
        });
    }
    let connected = computed(move || fast.get()["connected"] == true);
    let fast_meta_key = computed(move || {
        let s = fast.get();
        (
            s["connected"] == true,
            (
                s["effectiveMode"].clone(),
                s["commandShaft"].as_str().unwrap_or("output").to_owned(),
                s["reducerRatio"].as_f64().map(f64::to_bits),
                s["targetUnit"].as_str().unwrap_or("").to_owned(),
                s["targetMax"].as_f64().map(f64::to_bits),
                s["targetBounds"].clone(),
                s["modeHasVelFf"].as_bool(),
                s["modeHasTrqFf"].as_bool(),
                s["modeHasId"].as_bool(),
                s["effortUnit"].as_str().unwrap_or("").to_owned(),
                s["effortFfLabel"].as_str().unwrap_or("").to_owned(),
            ),
            (
                s["velSpan"].as_f64().map(f64::to_bits),
                s["velBounds"].clone(),
                s["effortSpan"].as_f64().map(f64::to_bits),
                s["effortBounds"].clone(),
                s["idSpan"].as_f64().map(f64::to_bits),
                s["idBounds"].clone(),
                s["waveforms"].clone(),
                s["trajectory"]["running"].as_bool(),
            ),
        )
    });
    let meta_memo = computed(move || {
        let (is_conn, ..) = fast_meta_key.get();
        Rc::new(MotionMeta::read_live(
            &full.get(),
            &fast.get_untracked(),
            is_conn,
        ))
    });
    {
        let init_meta = meta_memo.get_untracked();
        wave_draft.reset_from(&init_meta.waveforms);
        traj_draft.reset_from(&init_meta.trajectory);
    }
    {
        let wave_cfg_snapshot = |wf: &Value| {
            json!({
                "target": wf["target"],
                "velocityFf": wf["velocityFf"],
                "torqueFf": wf["torqueFf"],
            })
        };
        let traj_cfg_snapshot = |tr: &Value| {
            json!({
                "loaded": tr["loaded"] == true,
                "fileName": tr["fileName"].as_str().unwrap_or(""),
                "loopEnabled": tr["loopEnabled"] == true,
                "interp": tr["interp"].as_str().unwrap_or("linear"),
                "channels": tr["channels"],
            })
        };
        let init_m = meta_memo.get_untracked();
        let last_wave_cfg = std::cell::RefCell::new(wave_cfg_snapshot(&init_m.waveforms));
        let last_traj_cfg = std::cell::RefCell::new(traj_cfg_snapshot(&init_m.trajectory));
        effect(move || {
            let m = meta_memo.get();
            let cur_wave = wave_cfg_snapshot(&m.waveforms);
            let wave_changed = {
                let mut prev = last_wave_cfg.borrow_mut();
                let changed = *prev != cur_wave;
                *prev = cur_wave;
                changed
            };
            if wave_changed {
                wave_draft.reset_from(&m.waveforms);
            } else if !wave_draft.edited.get_untracked() {
                wave_draft.sync_keep_flag(&m.waveforms);
            }

            let cur_traj = traj_cfg_snapshot(&m.trajectory);
            let traj_changed = {
                let mut prev = last_traj_cfg.borrow_mut();
                let changed = *prev != cur_traj;
                *prev = cur_traj;
                changed
            };
            if traj_changed {
                traj_draft.reset_from(&m.trajectory);
            } else if !traj_draft.edited.get_untracked() {
                traj_draft.sync_keep_flag(&m.trajectory);
            }
        });
    }
    {
        let last_reset_key = std::cell::RefCell::new(reset.get_untracked());
        effect(move || {
            let cur = reset.get();
            let changed = {
                let mut prev = last_reset_key.borrow_mut();
                let diff = *prev != cur;
                *prev = cur;
                diff
            };
            if changed {
                let m = meta_memo.get_untracked();
                wave_draft.reset_from(&m.waveforms);
                traj_draft.reset_from(&m.trajectory);
            }
        });
    }
    let mode_ctrl_memo = computed(move || {
        let m = meta_memo.get();
        (m.is_conn, m.eff_mode.clone(), m.mode_opts.clone())
    });

    let shaft_memo = computed(move || meta_memo.get().command_shaft.clone());
    let shaft_tip_memo = computed(move || {
        let m = meta_memo.get();
        let ratio_txt = crate::ui::format::format_smart_num(m.reducer_ratio);
        let shaft_lbl = if m.command_shaft == "motor" {
            "电机轴"
        } else {
            "输出轴"
        };
        format!("指令参考轴: {shaft_lbl} (减速比 {ratio_txt}:1)")
    });
    let c_shaft = ctx.clone();
    let shaft_ctrl = view()
        .test_id("motion-command-shaft")
        .child(choice_bar_reactive(
            move || shaft_memo.get(),
            &[("output", "输出轴"), ("motor", "电机轴")],
            true,
            false,
            move |next| {
                if shaft_memo.get_untracked() != next {
                    c_shaft.call_rtlink("pdo.set_shaft", json!({"shaft": next}), None);
                }
            },
        ))
        .tooltip(dynamic(move || {
            let msg = shaft_tip_memo.get();
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(text(msg).text_xs().text_color(pal::TEXT_PRIMARY))
                .into_element()
        }))
        .into_element();

    let c_zero = ctx.clone();
    let zero_ctrl = dynamic(move || {
        let is_conn = connected.get();
        let c_z = c_zero.clone();
        action_btn(
            "归零",
            Some("target"),
            BtnTone::Outline,
            !is_conn,
            move || reset_command(&c_z, None),
        )
    })
    .into_element();

    let hdr_right = Some(
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(shaft_ctrl)
            .child(zero_ctrl)
            .into_element(),
    );

    let c_mode_wrap = ctx.clone();
    let mode_ctrl = dynamic(move || {
        let (is_conn, eff_mode, mode_opts) = mode_ctrl_memo.get();
        if !is_conn {
            readonly_dropdown(&eff_mode, &mode_opts, "选择控制模式", 0.)
        } else {
            let c_mode = c_mode_wrap.clone();
            dropdown_select_plain_with_commit(
                &eff_mode,
                &mode_opts,
                "选择控制模式",
                0.0,
                false,
                move |v| {
                    reset_command(&c_mode, Some(v));
                },
            )
        }
    });

    let mode_field = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_2()
                .child(
                    text("控制模式")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(switches::render_row(ctx, &switches)),
        )
        .child(mode_ctrl);

    let is_asc = computed(move || meta_memo.get().is_asc);
    let fast_tabs = fast;
    let mode_tabs = dynamic(move || {
        if is_asc.get() {
            return view().into_element();
        }
        let f_man = fast_tabs;
        let f_wave = fast_tabs;
        let f_traj = fast_tabs;
        let items = vec![
            Segment::new(
                "manual",
                "手动",
                crate::ui::theme::tab_icon("manual"),
                false,
            )
            .with_dot(move || f_man.get()["manualRamp"]["running"] == true),
            Segment::new(
                "waveform",
                "波形",
                crate::ui::theme::tab_icon("waveform"),
                false,
            )
            .with_dot(move || f_wave.get()["waveforms"]["running"] == true),
            Segment::new(
                "trajectory",
                "轨迹",
                crate::ui::theme::tab_icon("trajectory"),
                false,
            )
            .with_dot(move || f_traj.get()["trajectory"]["running"] == true),
        ];
        segment_tabs(
            move || input_mode.get(),
            items,
            false,
            true,
            false,
            move |m| input_mode.set(m),
        )
    });

    let c_body = ctx.clone();
    let active_sub_mode = computed(move || {
        if is_asc.get() {
            "manual"
        } else {
            match input_mode.get().as_str() {
                "waveform" => "waveform",
                "trajectory" => "trajectory",
                _ => "manual",
            }
        }
    });
    let sub_body = dynamic(move || {
        let mode = active_sub_mode.get();
        let inner = match mode {
            "waveform" => waveform::render(
                &c_body,
                meta_memo,
                wave_ch,
                preview_w,
                wave_draft,
                draft.id_target,
            ),
            "trajectory" => trajectory::render(
                &c_body,
                meta_memo,
                wave_ch,
                preview_w,
                traj_draft,
                draft.id_target,
            ),
            _ => {
                let c_man = c_body.clone();
                dynamic(move || manual::render(&c_man, &meta_memo.get(), draft)).into_element()
            }
        };
        view()
            .key(mode)
            .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
            .flex()
            .flex_col()
            .w_full()
            .child(inner)
            .into_element()
    });

    let body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_3()
        .child(mode_field)
        .child(mode_tabs)
        .child(sub_body)
        .into_element();

    section_card("指令", "", hdr_right, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
        element::Root,
    };

    type MotionStep = Box<dyn FnOnce(&StudioCtx)>;
    thread_local! {
        static MOTION_STEP: std::cell::RefCell<Option<MotionStep>> =
            const { std::cell::RefCell::new(None) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct MotionLayoutTestProps {}

    #[component]
    fn MotionLayoutFixture(_props: MotionLayoutTestProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let doc = crate::ui::workbench::load_repo_workbench();
        let ctx = StudioCtx::new_headless(doc, true);
        ctx.motion_input_mode.set("waveform".into());
        let mut state = json!({
            "connected": true,
            "deviceSessionId": 1,
            "effectiveMode": 9,
            "modeOptions": [
                {"value": 9, "label": "CSV", "note": "周期同步速度", "quantity": "velocity", "unit": "rad/s"}
            ],
            "targetUnit": "rad/s",
            "targetMax": 50.0,
            "targetBounds": [-50.0, 50.0],
            "modeHasVelFf": false,
            "modeHasTrqFf": true,
            "effortUnit": "A",
            "effortFfLabel": "前馈电流",
            "effortSpan": 30.0,
            "effortBounds": [-30.0, 30.0],
            "waveforms": {
                "running": false,
                "target": {"shape": "square", "amplitude": 10.0, "offset": 0.0, "frequencyHz": 1.5, "dutyPct": 50.0, "phaseDeg": 0.0},
                "velocityFf": {"shape": "sine", "amplitude": 0.0, "offset": 0.0, "frequencyHz": 1.0, "dutyPct": 50.0, "phaseDeg": 0.0},
                "torqueFf": {"shape": "sine", "amplitude": 0.0, "offset": 0.0, "frequencyHz": 1.0, "dutyPct": 50.0, "phaseDeg": 0.0}
            },
            "trajectory": {
                "loaded": true,
                "running": false,
                "fileName": "demo.csv",
                "pointCount": 120,
                "durationS": 1.2,
                "estimatedRateHz": 100.0,
                "loopEnabled": false,
                "interp": "linear",
                "timeColumn": "t",
                "timeOptions": [{"value": "t", "label": "t"}],
                "numericColumns": ["cmd_v", "cmd_iq"],
                "channels": {
                    "target": {"enabled": true, "column": "cmd_v", "unit": "rad/s", "unitOptions": ["rad/s", "rpm"], "scale": 1.0, "offset": 0.0, "preview": [[0.0, 0.0], [1.2, 5.0]]},
                    "velocityFf": {"enabled": false, "column": "", "unit": "rad/s", "unitOptions": ["rad/s"], "scale": 1.0, "offset": 0.0, "preview": []},
                    "torqueFf": {"enabled": false, "column": "", "unit": "A", "unitOptions": ["A"], "scale": 1.0, "offset": 0.0, "preview": []}
                }
            }
        });
        state["modeHasId"] = json!(true);
        state["idSpan"] = json!(10.0);
        state["idBounds"] = json!([-30.0, 30.0]);
        ctx.link_full.set(Rc::new(state.clone()));
        ctx.link_fast.set(Rc::new(state));
        let c_driver = ctx.clone();
        view()
            .flex()
            .flex_col()
            .w(px(360.0))
            .child(view().test_id("motion-step-driver").on_press(move || {
                if let Some(step) = MOTION_STEP.with(|slot| slot.borrow_mut().take()) {
                    step(&c_driver);
                }
            }))
            .child(command_card(&ctx, Vec::new()))
    }

    #[test]
    fn waveform_and_trajectory_keep_button_height_and_preserve_tab_nodes_on_switch() {
        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(900.0)));
        core.mount_root(&Root::new::<MotionLayoutFixture>(
            MotionLayoutTestProps::default,
        ));
        let mut items = core.commit().expect("initial motion mount").items;

        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("motion-step-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver");

        let find_text_id =
            |core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str| -> Option<NodeId> {
                items.iter().rev().find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == needle && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
            };

        let parent_of = |items: &[MountItem], child_id: NodeId| -> NodeId {
            items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Insert {
                        parent: p, child, ..
                    } if *child == child_id => Some(*p),
                    _ => None,
                })
                .expect("parent")
        };

        assert!(
            find_text_id(&core, &items, "关闭").is_none(),
            "waveform type strip must not contain Off button"
        );
        for lbl in [
            "输出轴",
            "电机轴",
            "正弦波",
            "方波",
            "三角波",
            "占空比",
            "相位",
            "下发指令",
            "d 轴电流 (加热)",
        ] {
            assert!(
                find_text_id(&core, &items, lbl).is_some(),
                "missing expected label {lbl}"
            );
        }

        let phase_lbl_id = find_text_id(&core, &items, "相位").unwrap();
        let phase_hdr_id = parent_of(&items, phase_lbl_id);
        let phase_box_id = parent_of(&items, phase_hdr_id);
        let phase_bounds = core.measure(phase_box_id).unwrap();

        let send_txt_id = find_text_id(&core, &items, "下发指令").unwrap();
        let send_row_id = parent_of(&items, send_txt_id);
        let send_btn_id = parent_of(&items, send_row_id);
        let send_bounds = core.measure(send_btn_id).unwrap();

        assert!(
            (send_bounds.frame.size.height.0 - 28.0).abs() < 0.5,
            "command button height must stay 28px, got {}",
            send_bounds.frame.size.height.0
        );
        let phase_bottom = phase_bounds.page.y.0 + phase_bounds.frame.size.height.0;
        assert!(
            phase_bottom <= send_bounds.page.y.0 + 0.5,
            "phase slider bottom ({phase_bottom}) must not overlap command button top ({})",
            send_bounds.page.y.0
        );

        let sine_id_before = find_text_id(&core, &items, "正弦波").unwrap();
        let target_tab_before = find_text_id(&core, &items, "目标速度").unwrap();

        let run_step =
            |core: &mut Core<ApproxTextEngine>, items: &mut Vec<MountItem>, f: MotionStep| {
                MOTION_STEP.with(|slot| *slot.borrow_mut() = Some(f));
                assert!(core.component_event(
                    driver,
                    EventKind::Press,
                    &EventPayload::Press(PressEvent::default()),
                ));
                if let Some(batch) = core.commit() {
                    items.extend(batch.items);
                }
            };

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                ctx.motion_wave_channel.set("torqueFf".into());
            }),
        );
        assert_eq!(
            find_text_id(&core, &items, "目标速度"),
            Some(target_tab_before),
            "switching waveform channel must keep channel tabs mounted for spring animation"
        );
        assert_eq!(
            find_text_id(&core, &items, "正弦波"),
            Some(sine_id_before),
            "switching waveform channel must keep shape choice bar mounted for spring animation"
        );

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                ctx.motion_input_mode.set("trajectory".into());
            }),
        );
        let once_before = find_text_id(&core, &items, "单次").expect("trajectory playback strip");
        let linear_before = find_text_id(&core, &items, "线性").expect("trajectory interp strip");
        let traj_target_before =
            find_text_id(&core, &items, "目标速度").expect("trajectory channel tabs");
        let traj_send_txt = find_text_id(&core, &items, "下发指令").unwrap();
        let traj_send_btn = parent_of(&items, parent_of(&items, traj_send_txt));
        let traj_btn_h = core.measure(traj_send_btn).unwrap().frame.size.height.0;
        assert!(
            (traj_btn_h - 28.0).abs() < 0.5,
            "trajectory command button height must stay 28px, got {traj_btn_h}"
        );
        assert!(
            find_text_id(&core, &items, "清零").is_none(),
            "d-axis current field must not show clear button"
        );
        let traj_id_lbl = find_text_id(&core, &items, "d 轴电流 (加热)").unwrap();
        let traj_id_y = core.measure(traj_id_lbl).unwrap().page.y.0;
        let traj_btn_y = core.measure(traj_send_btn).unwrap().page.y.0;
        assert!(
            traj_id_y < traj_btn_y,
            "d-axis current field must appear above dispatch button"
        );

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                ctx.motion_wave_channel.set("target".into());
                let mut full = (*ctx.link_full.get_untracked()).clone();
                full["trajectory"]["loopEnabled"] = json!(true);
                full["trajectory"]["interp"] = json!("step");
                ctx.link_full.set(Rc::new(full.clone()));
                ctx.link_fast.set(Rc::new(full));
            }),
        );
        assert_eq!(
            find_text_id(&core, &items, "单次"),
            Some(once_before),
            "toggling trajectory loop mode must not recreate playback choice strip"
        );
        assert_eq!(
            find_text_id(&core, &items, "线性"),
            Some(linear_before),
            "toggling trajectory interpolation must not recreate interp choice strip"
        );
        assert_eq!(
            find_text_id(&core, &items, "目标速度"),
            Some(traj_target_before),
            "switching trajectory channel must not recreate channel tabs"
        );

        let is_btn_disabled = |items: &[MountItem], btn_id: NodeId| -> bool {
            items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::ViewProps { id, props } if *id == btn_id => {
                        Some(props.accessibility.state.disabled)
                    }
                    _ => None,
                })
                .unwrap_or(false)
        };

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                ctx.motion_input_mode.set("manual".into());
                let mut full = (*ctx.link_full.get_untracked()).clone();
                full["rxpdoValues"] =
                    json!({"target": 0.0, "velocity_ff": 0.0, "torque_ff": 0.0, "id_target": 0.0});
                full["waveforms"]["running"] = json!(false);
                full["trajectory"]["running"] = json!(false);
                ctx.link_full.set(Rc::new(full.clone()));
                ctx.link_fast.set(Rc::new(full));
            }),
        );
        let manual_send_idle = parent_of(
            &items,
            parent_of(&items, find_text_id(&core, &items, "下发指令").unwrap()),
        );
        assert!(
            is_btn_disabled(&items, manual_send_idle),
            "manual dispatch button stays disabled when idle and unchanged"
        );

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                let mut fast = (*ctx.link_fast.get_untracked()).clone();
                fast["waveforms"]["running"] = json!(true);
                ctx.link_fast.set(Rc::new(fast));
            }),
        );
        let manual_send_wave = parent_of(
            &items,
            parent_of(&items, find_text_id(&core, &items, "下发指令").unwrap()),
        );
        assert!(
            !is_btn_disabled(&items, manual_send_wave),
            "manual dispatch button must be enabled while waveform is running"
        );

        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                let mut fast = (*ctx.link_fast.get_untracked()).clone();
                fast["waveforms"]["running"] = json!(false);
                fast["trajectory"]["running"] = json!(true);
                ctx.link_fast.set(Rc::new(fast));
            }),
        );
        let manual_send_traj = parent_of(
            &items,
            parent_of(&items, find_text_id(&core, &items, "下发指令").unwrap()),
        );
        assert!(
            !is_btn_disabled(&items, manual_send_traj),
            "manual dispatch button must be enabled while trajectory is running"
        );

        let items_len_before = items.len();
        run_step(
            &mut core,
            &mut items,
            Box::new(|ctx| {
                let mut fast = (*ctx.link_fast.get_untracked()).clone();
                fast["trajectory"]["running"] = json!(false);
                fast["rxpdoValues"]["target"] = json!(18.5);
                ctx.link_fast.set(Rc::new(fast));
            }),
        );
        assert!(
            items.len() > items_len_before,
            "manual target slider canvas must repaint on external rxpdoValues update"
        );
        let manual_send_synced = parent_of(
            &items,
            parent_of(&items, find_text_id(&core, &items, "下发指令").unwrap()),
        );
        assert!(
            is_btn_disabled(&items, manual_send_synced),
            "manual dispatch button must stay clean after syncing remote target value"
        );
    }

    #[test]
    fn manual_draft_follows_remote_live_updates_without_clobbering_staged_or_dragging_edits() {
        crate::install();

        #[component]
        fn DraftSyncProbe(_props: MotionLayoutTestProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let draft = manual::Draft::new();
            let mut prev_cmd = [Some(0.0), Some(0.0), Some(0.0), Some(0.0)];
            let mut prev_ramp = None;

            draft.sync_live_change(
                &mut prev_cmd,
                &mut prev_ramp,
                false,
                &json!({"target": 18.5, "velocity_ff": 1.25, "torque_ff": -2.5, "id_target": 3.0}),
                Some(2.0),
            );
            assert!((draft.target.value.get_untracked() - 18.5).abs() < 1e-9);
            assert!((draft.id_target.value.get_untracked() - 3.0).abs() < 1e-9);

            draft.target.value.set(24.0);
            draft.sync_live_change(
                &mut prev_cmd,
                &mut prev_ramp,
                false,
                &json!({"target": 18.5, "velocity_ff": 1.25, "torque_ff": -2.5, "id_target": 3.0}),
                Some(2.0),
            );
            assert!(
                (draft.target.value.get_untracked() - 24.0).abs() < 1e-9,
                "staged local target edit must survive unchanged telemetry ticks"
            );

            view()
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(200.0), px(200.0)));
        core.mount_root(&Root::new::<DraftSyncProbe>(MotionLayoutTestProps::default));
        let _ = core.commit();
    }
}
