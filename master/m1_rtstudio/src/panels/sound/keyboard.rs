use super::MidiRecState;
use super::local::LocalMidi;
use super::*;
use crate::ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    theme::{dark, pal},
    widgets::{
        compact_btn, compact_btn_stateful, compact_btn_with_icon_fixed, estimate_compact_btn_width,
        status_badge,
    },
};
use nsh_core::{
    KeyEvent,
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::{ClaimRequest, Painter, ResponderEvent, TouchClaim, canvas},
    geometry::px,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

const SPAN_SEMITONES: u8 = 32;
const MIN_OCTAVE: i32 = 2;
const MAX_OCTAVE: i32 = 5;
const SUSTAIN_FADE_S: f64 = 1.8;
const SUSTAIN_TAU_S: f64 = 0.42;
const BLACK_KEY_HEIGHT_RATIO: f32 = 0.58;
const MIN_KEYS_HEIGHT_PX: f32 = 36.0;

fn is_black(semitone: u8) -> bool {
    matches!(semitone % 12, 1 | 3 | 6 | 8 | 10)
}

pub(super) fn note_label(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let n = NAMES[usize::from(pitch % 12)];
    let oct = i16::from(pitch / 12) - 1;
    format!("{n}{oct}")
}

fn is_sustain_toggle_key(code: &str, key: &str) -> bool {
    code == "CapsLock" || key == "CapsLock"
}

pub(super) fn key_to_offset(code: &str, key: &str) -> Option<u8> {
    let by_code = match code {
        "KeyZ" => Some(0),
        "KeyS" => Some(1),
        "KeyX" => Some(2),
        "KeyD" => Some(3),
        "KeyC" => Some(4),
        "KeyV" => Some(5),
        "KeyG" => Some(6),
        "KeyB" => Some(7),
        "KeyH" => Some(8),
        "KeyN" => Some(9),
        "KeyJ" => Some(10),
        "KeyM" => Some(11),
        "Comma" => Some(12),
        "KeyL" => Some(13),
        "Period" => Some(14),
        "Semicolon" => Some(15),
        "Slash" => Some(16),
        "KeyQ" => Some(12),
        "Digit2" => Some(13),
        "KeyW" => Some(14),
        "Digit3" => Some(15),
        "KeyE" => Some(16),
        "KeyR" => Some(17),
        "Digit5" => Some(18),
        "KeyT" => Some(19),
        "Digit6" => Some(20),
        "KeyY" => Some(21),
        "Digit7" => Some(22),
        "KeyU" => Some(23),
        "KeyI" => Some(24),
        "Digit9" => Some(25),
        "KeyO" => Some(26),
        "Digit0" => Some(27),
        "KeyP" => Some(28),
        "BracketLeft" => Some(29),
        "Equal" => Some(30),
        "BracketRight" => Some(31),
        _ => None,
    };
    if by_code.is_some() {
        return by_code;
    }
    match key.to_ascii_lowercase().as_str() {
        "z" => Some(0),
        "s" => Some(1),
        "x" => Some(2),
        "d" => Some(3),
        "c" => Some(4),
        "v" => Some(5),
        "g" => Some(6),
        "b" => Some(7),
        "h" => Some(8),
        "n" => Some(9),
        "j" => Some(10),
        "m" => Some(11),
        "," => Some(12),
        "l" => Some(13),
        "." => Some(14),
        ";" => Some(15),
        "/" => Some(16),
        "q" => Some(12),
        "2" => Some(13),
        "w" => Some(14),
        "3" => Some(15),
        "e" => Some(16),
        "r" => Some(17),
        "5" => Some(18),
        "t" => Some(19),
        "6" => Some(20),
        "y" => Some(21),
        "7" => Some(22),
        "u" => Some(23),
        "i" => Some(24),
        "9" => Some(25),
        "o" => Some(26),
        "0" => Some(27),
        "p" => Some(28),
        "[" => Some(29),
        "=" => Some(30),
        "]" => Some(31),
        _ => None,
    }
}

fn keycap_for_offset(offset: u8) -> &'static str {
    match offset {
        0 => "Z",
        1 => "S",
        2 => "X",
        3 => "D",
        4 => "C",
        5 => "V",
        6 => "G",
        7 => "B",
        8 => "H",
        9 => "N",
        10 => "J",
        11 => "M",
        12 => "Q",
        13 => "2",
        14 => "W",
        15 => "3",
        16 => "E",
        17 => "R",
        18 => "5",
        19 => "T",
        20 => "6",
        21 => "Y",
        22 => "7",
        23 => "U",
        24 => "I",
        25 => "9",
        26 => "O",
        27 => "0",
        28 => "P",
        29 => "[",
        30 => "=",
        31 => "]",
        _ => "",
    }
}

