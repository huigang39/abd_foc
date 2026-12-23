use super::audio::AudioOutput;
use super::synth::{LocalPlaybackState, MidiSynth, SynthDrumHit, SynthNote, SynthParams};
use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

type SongCacheKey = (String, usize, usize, u64);
type DrumCacheKey = (String, String, usize);

#[derive(Clone)]
pub(super) struct LocalMidi {
    pub state: Signal<LocalPlaybackState>,
    synth: Arc<Mutex<MidiSynth>>,
    output: Rc<RefCell<Option<AudioOutput>>>,
    song_key: Rc<RefCell<Option<SongCacheKey>>>,
    drum_key: Rc<RefCell<Option<DrumCacheKey>>>,
    audio_key: Rc<RefCell<Option<String>>>,
    ticker_active: Rc<std::cell::Cell<bool>>,
}

impl LocalMidi {
    fn new() -> Self {
        Self {
            state: signal(LocalPlaybackState::default()),
            synth: Arc::new(Mutex::new(MidiSynth::default())),
            output: Rc::new(RefCell::new(None)),
            song_key: Rc::new(RefCell::new(None)),
            drum_key: Rc::new(RefCell::new(None)),
            audio_key: Rc::new(RefCell::new(None)),
            ticker_active: Rc::new(std::cell::Cell::new(false)),
        }
    }

    pub(super) fn get(ctx: &StudioCtx) -> Self {
        ctx.app_owner.run(|| {
            if let Some(existing) = use_context::<Self>() {
                return existing;
            }
            let created = Self::new();
            provide_context(created.clone());
            created
        })
    }

    pub(super) fn bind(ctx: &StudioCtx) {
        let fast = ctx.link_fast;
        let full = ctx.link_full;
        ctx.app_owner.run(|| {
            let local = Self::new();
            provide_context(local.clone());

            let local_fast = local.clone();
            effect(move || {
                let f = fast.get();
                if f["connected"] == true {
                    local_fast.stop();
                } else {
                    local_fast.sync_params_only(&f["sound"]);
                }
            });

            let local_sync = local.clone();
            effect(move || {
                let lf = full.get();
                local_sync.sync_from_midi(&lf["sound"]);
            });
        });
    }

    fn parse_params(m: &Value) -> SynthParams {
        let mut effects_mask = 0u16;
        if let Some(arr) = m["effects"].as_array() {
            for item in arr {
                if let Some(fx) = item.as_str().and_then(rt_shared::sound::SoundEffect::parse) {
                    effects_mask |= fx.bit();
                }
            }
        } else if let Some(fx) = m["effect"]
            .as_str()
            .and_then(rt_shared::sound::SoundEffect::parse)
        {
            effects_mask |= fx.bit();
        }
        let voice_pitch_st = m["voicePitch"].as_i64().unwrap_or(0).clamp(
            i64::from(rt_shared::sound::VOICE_PITCH_MIN_ST),
            i64::from(rt_shared::sound::VOICE_PITCH_MAX_ST),
        ) as i8;
        SynthParams {
            volume: 1.0,
            drum_volume: m["drumVolumePct"].as_f64().unwrap_or(75.0) / 100.0,
            rate: m["rate"].as_f64().unwrap_or(1.0),
            transpose: m["transpose"].as_i64().unwrap_or(0) as i32,
            loop_enabled: m["loop"].as_bool().unwrap_or(false),
            attack_ms: m["attackMs"].as_f64().unwrap_or(8.0),
            decay_ms: m["decayMs"].as_f64().unwrap_or(50.0),
            sustain: m["sustain"].as_f64().unwrap_or(0.78),
            release_ms: m["releaseMs"].as_f64().unwrap_or(60.0),
            tone: rt_shared::sound::ToneSettings {
                bass_db: m["bassDb"].as_f64().unwrap_or(0.0),
                mid_db: m["midDb"].as_f64().unwrap_or(0.0),
                treble_db: m["trebleDb"].as_f64().unwrap_or(0.0),
                effects_mask,
                voice_pitch_st,
            },
        }
    }

    fn sync_params_only(&self, m: &Value) {
        if !m.is_object() || (m.get("bassDb").is_none() && m.get("volumePct").is_none()) {
            return;
        }
        let params = Self::parse_params(m);
        if let Ok(mut synth) = self.synth.lock() {
            synth.set_params(params);
        }
    }

