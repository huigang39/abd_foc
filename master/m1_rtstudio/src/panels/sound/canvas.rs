use crate::ui::canvas_plot::{rect_bounds, rgb_c, rgba_c};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::Painter,
    geometry::px,
};

pub const MIDI_PIANO_KEY_W: f32 = 46.0;
pub const MIDI_RULER_H: f32 = 22.0;

pub fn piano_roll_pitch_bounds(min_pitch: u8, max_pitch: u8) -> (u8, u8) {
    let lo_p = min_pitch.saturating_sub(2).max(21);
    let hi_p = max_pitch.saturating_add(2).min(108).max(lo_p + 12);
    (lo_p, hi_p)
}

fn note_name(pitch: u8) -> String {
    let name = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][usize::from(pitch % 12)];
    format!("{name}{}", i16::from(pitch / 12) - 1)
}

#[allow(clippy::too_many_arguments)]
pub fn paint_midi_piano_roll_canvas(
    width: f32,
    height: f32,
    notes: &[(u8, f64, f64, u8)],
    live_recording_notes: &[(u8, f64, f64)],
    min_pitch: u8,
    max_pitch: u8,
    duration_s: f64,
    cursor_s: f64,
    view_start_s: f64,
    view_span_s: f64,
    playing: bool,
    _midi_recording: bool,
    selected_idx: Option<usize>,
    clip_range: Option<(f64, f64)>,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(120.0);
    let bg = if is_dark {
        [20, 23, 29]
    } else {
        [247, 248, 250]
    };
    let black_lane = if is_dark {
        [16, 19, 24]
    } else {
        [238, 240, 244]
    };
    let ruler_bg = if is_dark {
        [27, 30, 37]
    } else {
        [241, 242, 245]
    };
    let border = if is_dark {
        [46, 50, 58]
    } else {
        [222, 224, 229]
    };
    let octave_line = if is_dark {
        [62, 68, 79]
    } else {
        [200, 204, 212]
    };
    let text_mut = if is_dark {
        [146, 152, 162]
    } else {
        [96, 101, 110]
    };
    let note_fill = if is_dark {
        [126, 168, 255]
    } else {
        [61, 99, 209]
    };
    let note_active = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
    let head_col = if is_dark {
        [255, 36, 36]
    } else {
        [230, 16, 16]
    };

    let (lo_p, hi_p) = piano_roll_pitch_bounds(min_pitch, max_pitch);
    let pitch_count = usize::from(hi_p - lo_p + 1);
    let grid_x = MIDI_PIANO_KEY_W;
    let grid_y = MIDI_RULER_H;
    let grid_w = (w - grid_x).max(40.0);
    let grid_h = (h - grid_y).max(40.0);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let span_s = view_span_s.max(0.5);
    let start_s = view_start_s.max(0.0);
    let end_s = start_s + span_s;

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill();

    let is_black_key = |pitch: u8| matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);

    for idx in 0..pitch_count {
        let pitch = hi_p - (idx as u8);
        let ry = grid_y + (idx as f32) * row_h;
        let black = is_black_key(pitch);
        let sounding = playing
            && notes
                .iter()
                .any(|&(np, ns, nd, _)| np == pitch && cursor_s >= ns && cursor_s < ns + nd);

        if black {
            p = p
                .fill_style(rgb_c(black_lane[0], black_lane[1], black_lane[2]))
                .begin_path()
                .rect(rect_bounds(grid_x, ry, grid_w, row_h))
                .fill();
        }
        if pitch.is_multiple_of(12) {
            p = p
                .stroke_style(rgb_c(octave_line[0], octave_line[1], octave_line[2]))
                .line_width(1.0)
                .begin_path()
                .move_to(grid_x, ry + row_h)
                .line_to(w, ry + row_h)
                .stroke();
        } else if row_h >= 6.0 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.45))
                .line_width(0.6)
                .begin_path()
                .move_to(grid_x, ry + row_h)
                .line_to(w, ry + row_h)
                .stroke();
        }

        let key_rgb = if sounding {
            note_active
        } else if black {
            if is_dark { [34, 37, 44] } else { [54, 58, 66] }
        } else if is_dark {
            [218, 222, 228]
        } else {
            [255, 255, 255]
        };
        p = p
            .fill_style(rgb_c(key_rgb[0], key_rgb[1], key_rgb[2]))
            .begin_path()
            .rect(rect_bounds(0.0, ry, grid_x - 1.0, (row_h - 0.5).max(1.0)))
            .fill();
        if pitch.is_multiple_of(12) && row_h >= 6.5 {
            let oct = (i32::from(pitch) / 12) - 1;
            let lbl_c = if sounding {
                if is_dark {
                    [6, 27, 13]
                } else {
                    [255, 255, 255]
                }
            } else {
                [46, 52, 62]
            };
            p = p
                .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(lbl_c[0], lbl_c[1], lbl_c[2]))
                .text_align(CanvasTextAlign::Right)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("C{oct}"), grid_x - 5.0, ry + row_h * 0.5);
        }
    }

    p = p
        .fill_style(rgb_c(ruler_bg[0], ruler_bg[1], ruler_bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, grid_y))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, grid_y)
        .line_to(w, grid_y)
        .move_to(grid_x, 0.0)
        .line_to(grid_x, h)
        .stroke();

    let raw_step = (span_s / 7.0).max(0.1);
    let step_s = if raw_step <= 0.25 {
        0.25
    } else if raw_step <= 0.5 {
        0.5
    } else if raw_step <= 1.0 {
        1.0
    } else if raw_step <= 2.0 {
        2.0
    } else if raw_step <= 5.0 {
        5.0
    } else {
        10.0
    };
    let first_tick = (start_s / step_s).floor() * step_s;
    let mut tick_s = first_tick;
    while tick_s <= end_s + 1e-6 {
        if tick_s >= start_s - 1e-6 {
            let tx = grid_x + (((tick_s - start_s) / span_s) as f32) * grid_w;
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.8)
                .begin_path()
                .move_to(tx, grid_y)
                .line_to(tx, h)
                .stroke()
                .font("400 10px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("{tick_s:.1} s"), tx + 3.0, grid_y * 0.5);
        }
        tick_s += step_s;
    }

    if duration_s > start_s && duration_s <= end_s {
        let ex = grid_x + (((duration_s - start_s) / span_s) as f32) * grid_w;
        p = p
            .stroke_style(rgba_c(octave_line[0], octave_line[1], octave_line[2], 0.9))
            .line_width(1.2)
            .line_dash(&[px(4.0), px(3.0)])
            .begin_path()
            .move_to(ex, grid_y)
            .line_to(ex, h)
            .stroke()
            .line_dash(&[]);
    }

    if let Some((c0, c1)) = clip_range
        && c1 > c0 + 1e-3
        && c1 > start_s
        && c0 < end_s
    {
        let clip_col = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
        let cx0 = (grid_x + (((c0 - start_s) / span_s) as f32) * grid_w).max(grid_x);
        let cx1 = (grid_x + (((c1 - start_s) / span_s) as f32) * grid_w).min(w);
        if cx1 > cx0 {
            p = p
                .fill_style(rgba_c(clip_col[0], clip_col[1], clip_col[2], 0.12))
                .begin_path()
                .rect(rect_bounds(cx0, grid_y, cx1 - cx0, grid_h))
                .fill()
                .fill_style(rgba_c(clip_col[0], clip_col[1], clip_col[2], 0.28))
                .begin_path()
                .rect(rect_bounds(cx0, 0.0, cx1 - cx0, grid_y))
                .fill();
            if c0 >= start_s && c0 <= end_s {
                p = p
                    .stroke_style(rgb_c(clip_col[0], clip_col[1], clip_col[2]))
                    .line_width(2.0)
                    .begin_path()
                    .move_to(cx0, 0.0)
                    .line_to(cx0, h)
                    .stroke()
                    .fill_style(rgb_c(clip_col[0], clip_col[1], clip_col[2]))
                    .begin_path()
                    .rect(rect_bounds(cx0, 0.0, 4.5, grid_y))
                    .fill();
            }
            if c1 >= start_s && c1 <= end_s {
                p = p
                    .stroke_style(rgb_c(clip_col[0], clip_col[1], clip_col[2]))
                    .line_width(2.0)
                    .begin_path()
                    .move_to(cx1, 0.0)
                    .line_to(cx1, h)
                    .stroke()
                    .fill_style(rgb_c(clip_col[0], clip_col[1], clip_col[2]))
                    .begin_path()
                    .rect(rect_bounds((cx1 - 4.5).max(grid_x), 0.0, 4.5, grid_y))
                    .fill();
            }
            if cx1 - cx0 >= 76.0 {
                let lbl = format!("{c0:.1} s - {c1:.1} s ({:.1} s)", c1 - c0);
                let ink = if is_dark {
                    [196, 246, 214]
                } else {
                    [12, 66, 30]
                };
                p = p
                    .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
                    .fill_style(rgb_c(ink[0], ink[1], ink[2]))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_text(&lbl, (cx0 + cx1) * 0.5, grid_y * 0.5);
            }
        }
    }

    for (note_idx, &(pitch, ns, nd, vel)) in notes.iter().enumerate() {
        if pitch < lo_p || pitch > hi_p || ns + nd < start_s || ns > end_s {
            continue;
        }
        let x0 = (grid_x + (((ns - start_s) / span_s) as f32) * grid_w).max(grid_x);
        let x1 = (grid_x + (((ns + nd - start_s) / span_s) as f32) * grid_w).min(w);
        let nw = (x1 - x0).max(2.5);
        let idx = usize::from(hi_p - pitch);
        let ny = grid_y + (idx as f32) * row_h + 0.8;
        let nh = (row_h - 1.6).max(2.0);
        let active_now = playing && cursor_s >= ns && cursor_s < ns + nd;
        let selected = selected_idx == Some(note_idx);
        let alpha = (0.56 + 0.44 * (f32::from(vel) / 127.0)).clamp(0.48, 1.0);
        let col = if active_now {
            note_active
        } else if selected {
            if is_dark {
                [46, 200, 96]
            } else {
                [17, 128, 57]
            }
        } else {
            note_fill
        };
        let radius = (nh * 0.28).min(3.5);
        if active_now {
            p = p
                .fill_style(rgba_c(
                    col[0],
                    col[1],
                    col[2],
                    if is_dark { 0.28 } else { 0.20 },
                ))
                .begin_path()
                .round_rect(
                    rect_bounds((x0 - 2.0).max(grid_x), ny - 1.8, nw + 4.0, nh + 3.6),
                    px(radius + 1.5),
                )
                .fill();
        }
        p = p
            .fill_style(rgba_c(
                col[0],
                col[1],
                col[2],
                if active_now || selected { 1.0 } else { alpha },
            ))
            .begin_path()
            .round_rect(rect_bounds(x0, ny, nw, nh), px(radius))
            .fill();
        if nh >= 5.0 && nw >= 4.0 {
            p = p
                .fill_style(rgba_c(255, 255, 255, if active_now { 0.36 } else { 0.18 }))
                .fill_rect(x0 + 1.0, ny + 0.6, (nw - 2.0).max(1.0), 1.1);
        }
        if selected {
            let rim = if is_dark {
                [255, 255, 255]
            } else {
                [24, 34, 10]
            };
            p = p
                .stroke_style(rgba_c(rim[0], rim[1], rim[2], 0.92))
                .line_width(1.6)
                .begin_path()
                .round_rect(rect_bounds(x0, ny, nw, nh), px(radius))
                .stroke();
            if nw >= 10.0 {
                let hx = (x0 + nw - 4.0).max(x0 + 2.0);
                p = p
                    .fill_style(rgba_c(255, 255, 255, 0.85))
                    .begin_path()
                    .round_rect(rect_bounds(hx, ny + 2.0, 2.4, (nh - 4.0).max(2.0)), px(1.0))
                    .fill();
            }
        }
        let name = note_name(pitch);
        let size = ((nw - 2.) / (name.len() as f32 * 0.62))
            .min(nh)
            .min(12.)
            .floor();
        if size >= 7. {
            let ink = if active_now {
                if is_dark { [6, 27, 13] } else { [255; 3] }
            } else if is_dark || alpha < 0.69 {
                [14, 25, 44]
            } else {
                [255; 3]
            };
            p = p
                .fill_style(rgb_c(ink[0], ink[1], ink[2]))
                .font(&format!("600 {size}px 'Consolas', monospace"))
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&name, x0 + nw * 0.5, ny + nh * 0.5);
        }
    }

    for &(pitch, ns, nd) in live_recording_notes {
        if pitch < lo_p || pitch > hi_p || ns + nd < start_s || ns > end_s {
            continue;
        }
        let x0 = (grid_x + (((ns - start_s) / span_s) as f32) * grid_w).max(grid_x);
        let x1 = (grid_x + (((ns + nd - start_s) / span_s) as f32) * grid_w).min(w);
        let nw = (x1 - x0).max(3.0);
        let idx = usize::from(hi_p - pitch);
        let ny = grid_y + (idx as f32) * row_h + 0.8;
        let nh = (row_h - 1.6).max(2.0);
        let rec_r = (nh * 0.28).min(3.5);
        p = p
            .fill_style(rgba_c(head_col[0], head_col[1], head_col[2], 0.24))
            .begin_path()
            .round_rect(
                rect_bounds((x0 - 1.8).max(grid_x), ny - 1.5, nw + 3.6, nh + 3.0),
                px(rec_r + 1.2),
            )
            .fill()
            .fill_style(rgba_c(head_col[0], head_col[1], head_col[2], 0.94))
            .begin_path()
            .round_rect(rect_bounds(x0, ny, nw, nh), px(rec_r))
            .fill();
    }

    if cursor_s >= start_s && cursor_s <= end_s {
        let cx = grid_x + (((cursor_s - start_s) / span_s) as f32) * grid_w;
        p = p
            .stroke_style(rgba_c(
                head_col[0],
                head_col[1],
                head_col[2],
                if playing { 0.20 } else { 0.12 },
            ))
            .line_width(7.0)
            .begin_path()
            .move_to(cx, grid_y)
            .line_to(cx, h)
            .stroke()
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(1.6)
            .begin_path()
            .move_to(cx, 0.0)
            .line_to(cx, h)
            .stroke()
            .fill_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .begin_path()
            .move_to(cx - 5.0, 0.0)
            .line_to(cx + 5.0, 0.0)
            .line_to(cx, 7.5)
            .close_path()
            .fill();
    }

    p
}

