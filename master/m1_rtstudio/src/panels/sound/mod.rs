use super::*;
mod audio;
mod canvas;
mod keyboard;
mod local;
mod settings;
mod synth;
use crate::ui::{
    state::live_parameter,
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_flex, choice_bar_reactive, compact_btn,
        compact_btn_with_icon, dropdown_select, instrument_panel, make_synced_slider, section_card,
        status_badge,
    },
};
use canvas::{
    MIDI_PIANO_KEY_W, paint_audio_overview_bar, paint_audio_spectrum_canvas,
    paint_audio_waveform_canvas, paint_midi_overview_bar, paint_midi_piano_roll_canvas,
};
use local::LocalMidi;
use nsh_core::element::{ClaimRequest, ResponderEvent, TouchClaim, canvas};

pub(super) fn playback_snapshot(midi: &Value) -> Value {
    let audio = &midi["audio"];
    let fast_audio = if audio.is_object() {
        json!({
            "loaded": audio["loaded"],
            "playing": audio["playing"],
            "paused": audio["paused"],
            "positionS": audio["positionS"],
            "durationS": audio["durationS"],
            "bufferPct": audio["bufferPct"],
            "underruns": audio["underruns"],
            "micActive": audio["micActive"],
            "micLevelPct": audio["micLevelPct"],
            "micGain": audio["micGain"],
            "micNoiseGate": audio["micNoiseGate"],
            "recording": audio["recording"],
            "recordDurationS": audio["recordDurationS"],
            "recordLevelPct": audio["recordLevelPct"],
            "recordDeviceId": audio["recordDeviceId"],
            "recordLabel": audio["recordLabel"],
            "liveSource": audio["liveSource"],
            "liveDeviceId": audio["liveDeviceId"],
            "liveLabel": audio["liveLabel"],
            "spectrum": audio["spectrum"],
            "error": audio["error"]
        })
    } else {
        Value::Null
    };
    json!({
        "songName": midi["songName"],
        "playing": midi["playing"],
        "paused": midi["paused"],
        "loop": midi["loop"],
        "positionS": midi["positionS"],
        "durationS": midi["durationS"],
        "activeHz": midi["activeHz"],
        "torqueAxis": midi["torqueAxis"],
        "attackMs": midi["attackMs"],
        "decayMs": midi["decayMs"],
        "sustain": midi["sustain"],
        "releaseMs": midi["releaseMs"],
        "amplitudeA": midi["amplitudeA"],
        "rate": midi["rate"],
        "effectiveRate": midi["effectiveRate"],
        "volumePct": midi["volumePct"],
        "bassDb": midi["bassDb"],
        "midDb": midi["midDb"],
        "trebleDb": midi["trebleDb"],
        "effect": midi["effect"],
        "effects": midi["effects"],
        "voicePitch": midi["voicePitch"],
        "drumMode": midi["drumMode"],
        "drumVolumePct": midi["drumVolumePct"],
        "transpose": midi["transpose"],
        "speedLink": midi["speedLink"],
        "speedLinkMaxRadS": midi["speedLinkMaxRadS"],
        "speedLinkRefRadS": midi["speedLinkRefRadS"],
        "speedLinkDirection": midi["speedLinkDirection"],
        "linkedSpeedRadS": midi["linkedSpeedRadS"],
        "audio": fast_audio
    })
}

pub(super) fn bind(ctx: &StudioCtx) {
    LocalMidi::bind(ctx);
}