    fn sync_from_midi(&self, m: &Value) {
        if !m.is_object() {
            return;
        }
        let song_name = m["songName"].as_str().unwrap_or("Nokia Tune").to_owned();
        let track_idx = m["trackIndex"].as_u64().unwrap_or(0) as usize;
        let dur_s = m["durationS"].as_f64().unwrap_or(0.0).max(0.0);
        let notes_arr = m["notes"].as_array();
        let notes_len = notes_arr.map_or(0, Vec::len);
        let drums_arr = m["drums"].as_array();
        let drums_len = drums_arr.map_or(0, Vec::len);
        let drum_mode = m["drumMode"].as_str().unwrap_or("track").to_owned();
        let key = (
            song_name.clone(),
            track_idx,
            notes_len,
            (dur_s * 1000.0).round() as u64,
        );
        let d_key = (song_name, drum_mode, drums_len);

        let params = Self::parse_params(m);

        let parse_drums = || {
            let mut drums = Vec::with_capacity(drums_len);
            if let Some(arr) = drums_arr {
                for item in arr {
                    if let Some(a) = item.as_array()
                        && let (Some(kind), Some(start_s)) = (
                            a.first().and_then(Value::as_u64),
                            a.get(1).and_then(Value::as_f64),
                        )
                    {
                        drums.push(SynthDrumHit {
                            kind: kind as u8,
                            start_s,
                            velocity: a.get(2).and_then(Value::as_u64).unwrap_or(100) as u8,
                        });
                    }
                }
            }
            drums
        };

        let song_changed = self.song_key.borrow().as_ref() != Some(&key);
        let drums_changed = self.drum_key.borrow().as_ref() != Some(&d_key);
        let audio = &m["audio"];
        let audio_loaded = audio["loaded"] == true;
        let audio_path = audio["path"].as_str().map(str::to_owned);
        if audio_loaded {
            if *self.audio_key.borrow() != audio_path {
                *self.audio_key.borrow_mut() = audio_path.clone();
                self.output.borrow_mut().take();
                if let Some(p) = audio_path.as_deref()
                    && let Ok(track) = rt_shared::sound::decode_audio_file(std::path::Path::new(p))
                {
                    let pcm: Vec<f32> = track
                        .ulaw_samples
                        .iter()
                        .map(|&u| rt_shared::sound::ulaw_decode(u))
                        .collect();
                    if let Ok(mut synth) = self.synth.lock() {
                        synth.set_audio(
                            Some(Arc::new(pcm)),
                            track.sample_rate_hz,
                            track.duration_s,
                        );
                        synth.set_params(params);
                        self.state.set(synth.telemetry());
                    }
                }
            } else if let Ok(mut synth) = self.synth.lock() {
                synth.set_params(params);
            }
            return;
        }
        let left_audio = self.audio_key.borrow_mut().take().is_some();
        if song_changed || left_audio {
            *self.song_key.borrow_mut() = Some(key);
            *self.drum_key.borrow_mut() = Some(d_key);
            let mut notes = Vec::with_capacity(notes_len);
            if let Some(arr) = notes_arr {
                for item in arr {
                    if let Some(a) = item.as_array()
                        && let (Some(pitch), Some(start_s), Some(duration_s)) = (
                            a.first().and_then(Value::as_u64),
                            a.get(1).and_then(Value::as_f64),
                            a.get(2).and_then(Value::as_f64),
                        )
                    {
                        notes.push(SynthNote {
                            pitch: pitch as u8,
                            start_s,
                            duration_s,
                            velocity: a.get(3).and_then(Value::as_u64).unwrap_or(100) as u8,
                        });
                    }
                }
            }
            let drums = parse_drums();
            self.output.borrow_mut().take();
            if let Ok(mut synth) = self.synth.lock() {
                synth.set_song(notes, dur_s);
                synth.set_drums(drums);
                synth.set_params(params);
                self.state.set(synth.telemetry());
            }
        } else if let Ok(mut synth) = self.synth.lock() {
            if drums_changed {
                *self.drum_key.borrow_mut() = Some(d_key);
                synth.set_drums(parse_drums());
            }
            synth.set_params(params);
        }
    }

    pub(super) fn toggle_play(&self, ctx: &StudioCtx) {
        self.sync_from_midi(&ctx.link_full.get_untracked()["sound"]);
        let cur = self.state.get_untracked();
        if cur.playing && !cur.paused {
            self.pause();
            return;
        }
        self.resume(ctx);
    }

