use super::*;
mod audio;
mod canvas;
mod local;
mod settings;
mod synth;
use local::LocalMidi;
use rtstudio_ui::{
    state::live_parameter,
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, action_btn, choice_bar_reactive, dropdown_select,
        instrument_panel, make_synced_slider, section_card,
    },
};
use canvas::{MIDI_PIANO_KEY_W, paint_midi_piano_roll_canvas};
use nsh_core::element::{ClaimRequest, ResponderEvent, TouchClaim, canvas};

pub(super) fn playback_snapshot(midi: &Value) -> Value {
    json!({"songName":midi["songName"],"playing":midi["playing"],
           "paused":midi["paused"],"positionS":midi["positionS"],
           "durationS":midi["durationS"],"activeHz":midi["activeHz"],
           "speedLink":midi["speedLink"],"effectiveRate":midi["effectiveRate"],
           "linkedSpeedRadS":midi["linkedSpeedRadS"]})
}

pub(super) fn bind(ctx: &StudioCtx) {
    LocalMidi::bind(ctx);
}

pub(super) fn toggle(ctx: &StudioCtx) {
    let state = ctx.link_fast.get_untracked();
    if state["connected"] == true {
        if state["midi"]["playing"] == true {
            ctx.call_rtlink("midi.toggle_play", json!({}), None);
        }
    } else {
        LocalMidi::get(ctx).toggle_play(ctx);
    }
}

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

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let roll_size = signal((640.0_f32, 260.0_f32));
    let view_window = signal((0.0_f64, 12.0_f64));
    let scrubbing = signal(None::<(f64, f64, f64)>);
    let seek_position = live_parameter(ctx.clone(), "midi.seek", "positionS");
    let fast_sig = ctx.link_fast;
    let local = LocalMidi::get(ctx);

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

    let local_pb = local.state;
    let playback = computed(move || {
        if connected.get() {
            let fast = fast_sig.get();
            let m = &fast["midi"];
            (
                m["positionS"].as_f64().unwrap_or(0.),
                m["playing"] == true && m["paused"] != true,
            )
        } else {
            let st = local_pb.get();
            (st.position_s, st.playing && !st.paused)
        }
    });
    {
        let last_song = Rc::new(std::cell::RefCell::new(None::<(String, u64)>));
        effect(move || {
            let meta = midi_full_memo.get();
            let key = (meta.song_name, (meta.dur_s * 1000.0).round() as u64);
            let mut prev = last_song.borrow_mut();
            if prev.as_ref() != Some(&key) {
                if prev.is_some() {
                    view_window.set((0.0, 12.0));
                }
                *prev = Some(key);
            }
        });
    }
    let c = ctx.clone();
    instrument_panel(move || {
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
        let local_demo = local.clone();
        let local_bar = local.clone();
        let local_btn = local.clone();
        let local_drag = local.clone();
        let local_seek = local.clone();
        let fast_tbar = fast_sig;
        let has_notes = !notes_rc.is_empty();

        let file_controls = view()
            .flex()
            .flex_row()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(action_btn(
                "示例",
                None,
                BtnTone::Outline,
                false,
                move || {
                    local_demo.stop();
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
            })
            .into_element();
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
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(icon_svg("music", 14.0).text_color(pal::ACCENT_BLUE))
                    .child(
                        text(song_name)
                            .max_w(px(200.))
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .min_w(px(0.))
                    .items_center()
                    .gap_2()
                    .child(dynamic(move || {
                        let (pos_raw, dur, hz, link_badge) = if is_conn {
                            let mf = &fast_tbar.get()["midi"];
                            let playing = mf["playing"] == true && mf["paused"] != true;
                            let badge = if playing {
                                match mf["speedLink"].as_str().unwrap_or("off") {
                                    "music_to_speed" => {
                                        let spd = mf["linkedSpeedRadS"].as_f64().unwrap_or(0.0);
                                        format!(" · {spd:+.2} rad/s")
                                    }
                                    "speed_to_music" => {
                                        let r = mf["effectiveRate"].as_f64().unwrap_or(0.0);
                                        if r > 0.01 {
                                            format!(" · {r:.2}x")
                                        } else {
                                            " · 等待转动".to_owned()
                                        }
                                    }
                                    _ => String::new(),
                                }
                            } else {
                                String::new()
                            };
                            (
                                mf["positionS"].as_f64().unwrap_or(0.0),
                                mf["durationS"].as_f64().unwrap_or(dur_s),
                                mf["activeHz"].as_f64().unwrap_or(0.0),
                                badge,
                            )
                        } else {
                            let st = local_bar.state.get();
                            (st.position_s, dur_s, st.active_hz, String::new())
                        };
                        let pos = scrubbing
                            .get()
                            .map(|(_, _, pos)| pos)
                            .unwrap_or(pos_raw);
                        let txt = if hz >= 20.0 {
                            format!("{pos:05.2}s / {dur:05.2}s · {hz:.0} Hz{link_badge}")
                        } else {
                            format!("{pos:05.2}s / {dur:05.2}s{link_badge}")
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
                        let local_state_btn = local_btn.state;
                        let play_state_memo = computed(move || {
                            if is_conn {
                                let mf = &fast_btn.get()["midi"];
                                let pl = mf["playing"].as_bool() == Some(true);
                                let pa = mf["paused"].as_bool() == Some(true);
                                (pl, pa)
                            } else {
                                let st = local_state_btn.get();
                                (st.playing, st.paused)
                            }
                        });
                        dynamic(move || {
                            let (playing, paused) = play_state_memo.get();
                            let active_play = playing && !paused;
                            let cp = c_play.clone();
                            let cs = c_stop.clone();
                            let lp = local_btn.clone();
                            let ls = local_btn.clone();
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
                                    } else if is_conn {
                                        "播放"
                                    } else {
                                        "试听"
                                    },
                                    Some(if active_play { "pause" } else { "play" }),
                                    BtnTone::Primary,
                                    !has_notes,
                                    move || {
                                        if is_conn {
                                            cp.call_rtlink("midi.toggle_play", json!({}), None);
                                        } else {
                                            lp.toggle_play(&cp);
                                        }
                                    },
                                ))
                                .when(playing, |row| {
                                    row.child(action_btn(
                                        "停止",
                                        Some("stop"),
                                        BtnTone::Danger,
                                        false,
                                        move || {
                                            if is_conn {
                                                cs.call_rtlink("midi.stop", json!({}), None);
                                            } else {
                                                ls.stop();
                                            }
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
                if is_conn {
                    drag(pos);
                } else {
                    local_drag.seek(pos);
                }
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
                    if !is_conn {
                        local_seek.seek(pos);
                    }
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

        let controls = settings::render(&c, file_controls);
        let piano = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .child(top_bar)
            .child(roll_canvas)
            .into_element();
        (piano, controls)
    })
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
