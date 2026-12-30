use super::canvas::{MIDI_PIANO_KEY_W, MIDI_RULER_H, piano_roll_pitch_bounds};
use super::local::LocalMidi;
use super::*;
use crate::ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    theme::{dark, pal},
    widgets::{
        BtnTone, action_btn, action_btn_fixed, action_btn_flex, choice_bar_reactive, compact_btn,
        compact_btn_stateful, estimate_action_btn_width, make_synced_slider, section_card,
        status_badge,
    },
};
use nsh_base::button;
use nsh_core::{
    WheelEvent,
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::{ClaimRequest, Painter, ResponderEvent, TouchClaim, canvas},
};
use rt_shared::sound::{BAND_MAX_BARS, BandPreset, BandRole, DrumKind, VocalVowel};

const BAND_MIN_VIEW_BEATS: f64 = 2.0;
const DRUM_LANE_W: f32 = 76.0;
const DRUM_LANES: [(DrumKind, &str); 8] = [
    (DrumKind::Kick, "底鼓 Kick"),
    (DrumKind::Snare, "军鼓 Snare"),
    (DrumKind::Clap, "拍手 Clap"),
    (DrumKind::ClosedHat, "闭镲 CHat"),
    (DrumKind::OpenHat, "开镲 OHat"),
    (DrumKind::LowTom, "低通 LTom"),
    (DrumKind::HighTom, "高通 HTom"),
    (DrumKind::Rimshot, "边击 Rim"),
];

#[derive(Clone, PartialEq)]
pub(super) struct BandTrackView {
    pub role: BandRole,
    pub label: String,
    pub preset: String,
    pub preset_label: String,
    pub mute: bool,
    pub solo: bool,
    pub audible: bool,
    pub octave_shift: i8,
    pub motor_target: Option<u8>,
    pub min_pitch: u8,
    pub max_pitch: u8,
    pub event_count: usize,
    pub notes: Rc<Vec<(u8, f64, f64, u8, VocalVowel)>>,
    pub drum_hits: Rc<Vec<(u8, f64, u8)>>,
}

#[derive(Clone, PartialEq)]
pub(super) struct EnsembleMemberView {
    pub id: u8,
    pub label: String,
    pub badge: String,
    pub transport: String,
    pub track_mask: u8,
    pub amplitude_a: f64,
    pub latency_offset_ms: f64,
    pub enabled: bool,
    pub connected: bool,
    pub drive_enabled: bool,
    pub status: String,
}

#[derive(Clone, PartialEq)]
pub(super) struct EnsembleCandidateView {
    pub label: String,
    pub detail: String,
    pub badge: String,
    pub raw: Value,
}

#[derive(Clone, PartialEq)]
pub(super) struct BandViewMeta {
    pub active: bool,
    pub name: String,
    pub beats_per_bar: u8,
    pub bars: u16,
    pub total_beats: f64,
    pub loop_enabled: bool,
    pub active_track: BandRole,
    pub active_vowel: VocalVowel,
    pub tracks: Vec<BandTrackView>,
    pub vocal_clip_loaded: bool,
    pub vocal_clip_name: String,
    pub vocal_clip_dur_s: f64,
    pub vocal_clip_offset_s: f64,
    pub vocal_clip_gain_pct: f64,
    pub vocal_clip_peaks: Rc<Vec<u8>>,
    pub ensemble_connected: bool,
    pub ensemble_error: Option<String>,
    pub ensemble_members: Vec<EnsembleMemberView>,
    pub ensemble_discovered: Vec<EnsembleCandidateView>,
}

impl BandViewMeta {
    pub(super) fn from_json(b: &Value) -> Self {
        let mut tracks = Vec::with_capacity(5);
        if let Some(arr) = b["tracks"].as_array() {
            for item in arr {
                let Some(role) = item["role"].as_str().and_then(BandRole::parse) else {
                    continue;
                };
                let notes: Vec<(u8, f64, f64, u8, VocalVowel)> = item["notes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| {
                        let a = v.as_array()?;
                        Some((
                            a.first()?.as_u64()? as u8,
                            a.get(1)?.as_f64()?,
                            a.get(2)?.as_f64()?,
                            a.get(3).and_then(Value::as_u64).unwrap_or(104) as u8,
                            a.get(4)
                                .and_then(Value::as_str)
                                .and_then(VocalVowel::parse)
                                .unwrap_or(VocalVowel::A),
                        ))
                    })
                    .collect();
                let drum_hits: Vec<(u8, f64, u8)> = item["drumHits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| {
                        let a = v.as_array()?;
                        Some((
                            a.first()?.as_u64()? as u8,
                            a.get(1)?.as_f64()?,
                            a.get(2).and_then(Value::as_u64).unwrap_or(114) as u8,
                        ))
                    })
                    .collect();
                let (def_lo, def_hi) = role.default_pitch_range();
                tracks.push(BandTrackView {
                    role,
                    label: item["label"].as_str().unwrap_or(role.label()).to_owned(),
                    preset: item["preset"]
                        .as_str()
                        .unwrap_or(BandPreset::default_for(role).as_str())
                        .to_owned(),
                    preset_label: item["presetLabel"]
                        .as_str()
                        .unwrap_or(BandPreset::default_for(role).label())
                        .to_owned(),
                    mute: item["mute"] == true,
                    solo: item["solo"] == true,
                    audible: item["audible"].as_bool().unwrap_or(true),
                    octave_shift: item["octaveShift"].as_i64().unwrap_or(0) as i8,
                    motor_target: item["motorTarget"].as_u64().map(|v| v as u8),
                    min_pitch: item["minPitch"].as_u64().unwrap_or(u64::from(def_lo)) as u8,
                    max_pitch: item["maxPitch"].as_u64().unwrap_or(u64::from(def_hi)) as u8,
                    event_count: item["eventCount"].as_u64().unwrap_or(0) as usize,
                    notes: Rc::new(notes),
                    drum_hits: Rc::new(drum_hits),
                });
            }
        }
        if tracks.is_empty() {
            for role in BandRole::ALL {
                let (lo, hi) = role.default_pitch_range();
                let preset = BandPreset::default_for(role);
                tracks.push(BandTrackView {
                    role,
                    label: role.label().to_owned(),
                    preset: preset.as_str().to_owned(),
                    preset_label: preset.label().to_owned(),
                    mute: false,
                    solo: false,
                    audible: true,
                    octave_shift: 0,
                    motor_target: None,
                    min_pitch: lo,
                    max_pitch: hi,
                    event_count: 0,
                    notes: Rc::new(Vec::new()),
                    drum_hits: Rc::new(Vec::new()),
                });
            }
        }
        let vc = &b["vocalClip"];
        let vc_peaks: Vec<u8> = vc["waveform"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_u64().map(|x| x.min(255) as u8))
            .collect();
        let bars = b["bars"]
            .as_u64()
            .unwrap_or(4)
            .clamp(1, u64::from(BAND_MAX_BARS)) as u16;
        let bpb = b["beatsPerBar"].as_u64().unwrap_or(4).clamp(1, 8) as u8;
        let total_beats = b["totalBeats"]
            .as_f64()
            .unwrap_or(f64::from(bars) * f64::from(bpb))
            .max(4.0);
        let ens = &b["ensemble"];
        let ensemble_members: Vec<EnsembleMemberView> = ens["members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                Some(EnsembleMemberView {
                    id: m["id"].as_u64()? as u8,
                    label: m["label"].as_str().unwrap_or("电机").to_owned(),
                    badge: m["badge"].as_str().unwrap_or("").to_owned(),
                    transport: m["transport"].as_str().unwrap_or("ethernet").to_owned(),
                    track_mask: m["trackMask"].as_u64().unwrap_or(0x1F) as u8,
                    amplitude_a: m["amplitudeA"].as_f64().unwrap_or(0.45),
                    latency_offset_ms: m["latencyOffsetMs"].as_f64().unwrap_or(0.0),
                    enabled: m["enabled"].as_bool().unwrap_or(true),
                    connected: m["connected"] == true,
                    drive_enabled: m["driveEnabled"] == true,
                    status: m["status"].as_str().unwrap_or("").to_owned(),
                })
            })
            .collect();
        let ensemble_discovered: Vec<EnsembleCandidateView> = ens["discovered"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| EnsembleCandidateView {
                label: c["label"].as_str().unwrap_or("候选电机").to_owned(),
                detail: c["detail"].as_str().unwrap_or("").to_owned(),
                badge: c["badge"].as_str().unwrap_or("").to_owned(),
                raw: c.clone(),
            })
            .collect();
        Self {
            active: b["active"] == true,
            name: b["name"].as_str().unwrap_or("经典摇滚乐队").to_owned(),
            beats_per_bar: bpb,
            bars,
            total_beats,
            loop_enabled: b["loop"].as_bool().unwrap_or(true),
            active_track: b["activeTrack"]
                .as_str()
                .and_then(BandRole::parse)
                .unwrap_or(BandRole::Drums),
            active_vowel: b["activeVowel"]
                .as_str()
                .and_then(VocalVowel::parse)
                .unwrap_or(VocalVowel::A),
            tracks,
            vocal_clip_loaded: vc["loaded"] == true,
            vocal_clip_name: vc["name"].as_str().unwrap_or("").to_owned(),
            vocal_clip_dur_s: vc["durationS"].as_f64().unwrap_or(0.0),
            vocal_clip_offset_s: vc["offsetS"].as_f64().unwrap_or(0.0),
            vocal_clip_gain_pct: vc["gainPct"].as_f64().unwrap_or(100.0),
            vocal_clip_peaks: Rc::new(vc_peaks),
            ensemble_connected: ens["connected"] == true,
            ensemble_error: ens["error"].as_str().map(str::to_owned),
            ensemble_members,
            ensemble_discovered,
        }
    }

    pub(super) fn track(&self, role: BandRole) -> &BandTrackView {
        self.tracks
            .iter()
            .find(|t| t.role == role)
            .unwrap_or(&self.tracks[0])
    }
}

pub(super) fn role_accent_rgb(role: BandRole, is_dark: bool) -> [u8; 3] {
    match (role, is_dark) {
        (BandRole::Drums, true) => [246, 178, 62],
        (BandRole::Drums, false) => [212, 128, 18],
        (BandRole::Bass, true) => [66, 214, 158],
        (BandRole::Bass, false) => [16, 154, 108],
        (BandRole::Guitar, true) => [248, 118, 124],
        (BandRole::Guitar, false) => [214, 58, 70],
        (BandRole::Keys, true) => [108, 168, 255],
        (BandRole::Keys, false) => [48, 106, 218],
        (BandRole::Vocal, true) => [196, 134, 255],
        (BandRole::Vocal, false) => [140, 68, 214],
    }
}

fn note_name(pitch: u8) -> String {
    let name = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][usize::from(pitch % 12)];
    format!("{name}{}", i16::from(pitch / 12) - 1)
}

pub(super) fn audition_band_note(
    ctx: &StudioCtx,
    local: &LocalMidi,
    is_conn: bool,
    role: BandRole,
    pitch: u8,
    vowel: VocalVowel,
) {
    if is_conn {
        let orch = ctx.orch.clone();
        let role_s = role.as_str().to_owned();
        let vowel_s = vowel.as_str().to_owned();
        ctx.spawn_task(async move {
            let o1 = orch.clone();
            let r1 = role_s.clone();
            let v1 = vowel_s.clone();
            let _ = nsh_core::element::blocking(move || {
                o1.call(
                    "rtlink",
                    "band.live_note",
                    json!({"role": r1, "pitch": pitch, "on": true, "velocity": 108, "vowel": v1}),
                )
            })
            .await;
            nsh_core::element::timer(std::time::Duration::from_millis(160)).await;
            let _ = nsh_core::element::blocking(move || {
                orch.call(
                    "rtlink",
                    "band.live_note",
                    json!({"role": role_s, "pitch": pitch, "on": false, "velocity": 108, "vowel": vowel_s}),
                )
            })
            .await;
        });
    } else {
        local.band_live_note(ctx, role, pitch, true, 108, vowel);
        let l = local.clone();
        let c = ctx.clone();
        ctx.spawn_task(async move {
            nsh_core::element::timer(std::time::Duration::from_millis(160)).await;
            l.band_live_note(&c, role, pitch, false, 108, vowel);
        });
    }
}