pub(super) fn toggle(ctx: &StudioCtx) {
    let state = ctx.link_fast.get_untracked();
    if state["connected"] == true {
        if state["sound"]["audio"]["loaded"] == true {
            ctx.call_rtlink("audio.toggle_play", json!({}), None);
        } else if state["sound"]["playing"] == true {
            ctx.call_rtlink("sound.toggle_play", json!({}), None);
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
    audio_loaded: bool,
    mic_active: bool,
    recording: bool,
    audio_name: String,
    audio_dur_s: f64,
    audio_sr_hz: u64,
    audio_supported: bool,
    audio_transport_supported: bool,
    audio_peaks: Rc<Vec<u8>>,
    audio_rms: Rc<Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq)]
enum ClipDrag {
    New {
        start: f64,
        span: f64,
        anchor: f64,
    },
    ResizeStart {
        start: f64,
        span: f64,
        fixed_end: f64,
    },
    ResizeEnd {
        start: f64,
        span: f64,
        fixed_start: f64,
    },
    Move {
        start: f64,
        span: f64,
        grab_offset: f64,
        len: f64,
    },
}

const AUDIO_SPLIT_HANDLE_PX: f32 = 5.0;
const AUDIO_SPECTRUM_DEFAULT_H: f32 = 112.0;
const AUDIO_SPECTRUM_MIN_H: f32 = 72.0;
const AUDIO_WAVE_MIN_H: f32 = 120.0;
const KEYBOARD_DEFAULT_H: f32 = 126.0;
const KEYBOARD_MIN_H: f32 = 100.0;

#[derive(Clone, Copy)]
struct VerticalSplitConfig {
    default_bottom_h: f32,
    top_min_h: f32,
    bottom_min_h: f32,
    top_test_id: &'static str,
    handle_test_id: &'static str,
    bottom_test_id: &'static str,
}

const AUDIO_SPLIT_CONFIG: VerticalSplitConfig = VerticalSplitConfig {
    default_bottom_h: AUDIO_SPECTRUM_DEFAULT_H,
    top_min_h: AUDIO_WAVE_MIN_H,
    bottom_min_h: AUDIO_SPECTRUM_MIN_H,
    top_test_id: "midi-audio-wave-pane",
    handle_test_id: "midi-audio-split-handle",
    bottom_test_id: "midi-audio-spectrum-pane",
};

const KEYBOARD_SPLIT_CONFIG: VerticalSplitConfig = VerticalSplitConfig {
    default_bottom_h: KEYBOARD_DEFAULT_H,
    top_min_h: AUDIO_SPECTRUM_MIN_H,
    bottom_min_h: KEYBOARD_MIN_H,
    top_test_id: "midi-keyboard-spectrum-pane",
    handle_test_id: "midi-keyboard-split-handle",
    bottom_test_id: "midi-keyboard-pane",
};

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let roll_size = signal((640.0_f32, 260.0_f32));
    let spectrum_size = signal((640.0_f32, AUDIO_SPECTRUM_DEFAULT_H));
    let audio_split_h = signal(0.0_f32);
    let audio_spectrum_h = signal(AUDIO_SPECTRUM_DEFAULT_H);
    let keyboard_split_h = signal(0.0_f32);
    let keyboard_h = signal(KEYBOARD_DEFAULT_H);
    let view_window = signal((0.0_f64, 12.0_f64));
    let audio_view_window = signal((0.0_f64, 30.0_f64));
    let scrubbing = signal(None::<(f64, f64, f64)>);
    let clip_range = signal(None::<(f64, f64)>);
    let select_mode = signal(false);
    let keyboard_open = signal(false);
    let live_pitches = signal(std::collections::BTreeSet::<u8>::new());
    let kb_spec_tick = signal(0_u64);
    effect(move || {
        if !keyboard_open.get() {
            live_pitches.set(std::collections::BTreeSet::new());
            return;
        }
        nsh_core::element::spawn(async move {
            loop {
                if live_pitches.with_untracked(|p| p.is_empty()) {
                    nsh_core::element::timer(std::time::Duration::from_millis(80)).await;
                    if !keyboard_open.get_untracked() {
                        break;
                    }
                    continue;
                }
                nsh_core::element::next_frame().await;
                if !keyboard_open.get_untracked() {
                    break;
                }
                kb_spec_tick.set(kb_spec_tick.get_untracked().wrapping_add(1));
            }
        });
    });
    let clip_drag = signal(None::<ClipDrag>);
    let overview_drag = signal(None::<(f64, f64)>);
    let scrub_send = midi_scrubber(ctx.clone());
    let audio_scrub_send = audio_scrubber(ctx.clone());
    let fast_sig = ctx.link_fast;
    let local = LocalMidi::get(ctx);

    let connected = computed(move || fast_sig.get()["connected"] == true);
    let c_meta = ctx.clone();
    let midi_full_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let is_conn = connected.get();
        let m = &lf["sound"];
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
        let audio = &m["audio"];
        let audio_peaks: Rc<Vec<u8>> = Rc::new(
            audio["waveform"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_u64().map(|x| x.min(255) as u8))
                .collect(),
        );
        let audio_rms: Rc<Vec<u8>> = Rc::new(
            audio["waveformRms"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_u64().map(|x| x.min(255) as u8))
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
            audio_loaded: audio["loaded"] == true,
            mic_active: audio["micActive"] == true,
            recording: audio["recording"] == true,
            audio_name: audio["name"].as_str().unwrap_or("").to_owned(),
            audio_dur_s: audio["durationS"].as_f64().unwrap_or(0.0).max(0.1),
            audio_sr_hz: audio["sampleRateHz"].as_u64().unwrap_or(16_000),
            audio_supported: audio["supported"] == true,
            audio_transport_supported: audio["transportSupported"].as_bool().unwrap_or(true),
            audio_peaks,
            audio_rms,
        }
    });

    let local_pb = local.state;
    let playback = computed(move || {
        if connected.get() {
            let fast = fast_sig.get();
            let m = &fast["sound"];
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
        let last_song = Rc::new(std::cell::RefCell::new(None::<(String, u64, u64)>));
        let last_audio = Rc::new(std::cell::RefCell::new(None::<(String, u64)>));
        effect(move || {
            let meta = midi_full_memo.get();
            let key = (
                meta.song_name,
                meta.track_idx,
                (meta.dur_s * 1000.0).round() as u64,
            );
            let mut prev = last_song.borrow_mut();
            if prev.as_ref() != Some(&key) {
                if prev.is_some() {
                    view_window.set((0.0, 12.0));
                    clip_range.set(None);
                    clip_drag.set(None);
                }
                *prev = Some(key);
            }
            if meta.audio_loaded {
                let akey = (meta.audio_name, (meta.audio_dur_s * 1000.0).round() as u64);
                let mut aprev = last_audio.borrow_mut();
                if aprev.as_ref() != Some(&akey) {
                    audio_view_window.set((0.0, meta.audio_dur_s.max(2.0)));
                    *aprev = Some(akey);
                }
            } else {
                *last_audio.borrow_mut() = None;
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
            audio_loaded,
            mic_active,
            recording,
            audio_name,
            audio_dur_s,
            audio_sr_hz,
            audio_supported,
            audio_transport_supported,
            audio_peaks,
            audio_rms,
        } = midi_full_memo.get();

        let c_demo = c.clone();
        let c_pick = c.clone();
        let c_pick_audio = c.clone();
        let c_trk = c.clone();
        let c_play = c.clone();
        let c_stop = c.clone();
        let c_loop = c.clone();
        let full_sig = c.link_full;
        let scrub_grant = scrub_send.clone();
        let scrub_move = scrub_send.clone();
        let scrub_release = scrub_send.clone();
        let scrub_term = scrub_send.clone();
        let local_demo = local.clone();
        let local_bar = local.clone();
        let local_btn = local.clone();
        let local_grant = local.clone();
        let local_drag = local.clone();
        let local_seek = local.clone();
        let local_term = local.clone();
        let fast_tbar = fast_sig;
        let has_notes = if audio_loaded {
            true
        } else {
            !notes_rc.is_empty()
        };

        let file_controls = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .w_full()
            .min_w(px(0.0))
            .items_center()
            .gap_1p5()
            .child(view().flex_shrink_0().child(action_btn(
                "示例",
                None,
                BtnTone::Outline,
                false,
                move || {
                    local_demo.stop();
                    view_window.set((0.0, 12.0));
                    c_demo.call_rtlink("sound.demo", json!({}), None);
                },
            )))
            .child(view().flex_shrink_0().child(action_btn(
                "打开 MIDI...",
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
                                "method": "sound.load",
                                "params": { "path": "$picked" }
                            }
                        }),
                        Value::Null,
                        None,
                    );
                },
            )))
            .child(view().flex_shrink_0().child(action_btn(
                "打开 MP3...",
                Some("music"),
                if audio_loaded {
                    BtnTone::Primary
                } else {
                    BtnTone::Outline
                },
                false,
                move || {
                    c_pick_audio.execute_action(
                        &json!({
                            "action": "pick_path",
                            "kind": "file",
                            "title": "选择音频文件 (MP3 / WAV / FLAC / OGG)",
                            "extensions": ["mp3", "wav", "flac", "ogg"],
                            "then": {
                                "action": "rpc",
                                "service": "rtlink",
                                "method": "audio.load",
                                "params": { "path": "$picked" }
                            }
                        }),
                        Value::Null,
                        None,
                    );
                },
            )))
            .when(!audio_loaded && track_opts.len() > 1, |r| {
                r.child(view().flex_1().min_w(px(120.0)).child(dropdown_select(
                    &json!(track_idx),
                    &track_opts,
                    "选择轨道",
                    0.0,
                    move |v| {
                        c_trk.call_rtlink("sound.set", json!({"trackIndex": v}), None);
                    },
                )))
            })
            .into_element();
        let kb_open = keyboard_open.get();
        let live_mode = mic_active || recording || kb_open;
        let (title_icon, display_title) = if recording {
            ("mic", "语音录音".to_owned())
        } else if mic_active && kb_open {
            ("speaker", "实时扬声器 · 键盘".to_owned())
        } else if mic_active {
            ("speaker", "实时扬声器".to_owned())
        } else if kb_open {
            ("keyboard", "实时键盘".to_owned())
        } else if audio_loaded && !audio_name.is_empty() {
            ("music", audio_name.clone())
        } else {
            ("music", song_name.clone())
        };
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
                    .child(icon_svg(title_icon, 14.0).text_color(pal::ACCENT_BLUE))
                    .child(
                        text(display_title)
                            .max_w(px(200.))
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .when(!live_mode && audio_loaded, |row| {
                        let (label, tone) = if is_conn && !audio_transport_supported {
                            ("需 J-Link".to_owned(), "warning")
                        } else if is_conn && !audio_supported {
                            ("需更新固件".to_owned(), "warning")
                        } else {
                            (format!("{} kHz", audio_sr_hz / 1000), "success")
                        };
                        row.child(status_badge(&label, tone))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .min_w(px(0.))
                    .items_center()
                    .gap_2()
                    .when(!live_mode, |row| {
                        row.child(dynamic(move || {
                            if audio_loaded {
                                let (pos_raw, dur, buf_pct, streaming) = if is_conn {
                                    let af = &fast_tbar.get()["sound"]["audio"];
                                    (
                                        af["positionS"].as_f64().unwrap_or(0.0),
                                        af["durationS"].as_f64().unwrap_or(audio_dur_s),
                                        af["bufferPct"].as_f64().unwrap_or(0.0),
                                        af["playing"] == true && af["paused"] != true,
                                    )
                                } else {
                                    let st = local_bar.state.get();
                                    (st.position_s, audio_dur_s, 0.0, false)
                                };
                                let pos = scrubbing.get().map(|(_, _, p)| p).unwrap_or(pos_raw);
                                let fmt_t = |s: f64| {
                                    let total = s.max(0.0) as u64;
                                    format!("{}:{:02}", total / 60, total % 60)
                                };
                                let txt = if streaming {
                                    format!("{} / {} · 缓冲 {buf_pct:.0}%", fmt_t(pos), fmt_t(dur))
                                } else {
                                    format!("{} / {}", fmt_t(pos), fmt_t(dur))
                                };
                                return text(txt)
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED)
                                    .into_element();
                            }
                            let (pos_raw, dur, hz, link_badge) = if is_conn {
                                let mf = &fast_tbar.get()["sound"];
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
                            let pos = scrubbing.get().map(|(_, _, pos)| pos).unwrap_or(pos_raw);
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
                    })
                    .child({
                        let c_rec_btn = c.clone();
                        let l_rec_btn = local.clone();
                        let rec_active_memo =
                            computed(move || full_sig.get()["sound"]["audio"]["recording"] == true);
                        dynamic(move || {
                            let active = rec_active_memo.get();
                            let cr = c_rec_btn.clone();
                            let lr = l_rec_btn.clone();
                            compact_btn_with_icon(
                                if active { "录音中" } else { "录音" },
                                Some("mic"),
                                active,
                                move || {
                                    lr.stop();
                                    if active {
                                        cr.call_rtlink(
                                            "audio.record_stop",
                                            json!({"save": true}),
                                            Some("录音已保存, 点击播放即可发声"),
                                        );
                                    } else {
                                        keyboard_open.set(false);
                                        cr.call_rtlink("audio.record_start", json!({}), None);
                                    }
                                },
                            )
                        })
                    })
                    .child({
                        let c_spk_btn = c.clone();
                        let spk_active_memo =
                            computed(move || full_sig.get()["sound"]["audio"]["micActive"] == true);
                        dynamic(move || {
                            let active = spk_active_memo.get();
                            let cs = c_spk_btn.clone();
                            let default_src = if cfg!(target_os = "linux") {
                                "virtual_speaker"
                            } else {
                                "loopback"
                            };
                            compact_btn_with_icon("扬声器", Some("speaker"), active, move || {
                                if !is_conn {
                                    cs.push_toast(
                                        "warning",
                                        "未连接设备",
                                        "请先通过 J-Link 连接关节后再开启电机扬声器模式",
                                    );
                                    return;
                                }
                                let params = if active {
                                    json!({})
                                } else {
                                    json!({"source": default_src})
                                };
                                cs.call_rtlink("audio.mic_toggle", params, None);
                            })
                        })
                    })
                    .child({
                        let c_kb_btn = c.clone();
                        let l_kb_btn = local.clone();
                        dynamic(move || {
                            let open = keyboard_open.get();
                            let ck = c_kb_btn.clone();
                            let lk = l_kb_btn.clone();
                            compact_btn_with_icon("键盘", Some("keyboard"), open, move || {
                                let next = !keyboard_open.get_untracked();
                                keyboard_open.set(next);
                                if !next {
                                    if is_conn {
                                        let orch = ck.orch.clone();
                                        ck.spawn_task(async move {
                                            let _ = nsh_core::element::blocking(move || {
                                                orch.call("rtlink", "sound.live_all_off", json!({}))
                                            })
                                            .await;
                                        });
                                    } else {
                                        lk.live_all_off();
                                    }
                                }
                            })
                        })
                    })
                    .when(!live_mode, |row| {
                        row.child({
                            let loop_memo = computed(move || {
                                full_sig.get()["sound"]["loop"].as_bool().unwrap_or(false)
                            });
                            dynamic(move || {
                                let active = loop_memo.get();
                                let cl = c_loop.clone();
                                compact_btn_with_icon("循环", Some("repeat"), active, move || {
                                    cl.call_rtlink("sound.set", json!({"loop": !active}), None);
                                })
                            })
                        })
                        .child({
                            let fast_btn = fast_sig;
                            let local_state_btn = local_btn.state;
                            let play_state_memo = computed(move || {
                                if is_conn {
                                    if audio_loaded {
                                        let af = &fast_btn.get()["sound"]["audio"];
                                        let pl = af["playing"].as_bool() == Some(true);
                                        let pa = af["paused"].as_bool() == Some(true);
                                        (pl, pa)
                                    } else {
                                        let mf = &fast_btn.get()["sound"];
                                        let pl = mf["playing"].as_bool() == Some(true);
                                        let pa = mf["paused"].as_bool() == Some(true);
                                        (pl, pa)
                                    }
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
                                let disabled = if audio_loaded && is_conn {
                                    !audio_supported || !audio_transport_supported
                                } else {
                                    !has_notes
                                };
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
                                        disabled,
                                        move || {
                                            if is_conn {
                                                let m = if audio_loaded {
                                                    "audio.toggle_play"
                                                } else {
                                                    "sound.toggle_play"
                                                };
                                                cp.call_rtlink(m, json!({}), None);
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
                                                    let m = if audio_loaded {
                                                        "audio.stop"
                                                    } else {
                                                        "sound.stop"
                                                    };
                                                    cs.call_rtlink(m, json!({}), None);
                                                } else {
                                                    ls.stop();
                                                }
                                            },
                                        ))
                                    })
                                    .into_element()
                            })
                        })
                    }),
            );

        let notes_paint = Rc::clone(&notes_rc);
        let notes_overview = Rc::clone(&notes_rc);
        let follow_state = Rc::new(std::cell::Cell::new((false, 0.0_f64, 0.0_f64, 12.0_f64)));
        let follow_sync = follow_state.clone();
        let displayed = computed(move || {
            let (pos, playing) = playback.get();
            if let Some((start, span, preview)) = scrubbing.get() {
                return (start, span, preview, playing);
            }
            if let Some(drag) = clip_drag.get() {
                let (start, span) = match drag {
                    ClipDrag::New { start, span, .. }
                    | ClipDrag::ResizeStart { start, span, .. }
                    | ClipDrag::ResizeEnd { start, span, .. }
                    | ClipDrag::Move { start, span, .. } => (start, span),
                };
                return (start, span, pos, playing);
            }
            let (raw_start, raw_span) = view_window.get();
            let span = raw_span.min(dur_s.max(2.5));
            let max_start = (dur_s - span).max(0.0);
            let (was_playing, last_start, prev_raw_start, prev_raw_span) = follow_sync.get();
            let manual_changed = (raw_start - prev_raw_start).abs() > 1e-6
                || (raw_span - prev_raw_span).abs() > 1e-6;
            let start = if playing {
                let base = if !was_playing || manual_changed {
                    raw_start.clamp(0.0, max_start)
                } else {
                    last_start.clamp(0.0, max_start)
                };
                let right_edge = base + span * 0.85;
                let s = if pos > right_edge {
                    (pos - span * 0.85).clamp(0.0, max_start)
                } else if pos < base {
                    (pos - span * 0.12).clamp(0.0, max_start)
                } else {
                    base
                };
                follow_sync.set((true, s, raw_start, raw_span));
                s
            } else if was_playing {
                let s = last_start.clamp(0.0, max_start);
                follow_sync.set((false, s, s, span));
                view_window.set((s, span));
                s
            } else {
                let s = raw_start.clamp(0.0, max_start);
                follow_sync.set((false, s, raw_start, raw_span));
                s
            };
            (start, span, pos, playing)
        });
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
                let (dx, dy) = e.delta.xy();
                if dx.abs() < 0.05 && dy.abs() < 0.05 {
                    return;
                }
                let (mut vs, mut vsp, _, _) = displayed.get_untracked();
                let w = roll_size.get_untracked().0;
                let grid_w = (w - MIDI_PIANO_KEY_W).max(40.0);
                let max_sp = dur_s.max(4.0);
                if dx.abs() > 0.05 {
                    vs = (vs + (f64::from(dx) / f64::from(grid_w)) * vsp * 1.2)
                        .clamp(0.0, (dur_s - vsp).max(0.0));
                }
                if dy.abs() > 0.05 {
                    let anchor_frac =
                        f64::from(((e.position.x.0 - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0));
                    let anchor_t = vs + anchor_frac * vsp;
                    let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                    vsp = (vsp * factor).clamp(2.0, max_sp);
                    vs = (anchor_t - anchor_frac * vsp).clamp(0.0, (dur_s - vsp).max(0.0));
                }
                view_window.set((vs, vsp));
            })
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                req.claim();
            }))
            .keep_touches(true)
            .on_responder_grant(move |e: &ResponderEvent| {
                if e.location.x.0 < MIDI_PIANO_KEY_W {
                    return;
                }
                let (start, span, _, _) = displayed.get_untracked();
                let w = roll_size.get_untracked().0;
                let pos = position_at(e.location.x.0, w, start, span, dur_s);
                let grid_w = (w - MIDI_PIANO_KEY_W).max(1.0);
                let x_of =
                    |t: f64| MIDI_PIANO_KEY_W + (((t - start) / span.max(0.1)) as f32) * grid_w;
                if let Some((c0, c1)) = clip_range.get_untracked() {
                    let x0 = x_of(c0);
                    let x1 = x_of(c1);
                    if (e.location.x.0 - x0).abs() <= 8.0 {
                        clip_drag.set(Some(ClipDrag::ResizeStart {
                            start,
                            span,
                            fixed_end: c1,
                        }));
                        return;
                    }
                    if (e.location.x.0 - x1).abs() <= 8.0 {
                        clip_drag.set(Some(ClipDrag::ResizeEnd {
                            start,
                            span,
                            fixed_start: c0,
                        }));
                        return;
                    }
                    if e.location.y.0 <= canvas::MIDI_RULER_H
                        && e.location.x.0 > x0
                        && e.location.x.0 < x1
                    {
                        clip_drag.set(Some(ClipDrag::Move {
                            start,
                            span,
                            grab_offset: pos - c0,
                            len: c1 - c0,
                        }));
                        return;
                    }
                }
                if select_mode.get_untracked() {
                    clip_drag.set(Some(ClipDrag::New {
                        start,
                        span,
                        anchor: pos,
                    }));
                    return;
                }
                scrubbing.set(Some((start, span, pos)));
                if is_conn {
                    scrub_grant(pos, true);
                } else {
                    local_grant.set_scrubbing(true);
                    local_grant.seek(pos);
                }
            })
            .on_responder_move(move |e: &ResponderEvent| {
                let w = roll_size.get_untracked().0;
                let pan_at_edge = |x: f32, start: f64, span: f64| -> f64 {
                    let edge = 38.0_f32;
                    let left_lim = MIDI_PIANO_KEY_W + edge;
                    let right_lim = (w - edge).max(left_lim + 1.0);
                    let max_start = (dur_s - span).max(0.0);
                    if x > right_lim && start < max_start {
                        let k = f64::from(((x - right_lim) / edge).clamp(0.15, 2.5));
                        (start + span * 0.035 * k).min(max_start)
                    } else if x < left_lim && start > 0.0 {
                        let k = f64::from(((left_lim - x) / edge).clamp(0.15, 2.5));
                        (start - span * 0.035 * k).max(0.0)
                    } else {
                        start
                    }
                };
                if let Some(drag) = clip_drag.get_untracked() {
                    match drag {
                        ClipDrag::New {
                            start,
                            span,
                            anchor,
                        } => {
                            let next_start = pan_at_edge(e.location.x.0, start, span);
                            if (next_start - start).abs() > 1e-6 {
                                view_window.set((next_start, span));
                                clip_drag.set(Some(ClipDrag::New {
                                    start: next_start,
                                    span,
                                    anchor,
                                }));
                            }
                            let pos = position_at(e.location.x.0, w, next_start, span, dur_s);
                            let (a, b) = if pos >= anchor {
                                (anchor, pos)
                            } else {
                                (pos, anchor)
                            };
                            if b - a >= 0.08 {
                                clip_range.set(Some((a, b)));
                            }
                        }
                        ClipDrag::ResizeStart {
                            start,
                            span,
                            fixed_end,
                        } => {
                            let next_start = pan_at_edge(e.location.x.0, start, span);
                            if (next_start - start).abs() > 1e-6 {
                                view_window.set((next_start, span));
                                clip_drag.set(Some(ClipDrag::ResizeStart {
                                    start: next_start,
                                    span,
                                    fixed_end,
                                }));
                            }
                            let pos = position_at(e.location.x.0, w, next_start, span, dur_s)
                                .min((fixed_end - 0.15).max(0.0));
                            clip_range.set(Some((pos, fixed_end)));
                        }
                        ClipDrag::ResizeEnd {
                            start,
                            span,
                            fixed_start,
                        } => {
                            let next_start = pan_at_edge(e.location.x.0, start, span);
                            if (next_start - start).abs() > 1e-6 {
                                view_window.set((next_start, span));
                                clip_drag.set(Some(ClipDrag::ResizeEnd {
                                    start: next_start,
                                    span,
                                    fixed_start,
                                }));
                            }
                            let pos = position_at(e.location.x.0, w, next_start, span, dur_s)
                                .max((fixed_start + 0.15).min(dur_s));
                            clip_range.set(Some((fixed_start, pos)));
                        }
                        ClipDrag::Move {
                            start,
                            span,
                            grab_offset,
                            len,
                        } => {
                            let next_start = pan_at_edge(e.location.x.0, start, span);
                            if (next_start - start).abs() > 1e-6 {
                                view_window.set((next_start, span));
                                clip_drag.set(Some(ClipDrag::Move {
                                    start: next_start,
                                    span,
                                    grab_offset,
                                    len,
                                }));
                            }
                            let pos = position_at(e.location.x.0, w, next_start, span, dur_s);
                            let c0 = (pos - grab_offset).clamp(0.0, (dur_s - len).max(0.0));
                            clip_range.set(Some((c0, (c0 + len).min(dur_s))));
                        }
                    }
                    return;
                }
                if let Some((start, span, prev)) = scrubbing.get_untracked() {
                    let next_start = pan_at_edge(e.location.x.0, start, span);
                    if (next_start - start).abs() > 1e-6 {
                        view_window.set((next_start, span));
                    }
                    let pos = position_at(e.location.x.0, w, next_start, span, dur_s);
                    if (pos - prev).abs() >= 1e-4 || (next_start - start).abs() > 1e-6 {
                        scrubbing.set(Some((next_start, span, pos)));
                        if is_conn {
                            scrub_move(pos, true);
                        } else {
                            local_drag.seek(pos);
                        }
                    }
                }
            })
            .on_responder_release(move |e: &ResponderEvent| {
                if let Some(drag) = clip_drag.get_untracked() {
                    let (start, span) = match drag {
                        ClipDrag::New { start, span, .. }
                        | ClipDrag::ResizeStart { start, span, .. }
                        | ClipDrag::ResizeEnd { start, span, .. }
                        | ClipDrag::Move { start, span, .. } => (start, span),
                    };
                    view_window.set((start, span));
                    clip_drag.set(None);
                    if let Some((c0, _)) = clip_range.get_untracked() {
                        if is_conn {
                            scrub_release(c0, false);
                        } else {
                            local_seek.set_scrubbing(false);
                            local_seek.seek(c0);
                        }
                    }
                    return;
                }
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
                    if is_conn {
                        scrub_release(pos, false);
                    } else {
                        local_seek.set_scrubbing(false);
                        local_seek.seek(pos);
                    }
                }
            })
            .on_responder_terminate(move |_: &ResponderEvent| {
                if let Some(drag) = clip_drag.get_untracked() {
                    let (start, span) = match drag {
                        ClipDrag::New { start, span, .. }
                        | ClipDrag::ResizeStart { start, span, .. }
                        | ClipDrag::ResizeEnd { start, span, .. }
                        | ClipDrag::Move { start, span, .. } => (start, span),
                    };
                    view_window.set((start, span));
                    clip_drag.set(None);
                    return;
                }
                if let Some((start, span, pos)) = scrubbing.get_untracked() {
                    view_window.set((start, span));
                    scrubbing.set(None);
                    if is_conn {
                        scrub_term(pos, false);
                    } else {
                        local_term.set_scrubbing(false);
                        local_term.seek(pos);
                    }
                }
            })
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
                        clip_range.get(),
                        dark(),
                    )
                })
                .size_full(),
            );

        let overview_bar = view()
            .w_full()
            .h(px(20.0))
            .cursor(Cursor::Pointer)
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                req.claim();
            }))
            .keep_touches(true)
            .on_responder_grant(move |e: &ResponderEvent| {
                if e.location.x.0 < MIDI_PIANO_KEY_W {
                    return;
                }
                let w = roll_size.get_untracked().0;
                let (vs, vsp, _, _) = displayed.get_untracked();
                let t = position_at(e.location.x.0, w, 0.0, dur_s, dur_s);
                let grab = if t >= vs && t <= vs + vsp {
                    t - vs
                } else {
                    let next = (t - vsp * 0.5).clamp(0.0, (dur_s - vsp).max(0.0));
                    view_window.set((next, vsp));
                    vsp * 0.5
                };
                overview_drag.set(Some((grab, vsp)));
            })
            .on_responder_move(move |e: &ResponderEvent| {
                if let Some((grab, vsp)) = overview_drag.get_untracked() {
                    let w = roll_size.get_untracked().0;
                    let t = position_at(e.location.x.0, w, 0.0, dur_s, dur_s);
                    let next = (t - grab).clamp(0.0, (dur_s - vsp).max(0.0));
                    view_window.set((next, vsp));
                }
            })
            .on_responder_release(move |_: &ResponderEvent| {
                overview_drag.set(None);
            })
            .on_responder_terminate(move |_: &ResponderEvent| {
                overview_drag.set(None);
            })
            .child(
                canvas(move || {
                    let (w, _) = roll_size.get();
                    let (vs, eff_sp, cur_s, _) = displayed.get();
                    paint_midi_overview_bar(
                        w,
                        20.0,
                        &notes_overview,
                        min_p,
                        max_p,
                        dur_s,
                        cur_s,
                        vs,
                        eff_sp,
                        clip_range.get(),
                        dark(),
                    )
                })
                .size_full(),
            );

        let c_mic_bar = c.clone();
        let fast_mic = fast_sig;
        let full_mic = c.link_full;
        let mic_active_bar =
            computed(move || full_mic.get()["sound"]["audio"]["micActive"] == true);
        let mic_strip = dynamic(move || {
            if !mic_active_bar.get() {
                return view().into_element();
            }
            let cm_src = c_mic_bar.clone();
            let cm_dev = c_mic_bar.clone();
            let cm_gate = c_mic_bar.clone();
            let cm_gain = c_mic_bar.clone();
            let cm_stop = c_mic_bar.clone();
            let gate_memo = computed(move || {
                full_mic.get()["sound"]["audio"]["micNoiseGate"]
                    .as_bool()
                    .unwrap_or(false)
            });
            let gain_memo = computed(move || {
                fast_mic.get()["sound"]["audio"]["micGain"]
                    .as_f64()
                    .or_else(|| full_mic.get()["sound"]["audio"]["micGain"].as_f64())
                    .unwrap_or(1.0)
            });
            let src_memo = computed(move || {
                let a = &full_mic.get()["sound"]["audio"];
                (
                    a["liveSource"].as_str().unwrap_or("loopback").to_owned(),
                    a["liveDeviceId"].as_str().unwrap_or("").to_owned(),
                    a["liveDevices"].as_array().cloned().unwrap_or_default(),
                )
            });
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .px_3()
                .py_1p5()
                .gap_2()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child({
                            let sys_src = if cfg!(target_os = "linux") {
                                "virtual_speaker"
                            } else {
                                "loopback"
                            };
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    text("音频来源")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(choice_bar_reactive(
                                    move || {
                                        let (src, _, _) = src_memo.get();
                                        if src == "mic" {
                                            "mic".to_owned()
                                        } else {
                                            sys_src.to_owned()
                                        }
                                    },
                                    &[(sys_src, "系统声音"), ("mic", "麦克风")],
                                    true,
                                    false,
                                    move |v| {
                                        cm_src.call_rtlink(
                                            "audio.mic_set",
                                            json!({"source": v}),
                                            None,
                                        );
                                    },
                                ))
                        })
                        .child(
                            view().w(px(120.0)).h(px(10.0)).child(
                                canvas(move || {
                                    let lvl = fast_mic.get()["sound"]["audio"]["micLevelPct"]
                                        .as_f64()
                                        .unwrap_or(0.0)
                                        .clamp(0.0, 100.0)
                                        as f32;
                                    paint_mic_vu_meter(120.0, 10.0, lvl, dark())
                                })
                                .size_full(),
                            ),
                        )
                        .child(dynamic(move || {
                            let af = &fast_mic.get()["sound"]["audio"];
                            let buf_pct = af["bufferPct"].as_f64().unwrap_or(0.0);
                            let ms = (buf_pct / 100.0 * 256.0).round();
                            text(format!("缓冲 {ms:.0} ms"))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(dynamic(move || {
                            let (cur_src, cur_dev, devs) = src_memo.get();
                            if cur_src == "loopback" || devs.is_empty() {
                                return view().into_element();
                            }
                            let cd = cm_dev.clone();
                            let mut opts = Vec::with_capacity(devs.len() + 1);
                            opts.push(json!({"value": "", "label": "自动默认设备"}));
                            for d in devs {
                                if let (Some(id), Some(lbl)) =
                                    (d["id"].as_str(), d["label"].as_str())
                                {
                                    opts.push(json!({"value": id, "label": lbl}));
                                }
                            }
                            view()
                                .min_w(px(150.0))
                                .max_w(px(220.0))
                                .child(dropdown_select(
                                    &json!(cur_dev),
                                    &opts,
                                    "选择输入设备",
                                    0.0,
                                    move |v| {
                                        if let Some(id) = v.as_str() {
                                            cd.call_rtlink(
                                                "audio.mic_set",
                                                json!({"deviceId": id}),
                                                None,
                                            );
                                        }
                                    },
                                ))
                                .into_element()
                        }))
                        .child({
                            let sp_m = computed(|| 5.0_f64);
                            let u_m = computed(|| "×".to_owned());
                            let (_, gain_slider) = make_synced_slider(
                                gain_memo.get_untracked(),
                                gain_memo,
                                sp_m,
                                Some(0.25),
                                Some(8.0),
                                Some(5.0),
                                24.0,
                                false,
                                u_m,
                                live_parameter(cm_gain, "audio.mic_set", "gain"),
                            );
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    text("增益")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(view().w(px(120.0)).child(gain_slider))
                        })
                        .child(dynamic(move || {
                            let ng = gate_memo.get();
                            let cg = cm_gate.clone();
                            compact_btn("降噪门限", ng, move || {
                                cg.call_rtlink("audio.mic_set", json!({"noiseGate": !ng}), None);
                            })
                        }))
                        .child(action_btn(
                            "停止",
                            Some("stop"),
                            BtnTone::Danger,
                            false,
                            move || {
                                cm_stop.call_rtlink("audio.mic_stop", json!({}), None);
                            },
                        )),
                )
                .into_element()
        });

        let c_rec_bar = c.clone();
        let fast_rec = fast_sig;
        let full_rec = c.link_full;
        let rec_active_bar =
            computed(move || full_rec.get()["sound"]["audio"]["recording"] == true);
        let rec_strip = dynamic(move || {
            if !rec_active_bar.get() {
                return view().into_element();
            }
            let cr_dev = c_rec_bar.clone();
            let cr_save = c_rec_bar.clone();
            let cr_cancel = c_rec_bar.clone();
            let rec_dev_memo = computed(move || {
                let a = &full_rec.get()["sound"]["audio"];
                (
                    a["recordDeviceId"].as_str().unwrap_or("").to_owned(),
                    a["liveDevices"].as_array().cloned().unwrap_or_default(),
                )
            });
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .px_3()
                .py_1p5()
                .gap_2()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(status_badge("录音中", "danger"))
                        .child(dynamic(move || {
                            let s = fast_rec.get()["sound"]["audio"]["recordDurationS"]
                                .as_f64()
                                .unwrap_or(0.0)
                                .max(0.0);
                            let mins = (s / 60.0).floor() as u64;
                            let secs = s - (mins as f64) * 60.0;
                            text(format!("{mins}:{secs:04.1}"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY)
                                .into_element()
                        }))
                        .child(
                            view().w(px(120.0)).h(px(10.0)).child(
                                canvas(move || {
                                    let lvl = fast_rec.get()["sound"]["audio"]["recordLevelPct"]
                                        .as_f64()
                                        .unwrap_or(0.0)
                                        .clamp(0.0, 100.0)
                                        as f32;
                                    paint_mic_vu_meter(120.0, 10.0, lvl, dark())
                                })
                                .size_full(),
                            ),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(dynamic(move || {
                            let (cur_dev, devs) = rec_dev_memo.get();
                            if devs.is_empty() {
                                return view().into_element();
                            }
                            let cd = cr_dev.clone();
                            let mut opts = Vec::with_capacity(devs.len() + 1);
                            opts.push(json!({"value": "", "label": "默认麦克风"}));
                            for d in devs {
                                if let (Some(id), Some(lbl)) =
                                    (d["id"].as_str(), d["label"].as_str())
                                {
                                    opts.push(json!({"value": id, "label": lbl}));
                                }
                            }
                            view()
                                .min_w(px(140.0))
                                .max_w(px(210.0))
                                .child(dropdown_select(
                                    &json!(cur_dev),
                                    &opts,
                                    "选择麦克风",
                                    0.0,
                                    move |v| {
                                        if let Some(id) = v.as_str() {
                                            cd.call_rtlink(
                                                "audio.record_start",
                                                json!({"deviceId": id}),
                                                None,
                                            );
                                        }
                                    },
                                ))
                                .into_element()
                        }))
                        .child(action_btn(
                            "完成录音",
                            Some("check"),
                            BtnTone::Primary,
                            false,
                            move || {
                                cr_save.call_rtlink(
                                    "audio.record_stop",
                                    json!({"save": true}),
                                    Some("录音已保存, 点击播放即可发声"),
                                );
                            },
                        ))
                        .child(action_btn(
                            "取消",
                            Some("x"),
                            BtnTone::Outline,
                            false,
                            move || {
                                cr_cancel.call_rtlink(
                                    "audio.record_stop",
                                    json!({"save": false}),
                                    None,
                                );
                            },
                        )),
                )
                .into_element()
        });

        let c_kb = c.clone();
        let l_kb = local.clone();
        let keyboard_dock = if kb_open {
            keyboard::render(&c_kb, is_conn, l_kb, live_pitches)
        } else {
            view().into_element()
        };

        let controls = settings::render(
            &c,
            file_controls,
            clip_range,
            select_mode,
            audio_loaded,
            mic_active || recording || kb_open,
        );

        let build_spectrum_canvas = |fill_height: bool| {
            let fast_spec = fast_sig;
            let local_spec = local.state;
            let smooth = Rc::new(std::cell::RefCell::new(([0.0_f32; 32], [0.0_f32; 32])));
            let mut box_v = view().w_full().on_layout(
                move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    let s = (b.size.width.0.max(180.0), b.size.height.0.max(72.0));
                    let (ow, oh) = spectrum_size.get_untracked();
                    if (ow - s.0).abs() >= 0.5 || (oh - s.1).abs() >= 0.5 {
                        spectrum_size.set(s);
                    }
                },
            );
            box_v = if fill_height {
                box_v.flex_1().min_h(px(140.0))
            } else {
                box_v.size_full()
            };
            box_v
                .child(
                    canvas(move || {
                        let (w, h) = spectrum_size.get();
                        let _ = kb_spec_tick.get();
                        let mut raw = if is_conn || recording {
                            let mut arr = [0.0_f32; 32];
                            if let Some(items) =
                                fast_spec.get()["sound"]["audio"]["spectrum"].as_array()
                            {
                                for (dst, v) in arr.iter_mut().zip(items.iter()) {
                                    *dst = (v.as_u64().unwrap_or(0).min(255) as f32) / 255.0;
                                }
                            }
                            arr
                        } else {
                            let st = local_spec.get();
                            let mut arr = [0.0_f32; 32];
                            for (dst, &v) in arr.iter_mut().zip(st.spectrum.iter()) {
                                *dst = f32::from(v) / 255.0;
                            }
                            arr
                        };
                        let kb_raw = keyboard_pitches_spectrum(&live_pitches.get());
                        for i in 0..32 {
                            if kb_raw[i] > raw[i] {
                                raw[i] = kb_raw[i];
                            }
                        }
                        let mut st = smooth.borrow_mut();
                        let (ref mut bands, ref mut peaks) = *st;
                        for i in 0..32 {
                            let target = raw[i];
                            bands[i] = if target >= bands[i] {
                                bands[i] + (target - bands[i]) * 0.65
                            } else {
                                bands[i] * 0.78 + target * 0.22
                            };
                            if bands[i] >= peaks[i] {
                                peaks[i] = bands[i];
                            } else {
                                peaks[i] = (peaks[i] - 0.024).max(bands[i]);
                            }
                        }
                        paint_audio_spectrum_canvas(w, h, bands, peaks, dark())
                    })
                    .size_full(),
                )
                .into_element()
        };

        if mic_active || recording || kb_open {
            let body = if kb_open {
                keyboard_split_pane(
                    build_spectrum_canvas(false),
                    keyboard_dock,
                    keyboard_split_h,
                    keyboard_h,
                )
            } else {
                build_spectrum_canvas(true)
            };
            let live_view = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(top_bar)
                .child(mic_strip)
                .child(rec_strip)
                .child(body)
                .into_element();
            return (live_view, controls);
        }

        if audio_loaded {
            let peaks_paint = Rc::clone(&audio_peaks);
            let rms_paint = Rc::clone(&audio_rms);
            let overview_src = if !audio_rms.is_empty() {
                Rc::clone(&audio_rms)
            } else {
                Rc::clone(&audio_peaks)
            };
            let fast_wave = fast_sig;
            let local_wave_state = local.state;
            let local_wave_grant = local.clone();
            let local_wave_move = local.clone();
            let local_wave_rel = local.clone();
            let local_wave_term = local.clone();
            let a_scrub_grant = audio_scrub_send.clone();
            let a_scrub_move = audio_scrub_send.clone();
            let a_scrub_rel = audio_scrub_send.clone();

            let audio_playback = computed(move || {
                if is_conn {
                    let af = &fast_wave.get()["sound"]["audio"];
                    (
                        af["positionS"].as_f64().unwrap_or(0.0),
                        af["playing"] == true && af["paused"] != true,
                    )
                } else {
                    let st = local_wave_state.get();
                    (st.position_s, st.playing && !st.paused)
                }
            });

            let audio_follow =
                Rc::new(std::cell::Cell::new((false, 0.0_f64, 0.0_f64, audio_dur_s)));
            let audio_follow_sync = audio_follow.clone();
            let audio_displayed = computed(move || {
                let (pos, playing) = audio_playback.get();
                if let Some((start, span, preview)) = scrubbing.get() {
                    return (start, span, preview, playing);
                }
                let (raw_start, raw_span) = audio_view_window.get();
                let span = raw_span.clamp(2.0_f64.min(audio_dur_s), audio_dur_s.max(2.0));
                let max_start = (audio_dur_s - span).max(0.0);
                let (was_playing, last_start, prev_raw_start, prev_raw_span) =
                    audio_follow_sync.get();
                let manual_changed = (raw_start - prev_raw_start).abs() > 1e-6
                    || (raw_span - prev_raw_span).abs() > 1e-6;
                let start = if playing {
                    let base = if !was_playing || manual_changed {
                        raw_start.clamp(0.0, max_start)
                    } else {
                        last_start.clamp(0.0, max_start)
                    };
                    let right_edge = base + span * 0.85;
                    let s = if pos > right_edge {
                        (pos - span * 0.85).clamp(0.0, max_start)
                    } else if pos < base {
                        (pos - span * 0.12).clamp(0.0, max_start)
                    } else {
                        base
                    };
                    audio_follow_sync.set((true, s, raw_start, raw_span));
                    s
                } else if was_playing {
                    let s = last_start.clamp(0.0, max_start);
                    audio_follow_sync.set((false, s, s, span));
                    audio_view_window.set((s, span));
                    s
                } else {
                    let s = raw_start.clamp(0.0, max_start);
                    audio_follow_sync.set((false, s, raw_start, raw_span));
                    s
                };
                (start, span, pos, playing)
            });

            let wave_pos_at = move |x: f32, width: f32, start: f64, span: f64| -> f64 {
                let pad = 12.0_f32;
                let frac = ((x - pad) / (width - pad * 2.0).max(1.0)).clamp(0.0, 1.0);
                (start + span * f64::from(frac)).clamp(0.0, audio_dur_s)
            };

            let wave_canvas = view()
                .size_full()
                .cursor(Cursor::Pointer)
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let s = (b.size.width.0.max(200.0), b.size.height.0.max(120.0));
                        let (ow, oh) = roll_size.get_untracked();
                        if (ow - s.0).abs() >= 0.5 || (oh - s.1).abs() >= 0.5 {
                            roll_size.set(s);
                        }
                    },
                )
                .on_wheel(move |e: &WheelEvent| {
                    let (dx, dy) = e.delta.xy();
                    if dx.abs() < 0.05 && dy.abs() < 0.05 {
                        return;
                    }
                    let (mut vs, mut vsp, _, _) = audio_displayed.get_untracked();
                    let w = roll_size.get_untracked().0;
                    let pad = 12.0_f32;
                    let grid_w = (w - pad * 2.0).max(40.0);
                    let min_sp = 2.0_f64.min(audio_dur_s);
                    let max_sp = audio_dur_s.max(2.0);
                    if dx.abs() > 0.05 {
                        vs = (vs + (f64::from(dx) / f64::from(grid_w)) * vsp * 1.2)
                            .clamp(0.0, (audio_dur_s - vsp).max(0.0));
                    }
                    if dy.abs() > 0.05 {
                        let anchor_frac =
                            f64::from(((e.position.x.0 - pad) / grid_w).clamp(0.0, 1.0));
                        let anchor_t = vs + anchor_frac * vsp;
                        let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                        vsp = (vsp * factor).clamp(min_sp, max_sp);
                        vs =
                            (anchor_t - anchor_frac * vsp).clamp(0.0, (audio_dur_s - vsp).max(0.0));
                    }
                    audio_view_window.set((vs, vsp));
                })
                .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                    req.claim();
                }))
                .keep_touches(true)
                .on_responder_grant(move |e: &ResponderEvent| {
                    let (start, span, _, _) = audio_displayed.get_untracked();
                    let w = roll_size.get_untracked().0;
                    let pos = wave_pos_at(e.location.x.0, w, start, span);
                    scrubbing.set(Some((start, span, pos)));
                    if is_conn {
                        a_scrub_grant(pos, true);
                    } else {
                        local_wave_grant.set_scrubbing(true);
                        local_wave_grant.seek(pos);
                    }
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let Some((start, span, _)) = scrubbing.get_untracked() else {
                        return;
                    };
                    let w = roll_size.get_untracked().0;
                    let pad = 12.0_f32;
                    let edge = 36.0_f32;
                    let left_lim = pad + edge;
                    let right_lim = (w - pad - edge).max(left_lim + 1.0);
                    let max_start = (audio_dur_s - span).max(0.0);
                    let next_start = if e.location.x.0 > right_lim && start < max_start {
                        let k = f64::from(((e.location.x.0 - right_lim) / edge).clamp(0.15, 2.5));
                        (start + span * 0.035 * k).min(max_start)
                    } else if e.location.x.0 < left_lim && start > 0.0 {
                        let k = f64::from(((left_lim - e.location.x.0) / edge).clamp(0.15, 2.5));
                        (start - span * 0.035 * k).max(0.0)
                    } else {
                        start
                    };
                    if (next_start - start).abs() > 1e-6 {
                        audio_view_window.set((next_start, span));
                    }
                    let pos = wave_pos_at(e.location.x.0, w, next_start, span);
                    scrubbing.set(Some((next_start, span, pos)));
                    if is_conn {
                        a_scrub_move(pos, true);
                    } else {
                        local_wave_move.seek(pos);
                    }
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    if let Some((_, _, pos)) = scrubbing.get_untracked() {
                        scrubbing.set(None);
                        if is_conn {
                            a_scrub_rel(pos, false);
                        } else {
                            local_wave_rel.set_scrubbing(false);
                            local_wave_rel.seek(pos);
                        }
                    }
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    if let Some((_, _, _)) = scrubbing.get_untracked() {
                        scrubbing.set(None);
                        if !is_conn {
                            local_wave_term.set_scrubbing(false);
                        }
                    }
                })
                .child(
                    canvas(move || {
                        let (w, h) = roll_size.get();
                        let (vs, eff_sp, cur_s, playing) = audio_displayed.get();
                        paint_audio_waveform_canvas(
                            w,
                            h,
                            &peaks_paint,
                            &rms_paint,
                            audio_dur_s,
                            cur_s,
                            vs,
                            eff_sp,
                            playing,
                            dark(),
                        )
                    })
                    .size_full(),
                );

            let audio_overview_bar = view()
                .w_full()
                .h(px(20.0))
                .flex_shrink_0()
                .cursor(Cursor::Pointer)
                .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                    req.claim();
                }))
                .keep_touches(true)
                .on_responder_grant(move |e: &ResponderEvent| {
                    let w = roll_size.get_untracked().0;
                    let (vs, vsp, _, _) = audio_displayed.get_untracked();
                    let t = wave_pos_at(e.location.x.0, w, 0.0, audio_dur_s);
                    let grab = if t >= vs && t <= vs + vsp {
                        t - vs
                    } else {
                        let next = (t - vsp * 0.5).clamp(0.0, (audio_dur_s - vsp).max(0.0));
                        audio_view_window.set((next, vsp));
                        vsp * 0.5
                    };
                    overview_drag.set(Some((grab, vsp)));
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    if let Some((grab, vsp)) = overview_drag.get_untracked() {
                        let w = roll_size.get_untracked().0;
                        let t = wave_pos_at(e.location.x.0, w, 0.0, audio_dur_s);
                        let next = (t - grab).clamp(0.0, (audio_dur_s - vsp).max(0.0));
                        audio_view_window.set((next, vsp));
                    }
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    overview_drag.set(None);
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    overview_drag.set(None);
                })
                .child(
                    canvas(move || {
                        let (w, _) = roll_size.get();
                        let (vs, eff_sp, cur_s, _) = audio_displayed.get();
                        paint_audio_overview_bar(
                            w,
                            20.0,
                            &overview_src,
                            audio_dur_s,
                            cur_s,
                            vs,
                            eff_sp,
                            dark(),
                        )
                    })
                    .size_full(),
                );

            let audio_view = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(top_bar)
                .child(mic_strip)
                .child(audio_split_pane(
                    wave_canvas.into_element(),
                    build_spectrum_canvas(false),
                    audio_split_h,
                    audio_spectrum_h,
                ))
                .child(audio_overview_bar)
                .child(keyboard_dock)
                .into_element();
            return (audio_view, controls);
        }

        let piano = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .child(top_bar)
            .child(mic_strip)
            .child(roll_canvas)
            .child(overview_bar)
            .child(keyboard_dock)
            .into_element();
        (piano, controls)
    })
}

