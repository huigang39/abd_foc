use super::drums::{
    DrumKind, DrumMode, MidiDrumHit, PackedDrumTrigger, generate_auto_drums, pack_drum_frame,
};
use super::tone::{SoundEffect, ToneSettings};
use super::{MidiSong, MidiTrackData};
use std::path::Path;

pub const SOUND_WIRE_MAGIC: f32 = 13_977_066.0;
#[cfg(test)]
pub const SOUND_VOICE_BASE: f32 = 14_000_000.0;
pub const SOUND_SETTINGS_MAGIC: f32 = 14_070_000.0;
pub const SOUND_CHORD_BASE: f32 = 14_080_000.0;
pub const SOUND_LEASE_US: u32 = 100_000;
pub const MAX_VOICES: usize = 4;

pub const VOICE_ROLE_HARMONY: u8 = 0;
pub const VOICE_ROLE_MELODY: u8 = 1;
pub const VOICE_ROLE_BASS: u8 = 2;
pub const VOICE_ROLE_ACCENT: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedChordVoice {
    pub pitch: u8,
    pub amp6: u8,
    pub gen3: u8,
    pub role: u8,
}

pub fn pack_chord_frame(
    seq: u32,
    injection: u32,
    lease_us: u32,
    voices: [PackedChordVoice; MAX_VOICES],
) -> [f32; 5] {
    let lease_code = if lease_us == 0 {
        0
    } else {
        ((lease_us.min(SOUND_LEASE_US) + 1000) / 2000).clamp(1, 50)
    };
    let header = (injection & 3) | (lease_code << 2) | ((injection & 4) << 6);
    let mut pv = [0u32; MAX_VOICES];
    for (i, v) in voices.iter().enumerate() {
        pv[i] = (u32::from(v.pitch) & 0x7f)
            | ((u32::from(v.amp6) & 0x3f) << 7)
            | ((u32::from(v.gen3) & 0x7) << 13)
            | ((u32::from(v.role) & 0x3) << 16);
    }
    let w0 = pv[0] | ((pv[1] & 0x3f) << 18);
    let w1 = (pv[1] >> 6) | ((pv[2] & 0xfff) << 12);
    let w2 = (pv[2] >> 12) | (pv[3] << 6);
    let wrapped_seq = if seq == 0 {
        0
    } else {
        ((seq - 1) % 16_777_200) + 1
    };
    [
        wrapped_seq as f32,
        SOUND_CHORD_BASE + header as f32,
        w0 as f32,
        w1 as f32,
        w2 as f32,
    ]
}