fn white_key_offsets() -> Vec<u8> {
    (0..SPAN_SEMITONES).filter(|&o| !is_black(o)).collect()
}

fn black_key_layout(white_w: f32) -> Vec<(u8, f32, f32)> {
    let bw = (white_w * 0.62).max(8.0);
    let mut out = Vec::new();
    let mut white_idx = 0usize;
    for off in 0..SPAN_SEMITONES {
        if !is_black(off) {
            white_idx += 1;
        } else {
            let x = white_idx as f32 * white_w - bw * 0.5;
            out.push((off, x, bw));
        }
    }
    out
}

fn hit_test_key(x: f32, y: f32, width: f32, height: f32, base_midi: u8) -> Option<u8> {
    let whites = white_key_offsets();
    let white_w = width.max(60.0) / whites.len() as f32;
    let black_h = 1.0 + height.max(MIN_KEYS_HEIGHT_PX) * BLACK_KEY_HEIGHT_RATIO;
    if y <= black_h {
        for (off, bx, bw) in black_key_layout(white_w) {
            if x >= bx && x <= bx + bw {
                return Some(base_midi.saturating_add(off));
            }
        }
    }
    let idx = ((x / white_w).floor() as isize).clamp(0, (whites.len() - 1) as isize) as usize;
    Some(base_midi.saturating_add(whites[idx]))
}

fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (f32::from(a[0]) + (f32::from(b[0]) - f32::from(a[0])) * t).round() as u8,
        (f32::from(a[1]) + (f32::from(b[1]) - f32::from(a[1])) * t).round() as u8,
        (f32::from(a[2]) + (f32::from(b[2]) - f32::from(a[2])) * t).round() as u8,
    ]
}