pub(super) fn audition_band_drum(
    ctx: &StudioCtx,
    local: &LocalMidi,
    is_conn: bool,
    kind: DrumKind,
) {
    if is_conn {
        let orch = ctx.orch.clone();
        let code = kind.code();
        ctx.spawn_task(async move {
            let _ = nsh_core::element::blocking(move || {
                orch.call(
                    "rtlink",
                    "band.live_drum",
                    json!({"kind": code, "velocity": 116}),
                )
            })
            .await;
        });
    } else {
        local.band_live_drum(ctx, kind, 116);
    }
}

fn commit_band_notes(ctx: &StudioCtx, role: BandRole, notes: &[(u8, f64, f64, u8, VocalVowel)]) {
    let arr: Vec<Value> = notes
        .iter()
        .map(|&(p, s, d, v, vw)| {
            json!([
                p,
                (s * 1000.0).round() / 1000.0,
                (d * 1000.0).round() / 1000.0,
                v,
                vw.as_str()
            ])
        })
        .collect();
    ctx.call_rtlink(
        "band.set_notes",
        json!({"role": role.as_str(), "notes": arr}),
        None,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum BandNoteDrag {
    Move {
        idx: usize,
        start_view: f64,
        span: f64,
        grab_db: f64,
        last_pitch: u8,
    },
    ResizeEnd {
        idx: usize,
        start_view: f64,
        span: f64,
        fixed_start: f64,
    },
    Scrub {
        start_view: f64,
        span: f64,
    },
}

fn clamp_band_view(start: f64, span: f64, total_beats: f64) -> (f64, f64) {
    let max_span = total_beats.max(4.0);
    let min_span = BAND_MIN_VIEW_BEATS.min(max_span);
    let eff_span = if span.is_finite() {
        span.clamp(min_span, max_span)
    } else {
        max_span.min(16.0)
    };
    let max_start = (max_span - eff_span).max(0.0);
    let eff_start = if start.is_finite() {
        start.clamp(0.0, max_start)
    } else {
        0.0
    };
    (eff_start, eff_span)
}

fn zoom_band_view_at(
    start: f64,
    span: f64,
    total_beats: f64,
    anchor_frac: f64,
    factor: f64,
) -> (f64, f64) {
    let (vs, vsp) = clamp_band_view(start, span, total_beats);
    let frac = anchor_frac.clamp(0.0, 1.0);
    let anchor_beat = vs + frac * vsp;
    let max_span = total_beats.max(4.0);
    let min_span = BAND_MIN_VIEW_BEATS.min(max_span);
    let next_span = (vsp * factor).clamp(min_span, max_span);
    let next_start = (anchor_beat - frac * next_span).clamp(0.0, (max_span - next_span).max(0.0));
    (next_start, next_span)
}

fn pan_band_view(start: f64, span: f64, total_beats: f64, delta_beats: f64) -> (f64, f64) {
    let (vs, vsp) = clamp_band_view(start, span, total_beats);
    clamp_band_view(vs + delta_beats, vsp, total_beats)
}

fn bar_label_stride(px_per_bar: f32) -> usize {
    for stride in [1usize, 2, 4, 8, 16] {
        if px_per_bar * (stride as f32) >= 56.0 {
            return stride;
        }
    }
    32
}

fn beat_at_band_x(x: f32, width: f32, view_start: f64, view_span: f64, total_beats: f64) -> f64 {
    let grid_w = (width - MIDI_PIANO_KEY_W).max(40.0);
    let frac = f64::from(((x - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0));
    (view_start + frac * view_span).clamp(0.0, total_beats.max(4.0))
}

fn pitch_at_band_y(y: f32, height: f32, lo_p: u8, hi_p: u8) -> u8 {
    let grid_h = (height - MIDI_RULER_H).max(40.0);
    let pitch_count = usize::from(hi_p.saturating_sub(lo_p) + 1);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let row = ((y - MIDI_RULER_H) / row_h).floor() as isize;
    let clamped = row.clamp(0, (pitch_count.saturating_sub(1)) as isize) as u8;
    hi_p.saturating_sub(clamped)
}

#[allow(clippy::too_many_arguments)]
fn hit_test_band_note(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    notes: &[(u8, f64, f64, u8, VocalVowel)],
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
    let span = view_span.max(BAND_MIN_VIEW_BEATS);
    let end_b = view_start + span;
    for (idx, &(pitch, sb, db, _, _)) in notes.iter().enumerate().rev() {
        if pitch < lo_p || pitch > hi_p || sb + db < view_start || sb > end_b {
            continue;
        }
        let x0 =
            (MIDI_PIANO_KEY_W + (((sb - view_start) / span) as f32) * grid_w).max(MIDI_PIANO_KEY_W);
        let x1 = (MIDI_PIANO_KEY_W + (((sb + db - view_start) / span) as f32) * grid_w).min(width);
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

#[allow(clippy::too_many_arguments)]
fn paint_drum_sequencer_canvas(
    width: f32,
    height: f32,
    drum_hits: &[(u8, f64, u8)],
    bars: u16,
    beats_per_bar: u8,
    bar_offset: usize,
    visible_bars: usize,
    cursor_beat: f64,
    playing: bool,
    is_dark: bool,
) -> Painter {
    let w = width.max(240.0);
    let h = height.max(160.0);
    let bg = if is_dark {
        [19, 22, 28]
    } else {
        [248, 249, 251]
    };
    let header_bg = if is_dark {
        [27, 31, 39]
    } else {
        [240, 242, 246]
    };
    let border = if is_dark {
        [46, 51, 60]
    } else {
        [220, 224, 230]
    };
    let beat_alt = if is_dark {
        [24, 28, 35]
    } else {
        [241, 243, 247]
    };
    let cell_off = if is_dark {
        [31, 36, 45]
    } else {
        [232, 236, 242]
    };
    let cell_alt = if is_dark {
        [37, 43, 54]
    } else {
        [224, 229, 237]
    };
    let text_pri = if is_dark {
        [218, 224, 234]
    } else {
        [38, 42, 50]
    };
    let text_mut = if is_dark {
        [138, 145, 158]
    } else {
        [104, 110, 122]
    };
    let accent = role_accent_rgb(BandRole::Drums, is_dark);
    let head_col = if is_dark {
        [255, 108, 114]
    } else {
        [214, 58, 74]
    };

    let steps_per_bar = usize::from(beats_per_bar.max(1)) * 4;
    let vis_bars = visible_bars.min(usize::from(bars.max(1))).max(1);
    let start_step = bar_offset * steps_per_bar;
    let vis_steps = vis_bars * steps_per_bar;

    let grid_x = DRUM_LANE_W;
    let grid_y = MIDI_RULER_H;
    let grid_w = (w - grid_x).max(60.0);
    let grid_h = (h - grid_y).max(80.0);
    let row_h = grid_h / (DRUM_LANES.len() as f32);
    let cell_w = grid_w / (vis_steps as f32);

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill()
        .fill_style(rgb_c(header_bg[0], header_bg[1], header_bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, grid_y))
        .fill()
        .begin_path()
        .rect(rect_bounds(0.0, grid_y, grid_x, grid_h))
        .fill();

    for local_step in 0..vis_steps {
        let abs_step = start_step + local_step;
        let beat_in_bar = (abs_step / 4) % usize::from(beats_per_bar.max(1));
        let cx = grid_x + (local_step as f32) * cell_w;
        if beat_in_bar % 2 == 1 {
            p = p
                .fill_style(rgb_c(beat_alt[0], beat_alt[1], beat_alt[2]))
                .begin_path()
                .rect(rect_bounds(cx, grid_y, cell_w, grid_h))
                .fill();
        }
        if abs_step % 4 == 0 {
            let bar_num = abs_step / steps_per_bar + 1;
            let beat_num = beat_in_bar + 1;
            let lbl = if beat_num == 1 {
                format!("第{bar_num}小节")
            } else {
                format!("{bar_num}.{beat_num}")
            };
            p = p
                .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(
                    if beat_num == 1 {
                        text_pri[0]
                    } else {
                        text_mut[0]
                    },
                    if beat_num == 1 {
                        text_pri[1]
                    } else {
                        text_mut[1]
                    },
                    if beat_num == 1 {
                        text_pri[2]
                    } else {
                        text_mut[2]
                    },
                ))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&lbl, cx + 3.0, grid_y * 0.5);
        }
    }

    let play_step = if playing {
        Some((cursor_beat * 4.0).floor() as isize)
    } else {
        None
    };

    for (lane_idx, &(kind, label)) in DRUM_LANES.iter().enumerate() {
        let ry = grid_y + (lane_idx as f32) * row_h;
        p = p
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(0.0, ry)
            .line_to(w, ry)
            .stroke()
            .font(&pal::canvas_font_ui(600, 10.5))
            .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(label, 8.0, ry + row_h * 0.5);

        let code = kind.code();
        for local_step in 0..vis_steps {
            let abs_step = start_step + local_step;
            let step_beat = abs_step as f64 * 0.25;
            let hit = drum_hits
                .iter()
                .find(|&&(k, sb, _)| k == code && (sb - step_beat).abs() < 0.11);
            let cx = grid_x + (local_step as f32) * cell_w;
            let pad_x = (cell_w * 0.12).clamp(1.2, 3.0);
            let pad_y = (row_h * 0.14).clamp(2.0, 5.0);
            let rw = (cell_w - pad_x * 2.0).max(2.5);
            let rh = (row_h - pad_y * 2.0).max(4.0);
            let is_play_col = play_step == Some(abs_step as isize);

            if let Some(&(_, _, vel)) = hit {
                let alpha = (0.52 + 0.48 * (f32::from(vel) / 127.0)).clamp(0.45, 1.0);
                let fill = if is_play_col {
                    rgb_c(255, 224, 128)
                } else {
                    rgba_c(accent[0], accent[1], accent[2], alpha)
                };
                p = p
                    .fill_style(fill)
                    .begin_path()
                    .round_rect(rect_bounds(cx + pad_x, ry + pad_y, rw, rh), px(4.0))
                    .fill();
            } else {
                let base = if (abs_step / 4) % 2 == 0 {
                    cell_off
                } else {
                    cell_alt
                };
                let fill = if is_play_col {
                    rgba_c(accent[0], accent[1], accent[2], 0.20)
                } else {
                    rgb_c(base[0], base[1], base[2])
                };
                p = p
                    .fill_style(fill)
                    .begin_path()
                    .round_rect(rect_bounds(cx + pad_x, ry + pad_y, rw, rh), px(3.0))
                    .fill();
            }
        }
    }

    for local_step in 0..=vis_steps {
        let abs_step = start_step + local_step;
        if abs_step % 4 == 0 {
            let cx = grid_x + (local_step as f32) * cell_w;
            let is_bar = abs_step % steps_per_bar == 0;
            p = p
                .stroke_style(if is_bar {
                    rgba_c(accent[0], accent[1], accent[2], 0.45)
                } else {
                    rgb_c(border[0], border[1], border[2])
                })
                .line_width(if is_bar { 1.4 } else { 0.8 })
                .begin_path()
                .move_to(cx, 0.0)
                .line_to(cx, h)
                .stroke();
        }
    }

    let start_beat = start_step as f64 * 0.25;
    let vis_beats = vis_steps as f64 * 0.25;
    if cursor_beat >= start_beat && cursor_beat <= start_beat + vis_beats {
        let hx = grid_x + (((cursor_beat - start_beat) / vis_beats) as f32) * grid_w;
        p = p
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(2.0)
            .begin_path()
            .move_to(hx, 0.0)
            .line_to(hx, h)
            .stroke();
    }
    p
}

#[allow(clippy::too_many_arguments)]
fn paint_band_piano_roll_canvas(
    width: f32,
    height: f32,
    meta: &BandViewMeta,
    bpm: f64,
    active_notes: &[(u8, f64, f64, u8, VocalVowel)],
    cursor_beat: f64,
    view_start_beat: f64,
    view_span_beat: f64,
    playing: bool,
    selected_idx: Option<usize>,
    is_dark: bool,
) -> Painter {
    let w = width.max(240.0);
    let h = height.max(160.0);
    let bg = if is_dark {
        [19, 22, 28]
    } else {
        [248, 249, 251]
    };
    let black_lane = if is_dark {
        [15, 18, 23]
    } else {
        [238, 240, 245]
    };
    let ruler_bg = if is_dark {
        [27, 31, 39]
    } else {
        [240, 242, 246]
    };
    let border = if is_dark {
        [46, 51, 60]
    } else {
        [220, 224, 230]
    };
    let octave_line = if is_dark {
        [62, 68, 80]
    } else {
        [198, 204, 214]
    };
    let text_pri = if is_dark {
        [214, 220, 232]
    } else {
        [52, 58, 68]
    };
    let text_mut = if is_dark {
        [146, 152, 162]
    } else {
        [96, 101, 110]
    };
    let head_col = if is_dark {
        [255, 108, 114]
    } else {
        [214, 58, 74]
    };

    let tr = meta.track(meta.active_track);
    let (lo_p, hi_p) = piano_roll_pitch_bounds(tr.min_pitch, tr.max_pitch);
    let pitch_count = usize::from(hi_p.saturating_sub(lo_p) + 1);
    let grid_x = MIDI_PIANO_KEY_W;
    let grid_y = MIDI_RULER_H;
    let grid_w = (w - grid_x).max(60.0);
    let grid_h = (h - grid_y).max(60.0);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let total_beats = meta.total_beats.max(4.0);
    let (start_b, span_b) = clamp_band_view(view_start_beat, view_span_beat, total_beats);
    let end_b = start_b + span_b;
    let bpb_usize = usize::from(meta.beats_per_bar.max(1));
    let bpb = bpb_usize as f64;
    let accent = role_accent_rgb(meta.active_track, is_dark);

    let x_of_beat = |beat: f64| -> f32 { grid_x + (((beat - start_b) / span_b) as f32) * grid_w };

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill()
        .fill_style(rgb_c(ruler_bg[0], ruler_bg[1], ruler_bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, grid_y))
        .fill();

    for pitch in lo_p..=hi_p {
        let row = usize::from(hi_p - pitch);
        let ry = grid_y + (row as f32) * row_h;
        let pc = pitch % 12;
        let is_black = matches!(pc, 1 | 3 | 6 | 8 | 10);
        if is_black {
            p = p
                .fill_style(rgb_c(black_lane[0], black_lane[1], black_lane[2]))
                .begin_path()
                .rect(rect_bounds(grid_x, ry, grid_w, row_h))
                .fill();
        }
        let key_col = if is_black {
            if is_dark { [34, 38, 46] } else { [76, 82, 92] }
        } else if is_dark {
            [56, 62, 74]
        } else {
            [252, 253, 255]
        };
        p = p
            .fill_style(rgb_c(key_col[0], key_col[1], key_col[2]))
            .begin_path()
            .rect(rect_bounds(0.0, ry, grid_x - 1.0, (row_h - 0.5).max(1.0)))
            .fill();
        if pc == 0 || row_h >= 12.0 {
            let lbl_col = if is_black {
                [190, 196, 206]
            } else if is_dark {
                [214, 220, 232]
            } else {
                [56, 62, 74]
            };
            p = p
                .font("500 9px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(lbl_col[0], lbl_col[1], lbl_col[2]))
                .text_align(CanvasTextAlign::Right)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&note_name(pitch), grid_x - 5.0, ry + row_h * 0.5);
        }
        let line_c = if pc == 0 { octave_line } else { border };
        p = p
            .stroke_style(rgb_c(line_c[0], line_c[1], line_c[2]))
            .line_width(if pc == 0 { 1.0 } else { 0.5 })
            .begin_path()
            .move_to(grid_x, ry)
            .line_to(w, ry)
            .stroke();
    }

    let px_per_beat = grid_w / (span_b as f32);
    let px_per_bar = px_per_beat * (bpb as f32);
    let label_stride = bar_label_stride(px_per_bar);
    let total_beat_int = total_beats.ceil() as usize;
    let first_beat = (start_b.floor() as usize).min(total_beat_int);
    let last_beat = (end_b.ceil() as usize).min(total_beat_int);

    if px_per_beat >= 48.0 {
        let first_sub = (start_b * 4.0).floor() as usize;
        let last_sub = ((end_b * 4.0).ceil() as usize).min(total_beat_int * 4);
        for sub in first_sub..=last_sub {
            if sub % 4 == 0 {
                continue;
            }
            let sb = sub as f64 * 0.25;
            if sb < start_b - 1e-6 || sb > end_b + 1e-6 {
                continue;
            }
            let sx = x_of_beat(sb);
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.38))
                .line_width(0.5)
                .begin_path()
                .move_to(sx, grid_y)
                .line_to(sx, h)
                .stroke();
        }
    }

    for b in first_beat..=last_beat {
        let bf = b as f64;
        if bf < start_b - 1e-6 || bf > end_b + 1e-6 {
            continue;
        }
        let is_bar = b % bpb_usize == 0;
        let bar_idx = b / bpb_usize;
        if !is_bar && px_per_beat < 10.0 {
            continue;
        }
        if is_bar && px_per_bar < 8.0 && bar_idx % label_stride != 0 {
            continue;
        }
        let bx = x_of_beat(bf);
        p = p
            .stroke_style(if is_bar {
                rgb_c(octave_line[0], octave_line[1], octave_line[2])
            } else {
                rgba_c(border[0], border[1], border[2], 0.72)
            })
            .line_width(if is_bar { 1.15 } else { 0.6 })
            .begin_path()
            .move_to(bx, if is_bar { 0.0 } else { grid_y })
            .line_to(bx, h)
            .stroke();
        if is_bar && b < total_beat_int && bar_idx % label_stride == 0 && bx <= w - 20.0 {
            let bar_num = bar_idx + 1;
            p = p
                .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("第{bar_num}小节"), bx + 4.0, grid_y * 0.5);
        } else if !is_bar && b < total_beat_int && px_per_beat >= 36.0 && bx <= w - 16.0 {
            let bar_num = bar_idx + 1;
            let beat_num = (b % bpb_usize) + 1;
            p = p
                .font("500 9px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("{bar_num}.{beat_num}"), bx + 3.0, grid_y * 0.5);
        }
    }

    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, grid_y)
        .line_to(w, grid_y)
        .move_to(grid_x, 0.0)
        .line_to(grid_x, h)
        .stroke();

    for other in &meta.tracks {
        if other.role == meta.active_track || other.role == BandRole::Drums || !other.audible {
            continue;
        }
        let oc = role_accent_rgb(other.role, is_dark);
        for &(pitch, sb, db, _, _) in other.notes.iter() {
            if pitch < lo_p || pitch > hi_p || sb + db < start_b || sb > end_b {
                continue;
            }
            let x0 = x_of_beat(sb).max(grid_x);
            let x1 = x_of_beat(sb + db).min(w);
            let nw = (x1 - x0).max(2.5);
            let ny = grid_y + (usize::from(hi_p - pitch) as f32) * row_h + 1.0;
            let nh = (row_h - 2.0).max(2.0);
            p = p
                .fill_style(rgba_c(oc[0], oc[1], oc[2], 0.17))
                .begin_path()
                .round_rect(rect_bounds(x0, ny, nw, nh), px(2.5))
                .fill();
        }
    }

    if meta.active_track == BandRole::Vocal
        && meta.vocal_clip_loaded
        && !meta.vocal_clip_peaks.is_empty()
        && bpm > 1.0
    {
        let strip_h = (grid_h * 0.24).clamp(24.0, 56.0);
        let strip_y = h - strip_h - 4.0;
        let clip_start_b = meta.vocal_clip_offset_s * bpm / 60.0;
        let clip_dur_b = (meta.vocal_clip_dur_s * bpm / 60.0).max(0.05);
        let clip_end_b = clip_start_b + clip_dur_b;
        if clip_end_b > start_b && clip_start_b < end_b {
            let x_start = x_of_beat(clip_start_b);
            let x_end = x_of_beat(clip_end_b);
            let clip_w = (x_end - x_start).max(1.0);
            let vis_x0 = x_start.max(grid_x);
            let vis_x1 = x_end.min(w);
            if vis_x1 > vis_x0 {
                p = p
                    .fill_style(rgba_c(accent[0], accent[1], accent[2], 0.12))
                    .begin_path()
                    .round_rect(
                        rect_bounds(vis_x0, strip_y, vis_x1 - vis_x0, strip_h),
                        px(4.0),
                    )
                    .fill();
                let n = meta.vocal_clip_peaks.len();
                let step_x = clip_w / (n.max(1) as f32);
                let mid_y = strip_y + strip_h * 0.5;
                for (i, &pk) in meta.vocal_clip_peaks.iter().enumerate() {
                    let bx = x_start + (i as f32) * step_x;
                    if bx + step_x < grid_x || bx > w {
                        continue;
                    }
                    let bh = (f32::from(pk) / 255.0) * strip_h * 0.82;
                    p = p
                        .fill_style(rgba_c(accent[0], accent[1], accent[2], 0.55))
                        .begin_path()
                        .rect(rect_bounds(
                            bx.max(grid_x),
                            mid_y - bh * 0.5,
                            step_x.max(1.2),
                            bh.max(1.5),
                        ))
                        .fill();
                }
            }
        }
    }

    for (idx, &(pitch, sb, db, vel, vowel)) in active_notes.iter().enumerate() {
        if pitch < lo_p || pitch > hi_p || sb + db < start_b || sb > end_b {
            continue;
        }
        let nx = x_of_beat(sb).max(grid_x);
        let x1 = x_of_beat(sb + db).min(w);
        let nw = (x1 - nx).max(4.0);
        let ny = grid_y + (usize::from(hi_p - pitch) as f32) * row_h + 1.0;
        let nh = (row_h - 2.0).max(3.0);
        let active_now = playing && cursor_beat >= sb && cursor_beat < sb + db;
        let is_sel = selected_idx == Some(idx);
        let alpha = (0.58 + 0.42 * (f32::from(vel) / 127.0)).clamp(0.55, 1.0);
        let fill = if active_now {
            rgb_c(255, 232, 128)
        } else {
            rgba_c(accent[0], accent[1], accent[2], alpha)
        };
        p = p
            .fill_style(fill)
            .begin_path()
            .round_rect(rect_bounds(nx, ny, nw, nh), px(3.5))
            .fill();
        if is_sel {
            p = p
                .stroke_style(if is_dark {
                    rgb_c(255, 255, 255)
                } else {
                    rgb_c(22, 26, 36)
                })
                .line_width(1.6)
                .begin_path()
                .round_rect(rect_bounds(nx, ny, nw, nh), px(3.5))
                .stroke();
            if nw >= 10.0 {
                let hx = (nx + nw - 4.0).max(nx + 2.0);
                p = p
                    .fill_style(rgba_c(255, 255, 255, 0.85))
                    .begin_path()
                    .round_rect(rect_bounds(hx, ny + 2.0, 2.4, (nh - 4.0).max(2.0)), px(1.0))
                    .fill();
            }
        }
        if meta.active_track == BandRole::Vocal && nw >= 14.0 && nh >= 9.0 {
            let ink = if active_now || !is_dark {
                [24, 28, 36]
            } else {
                [248, 250, 255]
            };
            p = p
                .font("700 9px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(ink[0], ink[1], ink[2]))
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(vowel.as_str(), nx + nw * 0.5, ny + nh * 0.5);
        }
    }

    if cursor_beat >= start_b && cursor_beat <= end_b {
        let hx = x_of_beat(cursor_beat);
        p = p
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(1.8)
            .begin_path()
            .move_to(hx, 0.0)
            .line_to(hx, h)
            .stroke()
            .fill_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .begin_path()
            .move_to(hx - 4.5, 0.0)
            .line_to(hx + 4.5, 0.0)
            .line_to(hx, 7.0)
            .close_path()
            .fill();
    }
    p
}

#[allow(clippy::too_many_arguments)]
fn paint_band_overview_bar(
    width: f32,
    height: f32,
    meta: &BandViewMeta,
    active_notes: &[(u8, f64, f64, u8, VocalVowel)],
    cursor_beat: f64,
    view_start_beat: f64,
    view_span_beat: f64,
    is_dark: bool,
) -> Painter {
    let w = width.max(240.0);
    let h = height.max(16.0);
    let total = meta.total_beats.max(4.0);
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
    let thumb_c = if is_dark {
        [255, 255, 255]
    } else {
        [36, 44, 58]
    };
    let head_c = if is_dark {
        [255, 108, 114]
    } else {
        [214, 58, 74]
    };
    let accent = role_accent_rgb(meta.active_track, is_dark);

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
    let tr = meta.track(meta.active_track);
    let (lo_p, hi_p) = piano_roll_pitch_bounds(tr.min_pitch, tr.max_pitch);
    let p_lo = f32::from(lo_p);
    let p_span = f32::from(hi_p.saturating_sub(lo_p)).max(12.0);

    for other in &meta.tracks {
        if other.role == meta.active_track || other.role == BandRole::Drums || !other.audible {
            continue;
        }
        let oc = role_accent_rgb(other.role, is_dark);
        for &(pitch, sb, db, _, _) in other.notes.iter() {
            let x0 = track_x + ((sb / total).clamp(0.0, 1.0) as f32) * track_w;
            let x1 = track_x + (((sb + db) / total).clamp(0.0, 1.0) as f32) * track_w;
            let nw = (x1 - x0).max(1.2);
            let y_frac = 1.0 - ((f32::from(pitch) - p_lo) / p_span).clamp(0.0, 1.0);
            let ny = 3.0 + y_frac * (h - 7.5);
            p = p
                .fill_style(rgba_c(oc[0], oc[1], oc[2], 0.22))
                .begin_path()
                .rect(rect_bounds(x0, ny, nw, 1.5))
                .fill();
        }
    }

    for &(pitch, sb, db, _, _) in active_notes {
        let x0 = track_x + ((sb / total).clamp(0.0, 1.0) as f32) * track_w;
        let x1 = track_x + (((sb + db) / total).clamp(0.0, 1.0) as f32) * track_w;
        let nw = (x1 - x0).max(1.4);
        let y_frac = 1.0 - ((f32::from(pitch) - p_lo) / p_span).clamp(0.0, 1.0);
        let ny = 3.0 + y_frac * (h - 7.5);
        p = p
            .fill_style(rgba_c(accent[0], accent[1], accent[2], 0.72))
            .begin_path()
            .rect(rect_bounds(x0, ny, nw, 1.8))
            .fill();
    }

    let (vs, vsp) = clamp_band_view(view_start_beat, view_span_beat, total);
    let v0 = (vs / total).clamp(0.0, 1.0) as f32;
    let v_span = (vsp / total).clamp(0.0, 1.0) as f32;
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

    let hx = track_x + ((cursor_beat / total).clamp(0.0, 1.0) as f32) * track_w;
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
pub(super) fn render_workspace(
    ctx: &StudioCtx,
    local: &LocalMidi,
    meta: &BandViewMeta,
    is_conn: bool,
    recording: bool,
    band_canvas_size: Signal<(f32, f32)>,
    band_selected_note: Signal<Option<usize>>,
    band_bar_page: Signal<usize>,
    band_view_window: Signal<(f64, f64)>,
) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let full_sig = ctx.link_full;
    let local_pb = local.state;
    let bpm_live = computed(move || {
        fast_sig.get()["sound"]["band"]["bpm"]
            .as_f64()
            .or_else(|| full_sig.get()["sound"]["band"]["bpm"].as_f64())
            .unwrap_or(118.0)
            .clamp(40.0, 240.0)
    });
    let total_beats_pb = meta.total_beats;
    let playback_beat = computed(move || {
        if is_conn {
            let bf = &fast_sig.get()["sound"]["band"];
            (
                bf["positionBeat"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .clamp(0.0, total_beats_pb),
                bf["playing"] == true && bf["paused"] != true,
            )
        } else {
            let st = local_pb.get();
            let beat = (st.position_s * bpm_live.get() / 60.0).clamp(0.0, total_beats_pb);
            (beat, st.playing && !st.paused)
        }
    });

    let mut mixer_strip = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .w_full()
        .px_3()
        .py_2()
        .gap_2()
        .bg(pal::app_bg())
        .border_b_1()
        .border_color(pal::BORDER);

    for tr in &meta.tracks {
        let role = tr.role;
        let is_active = role == meta.active_track;
        let rgb = role_accent_rgb(role, dark());
        let accent_col = rgb_c(rgb[0], rgb[1], rgb[2]);
        let c_sel = ctx.clone();
        let c_m = ctx.clone();
        let c_s = ctx.clone();
        let mute_now = tr.mute;
        let solo_now = tr.solo;
        let count_lbl = if role == BandRole::Drums {
            format!("{} 步", tr.event_count)
        } else {
            format!("{} 音符", tr.event_count)
        };
        let card = view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(110.0))
            .p_2p5()
            .gap_1p5()
            .rounded(px(10.0))
            .cursor(Cursor::Pointer)
            .bg(if is_active {
                pal::brand_soft()
            } else {
                pal::card_bg()
            })
            .border_1()
            .border_color(if is_active {
                pal::brand_border()
            } else {
                pal::BORDER
            })
            .app_class("transition-colors duration-150 ease-out")
            .hover(move |h| {
                h.border_color(if is_active {
                    pal::brand_border()
                } else {
                    pal::BORDER_STRONG
                })
            })
            .on_press(move || {
                band_selected_note.set(None);
                c_sel.call_rtlink(
                    "band.set_params",
                    json!({"activeTrack": role.as_str()}),
                    None,
                );
            })
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .min_w(px(0.0))
                            .child(
                                view()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(accent_col),
                            )
                            .child(
                                text(tr.label.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if tr.audible {
                                        pal::TEXT_PRIMARY
                                    } else {
                                        pal::TEXT_MUTED
                                    }),
                            )
                            .when_some(tr.motor_target, |row, mid| {
                                row.child(
                                    view()
                                        .px_1()
                                        .rounded(px(4.0))
                                        .bg(if is_active {
                                            pal::card_bg()
                                        } else {
                                            pal::brand_soft()
                                        })
                                        .border_1()
                                        .border_color(pal::brand_border())
                                        .child(
                                            text(format!("M{mid}"))
                                                .text_size(px(9.0))
                                                .font_family(pal::FONT_MONO)
                                                .text_color(pal::brand_ink()),
                                        ),
                                )
                            }),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(compact_btn("M", mute_now, move || {
                                c_m.call_rtlink(
                                    "band.set_track",
                                    json!({"role": role.as_str(), "mute": !mute_now}),
                                    None,
                                );
                            }))
                            .child(compact_btn("S", solo_now, move || {
                                c_s.call_rtlink(
                                    "band.set_track",
                                    json!({"role": role.as_str(), "solo": !solo_now}),
                                    None,
                                );
                            })),
                    ),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        text(tr.preset_label.clone())
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        text(count_lbl)
                            .app_class("tabular-nums")
                            .whitespace_nowrap()
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    ),
            );
        mixer_strip = mixer_strip.child(card);
    }

    if meta.active_track == BandRole::Drums {
        let drum_hits = Rc::clone(&meta.track(BandRole::Drums).drum_hits);
        let bars = meta.bars;
        let bpb = meta.beats_per_bar;
        let vis_bars = usize::from(bars).min(2).max(1);
        let page_count = (usize::from(bars) + vis_bars - 1) / vis_bars;
        let cur_page = band_bar_page
            .get_untracked()
            .min(page_count.saturating_sub(1));
        if cur_page != band_bar_page.get_untracked() {
            band_bar_page.set(cur_page);
        }

        let mut groove_bar = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .w_full()
            .px_2p5()
            .py_1()
            .gap_1p5()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER);

        let mut pattern_row = view().flex().flex_row().items_center().gap_1();
        pattern_row = pattern_row.child(
            text("节奏型:")
                .text_size(px(11.0))
                .text_color(pal::TEXT_SECONDARY),
        );
        for &(id, lbl) in &[
            ("rock", "摇滚"),
            ("pop", "流行"),
            ("funk", "放克"),
            ("rnb", "R&B"),
            ("electronic", "电子"),
        ] {
            let cp = ctx.clone();
            pattern_row = pattern_row.child(compact_btn(lbl, false, move || {
                cp.call_rtlink("band.apply_drum_pattern", json!({"pattern": id}), None);
            }));
        }
        {
            let cp = ctx.clone();
            pattern_row = pattern_row.child(compact_icon_btn(
                "trash",
                "清空节奏型",
                false,
                move || {
                    cp.call_rtlink("band.apply_drum_pattern", json!({"pattern": "clear"}), None);
                },
            ));
        }
        groove_bar = groove_bar.child(pattern_row);

        if page_count > 1 {
            if page_count <= 4 {
                let mut page_row = view().flex().flex_row().items_center().gap_1();
                for pg in 0..page_count {
                    let b0 = pg * vis_bars + 1;
                    let b1 = ((pg + 1) * vis_bars).min(usize::from(bars));
                    let lbl = if b0 == b1 {
                        format!("第{b0}小节")
                    } else {
                        format!("第{b0}-{b1}小节")
                    };
                    page_row = page_row.child(dynamic(move || {
                        let active = band_bar_page.get() == pg;
                        compact_btn(&lbl, active, move || band_bar_page.set(pg))
                    }));
                }
                groove_bar = groove_bar.child(page_row);
            } else {
                let last_pg = page_count - 1;
                let page_nav = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(dynamic(move || {
                        let pg = band_bar_page.get();
                        compact_btn_stateful(None, "‹", None, false, pg == 0, move || {
                            band_bar_page.set(pg.saturating_sub(1));
                        })
                    }))
                    .child(dynamic(move || {
                        let pg = band_bar_page.get().min(last_pg);
                        let b0 = pg * vis_bars + 1;
                        let b1 = ((pg + 1) * vis_bars).min(usize::from(bars));
                        text(format!("第{b0}-{b1} / {bars}小节"))
                            .app_class("tabular-nums")
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_SECONDARY)
                            .into_element()
                    }))
                    .child(dynamic(move || {
                        let pg = band_bar_page.get();
                        compact_btn_stateful(None, "›", None, false, pg >= last_pg, move || {
                            band_bar_page.set((pg + 1).min(last_pg));
                        })
                    }));
                groove_bar = groove_bar.child(page_nav);
            }
        }

        let c_drum = ctx.clone();
        let l_drum = local.clone();
        let hits_paint = Rc::clone(&drum_hits);
        let drum_canvas = view()
            .flex_1()
            .w_full()
            .min_h(px(180.0))
            .cursor(Cursor::Pointer)
            .on_layout(
                move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    let nw = b.size.width.0.max(240.0);
                    let nh = b.size.height.0.max(160.0);
                    let (ow, oh) = band_canvas_size.get_untracked();
                    if (nw - ow).abs() >= 2.0 || (nh - oh).abs() >= 2.0 {
                        band_canvas_size.set((nw, nh));
                    }
                },
            )
            .on_wheel(move |e: &WheelEvent| {
                if page_count <= 1 {
                    return;
                }
                let (dx, dy) = e.delta.xy();
                let delta = if dx.abs() > dy.abs() { dx } else { dy };
                if delta.abs() < 0.05 {
                    return;
                }
                let cur = band_bar_page.get_untracked().min(page_count - 1);
                let next = if delta > 0.0 {
                    (cur + 1).min(page_count - 1)
                } else {
                    cur.saturating_sub(1)
                };
                if next != cur {
                    band_bar_page.set(next);
                }
            })
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
                req.claim();
            }))
            .keep_touches(true)
            .on_responder_grant(move |e: &ResponderEvent| {
                let (w, h) = band_canvas_size.get_untracked();
                let grid_w = (w - DRUM_LANE_W).max(60.0);
                let grid_h = (h - MIDI_RULER_H).max(80.0);
                let steps_per_bar = usize::from(bpb.max(1)) * 4;
                let pg = band_bar_page.get_untracked();
                let start_step = pg * vis_bars * steps_per_bar;
                let vis_steps = vis_bars * steps_per_bar;

                if e.location.y.0 < MIDI_RULER_H && e.location.x.0 >= DRUM_LANE_W {
                    let frac = f64::from(((e.location.x.0 - DRUM_LANE_W) / grid_w).clamp(0.0, 1.0));
                    let beat = (start_step as f64 + frac * vis_steps as f64) * 0.25;
                    let pos_s = beat * 60.0 / bpm_live.get_untracked();
                    if is_conn {
                        c_drum.call_rtlink("band.seek", json!({"positionS": pos_s}), None);
                    } else {
                        l_drum.seek(pos_s);
                    }
                    return;
                }
                if e.location.y.0 < MIDI_RULER_H {
                    return;
                }
                let lane_idx = (((e.location.y.0 - MIDI_RULER_H) / grid_h)
                    * DRUM_LANES.len() as f32)
                    .floor() as isize;
                let lane = lane_idx.clamp(0, (DRUM_LANES.len() - 1) as isize) as usize;
                let kind = DRUM_LANES[lane].0;
                if e.location.x.0 < DRUM_LANE_W {
                    audition_band_drum(&c_drum, &l_drum, is_conn, kind);
                    return;
                }
                let local_step =
                    (((e.location.x.0 - DRUM_LANE_W) / grid_w) * vis_steps as f32).floor() as isize;
                let step = start_step + local_step.clamp(0, (vis_steps - 1) as isize) as usize;
                audition_band_drum(&c_drum, &l_drum, is_conn, kind);
                c_drum.call_rtlink(
                    "band.toggle_drum_step",
                    json!({"kind": kind.code(), "step": step, "velocity": 114}),
                    None,
                );
            })
            .child(
                canvas(move || {
                    let (w, h) = band_canvas_size.get();
                    let (cur_beat, playing) = playback_beat.get();
                    let pg = band_bar_page.get();
                    paint_drum_sequencer_canvas(
                        w,
                        h,
                        &hits_paint,
                        bars,
                        bpb,
                        pg * vis_bars,
                        vis_bars,
                        cur_beat,
                        playing,
                        dark(),
                    )
                })
                .size_full(),
            );

        return view()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .child(mixer_strip)
            .child(groove_bar)
            .child(drum_canvas)
            .into_element();
    }

    let active_role = meta.active_track;
    let active_tr = meta.track(active_role).clone();
    let active_vowel = meta.active_vowel;
    let edit_band_notes = signal(None::<Vec<(u8, f64, f64, u8, VocalVowel)>>);
    let band_drag = signal(None::<BandNoteDrag>);
    let last_empty_click = Rc::new(std::cell::Cell::new(None::<(std::time::Instant, f32, f32)>));

    let mut sub_bar = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .w_full()
        .px_2p5()
        .py_1()
        .gap_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER);

    if active_role == BandRole::Vocal {
        let mut left_row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1p5();
        left_row = left_row.child(
            text("咬字:")
                .text_size(px(11.0))
                .text_color(pal::TEXT_SECONDARY),
        );
        for v in VocalVowel::ALL {
            let cv = ctx.clone();
            let lv = local.clone();
            let nv = Rc::clone(&active_tr.notes);
            left_row = left_row.child(compact_btn(v.label(), v == active_vowel, move || {
                cv.call_rtlink("band.set_params", json!({"activeVowel": v.as_str()}), None);
                if let Some(idx) = band_selected_note.get_untracked() {
                    let mut list = edit_band_notes
                        .get_untracked()
                        .unwrap_or_else(|| (*nv).clone());
                    if idx < list.len() {
                        let pitch = list[idx].0;
                        list[idx].4 = v;
                        edit_band_notes.set(None);
                        audition_band_note(&cv, &lv, is_conn, BandRole::Vocal, pitch, v);
                        commit_band_notes(&cv, BandRole::Vocal, &list);
                    }
                }
            }));
        }
        let apply_ui_phrasing = {
            let cp = ctx.clone();
            let np = Rc::clone(&active_tr.notes);
            move |style: &'static str, msg: &'static str| {
                let raw = edit_band_notes
                    .get_untracked()
                    .unwrap_or_else(|| (*np).clone());
                if raw.is_empty() {
                    cp.push_toast("info", "人声轨为空", "请先双击画布添加音符或导入 MIDI");
                    return;
                }
                let mut notes: Vec<rt_shared::sound::BandNote> = raw
                    .iter()
                    .map(|&(pitch, start_beat, duration_beat, velocity, vowel)| {
                        rt_shared::sound::BandNote {
                            pitch,
                            start_beat,
                            duration_beat,
                            velocity,
                            vowel,
                        }
                    })
                    .collect();
                notes.sort_by(|a, b| {
                    a.start_beat
                        .total_cmp(&b.start_beat)
                        .then_with(|| a.pitch.cmp(&b.pitch))
                });
                rt_shared::sound::phrase_vocal_notes(&mut notes, style);
                let out: Vec<(u8, f64, f64, u8, VocalVowel)> = notes
                    .into_iter()
                    .map(|n| (n.pitch, n.start_beat, n.duration_beat, n.velocity, n.vowel))
                    .collect();
                edit_band_notes.set(None);
                commit_band_notes(&cp, BandRole::Vocal, &out);
                cp.push_toast("success", "已完成人声咬字编配", msg);
            }
        };
        let phr_lyric = apply_ui_phrasing.clone();
        left_row = left_row.child(compact_btn("智能咬字", false, move || {
            phr_lyric("lyric", "已按乐句呼吸与音程自动分配辅音与元音咬字");
        }));
        let phr_la = apply_ui_phrasing;
        left_row = left_row.child(compact_btn("啦啦哼唱", false, move || {
            phr_la("la", "已切换为自然啦啦哼唱咬字");
        }));
        let c_vrec = ctx.clone();
        let vrec_w = estimate_action_btn_width(&["跟唱录音", "停止保存人声"], true, false);
        left_row = left_row.child(action_btn_fixed(
            vrec_w,
            if recording {
                "停止保存人声"
            } else {
                "跟唱录音"
            },
            Some("mic"),
            if recording {
                BtnTone::Danger
            } else {
                BtnTone::Outline
            },
            false,
            move || {
                if recording {
                    c_vrec.call_rtlink(
                        "band.vocal_record_stop",
                        json!({"save": true, "offsetS": 0.0}),
                        Some("已录制并合成到乐队人声轨"),
                    );
                } else {
                    c_vrec.call_rtlink("band.vocal_record_start", json!({}), None);
                }
            },
        ));
        let c_vload = ctx.clone();
        left_row = left_row.child(action_btn(
            "导入人声...",
            Some("folder"),
            BtnTone::Outline,
            false,
            move || {
                c_vload.execute_action(
                    &json!({
                        "action": "pick_path",
                        "kind": "file",
                        "title": "选择人声音频 (WAV / MP3 / FLAC / OGG)",
                        "extensions": ["wav", "mp3", "flac", "ogg"],
                        "then": {
                            "action": "invoke",
                            "service": "rtlink",
                            "method": "band.vocal_load",
                            "params": { "path": "$picked", "offsetS": 0.0, "gain": 1.0 }
                        }
                    }),
                    Value::Null,
                    None,
                );
            },
        ));
        if meta.vocal_clip_loaded {
            let c_vclr = ctx.clone();
            left_row = left_row
                .child(status_badge(
                    &format!("{} ({:.1}s)", meta.vocal_clip_name, meta.vocal_clip_dur_s),
                    "info",
                ))
                .child(compact_btn("清除人声", false, move || {
                    c_vclr.call_rtlink("band.vocal_clear", json!({}), None);
                }));
        }
        sub_bar = sub_bar.child(left_row);
    } else {
        sub_bar = sub_bar.child(view());
    }

    let c_del = ctx.clone();
    let notes_del = Rc::clone(&active_tr.notes);
    let c_clear = ctx.clone();
    sub_bar = sub_bar.child(
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(dynamic(move || {
                let selected = band_selected_note.get();
                let cd = c_del.clone();
                let nd = Rc::clone(&notes_del);
                compact_btn_stateful(
                    None,
                    "删音符",
                    None,
                    false,
                    selected.is_none(),
                    move || {
                        let Some(idx) = selected else {
                            return;
                        };
                        let mut list = edit_band_notes
                            .get_untracked()
                            .unwrap_or_else(|| (*nd).clone());
                        if idx < list.len() {
                            list.remove(idx);
                            band_selected_note.set(None);
                            edit_band_notes.set(None);
                            commit_band_notes(&cd, active_role, &list);
                        }
                    },
                )
            }))
            .child(compact_icon_btn(
                "trash",
                "清空当前轨",
                false,
                move || {
                    band_selected_note.set(None);
                    edit_band_notes.set(None);
                    commit_band_notes(&c_clear, active_role, &[]);
                },
            )),
    );

    let meta_paint = meta.clone();
    let meta_overview = meta.clone();
    let notes_paint = Rc::clone(&active_tr.notes);
    let notes_overview = Rc::clone(&active_tr.notes);
    let notes_grant = Rc::clone(&active_tr.notes);
    let (lo_p, hi_p) = piano_roll_pitch_bounds(active_tr.min_pitch, active_tr.max_pitch);
    let total_beats = meta.total_beats.max(4.0);
    let default_span_beats = (f64::from(meta.beats_per_bar.max(1)) * 4.0)
        .min(total_beats)
        .max(4.0);
    let c_grant = ctx.clone();
    let l_grant = local.clone();
    let c_move = ctx.clone();
    let l_move = local.clone();
    let c_rel = ctx.clone();
    let last_click = Rc::clone(&last_empty_click);
    let overview_drag = signal(None::<(f64, f64)>);
    let last_overview_click = Rc::new(std::cell::Cell::new(None::<(std::time::Instant, f32)>));

    let follow_sync = Rc::new(std::cell::Cell::new((false, 0.0_f64, -1.0_f64, -1.0_f64)));
    let displayed = computed(move || {
        let (cur_beat, playing) = playback_beat.get();
        if let Some(drag) = band_drag.get_untracked() {
            let (start, span) = match drag {
                BandNoteDrag::Move {
                    start_view, span, ..
                }
                | BandNoteDrag::ResizeEnd {
                    start_view, span, ..
                }
                | BandNoteDrag::Scrub { start_view, span } => (start_view, span),
            };
            return (start, span, cur_beat, playing);
        }
        let (raw_start, raw_span) = band_view_window.get();
        let (clamped_start, span) = clamp_band_view(raw_start, raw_span, total_beats);
        let max_start = (total_beats - span).max(0.0);
        let (was_playing, last_start, prev_raw_start, prev_raw_span) = follow_sync.get();
        let manual_changed =
            (raw_start - prev_raw_start).abs() > 1e-6 || (raw_span - prev_raw_span).abs() > 1e-6;
        let start = if playing {
            let base = if !was_playing || manual_changed {
                clamped_start
            } else {
                last_start.clamp(0.0, max_start)
            };
            let right_edge = base + span * 0.85;
            let s = if cur_beat > right_edge {
                (cur_beat - span * 0.85).clamp(0.0, max_start)
            } else if cur_beat < base {
                (cur_beat - span * 0.12).clamp(0.0, max_start)
            } else {
                base
            };
            follow_sync.set((true, s, raw_start, raw_span));
            s
        } else if was_playing {
            let s = last_start.clamp(0.0, max_start);
            follow_sync.set((false, s, s, span));
            band_view_window.set((s, span));
            s
        } else {
            follow_sync.set((false, clamped_start, raw_start, raw_span));
            clamped_start
        };
        (start, span, cur_beat, playing)
    });

    let roll_canvas = view()
        .flex_1()
        .w_full()
        .min_h(px(180.0))
        .cursor(Cursor::Pointer)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let nw = b.size.width.0.max(240.0);
                let nh = b.size.height.0.max(160.0);
                let (ow, oh) = band_canvas_size.get_untracked();
                if (nw - ow).abs() >= 2.0 || (nh - oh).abs() >= 2.0 {
                    band_canvas_size.set((nw, nh));
                }
            },
        )
        .on_wheel(move |e: &WheelEvent| {
            let (dx, dy) = e.delta.xy();
            if dx.abs() < 0.05 && dy.abs() < 0.05 {
                return;
            }
            let (mut vs, mut vsp, _, _) = displayed.get_untracked();
            let w = band_canvas_size.get_untracked().0;
            let grid_w = (w - MIDI_PIANO_KEY_W).max(40.0);
            if e.modifiers.shift && dy.abs() > 0.05 && dx.abs() < 0.05 {
                let delta_beats = f64::from(dy).signum() * vsp * 0.18;
                (vs, vsp) = pan_band_view(vs, vsp, total_beats, delta_beats);
            } else {
                if dx.abs() > 0.05 {
                    let delta_beats = (f64::from(dx) / f64::from(grid_w)) * vsp * 1.2;
                    (vs, vsp) = pan_band_view(vs, vsp, total_beats, delta_beats);
                }
                if dy.abs() > 0.05 {
                    let anchor_frac =
                        f64::from(((e.position.x.0 - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0));
                    let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                    (vs, vsp) = zoom_band_view_at(vs, vsp, total_beats, anchor_frac, factor);
                }
            }
            band_view_window.set((vs, vsp));
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            let (w, h) = band_canvas_size.get_untracked();
            if e.location.x.0 < MIDI_PIANO_KEY_W {
                if e.location.y.0 >= MIDI_RULER_H {
                    let p = pitch_at_band_y(e.location.y.0, h, lo_p, hi_p);
                    audition_band_note(&c_grant, &l_grant, is_conn, active_role, p, active_vowel);
                }
                return;
            }
            let (start, span, _, _) = displayed.get_untracked();
            let beat = beat_at_band_x(e.location.x.0, w, start, span, total_beats);
            if e.location.y.0 < MIDI_RULER_H {
                band_drag.set(Some(BandNoteDrag::Scrub {
                    start_view: start,
                    span,
                }));
                let pos_s = beat * 60.0 / bpm_live.get_untracked();
                if is_conn {
                    c_grant.call_rtlink("band.seek", json!({"positionS": pos_s}), None);
                } else {
                    l_grant.seek(pos_s);
                }
                return;
            }
            let cur_notes = edit_band_notes
                .get_untracked()
                .unwrap_or_else(|| (*notes_grant).clone());
            if let Some((idx, is_resize)) = hit_test_band_note(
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
                band_selected_note.set(Some(idx));
                let (np, sb, _, _, vw) = cur_notes[idx];
                edit_band_notes.set(Some(cur_notes));
                if is_resize {
                    band_drag.set(Some(BandNoteDrag::ResizeEnd {
                        idx,
                        start_view: start,
                        span,
                        fixed_start: sb,
                    }));
                } else {
                    band_drag.set(Some(BandNoteDrag::Move {
                        idx,
                        start_view: start,
                        span,
                        grab_db: (beat - sb).max(0.0),
                        last_pitch: np,
                    }));
                    audition_band_note(&c_grant, &l_grant, is_conn, active_role, np, vw);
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
                let new_p = pitch_at_band_y(e.location.y.0, h, lo_p, hi_p);
                let snapped_b =
                    ((beat * 4.0).floor() * 0.25).clamp(0.0, (total_beats - 0.25).max(0.0));
                let mut next = cur_notes;
                next.push((new_p, snapped_b, 0.5, 108, active_vowel));
                next.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                let new_idx = next
                    .iter()
                    .position(|&(p, s, _, _, _)| p == new_p && (s - snapped_b).abs() < 1e-4);
                band_selected_note.set(new_idx);
                edit_band_notes.set(None);
                audition_band_note(
                    &c_grant,
                    &l_grant,
                    is_conn,
                    active_role,
                    new_p,
                    active_vowel,
                );
                commit_band_notes(&c_grant, active_role, &next);
                return;
            }
            last_click.set(Some((now, e.location.x.0, e.location.y.0)));
            band_selected_note.set(None);
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let Some(drag) = band_drag.get_untracked() else {
                return;
            };
            let (w, h) = band_canvas_size.get_untracked();
            let pan_at_edge = |x: f32, start: f64, span: f64| -> f64 {
                let edge = 38.0_f32;
                let left_lim = MIDI_PIANO_KEY_W + edge;
                let right_lim = (w - edge).max(left_lim + 1.0);
                let max_start = (total_beats - span).max(0.0);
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
            match drag {
                BandNoteDrag::Scrub { start_view, span } => {
                    let next_start = pan_at_edge(e.location.x.0, start_view, span);
                    if (next_start - start_view).abs() > 1e-6 {
                        band_view_window.set((next_start, span));
                        band_drag.set(Some(BandNoteDrag::Scrub {
                            start_view: next_start,
                            span,
                        }));
                    }
                    let beat = beat_at_band_x(e.location.x.0, w, next_start, span, total_beats);
                    let pos_s = beat * 60.0 / bpm_live.get_untracked();
                    if is_conn {
                        c_move.call_rtlink("band.seek", json!({"positionS": pos_s}), None);
                    } else {
                        l_move.seek(pos_s);
                    }
                }
                BandNoteDrag::Move {
                    idx,
                    start_view,
                    span,
                    grab_db,
                    last_pitch,
                } => {
                    let next_start = pan_at_edge(e.location.x.0, start_view, span);
                    if (next_start - start_view).abs() > 1e-6 {
                        band_view_window.set((next_start, span));
                    }
                    let beat = beat_at_band_x(e.location.x.0, w, next_start, span, total_beats);
                    let next_b = (((beat - grab_db).max(0.0) * 4.0).round() * 0.25)
                        .clamp(0.0, (total_beats - 0.25).max(0.0));
                    let next_p = pitch_at_band_y(e.location.y.0, h, lo_p, hi_p);
                    let mut vw = active_vowel;
                    if let Some(mut list) = edit_band_notes.get_untracked()
                        && idx < list.len()
                    {
                        list[idx].0 = next_p;
                        list[idx].1 = next_b;
                        vw = list[idx].4;
                        edit_band_notes.set(Some(list));
                    }
                    if next_p != last_pitch || (next_start - start_view).abs() > 1e-6 {
                        band_drag.set(Some(BandNoteDrag::Move {
                            idx,
                            start_view: next_start,
                            span,
                            grab_db,
                            last_pitch: next_p,
                        }));
                        if next_p != last_pitch {
                            audition_band_note(&c_move, &l_move, is_conn, active_role, next_p, vw);
                        }
                    }
                }
                BandNoteDrag::ResizeEnd {
                    idx,
                    start_view,
                    span,
                    fixed_start,
                } => {
                    let next_start = pan_at_edge(e.location.x.0, start_view, span);
                    if (next_start - start_view).abs() > 1e-6 {
                        band_view_window.set((next_start, span));
                        band_drag.set(Some(BandNoteDrag::ResizeEnd {
                            idx,
                            start_view: next_start,
                            span,
                            fixed_start,
                        }));
                    }
                    let beat = beat_at_band_x(e.location.x.0, w, next_start, span, total_beats);
                    let next_d = (((beat - fixed_start) * 4.0).round() * 0.25)
                        .clamp(0.25, (total_beats - fixed_start).max(0.25));
                    if let Some(mut list) = edit_band_notes.get_untracked()
                        && idx < list.len()
                    {
                        list[idx].2 = next_d;
                        edit_band_notes.set(Some(list));
                    }
                }
            }
        })
        .on_responder_release(move |_: &ResponderEvent| {
            if let Some(drag) = band_drag.get_untracked() {
                band_drag.set(None);
                match drag {
                    BandNoteDrag::Scrub { start_view, span } => {
                        band_view_window.set((start_view, span));
                    }
                    BandNoteDrag::Move {
                        start_view, span, ..
                    }
                    | BandNoteDrag::ResizeEnd {
                        start_view, span, ..
                    } => {
                        band_view_window.set((start_view, span));
                        if let Some(list) = edit_band_notes.get_untracked() {
                            edit_band_notes.set(None);
                            commit_band_notes(&c_rel, active_role, &list);
                        }
                    }
                }
            }
        })
        .on_responder_terminate(move |_: &ResponderEvent| {
            band_drag.set(None);
            edit_band_notes.set(None);
        })
        .child(
            canvas(move || {
                let (w, h) = band_canvas_size.get();
                let (vs, vsp, cur_beat, playing) = displayed.get();
                let sel = band_selected_note.get();
                let edited = edit_band_notes.get();
                let src: &[(u8, f64, f64, u8, VocalVowel)] =
                    edited.as_deref().unwrap_or(notes_paint.as_slice());
                paint_band_piano_roll_canvas(
                    w,
                    h,
                    &meta_paint,
                    bpm_live.get(),
                    src,
                    cur_beat,
                    vs,
                    vsp,
                    playing,
                    sel,
                    dark(),
                )
            })
            .size_full(),
        );

    let overview_bar = view()
        .flex_shrink_0()
        .w_full()
        .h(px(20.0))
        .cursor(Cursor::Pointer)
        .on_wheel(move |e: &WheelEvent| {
            let (dx, dy) = e.delta.xy();
            if dx.abs() < 0.05 && dy.abs() < 0.05 {
                return;
            }
            let (mut vs, mut vsp, _, _) = displayed.get_untracked();
            let w = band_canvas_size.get_untracked().0;
            let grid_w = (w - MIDI_PIANO_KEY_W).max(40.0);
            if e.modifiers.shift && dy.abs() > 0.05 && dx.abs() < 0.05 {
                let delta_beats = f64::from(dy).signum() * vsp * 0.18;
                (vs, vsp) = pan_band_view(vs, vsp, total_beats, delta_beats);
            } else {
                if dx.abs() > 0.05 {
                    let delta_beats = (f64::from(dx) / f64::from(grid_w)) * vsp * 1.2;
                    (vs, vsp) = pan_band_view(vs, vsp, total_beats, delta_beats);
                }
                if dy.abs() > 0.05 {
                    let anchor_frac =
                        f64::from(((e.position.x.0 - MIDI_PIANO_KEY_W) / grid_w).clamp(0.0, 1.0));
                    let factor = if dy < 0.0 { 0.82 } else { 1.22 };
                    (vs, vsp) = zoom_band_view_at(vs, vsp, total_beats, anchor_frac, factor);
                }
            }
            band_view_window.set((vs, vsp));
        })
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| {
            req.claim();
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            if e.location.x.0 < MIDI_PIANO_KEY_W {
                return;
            }
            let w = band_canvas_size.get_untracked().0;
            let (vs, vsp, _, _) = displayed.get_untracked();
            let beat = beat_at_band_x(e.location.x.0, w, 0.0, total_beats, total_beats);
            let now = std::time::Instant::now();
            let is_dbl = last_overview_click.get().is_some_and(|(t0, lx)| {
                now.duration_since(t0) <= std::time::Duration::from_millis(340)
                    && (e.location.x.0 - lx).abs() <= 8.0
            });
            if is_dbl {
                last_overview_click.set(None);
                overview_drag.set(None);
                if vsp >= total_beats - 0.5 && total_beats > default_span_beats + 0.5 {
                    let next_start = (beat - default_span_beats * 0.5)
                        .clamp(0.0, (total_beats - default_span_beats).max(0.0));
                    band_view_window.set((next_start, default_span_beats));
                } else {
                    band_view_window.set((0.0, total_beats));
                }
                return;
            }
            last_overview_click.set(Some((now, e.location.x.0)));
            let grab = if beat >= vs && beat <= vs + vsp {
                beat - vs
            } else {
                let next = (beat - vsp * 0.5).clamp(0.0, (total_beats - vsp).max(0.0));
                band_view_window.set((next, vsp));
                vsp * 0.5
            };
            overview_drag.set(Some((grab, vsp)));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            if let Some((grab, vsp)) = overview_drag.get_untracked() {
                let w = band_canvas_size.get_untracked().0;
                let beat = beat_at_band_x(e.location.x.0, w, 0.0, total_beats, total_beats);
                let next = (beat - grab).clamp(0.0, (total_beats - vsp).max(0.0));
                band_view_window.set((next, vsp));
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
                let (w, _) = band_canvas_size.get();
                let (vs, vsp, cur_beat, _) = displayed.get();
                let edited = edit_band_notes.get();
                let src: &[(u8, f64, f64, u8, VocalVowel)] =
                    edited.as_deref().unwrap_or(notes_overview.as_slice());
                paint_band_overview_bar(w, 20.0, &meta_overview, src, cur_beat, vs, vsp, dark())
            })
            .size_full(),
        );

    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .child(mixer_strip)
        .child(sub_bar)
        .child(roll_canvas)
        .child(overview_bar)
        .into_element()
}

fn compact_btn_fill(
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
    let fg = if active {
        pal::primary_fg()
    } else {
        pal::TEXT_SECONDARY
    };
    button()
        .selected(active)
        .app_class("transition duration-150 ease-out active:scale-[0.96]")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .h(px(26.0))
        .px_1p5()
        .rounded(px(6.0))
        .cursor(Cursor::Pointer)
        .bg(if active {
            pal::primary()
        } else {
            pal::RAISED_BG
        })
        .border_1()
        .border_color(if active {
            pal::primary_border()
        } else {
            pal::control_border()
        })
        .hover(|h| {
            h.bg(if active {
                pal::primary_hover()
            } else {
                pal::HOVER_SURFACE
            })
        })
        .on_press(on_click)
        .child(
            text(lbl)
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .whitespace_nowrap()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(fg),
        )
        .into_element()
}

pub(super) fn render_sidebar_cards(
    ctx: &StudioCtx,
    local: &LocalMidi,
    meta: &BandViewMeta,
) -> AnyElement {
    let full = ctx.link_full;
    let fast = ctx.link_fast;
    thread_local! {
        static LAST_ENS_ERR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }
    let cur_ens_err = meta.ensemble_error.as_deref().unwrap_or("");
    LAST_ENS_ERR.with(|slot| {
        let mut prev = slot.borrow_mut();
        if *prev != cur_ens_err {
            *prev = cur_ens_err.to_owned();
            if !cur_ens_err.is_empty() {
                ctx.push_keyed_toast(
                    "sound-ensemble-error",
                    "warning",
                    "多电机联奏提示",
                    cur_ens_err.to_owned(),
                );
            }
        }
    });
    let bpm_ext = computed(move || {
        fast.get()["sound"]["band"]["bpm"]
            .as_f64()
            .or_else(|| full.get()["sound"]["band"]["bpm"].as_f64())
            .unwrap_or(118.0)
    });
    let bars_cur = computed(move || {
        full.get()["sound"]["band"]["bars"]
            .as_u64()
            .unwrap_or(4)
            .to_string()
    });
    let active_role = meta.active_track;
    let active_tr = meta.track(active_role).clone();
    let tr_vol_ext = computed(move || {
        fast.get()["sound"]["band"]["trackVolumes"][active_role.as_str()]
            .as_f64()
            .or_else(|| {
                let lf = full.get();
                lf["sound"]["band"]["tracks"]
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|t| t["role"].as_str() == Some(active_role.as_str()))
                    })
                    .and_then(|t| t["volumePct"].as_f64())
            })
            .unwrap_or(100.0)
    });

    let c_bpm = ctx.clone();
    let (_, bpm_slider) = make_synced_slider(
        bpm_ext.get_untracked(),
        bpm_ext,
        computed(|| 140.0_f64),
        Some(50.0),
        Some(220.0),
        None,
        28.0,
        false,
        computed(|| "BPM".to_owned()),
        crate::ui::state::live_parameter(c_bpm, "band.set_params", "bpm"),
    );

    let c_vol = ctx.clone();
    let (_, vol_slider) = make_synced_slider(
        tr_vol_ext.get_untracked(),
        tr_vol_ext,
        computed(|| 150.0_f64),
        Some(0.0),
        Some(150.0),
        None,
        28.0,
        false,
        computed(|| "%".to_owned()),
        {
            let send = crate::ui::state::live_parameter_extra(
                c_vol,
                "band.set_track",
                "volumePct",
                json!({"role": active_role.as_str()}),
            );
            move |val: f64| send(val.round())
        },
    );

    let mut demo_row = view().flex().flex_row().w_full().gap_1p5();
    for &(id, lbl) in &[
        ("rock", "经典摇滚"),
        ("funk", "放克电音"),
        ("canon", "卡农乐队"),
        ("empty", "空白工程"),
    ] {
        let cd = ctx.clone();
        let ld = local.clone();
        demo_row = demo_row.child(compact_btn_fill(lbl, false, move || {
            ld.stop();
            cd.call_rtlink("band.load_demo", json!({"id": id}), None);
        }));
    }

    let c_midi = ctx.clone();
    let c_open = ctx.clone();
    let c_save = ctx.clone();
    let c_wav = ctx.clone();
    let io_grid = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1p5()
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_1p5()
                .child(action_btn_flex(
                    "MIDI 分轨",
                    Some("music"),
                    BtnTone::Outline,
                    false,
                    true,
                    true,
                    move || {
                        c_midi.execute_action(
                            &json!({
                                "action": "pick_path",
                                "kind": "file",
                                "title": "选择 MIDI 文件自动分轨为 5 声部乐队",
                                "extensions": ["mid", "midi"],
                                "then": {
                                    "action": "invoke",
                                    "service": "rtlink",
                                    "method": "band.load_midi",
                                    "params": { "path": "$picked" }
                                }
                            }),
                            Value::Null,
                            None,
                        );
                    },
                ))
                .child(action_btn_flex(
                    "打开工程",
                    Some("folder"),
                    BtnTone::Outline,
                    false,
                    true,
                    true,
                    move || {
                        c_open.execute_action(
                            &json!({
                                "action": "pick_path",
                                "kind": "file",
                                "title": "打开乐队工程 (.band.json)",
                                "extensions": ["json"],
                                "then": {
                                    "action": "invoke",
                                    "service": "rtlink",
                                    "method": "band.load_project",
                                    "params": { "path": "$picked" }
                                }
                            }),
                            Value::Null,
                            None,
                        );
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_1p5()
                .child(action_btn_flex(
                    "保存工程",
                    Some("save"),
                    BtnTone::Outline,
                    false,
                    true,
                    true,
                    move || {
                        c_save.execute_action(
                            &json!({
                                "action": "pick_path",
                                "kind": "save",
                                "title": "保存乐队工程 (.band.json)",
                                "defaultName": "motor_band.band.json",
                                "extensions": ["json"],
                                "then": {
                                    "action": "invoke",
                                    "service": "rtlink",
                                    "method": "band.save_project",
                                    "params": { "path": "$picked" }
                                }
                            }),
                            Value::Null,
                            Some("已保存乐队工程".to_owned()),
                        );
                    },
                ))
                .child(action_btn_flex(
                    "导出 WAV",
                    Some("download"),
                    BtnTone::Outline,
                    false,
                    true,
                    true,
                    move || {
                        c_wav.execute_action(
                            &json!({
                                "action": "pick_path",
                                "kind": "save",
                                "title": "导出乐队混音 WAV",
                                "defaultName": "motor_band.wav",
                                "extensions": ["wav"],
                                "then": {
                                    "action": "invoke",
                                    "service": "rtlink",
                                    "method": "band.export_wav",
                                    "params": { "path": "$picked", "sampleRateHz": 44100 }
                                }
                            }),
                            Value::Null,
                            Some("已导出乐队 WAV".to_owned()),
                        );
                    },
                )),
        );

    let c_bars = ctx.clone();
    let project_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("示例模板")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(demo_row),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("工程与导出")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(io_grid),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_0p5()
                .child(
                    text("速度 (BPM)")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(bpm_slider),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text("小节数")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || bars_cur.get(),
                    &[("2", "2"), ("4", "4"), ("8", "8"), ("16", "16")],
                    true,
                    false,
                    move |v| {
                        let n = v.parse::<u64>().unwrap_or(4);
                        c_bars.call_rtlink("band.set_params", json!({"bars": n}), None);
                    },
                )),
        )
        .into_element();

    let preset_options = BandPreset::options_for(active_role);
    let mut preset_row = view().flex().flex_row().w_full().gap_1p5();
    for &p in preset_options {
        let cp = ctx.clone();
        let active = active_tr.preset == p.as_str();
        preset_row = preset_row.child(compact_btn_fill(p.label(), active, move || {
            cp.call_rtlink(
                "band.set_track",
                json!({"role": active_role.as_str(), "preset": p.as_str()}),
                None,
            );
        }));
    }

    let c_oct = ctx.clone();
    let oct_cur = active_tr.octave_shift.to_string();
    let track_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("音色预设")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(preset_row),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_0p5()
                .child(
                    text("声部音量")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(vol_slider),
        )
        .when(active_role != BandRole::Drums, |col| {
            col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap_1p5()
                    .child(
                        text("八度偏移")
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(choice_bar_reactive(
                        move || oct_cur.clone(),
                        &[
                            ("-2", "-2"),
                            ("-1", "-1"),
                            ("0", "0"),
                            ("1", "+1"),
                            ("2", "+2"),
                        ],
                        true,
                        false,
                        move |v| {
                            let oct = v.parse::<i64>().unwrap_or(0);
                            c_oct.call_rtlink(
                                "band.set_track",
                                json!({"role": active_role.as_str(), "octaveShift": oct}),
                                None,
                            );
                        },
                    )),
            )
        })
        .into_element();

    let online_count = meta.ensemble_members.iter().filter(|m| m.connected).count();
    let total_members = meta.ensemble_members.len();
    let (ens_badge_text, ens_badge_tone) = if meta.ensemble_connected {
        (format!("{online_count} 台在线"), "success")
    } else if total_members > 0 {
        (format!("已配 {total_members} 台"), "info")
    } else {
        ("单电机".to_owned(), "neutral")
    };

    let c_scan = ctx.clone();
    let c_auto = ctx.clone();
    let c_conn_ens = ctx.clone();
    let ens_connected_now = meta.ensemble_connected;
    let ens_top_row = view()
        .flex()
        .flex_row()
        .w_full()
        .gap_1p5()
        .child(action_btn_flex(
            "扫描电机",
            Some("refresh"),
            BtnTone::Outline,
            false,
            true,
            true,
            move || {
                c_scan.call_rtlink("band.ensemble_scan", json!({}), None);
            },
        ))
        .child(action_btn_flex(
            "自动分轨",
            Some("sliders"),
            BtnTone::Outline,
            total_members == 0,
            true,
            true,
            move || {
                c_auto.call_rtlink("band.ensemble_auto_assign", json!({}), None);
            },
        ))
        .child(action_btn_flex(
            if ens_connected_now {
                "断开合奏"
            } else {
                "连接合奏"
            },
            Some(if ens_connected_now { "unlink" } else { "link" }),
            if ens_connected_now {
                BtnTone::Danger
            } else {
                BtnTone::Primary
            },
            !ens_connected_now && total_members == 0,
            true,
            true,
            move || {
                let m = if ens_connected_now {
                    "band.ensemble_disconnect"
                } else {
                    "band.ensemble_connect"
                };
                c_conn_ens.call_rtlink(m, json!({}), None);
            },
        ));

    let next_ecat_pos = (meta
        .ensemble_members
        .iter()
        .filter(|m| m.transport == "ethernet")
        .count()
        + 1) as u64;
    let next_canfd_id = (meta
        .ensemble_members
        .iter()
        .filter(|m| m.transport == "can")
        .count()
        + 1) as u64;
    let c_add_ecat = ctx.clone();
    let c_add_canfd = ctx.clone();
    let c_add_jl = ctx.clone();
    let c_add_virt = ctx.clone();
    let ens_add_row = view()
        .flex()
        .flex_row()
        .w_full()
        .gap_1p5()
        .child(compact_btn_fill("+ 以太网", false, move || {
            c_add_ecat.call_rtlink(
                "band.ensemble_add",
                json!({
                    "transport": "ethernet",
                    "slavePos": next_ecat_pos,
                    "label": format!("EtherCAT 电机 #{next_ecat_pos}")
                }),
                None,
            );
        }))
        .child(compact_btn_fill("+ CAN", false, move || {
            c_add_canfd.call_rtlink(
                "band.ensemble_add",
                json!({
                    "transport": "can",
                    "nodeId": next_canfd_id,
                    "label": format!("YITA CAN #{next_canfd_id}")
                }),
                None,
            );
        }))
        .child(compact_btn_fill("+ 调试器", false, move || {
            c_add_jl.call_rtlink(
                "band.ensemble_add",
                json!({
                    "transport": "debugger",
                    "label": "调试器电机"
                }),
                None,
            );
        }))
        .child(compact_btn_fill("+ 虚拟", false, move || {
            c_add_virt.call_rtlink(
                "band.ensemble_add",
                json!({
                    "transport": "virtual",
                    "label": format!("虚拟合奏 #{}", total_members + 1)
                }),
                None,
            );
        }));

    let mut discovered_col = view().flex().flex_col().w_full().gap_1p5();
    for cand in &meta.ensemble_discovered {
        let cc = ctx.clone();
        let raw_cand = cand.raw.clone();
        let cand_title = if cand.badge.is_empty()
            || cand.label.eq_ignore_ascii_case(&cand.badge)
            || cand.label.contains(&cand.badge)
        {
            cand.label.clone()
        } else {
            format!("{} · {}", cand.badge, cand.label)
        };
        discovered_col = discovered_col.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px_2p5()
                .py_1p5()
                .rounded(px(8.0))
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_0p5()
                        .child(
                            text(cand_title)
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(cand.detail.clone())
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(pal::TEXT_MUTED),
                        ),
                )
                .child(compact_btn("加入", false, move || {
                    cc.call_rtlink("band.ensemble_add", raw_cand.clone(), None);
                })),
        );
    }

    let role_short: [(BandRole, &str); 5] = [
        (BandRole::Drums, "鼓"),
        (BandRole::Bass, "贝"),
        (BandRole::Guitar, "吉"),
        (BandRole::Keys, "键"),
        (BandRole::Vocal, "唱"),
    ];
    let mut members_col = view().flex().flex_col().w_full().gap_1p5();
    for m in &meta.ensemble_members {
        let mid = m.id;
        let mask_now = m.track_mask;
        let lat_now = m.latency_offset_ms;
        let c_rm = ctx.clone();
        let c_lat_m = ctx.clone();
        let c_lat_p = ctx.clone();
        let fast_m = fast;
        let peak_el = dynamic(move || {
            let pct = fast_m.get()["sound"]["band"]["ensemble"]["members"]
                .as_array()
                .and_then(|arr| {
                    arr.iter()
                        .find(|item| item["id"].as_u64() == Some(u64::from(mid)))
                })
                .and_then(|item| item["peakPct"].as_u64())
                .unwrap_or(0);
            text(format!("{pct:>2}%"))
                .app_class("tabular-nums")
                .text_size(px(9.5))
                .font_family(pal::FONT_MONO)
                .text_color(if pct > 10 {
                    pal::PRIMARY
                } else {
                    pal::TEXT_MUTED
                })
                .into_element()
        });
        let mut pills = view().flex().flex_row().items_center().w_full().gap_1();
        for &(r, short_lbl) in &role_short {
            let bit = 1u8 << r.index();
            let active = (mask_now & bit) != 0;
            let cu = ctx.clone();
            pills = pills.child(compact_btn_fill(short_lbl, active, move || {
                let next_mask = mask_now ^ bit;
                cu.call_rtlink(
                    "band.ensemble_update",
                    json!({"id": mid, "trackMask": next_mask}),
                    None,
                );
            }));
        }
        let dot_color = if m.connected {
            pal::SUCCESS
        } else {
            pal::TEXT_MUTED
        };
        let status_line = if m.badge.is_empty()
            || m.label.eq_ignore_ascii_case(&m.badge)
            || m.label.contains(&m.badge)
        {
            if m.status.is_empty() {
                m.badge.clone()
            } else {
                m.status.clone()
            }
        } else if m.status.is_empty() {
            m.badge.clone()
        } else {
            format!("{} · {}", m.badge, m.status)
        };
        members_col = members_col.child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .p_2()
                .gap_1p5()
                .rounded(px(8.0))
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .min_w(px(0.0))
                                .flex_1()
                                .child(
                                    view()
                                        .w(px(6.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .flex_shrink_0()
                                        .bg(dot_color),
                                )
                                .child(
                                    text(format!("M{mid} {}", m.label))
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(peak_el)
                        .child(compact_btn("×", false, move || {
                            c_rm.call_rtlink("band.ensemble_remove", json!({"id": mid}), None);
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            text(status_line)
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(pal::TEXT_MUTED),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_0p5()
                                .child(compact_btn("-", false, move || {
                                    c_lat_m.call_rtlink(
                                        "band.ensemble_update",
                                        json!({"id": mid, "latencyOffsetMs": (lat_now - 2.0).clamp(-40.0, 40.0)}),
                                        None,
                                    );
                                }))
                                .child(
                                    view()
                                        .w(px(40.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(
                                            text(format!("{:+.0}ms", lat_now))
                                                .app_class("tabular-nums")
                                                .text_size(px(10.0))
                                                .font_family(pal::FONT_MONO)
                                                .text_color(pal::TEXT_SECONDARY),
                                        ),
                                )
                                .child(compact_btn("+", false, move || {
                                    c_lat_p.call_rtlink(
                                        "band.ensemble_update",
                                        json!({"id": mid, "latencyOffsetMs": (lat_now + 2.0).clamp(-40.0, 40.0)}),
                                        None,
                                    );
                                })),
                        ),
                )
                .child(pills),
        );
    }

    let ensemble_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(ens_top_row)
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("手动添加")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(ens_add_row),
        )
        .when(!meta.ensemble_discovered.is_empty(), |col| {
            col.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("发现的设备")
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(discovered_col),
            )
        })
        .when(!meta.ensemble_members.is_empty(), |col| {
            col.child(members_col)
        })
        .into_element();

    let project_badge = {
        let bpm_hdr = computed(move || bpm_ext.get().round() as u32);
        let bars_hdr = meta.bars;
        Some(
            dynamic(move || {
                status_badge(
                    &format!("{} BPM · {} 小节", bpm_hdr.get(), bars_hdr),
                    "info",
                )
            })
            .into_element(),
        )
    };

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(section_card("乐队工程", "", project_badge, project_body))
        .child(section_card(
            "多电机混联同步合奏",
            "",
            Some(status_badge(&ens_badge_text, ens_badge_tone)),
            ensemble_body,
        ))
        .child(section_card(
            &format!("声部 · {}", active_tr.label),
            "",
            Some(status_badge(&active_tr.preset_label, "neutral")),
            track_body,
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_view_zoom_pan_and_ruler_stride_work_cleanly_for_long_songs() {
        let total_beats = 128.0;
        let (s0, sp0) = clamp_band_view(0.0, 16.0, total_beats);
        assert_eq!((s0, sp0), (0.0, 16.0));

        let (s1, sp1) = zoom_band_view_at(s0, sp0, total_beats, 0.5, 0.5);
        assert!((sp1 - 8.0).abs() < 1e-6);
        assert!((s1 + 0.5 * sp1 - 8.0).abs() < 1e-6);

        let (s2, sp2) = zoom_band_view_at(s1, sp1, total_beats, 0.5, 100.0);
        assert_eq!((s2, sp2), (0.0, total_beats));

        let (p1, _) = pan_band_view(0.0, 16.0, total_beats, 200.0);
        assert!((p1 - 112.0).abs() < 1e-6);
        let (p2, _) = pan_band_view(p1, 16.0, total_beats, -500.0);
        assert_eq!(p2, 0.0);

        assert_eq!(bar_label_stride(200.0), 1);
        assert_eq!(bar_label_stride(60.0), 1);
        assert!(bar_label_stride(28.0) * 28 >= 56);
        assert!(bar_label_stride(14.0) * 14 >= 56);

        let notes = vec![
            (60u8, 2.0, 1.0, 100u8, VocalVowel::A),
            (64u8, 40.0, 1.0, 100u8, VocalVowel::E),
        ];
        let row_h = (300.0 - MIDI_RULER_H) / 25.0;
        let y60 = MIDI_RULER_H + 12.5 * row_h;
        let x2_5 = MIDI_PIANO_KEY_W + (2.5 / 16.0) * (800.0 - MIDI_PIANO_KEY_W);
        let hit_exact = hit_test_band_note(x2_5, y60, 800.0, 300.0, &notes, 48, 72, 0.0, 16.0);
        assert_eq!(hit_exact, Some((0, false)));

        let y64 = MIDI_RULER_H + 8.5 * row_h;
        let x40_5 = MIDI_PIANO_KEY_W + (8.5 / 16.0) * (800.0 - MIDI_PIANO_KEY_W);
        assert_eq!(
            hit_test_band_note(x40_5, y64, 800.0, 300.0, &notes, 48, 72, 0.0, 16.0),
            None
        );
        assert_eq!(
            hit_test_band_note(x40_5, y64, 800.0, 300.0, &notes, 48, 72, 32.0, 16.0),
            Some((1, false))
        );

        let meta = BandViewMeta::from_json(&json!({
            "active": true,
            "name": "Long MIDI",
            "bars": 48,
            "beatsPerBar": 4,
            "totalBeats": 192.0,
            "activeTrack": "vocal",
            "tracks": [{
                "role": "vocal",
                "label": "人声",
                "preset": "vocal_lead",
                "presetLabel": "人声领唱",
                "audible": true,
                "minPitch": 48,
                "maxPitch": 72,
                "eventCount": 2,
                "notes": [[60, 2.0, 1.0, 100, "a"], [64, 40.0, 1.0, 100, "e"]],
                "drumHits": []
            }]
        }));
        assert_eq!(meta.bars, 48);
        let _ = paint_band_piano_roll_canvas(
            900.0,
            360.0,
            &meta,
            120.0,
            &notes,
            2.25,
            0.0,
            16.0,
            true,
            Some(0),
            false,
        );
        let _ = paint_band_overview_bar(900.0, 20.0, &meta, &notes, 2.25, 0.0, 16.0, false);
    }

    #[test]
    fn band_view_meta_ignores_live_bpm_and_track_volume_changes() {
        let base = json!({
            "active": true,
            "name": "Test Band",
            "bpm": 118.0,
            "bars": 8,
            "beatsPerBar": 4,
            "durationS": 16.27,
            "totalBeats": 32.0,
            "activeTrack": "vocal",
            "revision": 1,
            "tracks": [{
                "role": "vocal",
                "label": "人声",
                "preset": "vocal_lead",
                "presetLabel": "人声领唱",
                "volumePct": 100.0,
                "mute": false,
                "solo": false,
                "audible": true,
                "octaveShift": 0,
                "minPitch": 55,
                "maxPitch": 79,
                "eventCount": 0,
                "notes": [],
                "drumHits": []
            }]
        });
        let mut after_drag = base.clone();
        after_drag["bpm"] = json!(142.0);
        after_drag["durationS"] = json!(13.52);
        after_drag["revision"] = json!(99);
        after_drag["tracks"][0]["volumePct"] = json!(64.0);

        assert!(
            BandViewMeta::from_json(&base) == BandViewMeta::from_json(&after_drag),
            "live BPM and track volume drags must not invalidate BandViewMeta and remount sidebar sliders"
        );
    }
}
