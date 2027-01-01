use crate::ui::state::StudioCtx;
use nsh_core::prelude::*;
pub use rtstudio_ui::ui;
use serde_json::{Value, json};
use std::rc::Rc;
mod acoustic;
mod audio;
mod band;
mod canvas;
mod keyboard;
mod local;
mod settings;
mod synth;
use crate::ui::{
    state::live_parameter,
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, action_btn, action_btn_flex, choice_bar_reactive, compact_btn, compact_icon_btn,
        compact_icon_btn_stateful, dropdown_select, instrument_panel, make_synced_slider,
        readonly_dropdown, section_card, status_badge,
    },
};
use canvas::{
    MIDI_PIANO_KEY_W, MIDI_RULER_H, paint_audio_overview_bar, paint_audio_spectrum_canvas,
    paint_audio_waveform_canvas, paint_midi_overview_bar, paint_midi_piano_roll_canvas,
    piano_roll_pitch_bounds,
};
use local::LocalMidi;
use nsh_core::element::{ClaimRequest, ResponderEvent, TouchClaim, canvas};

pub fn playback_snapshot(midi: &Value) -> Value {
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
    let acoustic = &midi["acoustic"];
    let fast_acoustic = if acoustic.is_object() {
        let cfg = &acoustic["config"];
        let pick = |key: &str| {
            let v = &acoustic[key];
            if v.is_null() { &cfg[key] } else { v }
        };
        let live_count = acoustic["liveCount"]
            .as_u64()
            .or_else(|| acoustic["livePoints"].as_array().map(|a| a.len() as u64));
        json!({
            "running": acoustic["running"],
            "phase": acoustic["phase"],
            "progressPct": acoustic["progressPct"],
            "currentHz": acoustic["currentHz"],
            "currentStep": acoustic["currentStep"],
            "totalSteps": acoustic["totalSteps"],
            "micLevelPct": acoustic["micLevelPct"],
            "compEnabled": acoustic["compEnabled"],
            "hasProfile": acoustic["hasProfile"],
            "liveCount": live_count.unwrap_or(0),
            "amplitudeA": pick("amplitudeA"),
            "maxBoostDb": pick("maxBoostDb"),
            "maxCutDb": pick("maxCutDb"),
            "error": acoustic["error"]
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
        "velocityLink": midi["velocityLink"],
        "velocityLinkMaxRadS": midi["velocityLinkMaxRadS"],
        "velocityLinkRefRadS": midi["velocityLinkRefRadS"],
        "velocityLinkDirection": midi["velocityLinkDirection"],
        "linkedVelocityRadS": midi["linkedVelocityRadS"],
        "audio": fast_audio,
        "band": midi["band"],
        "acoustic": fast_acoustic
    })
}

pub fn bind(ctx: &StudioCtx) {
    LocalMidi::bind(ctx);
}

pub fn toggle(ctx: &StudioCtx) {
    let state = ctx.link_fast.get_untracked();
    if state["sound"]["band"]["active"] == true
        && state["sound"]["band"]["ensemble"]["connected"] == true
    {
        ctx.call_rtlink("band.toggle_play", json!({}), None);
        return;
    }
    if state["connected"] == true {
        if state["sound"]["band"]["active"] == true {
            ctx.call_rtlink("band.toggle_play", json!({}), None);
            return;
        }
        let audio = &state["sound"]["audio"];
        if audio["micActive"] == true || audio["recording"] == true {
            return;
        }
        if audio["loaded"] == true {
            ctx.call_rtlink("audio.toggle_play", json!({}), None);
        } else if state["sound"]["playing"] == true
            || state["sound"]["durationS"].as_f64().unwrap_or(0.0) > 0.05
        {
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
    band: band::BandViewMeta,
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

#[derive(Clone, Copy, PartialEq)]
enum NoteDrag {
    Move {
        idx: usize,
        start_view: f64,
        span: f64,
        grab_dt: f64,
        last_pitch: u8,
    },
    ResizeEnd {
        idx: usize,
        start_view: f64,
        span: f64,
        fixed_start: f64,
    },
}

#[derive(Clone)]
struct MidiRecState {
    alive: Rc<std::cell::Cell<bool>>,
    session: Rc<std::cell::Cell<u64>>,
    active: Signal<bool>,
    started_at: Rc<std::cell::Cell<Option<std::time::Instant>>>,
    held: Signal<Vec<(u8, f64, u8)>>,
    recorded: Signal<Vec<(u8, f64, f64, u8)>>,
    tick: Signal<u64>,
}

impl MidiRecState {
    fn new() -> Self {
        Self {
            alive: Rc::new(std::cell::Cell::new(true)),
            session: Rc::new(std::cell::Cell::new(0)),
            active: signal(false),
            started_at: Rc::new(std::cell::Cell::new(None)),
            held: signal(Vec::new()),
            recorded: signal(Vec::new()),
            tick: signal(0_u64),
        }
    }

    fn is_active(&self) -> bool {
        self.alive.get() && nsh_core::element::untracked(|| self.active.try_get()) == Some(true)
    }

    fn dispose(&self) {
        self.alive.set(false);
        self.session.set(self.session.get().wrapping_add(1));
        self.started_at.set(None);
    }

    fn elapsed_s(&self) -> f64 {
        self.started_at
            .get()
            .map_or(0.0, |t| t.elapsed().as_secs_f64())
    }

    fn start(&self, ctx: &StudioCtx, local: &LocalMidi, is_conn: bool, audio_loaded: bool) {
        if !self.alive.get() {
            return;
        }
        local.stop();
        if is_conn {
            ctx.call_rtlink("sound.stop", json!({}), None);
        }
        if audio_loaded {
            ctx.call_rtlink("audio.unload", json!({}), None);
        }
        let sid = self.session.get().wrapping_add(1);
        self.session.set(sid);
        self.held.set(Vec::new());
        self.recorded.set(Vec::new());
        self.started_at.set(Some(std::time::Instant::now()));
        self.active.set(true);
        let rec = self.clone();
        ctx.spawn_task(async move {
            while rec.alive.get() && rec.session.get() == sid && rec.is_active() {
                nsh_core::element::timer(std::time::Duration::from_millis(33)).await;
                if !rec.alive.get() || rec.session.get() != sid || !rec.is_active() {
                    break;
                }
                let Some(next) =
                    nsh_core::element::untracked(|| rec.tick.try_get()).map(|t| t.wrapping_add(1))
                else {
                    break;
                };
                if !rec.tick.try_set(next) {
                    break;
                }
            }
        });
    }

    fn record_note_on(&self, pitch: u8, velocity: u8) {
        if !self.is_active() {
            return;
        }
        let now_s = self.elapsed_s();
        let mut h = self.held.get_untracked();
        if let Some(pos) = h.iter().position(|&(p, _, _)| p == pitch) {
            let (p, s, v) = h.remove(pos);
            let mut r = self.recorded.get_untracked();
            r.push((p, s, (now_s - s).max(0.05), v));
            self.recorded.set(r);
        }
        h.push((pitch, now_s, velocity));
        self.held.set(h);
    }

    fn record_note_off(&self, pitch: u8) {
        if !self.is_active() {
            return;
        }
        let now_s = self.elapsed_s();
        let mut h = self.held.get_untracked();
        if let Some(pos) = h.iter().position(|&(p, _, _)| p == pitch) {
            let (p, s, v) = h.remove(pos);
            self.held.set(h);
            let mut r = self.recorded.get_untracked();
            r.push((p, s, (now_s - s).max(0.06), v));
            self.recorded.set(r);
        }
    }

    fn finish(&self, ctx: &StudioCtx) {
        if !self.is_active() {
            return;
        }
        let now_s = self.elapsed_s();
        self.session.set(self.session.get().wrapping_add(1));
        self.active.set(false);
        self.started_at.set(None);
        let mut notes = self.recorded.get_untracked();
        for (p, s, v) in self.held.get_untracked() {
            notes.push((p, s, (now_s - s).max(0.06), v));
        }
        self.held.set(Vec::new());
        self.recorded.set(Vec::new());
        if notes.is_empty() {
            ctx.push_toast("info", "录谱已结束", "未录制到音符");
            return;
        }
        let first_s = notes.iter().map(|n| n.1).fold(f64::MAX, f64::min);
        let shift = if first_s.is_finite() && first_s > 0.25 {
            first_s - 0.15
        } else {
            0.0
        };
        for n in &mut notes {
            n.1 = (n.1 - shift).max(0.0);
        }
        let msg = format!("已录制 {} 个音符, 可拖动编辑或直接播放", notes.len());
        commit_midi_notes(ctx, Some("键盘录谱"), &notes, Some(&msg));
    }
}

fn commit_midi_notes(
    ctx: &StudioCtx,
    name: Option<&str>,
    notes: &[(u8, f64, f64, u8)],
    toast: Option<&str>,
) {
    let arr: Vec<Value> = notes
        .iter()
        .map(|&(p, s, d, v)| {
            json!([
                p,
                (s * 1000.0).round() / 1000.0,
                (d * 1000.0).round() / 1000.0,
                v
            ])
        })
        .collect();
    let mut params = json!({"notes": arr, "unloadAudio": true});
    if let Some(n) = name {
        params["name"] = json!(n);
    }
    ctx.call_rtlink("sound.set_notes", params, toast);
}

fn audition_pitch(ctx: &StudioCtx, local: &LocalMidi, is_conn: bool, pitch: u8) {
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let o1 = orch.clone();
            let _ = nsh_core::element::blocking(move || {
                o1.call(
                    "rtlink",
                    "sound.live_note",
                    json!({"pitch": pitch, "on": true, "velocity": 102, "sustain": false}),
                )
            })
            .await;
            nsh_core::element::timer(std::time::Duration::from_millis(130)).await;
            let _ = nsh_core::element::blocking(move || {
                orch.call(
                    "rtlink",
                    "sound.live_note",
                    json!({"pitch": pitch, "on": false, "velocity": 102, "sustain": false}),
                )
            })
            .await;
        });
    } else {
        local.live_note(ctx, pitch, true, 102, false);
        let l = local.clone();
        let c = ctx.clone();
        ctx.spawn_task(async move {
            nsh_core::element::timer(std::time::Duration::from_millis(130)).await;
            l.live_note(&c, pitch, false, 102, false);
        });
    }
}

fn pitch_at_roll_y(y: f32, height: f32, lo_p: u8, hi_p: u8) -> u8 {
    let grid_h = (height - MIDI_RULER_H).max(40.0);
    let pitch_count = usize::from(hi_p.saturating_sub(lo_p) + 1);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let row = ((y - MIDI_RULER_H) / row_h).floor() as isize;
    let clamped = row.clamp(0, (pitch_count.saturating_sub(1)) as isize) as u8;
    hi_p.saturating_sub(clamped)
}

fn hit_test_piano_roll_note(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    notes: &[(u8, f64, f64, u8)],
    lo_p: u8,
    hi_p: u8,
    view_start: f64,
    view_span: f64,
) -> Option<(usize, bool)> {
    if x < MIDI_PIANO_KEY_W || y < MIDI_RULER_H {
        return None;
    }
    let grid_w = (width - MIDI_PIANO_KEY_W).max(40.0);
    let grid_h = (height - MIDI_RULER_H).max(40.0);
    let pitch_count = usize::from(hi_p.saturating_sub(lo_p) + 1);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let span = view_span.max(0.5);
    for (idx, &(pitch, ns, nd, _)) in notes.iter().enumerate().rev() {
        if pitch < lo_p || pitch > hi_p || ns + nd < view_start || ns > view_start + span {
            continue;
        }
        let x0 =
            (MIDI_PIANO_KEY_W + (((ns - view_start) / span) as f32) * grid_w).max(MIDI_PIANO_KEY_W);
        let x1 = (MIDI_PIANO_KEY_W + (((ns + nd - view_start) / span) as f32) * grid_w).min(width);
        let nw = (x1 - x0).max(6.0);
        let row = usize::from(hi_p - pitch);
        let ny = MIDI_RULER_H + (row as f32) * row_h;
        if x >= x0 - 2.0 && x <= x0 + nw + 3.0 && y >= ny - 2.0 && y <= ny + row_h + 2.0 {
            let resize_edge = x >= x0 + nw - 9.0 && x >= x0 + nw * 0.55;
            return Some((idx, resize_edge));
        }
    }
    None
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

pub fn render(ctx: &StudioCtx) -> AnyElement {
    let roll_size = signal((640.0_f32, 260.0_f32));
    let band_canvas_size = signal((640.0_f32, 260.0_f32));
    let acoustic_canvas_size = signal((640.0_f32, 320.0_f32));
    let acoustic_open = signal(false);
    let band_selected_note = signal(None::<usize>);
    let band_bar_page = signal(0usize);
    let band_view_window = signal((0.0_f64, 16.0_f64));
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
    let kb_octave = signal(4i32);
    let kb_sustain = signal(false);
    let midi_rec = MidiRecState::new();
    let edit_notes = signal(None::<Vec<(u8, f64, f64, u8)>>);
    let selected_note = signal(None::<usize>);
    let note_drag = signal(None::<NoteDrag>);
    let last_empty_click = Rc::new(std::cell::Cell::new(None::<(std::time::Instant, f32, f32)>));
    let live_pitches = signal(std::collections::BTreeSet::<u8>::new());
    let kb_spec_tick = signal(0_u64);
    let c_unmount = ctx.clone();
    let rec_unmount = midi_rec.clone();
    cleanup(move || {
        rec_unmount.dispose();
        c_unmount.piano_keys.trigger_release_all();
        c_unmount.piano_keys.clear();
    });
    let c_kb_clean = ctx.clone();
    let rec_kb_clean = midi_rec.clone();
    effect(move || {
        if !keyboard_open.get() {
            if rec_kb_clean.is_active() {
                rec_kb_clean.finish(&c_kb_clean);
            }
            c_kb_clean.piano_keys.trigger_release_all();
            c_kb_clean.piano_keys.clear();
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
        let band = band::BandViewMeta::from_json(&m["band"]);
        let effective_conn = is_conn || (band.active && band.ensemble_connected);
        MidiViewMeta {
            is_conn: effective_conn,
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
            band,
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
        let last_song = Rc::new(std::cell::RefCell::new(None::<(String, u64)>));
        let last_audio = Rc::new(std::cell::RefCell::new(None::<(String, u64)>));
        let last_band = Rc::new(std::cell::RefCell::new(None::<String>));
        effect(move || {
            let meta = midi_full_memo.get();
            if note_drag.get_untracked().is_none() && edit_notes.get_untracked().is_some() {
                edit_notes.set(None);
            }
            let key = (meta.song_name, meta.track_idx);
            let mut prev = last_song.borrow_mut();
            if prev.as_ref() != Some(&key) {
                if prev.is_some() {
                    view_window.set((0.0, 12.0));
                    clip_range.set(None);
                    clip_drag.set(None);
                    selected_note.set(None);
                    edit_notes.set(None);
                    note_drag.set(None);
                }
                *prev = Some(key);
            }
            let b_name = meta.band.name.clone();
            let mut bprev = last_band.borrow_mut();
            if bprev.as_ref() != Some(&b_name) {
                let default_span = (f64::from(meta.band.beats_per_bar.max(1)) * 4.0)
                    .min(meta.band.total_beats.max(4.0))
                    .max(4.0);
                band_view_window.set((0.0, default_span));
                band_bar_page.set(0);
                band_selected_note.set(None);
                *bprev = Some(b_name);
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
            band,
        } = midi_full_memo.get();
        let band_active = band.active;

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
        let local_stop = local.clone();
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
                                "action": "invoke",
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
                                "action": "invoke",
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
        let ac_open = acoustic_open.get();
        let live_mode = mic_active || (recording && !band_active);
        let (title_icon, display_title) = if ac_open {
            ("activity", "声学辨识".to_owned())
        } else if recording && !band_active {
            ("mic", "语音录音".to_owned())
        } else if mic_active && kb_open {
            ("speaker", "实时扬声器 · 键盘".to_owned())
        } else if mic_active {
            ("speaker", "实时扬声器".to_owned())
        } else if band_active {
            ("music", band.name.clone())
        } else if audio_loaded && !audio_name.is_empty() {
            ("music", audio_name.clone())
        } else {
            ("music", song_name.clone())
        };
        let fixed_slot = |width: f32, child: AnyElement| {
            view()
                .flex()
                .flex_row()
                .flex_shrink_0()
                .w(px(width))
                .child(child)
        };
        let top_bar = view()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(44.0))
            .px_3()
            .gap_2()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .overflow_hidden()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap_1p5()
                            .overflow_hidden()
                            .child(
                                icon_svg(title_icon, 14.0)
                                    .flex_shrink_0()
                                    .text_color(pal::ACCENT_BLUE),
                            )
                            .child(
                                text(display_title)
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .when(!ac_open && !live_mode && band_active, |row| {
                                if is_conn && !audio_supported {
                                    row.child(status_badge("需 PCM", "warning"))
                                } else {
                                    let bpm_badge = computed(move || {
                                        fast_sig.get()["sound"]["band"]["bpm"]
                                            .as_f64()
                                            .or_else(|| {
                                                full_sig.get()["sound"]["band"]["bpm"].as_f64()
                                            })
                                            .unwrap_or(118.0)
                                            .round() as u32
                                    });
                                    row.child(dynamic(move || {
                                        status_badge(
                                            &format!("{} BPM · 5 声部", bpm_badge.get()),
                                            "info",
                                        )
                                    }))
                                }
                            })
                            .when(
                                !ac_open && !live_mode && !band_active && audio_loaded,
                                |row| {
                                    let (label, tone) = if is_conn && !audio_transport_supported {
                                        ("需 PCM".to_owned(), "warning")
                                    } else if is_conn && !audio_supported {
                                        ("需更新固件".to_owned(), "warning")
                                    } else {
                                        (format!("{} kHz", audio_sr_hz / 1000), "success")
                                    };
                                    row.child(status_badge(&label, tone))
                                },
                            )
                            .when(
                                !ac_open && !live_mode && !band_active && !audio_loaded,
                                |row| {
                                    let c_del = c.clone();
                                    let notes_del = Rc::clone(&notes_rc);
                                    row.child(dynamic(move || {
                                        let Some(idx) = selected_note.get() else {
                                            return view().into_element();
                                        };
                                        let cd = c_del.clone();
                                        let nd = Rc::clone(&notes_del);
                                        compact_btn("删音符", false, move || {
                                            let mut cur = edit_notes
                                                .get_untracked()
                                                .unwrap_or_else(|| (*nd).clone());
                                            if idx < cur.len() {
                                                cur.remove(idx);
                                                selected_note.set(None);
                                                edit_notes.set(None);
                                                commit_midi_notes(&cd, None, &cur, None);
                                            }
                                        })
                                    }))
                                },
                            ),
                    )
                    .when(!live_mode, |row| {
                        let band_total_beats_bar = band.total_beats.max(4.0);
                        let band_bpb_bar = u64::from(band.beats_per_bar.max(1));
                        row.child(view().flex_shrink_0().child(dynamic(move || {
                            if band_active {
                                let bf_all = fast_tbar.get();
                                let bf = &bf_all["sound"]["band"];
                                let bpm_now = bf["bpm"]
                                    .as_f64()
                                    .or_else(|| full_sig.get()["sound"]["band"]["bpm"].as_f64())
                                    .unwrap_or(118.0)
                                    .clamp(40.0, 240.0);
                                let band_dur_s = band_total_beats_bar * 60.0 / bpm_now;
                                let (pos_s, beat) = if is_conn {
                                    (
                                        bf["positionS"].as_f64().unwrap_or(0.0),
                                        bf["positionBeat"].as_f64().unwrap_or(0.0),
                                    )
                                } else {
                                    let st = local_bar.state.get();
                                    (st.position_s, st.position_s * bpm_now / 60.0)
                                };
                                let total_b = beat.max(0.0).floor() as u64;
                                let bar_idx = total_b / band_bpb_bar + 1;
                                let beat_idx = total_b % band_bpb_bar + 1;
                                let txt = format!(
                                    "{bar_idx}.{beat_idx} · {pos_s:05.2}s / {band_dur_s:05.2}s"
                                );
                                return text(txt)
                                    .app_class("tabular-nums")
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED)
                                    .into_element();
                            }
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
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_MUTED)
                                    .into_element();
                            }
                            let (pos_raw, dur, hz, link_badge) = if is_conn {
                                let mf = &fast_tbar.get()["sound"];
                                let playing = mf["playing"] == true && mf["paused"] != true;
                                let badge = if playing {
                                    match mf["velocityLink"].as_str().unwrap_or("off") {
                                        "music_to_velocity" => {
                                            let vel =
                                                mf["linkedVelocityRadS"].as_f64().unwrap_or(0.0);
                                            format!(" · {vel:+.2} rad/s")
                                        }
                                        "velocity_to_music" => {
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
                                .whitespace_nowrap()
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        })))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1p5()
                    .child({
                        let c_band_btn = c.clone();
                        let l_band_btn = local.clone();
                        let band_active_memo =
                            computed(move || full_sig.get()["sound"]["band"]["active"] == true);
                        fixed_slot(
                            64.0,
                            dynamic(move || {
                                let active = band_active_memo.get();
                                let cb = c_band_btn.clone();
                                let lb = l_band_btn.clone();
                                action_btn_flex(
                                    "乐队",
                                    Some("music"),
                                    if active {
                                        BtnTone::Primary
                                    } else {
                                        BtnTone::Outline
                                    },
                                    false,
                                    true,
                                    true,
                                    move || {
                                        lb.stop();
                                        acoustic_open.set(false);
                                        cb.call_rtlink(
                                            "band.set_mode",
                                            json!({"active": !active}),
                                            None,
                                        );
                                    },
                                )
                            })
                            .into_element(),
                        )
                    })
                    .child({
                        let ac_running_memo = computed(move || {
                            fast_sig.get()["sound"]["acoustic"]["running"] == true
                        });
                        fixed_slot(
                            64.0,
                            dynamic(move || {
                                let open = acoustic_open.get();
                                let running = ac_running_memo.get();
                                action_btn_flex(
                                    "校音",
                                    Some("activity"),
                                    if open || running {
                                        BtnTone::Primary
                                    } else {
                                        BtnTone::Outline
                                    },
                                    false,
                                    true,
                                    true,
                                    move || {
                                        let next = !acoustic_open.get_untracked();
                                        acoustic_open.set(next);
                                    },
                                )
                            })
                            .into_element(),
                        )
                    })
                    .child({
                        let c_rec_btn = c.clone();
                        let l_rec_btn = local.clone();
                        let rec_active_memo =
                            computed(move || full_sig.get()["sound"]["audio"]["recording"] == true);
                        fixed_slot(
                            64.0,
                            dynamic(move || {
                                let active = rec_active_memo.get();
                                let cr = c_rec_btn.clone();
                                let lr = l_rec_btn.clone();
                                action_btn_flex(
                                    "录音",
                                    Some("mic"),
                                    if active {
                                        BtnTone::Danger
                                    } else {
                                        BtnTone::Outline
                                    },
                                    false,
                                    true,
                                    true,
                                    move || {
                                        lr.stop();
                                        acoustic_open.set(false);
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
                            .into_element(),
                        )
                    })
                    .child({
                        let c_spk_btn = c.clone();
                        let spk_active_memo =
                            computed(move || full_sig.get()["sound"]["audio"]["micActive"] == true);
                        fixed_slot(
                            76.0,
                            dynamic(move || {
                                let active = spk_active_memo.get();
                                let cs = c_spk_btn.clone();
                                let default_src = if cfg!(target_os = "linux") {
                                    "virtual_speaker"
                                } else {
                                    "loopback"
                                };
                                action_btn_flex(
                                    "扬声器",
                                    Some("speaker"),
                                    if active {
                                        BtnTone::Primary
                                    } else {
                                        BtnTone::Outline
                                    },
                                    false,
                                    true,
                                    true,
                                    move || {
                                        if !is_conn {
                                            cs.push_toast(
                                                "warning",
                                                "未连接设备",
                                                "请先通过 J-Link 连接设备后再开启电机扬声器模式",
                                            );
                                            return;
                                        }
                                        acoustic_open.set(false);
                                        let params = if active {
                                            json!({})
                                        } else {
                                            json!({"source": default_src})
                                        };
                                        cs.call_rtlink("audio.mic_toggle", params, None);
                                    },
                                )
                            })
                            .into_element(),
                        )
                    })
                    .child({
                        let c_kb_btn = c.clone();
                        let l_kb_btn = local.clone();
                        fixed_slot(
                            64.0,
                            dynamic(move || {
                                let open = keyboard_open.get();
                                let ck = c_kb_btn.clone();
                                let lk = l_kb_btn.clone();
                                action_btn_flex(
                                    "键盘",
                                    Some("keyboard"),
                                    if open {
                                        BtnTone::Primary
                                    } else {
                                        BtnTone::Outline
                                    },
                                    false,
                                    true,
                                    true,
                                    move || {
                                        let next = !keyboard_open.get_untracked();
                                        keyboard_open.set(next);
                                        if !next {
                                            if is_conn {
                                                let orch = ck.orch.clone();
                                                ck.spawn_task(async move {
                                                    let _ =
                                                        nsh_core::element::blocking(move || {
                                                            orch.call(
                                                                "rtlink",
                                                                "sound.live_all_off",
                                                                json!({}),
                                                            )
                                                        })
                                                        .await;
                                                });
                                            } else {
                                                lk.live_all_off();
                                            }
                                        }
                                    },
                                )
                            })
                            .into_element(),
                        )
                    })
                    .child(
                        view()
                            .flex_shrink_0()
                            .w(px(1.0))
                            .h(px(16.0))
                            .mx_0p5()
                            .bg(pal::BORDER),
                    )
                    .child({
                        let loop_memo = computed(move || {
                            let s = full_sig.get();
                            if s["sound"]["band"]["active"] == true {
                                s["sound"]["band"]["loop"].as_bool().unwrap_or(true)
                            } else {
                                s["sound"]["loop"].as_bool().unwrap_or(false)
                            }
                        });
                        fixed_slot(
                            64.0,
                            dynamic(move || {
                                let active = loop_memo.get();
                                let cl = c_loop.clone();
                                action_btn_flex(
                                    "循环",
                                    Some("repeat"),
                                    if active && !live_mode {
                                        BtnTone::Primary
                                    } else {
                                        BtnTone::Outline
                                    },
                                    live_mode,
                                    true,
                                    true,
                                    move || {
                                        if band_active {
                                            cl.call_rtlink(
                                                "band.set_params",
                                                json!({"loop": !active}),
                                                None,
                                            );
                                        } else {
                                            cl.call_rtlink(
                                                "sound.set",
                                                json!({"loop": !active}),
                                                None,
                                            );
                                        }
                                    },
                                )
                            })
                            .into_element(),
                        )
                    })
                    .child({
                        let fast_btn = fast_sig;
                        let local_state_btn = local_btn.state;
                        let play_state_memo = computed(move || {
                            if is_conn {
                                if band_active {
                                    let bf = &fast_btn.get()["sound"]["band"];
                                    let pl = bf["playing"].as_bool() == Some(true);
                                    let pa = bf["paused"].as_bool() == Some(true);
                                    (pl, pa)
                                } else if audio_loaded {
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
                        let play_slot = fixed_slot(
                            68.0,
                            dynamic(move || {
                                let (playing, paused) = play_state_memo.get();
                                let active_play = playing && !paused;
                                let cp = c_play.clone();
                                let lp = local_btn.clone();
                                let disabled = live_mode
                                    || if band_active {
                                        is_conn && (!audio_supported || !audio_transport_supported)
                                    } else if audio_loaded && is_conn {
                                        !audio_supported || !audio_transport_supported
                                    } else {
                                        !has_notes
                                    };
                                action_btn_flex(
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
                                    true,
                                    true,
                                    move || {
                                        if is_conn {
                                            let m = if band_active {
                                                "band.toggle_play"
                                            } else if audio_loaded {
                                                "audio.toggle_play"
                                            } else {
                                                "sound.toggle_play"
                                            };
                                            cp.call_rtlink(m, json!({}), None);
                                        } else {
                                            lp.toggle_play(&cp);
                                        }
                                    },
                                )
                            })
                            .into_element(),
                        );
                        let stop_slot = fixed_slot(
                            64.0,
                            dynamic(move || {
                                let (playing, _) = play_state_memo.get();
                                let cs = c_stop.clone();
                                let ls = local_stop.clone();
                                let active_stop = playing && !live_mode;
                                action_btn_flex(
                                    "停止",
                                    Some("stop"),
                                    if active_stop {
                                        BtnTone::Danger
                                    } else {
                                        BtnTone::Outline
                                    },
                                    !active_stop,
                                    true,
                                    true,
                                    move || {
                                        if is_conn {
                                            let m = if band_active {
                                                "band.stop"
                                            } else if audio_loaded {
                                                "audio.stop"
                                            } else {
                                                "sound.stop"
                                            };
                                            cs.call_rtlink(m, json!({}), None);
                                        } else {
                                            ls.stop();
                                        }
                                    },
                                )
                            })
                            .into_element(),
                        );
                        view()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1p5()
                            .child(play_slot)
                            .child(stop_slot)
                    }),
            );

        let notes_paint = Rc::clone(&notes_rc);
        let notes_overview = Rc::clone(&notes_rc);
        let notes_grant = Rc::clone(&notes_rc);
        let rec_disp = midi_rec.clone();
        let rec_grant = midi_rec.clone();
        let rec_paint = midi_rec.clone();
        let rec_over = midi_rec.clone();
        let c_roll = c.clone();
        let l_roll = local.clone();
        let c_move = c.clone();
        let l_move = local.clone();
        let c_rel = c.clone();
        let last_click = last_empty_click.clone();
        let follow_state = Rc::new(std::cell::Cell::new((false, 0.0_f64, 0.0_f64, 12.0_f64)));
        let follow_sync = follow_state.clone();
        let displayed = computed(move || {
            if rec_disp.active.get() {
                let _ = rec_disp.tick.get();
                let t = rec_disp.elapsed_s();
                let span = 10.0_f64;
                let start = if t > span * 0.85 {
                    t - span * 0.85
                } else {
                    0.0
                };
                return (start, span, t, false);
            }
            let (pos, playing) = playback.get();
            if let Some((start, span, preview)) = scrubbing.get() {
                return (start, span, preview, playing);
            }
            if let Some(drag) = note_drag.get() {
                let (start, span) = match drag {
                    NoteDrag::Move {
                        start_view, span, ..
                    }
                    | NoteDrag::ResizeEnd {
                        start_view, span, ..
                    } => (start_view, span),
                };
                return (start, span, pos, playing);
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
        let rec_empty = rec_paint.clone();
        let notes_empty = notes_paint.clone();
        let roll_canvas = view()
            .relative()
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
                if rec_grant.active.get_untracked() {
                    return;
                }
                let (w, h) = roll_size.get_untracked();
                let (lo_p, hi_p) = piano_roll_pitch_bounds(min_p, max_p);
                if e.location.x.0 < MIDI_PIANO_KEY_W {
                    if e.location.y.0 >= MIDI_RULER_H {
                        let p = pitch_at_roll_y(e.location.y.0, h, lo_p, hi_p);
                        audition_pitch(&c_roll, &l_roll, is_conn, p);
                    }
                    return;
                }
                let (start, span, _, _) = displayed.get_untracked();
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
                if e.location.y.0 >= MIDI_RULER_H {
                    let cur_notes = edit_notes
                        .get_untracked()
                        .unwrap_or_else(|| (*notes_grant).clone());
                    if let Some((idx, is_resize)) = hit_test_piano_roll_note(
                        e.location.x.0,
                        e.location.y.0,
                        w,
                        h,
                        &cur_notes,
                        lo_p,
                        hi_p,
                        start,
                        span,
                    ) {
                        last_click.set(None);
                        selected_note.set(Some(idx));
                        let (np, ns, _, _) = cur_notes[idx];
                        edit_notes.set(Some(cur_notes));
                        if is_resize {
                            note_drag.set(Some(NoteDrag::ResizeEnd {
                                idx,
                                start_view: start,
                                span,
                                fixed_start: ns,
                            }));
                        } else {
                            note_drag.set(Some(NoteDrag::Move {
                                idx,
                                start_view: start,
                                span,
                                grab_dt: (pos - ns).max(0.0),
                                last_pitch: np,
                            }));
                            audition_pitch(&c_roll, &l_roll, is_conn, np);
                        }
                        return;
                    }
                    let now = std::time::Instant::now();
                    let is_dbl = last_click.get().is_some_and(|(t0, lx, ly)| {
                        now.duration_since(t0) <= std::time::Duration::from_millis(340)
                            && (e.location.x.0 - lx).abs() <= 8.0
                            && (e.location.y.0 - ly).abs() <= 8.0
                    });
                    if is_dbl {
                        last_click.set(None);
                        let new_pitch = pitch_at_roll_y(e.location.y.0, h, lo_p, hi_p);
                        let snapped_t = (pos * 20.0).round() / 20.0;
                        let mut next_notes = cur_notes;
                        next_notes.push((new_pitch, snapped_t.max(0.0), 0.35, 108));
                        next_notes.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                        let new_idx = next_notes.iter().position(|&(p, s, _, _)| {
                            p == new_pitch && (s - snapped_t.max(0.0)).abs() < 1e-4
                        });
                        selected_note.set(new_idx);
                        edit_notes.set(None);
                        audition_pitch(&c_roll, &l_roll, is_conn, new_pitch);
                        commit_midi_notes(&c_roll, None, &next_notes, None);
                        return;
                    }
                    last_click.set(Some((now, e.location.x.0, e.location.y.0)));
                    selected_note.set(None);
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
                let (w, h) = roll_size.get_untracked();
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
                if let Some(drag) = note_drag.get_untracked() {
                    let (lo_p, hi_p) = piano_roll_pitch_bounds(min_p, max_p);
                    match drag {
                        NoteDrag::Move {
                            idx,
                            start_view,
                            span,
                            grab_dt,
                            last_pitch,
                        } => {
                            let grid_w = (w - MIDI_PIANO_KEY_W).max(1.0);
                            let frac = f64::from(
                                ((e.location.x.0 - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0),
                            );
                            let pos = (start_view + span * frac).max(0.0);
                            let next_t = (((pos - grab_dt).max(0.0)) * 50.0).round() / 50.0;
                            let next_p = pitch_at_roll_y(e.location.y.0, h, lo_p, hi_p);
                            if let Some(mut list) = edit_notes.get_untracked()
                                && idx < list.len()
                            {
                                list[idx].0 = next_p;
                                list[idx].1 = next_t;
                                edit_notes.set(Some(list));
                            }
                            if next_p != last_pitch {
                                note_drag.set(Some(NoteDrag::Move {
                                    idx,
                                    start_view,
                                    span,
                                    grab_dt,
                                    last_pitch: next_p,
                                }));
                                audition_pitch(&c_move, &l_move, is_conn, next_p);
                            }
                        }
                        NoteDrag::ResizeEnd {
                            idx,
                            start_view,
                            span,
                            fixed_start,
                        } => {
                            let grid_w = (w - MIDI_PIANO_KEY_W).max(1.0);
                            let frac = f64::from(
                                ((e.location.x.0 - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0),
                            );
                            let pos = (start_view + span * frac).max(0.0);
                            let next_d =
                                (((pos - fixed_start).clamp(0.06, 16.0)) * 50.0).round() / 50.0;
                            if let Some(mut list) = edit_notes.get_untracked()
                                && idx < list.len()
                            {
                                list[idx].2 = next_d;
                                edit_notes.set(Some(list));
                            }
                        }
                    }
                    return;
                }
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
                if let Some(drag) = note_drag.get_untracked() {
                    let dragged_idx = match drag {
                        NoteDrag::Move { idx, .. } | NoteDrag::ResizeEnd { idx, .. } => idx,
                    };
                    note_drag.set(None);
                    if let Some(mut list) = edit_notes.get_untracked() {
                        let target = list.get(dragged_idx).copied();
                        list.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                        if let Some((tp, ts, td, tv)) = target {
                            let new_idx = list.iter().position(|&(p, s, d, v)| {
                                p == tp && v == tv && (s - ts).abs() < 1e-6 && (d - td).abs() < 1e-6
                            });
                            selected_note.set(new_idx);
                        }
                        edit_notes.set(Some(list.clone()));
                        commit_midi_notes(&c_rel, None, &list, None);
                    }
                    return;
                }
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
                if note_drag.get_untracked().is_some() {
                    note_drag.set(None);
                    edit_notes.set(None);
                    return;
                }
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
                    let rec_on = rec_paint.active.get();
                    if rec_on {
                        let _ = rec_paint.tick.get();
                        let now_s = rec_paint.elapsed_s();
                        let rec_done = rec_paint.recorded.get();
                        let live_held: Vec<(u8, f64, f64)> = rec_paint
                            .held
                            .get()
                            .into_iter()
                            .map(|(p, s, _)| (p, s, (now_s - s).max(0.04)))
                            .collect();
                        let eff_dur = now_s.max(10.0);
                        return paint_midi_piano_roll_canvas(
                            w,
                            h,
                            &rec_done,
                            &live_held,
                            48,
                            84,
                            eff_dur,
                            now_s,
                            vs,
                            eff_sp,
                            false,
                            true,
                            None,
                            None,
                            dark(),
                        );
                    }
                    let editing = edit_notes.get();
                    let active_notes: &[(u8, f64, f64, u8)] =
                        editing.as_deref().unwrap_or(&notes_paint);
                    paint_midi_piano_roll_canvas(
                        w,
                        h,
                        active_notes,
                        &[],
                        min_p,
                        max_p,
                        dur_s,
                        cur_s,
                        vs,
                        eff_sp,
                        playing,
                        false,
                        selected_note.get(),
                        clip_range.get(),
                        dark(),
                    )
                })
                .size_full(),
            )
            .child(dynamic(move || {
                let rec_on = rec_empty.active.get();
                let empty = if rec_on {
                    rec_empty.recorded.get().is_empty() && rec_empty.held.get().is_empty()
                } else {
                    edit_notes
                        .get()
                        .as_deref()
                        .unwrap_or(&notes_empty)
                        .is_empty()
                };
                if !empty {
                    return view().into_element();
                }
                let (icon, hint) = if rec_on {
                    ("mic", "正在录谱 - 直接按键或点击下方琴键录制音符")
                } else {
                    (
                        "music",
                        "暂无乐谱 - 双击网格添加音符, 或点击下方 录谱 录制演奏",
                    )
                };
                crate::ui::widgets::empty_state_overlay(icon, hint)
            }));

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
                    let rec_on = rec_over.active.get();
                    let rec_done = if rec_on {
                        Some(rec_over.recorded.get())
                    } else {
                        None
                    };
                    let editing = edit_notes.get();
                    let src: &[(u8, f64, f64, u8)] = rec_done
                        .as_deref()
                        .or(editing.as_deref())
                        .unwrap_or(&notes_overview);
                    paint_midi_overview_bar(
                        w,
                        20.0,
                        src,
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
            let cm_stop = c_mic_bar.clone();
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
                        .child(view().w(px(180.0)).flex_shrink_0().child(dynamic(move || {
                            let (cur_src, cur_dev, devs) = src_memo.get();
                            if cur_src == "loopback" || devs.is_empty() {
                                return readonly_dropdown(
                                    &Value::Null,
                                    &[],
                                    if cur_src == "loopback" {
                                        "系统回环"
                                    } else {
                                        "无输入设备"
                                    },
                                    180.0,
                                );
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
                            dropdown_select(
                                &json!(cur_dev),
                                &opts,
                                "选择输入设备",
                                180.0,
                                move |v| {
                                    if let Some(id) = v.as_str() {
                                        cd.call_rtlink(
                                            "audio.mic_set",
                                            json!({"deviceId": id}),
                                            None,
                                        );
                                    }
                                },
                            )
                        })))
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
        let c_del_key = c.clone();
        let notes_del_key = Rc::clone(&notes_rc);
        let rec_del_guard = midi_rec.clone();
        let on_delete_selected: Rc<dyn Fn()> = Rc::new(move || {
            if audio_loaded || live_mode || rec_del_guard.is_active() {
                return;
            }
            let Some(idx) = selected_note.get_untracked() else {
                return;
            };
            let mut cur = edit_notes
                .get_untracked()
                .unwrap_or_else(|| (*notes_del_key).clone());
            if idx < cur.len() {
                cur.remove(idx);
                selected_note.set(None);
                edit_notes.set(Some(cur.clone()));
                commit_midi_notes(&c_del_key, None, &cur, None);
            }
        });
        let c_clr_key = c.clone();
        let on_clear_notes: Rc<dyn Fn()> = Rc::new(move || {
            selected_note.set(None);
            edit_notes.set(None);
            view_window.set((0.0, 12.0));
            commit_midi_notes(&c_clr_key, Some("空白乐谱"), &[], Some("已清空乐谱"));
        });
        let keyboard_dock = if kb_open {
            keyboard::render(
                &c_kb,
                is_conn,
                audio_loaded,
                l_kb,
                live_pitches,
                kb_octave,
                kb_sustain,
                midi_rec.clone(),
                on_delete_selected,
                on_clear_notes,
            )
        } else {
            view().into_element()
        };

        let band_sidebar = if band_active && !mic_active {
            Some(band::render_sidebar_cards(&c, &local, &band))
        } else {
            None
        };
        let controls = settings::render(
            &c,
            file_controls,
            clip_range,
            select_mode,
            acoustic_open,
            audio_loaded,
            mic_active || (recording && !band_active),
            band_sidebar,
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

        if ac_open {
            let ac_ws = acoustic::render_workspace(
                &c,
                acoustic_canvas_size,
                is_conn,
                audio_supported,
                audio_transport_supported,
            );
            let ac_view = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(top_bar)
                .child(ac_ws)
                .into_element();
            let ac_sidebar = acoustic::render_sidebar_cards(&c);
            return (ac_view, ac_sidebar);
        }

        if band_active && !mic_active {
            let band_ws = band::render_workspace(
                &c,
                &local,
                &band,
                is_conn,
                recording,
                band_canvas_size,
                band_selected_note,
                band_bar_page,
                band_view_window,
            );
            let band_body = if kb_open {
                keyboard_split_pane(band_ws, keyboard_dock, keyboard_split_h, keyboard_h)
            } else {
                band_ws
            };
            let band_view = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(top_bar)
                .child(band_body)
                .into_element();
            return (band_view, controls);
        }

        if mic_active || recording {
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

        if audio_loaded && !midi_rec.active.get() {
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

            let audio_core = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(audio_split_pane(
                    wave_canvas.into_element(),
                    build_spectrum_canvas(false),
                    audio_split_h,
                    audio_spectrum_h,
                ))
                .child(audio_overview_bar)
                .into_element();
            let audio_body = if kb_open {
                keyboard_split_pane(audio_core, keyboard_dock, keyboard_split_h, keyboard_h)
            } else {
                audio_core
            };
            let audio_view = view()
                .flex()
                .flex_col()
                .size_full()
                .min_h(px(0.))
                .child(top_bar)
                .child(mic_strip)
                .child(audio_body)
                .into_element();
            return (audio_view, controls);
        }

        let roll_core = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .child(roll_canvas)
            .child(overview_bar)
            .into_element();
        let piano_body = if kb_open {
            keyboard_split_pane(roll_core, keyboard_dock, keyboard_split_h, keyboard_h)
        } else {
            roll_core
        };
        let piano = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .child(top_bar)
            .child(mic_strip)
            .child(piano_body)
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
        if is_dark {
            [255, 36, 36]
        } else {
            [230, 16, 16]
        }
    } else if level_pct > 55.0 {
        if is_dark {
            [255, 212, 0]
        } else {
            [224, 170, 0]
        }
    } else if is_dark {
        [0, 220, 48]
    } else {
        [0, 180, 36]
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

    #[test]
    fn unmounting_sound_panel_and_toggling_keyboard_does_not_panic_on_disposed_signals() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, KeyEvent, MountItem, NodeId,
            PressEvent, element::Root,
        };

        type StepFn = Box<dyn FnOnce(&StudioCtx, Signal<bool>)>;
        thread_local! {
            static NEXT_STEP: std::cell::RefCell<Option<StepFn>> = const { std::cell::RefCell::new(None) };
            static ERRORS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        ERRORS.with(|e| e.borrow_mut().clear());

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct SoundLifecycleProps {}

        #[component]
        fn SoundLifecycleDemo(
            _props: SoundLifecycleProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            nsh_core::element::catch_error(
                move || {
                    let ctx = StudioCtx::new_headless(json!({}), true);
                    bind(&ctx);
                    let mounted = signal(true);
                    let c_step = ctx.clone();
                    let c_panel = ctx.clone();
                    view()
                        .size_full()
                        .child(view().test_id("sound-lifecycle-driver").on_press(move || {
                            if let Some(step) = NEXT_STEP.with(|s| s.borrow_mut().take()) {
                                step(&c_step, mounted);
                            }
                        }))
                        .child(dynamic(move || {
                            if mounted.get() {
                                render(&c_panel)
                            } else {
                                view().into_element()
                            }
                        }))
                },
                |err, _| {
                    ERRORS.with(|e| e.borrow_mut().push(err.message));
                    view().into_element()
                },
            )
        }

        let pressable_for_text = |core: &Core<ApproxTextEngine>,
                                  items: &[MountItem],
                                  needle: &str|
         -> NodeId {
            let text_id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text.as_str() == needle => Some(*id),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text node {needle:?}"));
            let mut cur = text_id;
            loop {
                if core.listens(cur, EventKind::Press) {
                    return cur;
                }
                cur = items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        MountItem::Insert {
                            parent: p, child, ..
                        } if *child == cur => Some(*p),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing pressable ancestor for {needle:?}"));
            }
        };

        let mut core = Core::new(ApproxTextEngine, Size::new(px(1100.0), px(720.0)));
        core.mount_root(&Root::new::<SoundLifecycleDemo>(
            SoundLifecycleProps::default,
        ));
        let mut all_items = core.commit().expect("initial sound mount").items;
        let driver_id = all_items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("sound-lifecycle-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver node");

        fn run_step(
            core: &mut Core<ApproxTextEngine>,
            driver_id: NodeId,
            items: &mut Vec<MountItem>,
            f: impl FnOnce(&StudioCtx, Signal<bool>) + 'static,
        ) {
            NEXT_STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(f)));
            assert!(core.component_event(
                driver_id,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            if let Some(batch) = core.commit() {
                items.extend(batch.items);
            }
        }

        let make_key_z = || {
            let mut key_ev = KeyEvent::default();
            key_ev.key = "z".into();
            key_ev.code = "KeyZ".into();
            key_ev
        };

        let press = |core: &mut Core<ApproxTextEngine>, items: &mut Vec<MountItem>, id: NodeId| {
            assert!(core.component_event(
                id,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            if let Some(batch) = core.commit() {
                items.extend(batch.items);
            }
        };

        run_step(&mut core, driver_id, &mut all_items, |_, mounted| {
            mounted.set(false)
        });

        run_step(&mut core, driver_id, &mut all_items, |_, mounted| {
            mounted.set(true)
        });
        let kb_btn = pressable_for_text(&core, &all_items, "键盘");
        press(&mut core, &mut all_items, kb_btn);
        let sustain_btn = pressable_for_text(&core, &all_items, "延音");
        press(&mut core, &mut all_items, sustain_btn);
        let key_ev = make_key_z();
        run_step(&mut core, driver_id, &mut all_items, move |ctx, _| {
            assert!(ctx.piano_keys.active.get_untracked());
            ctx.piano_keys.handle_down(&key_ev);
            ctx.piano_keys.handle_up(&key_ev);
        });
        let rec_btn = pressable_for_text(&core, &all_items, "录谱");
        press(&mut core, &mut all_items, rec_btn);
        let kb_btn = pressable_for_text(&core, &all_items, "键盘");
        press(&mut core, &mut all_items, kb_btn);
        run_step(&mut core, driver_id, &mut all_items, |ctx, _| {
            assert!(!ctx.piano_keys.active.get_untracked());
        });

        let kb_btn = pressable_for_text(&core, &all_items, "键盘");
        press(&mut core, &mut all_items, kb_btn);
        let rec_btn = pressable_for_text(&core, &all_items, "录谱");
        press(&mut core, &mut all_items, rec_btn);
        let key_ev = make_key_z();
        run_step(&mut core, driver_id, &mut all_items, move |ctx, _| {
            ctx.piano_keys.handle_down(&key_ev);
            ctx.piano_keys.handle_up(&key_ev);
        });
        run_step(&mut core, driver_id, &mut all_items, |_, mounted| {
            mounted.set(false)
        });

        std::thread::sleep(std::time::Duration::from_millis(60));
        core.run_component_tasks();
        let _ = core.commit();
        run_step(&mut core, driver_id, &mut all_items, |ctx, _| {
            assert!(!ctx.piano_keys.active.get_untracked());
        });
        ERRORS.with(|e| {
            let errs = e.borrow();
            assert!(errs.is_empty(), "unexpected component errors: {errs:?}");
        });
    }

    #[test]
    fn top_bar_buttons_stay_pinned_across_mode_and_playback_changes() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
            element::Root,
        };

        type ModeStepFn = Box<dyn FnOnce(&StudioCtx)>;
        thread_local! {
            static MODE_STEP: std::cell::RefCell<Option<ModeStepFn>> =
                const { std::cell::RefCell::new(None) };
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct ToolbarStabilityProps {}

        #[component]
        fn ToolbarStabilityDemo(
            _props: ToolbarStabilityProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({}), true);
            bind(&ctx);
            let c_btn = ctx.clone();
            view()
                .flex()
                .flex_col()
                .size_full()
                .child(view().test_id("sound-toolbar-driver").on_press(move || {
                    if let Some(f) = MODE_STEP.with(|slot| slot.borrow_mut().take()) {
                        f(&c_btn);
                    }
                }))
                .child(render(&ctx))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(1100.0), px(720.0)));
        core.mount_root(&Root::new::<ToolbarStabilityDemo>(
            ToolbarStabilityProps::default,
        ));
        let mut items = core.commit().expect("initial sound mount").items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("sound-toolbar-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver node");

        let find_button_bounds = |core: &Core<ApproxTextEngine>,
                                  items: &[MountItem],
                                  needle: &str|
         -> (f32, f32, f32, f32) {
            let text_id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == needle
                            && core.measure(*id).is_some_and(|b| b.page.y.0 < 50.0) =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing live top_bar text node {needle:?}"));
            let mut cur = text_id;
            for _ in 0..2 {
                cur = items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        MountItem::Insert {
                            parent: p, child, ..
                        } if *child == cur => Some(*p),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing button container for {needle:?}"));
            }
            let b = core.measure(cur).expect("button bounds");
            (
                b.page.x.0,
                b.page.y.0,
                b.frame.size.width.0,
                b.frame.size.height.0,
            )
        };

        fn run_step(
            core: &mut Core<ApproxTextEngine>,
            driver: NodeId,
            items: &mut Vec<MountItem>,
            f: impl FnOnce(&StudioCtx) + 'static,
        ) {
            MODE_STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(f)));
            assert!(core.component_event(
                driver,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            if let Some(batch) = core.commit() {
                items.extend(batch.items);
            }
        }

        let snapshot = |core: &Core<ApproxTextEngine>, items: &[MountItem], play_label: &str| {
            [
                find_button_bounds(core, items, "录音"),
                find_button_bounds(core, items, "扬声器"),
                find_button_bounds(core, items, "键盘"),
                find_button_bounds(core, items, "循环"),
                find_button_bounds(core, items, play_label),
                find_button_bounds(core, items, "停止"),
            ]
        };

        let assert_same =
            |label: &str, a: [(f32, f32, f32, f32); 6], b: [(f32, f32, f32, f32); 6]| {
                for (idx, (lhs, rhs)) in a.iter().zip(b.iter()).enumerate() {
                    assert!(
                        (lhs.0 - rhs.0).abs() < 0.5
                            && (lhs.1 - rhs.1).abs() < 0.5
                            && (lhs.2 - rhs.2).abs() < 0.5
                            && (lhs.3 - rhs.3).abs() < 0.5,
                        "{label}: slot {idx} moved from {lhs:?} to {rhs:?}"
                    );
                }
            };

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_full.set(Rc::new(json!({
                "connected": true,
                "sound": {
                    "songName": "Nokia Tune (示例)",
                    "durationS": 5.08,
                    "notes": [[69, 0.0, 0.2, 100]],
                    "audio": {"loaded": false, "recording": false, "micActive": false}
                }
            })));
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "sound": {"playing": false, "paused": false, "positionS": 0.0, "durationS": 5.08, "activeHz": 0.0}
            })));
        });
        let baseline = snapshot(&core, &items, "播放");

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "sound": {"playing": true, "paused": false, "positionS": 1.25, "durationS": 5.08, "activeHz": 1319.0}
            })));
        });
        assert_same("playing", baseline, snapshot(&core, &items, "暂停"));

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_full.set(Rc::new(json!({
                "connected": true,
                "sound": {
                    "songName": "Nokia Tune (示例)",
                    "durationS": 5.08,
                    "notes": [[69, 0.0, 0.2, 100]],
                    "audio": {"loaded": false, "recording": true, "micActive": false}
                }
            })));
        });
        assert_same("recording", baseline, snapshot(&core, &items, "暂停"));

        run_step(&mut core, driver, &mut items, |ctx| {
            ctx.link_full.set(Rc::new(json!({
                "connected": true,
                "sound": {
                    "songName": "Nokia Tune (示例)",
                    "durationS": 5.08,
                    "notes": [[69, 0.0, 0.2, 100]],
                    "audio": {"loaded": false, "recording": false, "micActive": true}
                }
            })));
        });
        assert_same("speaker", baseline, snapshot(&core, &items, "暂停"));
    }
}