fn paint_piano_keyboard(
    width: f32,
    height: f32,
    base_midi: u8,
    pressed: &BTreeSet<u8>,
    fading: &BTreeMap<u8, f32>,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(MIN_KEYS_HEIGHT_PX);
    let whites = white_key_offsets();
    let white_w = w / whites.len() as f32;
    let black_h = h * BLACK_KEY_HEIGHT_RATIO;
    let show_note = h >= 64.0;
    let cap_y = if show_note {
        (h - 22.0).max(black_h + 7.5)
    } else {
        ((black_h + 1.0 + h - 2.0) * 0.5).min(h - 9.0)
    };

    let bg = if is_dark {
        [18, 21, 27]
    } else {
        [229, 232, 238]
    };
    let wk_fill = if is_dark {
        [238, 241, 246]
    } else {
        [255, 255, 255]
    };
    let wk_border = if is_dark {
        [56, 62, 74]
    } else {
        [198, 203, 212]
    };
    let wk_press = if is_dark { [34, 235, 78] } else { [0, 180, 36] };
    let wk_sust = if is_dark {
        [68, 204, 96]
    } else {
        [123, 227, 146]
    };
    let bk_fill = if is_dark { [26, 30, 38] } else { [34, 38, 46] };
    let bk_press = if is_dark { [0, 220, 48] } else { [0, 158, 32] };
    let bk_sust = if is_dark {
        [24, 158, 52]
    } else {
        [34, 168, 60]
    };
    let wk_txt = [82, 88, 100];
    let wk_cap = [42, 48, 60];
    let bk_cap = [214, 220, 230];

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .fill_rect(0.0, 0.0, w, h);

    for (idx, &off) in whites.iter().enumerate() {
        let pitch = base_midi.saturating_add(off);
        let x = idx as f32 * white_w;
        let active = pressed.contains(&pitch);
        let fade = if active {
            0.0
        } else {
            fading.get(&pitch).copied().unwrap_or(0.0)
        };
        let fill = if active {
            wk_press
        } else if fade > 0.02 {
            blend_rgb(wk_fill, wk_sust, fade)
        } else {
            wk_fill
        };
        p = p
            .fill_style(rgb_c(fill[0], fill[1], fill[2]))
            .begin_path()
            .round_rect(
                rect_bounds(x + 0.8, 1.0, (white_w - 1.6).max(2.0), h - 2.0),
                px(3.0),
            )
            .fill()
            .stroke_style(rgb_c(wk_border[0], wk_border[1], wk_border[2]))
            .line_width(1.0)
            .begin_path()
            .round_rect(
                rect_bounds(x + 0.8, 1.0, (white_w - 1.6).max(2.0), h - 2.0),
                px(3.0),
            )
            .stroke();

        let cap = keycap_for_offset(off);
        let cx = x + white_w * 0.5;
        if !cap.is_empty() && white_w >= 14.0 {
            p = p
                .fill_style(rgb_c(wk_cap[0], wk_cap[1], wk_cap[2]))
                .font("bold 11px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(cap, cx, cap_y);
        }
        if show_note && white_w >= 18.0 && (off % 12 == 0 || active) {
            let lbl = note_label(pitch);
            p = p
                .fill_style(rgb_c(wk_txt[0], wk_txt[1], wk_txt[2]))
                .font("9px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&lbl, cx, h - 9.0);
        }
    }

    for (off, bx, bw) in black_key_layout(white_w) {
        let pitch = base_midi.saturating_add(off);
        let active = pressed.contains(&pitch);
        let fade = if active {
            0.0
        } else {
            fading.get(&pitch).copied().unwrap_or(0.0)
        };
        let fill = if active {
            bk_press
        } else if fade > 0.02 {
            blend_rgb(bk_fill, bk_sust, fade)
        } else {
            bk_fill
        };
        p = p
            .fill_style(rgb_c(fill[0], fill[1], fill[2]))
            .begin_path()
            .round_rect(rect_bounds(bx, 1.0, bw, black_h), px(3.0))
            .fill()
            .stroke_style(rgba_c(0, 0, 0, 0.45))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(bx, 1.0, bw, black_h), px(3.0))
            .stroke();
        let cap = keycap_for_offset(off);
        if !cap.is_empty() && bw >= 11.0 && black_h >= 18.0 {
            let txt_c = if active { [20, 24, 20] } else { bk_cap };
            p = p
                .fill_style(rgb_c(txt_c[0], txt_c[1], txt_c[2]))
                .font("bold 10px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(cap, bx + bw * 0.5, (black_h - 11.0).max(black_h * 0.5));
        }
    }

    p
}

fn dispatch_live_note(
    ctx: &StudioCtx,
    local: &LocalMidi,
    is_conn: bool,
    pitch: u8,
    on: bool,
    sustain_fade: bool,
) {
    let band_val = ctx.link_full.get_untracked()["sound"]["band"].clone();
    if band_val["active"] == true {
        let role = band_val["activeTrack"]
            .as_str()
            .and_then(rt_shared::sound::BandRole::parse)
            .unwrap_or(rt_shared::sound::BandRole::Keys);
        let vowel = band_val["activeVowel"]
            .as_str()
            .and_then(rt_shared::sound::VocalVowel::parse)
            .unwrap_or(rt_shared::sound::VocalVowel::A);
        if role == rt_shared::sound::BandRole::Drums {
            if on {
                let code = ((pitch % 8) + 1) as u8;
                if let Some(kind) = rt_shared::sound::DrumKind::from_code(code) {
                    super::band::audition_band_drum(ctx, local, is_conn, kind);
                }
            }
            return;
        }
        if is_conn {
            let orch = ctx.orch.clone();
            let role_s = role.as_str().to_owned();
            let vowel_s = vowel.as_str().to_owned();
            ctx.spawn_task(async move {
                let _ = nsh_core::element::blocking(move || {
                    orch.call(
                        "rtlink",
                        "band.live_note",
                        json!({"role": role_s, "pitch": pitch, "on": on, "velocity": 108, "vowel": vowel_s}),
                    )
                })
                .await;
            });
        } else {
            local.band_live_note(ctx, role, pitch, on, 108, vowel);
        }
        return;
    }
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call(
                    "rtlink",
                    "sound.live_note",
                    json!({"pitch": pitch, "on": on, "velocity": 108, "sustain": sustain_fade}),
                )
            })
            .await;
        });
    } else {
        local.live_note(ctx, pitch, on, 108, sustain_fade);
    }
}