fn keyboard_pitches_spectrum(pitches: &std::collections::BTreeSet<u8>) -> [f32; 32] {
    let mut out = [0.0_f32; 32];
    if pitches.is_empty() {
        return out;
    }
    let f_min = 60.0_f32;
    let f_max = 7600.0_f32;
    let log_span = (f_max / f_min).ln();
    let harmonics = [(1.0_f32, 0.92_f32), (2.0, 0.56), (3.0, 0.30), (4.0, 0.16)];
    for &pitch in pitches {
        let f0 = 440.0_f32 * 2.0_f32.powf((f32::from(pitch) - 69.0) / 12.0);
        for &(mult, amp) in &harmonics {
            let hz = f0 * mult;
            if !(f_min * 0.8..=f_max * 1.1).contains(&hz) {
                continue;
            }
            let pos = ((hz / f_min).ln() / log_span) * 31.0;
            for (i, slot) in out.iter_mut().enumerate() {
                let d = i as f32 - pos;
                let contrib = amp * (-0.5 * d * d / 0.85).exp();
                if contrib > *slot {
                    *slot = contrib;
                }
            }
        }
    }
    out
}

fn paint_mic_vu_meter(
    width: f32,
    height: f32,
    level_pct: f32,
    is_dark: bool,
) -> nsh_core::element::Painter {
    use crate::ui::canvas_plot::{rect_bounds, rgb_c};
    let track = if is_dark {
        [38, 43, 52]
    } else {
        [222, 226, 234]
    };
    let fill_col = if level_pct > 82.0 {
        [235, 76, 86]
    } else if level_pct > 55.0 {
        [238, 178, 46]
    } else if is_dark {
        [186, 232, 92]
    } else {
        [132, 184, 24]
    };
    let fill_w = (width * (level_pct / 100.0).clamp(0.0, 1.0)).max(0.0);
    let mut p = nsh_core::element::Painter::new()
        .fill_style(rgb_c(track[0], track[1], track[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, width, height), px(height * 0.5))
        .fill();
    if fill_w >= 2.0 {
        p = p
            .fill_style(rgb_c(fill_col[0], fill_col[1], fill_col[2]))
            .begin_path()
            .round_rect(rect_bounds(0.0, 0.0, fill_w, height), px(height * 0.5))
            .fill();
    }
    p
}

fn audio_scrubber(ctx: StudioCtx) -> impl Fn(f64, bool) + Clone {
    let pending = Rc::new(std::cell::Cell::new(None::<(f64, bool)>));
    let busy = Rc::new(std::cell::Cell::new(false));
    move |pos, active| {
        pending.set(Some((pos, active)));
        if busy.replace(true) {
            return;
        }
        let queue = pending.clone();
        let running = busy.clone();
        let sender = ctx.clone();
        ctx.spawn_task(async move {
            while let Some((position, scrubbing)) = queue.take() {
                let orch = sender.orch.clone();
                let reply = nsh_core::element::blocking(move || {
                    let reply = orch.call("rtlink", "audio.seek", json!({"positionS": position}));
                    if scrubbing {
                        std::thread::sleep(std::time::Duration::from_millis(35));
                    }
                    reply
                })
                .await;
                match reply {
                    Ok(Ok(payload)) if queue.get().is_none() => {
                        sender.apply_rtlink_payload(payload, None)
                    }
                    Ok(Ok(_)) => (),
                    Ok(Err(e)) => {
                        sender.push_toast("danger", "进度跳转失败", e);
                        break;
                    }
                    Err(_) => {
                        sender.push_toast("danger", "进度跳转失败", "通信任务异常退出");
                        break;
                    }
                }
            }
            running.set(false);
        });
    }
}

fn midi_scrubber(ctx: StudioCtx) -> impl Fn(f64, bool) + Clone {
    let pending = Rc::new(std::cell::Cell::new(None::<(f64, bool)>));
    let busy = Rc::new(std::cell::Cell::new(false));
    move |pos, active| {
        pending.set(Some((pos, active)));
        if busy.replace(true) {
            return;
        }
        let queue = pending.clone();
        let running = busy.clone();
        let sender = ctx.clone();
        ctx.spawn_task(async move {
            while let Some((position, scrubbing)) = queue.take() {
                let orch = sender.orch.clone();
                let reply = nsh_core::element::blocking(move || {
                    let reply = orch.call(
                        "rtlink",
                        "sound.seek",
                        json!({"positionS": position, "scrubbing": scrubbing}),
                    );
                    if scrubbing {
                        std::thread::sleep(std::time::Duration::from_millis(12));
                    }
                    reply
                })
                .await;
                match reply {
                    Ok(Ok(payload)) if queue.get().is_none() => {
                        sender.apply_rtlink_payload(payload, None)
                    }
                    Ok(Ok(_)) => (),
                    Ok(Err(e)) => {
                        sender.push_toast("danger", "参数更新失败", e);
                        break;
                    }
                    Err(_) => {
                        sender.push_toast("danger", "参数更新失败", "通信任务异常退出");
                        break;
                    }
                }
            }
            running.set(false);
        });
    }
}

fn clamp_split_bottom_height(
    desired: f32,
    container_h: f32,
    top_min_h: f32,
    bottom_min_h: f32,
) -> f32 {
    if !container_h.is_finite() || container_h <= 1.0 {
        return desired.max(bottom_min_h);
    }
    let usable = (container_h - AUDIO_SPLIT_HANDLE_PX).max(0.0);
    let min_h = bottom_min_h.min(usable * 0.45);
    let max_h = (usable - top_min_h).max(min_h);
    desired.clamp(min_h, max_h)
}

fn drag_split_bottom_height(
    start_h: f32,
    delta_y: f32,
    container_h: f32,
    top_min_h: f32,
    bottom_min_h: f32,
) -> f32 {
    clamp_split_bottom_height(start_h - delta_y, container_h, top_min_h, bottom_min_h)
}

fn vertical_split_handle(
    container_h: Signal<f32>,
    bottom_h: Signal<f32>,
    cfg: VerticalSplitConfig,
) -> AnyElement {
    let dragging = signal(false);
    let anchor = Rc::new(std::cell::Cell::new((0.0_f32, cfg.default_bottom_h)));
    let a_grant = Rc::clone(&anchor);
    let a_move = Rc::clone(&anchor);
    view()
        .test_id(cfg.handle_test_id)
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(AUDIO_SPLIT_HANDLE_PX))
        .flex_shrink_0()
        .cursor(Cursor::RowResize)
        .bg(move || {
            if dragging.get() {
                pal::primary()
            } else {
                pal::BORDER
            }
        })
        .hover(|h| h.bg(pal::primary_border()))
        .on_press(move |e: &PressEvent| {
            if e.clicks >= 2 {
                bottom_h.set(cfg.default_bottom_h);
            }
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let start_h = clamp_split_bottom_height(
                bottom_h.get_untracked(),
                container_h.get_untracked(),
                cfg.top_min_h,
                cfg.bottom_min_h,
            );
            a_grant.set((e.gesture.delta.y.0, start_h));
            dragging.set(true);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (y0, h0) = a_move.get();
            let dy = e.gesture.delta.y.0 - y0;
            let next = drag_split_bottom_height(
                h0,
                dy,
                container_h.get_untracked(),
                cfg.top_min_h,
                cfg.bottom_min_h,
            );
            if (next - bottom_h.get_untracked()).abs() > 1e-3 {
                bottom_h.set(next);
            }
        })
        .on_responder_release(move |_: &ResponderEvent| dragging.set(false))
        .on_responder_terminate(move |_: &ResponderEvent| dragging.set(false))
        .child(view().w(px(28.0)).h(px(2.5)).rounded_full().bg(move || {
            if dragging.get() {
                pal::brand_ink()
            } else {
                pal::BORDER_STRONG
            }
        }))
        .into_element()
}

