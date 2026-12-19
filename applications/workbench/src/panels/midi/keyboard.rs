use super::local::LocalMidi;
use super::*;
use nsh_core::{
    KeyEvent,
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::{ClaimRequest, Painter, ResponderEvent, TouchClaim, canvas, element_ref},
    geometry::px,
};
use rtstudio_ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    theme::{dark, pal},
    widgets::{compact_btn, status_badge},
};
use std::collections::{BTreeSet, HashMap};

const SPAN_SEMITONES: u8 = 32; // C..G (2.5+ octaves = 19 white + 13 black keys)
const MIN_OCTAVE: i32 = 2;
const MAX_OCTAVE: i32 = 5;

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

/// Maps physical DOM `code` (immune to IME/CapsLock) or fallback `key` to semitone offset `0..=31`.
pub(super) fn key_to_offset(code: &str, key: &str) -> Option<u8> {
    let by_code = match code {
        // Lower octave row (C..E+1)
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
        // Upper octave row (C+1..G+2)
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
    let black_h = height * 0.60;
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

fn paint_piano_keyboard(
    width: f32,
    height: f32,
    base_midi: u8,
    pressed: &BTreeSet<u8>,
    sustained: &BTreeSet<u8>,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(68.0);
    let whites = white_key_offsets();
    let white_w = w / whites.len() as f32;
    let black_h = h * 0.58;

    let bg = if is_dark { [18, 21, 27] } else { [229, 232, 238] };
    let wk_fill = if is_dark { [238, 241, 246] } else { [255, 255, 255] };
    let wk_border = if is_dark { [56, 62, 74] } else { [198, 203, 212] };
    let wk_press = if is_dark { [186, 232, 92] } else { [154, 210, 42] };
    let wk_sust = if is_dark { [132, 186, 94] } else { [204, 235, 138] };
    let bk_fill = if is_dark { [26, 30, 38] } else { [34, 38, 46] };
    let bk_press = if is_dark { [162, 218, 56] } else { [124, 178, 20] };
    let bk_sust = if is_dark { [96, 148, 62] } else { [112, 160, 58] };
    let wk_txt = [82, 88, 100];
    let wk_cap = [42, 48, 60];
    let bk_cap = [214, 220, 230];

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .fill_rect(0.0, 0.0, w, h);

    // White keys
    for (idx, &off) in whites.iter().enumerate() {
        let pitch = base_midi.saturating_add(off);
        let x = idx as f32 * white_w;
        let active = pressed.contains(&pitch);
        let held = !active && sustained.contains(&pitch);
        let fill = if active {
            wk_press
        } else if held {
            wk_sust
        } else {
            wk_fill
        };
        p = p
            .fill_style(rgb_c(fill[0], fill[1], fill[2]))
            .begin_path()
            .round_rect(rect_bounds(x + 0.8, 1.0, (white_w - 1.6).max(2.0), h - 2.0), px(3.0))
            .fill()
            .stroke_style(rgb_c(wk_border[0], wk_border[1], wk_border[2]))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(x + 0.8, 1.0, (white_w - 1.6).max(2.0), h - 2.0), px(3.0))
            .stroke();

        let cap = keycap_for_offset(off);
        let cx = x + white_w * 0.5;
        if !cap.is_empty() && white_w >= 14.0 {
            p = p
                .fill_style(rgb_c(wk_cap[0], wk_cap[1], wk_cap[2]))
                .font("bold 11px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(cap, cx, h - 22.0);
        }
        if white_w >= 18.0 && (off % 12 == 0 || active) {
            let lbl = note_label(pitch);
            p = p
                .fill_style(rgb_c(wk_txt[0], wk_txt[1], wk_txt[2]))
                .font("9px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&lbl, cx, h - 9.0);
        }
    }

    // Black keys on top
    for (off, bx, bw) in black_key_layout(white_w) {
        let pitch = base_midi.saturating_add(off);
        let active = pressed.contains(&pitch);
        let held = !active && sustained.contains(&pitch);
        let fill = if active {
            bk_press
        } else if held {
            bk_sust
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
        if !cap.is_empty() && bw >= 11.0 {
            let txt_c = if active { [20, 24, 20] } else { bk_cap };
            p = p
                .fill_style(rgb_c(txt_c[0], txt_c[1], txt_c[2]))
                .font("bold 10px monospace")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(cap, bx + bw * 0.5, black_h - 11.0);
        }
    }

    p
}

fn dispatch_live_note(ctx: &StudioCtx, local: &LocalMidi, is_conn: bool, pitch: u8, on: bool) {
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call(
                    "rtlink",
                    "midi.live_note",
                    json!({"pitch": pitch, "on": on, "velocity": 108}),
                )
            })
            .await;
        });
    } else {
        local.live_note(ctx, pitch, on, 108);
    }
}

