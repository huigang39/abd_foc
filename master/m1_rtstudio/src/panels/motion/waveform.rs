use super::*;

#[derive(Clone, Copy)]
pub(super) struct WaveChannelDraft {
    pub shape: Signal<String>,
    pub amplitude: Signal<f64>,
    pub offset: Signal<f64>,
    pub frequency_hz: Signal<f64>,
    pub duty_pct: Signal<f64>,
    pub phase_deg: Signal<f64>,
}

impl WaveChannelDraft {
    fn new(default_amp: f64) -> Self {
        Self {
            shape: signal("sine".to_owned()),
            amplitude: signal(default_amp),
            offset: signal(0.0),
            frequency_hz: signal(1.0),
            duty_pct: signal(50.0),
            phase_deg: signal(0.0),
        }
    }

    fn sync_from_json(self, wj: &Value, default_amp: f64) {
        if !wj.is_object() {
            return;
        }
        let sh = normalize_ui_shape(wj["shape"].as_str());
        if self.shape.get_untracked() != sh {
            self.shape.set(sh.to_owned());
        }
        let amp = wj["amplitude"].as_f64().unwrap_or(default_amp);
        if (self.amplitude.get_untracked() - amp).abs() > 1e-9 {
            self.amplitude.set(amp);
        }
        let off = wj["offset"].as_f64().unwrap_or(0.0);
        if (self.offset.get_untracked() - off).abs() > 1e-9 {
            self.offset.set(off);
        }
        let freq = wj["frequencyHz"].as_f64().unwrap_or(1.0);
        if (self.frequency_hz.get_untracked() - freq).abs() > 1e-9 {
            self.frequency_hz.set(freq);
        }
        let duty = wj["dutyPct"].as_f64().unwrap_or(50.0);
        if (self.duty_pct.get_untracked() - duty).abs() > 1e-9 {
            self.duty_pct.set(duty);
        }
        let phase = wj["phaseDeg"].as_f64().unwrap_or(0.0);
        if (self.phase_deg.get_untracked() - phase).abs() > 1e-9 {
            self.phase_deg.set(phase);
        }
    }

    fn matches_live(self, wj: &Value, default_amp: f64) -> bool {
        let live_sh = normalize_ui_shape(wj["shape"].as_str());
        let live_amp = wj["amplitude"].as_f64().unwrap_or(default_amp);
        let live_off = wj["offset"].as_f64().unwrap_or(0.0);
        let live_freq = wj["frequencyHz"].as_f64().unwrap_or(1.0);
        let live_duty = wj["dutyPct"].as_f64().unwrap_or(50.0);
        let live_phase = wj["phaseDeg"].as_f64().unwrap_or(0.0);
        self.shape.get() == live_sh
            && (self.amplitude.get() - live_amp).abs() <= 1e-6
            && (self.offset.get() - live_off).abs() <= 1e-6
            && (self.frequency_hz.get() - live_freq).abs() <= 1e-6
            && (self.duty_pct.get() - live_duty).abs() <= 1e-6
            && (self.phase_deg.get() - live_phase).abs() <= 1e-6
    }

    fn has_signal(self) -> bool {
        self.amplitude.get().abs() > 1e-9 || self.offset.get().abs() > 1e-9
    }