fn vertical_split_pane(
    top: AnyElement,
    bottom: AnyElement,
    container_h: Signal<f32>,
    bottom_h: Signal<f32>,
    cfg: VerticalSplitConfig,
) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let h = b.size.height.0;
                if (h - container_h.get_untracked()).abs() >= 0.5 {
                    container_h.set(h);
                }
            },
        )
        .child(
            view()
                .test_id(cfg.top_test_id)
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(top),
        )
        .child(vertical_split_handle(container_h, bottom_h, cfg))
        .child(
            view()
                .test_id(cfg.bottom_test_id)
                .flex()
                .flex_col()
                .w_full()
                .h(move || {
                    px(clamp_split_bottom_height(
                        bottom_h.get(),
                        container_h.get(),
                        cfg.top_min_h,
                        cfg.bottom_min_h,
                    ))
                })
                .flex_shrink_0()
                .overflow_hidden()
                .child(bottom),
        )
        .into_element()
}

fn audio_split_pane(
    top: AnyElement,
    bottom: AnyElement,
    container_h: Signal<f32>,
    spectrum_h: Signal<f32>,
) -> AnyElement {
    vertical_split_pane(top, bottom, container_h, spectrum_h, AUDIO_SPLIT_CONFIG)
}

fn keyboard_split_pane(
    top: AnyElement,
    bottom: AnyElement,
    container_h: Signal<f32>,
    keyboard_h: Signal<f32>,
) -> AnyElement {
    vertical_split_pane(top, bottom, container_h, keyboard_h, KEYBOARD_SPLIT_CONFIG)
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

    #[test]
    fn audio_split_height_clamps_and_tracks_vertical_drag() {
        let clamp = |desired: f32, ch: f32| {
            clamp_split_bottom_height(
                desired,
                ch,
                AUDIO_SPLIT_CONFIG.top_min_h,
                AUDIO_SPLIT_CONFIG.bottom_min_h,
            )
        };
        let drag = |start_h: f32, dy: f32, ch: f32| {
            drag_split_bottom_height(
                start_h,
                dy,
                ch,
                AUDIO_SPLIT_CONFIG.top_min_h,
                AUDIO_SPLIT_CONFIG.bottom_min_h,
            )
        };
        assert_eq!(
            clamp(AUDIO_SPECTRUM_DEFAULT_H, 0.0),
            AUDIO_SPECTRUM_DEFAULT_H
        );
        assert_eq!(clamp(20.0, 0.0), AUDIO_SPECTRUM_MIN_H);
        assert_eq!(drag(112.0, -88.0, 605.0), 200.0);
        assert_eq!(drag(200.0, 60.0, 605.0), 140.0);
        assert_eq!(
            drag(112.0, -900.0, 605.0),
            605.0 - AUDIO_SPLIT_HANDLE_PX - AUDIO_WAVE_MIN_H
        );
        assert_eq!(drag(112.0, 900.0, 605.0), AUDIO_SPECTRUM_MIN_H);
        let tight = clamp(200.0, 145.0);
        assert!((tight - 63.0).abs() < 1e-4);
    }

    #[test]
    fn keyboard_split_height_clamps_and_tracks_vertical_drag() {
        let clamp = |desired: f32, ch: f32| {
            clamp_split_bottom_height(
                desired,
                ch,
                KEYBOARD_SPLIT_CONFIG.top_min_h,
                KEYBOARD_SPLIT_CONFIG.bottom_min_h,
            )
        };
        let drag = |start_h: f32, dy: f32, ch: f32| {
            drag_split_bottom_height(
                start_h,
                dy,
                ch,
                KEYBOARD_SPLIT_CONFIG.top_min_h,
                KEYBOARD_SPLIT_CONFIG.bottom_min_h,
            )
        };
        assert_eq!(clamp(KEYBOARD_DEFAULT_H, 0.0), KEYBOARD_DEFAULT_H);
        assert_eq!(clamp(40.0, 0.0), KEYBOARD_MIN_H);
        assert_eq!(drag(126.0, -100.0, 605.0), 226.0);
        assert_eq!(drag(226.0, 40.0, 605.0), 186.0);
        assert_eq!(
            drag(126.0, -900.0, 605.0),
            605.0 - AUDIO_SPLIT_HANDLE_PX - AUDIO_SPECTRUM_MIN_H
        );
        assert_eq!(drag(126.0, 900.0, 605.0), KEYBOARD_MIN_H);
        let tight = clamp(240.0, 155.0);
        assert!((tight - 78.0).abs() < 1e-4);
    }

    #[test]
    fn dragging_audio_split_handle_resizes_top_and_bottom_panes_and_double_click_resets() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PointerType,
            PressEvent, ROOT_ID, TouchEvent, TouchPhase, TouchPoint, element::Root,
        };

        thread_local! {
            static CANVAS_HEIGHTS: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct AudioSplitDemoProps {}

        #[component]
        fn AudioSplitDemo(_props: AudioSplitDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let split_h = signal(0.0_f32);
            let spec_h = signal(AUDIO_SPECTRUM_DEFAULT_H);
            let top = view()
                .size_full()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        CANVAS_HEIGHTS.with(|c| {
                            let (_, bh) = c.get();
                            c.set((b.size.height.0, bh));
                        });
                    },
                )
                .into_element();
            let bottom = view()
                .size_full()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        CANVAS_HEIGHTS.with(|c| {
                            let (th, _) = c.get();
                            c.set((th, b.size.height.0));
                        });
                    },
                )
                .into_element();
            audio_split_pane(top, bottom, split_h, spec_h)
        }

        let flush = |core: &mut Core<ApproxTextEngine>| {
            let mut events = Vec::new();
            for _ in 0..8 {
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events.drain(..) {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                let _ = core.commit();
            }
            core.take_events(&mut events);
            assert!(events.is_empty());
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.0), px(605.0)));
        core.mount_root(&Root::new::<AudioSplitDemo>(AudioSplitDemoProps::default));
        let batch = core.commit().expect("initial mount");
        flush(&mut core);

        let find_id = |test_id: &str| -> NodeId {
            batch
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::ViewProps { id, props }
                        if props.test_id.as_deref() == Some(test_id) =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing test_id {test_id}"))
        };

        let wave_id = find_id("midi-audio-wave-pane");
        let handle_id = find_id("midi-audio-split-handle");
        let spec_id = find_id("midi-audio-spectrum-pane");

        let heights = |core: &Core<ApproxTextEngine>| -> (f32, f32, f32) {
            (
                core.measure(wave_id).unwrap().frame.size.height.0,
                core.measure(handle_id).unwrap().frame.size.height.0,
                core.measure(spec_id).unwrap().frame.size.height.0,
            )
        };

        assert_eq!(heights(&core), (488.0, 5.0, 112.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (488.0, 112.0));

        let send_touch = |core: &mut Core<ApproxTextEngine>, phase: TouchPhase, y: f32, ts: f64| {
            let pt = TouchPoint {
                id: 1,
                target: handle_id,
                path: vec![handle_id],
                page: Point::new(px(200.0), px(y)),
                location: Point::new(px(200.0), px(2.5)),
                changed: true,
                pointer_type: PointerType::Mouse,
                pressure: if phase == TouchPhase::End { 0.0 } else { 0.5 },
                tilt_x: 0.0,
                tilt_y: 0.0,
                coalesced: Vec::new(),
                eraser: false,
                barrel: false,
            };
            let ev = TouchEvent {
                phase,
                timestamp: ts,
                points: vec![pt],
                activated: None,
                modifiers: Default::default(),
            };
            core.component_event(
                ROOT_ID,
                EventKind::Touch,
                &EventPayload::Touch(Box::new(ev)),
            );
            let _ = core.commit();
            flush(core);
        };

        send_touch(&mut core, TouchPhase::Start, 490.0, 10.0);
        send_touch(&mut core, TouchPhase::Move, 350.0, 26.0);
        send_touch(&mut core, TouchPhase::End, 350.0, 42.0);
        assert_eq!(heights(&core), (348.0, 5.0, 252.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (348.0, 252.0));

        send_touch(&mut core, TouchPhase::Start, 350.0, 100.0);
        send_touch(&mut core, TouchPhase::Move, 10.0, 116.0);
        send_touch(&mut core, TouchPhase::End, 10.0, 132.0);
        assert_eq!(heights(&core), (120.0, 5.0, 480.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (120.0, 480.0));

        core.set_viewport(Size::new(px(800.0), px(305.0)));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (120.0, 5.0, 180.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (120.0, 180.0));

        core.set_viewport(Size::new(px(800.0), px(605.0)));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (120.0, 5.0, 480.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (120.0, 480.0));

        assert!(core.component_event(
            handle_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 2,
                ..Default::default()
            }),
        ));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (488.0, 5.0, 112.0));
        assert_eq!(CANVAS_HEIGHTS.with(|c| c.get()), (488.0, 112.0));
    }

    #[test]
    fn dragging_keyboard_split_handle_resizes_spectrum_and_keyboard_and_double_click_resets() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PointerType,
            PressEvent, ROOT_ID, TouchEvent, TouchPhase, TouchPoint, element::Root,
        };

        thread_local! {
            static KB_CANVAS_HEIGHTS: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct KeyboardSplitDemoProps {}

        #[component]
        fn KeyboardSplitDemo(
            _props: KeyboardSplitDemoProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let split_h = signal(0.0_f32);
            let kb_h = signal(KEYBOARD_DEFAULT_H);
            let spectrum = view()
                .size_full()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        KB_CANVAS_HEIGHTS.with(|c| {
                            let (_, bh) = c.get();
                            c.set((b.size.height.0, bh));
                        });
                    },
                )
                .into_element();
            let keyboard = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(view().w_full().h(px(33.0)).flex_shrink_0())
                .child(view().flex_1().w_full().min_h(px(0.0)).on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        KB_CANVAS_HEIGHTS.with(|c| {
                            let (th, _) = c.get();
                            c.set((th, b.size.height.0));
                        });
                    },
                ))
                .into_element();
            keyboard_split_pane(spectrum, keyboard, split_h, kb_h)
        }

        let flush = |core: &mut Core<ApproxTextEngine>| {
            let mut events = Vec::new();
            for _ in 0..8 {
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events.drain(..) {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                let _ = core.commit();
            }
            core.take_events(&mut events);
            assert!(events.is_empty());
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.0), px(605.0)));
        core.mount_root(&Root::new::<KeyboardSplitDemo>(
            KeyboardSplitDemoProps::default,
        ));
        let batch = core.commit().expect("initial mount");
        flush(&mut core);

        let find_id = |test_id: &str| -> NodeId {
            batch
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::ViewProps { id, props }
                        if props.test_id.as_deref() == Some(test_id) =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing test_id {test_id}"))
        };

        let spec_id = find_id("midi-keyboard-spectrum-pane");
        let handle_id = find_id("midi-keyboard-split-handle");
        let kb_id = find_id("midi-keyboard-pane");

        let heights = |core: &Core<ApproxTextEngine>| -> (f32, f32, f32) {
            (
                core.measure(spec_id).unwrap().frame.size.height.0,
                core.measure(handle_id).unwrap().frame.size.height.0,
                core.measure(kb_id).unwrap().frame.size.height.0,
            )
        };

        assert_eq!(heights(&core), (474.0, 5.0, 126.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (474.0, 93.0));

        let send_touch = |core: &mut Core<ApproxTextEngine>, phase: TouchPhase, y: f32, ts: f64| {
            let pt = TouchPoint {
                id: 1,
                target: handle_id,
                path: vec![handle_id],
                page: Point::new(px(200.0), px(y)),
                location: Point::new(px(200.0), px(2.5)),
                changed: true,
                pointer_type: PointerType::Mouse,
                pressure: if phase == TouchPhase::End { 0.0 } else { 0.5 },
                tilt_x: 0.0,
                tilt_y: 0.0,
                coalesced: Vec::new(),
                eraser: false,
                barrel: false,
            };
            let ev = TouchEvent {
                phase,
                timestamp: ts,
                points: vec![pt],
                activated: None,
                modifiers: Default::default(),
            };
            core.component_event(
                ROOT_ID,
                EventKind::Touch,
                &EventPayload::Touch(Box::new(ev)),
            );
            let _ = core.commit();
            flush(core);
        };

        send_touch(&mut core, TouchPhase::Start, 476.0, 10.0);
        send_touch(&mut core, TouchPhase::Move, 336.0, 26.0);
        send_touch(&mut core, TouchPhase::End, 336.0, 42.0);
        assert_eq!(heights(&core), (334.0, 5.0, 266.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (334.0, 233.0));

        send_touch(&mut core, TouchPhase::Start, 336.0, 100.0);
        send_touch(&mut core, TouchPhase::Move, 10.0, 116.0);
        send_touch(&mut core, TouchPhase::End, 10.0, 132.0);
        assert_eq!(heights(&core), (72.0, 5.0, 528.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (72.0, 495.0));

        send_touch(&mut core, TouchPhase::Start, 74.0, 200.0);
        send_touch(&mut core, TouchPhase::Move, 700.0, 216.0);
        send_touch(&mut core, TouchPhase::End, 700.0, 232.0);
        assert_eq!(heights(&core), (500.0, 5.0, 100.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (500.0, 67.0));

        send_touch(&mut core, TouchPhase::Start, 502.0, 300.0);
        send_touch(&mut core, TouchPhase::Move, 200.0, 316.0);
        send_touch(&mut core, TouchPhase::End, 200.0, 332.0);
        assert_eq!(heights(&core), (198.0, 5.0, 402.0));

        core.set_viewport(Size::new(px(800.0), px(305.0)));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (72.0, 5.0, 228.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (72.0, 195.0));

        core.set_viewport(Size::new(px(800.0), px(605.0)));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (198.0, 5.0, 402.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (198.0, 369.0));

        assert!(core.component_event(
            handle_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent {
                clicks: 2,
                ..Default::default()
            }),
        ));
        let _ = core.commit();
        flush(&mut core);
        assert_eq!(heights(&core), (474.0, 5.0, 126.0));
        assert_eq!(KB_CANVAS_HEIGHTS.with(|c| c.get()), (474.0, 93.0));
    }
}
