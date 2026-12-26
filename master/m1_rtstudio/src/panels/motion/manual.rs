use super::*;

#[derive(Clone, Copy)]
struct Input {
    value: Signal<f64>,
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
    fn field(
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
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    target: Input,
    velocity: Input,
    effort: Input,
}

impl Draft {
    pub fn new() -> Self {
        Self {
            target: Input::new(),
            velocity: Input::new(),
            effort: Input::new(),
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
    }
}

pub(super) fn render(ctx: &StudioCtx, meta: &MotionMeta, draft: Draft) -> AnyElement {
    let units = ctx.display_units.get();
    let is_conn = meta.is_conn;
    let has_vel_ff = meta.has_vel_ff;
    let has_trq_ff = meta.has_trq_ff;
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
            "速度前馈",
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
    let dirty = computed(move || {
        (draft.target.value.get() - live_target.get()).abs() > 1e-6
            || (has_vel_ff && (draft.velocity.value.get() - live_vel.get()).abs() > 1e-6)
            || (has_trq_ff && (draft.effort.value.get() - live_trq.get()).abs() > 1e-6)
    });
    let c_send = ctx.clone();
    manual_col = manual_col.child(dynamic(move || {
        let c_send = c_send.clone();
        let disabled = !is_conn || !dirty.get();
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
                c_send.call_rtlink(
                    "pdo.write",
                    json!({
                        "writes": {
                            "rxpdo.target": t,
                            "rxpdo.velocity_ff": vf,
                            "rxpdo.torque_ff": qf
                        },
                        "log": "下发目标与前馈"
                    }),
                    None,
                );
            },
        )
    }));
    manual_col.into_element()
}
