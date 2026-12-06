use midly::{Format, MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use std::{collections::BTreeMap, sync::Arc};

pub const CAPABILITY: u32 = 1 << 22;
pub const WIRE_MAGIC: f32 = 13977066.0;
pub const LEASE_US: u32 = 100_000;
pub const UPDATE_HZ: f64 = 500.0;
pub const VOICES: usize = 4;
mod synthesis;
pub use synthesis::{Synthesis, EQUALIZER_HZ};
const MAX_DURATION_US: u64 = 24 * 60 * 60 * 1_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Injection {
    pub torque_axis: bool,
    pub harmonics: bool,
}

impl Injection {
    pub fn code(self) -> u8 { self.torque_axis as u8 | ((self.harmonics as u8) << 1) }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Tone {
    pub voice: u8,
    pub note_id: u16,
    pub polyphonic: bool,
    pub synthesis: Option<Synthesis>,
    pub injection: Injection,
    pub sequence: u32,
    pub frequency_hz: f32,
    pub amplitude_a: f32,
    pub duration_us: u32,
}

impl Tone {
    pub fn validate(self) -> Result<(), String> {
        if let Some(settings) = self.synthesis { settings.validate()?; }
        if self.voice >= VOICES as u8 || self.note_id > 1023 || self.sequence > 16_777_215 || !self.frequency_hz.is_finite()
            || !(0.0..=8000.0).contains(&self.frequency_hz)
            || !self.amplitude_a.is_finite() || self.amplitude_a < 0.0
            || self.duration_us > LEASE_US
            || self.synthesis.is_none() && self.amplitude_a > 0.0 && (self.frequency_hz < 8.0 || self.duration_us == 0)
        { return Err("MIDI 指令超出范围。".into()); }
        Ok(())
    }

    pub fn write_values(self, values: &mut [f32; 15]) -> Result<(), String> {
        self.validate()?;
        values[10] = self.sequence as f32;
        if let Some(settings) = self.synthesis {
            values[11] = 14_070_000.0;
            values[12] = settings.packed_envelope() as f32;
            values[13] = settings.sustain;
            values[14] = self.amplitude_a;
            return Ok(());
        }
        values[11] = if self.polyphonic {
            14_000_000.0 + (self.note_id as u32 * 16 + self.voice as u32 * 4 + self.injection.code() as u32) as f32
        } else { WIRE_MAGIC + self.injection.code() as f32 };
        values[12] = self.frequency_hz;
        values[13] = self.amplitude_a;
        values[14] = self.duration_us as f32;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub note_id: u16,
    pub start_us: u64,
    pub end_us: u64,
    pub frequency_hz: f32,
    pub velocity: f32,
}

#[derive(Clone, Debug)]
pub struct PianoNote {
    pub start_us: u64,
    pub end_us: u64,
    pub velocity: u8,
}

#[derive(Clone, Debug)]
pub struct PianoLane {
    pub key: u8,
    pub notes: Arc<[PianoNote]>,
    pub end_index: Arc<[u64]>,
}

impl PianoLane {
    pub fn visible(&self, start_us: u64, end_us: u64) -> impl Iterator<Item = &PianoNote> {
        let first = self.end_index.partition_point(|end| *end <= start_us);
        self.notes[first..].iter().take_while(move |note| note.start_us < end_us)
            .filter(move |note| note.end_us > start_us)
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub name: String,
    pub notes: usize,
    pub duration_us: u64,
    pub segments: Arc<[Segment]>,
    pub voices: [Arc<[Segment]>; VOICES],
    pub piano: Arc<[PianoLane]>,
    pub frequency_range: [f32; 2],
}

impl Track {
    pub fn validate_transpose(&self, transpose: i8) -> Result<(), String> {
        let ratio = 2.0f32.powf(transpose as f32 / 12.0);
        if !(-48..=48).contains(&transpose) || self.frequency_range.iter()
            .any(|hz| !hz.is_finite() || !(8.0..=8000.0).contains(&(*hz * ratio)))
        { return Err("音调超出可播放范围。".into()); }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Song {
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug)]
pub struct Playback {
    pub synthesis: Synthesis,
    pub injection: Injection,
    pub name: String,
    pub track: Track,
    pub amplitude_a: f32,
    pub transpose: i8,
    pub rate: f64,
    pub volume: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub injection: Injection,
    pub name: String,
    pub elapsed_us: u64,
    pub duration_us: u64,
    pub frequency_hz: f32,
    pub amplitude_a: f32,
    pub paused: bool,
    pub rate: f64,
    pub volume: f32,
    pub transpose: i8,
}

impl Playback {
    pub fn set_transpose(&mut self, transpose: i8) -> Result<(), String> {
        self.track.validate_transpose(transpose)?;
        self.transpose = transpose;
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        self.synthesis.validate()?;
        self.track.validate_transpose(self.transpose)?;
        if !self.amplitude_a.is_finite() || self.amplitude_a < 0.0
            || self.amplitude_a == 0.0 || !(-48..=48).contains(&self.transpose)
            || !self.rate.is_finite() || !(0.25..=4.0).contains(&self.rate)
            || !self.volume.is_finite() || !(0.0..=1.0).contains(&self.volume)
            || self.track.segments.is_empty() || self.track.duration_us > MAX_DURATION_US
        { return Err("请选择有音符的轨道，幅值应为大于 0 的有限数值。".into()); }
        let ratio = 2.0f32.powf(self.transpose as f32 / 12.0);
        let mut previous = 0;
        for segment in self.track.segments.iter() {
            let hz = segment.frequency_hz * ratio;
            if !hz.is_finite() || !(8.0..=8000.0).contains(&hz)
                || !segment.velocity.is_finite() || !(0.0..=1.0).contains(&segment.velocity)
                || segment.start_us < previous || segment.end_us <= segment.start_us
                || segment.end_us > self.track.duration_us
            { return Err("轨道频率或时序超出范围，请调整移调。".into()); }
            previous = segment.end_us;
        }
        Ok(())
    }

    pub fn duration_us(&self) -> u64 {
        self.track.duration_us + ((self.synthesis.release_ms as f64 + 40.0) * 1000.0 * self.rate).ceil() as u64
    }

    pub fn packet_at(&self, elapsed_us: u64, packet: usize) -> Option<Tone> {
        if elapsed_us >= self.duration_us() { return None; }
        let slot = packet % (VOICES + 1);
        if slot == 0 {
            return Some(Tone { synthesis: Some(self.synthesis), amplitude_a: self.amplitude_a * self.volume,
                ..Default::default() });
        }
        let slot = slot - 1;
        let mut tone = Tone { injection: self.injection, voice: slot as u8, polyphonic: true, ..Default::default() };
        if slot >= self.synthesis.polyphony as usize { return Some(tone); }
        let segments = if self.synthesis.polyphony == 1 { &self.track.segments } else { &self.track.voices[slot] };
        let index = segments.partition_point(|segment| segment.end_us <= elapsed_us);
        if let Some(segment) = segments.get(index).filter(|s| s.start_us <= elapsed_us) {
            tone.frequency_hz = segment.frequency_hz * 2.0f32.powf(self.transpose as f32 / 12.0);
            tone.amplitude_a = self.amplitude_a * self.volume *
                (segment.velocity * self.synthesis.gain(tone.frequency_hz)).min(1.0);
            tone.note_id = segment.note_id;
            tone.duration_us = (((segment.end_us - elapsed_us) as f64 / self.rate).ceil() as u64)
                .min(LEASE_US as u64) as u32;
        }
        Some(tone)
    }

    pub fn tone_at(&self, elapsed_us: u64) -> Option<Tone> {
        if elapsed_us >= self.track.duration_us { return None; }
        let index = self.track.segments.partition_point(|segment| segment.end_us <= elapsed_us);
        let Some(segment) = self.track.segments.get(index).filter(|segment| segment.start_us <= elapsed_us)
        else { return Some(Tone::default()); };
        Some(Tone {
            injection: self.injection,
            sequence: index as u32 + 1,
            frequency_hz: segment.frequency_hz * 2.0f32.powf(self.transpose as f32 / 12.0),
            amplitude_a: self.amplitude_a * segment.velocity * self.volume,
            duration_us: (((segment.end_us - elapsed_us) as f64 / self.rate).ceil() as u64).min(LEASE_US as u64) as u32,
            ..Default::default()
        })
    }
}

#[derive(Clone, Copy)]
struct Note { velocity: u8, held: bool, start_us: u64, id: u16, slot: usize }

fn append_segment(segments: &mut Vec<Segment>, next: Segment) {
    if let Some(last) = segments.last_mut().filter(|s| s.end_us == next.start_us && s.note_id == next.note_id
        && s.frequency_hz == next.frequency_hz && s.velocity == next.velocity) {
        last.end_us = next.end_us;
    } else { segments.push(next); }
}

fn finish_note(lanes: &mut [Vec<PianoNote>; 128], channel: u8, key: u8, note: Note, end_us: u64) {
    if channel != 9 && end_us > note.start_us {
        lanes[key as usize].push(PianoNote { start_us: note.start_us, end_us, velocity: note.velocity });
    }
}

fn duration(ticks: u64, tempo: u32, timing: Timing) -> Result<f64, String> {
    let us = match timing {
        Timing::Metrical(division) if division.as_int() > 0 => ticks as f64 * tempo as f64 / division.as_int() as f64,
        Timing::Timecode(fps, subframe) if subframe > 0 => ticks as f64 * 1_000_000.0 / (fps.as_f32() as f64 * subframe as f64),
        _ => return Err("MIDI 时基无效。".into()),
    };
    if !us.is_finite() || us > MAX_DURATION_US as f64 { return Err("MIDI 时长超过 24 小时。".into()); }
    Ok(us)
}

fn track_title(bytes: &[u8]) -> String {
    let text = if let Some((encoding, prefix)) = encoding_rs::Encoding::for_bom(bytes) {
        encoding.decode_without_bom_handling_and_without_replacement(&bytes[prefix..])
    } else {
        encoding_rs::UTF_8.decode_without_bom_handling_and_without_replacement(bytes)
            .or_else(|| encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(bytes))
    };
    text.map(|text| text.chars().filter(|c| !c.is_control()).take(128).collect::<String>())
        .unwrap_or_default().trim().to_owned()
}

impl Song {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 16 * 1024 * 1024 { return Err("MIDI 文件超过 16 MiB。".into()); }
        let smf = Smf::parse(bytes).map_err(|error| format!("MIDI 文件无效：{error}"))?;
        if smf.tracks.len() > 256 || smf.tracks.iter().map(Vec::len).sum::<usize>() > 1_000_000 {
            return Err("MIDI 轨道或事件过多。".into());
        }
        let mut tracks = Vec::new();
        let mut shared_tempo = Vec::new();
        if smf.header.format == Format::Parallel {
            let mut ticks = 0u64;
            for event in smf.tracks.first().into_iter().flatten() {
                ticks += event.delta.as_int() as u64;
                if let TrackEventKind::Meta(MetaMessage::Tempo(tempo)) = event.kind {
                    shared_tempo.push((ticks, tempo.as_int()));
                }
            }
        }
        for (index, track) in smf.tracks.iter().enumerate() {
            let mut events = Vec::with_capacity(track.len() + shared_tempo.len());
            let mut ticks = 0u64;
            let mut name = format!("轨道 {}", index + 1);
            let mut notes = 0;
            for event in track {
                ticks = ticks.checked_add(event.delta.as_int() as u64).ok_or("MIDI 时间溢出。")?;
                match event.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(text)) => {
                        let title = track_title(text);
                        if !title.is_empty() { name = format!("{} · {}", index + 1, title); }
                    }
                    TrackEventKind::Midi { message: MidiMessage::NoteOn { vel, .. }, .. } if vel.as_int() > 0 => notes += 1,
                    _ => {}
                }
                if smf.header.format == Format::Parallel && matches!(event.kind, TrackEventKind::Meta(MetaMessage::Tempo(_))) { continue; }
                events.push((ticks, event.kind));
            }
            if notes == 0 { continue; }
            events.extend(shared_tempo.iter().filter(|(tick, _)| *tick <= ticks).map(|(tick, tempo)| (*tick, TrackEventKind::Meta(MetaMessage::Tempo((*tempo).into())))));
            events.sort_by_key(|(tick, kind)| (*tick, !matches!(kind, TrackEventKind::Meta(MetaMessage::Tempo(_)))));
            let mut active: BTreeMap<(u8, u8), Note> = BTreeMap::new();
            let mut lanes: [Vec<PianoNote>; 128] = std::array::from_fn(|_| Vec::new());
            let mut sustain = [false; 16];
            let mut bend = [0.0f32; 16];
            let mut volume = [1.0f32; 16];
            let mut expression = [1.0f32; 16];
            let mut segments: Vec<Segment> = Vec::new();
            let mut voices: [Vec<Segment>; VOICES] = std::array::from_fn(|_| Vec::new());
            let mut note_id = 0u16;
            let mut previous_tick = 0;
            let mut time_us = 0.0;
            let mut tempo = 500_000;
            for (tick, kind) in events {
                let next_us = time_us + duration(tick - previous_tick, tempo, smf.header.timing)?;
                if next_us > MAX_DURATION_US as f64 { return Err("MIDI 时长超过 24 小时。".into()); }
                if next_us.round() > time_us.round() {
                    let start_us = time_us.round() as u64;
                    let end_us = next_us.round() as u64;
                    let highest = active.iter().filter(|((channel, _), _)| *channel != 9)
                        .max_by_key(|((_, key), _)| *key).map(|(key, _)| *key);
                    for (&(channel, key), note) in active.iter().filter(|((channel, _), _)| *channel != 9) {
                        let channel_index = channel as usize;
                        let hz = 440.0 * 2.0f32.powf((key as f32 - 69.0 + bend[channel_index]) / 12.0);
                        let velocity = note.velocity as f32 / 127.0 * volume[channel_index] * expression[channel_index];
                        let segment = Segment { note_id: note.id, start_us, end_us, frequency_hz: hz, velocity };
                        if note.slot < VOICES { append_segment(&mut voices[note.slot], segment); }
                        if highest == Some((channel, key)) { append_segment(&mut segments, segment); }
                    }
                }
                time_us = next_us;
                previous_tick = tick;
                match kind {
                    TrackEventKind::Meta(MetaMessage::Tempo(value)) => {
                        tempo = value.as_int();
                        if tempo == 0 { return Err("MIDI 速度无效。".into()); }
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let channel = channel.as_int();
                        match message {
                            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                                let slot = if channel == 9 { VOICES } else {
                                    let slot = (0..VOICES).find(|slot| !active.values().any(|n| n.slot == *slot))
                                        .unwrap_or_else(|| active.values().filter(|n| n.slot < VOICES)
                                            .min_by_key(|n| (n.velocity, n.start_us)).map_or(0, |n| n.slot));
                                    for note in active.values_mut().filter(|n| n.slot == slot) { note.slot = VOICES; }
                                    slot
                                };
                                note_id = (note_id + 1) & 1023;
                                if let Some(old) = active.insert((channel, key.as_int()), Note {
                                    velocity: vel.as_int(), held: true, start_us: time_us.round() as u64, id: note_id, slot,
                                }) {
                                    finish_note(&mut lanes, channel, key.as_int(), old, time_us.round() as u64);
                                }
                            }
                            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                                let key = (channel, key.as_int());
                                if sustain[channel as usize] {
                                    if let Some(note) = active.get_mut(&key) { note.held = false; }
                                } else if let Some(note) = active.remove(&key) {
                                    finish_note(&mut lanes, key.0, key.1, note, time_us.round() as u64);
                                }
                            }
                            MidiMessage::PitchBend { bend: value } => bend[channel as usize] = value.as_f32() * 2.0,
                            MidiMessage::Controller { controller, value } => match controller.as_int() {
                                7 => volume[channel as usize] = value.as_int() as f32 / 127.0,
                                11 => expression[channel as usize] = value.as_int() as f32 / 127.0,
                                64 => {
                                    sustain[channel as usize] = value.as_int() >= 64;
                                    if !sustain[channel as usize] {
                                        active.retain(|&(c, key), note| {
                                            let keep = c != channel || note.held;
                                            if !keep { finish_note(&mut lanes, c, key, *note, time_us.round() as u64); }
                                            keep
                                        });
                                    }
                                }
                                120 | 123 => active.retain(|&(c, key), note| {
                                    if c == channel { finish_note(&mut lanes, c, key, *note, time_us.round() as u64); }
                                    c != channel
                                }),
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            let frequency_range = voices.iter().flat_map(|v| v.iter()).chain(segments.iter()).fold([f32::INFINITY, 0.0f32], |bounds, segment|
                [bounds[0].min(segment.frequency_hz), bounds[1].max(segment.frequency_hz)]);
            for ((channel, key), note) in active {
                finish_note(&mut lanes, channel, key, note, time_us.round() as u64);
            }
            let piano = lanes.into_iter().enumerate().filter(|(_, notes)| !notes.is_empty())
                .map(|(key, mut notes)| {
                    notes.sort_by_key(|note| note.start_us);
                    let mut end = 0;
                    let end_index = notes.iter().map(|note| { end = end.max(note.end_us); end }).collect::<Vec<_>>();
                    PianoLane { key: key as u8, notes: notes.into(), end_index: end_index.into() }
                }).collect::<Vec<_>>().into();
            tracks.push(Track { name, notes, duration_us: time_us.round() as u64, segments: segments.into(), voices: voices.map(Into::into), piano, frequency_range });
        }
        if !tracks.iter().any(|track| !track.segments.is_empty()) { return Err("MIDI 中没有可播放的旋律轨道。".into()); }
        Ok(Self { tracks })
    }
}