#[allow(clippy::too_many_arguments)]
pub fn paint_midi_overview_bar(
    width: f32,
    height: f32,
    notes: &[(u8, f64, f64, u8)],
    min_pitch: u8,
    max_pitch: u8,
    duration_s: f64,
    cursor_s: f64,
    view_start_s: f64,
    view_span_s: f64,
    clip_range: Option<(f64, f64)>,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(16.0);
    let dur = duration_s.max(0.1);
    let bg = if is_dark {
        [24, 27, 34]
    } else {
        [241, 243, 246]
    };
    let border = if is_dark {
        [46, 50, 58]
    } else {
        [220, 223, 229]
    };
    let note_c = if is_dark {
        [112, 146, 220]
    } else {
        [82, 118, 212]
    };
    let thumb_c = if is_dark {
        [255, 255, 255]
    } else {
        [36, 44, 58]
    };
    let clip_c = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
    let head_c = if is_dark {
        [255, 36, 36]
    } else {
        [230, 16, 16]
    };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, 0.5)
        .line_to(w, 0.5)
        .stroke();

    let track_x = MIDI_PIANO_KEY_W;
    let track_w = (w - track_x).max(40.0);
    let p_lo = f32::from(min_pitch);
    let p_span = f32::from(max_pitch.saturating_sub(min_pitch)).max(12.0);
    for &(pitch, ns, nd, _) in notes {
        let x0 = track_x + ((ns / dur).clamp(0.0, 1.0) as f32) * track_w;
        let x1 = track_x + (((ns + nd) / dur).clamp(0.0, 1.0) as f32) * track_w;
        let nw = (x1 - x0).max(1.2);
        let y_frac = 1.0 - ((f32::from(pitch) - p_lo) / p_span).clamp(0.0, 1.0);
        let ny = 3.0 + y_frac * (h - 7.5);
        p = p
            .fill_style(rgba_c(note_c[0], note_c[1], note_c[2], 0.55))
            .begin_path()
            .rect(rect_bounds(x0, ny, nw, 1.8))
            .fill();
    }

    if let Some((c0, c1)) = clip_range
        && c1 > c0 + 1e-3
    {
        let cx0 = track_x + ((c0 / dur).clamp(0.0, 1.0) as f32) * track_w;
        let cx1 = track_x + ((c1 / dur).clamp(0.0, 1.0) as f32) * track_w;
        p = p
            .fill_style(rgba_c(clip_c[0], clip_c[1], clip_c[2], 0.35))
            .begin_path()
            .rect(rect_bounds(cx0, 1.0, (cx1 - cx0).max(2.0), h - 2.0))
            .fill();
    }

    let v0 = (view_start_s / dur).clamp(0.0, 1.0) as f32;
    let v_span = (view_span_s / dur).clamp(0.0, 1.0) as f32;
    let vx = track_x + v0 * track_w;
    let vw = (v_span * track_w).max(16.0).min(track_w - (vx - track_x));
    p = p
        .fill_style(rgba_c(thumb_c[0], thumb_c[1], thumb_c[2], 0.14))
        .begin_path()
        .round_rect(rect_bounds(vx, 2.0, vw, h - 4.0), px(3.0))
        .fill()
        .stroke_style(rgba_c(thumb_c[0], thumb_c[1], thumb_c[2], 0.45))
        .line_width(1.1)
        .begin_path()
        .round_rect(rect_bounds(vx, 2.0, vw, h - 4.0), px(3.0))
        .stroke();

    let hx = track_x + ((cursor_s / dur).clamp(0.0, 1.0) as f32) * track_w;
    p = p
        .stroke_style(rgb_c(head_c[0], head_c[1], head_c[2]))
        .line_width(1.5)
        .begin_path()
        .move_to(hx, 1.0)
        .line_to(hx, h - 1.0)
        .stroke();

    p
}

