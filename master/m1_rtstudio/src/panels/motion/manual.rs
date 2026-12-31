use super::*;

#[derive(Clone, Copy)]
pub(super) struct Input {
    pub(super) value: Signal<f64>,
    interacting: Signal<bool>,
}

impl Input {
    fn new() -> Self {
        Self {
            value: signal(0.),
            interacting: signal(false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn field(
        self,
        label: &str,
        native_span: f64,
        native_unit: &str,
        bounds: Option<(f64, f64)>,
        units: crate::ui::state::DisplayUnits,
        height: f32,
        disabled: bool,
    ) -> AnyElement {
        let (disp_unit, scale) = units.convert_unit(native_unit);
        let native_u = native_unit.to_owned();
        let disp_span = (native_span * scale).max(1e-3);
        let min_disp = bounds.map(|(lo, _)| lo * scale);
        let max_disp = bounds.map(|(_, hi)| hi * scale);
        let default_max_disp = bounds
            .filter(|(lo, hi)| *lo < 0.0 && *hi > 0.0)
            .map(|(_, hi)| disp_span.min((hi * scale).max(1e-3)));
        let disp_value = signal(units.from_native(&native_u, self.value.get_untracked()));
        let sync_u = native_u.clone();
        effect(move || {
            let next_native = self.value.get();
            if (units.to_native(&sync_u, disp_value.get_untracked()) - next_native).abs() > 1e-9 {
                disp_value.set(units.from_native(&sync_u, next_native));
            }
        });
        let commit_u = native_u;
        let slider = value_slider_box_opts(
            disp_value,
            self.interacting,
            computed(move || disp_span),
            min_disp,
            max_disp,
            default_max_disp,
            height,
            disabled,
            computed(move || disp_unit.clone()),
            move |v| {
                disp_value.set(v);
                let mut native = units.to_native(&commit_u, v);
                if let Some((lo, hi)) = bounds {
                    native = native.clamp(lo, hi);
                }
                self.value.set(native);
            },
        );
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text(label.to_owned())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(slider)
            .into_element()
    }

    fn ramp_field(self, height: f32, disabled: bool) -> AnyElement {
        let disp_value = signal(self.value.get_untracked().clamp(0.0, 3600.0));
        effect(move || {
            let next = self.value.get().clamp(0.0, 3600.0);
            if (disp_value.get_untracked() - next).abs() > 1e-9 {
                disp_value.set(next);
            }
        });
        let slider = value_slider_box_opts(
            disp_value,
            self.interacting,
            computed(|| 10.0),
            Some(0.0),
            Some(3600.0),
            Some(10.0),
            height,
            disabled,
            computed(|| "s".to_owned()),
            move |v| {
                let clamped = v.clamp(0.0, 3600.0);
                disp_value.set(clamped);
                self.value.set(clamped);
            },
        );
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text("斜坡")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(slider)
            .into_element()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    pub(super) target: Input,
    velocity: Input,
    effort: Input,
    pub(super) id_target: Input,
    ramp: Input,
}

impl Draft {
    pub fn new() -> Self {
        Self {
            target: Input::new(),
            velocity: Input::new(),
            effort: Input::new(),
            id_target: Input::new(),
            ramp: Input::new(),
        }
    }
    pub fn sync(self, command: &Value) {
        for (input, key) in [
            (self.target, "target"),
            (self.velocity, "velocity_ff"),
            (self.effort, "torque_ff"),
        ] {
            if let Some(v) = command[key].as_f64().filter(|v| v.is_finite()) {
                input.value.set(v);
            }
        }
        let id_v = command["id_target"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        self.id_target.value.set(id_v);
    }

    pub fn sync_live_change(
        self,
        prev_cmd: &mut [Option<f64>; 4],
        prev_ramp_s: &mut Option<f64>,
        exc_running: bool,
        command: &Value,
        active_ramp_s: Option<f64>,
    ) {
        let read_opt = |key: &str| command[key].as_f64().filter(|v| v.is_finite());
        let cur_cmd = [
            read_opt("target"),
            read_opt("velocity_ff"),
            read_opt("torque_ff"),
            Some(read_opt("id_target").unwrap_or(0.0)),
        ];
        for (idx, input) in [self.target, self.velocity, self.effort, self.id_target]
            .into_iter()
            .enumerate()
        {
            if exc_running && idx < 3 {
                prev_cmd[idx] = None;
                continue;
            }
            if let Some(next) = cur_cmd[idx] {
                let changed = prev_cmd[idx].is_none_or(|p| (p - next).abs() > 1e-9);
                prev_cmd[idx] = Some(next);
                if changed
                    && !input.interacting.get_untracked()
                    && (input.value.get_untracked() - next).abs() > 1e-9
                {
                    input.value.set(next);
                }
            }
        }
        if let Some(r_s) = active_ramp_s.filter(|v| v.is_finite() && *v > 1e-6) {
            let r_clamped = r_s.clamp(0.0, 3600.0);
            let changed = prev_ramp_s.is_none_or(|p| (p - r_clamped).abs() > 1e-9);
            *prev_ramp_s = Some(r_clamped);
            if changed
                && !self.ramp.interacting.get_untracked()
                && (self.ramp.value.get_untracked() - r_clamped).abs() > 1e-9
            {
                self.ramp.value.set(r_clamped);
            }
        } else {
            *prev_ramp_s = None;
        }
    }
}

pub(super) fn render(ctx: &StudioCtx, meta: &MotionMeta, draft: Draft) -> AnyElement {
    let units = ctx.display_units.get();
    let is_conn = meta.is_conn;
    let is_asc = meta.is_asc;
    let has_vel_ff = meta.has_vel_ff;
    let has_trq_ff = meta.has_trq_ff;
    let has_id = meta.has_id;
    let mut manual_col = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(draft.target.field(
            &meta.target_name,
            meta.target_max,
            &meta.target_unit,
            meta.target_bounds,
            units,
            34.,
            !is_conn,
        ));
    if has_vel_ff {
        manual_col = manual_col.child(draft.velocity.field(
            "前馈速度",
            meta.vel_span,
            "rad/s",
            meta.vel_bounds,
            units,
            32.,
            !is_conn,
        ));
    }
    if has_trq_ff {
        manual_col = manual_col.child(draft.effort.field(
            &meta.effort_ff_lbl,
            meta.effort_span,
            &meta.effort_unit,
            meta.effort_bounds,
            units,
            32.,
            !is_conn,
        ));
    }
    if has_id {
        manual_col = manual_col.child(draft.id_target.field(
            "d 轴电流 (加热)",
            meta.id_span,
            "A",
            meta.id_bounds,
            units,
            32.,
            !is_conn,
        ));
    }
    if !is_asc {
        manual_col = manual_col.child(draft.ramp.ramp_field(32., !is_conn));
    }
    let fast = ctx.link_fast;
    let live_target = computed(move || {
        fast.get()["rxpdoValues"]["target"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    });
    let live_vel = computed(move || {
        fast.get()["rxpdoValues"]["velocity_ff"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    });
    let live_trq = computed(move || {
        fast.get()["rxpdoValues"]["torque_ff"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    });
    let live_id = computed(move || {
        fast.get()["rxpdoValues"]["id_target"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    });
    let ramp_running = computed(move || fast.get()["manualRamp"]["running"] == true);
    let other_running = computed(move || {
        let f = fast.get();
        f["waveforms"]["running"] == true || f["trajectory"]["running"] == true
    });
    let dirty = computed(move || {
        (draft.target.value.get() - live_target.get()).abs() > 1e-6
            || (has_vel_ff && (draft.velocity.value.get() - live_vel.get()).abs() > 1e-6)
            || (has_trq_ff && (draft.effort.value.get() - live_trq.get()).abs() > 1e-6)
            || (has_id && (draft.id_target.value.get() - live_id.get()).abs() > 1e-6)
    });
    let c_send = ctx.clone();
    manual_col = manual_col.child(view().flex().flex_row().w_full().child(dynamic(move || {
        let c_send = c_send.clone();
        let is_dirty = dirty.get();
        let is_ramping = !is_asc && ramp_running.get();
        let takeover = !is_asc && other_running.get();
        if is_ramping && !is_dirty && !takeover {
            return action_btn_flex(
                "停止斜坡",
                Some("stop"),
                BtnTone::Danger,
                !is_conn,
                true,
                false,
                move || {
                    c_send.call_rtlink("pdo.stop_ramp", json!({}), None);
                },
            );
        }
        let disabled = !is_conn || (!is_dirty && !takeover);
        action_btn_flex(
            "下发指令",
            Some("check"),
            BtnTone::Primary,
            disabled,
            true,
            false,
            move || {
                let t = draft.target.value.get_untracked();
                let vf = if has_vel_ff {
                    draft.velocity.value.get_untracked()
                } else {
                    0.0
                };
                let qf = if has_trq_ff {
                    draft.effort.value.get_untracked()
                } else {
                    0.0
                };
                let id_a = if has_id {
                    draft.id_target.value.get_untracked()
                } else {
                    0.0
                };
                let ramp_s = if is_asc {
                    0.0
                } else {
                    draft.ramp.value.get_untracked().clamp(0.0, 3600.0)
                };
                let mut writes = serde_json::Map::new();
                writes.insert("rxpdo.target".into(), json!(t));
                writes.insert("rxpdo.velocity_ff".into(), json!(vf));
                writes.insert("rxpdo.torque_ff".into(), json!(qf));
                if has_id {
                    writes.insert("rxpdo.id_target".into(), json!(id_a));
                }
                let log_msg = if ramp_s > 1e-6 {
                    format!(
                        "斜坡下发目标与前馈 ({} s)",
                        crate::ui::format::format_smart_num(ramp_s)
                    )
                } else {
                    "下发目标与前馈".to_owned()
                };
                c_send.call_rtlink(
                    "pdo.write",
                    json!({
                        "writes": writes,
                        "rampDurationS": ramp_s,
                        "log": log_msg
                    }),
                    None,
                );
            },
        )
    })));
    manual_col.into_element()
}
