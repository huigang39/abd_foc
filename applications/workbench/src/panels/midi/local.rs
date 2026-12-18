use super::audio::AudioOutput;
use super::synth::{LocalPlaybackState, MidiSynth, SynthNote, SynthParams};
use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(super) struct LocalMidi {
    pub state: Signal<LocalPlaybackState>,
    synth: Arc<Mutex<MidiSynth>>,
    output: Rc<RefCell<Option<AudioOutput>>>,
    song_key: Rc<RefCell<Option<(String, usize, usize, u64)>>>,
    ticker_active: Rc<std::cell::Cell<bool>>,
}

impl LocalMidi {
    fn new() -> Self {
        Self {
            state: signal(LocalPlaybackState::default()),
            synth: Arc::new(Mutex::new(MidiSynth::default())),
            output: Rc::new(RefCell::new(None)),
            song_key: Rc::new(RefCell::new(None)),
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

            let local_conn = local.clone();
            effect(move || {
                if fast.get()["connected"] == true {
                    local_conn.stop();
                }
            });

            let local_sync = local.clone();
            effect(move || {
                let lf = full.get();
                local_sync.sync_from_midi(&lf["midi"]);
            });
        });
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
        let key = (song_name, track_idx, notes_len, (dur_s * 1000.0).round() as u64);

        let params = SynthParams {
            volume: m["volumePct"].as_f64().unwrap_or(100.0) / 100.0,
            rate: m["rate"].as_f64().unwrap_or(1.0),
            transpose: m["transpose"].as_i64().unwrap_or(0) as i32,
            attack_ms: m["attackMs"].as_f64().unwrap_or(8.0),
            decay_ms: m["decayMs"].as_f64().unwrap_or(50.0),
            sustain: m["sustain"].as_f64().unwrap_or(0.78),
            release_ms: m["releaseMs"].as_f64().unwrap_or(60.0),
        };

        let song_changed = self.song_key.borrow().as_ref() != Some(&key);
        if song_changed {
            *self.song_key.borrow_mut() = Some(key);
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
            self.output.borrow_mut().take();
            if let Ok(mut synth) = self.synth.lock() {
                synth.set_song(notes, dur_s);
                synth.set_params(params);
                self.state.set(synth.telemetry());
            }
        } else if let Ok(mut synth) = self.synth.lock() {
            synth.set_params(params);
        }
    }

    pub(super) fn toggle_play(&self, ctx: &StudioCtx) {
        self.sync_from_midi(&ctx.link_full.get_untracked()["midi"]);
        let cur = self.state.get_untracked();
        if cur.playing && !cur.paused {
            self.pause();
            return;
        }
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

    pub(super) fn seek(&self, pos_s: f64) {
        if let Ok(mut synth) = self.synth.lock() {
            synth.seek(pos_s);
            self.state.set(synth.telemetry());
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
                let next = local
                    .synth
                    .lock()
                    .map(|synth| synth.telemetry())
                    .unwrap_or_default();
                if local.state.get_untracked() != next {
                    local.state.set(next);
                }
                if !next.playing || next.paused {
                    local.output.borrow_mut().take();
                    local.ticker_active.set(false);
                    break;
                }
            }
        });
    }
}