#[allow(clippy::too_many_arguments)]
pub fn paint_audio_waveform_canvas(
    width: f32,
    height: f32,
    peaks: &[u8],
    rms: &[u8],
    duration_s: f64,
    cursor_s: f64,
    view_start_s: f64,
    view_span_s: f64,
    playing: bool,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(120.0);
    let bg = if is_dark {
        [20, 23, 29]
    } else {
        [247, 248, 250]
    };
    let ruler_bg = if is_dark {
        [27, 30, 37]
    } else {
        [241, 242, 245]
    };
    let border = if is_dark {
        [46, 50, 58]
    } else {
        [222, 224, 229]
    };
    let grid = if is_dark {
        [38, 43, 52]
    } else {
        [228, 231, 237]
    };
    let text_mut = if is_dark {
        [146, 152, 162]
    } else {
        [96, 101, 110]
    };
    let bar_idle = if is_dark {
        [94, 128, 198]
    } else {
        [126, 152, 214]
    };
    let bar_played = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
    let head_col = if is_dark {
        [255, 36, 36]
    } else {
        [230, 16, 16]
    };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .fill_rect(0.0, 0.0, w, h)
        .fill_style(rgb_c(ruler_bg[0], ruler_bg[1], ruler_bg[2]))
        .fill_rect(0.0, 0.0, w, MIDI_RULER_H)
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, MIDI_RULER_H)
        .line_to(w, MIDI_RULER_H)
        .stroke();

    let pad_x = 12.0_f32;
    let track_x = pad_x;
    let track_w = (w - pad_x * 2.0).max(40.0);
    let wave_top = MIDI_RULER_H + 14.0;
    let wave_h = (h - wave_top - 16.0).max(40.0);
    let mid_y = wave_top + wave_h * 0.5;
    let dur = duration_s.max(0.1);
    let span = view_span_s.clamp(0.5, dur.max(0.5));
    let start = view_start_s.clamp(0.0, (dur - span).max(0.0));
    let end = start + span;

    let tick_step = if span > 180.0 {
        30.0
    } else if span > 90.0 {
        15.0
    } else if span > 45.0 {
        10.0
    } else if span > 20.0 {
        5.0
    } else if span > 8.0 {
        2.0
    } else if span > 3.5 {
        1.0
    } else {
        0.5
    };
    let first_tick = (start / tick_step).ceil() * tick_step;
    let mut t = first_tick;
    while t <= end + 1e-6 {
        let x = track_x + (((t - start) / span) as f32) * track_w;
        p = p
            .stroke_style(rgb_c(grid[0], grid[1], grid[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(x, MIDI_RULER_H)
            .line_to(x, h)
            .stroke();
        let label = if tick_step < 1.0 {
            format!("{t:.1} s")
        } else {
            let total = t.round() as u64;
            format!("{}:{:02}", total / 60, total % 60)
        };
        p = p
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .font("10px monospace")
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&label, x + 3.0, MIDI_RULER_H * 0.5);
        t += tick_step;
    }

    p = p
        .stroke_style(rgba_c(text_mut[0], text_mut[1], text_mut[2], 0.28))
        .line_width(1.0)
        .begin_path()
        .move_to(track_x, mid_y)
        .line_to(track_x + track_w, mid_y)
        .stroke();

    let head_x = track_x + (((cursor_s - start) / span) as f32) * track_w;
    if !peaks.is_empty() {
        let n = peaks.len();
        let has_rms = rms.len() == n;
        let target_bars = ((track_w / 3.4).floor() as usize).clamp(32, 420);
        let visible_buckets = ((span / dur) * n as f64).max(1.0);
        let stride = (visible_buckets / target_bars as f64).ceil().max(1.0) as usize;
        let bar_dt = (stride as f64 / n as f64) * dur;
        let slot_w = ((bar_dt / span) as f32) * track_w;
        let bar_w = (slot_w * 0.72).clamp(1.4, 5.5);
        let max_half = wave_h * 0.45;
        let radius = px((bar_w * 0.45).min(2.0));

        let k_start = (start / bar_dt).floor().max(0.0) as usize;
        let k_end = ((end.min(dur) / bar_dt).ceil().max(0.0) as usize).min(n.div_ceil(stride));
        for k in k_start..k_end {
            let lo = k * stride;
            if lo >= n {
                break;
            }
            let hi = (lo + stride).min(n);
            let t_mid = ((lo as f64 + hi as f64) * 0.5 / n as f64) * dur;
            let cx = track_x + (((t_mid - start) / span) as f32) * track_w;
            if cx + bar_w * 0.5 < track_x || cx - bar_w * 0.5 > track_x + track_w {
                continue;
            }
            let mut pk = 0u8;
            let mut rms_sum = 0u32;
            for idx in lo..hi {
                if peaks[idx] > pk {
                    pk = peaks[idx];
                }
                if has_rms {
                    rms_sum += u32::from(rms[idx]);
                }
            }
            let amp = if has_rms {
                (rms_sum as f32 / (hi - lo).max(1) as f32) / 255.0
            } else {
                f32::from(pk) / 255.0 * 0.65
            };
            let half = (amp * max_half).max(1.2);
            let played = t_mid <= cursor_s;
            let col = if played { bar_played } else { bar_idle };
            let alpha = if played {
                if playing { 0.96 } else { 0.84 }
            } else {
                0.78
            };
            let x0 = (cx - bar_w * 0.5).max(track_x);
            let x1 = (cx + bar_w * 0.5).min(track_x + track_w);
            if x1 <= x0 {
                continue;
            }
            if has_rms {
                let pk_half = ((f32::from(pk) / 255.0) * max_half).max(half);
                if pk_half > half + 0.8 {
                    p = p
                        .fill_style(rgba_c(
                            col[0],
                            col[1],
                            col[2],
                            if played { 0.28 } else { 0.20 },
                        ))
                        .begin_path()
                        .round_rect(
                            rect_bounds(x0, mid_y - pk_half, x1 - x0, pk_half * 2.0),
                            radius,
                        )
                        .fill();
                }
            }
            p = p
                .fill_style(rgba_c(col[0], col[1], col[2], alpha))
                .begin_path()
                .round_rect(rect_bounds(x0, mid_y - half, x1 - x0, half * 2.0), radius)
                .fill();
        }
    }

    if cursor_s >= start - 1e-4 && cursor_s <= end + 1e-4 {
        let clamped_x = head_x.clamp(track_x, track_x + track_w);
        p = p
            .stroke_style(rgba_c(
                head_col[0],
                head_col[1],
                head_col[2],
                if playing { 0.20 } else { 0.12 },
            ))
            .line_width(7.0)
            .begin_path()
            .move_to(clamped_x, MIDI_RULER_H)
            .line_to(clamped_x, h)
            .stroke()
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(1.8)
            .begin_path()
            .move_to(clamped_x, MIDI_RULER_H)
            .line_to(clamped_x, h)
            .stroke()
            .fill_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .begin_path()
            .round_rect(
                rect_bounds(clamped_x - 3.5, MIDI_RULER_H - 7.0, 7.0, 7.0),
                px(2.0),
            )
            .fill();
    }

    p
}

#[allow(clippy::too_many_arguments)]
pub fn paint_audio_overview_bar(
    width: f32,
    height: f32,
    peaks: &[u8],
    duration_s: f64,
    cursor_s: f64,
    view_start_s: f64,
    view_span_s: f64,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(16.0);
    let bg = if is_dark {
        [24, 27, 34]
    } else {
        [241, 243, 246]
    };
    let border = if is_dark {
        [46, 50, 58]
    } else {
        [222, 224, 229]
    };
    let bar_c = if is_dark {
        [112, 148, 220]
    } else {
        [92, 126, 204]
    };
    let thumb_c = if is_dark {
        [180, 192, 214]
    } else {
        [76, 88, 108]
    };
    let head_c = if is_dark {
        [255, 36, 36]
    } else {
        [230, 16, 16]
    };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .fill_rect(0.0, 0.0, w, h)
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, 0.5)
        .line_to(w, 0.5)
        .stroke();

    let pad_x = 12.0_f32;
    let track_x = pad_x;
    let track_w = (w - pad_x * 2.0).max(40.0);
    let dur = duration_s.max(0.1);
    let mid_y = h * 0.5;

    if !peaks.is_empty() {
        let n = peaks.len();
        let bars = ((track_w / 2.5).floor() as usize).clamp(32, 320);
        let slot_w = track_w / bars as f32;
        let max_half = (h - 6.0).max(4.0) * 0.5;
        for b in 0..bars {
            let i0 = (b * n / bars).min(n - 1);
            let i1 = (((b + 1) * n / bars).max(i0 + 1)).min(n);
            let mut pk = 0u8;
            for &v in &peaks[i0..i1] {
                if v > pk {
                    pk = v;
                }
            }
            let half = ((f32::from(pk) / 255.0) * max_half).max(1.0);
            let x = track_x + b as f32 * slot_w;
            p = p
                .fill_style(rgba_c(bar_c[0], bar_c[1], bar_c[2], 0.45))
                .fill_rect(x, mid_y - half, (slot_w * 0.8).max(1.0), half * 2.0);
        }
    }

    let v0 = (view_start_s / dur).clamp(0.0, 1.0) as f32;
    let v_span = (view_span_s / dur).clamp(0.0, 1.0) as f32;
    let vx = track_x + v0 * track_w;
    let vw = (v_span * track_w).max(16.0).min(track_w - (vx - track_x));
    p = p
        .fill_style(rgba_c(thumb_c[0], thumb_c[1], thumb_c[2], 0.14))
        .begin_path()
        .round_rect(rect_bounds(vx, 2.0, vw, h - 4.0), px(3.0))
        .fill()
        .stroke_style(rgba_c(thumb_c[0], thumb_c[1], thumb_c[2], 0.48))
        .line_width(1.1)
        .begin_path()
        .round_rect(rect_bounds(vx, 2.0, vw, h - 4.0), px(3.0))
        .stroke();

    let hx = track_x + ((cursor_s / dur).clamp(0.0, 1.0) as f32) * track_w;
    p = p
        .stroke_style(rgb_c(head_c[0], head_c[1], head_c[2]))
        .line_width(1.5)
        .begin_path()
        .move_to(hx, 1.0)
        .line_to(hx, h - 1.0)
        .stroke();

    p
}