    fn to_json_untracked(self) -> Value {
        json!({
            "shape": self.shape.get_untracked(),
            "amplitude": self.amplitude.get_untracked(),
            "offset": self.offset.get_untracked(),
            "frequencyHz": self.frequency_hz.get_untracked(),
            "dutyPct": self.duty_pct.get_untracked(),
            "phaseDeg": self.phase_deg.get_untracked(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct WaveformDraft {
    pub target: WaveChannelDraft,
    pub velocity_ff: WaveChannelDraft,
    pub torque_ff: WaveChannelDraft,
    pub edited: Signal<bool>,
}

impl WaveformDraft {
    pub fn new() -> Self {
        Self {
            target: WaveChannelDraft::new(1.0),
            velocity_ff: WaveChannelDraft::new(0.0),
            torque_ff: WaveChannelDraft::new(0.0),
            edited: signal(false),
        }
    }

    pub fn channel(self, key: &str) -> WaveChannelDraft {
        match key {
            "velocityFf" => self.velocity_ff,
            "torqueFf" => self.torque_ff,
            _ => self.target,
        }
    }

    pub fn sync_keep_flag(self, waveforms: &Value) {
        self.target.sync_from_json(&waveforms["target"], 1.0);
        self.velocity_ff
            .sync_from_json(&waveforms["velocityFf"], 0.0);
        self.torque_ff.sync_from_json(&waveforms["torqueFf"], 0.0);
    }

    pub fn reset_from(self, waveforms: &Value) {
        self.sync_keep_flag(waveforms);
        if self.edited.get_untracked() {
            self.edited.set(false);
        }
    }

    pub fn is_dirty(self, meta: &MotionMeta) -> bool {
        if !self.edited.get() {
            return false;
        }
        let wf = &meta.waveforms;
        !self.target.matches_live(&wf["target"], 1.0)
            || (meta.has_vel_ff && !self.velocity_ff.matches_live(&wf["velocityFf"], 0.0))
            || (meta.has_trq_ff && !self.torque_ff.matches_live(&wf["torqueFf"], 0.0))
    }

    pub fn to_set_json_untracked(self) -> Value {
        json!({
            "log": true,
            "target": self.target.to_json_untracked(),
            "velocityFf": self.velocity_ff.to_json_untracked(),
            "torqueFf": self.torque_ff.to_json_untracked(),
        })
    }

    pub fn to_toggle_json_untracked(self, running: bool) -> Value {
        if running {
            json!({
                "running": true,
                "target": self.target.to_json_untracked(),
                "velocityFf": self.velocity_ff.to_json_untracked(),
                "torqueFf": self.torque_ff.to_json_untracked(),
            })
        } else {
            json!({ "running": false })
        }
    }
}

fn resolve_channel(meta: &MotionMeta, raw: &str) -> String {
    if (raw == "velocityFf" && !meta.has_vel_ff) || (raw == "torqueFf" && !meta.has_trq_ff) {
        "target".to_owned()
    } else {
        raw.to_owned()
    }
}

fn normalize_ui_shape(raw: Option<&str>) -> &'static str {
    match raw {
        Some("square") => "square",
        Some("triangle") => "triangle",
        _ => "sine",
    }
}

pub(super) fn render(
    c: &StudioCtx,
    meta_memo: Memo<Rc<MotionMeta>>,
    wave_ch: Signal<String>,
    preview_w: Signal<f32>,
    wave_draft: WaveformDraft,
    id_input: manual::Input,
) -> AnyElement {
    let units_prev = c.display_units;
    let preview_el = view()
        .w_full()
        .h(px(110.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0.max(160.0);
                if (w - preview_w.get_untracked()).abs() >= 2.0 {
                    preview_w.set(w);
                }
            },
        )
        .child(
            canvas(move || {
                let meta = meta_memo.get();
                let units = units_prev.get();
                let sel_ch = resolve_channel(&meta, &wave_ch.get());
                let mk_curve =
                    |key: &str, lbl: &str, native_u: &str, idx: usize| -> WavePreviewCurve {
                        let ch = wave_draft.channel(key);
                        let scale = units.scale_for(native_u);
                        WavePreviewCurve {
                            label: lbl.to_owned(),
                            shape: ch.shape.get(),
                            amplitude: ch.amplitude.get() * scale,
                            offset: ch.offset.get() * scale,
                            freq_hz: ch.frequency_hz.get(),
                            duty_pct: ch.duty_pct.get(),
                            phase_deg: ch.phase_deg.get(),
                            rgb: pal::scope_rgb(dark(), idx),
                        }
                    };
                let mut curves = vec![mk_curve("target", &meta.target_name, &meta.target_unit, 0)];
                if meta.has_vel_ff
                    && (sel_ch == "velocityFf" || wave_draft.velocity_ff.has_signal())
                {
                    curves.push(mk_curve("velocityFf", "前馈速度", "rad/s", 1));
                }
                if meta.has_trq_ff && (sel_ch == "torqueFf" || wave_draft.torque_ff.has_signal()) {
                    curves.push(mk_curve(
                        "torqueFf",
                        &meta.effort_ff_lbl,
                        &meta.effort_unit,
                        3,
                    ));
                }
                paint_multi_waveform_preview_canvas(preview_w.get(), 110.0, &curves, dark())
            })
            .size_full(),
        );

    let channel_layout = computed(move || {
        let m = meta_memo.get();
        (
            m.has_vel_ff,
            m.has_trq_ff,
            m.target_name.clone(),
            m.effort_ff_lbl.clone(),
        )
    });

    let channel_bar = dynamic(move || {
        let (has_vel_ff, has_trq_ff, target_name, effort_ff_lbl) = channel_layout.get();
        if !has_vel_ff && !has_trq_ff {
            return view().into_element();
        }
        let mk_seg = |key: &'static str, title: &str| {
            Segment::new(key, title, crate::ui::theme::tab_icon(key), false)
                .with_dot(move || wave_draft.channel(key).has_signal())
        };
        let mut items = vec![mk_seg("target", &target_name)];
        if has_vel_ff {
            items.push(mk_seg("velocityFf", "前馈速度"));
        }
        if has_trq_ff {
            items.push(mk_seg("torqueFf", &effort_ff_lbl));
        }
        segment_tabs(
            move || {
                let cur = wave_ch.get();
                if (cur == "velocityFf" && !has_vel_ff) || (cur == "torqueFf" && !has_trq_ff) {
                    "target".into()
                } else {
                    cur
                }
            },
            items,
            true,
            true,
            false,
            move |next| wave_ch.set(next),
        )
    });

    let cur_shape_memo = computed(move || {
        let m = meta_memo.get();
        let sel = resolve_channel(&m, &wave_ch.get());
        wave_draft.channel(&sel).shape.get()
    });
    let shape_bar = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            text("波形类型")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .child(choice_bar_reactive(
            move || cur_shape_memo.get(),
            &[
                ("sine", "正弦波"),
                ("square", "方波"),
                ("triangle", "三角波"),
            ],
            false,
            true,
            move |next| {
                let m = meta_memo.get_untracked();
                let sel = resolve_channel(&m, &wave_ch.get_untracked());
                let ch = wave_draft.channel(&sel);
                if ch.shape.get_untracked() != next {
                    wave_draft.edited.set(true);
                    ch.shape.set(next);
                }
            },
        ));

    let units_sig = c.display_units;
    let params_key = computed(move || {
        let m = meta_memo.get();
        let units = units_sig.get();
        let sel_ch = resolve_channel(&m, &wave_ch.get());
        let cur_shape = wave_draft.channel(&sel_ch).shape.get();
        let ch_native_unit = match sel_ch.as_str() {
            "velocityFf" => "rad/s".to_owned(),
            "torqueFf" => m.effort_unit.clone(),
            _ => m.target_unit.clone(),
        };
        let ch_span = match sel_ch.as_str() {
            "velocityFf" => m.vel_span,
            "torqueFf" => m.effort_span,
            _ => m.target_max,
        };
        let ch_bounds = match sel_ch.as_str() {
            "velocityFf" => m.vel_bounds,
            "torqueFf" => m.effort_bounds,
            _ => m.target_bounds,
        };
        let capture_hint = m.capture_offset_hint(&sel_ch).map(str::to_owned);
        (
            sel_ch,
            cur_shape,
            m.is_conn,
            units,
            ch_native_unit,
            ch_span.to_bits(),
            ch_bounds.map(|(lo, hi)| (lo.to_bits(), hi.to_bits())),
            capture_hint,
        )
    });

    let c_form = c.clone();
    let params_body = dynamic(move || {
        let (
            sel_ch,
            cur_shape,
            is_conn,
            units,
            ch_native_unit,
            ch_span_bits,
            ch_bounds_bits,
            capture_hint,
        ) = params_key.get();
        let ch_draft = wave_draft.channel(&sel_ch);
        let ch_span = f64::from_bits(ch_span_bits);
        let ch_bounds = ch_bounds_bits.map(|(lo, hi)| (f64::from_bits(lo), f64::from_bits(hi)));
        let (ch_unit, ch_scale) = units.convert_unit(&ch_native_unit);
        let ch_disp_span = (ch_span * ch_scale).max(1e-3);

        let mk_wave_slider_with_action = |lbl: &str,
                                          target_sig: Signal<f64>,
                                          u: &str,
                                          scale: f64,
                                          span: f64,
                                          lo: Option<f64>,
                                          hi: Option<f64>,
                                          default_max: Option<f64>,
                                          header_action: Option<AnyElement>|
         -> AnyElement {
            let val_sig = signal(target_sig.get_untracked() * scale);
            let inter_sig = signal(false);
            effect(move || {
                let next_disp = target_sig.get() * scale;
                if !inter_sig.get_untracked() && (val_sig.get_untracked() - next_disp).abs() > 1e-9
                {
                    val_sig.set(next_disp);
                }
            });
            let disp_unit = u.to_owned();
            let disp_span = span.max(1e-3);
            let header = view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(20.0))
                .gap_1()
                .child(
                    text(lbl.to_owned())
                        .text_xs()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .when_some(header_action, |row, act| row.child(act));
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(104.0))
                .gap_1()
                .child(header)
                .child(value_slider_box_opts(
                    val_sig,
                    inter_sig,
                    computed(move || disp_span),
                    lo.map(|v| v * scale),
                    hi.map(|v| v * scale),
                    default_max.map(|v| v * scale),
                    30.0,
                    false,
                    computed(move || disp_unit.clone()),
                    move |n| {
                        val_sig.set(n);
                        let mut native = if scale == 1.0 { n } else { n / scale };
                        if let Some(lo_v) = lo {
                            native = native.max(lo_v);
                        }
                        if let Some(hi_v) = hi {
                            native = native.min(hi_v);
                        }
                        if (target_sig.get_untracked() - native).abs() > 1e-9 {
                            wave_draft.edited.set(true);
                            target_sig.set(native);
                        }
                    },
                ))
                .into_element()
        };
        let mk_wave_slider = |lbl: &str,
                              target_sig: Signal<f64>,
                              u: &str,
                              scale: f64,
                              span: f64,
                              lo: Option<f64>,
                              hi: Option<f64>,
                              default_max: Option<f64>|
         -> AnyElement {
            mk_wave_slider_with_action(lbl, target_sig, u, scale, span, lo, hi, default_max, None)
        };

        let capture_disabled = !is_conn || capture_hint.is_none();
        let capture_tip = if !is_conn {
            "请先连接设备后再读取当前值".to_owned()
        } else if let Some(what) = capture_hint.as_deref() {
            format!("将{what}填入偏置 (点击下发指令后生效)")
        } else {
            "当前模式无对应实时反馈量".to_owned()
        };
        let c_cap = c_form.clone();
        let ch_cap = sel_ch.clone();
        let capture_offset_btn = button()
            .test_id("waveform-offset-capture")
            .accessibility_label(capture_tip.clone())
            .disabled(capture_disabled)
            .app_class("transition duration-150 ease-out active:scale-[0.96]")
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .h(px(20.0))
            .px_1p5()
            .gap_1()
            .rounded(px(5.0))
            .bg(pal::RAISED_BG)
            .border_1()
            .border_color(pal::control_border())
            .when(!capture_disabled, |b| {
                b.cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER_STRONG))
                    .active(|a| a.opacity(0.92))
            })
            .when(capture_disabled, |b| b.opacity(0.45))
            .on_press(move || {
                if capture_disabled {
                    return;
                }
                let fast = c_cap.link_fast.get_untracked();
                let req = json!({
                    "channel": ch_cap,
                    "expectedMode": fast["effectiveMode"],
                    "deviceSessionId": fast["deviceSessionId"],
                    "dryRun": true,
                });
                let orch = std::sync::Arc::clone(&c_cap.orch);
                let owner = c_cap.clone();
                c_cap.spawn_task(async move {
                    let res = nsh_core::element::blocking(move || {
                        orch.call("rtlink", "waveform.capture_offset", req)
                    })
                    .await;
                    match res {
                        Ok(Ok(val)) => {
                            if let Some(off) = val["offset"].as_f64() {
                                wave_draft.edited.set(true);
                                ch_draft.offset.set(off);
                                owner.push_toast(
                                    "success",
                                    "已将当前值填入偏置",
                                    val["message"].as_str().unwrap_or(""),
                                );
                            }
                        }
                        Ok(Err(err)) => owner.push_toast("danger", "采集波形偏置失败", err),
                        Err(err) => owner.push_toast("danger", "采集波形偏置失败", err.to_string()),
                    }
                });
            })
            .child(
                icon_svg("target", 11.0)
                    .flex_shrink_0()
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(
                text("当前值")
                    .text_size(px(11.0))
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .tooltip(
                view()
                    .px_2()
                    .py_1()
                    .rounded(px(5.5))
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .app_class(crate::ui::theme::TOOLTIP_CLASS)
                    .child(text(capture_tip).text_xs().text_color(pal::TEXT_PRIMARY)),
            )
            .into_element();

        let amp_max = ch_bounds.map(|(lo, hi)| (hi - lo) * 0.5);
        let amp_def_max = amp_max.map(|m| ch_span.min(m));
        let off_lo = ch_bounds.map(|(lo, _)| lo);
        let off_hi = ch_bounds.map(|(_, hi)| hi);
        let off_def_max = ch_bounds
            .filter(|(lo, hi)| *lo < 0.0 && *hi > 0.0)
            .map(|(_, hi)| ch_span.min(hi));

        let mut col = view()
            .key(format!("{sel_ch}:{cur_shape}"))
            .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .gap_2()
                    .child(mk_wave_slider(
                        "幅值",
                        ch_draft.amplitude,
                        &ch_unit,
                        ch_scale,
                        ch_disp_span,
                        Some(0.0),
                        amp_max,
                        amp_def_max,
                    ))
                    .child(mk_wave_slider_with_action(
                        "偏置",
                        ch_draft.offset,
                        &ch_unit,
                        ch_scale,
                        ch_disp_span,
                        off_lo,
                        off_hi,
                        off_def_max,
                        Some(capture_offset_btn),
                    )),
            );

        match cur_shape.as_str() {
            "sine" => {
                col = col.child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(mk_wave_slider(
                            "频率",
                            ch_draft.frequency_hz,
                            "Hz",
                            1.0,
                            10.0,
                            Some(0.01),
                            Some(500.0),
                            Some(10.0),
                        ))
                        .child(mk_wave_slider(
                            "相位",
                            ch_draft.phase_deg,
                            "deg",
                            1.0,
                            360.0,
                            Some(-360.0),
                            Some(360.0),
                            None,
                        )),
                );
            }
            "square" | "triangle" => {
                let (label, min, max) = if cur_shape == "square" {
                    ("占空比", 1., 99.)
                } else {
                    ("上升占比", 0., 100.)
                };
                col = col
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(mk_wave_slider(
                                "频率",
                                ch_draft.frequency_hz,
                                "Hz",
                                1.0,
                                10.0,
                                Some(0.01),
                                Some(500.),
                                Some(10.0),
                            ))
                            .child(mk_wave_slider(
                                label,
                                ch_draft.duty_pct,
                                "%",
                                1.0,
                                max - min,
                                Some(min),
                                Some(max),
                                None,
                            )),
                    )
                    .child(view().flex().flex_row().w_full().child(mk_wave_slider(
                        "相位",
                        ch_draft.phase_deg,
                        "deg",
                        1.0,
                        360.0,
                        Some(-360.),
                        Some(360.),
                        None,
                    )));
            }
            _ => {}
        }

        col.into_element()
    });

    let id_field_key = computed(move || {
        let m = meta_memo.get();
        (
            m.has_id,
            m.is_conn,
            units_sig.get(),
            m.id_span.to_bits(),
            m.id_bounds.map(|(lo, hi)| (lo.to_bits(), hi.to_bits())),
        )
    });
    let id_field_el = dynamic(move || {
        let (has_id, is_conn, units, span_bits, bounds_bits) = id_field_key.get();
        if !has_id {
            return view().into_element();
        }
        let span = f64::from_bits(span_bits);
        let bounds = bounds_bits.map(|(lo, hi)| (f64::from_bits(lo), f64::from_bits(hi)));
        id_input.field("d 轴电流 (加热)", span, "A", bounds, units, 32., !is_conn)
    });

    let fast_id = c.link_fast;
    let live_id = computed(move || {
        fast_id.get()["rxpdoValues"]["id_target"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    });
    let run_state = computed(move || {
        let m = meta_memo.get();
        let wave_running = m.waveforms["running"] == true;
        let wave_dirty = wave_draft.is_dirty(&m);
        let id_dirty = m.has_id && (id_input.value.get() - live_id.get()).abs() > 1e-6;
        (m.is_conn, wave_running, wave_dirty, id_dirty)
    });
    let c_run = c.clone();
    let run_row = view().flex().flex_row().w_full().child(dynamic(move || {
        let (is_conn, wave_running, wave_dirty, id_dirty) = run_state.get();
        let run_disabled = !is_conn;
        if wave_running && (wave_dirty || id_dirty) {
            let c_apply = c_run.clone();
            let c_stop = c_run.clone();
            return view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(action_btn_flex(
                    "下发指令",
                    Some("check"),
                    BtnTone::Primary,
                    run_disabled,
                    true,
                    false,
                    move || {
                        if id_dirty {
                            let id_a = id_input.value.get_untracked();
                            c_apply.call_rtlink(
                                "pdo.write",
                                json!({
                                    "writes": {"rxpdo.id_target": id_a},
                                    "log": "设置 d 轴电流"
                                }),
                                None,
                            );
                        }
                        if wave_dirty {
                            let payload = wave_draft.to_set_json_untracked();
                            wave_draft.edited.set(false);
                            c_apply.call_rtlink("waveform.set", payload, None);
                        }
                    },
                ))
                .child(action_btn_flex(
                    "停止下发",
                    Some("stop"),
                    BtnTone::Danger,
                    run_disabled,
                    true,
                    false,
                    move || {
                        c_stop.call_rtlink("waveform.toggle", json!({"running": false}), None);
                    },
                ))
                .into_element();
        }
        let c_act = c_run.clone();
        action_btn_flex(
            if wave_running {
                "停止下发"
            } else {
                "下发指令"
            },
            Some(if wave_running { "stop" } else { "play" }),
            if wave_running {
                BtnTone::Danger
            } else {
                BtnTone::Primary
            },
            run_disabled,
            true,
            false,
            move || {
                if wave_running {
                    c_act.call_rtlink("waveform.toggle", json!({"running": false}), None);
                } else {
                    if id_dirty {
                        let id_a = id_input.value.get_untracked();
                        c_act.call_rtlink(
                            "pdo.write",
                            json!({
                                "writes": {"rxpdo.id_target": id_a},
                                "log": "设置 d 轴电流"
                            }),
                            None,
                        );
                    }
                    let payload = wave_draft.to_toggle_json_untracked(true);
                    wave_draft.edited.set(false);
                    c_act.call_rtlink("waveform.toggle", payload, None);
                }
            },
        )
    }));

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(preview_el)
        .child(channel_bar)
        .child(shape_bar)
        .child(params_body)
        .child(id_field_el)
        .child(run_row)
        .into_element()
}