fn dispatch_all_off(ctx: &StudioCtx, local: &LocalMidi, is_conn: bool) {
    if is_conn {
        let orch = ctx.orch.clone();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call("rtlink", "midi.live_all_off", json!({}))
            })
            .await;
        });
    } else {
        local.live_all_off();
    }
}

pub(super) fn render(ctx: &StudioCtx, is_conn: bool, local: LocalMidi) -> AnyElement {
    let octave = signal(4i32); // C4..G6 by default
    let sustain = signal(false);
    let focused = signal(true);
    let pressed = signal(BTreeSet::<u8>::new());
    let sustained = signal(BTreeSet::<u8>::new());
    let kb_size = signal((640.0_f32, 92.0_f32));
    // Track which pitch each physical key code triggered (so shifting octave mid-hold still releases cleanly).
    let code_map = Rc::new(std::cell::RefCell::new(HashMap::<String, u8>::new()));
    let mouse_pitch = Rc::new(std::cell::Cell::new(None::<u8>));
    let focus_ref = element_ref();

    // Auto-focus keyboard surface right after mount so user can play immediately.
    {
        let fr = focus_ref;
        ctx.spawn_task(async move {
            nsh_core::element::timer(std::time::Duration::from_millis(20)).await;
            fr.focus();
        });
    }

    let note_on = {
        let c = ctx.clone();
        let l = local.clone();
        move |pitch: u8| {
            let mut pset = pressed.get_untracked();
            if pset.insert(pitch) {
                pressed.set(pset);
            }
            let mut sset = sustained.get_untracked();
            if sset.remove(&pitch) {
                sustained.set(sset);
            }
            dispatch_live_note(&c, &l, is_conn, pitch, true);
        }
    };

    let note_off = {
        let c = ctx.clone();
        let l = local.clone();
        move |pitch: u8| {
            let mut pset = pressed.get_untracked();
            pset.remove(&pitch);
            pressed.set(pset);
            if sustain.get_untracked() {
                let mut sset = sustained.get_untracked();
                sset.insert(pitch);
                sustained.set(sset);
            } else {
                dispatch_live_note(&c, &l, is_conn, pitch, false);
            }
        }
    };

    let release_sustained = {
        let c = ctx.clone();
        let l = local.clone();
        move || {
            let pset = pressed.get_untracked();
            let sset = sustained.get_untracked();
            if sset.is_empty() {
                return;
            }
            for &pitch in &sset {
                if !pset.contains(&pitch) {
                    dispatch_live_note(&c, &l, is_conn, pitch, false);
                }
            }
            sustained.set(BTreeSet::new());
        }
    };

    let panic_all_off = {
        let c = ctx.clone();
        let l = local.clone();
        let cmap = code_map.clone();
        let mp = mouse_pitch.clone();
        move || {
            cmap.borrow_mut().clear();
            mp.set(None);
            pressed.set(BTreeSet::new());
            sustained.set(BTreeSet::new());
            sustain.set(false);
            dispatch_all_off(&c, &l, is_conn);
        }
    };

    let on_down = {
        let cmap = code_map.clone();
        let n_on = note_on.clone();
        move |e: &KeyEvent| {
            if e.modifiers.ctrl || e.modifiers.alt || e.modifiers.cmd || e.repeat {
                return;
            }
            let code = e.code.as_ref();
            let key = e.key.as_ref();
            if code == "ArrowLeft" || code == "Minus" {
                octave.set((octave.get_untracked() - 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                return;
            }
            if code == "ArrowRight" || code == "ArrowUp" {
                octave.set((octave.get_untracked() + 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                return;
            }
            if code == "Space" || key == " " {
                sustain.set(true);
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
        let rel_s = release_sustained.clone();
        move |e: &KeyEvent| {
            let code = e.code.as_ref();
            let key = e.key.as_ref();
            if code == "Space" || key == " " {
                sustain.set(false);
                rel_s();
                return;
            }
            let id = if !code.is_empty() {
                code.to_owned()
            } else {
                key.to_ascii_lowercase()
            };
            if let Some(pitch) = cmap.borrow_mut().remove(&id) {
                n_off(pitch);
            } else if let Some(off) = key_to_offset(code, key) {
                let base = ((octave.get_untracked() + 1) * 12) as u8;
                let pitch = base.saturating_add(off).clamp(21, 108);
                n_off(pitch);
            }
        }
    };

    let on_blur_fn = {
        let panic = panic_all_off.clone();
        move || {
            focused.set(false);
            panic();
        }
    };

    let fr_click = focus_ref;
    let fr_oct_down = focus_ref;
    let fr_oct_up = focus_ref;
    let fr_sust = focus_ref;
    let fr_panic = focus_ref;
    let rel_sust_btn = release_sustained.clone();
    let panic_btn = panic_all_off.clone();

    let header = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .w_full()
        .px_2p5()
        .py_1()
        .gap_2()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(dynamic(move || {
                    let is_f = focused.get();
                    let label = if is_f {
                        if is_conn {
                            "键盘直连电机"
                        } else {
                            "键盘本机试弹"
                        }
                    } else {
                        "点击琴键激活键盘"
                    };
                    status_badge(label, if is_f { "success" } else { "muted" })
                }))
                .child(dynamic(move || {
                    let mut active = pressed.get();
                    for p in sustained.get() {
                        active.insert(p);
                    }
                    let txt = if active.is_empty() {
                        "Z-M 低音 · Q-] 高音 · ←/→ 换八度".to_owned()
                    } else {
                        active
                            .iter()
                            .map(|&p| note_label(p))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    };
                    text(txt)
                        .app_class("tabular-nums")
                        .text_size(px(11.0))
                        .font_family(pal::FONT_MONO)
                        .text_color(if active.is_empty() {
                            pal::TEXT_MUTED
                        } else {
                            pal::TEXT_PRIMARY
                        })
                        .into_element()
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(compact_btn("−", false, move || {
                    octave.set((octave.get_untracked() - 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                    fr_oct_down.focus();
                    focused.set(true);
                }))
                .child(dynamic(move || {
                    let oct = octave.get();
                    text(format!("C{oct}–G{}", oct + 2))
                        .app_class("tabular-nums")
                        .text_size(px(11.0))
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_SECONDARY)
                        .into_element()
                }))
                .child(compact_btn("+", false, move || {
                    octave.set((octave.get_untracked() + 1).clamp(MIN_OCTAVE, MAX_OCTAVE));
                    fr_oct_up.focus();
                    focused.set(true);
                }))
                .child(dynamic(move || {
                    let on = sustain.get();
                    let rs = rel_sust_btn.clone();
                    compact_btn("延音", on, move || {
                        let next = !sustain.get_untracked();
                        sustain.set(next);
                        if !next {
                            rs();
                        }
                        fr_sust.focus();
                        focused.set(true);
                    })
                }))
                .child(compact_btn("全停", false, move || {
                    panic_btn();
                    fr_panic.focus();
                    focused.set(true);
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
        .w_full()
        .h(px(92.0))
        .cursor(Cursor::Pointer)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let s = (b.size.width.0.max(200.0), b.size.height.0.max(68.0));
                let (ow, oh) = kb_size.get_untracked();
                if (ow - s.0).abs() > 1.0 || (oh - s.1).abs() > 1.0 {
                    kb_size.set(s);
                }
            },
        )
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            fr_click.focus();
            focused.set(true);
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
                let (w, h) = kb_size.get();
                let base = ((octave.get() + 1) * 12) as u8;
                paint_piano_keyboard(w, h, base, &pressed.get(), &sustained.get(), dark())
            })
            .size_full(),
        );

    view()
        .element_ref(&focus_ref)
        .focusable(true)
        .on_key_down(on_down)
        .on_key_up(on_up)
        .on_blur(on_blur_fn)
        .flex()
        .flex_col()
        .w_full()
        .border_t_1()
        .border_color(pal::BORDER)
        .child(header)
        .child(keys_canvas)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daw_keyboard_mapping_covers_two_octaves_and_chords() {
        assert_eq!(key_to_offset("KeyZ", "z"), Some(0)); // C4
        assert_eq!(key_to_offset("KeyC", "c"), Some(4)); // E4
        assert_eq!(key_to_offset("KeyB", "b"), Some(7)); // G4
        assert_eq!(key_to_offset("KeyQ", "q"), Some(12)); // C5
        assert_eq!(key_to_offset("Digit2", "2"), Some(13)); // C#5
        assert_eq!(key_to_offset("BracketRight", "]"), Some(31)); // G6
        assert_eq!(note_label(60), "C4");
        assert_eq!(note_label(69), "A4");
    }
}