pub fn paint_audio_spectrum_canvas(
    width: f32,
    height: f32,
    bands: &[f32; 32],
    peaks: &[f32; 32],
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(72.0);
    let bg = if is_dark {
        [18, 21, 27]
    } else {
        [247, 248, 250]
    };
    let grid = if is_dark {
        [44, 49, 58]
    } else {
        [224, 227, 232]
    };
    let text_mut = if is_dark {
        [144, 150, 162]
    } else {
        [104, 110, 120]
    };
    let low_col = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
    let high_col = if is_dark {
        [96, 178, 255]
    } else {
        [54, 118, 224]
    };
    let peak_col = if is_dark {
        [236, 244, 255]
    } else {
        [46, 62, 86]
    };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .fill_rect(0.0, 0.0, w, h);

    let pad_l = 12.0_f32;
    let pad_r = 12.0_f32;
    let pad_t = 10.0_f32;
    let axis_h = 18.0_f32;
    let plot_w = (w - pad_l - pad_r).max(60.0);
    let plot_h = (h - pad_t - axis_h).max(24.0);
    let base_y = pad_t + plot_h;

    for i in 0..=3 {
        let y = pad_t + plot_h * (i as f32 / 3.0);
        p = p
            .stroke_style(rgba_c(
                grid[0],
                grid[1],
                grid[2],
                if i == 3 { 0.9 } else { 0.5 },
            ))
            .line_width(if i == 3 { 1.0 } else { 0.7 })
            .begin_path()
            .move_to(pad_l, y)
            .line_to(w - pad_r, y)
            .stroke();
    }

    let n = bands.len();
    let slot_w = plot_w / n as f32;
    let bar_w = (slot_w * 0.72).clamp(2.5, 22.0);
    let radius = px((bar_w * 0.28).min(3.5));

    for i in 0..n {
        let t = i as f32 / (n - 1).max(1) as f32;
        let r = (low_col[0] as f32 + (high_col[0] as f32 - low_col[0] as f32) * t).round() as u8;
        let g = (low_col[1] as f32 + (high_col[1] as f32 - low_col[1] as f32) * t).round() as u8;
        let b = (low_col[2] as f32 + (high_col[2] as f32 - low_col[2] as f32) * t).round() as u8;

        let cx = pad_l + (i as f32 + 0.5) * slot_w;
        let x0 = cx - bar_w * 0.5;
        let mag = bands[i].clamp(0.0, 1.0);
        let bh = (mag * plot_h).max(if mag > 0.01 { 2.0 } else { 0.0 });
        if bh >= 1.5 {
            if mag > 0.08 {
                p = p
                    .fill_style(rgba_c(r, g, b, if is_dark { 0.20 } else { 0.13 }))
                    .begin_path()
                    .round_rect(
                        rect_bounds(
                            x0 - 1.4,
                            (base_y - bh - 1.2).max(pad_t),
                            bar_w + 2.8,
                            bh + 1.2,
                        ),
                        px((bar_w * 0.34).min(4.5)),
                    )
                    .fill();
            }
            p = p
                .fill_style(rgba_c(r, g, b, 0.86))
                .begin_path()
                .round_rect(rect_bounds(x0, base_y - bh, bar_w, bh), radius)
                .fill();
            if bh >= 4.0 {
                p = p
                    .fill_style(rgb_c(r, g, b))
                    .fill_rect(x0, base_y - bh, bar_w, 2.0);
            }
        }
        let pk = peaks[i].clamp(0.0, 1.0);
        if pk > 0.025 {
            let py = (base_y - pk * plot_h).clamp(pad_t, base_y - 2.0);
            p = p
                .fill_style(rgba_c(r, g, b, 0.24))
                .fill_rect(x0 - 0.8, py - 0.8, bar_w + 1.6, 3.6)
                .fill_style(rgba_c(peak_col[0], peak_col[1], peak_col[2], 0.88))
                .fill_rect(x0, py, bar_w, 2.0);
        }
    }

    let ticks = [
        (60.0_f32, "60 Hz"),
        (160.0, "160 Hz"),
        (400.0, "400 Hz"),
        (1000.0, "1 kHz"),
        (2500.0, "2.5 kHz"),
        (6000.0, "6 kHz"),
    ];
    let log_span = (7600.0_f32 / 60.0_f32).ln();
    for &(hz, label) in &ticks {
        let frac = ((hz / 60.0).ln() / log_span).clamp(0.0, 1.0);
        let tx = pad_l + frac * plot_w;
        p = p
            .font("500 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .text_align(if frac < 0.08 {
                CanvasTextAlign::Left
            } else if frac > 0.92 {
                CanvasTextAlign::Right
            } else {
                CanvasTextAlign::Center
            })
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(label, tx, base_y + axis_h * 0.55);
    }

    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_use_scientific_pitch_notation() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(61), "C#4");
        assert_eq!(note_name(74), "D5");
    }
}
