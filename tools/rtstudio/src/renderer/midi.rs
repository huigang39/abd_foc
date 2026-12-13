use super::*;

#[derive(Clone, PartialEq)]
struct MidiViewMeta {
    is_conn: bool,
    song_name: String,
    track_idx: u64,
    track_opts: Vec<Value>,
    dur_s: f64,
    min_p: u8,
    max_p: u8,
    notes_rc: Rc<Vec<(u8, f64, f64, u8)>>,
}

pub(super) fn render_midi_panel_block(ctx: &StudioCtx) -> AnyElement {
    let roll_size = signal((640.0_f32, 260.0_f32));
    let view_window = signal((0.0_f64, 12.0_f64));
    let scrubbing = signal(None::<(f64, f64, f64)>);
    let seek_position = live_parameter(ctx.clone(), "midi.seek", "positionS");
    let fast_sig = ctx.link_fast;

    let connected = computed(move || fast_sig.get()["connected"] == true);
    let c_meta = ctx.clone();
    let midi_full_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let is_conn = connected.get();
        let m = &lf["midi"];
        let notes_rc: Rc<Vec<(u8, f64, f64, u8)>> = Rc::new(
            m["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|arr| {
                    let a = arr.as_array()?;
                    Some((
                        a.first()?.as_u64()? as u8,
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                        a.get(3)?.as_u64().unwrap_or(100) as u8,
                    ))
                })
                .collect(),
        );
        MidiViewMeta {
            is_conn,
            song_name: m["songName"].as_str().unwrap_or("Nokia Tune").to_owned(),
            track_idx: m["trackIndex"].as_u64().unwrap_or(0),
            track_opts: m["trackOptions"].as_array().cloned().unwrap_or_default(),
            dur_s: m["durationS"].as_f64().unwrap_or(10.0).max(0.1),
            min_p: m["minPitch"].as_u64().unwrap_or(48) as u8,
            max_p: m["maxPitch"].as_u64().unwrap_or(76) as u8,
            notes_rc,
        }
    });

    let settings = ctx.link_full;
    let setting = move |key: &'static str, default: f64| {
        computed(move || settings.get()["midi"][key].as_f64().unwrap_or(default))
    };
    let amp_ext = setting("amplitudeA", 0.8);
    let vol_ext = setting("volumePct", 100.);
    let rate_ext = setting("rate", 1.);
    let tr_ext = setting("transpose", 0.);
    let atk_ext = setting("attackMs", 8.);
    let dec_ext = setting("decayMs", 50.);
    let sus_ext = setting("sustain", 0.8);
    let rel_ext = setting("releaseMs", 60.);

    let playback = computed(move || {
        let fast = fast_sig.get();
        let m = &fast["midi"];
        (
            m["positionS"].as_f64().unwrap_or(0.),
            m["playing"] == true && m["paused"] != true,
        )
    });
    let c = ctx.clone();
    dynamic(move || {
        let MidiViewMeta {
            is_conn,
            song_name,
            track_idx,
            track_opts,
            dur_s,
            min_p,
            max_p,
            notes_rc,
        } = midi_full_memo.get();

        let c_demo = c.clone();
        let c_pick = c.clone();
        let c_trk = c.clone();
        let c_play = c.clone();
        let c_stop = c.clone();
        let fast_tbar = fast_sig;

        let top_bar = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .w_full()
            .px_3()
            .py_2()
            .gap_2()
            .bg(pal::CARD_SUBTLE)
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .px_2p5()
                            .h(px(28.0))
                            .rounded(px(7.0))
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(icon_svg("music", 13.0).text_color(pal::BRAND_INK))
                            .child(
                                text(song_name)
                                    .max_w(px(180.0))
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    )
                    .child(action_btn(
                        "示例",
                        None,
                        BtnTone::Outline,
                        false,
                        move || {
                            view_window.set((0.0, 12.0));
                            c_demo.call_rtlink("midi.demo", json!({}), None);
                        },
                    ))
                    .child(action_btn(
                        "打开 MIDI…",
                        Some("folder"),
                        BtnTone::Outline,
                        false,
                        move || {
                            view_window.set((0.0, 12.0));
                            c_pick.execute_action(
                                &json!({
                                    "action": "pick_path",
                                    "kind": "file",
                                    "title": "选择 MIDI 音乐文件",
                                    "extensions": ["mid", "midi"],
                                    "then": {
                                        "action": "rpc",
                                        "service": "rtlink",
                                        "method": "midi.load",
                                        "params": { "path": "$picked" }
                                    }
                                }),
                                Value::Null,
                                None,
                            );
                        },
                    ))
                    .when(track_opts.len() > 1, |r| {
                        r.child(dropdown_select(
                            &json!(track_idx),
                            &track_opts,
                            "选择轨道",
                            210.0,
                            move |v| {
                                c_trk.call_rtlink("midi.set", json!({"trackIndex": v}), None);
                            },
                        ))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(dynamic(move || {
                        let mf = &fast_tbar.get()["midi"];
                        let pos = scrubbing
                            .get()
                            .map(|(_, _, pos)| pos)
                            .unwrap_or_else(|| mf["positionS"].as_f64().unwrap_or(0.0));
                        let dur = mf["durationS"].as_f64().unwrap_or(dur_s);
                        let hz = mf["activeHz"].as_f64().unwrap_or(0.0);
                        let txt = if hz >= 20.0 {
                            format!("{pos:05.2}s / {dur:05.2}s · {hz:.0} Hz")
                        } else {
                            format!("{pos:05.2}s / {dur:05.2}s")
                        };
                        text(txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                    }))
                    .child({
                        let fast_btn = fast_sig;
                        let play_state_memo = computed(move || {
                            let mf = &fast_btn.get()["midi"];
                            let pl = mf["playing"].as_bool() == Some(true);
                            let pa = mf["paused"].as_bool() == Some(true);
                            (pl, pa)
                        });
                        dynamic(move || {
                            let (playing, paused) = play_state_memo.get();
                            let active_play = playing && !paused;
                            let cp = c_play.clone();
                            let cs = c_stop.clone();
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(action_btn(
                                    if active_play {
                                        "暂停"
                                    } else if playing {
                                        "继续"
                                    } else {
                                        "播放"
                                    },
                                    Some(if active_play { "pause" } else { "play" }),
                                    BtnTone::Primary,
                                    !is_conn,
                                    move || {
                                        cp.call_rtlink("midi.toggle_play", json!({}), None);
                                    },
                                ))
                                .when(playing, |row| {
                                    row.child(compact_icon_btn(
                                        "stop",
                                        "停止并回到开头",
                                        false,
                                        move || {
                                            cs.call_rtlink("midi.stop", json!({}), None);
                                        },
                                    ))
                                })
                                .into_element()
                        })
                    }),
            );

        let notes_paint = Rc::clone(&notes_rc);
        let seek = seek_position.clone();
        let drag = seek.clone();
        let displayed = computed(move || {
            let (pos, playing) = playback.get();
            if let Some((start, span, preview)) = scrubbing.get() {
                return (start, span, preview, playing);
            }
            let (start, span) = view_window.get();
            let span = span.min(dur_s.max(2.5));
            let start = if pos < start || pos > start + span * 0.88 {
                (pos - span * 0.12).clamp(0., (dur_s - span).max(0.))
            } else {
                start
            };
            (start, span, pos, playing)
        });
        let preview_at = move |x: f32| {
            let (start, span, _, _) = displayed.get_untracked();
            let pos = position_at(x, roll_size.get_untracked().0, start, span, dur_s);
            if scrubbing.get_untracked() != Some((start, span, pos)) {
                scrubbing.set(Some((start, span, pos)));
                drag(pos);
            }
        };
        let begin = preview_at.clone();
        let roll_canvas = view()
            .flex_1()
            .w_full()
            .min_h(px(160.0))
            .cursor(Cursor::Pointer)
            .on_layout(
                move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    let nw = b.size.width.0.max(200.0);
                    let nh = b.size.height.0.max(120.0);
                    let (ow, oh) = roll_size.get_untracked();
                    if (nw - ow).abs() >= 2.0 || (nh - oh).abs() >= 2.0 {
                        roll_size.set((nw, nh));
                    }
                },
            )
            .on_wheel(move |e: &WheelEvent| {
                let (_, dy) = e.delta.xy();
                if dy.abs() < 0.05 {
                    return;
                }
                let (vs, vsp, _, _) = displayed.get_untracked();
                let max_sp = dur_s.max(4.0).min(120.0);
                let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                let next_sp = (vsp * factor).clamp(2.0, max_sp);
                let next_st = vs.clamp(0.0, (dur_s - next_sp).max(0.0));
                view_window.set((next_st, next_sp));
            })
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                req.claim();
            }))
            .keep_touches(true)
            .on_responder_grant(move |e: &ResponderEvent| {
                if e.location.x.0 >= MIDI_PIANO_KEY_W {
                    begin(e.location.x.0);
                }
            })
            .on_responder_move(move |e: &ResponderEvent| {
                if scrubbing.get_untracked().is_some() {
                    preview_at(e.location.x.0);
                }
            })
            .on_responder_release(move |e: &ResponderEvent| {
                if let Some((start, span, _)) = scrubbing.get_untracked() {
                    let pos = position_at(
                        e.location.x.0,
                        roll_size.get_untracked().0,
                        start,
                        span,
                        dur_s,
                    );
                    view_window.set((start, span));
                    scrubbing.set(None);
                    seek(pos);
                }
            })
            .on_responder_terminate(move |_: &ResponderEvent| scrubbing.set(None))
            .child(
                canvas(move || {
                    let (w, h) = roll_size.get();
                    let (vs, eff_sp, cur_s, playing) = displayed.get();
                    paint_midi_piano_roll_canvas(
                        w,
                        h,
                        &notes_paint,
                        min_p,
                        max_p,
                        dur_s,
                        cur_s,
                        vs,
                        eff_sp,
                        playing,
                        dark(),
                    )
                })
                .size_full(),
            );

        let c_ax = c.clone();
        let c_hm = c.clone();
        let c_po = c.clone();
        let ax_cur = computed(move || {
            settings.get()["midi"]["torqueAxis"]
                .as_str()
                .unwrap_or("d")
                .to_owned()
        });
        let hm_cur = computed(move || {
            settings.get()["midi"]["harmonics"]
                .as_str()
                .unwrap_or("sine")
                .to_owned()
        });
        let po_cur = computed(move || {
            settings.get()["midi"]["polyphony"]
                .as_u64()
                .unwrap_or(4)
                .to_string()
        });

        let slider_ctx = c.clone();
        let mk_mini_slider = move |lbl: &str,
                                   ext: Memo<f64>,
                                   span: f64,
                                   lo: f64,
                                   hi: f64,
                                   def_hi: Option<f64>,
                                   u: &'static str,
                                   key: &'static str|
              -> AnyElement {
            let c_s = slider_ctx.clone();
            let sp_m = computed(move || span);
            let u_m = computed(move || u.to_owned());
            let (_, sl) = make_synced_slider(
                ext.get_untracked(),
                ext,
                sp_m,
                Some(lo),
                Some(hi),
                def_hi,
                28.0,
                false,
                u_m,
                live_parameter(c_s, "midi.set", key),
            );
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(116.0))
                .gap_0p5()
                .child(
                    text(lbl.to_owned())
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(sl)
                .into_element()
        };

        let bottom_panel = view()
            .flex()
            .flex_col()
            .w_full()
            .px_3()
            .py_2p5()
            .gap_2()
            .bg(pal::CARD_BG)
            .border_t_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("注入").text_xs().text_color(pal::TEXT_MUTED))
                            .child(choice_bar_reactive(
                                move || ax_cur.get(),
                                &[("d", "d 轴"), ("q", "q 轴")],
                                true,
                                false,
                                move |v| {
                                    c_ax.call_rtlink("midi.set", json!({"torqueAxis": v}), None)
                                },
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("音色").text_xs().text_color(pal::TEXT_MUTED))
                            .child(choice_bar_reactive(
                                move || hm_cur.get(),
                                &[("sine", "正弦"), ("harmonic", "谐波")],
                                true,
                                false,
                                move |v| {
                                    c_hm.call_rtlink("midi.set", json!({"harmonics": v}), None)
                                },
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(text("声部").text_xs().text_color(pal::TEXT_MUTED))
                            .child(choice_bar_reactive(
                                move || po_cur.get(),
                                &[("1", "单音"), ("2", "双音"), ("4", "四音")],
                                true,
                                false,
                                move |v| {
                                    let n = v.parse::<u8>().unwrap_or(4);
                                    c_po.call_rtlink("midi.set", json!({"polyphony": n}), None);
                                },
                            )),
                    ),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap_2p5()
                    .child(mk_mini_slider(
                        "电流幅值",
                        amp_ext,
                        3.0,
                        0.05,
                        15.0,
                        Some(3.0),
                        "A",
                        "amplitudeA",
                    ))
                    .child(mk_mini_slider(
                        "音量",
                        vol_ext,
                        100.0,
                        0.0,
                        100.0,
                        None,
                        "%",
                        "volumePct",
                    ))
                    .child(mk_mini_slider(
                        "倍速", rate_ext, 2.0, 0.25, 4.0, None, "x", "rate",
                    ))
                    .child(mk_mini_slider(
                        "移调",
                        tr_ext,
                        24.0,
                        -24.0,
                        24.0,
                        None,
                        "st",
                        "transpose",
                    )),
            )
            .child(dynamic(move || {
                if po_cur.get() == "1" {
                    return view().into_element();
                }
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap_2p5()
                    .child(mk_mini_slider(
                        "起音 (Attack)",
                        atk_ext,
                        100.0,
                        2.0,
                        250.0,
                        None,
                        "ms",
                        "attackMs",
                    ))
                    .child(mk_mini_slider(
                        "衰减 (Decay)",
                        dec_ext,
                        100.0,
                        2.0,
                        250.0,
                        None,
                        "ms",
                        "decayMs",
                    ))
                    .child(mk_mini_slider(
                        "保持 (Sustain)",
                        sus_ext,
                        1.0,
                        0.0,
                        1.0,
                        None,
                        "",
                        "sustain",
                    ))
                    .child(mk_mini_slider(
                        "释音 (Release)",
                        rel_ext,
                        120.0,
                        4.0,
                        250.0,
                        None,
                        "ms",
                        "releaseMs",
                    ))
                    .into_element()
            }));

        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::APP_BG)
            .overflow_hidden()
            .child(top_bar)
            .child(roll_canvas)
            .child(bottom_panel)
            .into_element()
    })
    .into_element()
}

fn position_at(x: f32, width: f32, start: f64, span: f64, duration: f64) -> f64 {
    let fraction = ((x - MIDI_PIANO_KEY_W) / (width - MIDI_PIANO_KEY_W).max(1.)).clamp(0., 1.);
    (start + span * f64::from(fraction)).clamp(0., duration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_uses_current_view_and_clamps_both_edges() {
        let width = MIDI_PIANO_KEY_W + 800.;
        assert_eq!(position_at(0., width, 32., 8., 39.), 32.);
        assert_eq!(
            position_at(MIDI_PIANO_KEY_W + 400., width, 32., 8., 39.),
            36.
        );
        assert_eq!(position_at(width + 900., width, 32., 8., 39.), 39.);
    }
}