    pub(super) fn play_clip(&self, ctx: &StudioCtx, start_s: f64, end_s: f64) {
        self.sync_from_midi(&ctx.link_full.get_untracked()["sound"]);
        let started = self
            .synth
            .lock()
            .map(|mut synth| synth.start_clip(start_s, end_s))
            .unwrap_or(false);
        if !started {
            ctx.push_toast("warning", "无法播放", "当前曲目没有可播放的音符");
            return;
        }
        if self.output.borrow().is_none() {
            match AudioOutput::start(Arc::clone(&self.synth)) {
                Ok(out) => {
                    *self.output.borrow_mut() = Some(out);
                }
                Err(err) => {
                    if let Ok(mut synth) = self.synth.lock() {
                        synth.stop();
                        self.state.set(synth.telemetry());
                    }
                    ctx.push_toast("warning", "本机音频播放失败", err);
                    return;
                }
            }
        }
        if let Ok(synth) = self.synth.lock() {
            self.state.set(synth.telemetry());
        }
        self.ensure_ticker(ctx);
    }

    pub(super) fn resume(&self, ctx: &StudioCtx) {
        let started = self
            .synth
            .lock()
            .map(|mut synth| synth.start_or_resume())
            .unwrap_or(false);
        if !started {
            ctx.push_toast("warning", "无法播放", "当前曲目没有可播放的音符");
            return;
        }
        if self.output.borrow().is_none() {
            match AudioOutput::start(Arc::clone(&self.synth)) {
                Ok(out) => {
                    *self.output.borrow_mut() = Some(out);
                }
                Err(err) => {
                    if let Ok(mut synth) = self.synth.lock() {
                        synth.stop();
                        self.state.set(synth.telemetry());
                    }
                    ctx.push_toast("warning", "本机音频播放失败", err);
                    return;
                }
            }
        }
        if let Ok(synth) = self.synth.lock() {
            self.state.set(synth.telemetry());
        }
        self.ensure_ticker(ctx);
    }

    pub(super) fn pause(&self) {
        self.output.borrow_mut().take();
        if let Ok(mut synth) = self.synth.lock() {
            synth.pause();
            self.state.set(synth.telemetry());
        }
    }

    pub(super) fn stop(&self) {
        self.output.borrow_mut().take();
        if let Ok(mut synth) = self.synth.lock() {
            synth.stop();
            self.state.set(synth.telemetry());
        }
    }

    pub(super) fn set_scrubbing(&self, scrubbing: bool) {
        if let Ok(mut synth) = self.synth.lock() {
            synth.set_scrubbing(scrubbing);
        }
    }

    pub(super) fn seek(&self, pos_s: f64) {
        if let Ok(mut synth) = self.synth.lock() {
            synth.seek(pos_s);
            self.state.set(synth.telemetry());
        }
    }

    pub(super) fn live_note(
        &self,
        ctx: &StudioCtx,
        pitch: u8,
        on: bool,
        velocity: u8,
        sustain_fade: bool,
    ) {
        if on && self.output.borrow().is_none() {
            match AudioOutput::start(Arc::clone(&self.synth)) {
                Ok(out) => {
                    *self.output.borrow_mut() = Some(out);
                }
                Err(err) => {
                    ctx.push_toast("warning", "本机音频播放失败", err);
                    return;
                }
            }
        }
        if let Ok(mut synth) = self.synth.lock() {
            if on {
                synth.live_note_on(pitch, velocity);
            } else {
                synth.live_note_off(pitch, sustain_fade);
            }
            self.state.set(synth.telemetry());
        }
        if on {
            self.ensure_ticker(ctx);
        }
    }

    pub(super) fn live_dampen_fading(&self) {
        if let Ok(mut synth) = self.synth.lock() {
            synth.live_dampen_fading();
            self.state.try_set(synth.telemetry());
        }
    }

    pub(super) fn live_all_off(&self) {
        if let Ok(mut synth) = self.synth.lock() {
            synth.live_all_off();
            self.state.try_set(synth.telemetry());
        }
    }

    fn ensure_ticker(&self, ctx: &StudioCtx) {
        if self.ticker_active.replace(true) {
            return;
        }
        let local = self.clone();
        ctx.spawn_task(async move {
            loop {
                nsh_core::element::timer(std::time::Duration::from_millis(16)).await;
                let (next, live_busy) = local
                    .synth
                    .lock()
                    .map(|synth| (synth.telemetry(), synth.has_live_voices()))
                    .unwrap_or_default();
                if local.state.get_untracked() != next {
                    local.state.set(next);
                }
                if (!next.playing || next.paused) && !live_busy {
                    local.output.borrow_mut().take();
                    local.ticker_active.set(false);
                    break;
                }
            }
        });
    }
}
