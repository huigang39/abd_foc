use rtstudio_ui::canvas_plot::{rect_bounds, rgb_c, rgba_c};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::Painter,
    geometry::px,
};

pub const MIDI_PIANO_KEY_W: f32 = 46.0;
pub const MIDI_RULER_H: f32 = 22.0;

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
    min_pitch: u8,
    max_pitch: u8,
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
    let note_active = if is_dark {
        [196, 236, 106]
    } else {
        [132, 184, 24]
    };
    let head_col = if is_dark {
        [255, 107, 112]
    } else {
        [212, 58, 74]
    };

    let lo_p = min_pitch.saturating_sub(2).max(21);
    let hi_p = (max_pitch + 2).min(108).max(lo_p + 12);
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
        if pitch % 12 == 0 {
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
        if pitch % 12 == 0 && row_h >= 6.5 {
            let oct = (i32::from(pitch) / 12) - 1;
            let lbl_c = if sounding { [19, 22, 12] } else { [46, 52, 62] };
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
                .fill_text(&format!("{tick_s:.1}s"), tx + 3.0, grid_y * 0.5);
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

    for &(pitch, ns, nd, vel) in notes {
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
        let alpha = (0.52 + 0.48 * (f32::from(vel) / 127.0)).clamp(0.45, 1.0);
        let col = if active_now { note_active } else { note_fill };
        p = p
            .fill_style(rgba_c(
                col[0],
                col[1],
                col[2],
                if active_now { 1.0 } else { alpha },
            ))
            .begin_path()
            .round_rect(rect_bounds(x0, ny, nw, nh), px((nh * 0.28).min(3.5)))
            .fill();
        let name = note_name(pitch);
        let size = ((nw - 2.) / (name.len() as f32 * 0.62))
            .min(nh)
            .min(12.)
            .floor();
        if size >= 7. {
            let ink = if is_dark || active_now || alpha < 0.69 {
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

    if cursor_s >= start_s && cursor_s <= end_s {
        let cx = grid_x + (((cursor_s - start_s) / span_s) as f32) * grid_w;
        p = p
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(1.6)
            .begin_path()
            .move_to(cx, 0.0)
            .line_to(cx, h)
            .stroke()
            .fill_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .begin_path()
            .move_to(cx - 4.5, 0.0)
            .line_to(cx + 4.5, 0.0)
            .line_to(cx, 7.0)
            .close_path()
            .fill();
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