#[cfg(test)]
pub fn unpack_chord_frame(frame: [f32; 5]) -> Option<(u32, u32, [PackedChordVoice; MAX_VOICES])> {
    if !(SOUND_CHORD_BASE..=SOUND_CHORD_BASE + 511.0).contains(&frame[1]) {
        return None;
    }
    let raw_header = (frame[1] - SOUND_CHORD_BASE).round() as u32;
    let header = raw_header & 0xff;
    let split = (raw_header >> 8) & 1;
    let injection = (header & 3) | (split << 2);
    let lease_us = (header >> 2) * 2000;
    let w0 = frame[2] as u32;
    let w1 = frame[3] as u32;
    let w2 = frame[4] as u32;
    let raw = [
        w0 & 0x3ffff,
        (w0 >> 18) | ((w1 & 0xfff) << 6),
        (w1 >> 12) | ((w2 & 0x3f) << 12),
        w2 >> 6,
    ];
    let mut voices = [PackedChordVoice::default(); MAX_VOICES];
    for (i, &pv) in raw.iter().enumerate() {
        voices[i] = PackedChordVoice {
            pitch: (pv & 0x7f) as u8,
            amp6: ((pv >> 7) & 0x3f) as u8,
            gen3: ((pv >> 13) & 0x7) as u8,
            role: ((pv >> 16) & 0x3) as u8,
        };
    }
    Some((injection, lease_us, voices))
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SoundAxisMode {
    #[default]
    D,
    Q,
    Split,
}

impl SoundAxisMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::D => "d",
            Self::Q => "q",
            Self::Split => "split",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("d") {
            Some(Self::D)
        } else if value.eq_ignore_ascii_case("q") {
            Some(Self::Q)
        } else if value.eq_ignore_ascii_case("split")
            || value.eq_ignore_ascii_case("crossover")
            || value.eq_ignore_ascii_case("dq")
        {
            Some(Self::Split)
        } else {
            None
        }
    }

    pub fn injection_bits(self) -> u32 {
        match self {
            Self::D => 0,
            Self::Q => 1,
            Self::Split => 4,
        }
    }

    pub fn pcm_flags(self) -> u32 {
        match self {
            Self::D => 0,
            Self::Q => super::SOUND_PCM_FLAG_TORQUE_AXIS,
            Self::Split => super::SOUND_PCM_FLAG_SPLIT_AXIS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VelocityLinkMode {
    #[default]
    Off,
    MusicToVelocity,
    VelocityToMusic,
}

impl VelocityLinkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::MusicToVelocity => "music_to_velocity",
            Self::VelocityToMusic => "velocity_to_music",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else if value.eq_ignore_ascii_case("music_to_velocity") {
            Some(Self::MusicToVelocity)
        } else if value.eq_ignore_ascii_case("velocity_to_music") {
            Some(Self::VelocityToMusic)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MidiPcmFrame {
    pub active_notes: Vec<(usize, u8, u8)>,
    pub drum_hits: Vec<(DrumKind, u8)>,
    pub drum_volume: f32,
    pub adsr: (f64, f64, f32, f64),
}

pub struct MidiRuntime {
    pub song: MidiSong,
    pub track_index: usize,
    pub playing: bool,
    pub paused: bool,
    pub loop_enabled: bool,
    pub clip_end_s: Option<f64>,
    pub scrubbing: bool,
    pub position_s: f64,
    pub axis_mode: SoundAxisMode,
    pub torque_axis: bool,
    pub harmonics: bool,
    pub polyphony: u8,
    pub attack_ms: u8,
    pub decay_ms: u8,
    pub sustain: f64,
    pub release_ms: u8,
    pub amplitude_a: f64,
    pub rate: f64,
    pub volume: f64,
    pub output_scale: f64,
    pub tone: ToneSettings,
    pub drum_mode: DrumMode,
    pub drum_volume: f64,
    pub drum_duck_pct: u8,
    pub transpose: i32,
    pub active_hz: f64,
    pub velocity_link: VelocityLinkMode,
    pub velocity_link_max_rad_s: f64,
    pub velocity_link_ref_rad_s: f64,
    pub velocity_link_bidirectional: bool,
    pub linked_velocity_rad_s: f64,
    pub effective_rate: f64,
    pub sequence: u32,
    pub settings_dirty: bool,
    pub stop_pulse_pending: bool,
    voice_slots: [Option<usize>; MAX_VOICES],
    voice_gen: [u8; MAX_VOICES],
    chord_dirty: bool,
    chord_refresh_s: f64,
    settings_refresh_s: f64,
    drum_cache: Vec<MidiDrumHit>,
    drums_dirty: bool,
    drum_trigger_id: u8,
    last_drum_cursor_s: f64,
    pending_drum_frame: Option<[f32; 5]>,
    filtered_abs_velocity_rad_s: f64,
    mono_stalled_silent: bool,
    live_notes: [Option<LiveVoiceSlot>; MAX_VOICES],
    live_gen: [u8; MAX_VOICES],
    live_order: u64,
    live_dirty: bool,
    live_active: bool,
    live_refresh_s: f64,
}

const LIVE_SUSTAIN_FADE_S: f64 = 1.8;
const LIVE_SUSTAIN_TAU_S: f64 = 0.42;

#[derive(Clone, Copy, Debug)]
struct LiveVoiceSlot {
    pitch: u8,
    velocity: u8,
    order: u64,
    fade_age_s: Option<f64>,
}

#[derive(Clone, Copy)]
struct ActiveNote {
    idx: usize,
    pitch: u8,
    velocity: u8,
    rem_s: f64,
    start_s: f64,
    role: u8,
}

impl Default for MidiRuntime {
    fn default() -> Self {
        let mut rt = Self {
            song: MidiSong::default(),
            track_index: 0,
            playing: false,
            paused: false,
            loop_enabled: false,
            clip_end_s: None,
            scrubbing: false,
            position_s: 0.0,
            axis_mode: SoundAxisMode::D,
            torque_axis: false,
            harmonics: false,
            polyphony: 4,
            attack_ms: 8,
            decay_ms: 50,
            sustain: 0.8,
            release_ms: 60,
            amplitude_a: 1.0,
            rate: 1.0,
            volume: 1.0,
            output_scale: 1.0,
            tone: ToneSettings::default(),
            drum_mode: DrumMode::Track,
            drum_volume: 0.75,
            drum_duck_pct: 28,
            transpose: 0,
            active_hz: 0.0,
            velocity_link: VelocityLinkMode::Off,
            velocity_link_max_rad_s: 1.5,
            velocity_link_ref_rad_s: 1.0,
            velocity_link_bidirectional: false,
            linked_velocity_rad_s: 0.0,
            effective_rate: 1.0,
            sequence: 1,
            settings_dirty: true,
            stop_pulse_pending: false,
            voice_slots: [None; MAX_VOICES],
            voice_gen: [0; MAX_VOICES],
            chord_dirty: false,
            chord_refresh_s: 0.0,
            settings_refresh_s: 0.0,
            drum_cache: Vec::new(),
            drums_dirty: true,
            drum_trigger_id: 0,
            last_drum_cursor_s: -1.0,
            pending_drum_frame: None,
            filtered_abs_velocity_rad_s: 0.0,
            mono_stalled_silent: false,
            live_notes: [None; MAX_VOICES],
            live_gen: [0; MAX_VOICES],
            live_order: 0,
            live_dirty: false,
            live_active: false,
            live_refresh_s: 0.0,
        };
        rt.auto_tune_track();
        rt.rebuild_drums();
        rt
    }
}

impl MidiRuntime {
    pub fn set_output_scale(&mut self, scale: f64) {
        let next = if scale.is_finite() {
            scale.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if (next - self.output_scale).abs() > 0.005 {
            self.output_scale = next;
            self.settings_dirty = true;
            self.chord_dirty = true;
            self.live_dirty = true;
        }
    }

    pub fn effective_amplitude_a(&self) -> f64 {
        self.amplitude_a * self.volume * self.output_scale
    }

    pub fn load_notes(&mut self, name: Option<String>, notes: Vec<(u8, f64, f64, u8)>) {
        let title = name.unwrap_or_else(|| self.song.name.clone());
        self.song = MidiSong::from_notes(title, notes);
        self.track_index = 0;
        let dur = self.duration_s();
        if self.position_s > dur {
            self.position_s = 0.0;
        }
        self.clip_end_s = None;
        self.reset_voices();
        self.auto_tune_track();
        self.rebuild_drums();
        self.chord_dirty = true;
        self.settings_dirty = true;
    }

    pub fn auto_tune_track(&mut self) {
        let prev = (
            self.harmonics,
            self.polyphony,
            self.attack_ms,
            self.decay_ms,
            self.sustain.to_bits(),
            self.release_ms,
        );
        let Some(track) = self.current_track() else {
            self.harmonics = false;
            self.polyphony = 2;
            self.attack_ms = 8;
            self.decay_ms = 50;
            self.sustain = 0.78;
            self.release_ms = 60;
            self.settings_dirty = true;
            return;
        };
        if track.notes.is_empty() {
            return;
        }

        let mut edges: Vec<(f64, i8)> = Vec::with_capacity(track.notes.len() * 2);
        for n in &track.notes {
            edges.push((n.start_s, 1));
            edges.push((n.start_s + n.duration_s, -1));
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut cur = 0i32;
        let mut peak_poly = 1u8;
        for (_, delta) in edges {
            cur += i32::from(delta);
            if cur > i32::from(peak_poly) {
                peak_poly = cur.min(MAX_VOICES as i32) as u8;
            }
        }
        let polyphony = if peak_poly >= 3 { 4 } else { 2 };

        let harmonics = true;

        let rate = self.rate.clamp(0.25, 4.0);
        let mut durs_ms: Vec<f64> = track
            .notes
            .iter()
            .map(|n| (n.duration_s / rate) * 1000.0)
            .collect();
        durs_ms.sort_by(f64::total_cmp);
        let p20_ms = durs_ms[(durs_ms.len() * 20 / 100).min(durs_ms.len() - 1)];
        let median_ms = durs_ms[durs_ms.len() / 2];
        let attack_ms = (p20_ms * 0.06).round().clamp(4.0, 14.0) as u8;
        let decay_ms = (median_ms * 0.25).round().clamp(25.0, 90.0) as u8;
        let sustain = if peak_poly >= 3 { 0.86 } else { 0.92 };
        let release_ms = (median_ms * 0.28).round().clamp(25.0, 80.0) as u8;

        self.polyphony = polyphony;
        self.harmonics = harmonics;
        self.attack_ms = attack_ms;
        self.decay_ms = decay_ms;
        self.sustain = sustain;
        self.release_ms = release_ms;

        let next = (
            self.harmonics,
            self.polyphony,
            self.attack_ms,
            self.decay_ms,
            self.sustain.to_bits(),
            self.release_ms,
        );
        if next != prev {
            self.settings_dirty = true;
            self.chord_dirty = true;
        }
    }

    pub(super) fn set_axis_mode(&mut self, mode: SoundAxisMode) {
        if self.axis_mode != mode {
            self.axis_mode = mode;
            self.torque_axis = mode == SoundAxisMode::Q;
            self.chord_dirty = true;
            self.live_dirty = true;
        }
    }

    pub fn mark_tone_dirty(&mut self) {
        self.settings_dirty = true;
        self.chord_dirty = true;
        self.live_dirty = true;
    }

    pub fn effective_sound_profile(&self) -> (bool, u8, u8, f64, u8) {
        self.tone.midi_envelope_and_harmonics(
            self.harmonics,
            self.attack_ms,
            self.decay_ms,
            self.sustain,
            self.release_ms,
        )
    }

    pub fn set_velocity_link(&mut self, mode: VelocityLinkMode) {
        if self.velocity_link != mode {
            self.velocity_link = mode;
            self.linked_velocity_rad_s = 0.0;
            self.filtered_abs_velocity_rad_s = 0.0;
            self.mono_stalled_silent = false;
            self.effective_rate = if mode == VelocityLinkMode::VelocityToMusic {
                0.0
            } else {
                self.rate
            };
        }
    }

    pub(super) fn reset_voices(&mut self) {
        self.voice_slots = [None; MAX_VOICES];
        self.chord_dirty = false;
        self.chord_refresh_s = 0.0;
        self.last_drum_cursor_s = -1.0;
        self.pending_drum_frame = None;
    }

    pub fn has_urgent_frame(&self) -> bool {
        self.stop_pulse_pending
            || self.pending_drum_frame.is_some()
            || (self.playing
                && !self.paused
                && (self.chord_dirty || (self.settings_dirty && self.polyphony > 1)))
    }

    pub fn set_drum_mode(&mut self, mode: DrumMode) {
        if self.drum_mode != mode {
            self.drum_mode = mode;
            self.drums_dirty = true;
            self.pending_drum_frame = None;
            self.rebuild_drums();
        }
    }

    pub fn rebuild_drums(&mut self) {
        self.drums_dirty = false;
        let dur = self.duration_s();
        self.drum_cache = match self.drum_mode {
            DrumMode::Off => Vec::new(),
            DrumMode::Track => self.song.drums.clone(),
            DrumMode::Metronome | DrumMode::Pop | DrumMode::Rnb | DrumMode::Electronic => {
                generate_auto_drums(self.drum_mode, &self.song.beat_times_s, dur)
            }
        };
    }

    pub fn effective_drums(&self) -> &[MidiDrumHit] {
        &self.drum_cache
    }

    pub fn current_track(&self) -> Option<&MidiTrackData> {
        self.song
            .tracks
            .get(self.track_index)
            .or_else(|| self.song.tracks.first())
    }

    pub fn duration_s(&self) -> f64 {
        self.current_track().map_or(0.0, |t| t.duration_s)
    }

    pub fn load_demo(&mut self) {
        self.stop();
        self.song = MidiSong::default();
        self.track_index = 0;
        self.position_s = 0.0;
        self.auto_tune_track();
        self.drums_dirty = true;
        self.rebuild_drums();
    }

    pub fn load_song(&mut self, loaded: MidiSong) {
        self.stop();
        self.song = loaded;
        self.track_index = 0;
        self.position_s = 0.0;
        self.auto_tune_track();
        self.drums_dirty = true;
        self.rebuild_drums();
    }

    pub fn load_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = MidiSong::load_file(path)?;
        self.load_song(loaded);
        Ok(())
    }

    pub fn pause(&mut self) {
        self.scrubbing = false;
        if self.playing && !self.paused {
            self.paused = true;
            self.stop_pulse_pending = true;
            self.settings_dirty = true;
            self.active_hz = 0.0;
            self.linked_velocity_rad_s = 0.0;
            self.filtered_abs_velocity_rad_s = 0.0;
            self.mono_stalled_silent = false;
            self.effective_rate = if self.velocity_link == VelocityLinkMode::VelocityToMusic {
                0.0
            } else {
                self.rate
            };
            self.reset_voices();
        }
    }

    pub fn stop(&mut self) {
        if self.playing {
            self.stop_pulse_pending = true;
        }
        self.playing = false;
        self.paused = false;
        self.clip_end_s = None;
        self.scrubbing = false;
        self.position_s = 0.0;
        self.active_hz = 0.0;
        self.linked_velocity_rad_s = 0.0;
        self.filtered_abs_velocity_rad_s = 0.0;
        self.mono_stalled_silent = false;
        self.effective_rate = if self.velocity_link == VelocityLinkMode::VelocityToMusic {
            0.0
        } else {
            self.rate
        };
        self.settings_dirty = true;
        self.reset_voices();
    }

    pub fn seek(&mut self, pos: f64) {
        let dur = self.duration_s();
        self.position_s = pos.clamp(0.0, dur.max(0.0));
        self.chord_dirty = true;
        self.last_drum_cursor_s = if self.position_s <= 1e-6 {
            -1.0
        } else {
            self.position_s
        };
        self.pending_drum_frame = None;
    }

    fn next_seq(&mut self) -> u32 {
        self.sequence = (self.sequence % 16_777_200) + 1;
        self.sequence
    }

    fn injection_code(&self) -> u32 {
        let (eff_harmonics, _, _, _, _) = self.effective_sound_profile();
        self.axis_mode.injection_bits() | (u32::from(eff_harmonics) << 1)
    }

    fn shifted_pitch(&self, pitch: u8) -> u8 {
        (i32::from(pitch) + self.transpose).clamp(12, 118) as u8
    }

    fn shifted_pitch_mailbox(&self, pitch: u8) -> u8 {
        (i32::from(pitch) + self.transpose + i32::from(self.tone.voice_pitch_st)).clamp(12, 118)
            as u8
    }

    pub fn needs_pcm_fx(&self) -> bool {
        self.tone.effects_mask != 0 || self.tone.voice_pitch_st != 0
    }

    pub fn silence_mailbox_frame(&mut self) -> [f32; 5] {
        self.voice_slots = [None; MAX_VOICES];
        self.chord_dirty = false;
        self.chord_refresh_s = 0.0;
        self.pending_drum_frame = None;
        let inj = self.injection_code();
        let seq = self.next_seq();
        if self.polyphony <= 1 {
            [seq as f32, SOUND_WIRE_MAGIC + inj as f32, 0.0, 0.0, 0.0]
        } else {
            pack_chord_frame(seq, inj, 0, [PackedChordVoice::default(); MAX_VOICES])
        }
    }

    pub fn step_pcm_fx_frame(
        &mut self,
        dt_s: f64,
        actual_velocity_rad_s: Option<f64>,
    ) -> Option<MidiPcmFrame> {
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.active_hz = 0.0;
            self.linked_velocity_rad_s = 0.0;
            self.reset_voices();
            return None;
        }
        if !self.playing || self.paused {
            self.active_hz = 0.0;
            self.linked_velocity_rad_s = 0.0;
            return None;
        }
        if self.drums_dirty {
            self.rebuild_drums();
        }
        let dur = self.duration_s();
        if dur <= 0.01 {
            self.stop();
            return None;
        }
        let dt = dt_s.clamp(0.0, 0.08);
        let adsr = (
            f64::from(self.attack_ms.max(4)) * 0.001,
            f64::from(self.decay_ms.max(20)) * 0.001,
            self.sustain.clamp(0.25, 1.0) as f32,
            f64::from(self.release_ms.max(25)) * 0.001,
        );
        let eff_rate = if self.scrubbing {
            self.mono_stalled_silent = false;
            self.rate.clamp(0.25, 4.0)
        } else if self.velocity_link == VelocityLinkMode::VelocityToMusic {
            let raw_abs = actual_velocity_rad_s
                .filter(|v| v.is_finite())
                .map_or(0.0, f64::abs);
            let alpha = 1.0 - (-dt / 0.04).exp();
            self.filtered_abs_velocity_rad_s +=
                alpha * (raw_abs - self.filtered_abs_velocity_rad_s);
            let ref_velocity = self.velocity_link_ref_rad_s.clamp(0.1, 20.0);
            let deadband = (ref_velocity * 0.06).clamp(0.03, 0.25);
            if self.filtered_abs_velocity_rad_s < deadband {
                self.effective_rate = 0.0;
                self.linked_velocity_rad_s = 0.0;
                self.active_hz = 0.0;
                return Some(MidiPcmFrame {
                    active_notes: Vec::new(),
                    drum_hits: Vec::new(),
                    drum_volume: self.drum_volume as f32,
                    adsr,
                });
            }
            self.mono_stalled_silent = false;
            ((self.filtered_abs_velocity_rad_s / ref_velocity) * self.rate.clamp(0.25, 4.0))
                .clamp(0.15, 4.0)
        } else {
            self.mono_stalled_silent = false;
            self.filtered_abs_velocity_rad_s = 0.0;
            self.rate.clamp(0.25, 4.0)
        };
        self.effective_rate = eff_rate;

        let prev_cursor = self.position_s;
        let mut wrapped = false;
        if !self.scrubbing {
            self.position_s += dt * eff_rate;
        }
        let stop_at = self.clip_end_s.map_or(dur, |e| e.min(dur));
        if self.position_s >= stop_at {
            if self.clip_end_s.is_none() && self.loop_enabled {
                self.position_s %= dur;
                self.voice_slots = [None; MAX_VOICES];
                wrapped = true;
            } else {
                self.stop();
                self.stop_pulse_pending = false;
                return None;
            }
        }
        let cursor = self.position_s;
        let mut drum_hits = Vec::new();
        if !self.scrubbing
            && self.drum_mode != DrumMode::Off
            && self.drum_volume > 1e-4
            && !self.drum_cache.is_empty()
        {
            let mut collect = |lo: f64, hi: f64, inclusive_lo: bool| {
                let start = self.drum_cache.partition_point(|h| {
                    if inclusive_lo {
                        h.start_s < lo
                    } else {
                        h.start_s <= lo
                    }
                });
                for hit in &self.drum_cache[start..] {
                    if hit.start_s > hi {
                        break;
                    }
                    drum_hits.push((hit.kind, hit.velocity));
                }
            };
            if wrapped {
                let start_from = if self.last_drum_cursor_s < 0.0 {
                    0.0
                } else {
                    self.last_drum_cursor_s
                };
                collect(start_from, dur, self.last_drum_cursor_s < 0.0);
                collect(0.0, cursor, true);
            } else if self.last_drum_cursor_s < 0.0 {
                collect(prev_cursor, cursor, true);
            } else if cursor > self.last_drum_cursor_s {
                collect(self.last_drum_cursor_s, cursor, false);
            }
            self.last_drum_cursor_s = cursor;
        } else if !self.scrubbing {
            self.last_drum_cursor_s = cursor;
        }

        let selected = self.select_chord_notes(cursor, eff_rate, 8);
        if self.velocity_link == VelocityLinkMode::MusicToVelocity {
            let raw_velocity = if let Some(top) = selected.first() {
                let (min_p, max_p) = self
                    .current_track()
                    .map_or((48u8, 76u8), |t| (t.min_pitch, t.max_pitch));
                let span = f64::from(max_p.saturating_sub(min_p)).max(12.0);
                let pitch_norm = ((f64::from(top.pitch) - f64::from(min_p)) / span).clamp(0.0, 1.0);
                let vel_gain = (f64::from(top.velocity.max(20)) / 127.0).sqrt();
                let energy = 0.65 + 0.35 * vel_gain;
                let max_velocity = self.velocity_link_max_rad_s.clamp(0.1, 20.0);
                if self.velocity_link_bidirectional {
                    max_velocity * (pitch_norm * 2.0 - 1.0) * energy
                } else {
                    max_velocity * (0.2 + 0.8 * pitch_norm) * energy
                }
            } else {
                0.0
            };
            let alpha = 1.0 - (-dt / 0.06).exp();
            self.linked_velocity_rad_s += alpha * (raw_velocity - self.linked_velocity_rad_s);
            if raw_velocity == 0.0 && self.linked_velocity_rad_s.abs() < 1e-3 {
                self.linked_velocity_rad_s = 0.0;
            }
        } else {
            self.linked_velocity_rad_s = 0.0;
        }
        self.active_hz = selected
            .first()
            .map_or(0.0, |n| f64::from(self.pitch_to_hz(n.pitch)));
        let active_notes = selected
            .into_iter()
            .map(|n| (n.idx, self.shifted_pitch(n.pitch), n.velocity))
            .collect();
        Some(MidiPcmFrame {
            active_notes,
            drum_hits,
            drum_volume: self.drum_volume as f32,
            adsr,
        })
    }

    fn pitch_to_hz(&self, pitch: u8) -> f32 {
        let shifted = self.shifted_pitch(pitch);
        let hz = 440.0 * 2.0_f64.powf((f64::from(shifted) - 69.0) / 12.0);
        (hz as f32).clamp(20.0, 7900.0)
    }

    fn select_chord_notes(&self, cursor: f64, eff_rate: f64, max_poly: usize) -> Vec<ActiveNote> {
        let Some(tr) = self.current_track() else {
            return Vec::new();
        };

        let mut candidates: Vec<ActiveNote> = tr
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| cursor >= n.start_s && cursor < n.start_s + n.duration_s)
            .map(|(idx, n)| {
                let rem_s = if self.scrubbing {
                    f64::from(SOUND_LEASE_US) * 1e-6
                } else {
                    ((n.start_s + n.duration_s - cursor) / eff_rate.max(0.15)).max(0.008)
                };
                ActiveNote {
                    idx,
                    pitch: n.pitch,
                    velocity: n.velocity,
                    rem_s,
                    start_s: n.start_s,
                    role: VOICE_ROLE_HARMONY,
                }
            })
            .collect();

        if candidates.is_empty() {
            return candidates;
        }

        candidates.sort_by(|a, b| {
            a.pitch
                .cmp(&b.pitch)
                .then_with(|| {
                    self.voice_slots[..max_poly]
                        .contains(&Some(b.idx))
                        .cmp(&self.voice_slots[..max_poly].contains(&Some(a.idx)))
                })
                .then_with(|| b.velocity.cmp(&a.velocity))
                .then_with(|| b.start_s.total_cmp(&a.start_s))
                .then_with(|| a.idx.cmp(&b.idx))
        });
        candidates.dedup_by_key(|n| n.pitch);

        candidates.sort_by(|a, b| {
            b.pitch
                .cmp(&a.pitch)
                .then_with(|| b.start_s.total_cmp(&a.start_s))
                .then_with(|| a.idx.cmp(&b.idx))
        });

        let mut selected = if candidates.len() <= max_poly || max_poly <= 1 {
            candidates.truncate(max_poly);
            candidates
        } else {
            let mut chosen = Vec::with_capacity(max_poly);
            let melody = candidates[0];
            let bass = candidates[candidates.len() - 1];
            chosen.push(melody);
            chosen.push(bass);

            let mut used_pc: u16 = (1u16 << (melody.pitch % 12)) | (1u16 << (bass.pitch % 12));
            let mut pool: Vec<ActiveNote> = candidates[1..candidates.len() - 1].to_vec();

            while chosen.len() < max_poly && !pool.is_empty() {
                let best_pos = pool
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| {
                        let a_unique = (used_pc & (1u16 << (a.pitch % 12))) == 0;
                        let b_unique = (used_pc & (1u16 << (b.pitch % 12))) == 0;
                        let a_pinned = self.voice_slots[..max_poly].contains(&Some(a.idx));
                        let b_pinned = self.voice_slots[..max_poly].contains(&Some(b.idx));
                        a_unique
                            .cmp(&b_unique)
                            .then_with(|| a_pinned.cmp(&b_pinned))
                            .then_with(|| a.velocity.cmp(&b.velocity))
                            .then_with(|| a.start_s.total_cmp(&b.start_s))
                            .then_with(|| a.pitch.cmp(&b.pitch))
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let pick = pool.swap_remove(best_pos);
                used_pc |= 1u16 << (pick.pitch % 12);
                chosen.push(pick);
            }

            chosen.sort_by_key(|a| std::cmp::Reverse(a.pitch));
            chosen
        };

        if let Some(first) = selected.first_mut() {
            first.role = VOICE_ROLE_MELODY;
        }
        if selected.len() >= 2 {
            let top_pitch = selected[0].pitch;
            if let Some(last) = selected.last_mut()
                && (last.pitch < 60 || top_pitch.saturating_sub(last.pitch) >= 7)
            {
                last.role = VOICE_ROLE_BASS;
            }
        }
        selected
    }

    pub fn step_mailbox_sound(&mut self, dt_s: f64, current_limit_a: f64) -> Option<[f32; 5]> {
        self.step_mailbox_sound_with_velocity(dt_s, current_limit_a, None)
    }

    pub fn step_mailbox_sound_with_velocity(
        &mut self,
        dt_s: f64,
        current_limit_a: f64,
        actual_velocity_rad_s: Option<f64>,
    ) -> Option<[f32; 5]> {
        let max_a = current_limit_a.clamp(0.05, 50.0) as f32;
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.active_hz = 0.0;
            self.linked_velocity_rad_s = 0.0;
            self.reset_voices();
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }
        if !self.playing || self.paused {
            self.active_hz = 0.0;
            self.linked_velocity_rad_s = 0.0;
            self.pending_drum_frame = None;
            return None;
        }

        if let Some(drum_frame) = self.pending_drum_frame.take() {
            return Some(drum_frame);
        }

        if self.drums_dirty {
            self.rebuild_drums();
        }

        if self.settings_dirty && self.polyphony > 1 {
            self.settings_dirty = false;
            self.settings_refresh_s = 0.0;
            self.chord_dirty = true;
            let (_, eff_attack, eff_decay, eff_sustain, eff_release) =
                self.effective_sound_profile();
            let seq = self.next_seq() as f32;
            let packed_env = u32::from(eff_attack.max(2))
                | (u32::from(eff_decay.max(2)) << 8)
                | (u32::from(eff_release.max(4)) << 16);
            let peak = (self.effective_amplitude_a() as f32).clamp(0.0, max_a);
            return Some([
                seq,
                SOUND_SETTINGS_MAGIC,
                packed_env as f32,
                (eff_sustain as f32).clamp(0.0, 1.0),
                peak,
            ]);
        }

        let dur = self.duration_s();
        if dur <= 0.01 {
            self.stop();
            return None;
        }

        let dt = dt_s.clamp(0.0, 0.08);
        let max_poly = usize::from(self.polyphony).clamp(1, MAX_VOICES);
        let inj = self.injection_code();

        let eff_rate = if self.scrubbing {
            self.mono_stalled_silent = false;
            self.rate.clamp(0.25, 4.0)
        } else if self.velocity_link == VelocityLinkMode::VelocityToMusic {
            let raw_abs = actual_velocity_rad_s
                .filter(|v| v.is_finite())
                .map_or(0.0, f64::abs);
            let alpha = 1.0 - (-dt / 0.04).exp();
            self.filtered_abs_velocity_rad_s +=
                alpha * (raw_abs - self.filtered_abs_velocity_rad_s);
            let ref_velocity = self.velocity_link_ref_rad_s.clamp(0.1, 20.0);
            let deadband = (ref_velocity * 0.06).clamp(0.03, 0.25);
            if self.filtered_abs_velocity_rad_s < deadband {
                self.effective_rate = 0.0;
                self.linked_velocity_rad_s = 0.0;
                self.active_hz = 0.0;
                if max_poly <= 1 {
                    if !self.mono_stalled_silent {
                        self.mono_stalled_silent = true;
                        let seq = self.next_seq() as f32;
                        let magic = SOUND_WIRE_MAGIC + inj as f32;
                        return Some([seq, magic, 0.0, 0.0, 0.0]);
                    }
                    return None;
                }
                let had_active = self.voice_slots.iter().any(Option::is_some);
                if had_active {
                    self.voice_slots = [None; MAX_VOICES];
                    self.chord_dirty = false;
                    self.chord_refresh_s = 0.0;
                    let seq = self.next_seq();
                    return Some(pack_chord_frame(
                        seq,
                        inj,
                        0,
                        [PackedChordVoice::default(); MAX_VOICES],
                    ));
                }
                return None;
            }
            self.mono_stalled_silent = false;
            ((self.filtered_abs_velocity_rad_s / ref_velocity) * self.rate.clamp(0.25, 4.0))
                .clamp(0.15, 4.0)
        } else {
            self.mono_stalled_silent = false;
            self.filtered_abs_velocity_rad_s = 0.0;
            self.rate.clamp(0.25, 4.0)
        };
        self.effective_rate = eff_rate;

        let prev_cursor = self.position_s;
        let mut wrapped = false;
        if !self.scrubbing {
            self.position_s += dt * eff_rate;
        }
        let stop_at = self.clip_end_s.map_or(dur, |e| e.min(dur));
        if self.position_s >= stop_at {
            if self.clip_end_s.is_none() && self.loop_enabled {
                self.position_s %= dur;
                self.voice_slots = [None; MAX_VOICES];
                self.chord_dirty = true;
                wrapped = true;
            } else {
                self.stop();
                self.stop_pulse_pending = false;
                let seq = self.next_seq() as f32;
                let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
                return Some([seq, magic, 0.0, 0.0, 0.0]);
            }
        }

        let cursor = self.position_s;
        let base_amp = self.effective_amplitude_a().clamp(0.0, f64::from(max_a));
        let drum_frame = if !self.scrubbing
            && self.drum_mode != DrumMode::Off
            && self.drum_volume > 1e-4
            && base_amp > 1e-4
            && !self.drum_cache.is_empty()
        {
            let mut trigger = PackedDrumTrigger::default();
            let mut collect_range = |lo: f64, hi: f64, inclusive_lo: bool| {
                let start = self.drum_cache.partition_point(|h| {
                    if inclusive_lo {
                        h.start_s < lo
                    } else {
                        h.start_s <= lo
                    }
                });
                for hit in &self.drum_cache[start..] {
                    if hit.start_s > hi {
                        break;
                    }
                    let mut scaled = *hit;
                    if !self.tone.is_neutral() {
                        let band = match hit.kind {
                            DrumKind::Kick | DrumKind::LowTom => 0,
                            DrumKind::Snare | DrumKind::Clap | DrumKind::HighTom => 1,
                            DrumKind::ClosedHat | DrumKind::OpenHat | DrumKind::Rimshot => 2,
                        };
                        let g = self.tone.drum_band_gain(band);
                        scaled.velocity =
                            ((f64::from(hit.velocity) * g).round() as u32).clamp(1, 127) as u8;
                    }
                    trigger.merge_hit(scaled);
                }
            };
            if wrapped {
                let start_from = if self.last_drum_cursor_s < 0.0 {
                    0.0
                } else {
                    self.last_drum_cursor_s
                };
                collect_range(start_from, dur, self.last_drum_cursor_s < 0.0);
                collect_range(0.0, cursor, true);
            } else if self.last_drum_cursor_s < 0.0 {
                collect_range(prev_cursor, cursor, true);
            } else if cursor > self.last_drum_cursor_s {
                collect_range(self.last_drum_cursor_s, cursor, false);
            }
            self.last_drum_cursor_s = cursor;
            if !trigger.is_empty() {
                self.drum_trigger_id = self.drum_trigger_id.wrapping_add(1).max(1);
                let drum_peak = ((base_amp * self.drum_volume) as f32).clamp(0.0, max_a);
                let seq = self.next_seq();
                Some(pack_drum_frame(
                    seq,
                    inj,
                    trigger,
                    self.drum_duck_pct,
                    self.drum_trigger_id,
                    drum_peak,
                ))
            } else {
                None
            }
        } else {
            if !self.scrubbing {
                self.last_drum_cursor_s = cursor;
            }
            None
        };

        let active_notes = self.select_chord_notes(cursor, eff_rate, max_poly);

        if self.velocity_link == VelocityLinkMode::MusicToVelocity {
            let raw_velocity = if let Some(top) = active_notes.first() {
                let (min_p, max_p) = self
                    .current_track()
                    .map_or((48u8, 76u8), |t| (t.min_pitch, t.max_pitch));
                let span = f64::from(max_p.saturating_sub(min_p)).max(12.0);
                let pitch_norm = ((f64::from(top.pitch) - f64::from(min_p)) / span).clamp(0.0, 1.0);
                let vel_gain = (f64::from(top.velocity.max(20)) / 127.0).sqrt();
                let energy = 0.65 + 0.35 * vel_gain;
                let max_velocity = self.velocity_link_max_rad_s.clamp(0.1, 20.0);
                if self.velocity_link_bidirectional {
                    max_velocity * (pitch_norm * 2.0 - 1.0) * energy
                } else {
                    max_velocity * (0.2 + 0.8 * pitch_norm) * energy
                }
            } else {
                0.0
            };
            let alpha = 1.0 - (-dt / 0.06).exp();
            self.linked_velocity_rad_s += alpha * (raw_velocity - self.linked_velocity_rad_s);
            if raw_velocity == 0.0 && self.linked_velocity_rad_s.abs() < 1e-3 {
                self.linked_velocity_rad_s = 0.0;
            }
        } else {
            self.linked_velocity_rad_s = 0.0;
        }

        if max_poly <= 1 {
            self.reset_voices();
            self.last_drum_cursor_s = cursor;
            let mono_frame = if active_notes.is_empty() {
                self.active_hz = 0.0;
                let seq = self.next_seq() as f32;
                let magic = SOUND_WIRE_MAGIC + inj as f32;
                [seq, magic, 0.0, 0.0, 0.0]
            } else {
                let top = active_notes[0];
                let hz = self.pitch_to_hz(top.pitch);
                self.active_hz = f64::from(hz);
                let vel_gain = 0.48 + 0.52 * (f64::from(top.velocity.max(20)) / 127.0).sqrt();
                let eq_scale = if self.tone.is_neutral() {
                    1.0
                } else {
                    self.tone.midi_freq_gain(f64::from(hz)).clamp(0.35, 1.0)
                };
                let amp = ((base_amp * vel_gain * eq_scale) as f32).clamp(0.0, max_a);
                let dur_us =
                    ((top.rem_s * 1_000_000.0).round() as u32).clamp(15_000, SOUND_LEASE_US);
                let seq = self.next_seq() as f32;
                [seq, SOUND_WIRE_MAGIC + inj as f32, hz, amp, dur_us as f32]
            };
            if let Some(df) = drum_frame {
                self.pending_drum_frame = Some(df);
            }
            return Some(mono_frame);
        }

        let mut slots_changed = false;
        for (s, slot) in self.voice_slots.iter_mut().enumerate().take(MAX_VOICES) {
            if let Some(old_idx) = *slot
                && (s >= max_poly || !active_notes.iter().any(|n| n.idx == old_idx))
            {
                *slot = None;
                slots_changed = true;
            }
        }
        for note in &active_notes {
            if !self.voice_slots[..max_poly].contains(&Some(note.idx))
                && let Some(free) = (0..max_poly).find(|&s| self.voice_slots[s].is_none())
            {
                self.voice_slots[free] = Some(note.idx);
                self.voice_gen[free] = (self.voice_gen[free] % 7) + 1;
                slots_changed = true;
            }
        }

        self.active_hz = active_notes
            .first()
            .map_or(0.0, |n| f64::from(self.pitch_to_hz(n.pitch)));

        self.chord_refresh_s += dt;
        self.settings_refresh_s += dt;
        if self.settings_refresh_s >= 0.45 && self.polyphony > 1 {
            self.settings_refresh_s = 0.0;
            self.settings_dirty = true;
        }
        let has_active = self.voice_slots[..max_poly].iter().any(Option::is_some);
        if !slots_changed && !self.chord_dirty && (!has_active || self.chord_refresh_s < 0.036) {
            return drum_frame;
        }
        self.chord_dirty = false;
        self.chord_refresh_s = 0.0;

        let mut weights = [0.0_f64; MAX_VOICES];
        let mut sum_sq = 0.0_f64;
        let mut max_rem_s = 0.0_f64;
        let eq_neutral = self.tone.is_neutral();
        for s in 0..max_poly {
            if let Some(idx) = self.voice_slots[s]
                && let Some(note) = active_notes.iter().find(|n| n.idx == idx)
            {
                let role_w = match note.role {
                    VOICE_ROLE_MELODY => 1.18,
                    VOICE_ROLE_BASS => 1.02,
                    VOICE_ROLE_ACCENT => 1.22,
                    _ => 0.82,
                };
                let vel_gain = 0.48 + 0.52 * (f64::from(note.velocity.max(20)) / 127.0).sqrt();
                let eq_gain = if eq_neutral {
                    1.0
                } else {
                    self.tone
                        .midi_freq_gain(f64::from(self.pitch_to_hz(note.pitch)))
                        .clamp(0.35, 2.2)
                };
                let w = role_w * vel_gain * eq_gain;
                weights[s] = w;
                sum_sq += w * w;
                if note.rem_s > max_rem_s {
                    max_rem_s = note.rem_s;
                }
            }
        }
        let rms_norm = sum_sq.sqrt().max(0.85);

        let mut packed = [PackedChordVoice::default(); MAX_VOICES];
        for s in 0..max_poly {
            if let Some(idx) = self.voice_slots[s]
                && let Some(note) = active_notes.iter().find(|n| n.idx == idx)
            {
                let frac = (weights[s] / rms_norm).clamp(0.0, 1.0);
                let amp6 = if base_amp <= 0.0 {
                    0
                } else {
                    ((frac * 63.0).round() as u8).clamp(1, 63)
                };
                packed[s] = PackedChordVoice {
                    pitch: self.shifted_pitch_mailbox(note.pitch),
                    amp6,
                    gen3: self.voice_gen[s].clamp(1, 7),
                    role: note.role & 3,
                };
            }
        }

        let lease_us = if has_active {
            ((max_rem_s * 1_000_000.0).round() as u32).clamp(24_000, SOUND_LEASE_US)
        } else {
            0
        };
        let seq = self.next_seq();
        if let Some(df) = drum_frame {
            self.pending_drum_frame = Some(df);
        }
        Some(pack_chord_frame(seq, inj, lease_us, packed))
    }

    pub fn is_live_active(&self) -> bool {
        self.live_active || self.live_notes.iter().any(Option::is_some)
    }

    pub fn has_live_urgent(&self) -> bool {
        self.live_dirty || (self.live_active && self.settings_dirty)
    }

    pub fn live_note_on(&mut self, pitch: u8, velocity: u8) {
        let p = pitch.clamp(21, 108);
        let vel = velocity.clamp(1, 127);
        self.live_order = self.live_order.wrapping_add(1);
        let slot = if let Some(idx) = self
            .live_notes
            .iter()
            .position(|s| matches!(s, Some(v) if v.pitch == p))
        {
            idx
        } else if let Some(free) = self.live_notes.iter().position(Option::is_none) {
            free
        } else if let Some(fading_idx) = self
            .live_notes
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| s.and_then(|v| v.fade_age_s.map(|age| (idx, age))))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
        {
            fading_idx
        } else {
            self.live_notes
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.map_or(0, |v| v.order))
                .map_or(0, |(idx, _)| idx)
        };
        self.live_notes[slot] = Some(LiveVoiceSlot {
            pitch: p,
            velocity: vel,
            order: self.live_order,
            fade_age_s: None,
        });
        self.live_gen[slot] = (self.live_gen[slot] % 7) + 1;
        if !self.live_active {
            self.settings_dirty = true;
            self.live_refresh_s = 0.0;
        }
        self.live_active = true;
        self.live_dirty = true;
    }

    pub fn live_note_off(&mut self, pitch: u8) {
        self.live_note_off_with_sustain(pitch, false);
    }

    pub fn live_note_off_with_sustain(&mut self, pitch: u8, sustain_fade: bool) {
        let p = pitch.clamp(21, 108);
        let mut changed = false;
        for slot in &mut self.live_notes {
            if let Some(v) = slot
                && v.pitch == p
            {
                if sustain_fade {
                    if v.fade_age_s.is_none() {
                        v.fade_age_s = Some(0.0);
                        changed = true;
                    }
                } else {
                    *slot = None;
                    changed = true;
                }
            }
        }
        if changed {
            self.live_dirty = true;
        }
    }

    pub fn live_dampen_fading(&mut self) {
        let mut changed = false;
        for slot in &mut self.live_notes {
            if matches!(slot, Some(v) if v.fade_age_s.is_some()) {
                *slot = None;
                changed = true;
            }
        }
        if changed {
            self.live_dirty = true;
        }
    }

    pub fn live_all_off(&mut self) {
        let had = self.live_notes.iter().any(Option::is_some);
        self.live_notes = [None; MAX_VOICES];
        if had || self.live_active {
            self.live_dirty = true;
            self.stop_pulse_pending = true;
            self.live_active = false;
            self.active_hz = 0.0;
        }
    }

    pub fn step_live_mailbox_sound(&mut self, dt_s: f64, current_limit_a: f64) -> Option<[f32; 5]> {
        if !self.live_active && !self.live_dirty {
            return None;
        }
        let max_a = current_limit_a.max(0.05) as f32;
        if self.settings_dirty {
            self.settings_dirty = false;
            self.settings_refresh_s = 0.0;
            self.live_dirty = true;
            let (_, eff_attack, eff_decay, eff_sustain, eff_release) =
                self.effective_sound_profile();
            let seq = self.next_seq() as f32;
            let packed_env = u32::from(eff_attack.clamp(2, 24))
                | (u32::from(eff_decay.max(20)) << 8)
                | (u32::from(eff_release.max(22)) << 16);
            let peak = (self.effective_amplitude_a() as f32).clamp(0.0, max_a);
            return Some([
                seq,
                SOUND_SETTINGS_MAGIC,
                packed_env as f32,
                (eff_sustain as f32).clamp(0.0, 1.0),
                peak,
            ]);
        }

        let dt = dt_s.clamp(0.0, 0.08);
        self.live_refresh_s += dt;
        self.settings_refresh_s += dt;
        if self.settings_refresh_s >= 0.45 {
            self.settings_refresh_s = 0.0;
            self.settings_dirty = true;
        }

        let mut any_fading = false;
        for slot in &mut self.live_notes {
            if let Some(v) = slot
                && let Some(age) = &mut v.fade_age_s
            {
                *age += dt;
                if *age >= LIVE_SUSTAIN_FADE_S {
                    *slot = None;
                    self.live_dirty = true;
                } else {
                    any_fading = true;
                }
            }
        }

        let has_active = self.live_notes.iter().any(Option::is_some);
        let refresh_period = if any_fading { 0.024 } else { 0.036 };
        if !self.live_dirty && (!has_active || self.live_refresh_s < refresh_period) {
            return None;
        }
        self.live_dirty = false;
        self.live_refresh_s = 0.0;

        let base_amp = self.effective_amplitude_a().clamp(0.0, f64::from(max_a));
        let live_harmonics = !self.tone.has(SoundEffect::Radio)
            || self.tone.has(SoundEffect::Overdrive)
            || self.tone.has(SoundEffect::Retro);
        let inj = self.axis_mode.injection_bits() | (u32::from(live_harmonics) << 1);

        let mut min_p = u8::MAX;
        let mut max_p = 0u8;
        let mut count = 0usize;
        for slot in self.live_notes.into_iter().flatten() {
            min_p = min_p.min(slot.pitch);
            max_p = max_p.max(slot.pitch);
            count += 1;
        }

        let mut weights = [0.0_f64; MAX_VOICES];
        let mut sum_sq = 0.0_f64;
        let eq_neutral = self.tone.is_neutral();
        for (s, slot) in self.live_notes.iter().enumerate() {
            if let Some(v) = *slot {
                let role_w = if v.pitch == max_p {
                    1.15
                } else if count > 1 && v.pitch == min_p {
                    1.02
                } else {
                    0.86
                };
                let vel_gain = 0.48 + 0.52 * (f64::from(v.velocity.max(20)) / 127.0).sqrt();
                let eq_gain = if eq_neutral {
                    1.0
                } else {
                    self.tone
                        .midi_freq_gain(f64::from(self.pitch_to_hz(v.pitch)))
                        .clamp(0.35, 2.2)
                };
                let fade_gain = v
                    .fade_age_s
                    .map_or(1.0, |age| (-age / LIVE_SUSTAIN_TAU_S).exp().clamp(0.0, 1.0));
                let w = role_w * vel_gain * eq_gain * fade_gain;
                weights[s] = w;
                sum_sq += w * w;
            }
        }
        let rms_norm = sum_sq.sqrt().max(1.0);

        let mut packed = [PackedChordVoice::default(); MAX_VOICES];
        let mut audible_count = 0usize;
        let mut highest_audible = 0u8;
        for s in 0..MAX_VOICES {
            if let Some(v) = self.live_notes[s] {
                let frac = (weights[s] / rms_norm).clamp(0.0, 1.0);
                let amp6 = if base_amp <= 0.0 {
                    0
                } else if v.fade_age_s.is_some() {
                    let q = (frac * 63.0).round() as u8;
                    if q == 0 {
                        self.live_notes[s] = None;
                        0
                    } else {
                        q.min(63)
                    }
                } else {
                    ((frac * 63.0).round() as u8).clamp(1, 63)
                };
                if amp6 > 0 {
                    audible_count += 1;
                    highest_audible = highest_audible.max(v.pitch);
                    let role = if v.pitch == max_p {
                        VOICE_ROLE_MELODY
                    } else if count > 1 && v.pitch == min_p {
                        VOICE_ROLE_BASS
                    } else {
                        VOICE_ROLE_HARMONY
                    };
                    let shifted = (i32::from(self.shifted_pitch(v.pitch))
                        + i32::from(self.tone.voice_pitch_st))
                    .clamp(12, 118) as u8;
                    packed[s] = PackedChordVoice {
                        pitch: shifted,
                        amp6,
                        gen3: self.live_gen[s].clamp(1, 7),
                        role,
                    };
                }
            }
        }

        let still_active = audible_count > 0;
        self.active_hz = if still_active {
            f64::from(self.pitch_to_hz(highest_audible))
        } else {
            self.live_active = false;
            0.0
        };

        let lease_us = if still_active { SOUND_LEASE_US } else { 0 };
        let seq = self.next_seq();
        Some(pack_chord_frame(seq, inj, lease_us, packed))
    }
}