fn dispatch_dampen_fading(ctx: &StudioCtx, local: &LocalMidi, is_conn: bool) {
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call("rtlink", "sound.live_dampen", json!({}))
            })
            .await;
        });
    } else {
        local.live_dampen_fading();
    }
}

fn dispatch_all_off(ctx: &StudioCtx, local: &LocalMidi, is_conn: bool) {
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call("rtlink", "sound.live_all_off", json!({}))
            })
            .await;
        });
    } else {
        local.live_all_off();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    ctx: &StudioCtx,
    is_conn: bool,
    audio_loaded: bool,
    local: LocalMidi,
    live_pitches: Signal<BTreeSet<u8>>,
    octave: Signal<i32>,
    sustain: Signal<bool>,
    midi_rec: MidiRecState,
    on_delete_selected: Rc<dyn Fn()>,
    on_clear_notes: Rc<dyn Fn()>,
) -> AnyElement {
    let pressed = signal(BTreeSet::<u8>::new());
    let fading = signal(BTreeMap::<u8, Instant>::new());
    let fade_tick = signal(0_u64);
    let fade_ticker_running = Rc::new(std::cell::Cell::new(false));
    let kb_alive = Rc::new(std::cell::Cell::new(true));
    let kb_alive_drop = Rc::clone(&kb_alive);
    cleanup(move || kb_alive_drop.set(false));
    effect(move || {
        let _ = fade_tick.get();
        let mut active = pressed.get();
        let now = Instant::now();
        for (&pitch, &started) in &fading.get() {
            if now.duration_since(started).as_secs_f64() < SUSTAIN_FADE_S {
                active.insert(pitch);
            }
        }
        live_pitches.try_set(active);
    });
    let kb_size = signal((640.0_f32, 92.0_f32));
    let code_map = Rc::new(std::cell::RefCell::new(HashMap::<String, u8>::new()));
    let mouse_pitch = Rc::new(std::cell::Cell::new(None::<u8>));

    let ensure_fade_ticker = {
        let c = ctx.clone();
        let running = fade_ticker_running.clone();
        let alive = Rc::clone(&kb_alive);
        move || {
            if !alive.get() || running.replace(true) {
                return;
            }
            let r = running.clone();
            let a = Rc::clone(&alive);
            c.spawn_task(async move {
                loop {
                    nsh_core::element::timer(Duration::from_millis(40)).await;
                    if !a.get() {
                        r.set(false);
                        break;
                    }
                    let Some(mut cur) = nsh_core::element::untracked(|| fading.try_get()) else {
                        r.set(false);
                        break;
                    };
                    let now = Instant::now();
                    let before = cur.len();
                    cur.retain(|_, started| {
                        now.duration_since(*started).as_secs_f64() < SUSTAIN_FADE_S
                    });
                    if cur.len() != before && !fading.try_set(cur.clone()) {
                        r.set(false);
                        break;
                    }
                    let Some(next_tick) = nsh_core::element::untracked(|| fade_tick.try_get())
                        .map(|t| t.wrapping_add(1))
                    else {
                        r.set(false);
                        break;
                    };
                    if !fade_tick.try_set(next_tick) || cur.is_empty() {
                        r.set(false);
                        break;
                    }
                }
            });
        }
    };

    let note_on = {
        let c = ctx.clone();
        let l = local.clone();
        let rec = midi_rec.clone();
        move |pitch: u8| {
            let mut pset = pressed.get_untracked();
            if pset.insert(pitch) {
                pressed.set(pset);
            }
            let mut fmap = fading.get_untracked();
            if fmap.remove(&pitch).is_some() {
                fading.set(fmap);
            }
            if rec.is_active() {
                rec.record_note_on(pitch, 108);
            }
            dispatch_live_note(&c, &l, is_conn, pitch, true, false);
        }
    };

    let note_off = {
        let c = ctx.clone();
        let l = local.clone();
        let start_tick = ensure_fade_ticker.clone();
        let rec = midi_rec.clone();
        move |pitch: u8| {
            let mut pset = pressed.get_untracked();
            pset.remove(&pitch);
            pressed.set(pset);
            if rec.is_active() {
                rec.record_note_off(pitch);
            }
            if sustain.get_untracked() {
                let mut fmap = fading.get_untracked();
                fmap.insert(pitch, Instant::now());
                fading.set(fmap);
                start_tick();
                dispatch_live_note(&c, &l, is_conn, pitch, false, true);
            } else {
                dispatch_live_note(&c, &l, is_conn, pitch, false, false);
            }
        }
    };

    let dampen_fading = {
        let c = ctx.clone();
        let l = local.clone();
        move || {
            if !fading.get_untracked().is_empty() {
                fading.set(BTreeMap::new());
            }
            dispatch_dampen_fading(&c, &l, is_conn);
        }
    };

    let release_all = {
        let c = ctx.clone();
        let l = local.clone();
        let cmap = code_map.clone();
        let mp = mouse_pitch.clone();
        let rec = midi_rec.clone();
        move || {
            let held: Vec<u8> = cmap.borrow_mut().drain().map(|(_, p)| p).collect();
            if rec.is_active() {
                for p in held {
                    rec.record_note_off(p);
                }
            }
            mp.set(None);
            pressed.try_set(BTreeSet::new());
            fading.try_set(BTreeMap::new());
            dispatch_all_off(&c, &l, is_conn);
        }
    };

    let on_down = {
        let c_space = ctx.clone();
        let cmap = code_map.clone();
        let n_on = note_on.clone();
        let damp = dampen_fading.clone();
        let del_fn = on_delete_selected.clone();
        let alive = Rc::clone(&kb_alive);
        move |e: &KeyEvent| {
            if !alive.get() || e.modifiers.ctrl || e.modifiers.alt || e.modifiers.cmd || e.repeat {
                return;
            }
            let code = e.code.as_ref();
            let key = e.key.as_ref();
            if code == "Delete" || code == "Backspace" || key == "Delete" || key == "Backspace" {
                del_fn();
                return;
            }
            if is_sustain_toggle_key(code, key) {
                let next = !sustain.get_untracked();
                sustain.set(next);
                if !next {
                    damp();
                }
                return;
            }
            if code == "ArrowLeft" || code == "Minus" {
                octave.set((octave.get_untracked() - 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                return;
            }
            if code == "ArrowRight" || code == "ArrowUp" {
                octave.set((octave.get_untracked() + 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                return;
            }
            if code == "Space" || key == " " {
                super::toggle(&c_space);
                return;
            }
            if let Some(off) = key_to_offset(code, key) {
                let base = ((octave.get_untracked() + 1) * 12) as u8;
                let pitch = base.saturating_add(off).clamp(21, 108);
                let id = if !code.is_empty() {
                    code.to_owned()
                } else {
                    key.to_ascii_lowercase()
                };
                cmap.borrow_mut().insert(id, pitch);
                n_on(pitch);
            }
        }
    };

    let on_up = {
        let cmap = code_map.clone();
        let n_off = note_off.clone();
        let alive = Rc::clone(&kb_alive);
        move |e: &KeyEvent| {
            if !alive.get() {
                return;
            }
            let code = e.code.as_ref();
            let key = e.key.as_ref();
            let id = if !code.is_empty() {
                code.to_owned()
            } else {
                key.to_ascii_lowercase()
            };
            if let Some(pitch) = cmap.borrow_mut().remove(&id) {
                n_off(pitch);
            }
        }
    };

    ctx.piano_keys.install(on_down, on_up, release_all);

    let damp_btn = dampen_fading.clone();
    let rec_hdr = midi_rec.clone();
    let rec_btn_state = midi_rec.clone();
    let c_rec = ctx.clone();
    let l_rec = local.clone();
    let clear_fn = on_clear_notes.clone();

    let rec_btn_w = estimate_compact_btn_width(&["录谱", "完成录谱"], true);
    let header = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .h(px(34.0))
        .flex_shrink_0()
        .px_2p5()
        .gap_2()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let _ = fade_tick.get();
                    let rec_on = rec_hdr.active.get();
                    if rec_on {
                        let _ = rec_hdr.tick.get();
                        let s = rec_hdr.elapsed_s();
                        let mins = (s / 60.0).floor() as u64;
                        let secs = s - (mins as f64) * 60.0;
                        let cnt =
                            rec_hdr.recorded.with(|v| v.len()) + rec_hdr.held.with(|v| v.len());
                        return view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .min_w(px(0.0))
                            .gap_2()
                            .child(status_badge("录谱中", "danger"))
                            .child(
                                text(format!("{mins}:{secs:04.1} · {cnt} 音符"))
                                    .app_class("tabular-nums")
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(11.0))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .into_element();
                    }
                    let mut active = pressed.get();
                    let now = Instant::now();
                    for (&p, &started) in &fading.get() {
                        if now.duration_since(started).as_secs_f64() < SUSTAIN_FADE_S {
                            active.insert(p);
                        }
                    }
                    if active.is_empty() {
                        return view().into_element();
                    }
                    let txt = active
                        .iter()
                        .map(|&p| note_label(p))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    text(txt)
                        .app_class("tabular-nums")
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(11.0))
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_PRIMARY)
                        .into_element()
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_1p5()
                .child(compact_btn("−", false, move || {
                    octave.set((octave.get_untracked() - 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                }))
                .child(
                    view()
                        .w(px(46.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(dynamic(move || {
                            let oct = octave.get();
                            text(format!("C{oct}–G{}", oct + 2))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_SECONDARY)
                                .into_element()
                        })),
                )
                .child(compact_btn("+", false, move || {
                    octave.set((octave.get_untracked() + 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                }))
                .child(dynamic(move || {
                    let on = sustain.get();
                    let db = damp_btn.clone();
                    compact_btn("延音", on, move || {
                        let next = !sustain.get_untracked();
                        sustain.set(next);
                        if !next {
                            db();
                        }
                    })
                }))
                .child(dynamic(move || {
                    let on = rec_btn_state.active.get();
                    let rs = rec_btn_state.clone();
                    let cr = c_rec.clone();
                    let lr = l_rec.clone();
                    compact_btn_with_icon_fixed(
                        rec_btn_w,
                        if on { "完成录谱" } else { "录谱" },
                        Some(if on { "check" } else { "music" }),
                        on,
                        move || {
                            if on {
                                rs.finish(&cr);
                            } else {
                                rs.start(&cr, &lr, is_conn, audio_loaded);
                            }
                        },
                    )
                }))
                .child(dynamic(move || {
                    let rec_on = midi_rec.active.get();
                    let cf = clear_fn.clone();
                    compact_btn_stateful(None, "清空", None, false, rec_on, move || cf())
                })),
        );

    let mp_grant = mouse_pitch.clone();
    let mp_move = mouse_pitch.clone();
    let mp_rel = mouse_pitch.clone();
    let mp_term = mouse_pitch.clone();
    let n_on_grant = note_on.clone();
    let n_on_move = note_on.clone();
    let n_off_move = note_off.clone();
    let n_off_rel = note_off.clone();
    let n_off_term = note_off.clone();

    let keys_canvas = view()
        .test_id("midi-keyboard-keys")
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .cursor(Cursor::Pointer)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let s = (
                    b.size.width.0.max(180.0),
                    b.size.height.0.max(MIN_KEYS_HEIGHT_PX),
                );
                let (ow, oh) = kb_size.get_untracked();
                if (ow - s.0).abs() >= 0.5 || (oh - s.1).abs() >= 0.5 {
                    kb_size.set(s);
                }
            },
        )
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let (w, h) = kb_size.get_untracked();
            let base = ((octave.get_untracked() + 1) * 12) as u8;
            if let Some(pitch) = hit_test_key(e.location.x.0, e.location.y.0, w, h, base) {
                mp_grant.set(Some(pitch));
                n_on_grant(pitch);
            }
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let Some(prev) = mp_move.get() else {
                return;
            };
            let (w, h) = kb_size.get_untracked();
            let base = ((octave.get_untracked() + 1) * 12) as u8;
            if let Some(pitch) = hit_test_key(e.location.x.0, e.location.y.0, w, h, base)
                && pitch != prev
            {
                n_off_move(prev);
                mp_move.set(Some(pitch));
                n_on_move(pitch);
            }
        })
        .on_responder_release(move |_: &ResponderEvent| {
            if let Some(prev) = mp_rel.take() {
                n_off_rel(prev);
            }
        })
        .on_responder_terminate(move |_: &ResponderEvent| {
            if let Some(prev) = mp_term.take() {
                n_off_term(prev);
            }
        })
        .child(
            canvas(move || {
                let _ = fade_tick.get();
                let (w, h) = kb_size.get();
                let base = ((octave.get() + 1) * 12) as u8;
                let now = Instant::now();
                let mut fade_levels = BTreeMap::new();
                for (&p, &started) in &fading.get() {
                    let elapsed = now.duration_since(started).as_secs_f64();
                    if elapsed < SUSTAIN_FADE_S {
                        let lvl = (-elapsed / SUSTAIN_TAU_S).exp() as f32;
                        if lvl > 0.02 {
                            fade_levels.insert(p, lvl);
                        }
                    }
                }
                paint_piano_keyboard(w, h, base, &pressed.get(), &fade_levels, dark())
            })
            .size_full(),
        );

    view()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(header)
        .child(keys_canvas)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daw_keyboard_mapping_covers_two_octaves_and_chords() {
        assert_eq!(key_to_offset("KeyZ", "z"), Some(0));
        assert_eq!(key_to_offset("KeyC", "c"), Some(4));
        assert_eq!(key_to_offset("KeyB", "b"), Some(7));
        assert_eq!(key_to_offset("KeyQ", "q"), Some(12));
        assert_eq!(key_to_offset("Digit2", "2"), Some(13));
        assert_eq!(key_to_offset("BracketRight", "]"), Some(31));
        assert_eq!(note_label(60), "C4");
        assert_eq!(note_label(69), "A4");
        assert!(is_sustain_toggle_key("CapsLock", "CapsLock"));
        assert!(!is_sustain_toggle_key("Space", " "));
    }

    #[test]
    fn hit_test_scales_black_key_height_with_resized_keyboard() {
        let width = 760.0_f32;
        let white_w = width / white_key_offsets().len() as f32;
        let (_, c_sharp_x, c_sharp_w) = black_key_layout(white_w)[0];
        let cx = c_sharp_x + c_sharp_w * 0.5;
        assert_eq!(hit_test_key(cx, 50.0, width, 92.0, 60), Some(61));
        assert_eq!(hit_test_key(cx, 80.0, width, 92.0, 60), Some(62));
        assert_eq!(hit_test_key(cx, 120.0, width, 260.0, 60), Some(61));
        assert_eq!(hit_test_key(cx, 180.0, width, 260.0, 60), Some(62));
    }
}
