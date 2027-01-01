use super::mic_capture::{AudioInputDevice, AudioSourceKind, MicCapture, list_input_devices};
use rt_shared::sound::{
    AcousticCompFilter, AcousticSweepGenerator, AudioTrack, BAND_ALL_TRACKS_MASK, BandProject,
    BandRole, BandSynth, DrumKind, LiveKeyboardPcmSynth, MidiPcmFrame, MidiPcmSynth,
    SOUND_PCM_FLAG_ACTIVE, SOUND_PCM_HEADER_BYTES, SOUND_PCM_MAGIC, SOUND_PCM_PDO_MAX_BYTES,
    SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE, SOUND_PCM_SAMPLE_RATE_HZ, SOUND_PCM_VERSION,
    SPECTRUM_BANDS, SPECTRUM_FFT_SIZE, SoundAxisMode, ToneProcessor, ToneSettings, VocalVowel,
    build_voice_track_from_mono, compute_pcm_spectrum, compute_ulaw_spectrum, pack_pcm_pdo_words,
    ulaw_decode, ulaw_encode, write_pcm16_mono_wav,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PREFILL_BYTES: usize = 1536;
const REFILL_LOW_WATER: usize = 2800;
const MIC_PREFILL_BYTES: usize = 640;
const MIC_TARGET_BUFFERED: usize = 1280;
const MIC_PUSH_INTERVAL: Duration = Duration::from_millis(8);
const KB_PREFILL_BYTES: usize = 480;
const KB_TARGET_BUFFERED: usize = 640;
const KB_PUSH_INTERVAL: Duration = Duration::from_millis(6);
const RING_GUARD_BYTES: usize = 64;
const MAX_CHUNK_PER_TICK: usize = 640;
const AUDIO_WRITE_CHUNK_BYTES: usize = 384;
const PUSH_MIN_INTERVAL: Duration = Duration::from_millis(12);

pub struct AudioStreamHost {
    pub track: Option<AudioTrack>,
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub buffer_pct: f64,
    pub underruns: u32,
    pub last_error: Option<String>,
    pub mic_active: bool,
    pub mic_gain: f32,
    pub mic_noise_gate: bool,
    pub live_source: AudioSourceKind,
    pub live_device_id: String,
    pub live_label: String,
    pub live_devices: Vec<AudioInputDevice>,
    pub recording: bool,
    pub record_device_id: String,
    pub record_label: String,
    record_seq: u32,
    recorder: Option<MicCapture>,
    mic: Option<MicCapture>,
    generation: u32,
    stream_active_on_hw: bool,
    verified_addr: Option<u32>,
    sample_cursor: usize,
    start_sample: usize,
    write_pos: u32,
    last_mcu_read_pos: u32,
    played_samples: u64,
    last_amp_sent: f32,
    last_flags_sent: u32,
    needs_stop_flush: bool,
    needs_reseek: bool,
    last_push_at: Option<Instant>,
    tone: ToneSettings,
    tone_proc: ToneProcessor,
    acoustic_comp: Option<AcousticCompFilter>,
    sweep_gen: Option<AcousticSweepGenerator>,
    sweep_amp_a: f64,
    sweep_axis: SoundAxisMode,
    kb_synth: LiveKeyboardPcmSynth,
    midi_synth: MidiPcmSynth,
    band_synth: BandSynth,
    band_track_mask: u8,
    pdo_seq: u32,
    pdo_gen: u8,
    pdo_active: bool,
    pdo_last_at: Option<Instant>,
    pdo_sample_acc: f64,
    pdo_prefill_left: usize,
    pdo_needs_stop: bool,
    spectrum_cache: std::cell::Cell<Option<(Instant, usize, [u8; SPECTRUM_BANDS])>>,
}

impl Default for AudioStreamHost {
    fn default() -> Self {
        Self {
            track: None,
            playing: false,
            paused: false,
            position_s: 0.0,
            buffer_pct: 0.0,
            underruns: 0,
            last_error: None,
            mic_active: false,
            mic_gain: 1.0,
            mic_noise_gate: false,
            live_source: AudioSourceKind::default_speaker_for_platform(),
            live_device_id: String::new(),
            live_label: AudioSourceKind::default_speaker_for_platform()
                .default_label()
                .to_owned(),
            live_devices: Vec::new(),
            recording: false,
            record_device_id: String::new(),
            record_label: "麦克风".to_owned(),
            record_seq: 0,
            recorder: None,
            mic: None,
            generation: 0,
            stream_active_on_hw: false,
            verified_addr: None,
            sample_cursor: 0,
            start_sample: 0,
            write_pos: 0,
            last_mcu_read_pos: 0,
            played_samples: 0,
            last_amp_sent: 0.0,
            last_flags_sent: 0,
            needs_stop_flush: false,
            needs_reseek: false,
            last_push_at: None,
            tone: ToneSettings::default(),
            tone_proc: ToneProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ),
            acoustic_comp: None,
            sweep_gen: None,
            sweep_amp_a: 0.45,
            sweep_axis: SoundAxisMode::D,
            kb_synth: LiveKeyboardPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
            midi_synth: MidiPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
            band_synth: BandSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
            band_track_mask: BAND_ALL_TRACKS_MASK,
            pdo_seq: 0,
            pdo_gen: 0,
            pdo_active: false,
            pdo_last_at: None,
            pdo_sample_acc: 0.0,
            pdo_prefill_left: 0,
            pdo_needs_stop: false,
            spectrum_cache: std::cell::Cell::new(None),
        }
    }
}

fn drop_mic_async(mic: Option<MicCapture>) {
    if let Some(cap) = mic {
        let _ = std::thread::Builder::new()
            .name("mic-stop".into())
            .spawn(move || drop(cap));
    }
}

impl AudioStreamHost {
    pub fn set_tone(&mut self, tone: ToneSettings) {
        let clamped = tone.clamped();
        self.tone = clamped;
        self.tone_proc.update(clamped);
        self.kb_synth.set_tone(clamped);
        self.midi_synth.set_tone(clamped);
        self.band_synth.set_tone(clamped);
        if let Some(mic) = &self.mic {
            mic.shared.set_tone(clamped);
        }
    }

    pub fn set_acoustic_comp(&mut self, filter: Option<AcousticCompFilter>) {
        self.acoustic_comp = filter;
        let f_ref = self.acoustic_comp.as_ref();
        self.tone_proc.set_acoustic_comp(f_ref);
        self.kb_synth.set_acoustic_comp(f_ref);
        self.midi_synth.set_acoustic_comp(f_ref);
        self.band_synth.set_acoustic_comp(f_ref);
        if let Some(mic) = &self.mic {
            mic.shared.set_acoustic_comp(self.acoustic_comp.clone());
        }
    }

    pub fn start_sweep(
        &mut self,
        sweep: AcousticSweepGenerator,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
    ) {
        self.stop_mic();
        self.cancel_recording();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        self.playing = false;
        self.paused = false;
        self.sweep_gen = Some(sweep);
        self.sweep_amp_a = amplitude_a.max(0.05);
        self.sweep_axis = axis_mode;
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.needs_reseek = true;
        self.stream_active_on_hw = false;
        self.last_push_at = None;
    }

    pub fn stop_sweep(&mut self) {
        if self.sweep_gen.take().is_some() {
            self.buffer_pct = 0.0;
            self.stop_and_clear_hw();
        }
    }

    pub fn is_sweep_active(&self) -> bool {
        self.sweep_gen.is_some()
    }

    pub fn band_sync_project(
        &mut self,
        project: &BandProject,
        loop_enabled: bool,
        rate: f64,
        transpose: i32,
    ) {
        self.band_synth.set_project(project.clone());
        self.band_synth
            .set_playback_params(rate, transpose, loop_enabled);
        self.band_synth.set_tone(self.tone);
    }

    pub fn band_set_live_bpm(&mut self, bpm: f64) {
        self.band_synth.set_live_bpm(bpm);
    }

    pub fn band_set_live_track_volume(&mut self, role: BandRole, volume: f64) {
        self.band_synth.set_live_track_volume(role, volume);
    }

    pub fn band_set_track_mask(&mut self, mask: u8) {
        self.band_track_mask = mask;
    }

    pub fn band_start_or_resume(&mut self, position_s: f64) {
        self.stop_mic();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.playing = false;
        self.paused = false;
        self.band_synth.set_tone(self.tone);
        self.band_synth.seek(position_s);
        self.band_synth.start_or_resume();
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.needs_reseek = true;
        self.stream_active_on_hw = false;
        self.last_push_at = None;
    }

    pub fn band_pause(&mut self) {
        self.band_synth.pause();
        self.buffer_pct = 0.0;
        self.stop_and_clear_hw();
    }

    pub fn band_stop(&mut self) {
        self.band_synth.stop();
        self.buffer_pct = 0.0;
        self.stop_and_clear_hw();
    }

    pub fn band_seek(&mut self, pos_s: f64) {
        self.band_synth.seek(pos_s);
        if self.band_synth.playing() && !self.band_synth.paused() {
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
    }

    pub fn band_live_note_on(
        &mut self,
        role: BandRole,
        pitch: u8,
        velocity: u8,
        vowel: VocalVowel,
    ) {
        if self.midi_synth.is_active() {
            self.midi_synth.reset();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.kb_synth.is_active() {
            self.kb_synth.reset();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.playing {
            self.playing = false;
            self.paused = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.band_synth.set_tone(self.tone);
        self.band_synth.live_note_on(role, pitch, velocity, vowel);
    }

    pub fn band_live_note_off(&mut self, role: BandRole, pitch: u8) {
        self.band_synth.live_note_off(role, pitch);
    }

    pub fn band_live_drum(&mut self, kind: DrumKind, velocity: u8) {
        if self.midi_synth.is_active() {
            self.midi_synth.reset();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.kb_synth.is_active() {
            self.kb_synth.reset();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.playing {
            self.playing = false;
            self.paused = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.band_synth.set_tone(self.tone);
        self.band_synth.live_drum(kind, velocity);
    }

    pub fn band_live_all_off(&mut self) {
        self.band_synth.live_all_off();
    }

    pub fn is_band_active(&self) -> bool {
        self.band_synth.is_active()
    }

    pub fn band_playing(&self) -> bool {
        self.band_synth.playing() && !self.band_synth.paused()
    }

    pub fn band_position_s(&self) -> f64 {
        self.band_synth.position_s()
    }

    pub fn band_active_hz(&self) -> f64 {
        self.band_synth.active_hz()
    }

    pub fn prepare_band_vocal_record_start(&mut self, device_id: Option<String>) -> (String, bool) {
        self.stop_mic();
        drop_mic_async(self.recorder.take());
        self.recording = false;
        if let Some(dev) = device_id {
            self.record_device_id = dev;
        }
        let need_devices = self.live_devices.is_empty();
        (self.record_device_id.clone(), need_devices)
    }

    pub fn midi_sync_frame(&mut self, frame: &MidiPcmFrame) {
        let was_active = self.midi_synth.is_active();
        if self.band_synth.is_active() {
            self.band_synth.stop();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.playing {
            self.playing = false;
            self.paused = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if !was_active {
            self.needs_stop_flush = false;
            self.pdo_needs_stop = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
            self.last_push_at = None;
        }
        self.midi_synth.set_tone(self.tone);
        self.midi_synth.sync_song_state(
            &frame.active_notes,
            &frame.drum_hits,
            frame.drum_volume,
            frame.adsr,
        );
    }

    pub fn midi_release(&mut self) {
        self.midi_synth.release_song();
    }

    pub fn midi_reset(&mut self) {
        if self.midi_synth.is_active() {
            self.midi_synth.reset();
            self.stop_and_clear_hw();
        } else {
            self.midi_synth.reset();
        }
    }

    pub fn is_midi_pcm_active(&self) -> bool {
        self.midi_synth.is_active()
    }

    pub fn kb_note_on(&mut self, pitch: u8, velocity: u8) {
        if self.band_synth.is_active() {
            self.band_synth.stop();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.midi_synth.is_active() {
            self.midi_synth.reset();
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if self.playing {
            self.playing = false;
            self.paused = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.kb_synth.set_tone(self.tone);
        self.kb_synth.note_on(pitch, velocity);
    }

    pub fn kb_note_off(&mut self, pitch: u8, sustain_fade: bool) {
        self.kb_synth.note_off(pitch, sustain_fade);
    }

    pub fn kb_dampen_fading(&mut self) {
        self.kb_synth.dampen_fading();
    }

    pub fn kb_all_off(&mut self) {
        self.kb_synth.all_off();
    }

    pub fn kb_reset(&mut self) {
        self.kb_synth.reset();
    }

    pub fn is_kb_active(&self) -> bool {
        self.kb_synth.is_active()
    }

    pub fn load_track(&mut self, track: AudioTrack) {
        self.stop_mic();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        self.stop_and_clear_hw();
        self.tone_proc = ToneProcessor::new(track.sample_rate_hz.max(8000));
        self.tone_proc.update(self.tone);
        self.tone_proc
            .set_acoustic_comp(self.acoustic_comp.as_ref());
        self.track = Some(track);
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.buffer_pct = 0.0;
        self.underruns = 0;
        self.last_error = None;
        self.sample_cursor = 0;
        self.start_sample = 0;
        self.write_pos = 0;
        self.last_mcu_read_pos = 0;
        self.played_samples = 0;
        self.needs_reseek = false;
    }

    pub fn unload(&mut self) {
        self.stop_and_clear_hw();
        self.track = None;
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.buffer_pct = 0.0;
        self.underruns = 0;
        self.last_error = None;
    }

    pub fn on_disconnect(&mut self) {
        drop_mic_async(self.mic.take());
        self.sweep_gen = None;
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        self.mic_active = false;
        self.playing = false;
        self.paused = false;
        self.buffer_pct = 0.0;
        self.stream_active_on_hw = false;
        self.verified_addr = None;
        self.needs_stop_flush = false;
        self.needs_reseek = false;
        self.last_push_at = None;
        self.pdo_active = false;
        self.pdo_last_at = None;
        self.pdo_sample_acc = 0.0;
        self.pdo_prefill_left = 0;
        self.pdo_needs_stop = false;
    }

    pub fn stop(&mut self) {
        self.stop_mic();
        self.sweep_gen = None;
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.buffer_pct = 0.0;
        self.sample_cursor = 0;
        self.start_sample = 0;
        self.last_mcu_read_pos = 0;
        self.played_samples = 0;
        self.needs_reseek = false;
        self.tone_proc.reset();
        self.stop_and_clear_hw();
    }

    pub fn pause(&mut self) {
        if self.playing {
            self.paused = true;
            self.buffer_pct = 0.0;
            self.stop_and_clear_hw();
        }
    }

    pub fn seek(&mut self, pos_s: f64) {
        let Some(track) = &self.track else {
            return;
        };
        let clamped = pos_s.clamp(0.0, track.duration_s);
        let sr = track.sample_rate_hz.max(1) as f64;
        let idx = ((clamped * sr).round() as usize).min(track.ulaw_samples.len());
        self.position_s = clamped;
        self.sample_cursor = idx;
        self.start_sample = idx;
        self.last_mcu_read_pos = 0;
        self.played_samples = 0;
        self.tone_proc.reset();
        if self.playing && !self.paused {
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
    }

    pub fn set_live_devices(&mut self, devices: Vec<AudioInputDevice>) -> usize {
        self.live_devices = devices;
        self.live_devices.len()
    }

    pub fn refresh_live_devices(&mut self) -> usize {
        self.set_live_devices(list_input_devices())
    }

    pub fn prepare_mic_start(
        &mut self,
        source: Option<AudioSourceKind>,
        device_id: Option<String>,
    ) -> (AudioSourceKind, String, f32, bool, ToneSettings, bool) {
        if let Some(src) = source
            && src != self.live_source
        {
            self.live_source = src;
        }
        self.mic_noise_gate = !self.live_source.is_music_mode();
        self.mic_gain = 1.0;
        if let Some(dev) = device_id {
            self.live_device_id = dev;
        }
        let need_devices =
            self.live_source == AudioSourceKind::VirtualSpeaker && self.live_devices.is_empty();
        self.cancel_recording();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        self.playing = false;
        self.paused = false;
        self.stop_and_clear_hw();
        drop_mic_async(self.mic.take());
        (
            self.live_source,
            self.live_device_id.clone(),
            self.mic_gain,
            self.mic_noise_gate,
            self.tone,
            need_devices,
        )
    }

    pub fn attach_mic(&mut self, cap: MicCapture) -> String {
        cap.shared.set_acoustic_comp(self.acoustic_comp.clone());
        let label = cap.active_label.clone();
        self.live_label = label.clone();
        drop_mic_async(self.mic.replace(cap));
        self.mic_active = true;
        self.last_error = None;
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.needs_reseek = true;
        self.stream_active_on_hw = false;
        self.last_push_at = None;
        label
    }

    pub fn start_mic(
        &mut self,
        source: Option<AudioSourceKind>,
        device_id: Option<String>,
    ) -> Result<String, String> {
        let (src, dev_id, gain, noise_gate, tone, need_devices) =
            self.prepare_mic_start(source, device_id);
        if need_devices {
            self.live_devices = list_input_devices();
        }
        let cap = MicCapture::start(src, &dev_id, gain, noise_gate, tone)?;
        Ok(self.attach_mic(cap))
    }

    pub fn stop_mic(&mut self) {
        drop_mic_async(self.mic.take());
        if self.mic_active {
            self.mic_active = false;
            self.buffer_pct = 0.0;
            self.stop_and_clear_hw();
        }
    }

    pub fn prepare_record_start(&mut self, device_id: Option<String>) -> (String, bool) {
        self.stop_mic();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.playing = false;
        self.paused = false;
        self.stop_and_clear_hw();
        drop_mic_async(self.recorder.take());
        self.recording = false;
        if let Some(dev) = device_id {
            self.record_device_id = dev;
        }
        let need_devices = self.live_devices.is_empty();
        (self.record_device_id.clone(), need_devices)
    }

    pub fn attach_recorder(&mut self, cap: MicCapture) -> String {
        let label = cap.active_label.clone();
        self.record_label = label.clone();
        drop_mic_async(self.recorder.replace(cap));
        self.recording = true;
        self.last_error = None;
        label
    }

    pub fn detach_recorder(&mut self) -> Option<(MicCapture, u32)> {
        self.recording = false;
        let cap = self.recorder.take()?;
        self.record_seq = self.record_seq.wrapping_add(1).max(1);
        Some((cap, self.record_seq))
    }

    pub fn cancel_recording(&mut self) {
        self.recording = false;
        drop_mic_async(self.recorder.take());
    }

    pub fn finalize_recording_capture(cap: MicCapture, seq: u32) -> Result<AudioTrack, String> {
        let shared = Arc::clone(&cap.shared);
        drop(cap);
        if let Some(err) = shared.take_error() {
            return Err(err);
        }
        let pcm = shared.take_recorded_pcm();
        if pcm.len() < (SOUND_PCM_SAMPLE_RATE_HZ as usize / 10) {
            return Err("录音时间太短, 请至少说一句再停止".into());
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let dir = std::env::temp_dir().join("rtlink_recordings");
        let wav_path = dir.join(format!("rec_{seq}_{ts}.wav"));
        let name = format!("录音 #{seq}");
        let track = build_voice_track_from_mono(
            name,
            Some(wav_path.to_string_lossy().into_owned()),
            &pcm,
            SOUND_PCM_SAMPLE_RATE_HZ,
        )?;
        let wav_pcm: Vec<f32> = track.ulaw_samples.iter().map(|&u| ulaw_decode(u)).collect();
        write_pcm16_mono_wav(&wav_path, &wav_pcm, SOUND_PCM_SAMPLE_RATE_HZ)?;
        Ok(track)
    }

    pub fn record_duration_s(&self) -> f64 {
        self.recorder
            .as_ref()
            .map_or(0.0, |r| r.shared.recorded_duration_s())
    }

    pub fn record_level_pct(&self) -> f64 {
        self.recorder
            .as_ref()
            .map_or(0.0, |r| f64::from(r.shared.level_pct()))
    }

    pub fn apply_mic_params_no_restart(
        &mut self,
        gain: Option<f32>,
        noise_gate: Option<bool>,
        source: Option<AudioSourceKind>,
        device_id: Option<String>,
    ) -> bool {
        let mut restart_needed = false;
        if let Some(src) = source
            && src != self.live_source
        {
            self.live_source = src;
            self.live_label = src.default_label().to_owned();
            if noise_gate.is_none() {
                self.mic_noise_gate = !src.is_music_mode();
            }
            if gain.is_none() {
                self.mic_gain = 1.0;
            }
            restart_needed = true;
        }
        if let Some(dev) = device_id
            && dev != self.live_device_id
        {
            self.live_device_id = dev;
            restart_needed = true;
        }
        if let Some(g) = gain {
            self.mic_gain = g.clamp(0.25, 8.0);
        }
        if let Some(ng) = noise_gate {
            self.mic_noise_gate = ng;
        }
        if !restart_needed && let Some(mic) = &self.mic {
            mic.shared
                .set_params(Some(self.mic_gain), Some(self.mic_noise_gate));
        }
        restart_needed && self.mic_active
    }

    pub fn set_mic_params(
        &mut self,
        gain: Option<f32>,
        noise_gate: Option<bool>,
        source: Option<AudioSourceKind>,
        device_id: Option<String>,
    ) -> Result<(), String> {
        if self.apply_mic_params_no_restart(gain, noise_gate, source, device_id) {
            self.start_mic(None, None)?;
        }
        Ok(())
    }

    pub fn mic_level_pct(&self) -> f64 {
        self.mic
            .as_ref()
            .map_or(0.0, |m| f64::from(m.shared.level_pct()))
    }

    pub fn spectrum_bands(&self) -> [u8; SPECTRUM_BANDS] {
        if self.recording {
            return self
                .recorder
                .as_ref()
                .map_or([0u8; SPECTRUM_BANDS], |r| r.shared.spectrum_bands());
        }
        if self.mic_active {
            return self
                .mic
                .as_ref()
                .map_or([0u8; SPECTRUM_BANDS], |m| m.shared.spectrum_bands());
        }
        if self.band_synth.is_active() {
            return self.band_synth.spectrum_bands();
        }
        if self.kb_synth.is_active() {
            return self.kb_synth.spectrum_bands();
        }
        if self.midi_synth.is_active() {
            return self.midi_synth.spectrum_bands();
        }
        if self.playing
            && !self.paused
            && let Some(track) = &self.track
            && !track.ulaw_samples.is_empty()
        {
            let sr = track.sample_rate_hz.max(1);
            let center =
                ((self.position_s * f64::from(sr)).round() as usize).min(track.ulaw_samples.len());
            if let Some((at, cached_center, bands)) = self.spectrum_cache.get()
                && at.elapsed() < Duration::from_millis(28)
                && center.abs_diff(cached_center) < (sr as usize / 20).max(256)
            {
                return bands;
            }
            let end = (center + SPECTRUM_FFT_SIZE / 2).min(track.ulaw_samples.len());
            let start = end.saturating_sub(SPECTRUM_FFT_SIZE);
            let bands = if self.tone_proc.is_bypass() {
                compute_ulaw_spectrum(&track.ulaw_samples[start..end], sr)
            } else {
                let mut proc = ToneProcessor::new(sr);
                proc.update(self.tone);
                proc.set_acoustic_comp(self.acoustic_comp.as_ref());
                let mut pcm = Vec::with_capacity(end - start);
                for &u in &track.ulaw_samples[start..end] {
                    pcm.push(proc.process_sample(ulaw_decode(u)));
                }
                compute_pcm_spectrum(&pcm, sr)
            };
            self.spectrum_cache
                .set(Some((Instant::now(), center, bands)));
            return bands;
        }
        [0u8; SPECTRUM_BANDS]
    }

    pub fn resume_or_start(&mut self) -> Result<(), String> {
        self.stop_mic();
        self.cancel_recording();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.band_synth.stop();
        let Some(track) = &self.track else {
            return Err("尚未加载音频文件".into());
        };
        if track.ulaw_samples.is_empty() {
            return Err("当前音频没有可播放的采样数据".into());
        }
        if self.position_s >= track.duration_s - 0.03 {
            self.position_s = 0.0;
        }
        let sr = track.sample_rate_hz.max(1) as f64;
        let idx = ((self.position_s * sr).round() as usize).min(track.ulaw_samples.len());
        self.sample_cursor = idx;
        self.start_sample = idx;
        self.tone_proc.reset();
        self.playing = true;
        self.paused = false;
        self.last_error = None;
        self.needs_stop_flush = false;
        self.pdo_needs_stop = false;
        self.needs_reseek = true;
        self.stream_active_on_hw = false;
        self.last_push_at = None;
        Ok(())
    }

    fn stop_and_clear_hw(&mut self) {
        if self.stream_active_on_hw {
            self.needs_stop_flush = true;
        }
        if self.pdo_active {
            self.pdo_needs_stop = true;
        }
        self.stream_active_on_hw = false;
    }

    pub fn is_active(&self) -> bool {
        self.sweep_gen.is_some()
            || (self.playing && !self.paused && self.track.is_some())
            || self.band_synth.is_active()
            || self.kb_synth.is_active()
            || self.midi_synth.is_active()
    }

    pub fn has_pdo_stream_work(&self) -> bool {
        self.is_active() || self.mic_active || self.pdo_active || self.pdo_needs_stop
    }

    fn active_pcm_sample_rate_hz(&self) -> u32 {
        if self.sweep_gen.is_some()
            || self.mic_active
            || self.band_synth.is_active()
            || self.kb_synth.is_active()
            || self.midi_synth.is_active()
        {
            SOUND_PCM_SAMPLE_RATE_HZ
        } else if let Some(track) = &self.track {
            track.sample_rate_hz.max(8_000)
        } else {
            SOUND_PCM_SAMPLE_RATE_HZ
        }
    }

    pub fn pull_pcm_pdo_packet(
        &mut self,
        now: Instant,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        loop_enabled: bool,
        current_limit_a: f64,
    ) -> Option<[u32; 9]> {
        let source_active = self.is_active() || self.mic_active;
        if !drive_enabled || self.pdo_needs_stop || !source_active {
            if self.pdo_active || self.pdo_needs_stop {
                self.pdo_active = false;
                self.pdo_needs_stop = false;
                self.pdo_last_at = None;
                self.pdo_sample_acc = 0.0;
                self.pdo_prefill_left = 0;
                self.buffer_pct = 0.0;
                self.pdo_seq = (self.pdo_seq % 16_000_000) + 1;
                return Some(pack_pcm_pdo_words(
                    self.pdo_seq,
                    axis_mode,
                    false,
                    SOUND_PCM_SAMPLE_RATE_HZ,
                    self.pdo_gen,
                    0.0,
                    &[],
                ));
            }
            return None;
        }

        if self.mic_active
            && let Some(mic) = &self.mic
            && let Some(err) = mic.shared.take_error()
        {
            self.stop_mic();
            self.last_error = Some(err);
            return self.pull_pcm_pdo_packet(
                now,
                false,
                amplitude_a,
                axis_mode,
                loop_enabled,
                current_limit_a,
            );
        }

        let sr = self.active_pcm_sample_rate_hz();
        let (eff_amp_a, eff_axis) = if self.sweep_gen.is_some() {
            (self.sweep_amp_a, self.sweep_axis)
        } else {
            (amplitude_a, axis_mode)
        };
        let amp_a = eff_amp_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let just_started = !self.pdo_active || self.needs_reseek;
        if just_started {
            self.needs_reseek = false;
            self.pdo_gen = self.pdo_gen.wrapping_add(1).max(1);
            self.pdo_active = true;
            self.pdo_last_at = Some(now);
            self.pdo_sample_acc = 0.0;
            self.pdo_prefill_left = 320;
        }

        let dt_s = self
            .pdo_last_at
            .map_or(0.001, |t| now.saturating_duration_since(t).as_secs_f64())
            .clamp(0.0, 0.015);
        self.pdo_last_at = Some(now);
        self.pdo_sample_acc += dt_s * f64::from(sr);
        let base_want = self.pdo_sample_acc.floor() as usize;
        self.pdo_sample_acc -= base_want as f64;
        let extra = self
            .pdo_prefill_left
            .min(SOUND_PCM_PDO_MAX_BYTES.saturating_sub(base_want));
        self.pdo_prefill_left = self.pdo_prefill_left.saturating_sub(extra);
        let mut want = base_want + extra;
        if want > SOUND_PCM_PDO_MAX_BYTES {
            let overflow = (want - SOUND_PCM_PDO_MAX_BYTES) as f64;
            self.pdo_sample_acc = (self.pdo_sample_acc + overflow).min(48.0);
            want = SOUND_PCM_PDO_MAX_BYTES;
        }
        if just_started && want == 0 {
            want = SOUND_PCM_PDO_MAX_BYTES;
            self.pdo_prefill_left = self.pdo_prefill_left.saturating_sub(want);
        }
        if want == 0 {
            return None;
        }

        let mut bytes = Vec::with_capacity(want);
        if let Some(sweep) = &mut self.sweep_gen {
            sweep.render_ulaw(want, &mut bytes);
            if sweep.is_finished() {
                self.sweep_gen = None;
                self.pdo_needs_stop = true;
            }
        } else if self.mic_active {
            if let Some(mic) = &self.mic {
                let avail = mic.shared.available();
                if avail > 0 {
                    mic.shared.drain_into(&mut bytes, want.min(avail));
                }
            }
        } else if self.band_synth.is_active() {
            self.band_synth
                .render_ulaw(want, self.band_track_mask, &mut bytes);
        } else if self.kb_synth.is_active() {
            self.kb_synth.render_ulaw(want, &mut bytes);
        } else if self.midi_synth.is_active() {
            self.midi_synth.render_ulaw(want, &mut bytes);
        } else if self.playing && !self.paused && self.track.is_some() {
            self.fill_chunk(&mut bytes, want, loop_enabled);
            let (total_samples, duration_s) = {
                let t = self.track.as_ref().unwrap();
                (t.ulaw_samples.len(), t.duration_s)
            };
            self.position_s = (self.sample_cursor as f64 / f64::from(sr)).min(duration_s);
            if !loop_enabled && self.sample_cursor >= total_samples && bytes.is_empty() {
                self.playing = false;
                self.paused = false;
                self.position_s = duration_s;
                self.pdo_needs_stop = true;
                return self.pull_pcm_pdo_packet(
                    now,
                    false,
                    amplitude_a,
                    axis_mode,
                    loop_enabled,
                    current_limit_a,
                );
            }
        }

        if bytes.is_empty() && !just_started {
            if !self.is_active() && !self.mic_active {
                self.pdo_needs_stop = true;
                return self.pull_pcm_pdo_packet(
                    now,
                    false,
                    amplitude_a,
                    axis_mode,
                    loop_enabled,
                    current_limit_a,
                );
            }
            return None;
        }

        self.buffer_pct = ((320usize.saturating_sub(self.pdo_prefill_left)) as f64 / 320.0) * 100.0;
        self.pdo_seq = (self.pdo_seq % 16_000_000) + 1;
        Some(pack_pcm_pdo_words(
            self.pdo_seq,
            eff_axis,
            true,
            sr,
            self.pdo_gen,
            amp_a,
            &bytes,
        ))
    }

    pub fn to_fast_json(&self) -> Value {
        let dur = self.track.as_ref().map_or(0.0, |t| t.duration_s);
        json!({
            "loaded": self.track.is_some(),
            "playing": self.playing,
            "paused": self.paused,
            "positionS": (self.position_s * 1000.0).round() / 1000.0,
            "durationS": (dur * 1000.0).round() / 1000.0,
            "bufferPct": (self.buffer_pct * 10.0).round() / 10.0,
            "underruns": self.underruns,
            "micActive": self.mic_active,
            "micLevelPct": (self.mic_level_pct() * 10.0).round() / 10.0,
            "micGain": (f64::from(self.mic_gain) * 100.0).round() / 100.0,
            "micNoiseGate": self.mic_noise_gate,
            "recording": self.recording,
            "recordDurationS": (self.record_duration_s() * 10.0).round() / 10.0,
            "recordLevelPct": (self.record_level_pct() * 10.0).round() / 10.0,
            "recordDeviceId": self.record_device_id,
            "recordLabel": self.record_label,
            "liveSource": self.live_source.as_str(),
            "liveDeviceId": self.live_device_id,
            "liveLabel": self.live_label,
            "spectrum": self.spectrum_bands().as_slice(),
            "error": self.last_error,
        })
    }

    pub fn to_full_json(&self, supported: bool, transport_supported: bool) -> Value {
        if let Some(track) = &self.track {
            json!({
                "loaded": true,
                "name": track.name,
                "path": track.path,
                "sourceSampleRateHz": track.source_sample_rate_hz,
                "sampleRateHz": track.sample_rate_hz,
                "durationS": (track.duration_s * 1000.0).round() / 1000.0,
                "playing": self.playing,
                "paused": self.paused,
                "positionS": (self.position_s * 1000.0).round() / 1000.0,
                "bufferPct": (self.buffer_pct * 10.0).round() / 10.0,
                "underruns": self.underruns,
                "micActive": self.mic_active,
                "micLevelPct": (self.mic_level_pct() * 10.0).round() / 10.0,
                "micGain": (f64::from(self.mic_gain) * 100.0).round() / 100.0,
                "micNoiseGate": self.mic_noise_gate,
                "recording": self.recording,
                "recordDurationS": (self.record_duration_s() * 10.0).round() / 10.0,
                "recordLevelPct": (self.record_level_pct() * 10.0).round() / 10.0,
                "recordDeviceId": self.record_device_id,
                "recordLabel": self.record_label,
                "liveSource": self.live_source.as_str(),
                "liveDeviceId": self.live_device_id,
                "liveLabel": self.live_label,
                "liveDevices": self.live_devices.iter().map(AudioInputDevice::to_json).collect::<Vec<_>>(),
                "supported": supported,
                "transportSupported": transport_supported,
                "waveform": track.waveform_peaks,
                "waveformRms": track.waveform_rms,
                "error": self.last_error,
            })
        } else {
            json!({
                "loaded": false,
                "name": "",
                "path": Value::Null,
                "sourceSampleRateHz": 0,
                "sampleRateHz": 0,
                "durationS": 0.0,
                "playing": false,
                "paused": false,
                "positionS": 0.0,
                "bufferPct": 0.0,
                "underruns": 0,
                "micActive": self.mic_active,
                "micLevelPct": (self.mic_level_pct() * 10.0).round() / 10.0,
                "micGain": (f64::from(self.mic_gain) * 100.0).round() / 100.0,
                "micNoiseGate": self.mic_noise_gate,
                "recording": self.recording,
                "recordDurationS": (self.record_duration_s() * 10.0).round() / 10.0,
                "recordLevelPct": (self.record_level_pct() * 10.0).round() / 10.0,
                "recordDeviceId": self.record_device_id,
                "recordLabel": self.record_label,
                "liveSource": self.live_source.as_str(),
                "liveDeviceId": self.live_device_id,
                "liveLabel": self.live_label,
                "liveDevices": self.live_devices.iter().map(AudioInputDevice::to_json).collect::<Vec<_>>(),
                "supported": supported,
                "transportSupported": transport_supported,
                "waveform": [],
                "waveformRms": [],
                "error": self.last_error,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_jlink(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        loop_enabled: bool,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let mut noop = || Ok(());
        self.tick_jlink_with_keepalive(
            pcm_addr,
            drive_enabled,
            amplitude_a,
            axis_mode,
            loop_enabled,
            current_limit_a,
            read,
            write,
            &mut noop,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_jlink_with_keepalive(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        loop_enabled: bool,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        keepalive: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        if self.needs_stop_flush {
            self.needs_stop_flush = false;
            self.deactivate_hw_ring(pcm_addr, &write);
            return Ok(false);
        }

        let source = if self.sweep_gen.is_some() {
            JlinkPcmSource::Sweep
        } else if self.mic_active {
            JlinkPcmSource::Mic
        } else if self.band_synth.is_active() {
            JlinkPcmSource::Band
        } else if self.kb_synth.is_active() {
            JlinkPcmSource::Keyboard
        } else if self.midi_synth.is_active() {
            JlinkPcmSource::Midi
        } else {
            JlinkPcmSource::Track { loop_enabled }
        };

        self.tick_jlink_pcm_ring(
            source,
            pcm_addr,
            drive_enabled,
            amplitude_a,
            axis_mode,
            current_limit_a,
            read,
            write,
            keepalive,
        )
    }

    fn deactivate_hw_ring(
        &mut self,
        pcm_addr: Option<u32>,
        write: &impl Fn(u32, &[u8]) -> Result<(), String>,
    ) {
        if self.stream_active_on_hw {
            if let Some(addr) = pcm_addr
                && self.verified_addr == Some(addr)
            {
                let _ = write(addr + 16, &0u32.to_le_bytes());
            }
            self.stream_active_on_hw = false;
            self.buffer_pct = 0.0;
        }
    }

    fn on_jlink_ring_unsupported(&mut self, source: JlinkPcmSource) -> Result<bool, String> {
        match source {
            JlinkPcmSource::Track { .. } => {
                self.playing = false;
                self.paused = false;
                self.last_error = Some("当前固件暂不支持 MP3 音频流, 请重新编译并烧录固件".into());
                Ok(true)
            }
            JlinkPcmSource::Sweep => {
                self.sweep_gen = None;
                self.last_error = Some("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
                Ok(true)
            }
            JlinkPcmSource::Band => {
                self.band_synth.stop();
                self.last_error = Some("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
                Ok(true)
            }
            JlinkPcmSource::Keyboard => {
                self.kb_synth.reset();
                Ok(false)
            }
            JlinkPcmSource::Midi => {
                self.midi_synth.reset();
                Ok(false)
            }
            JlinkPcmSource::Mic => {
                self.stop_mic();
                self.last_error = Some("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
                Ok(true)
            }
        }
    }

    fn fill_source_chunk(&mut self, source: JlinkPcmSource, want: usize, out: &mut Vec<u8>) {
        match source {
            JlinkPcmSource::Track { loop_enabled } => self.fill_chunk(out, want, loop_enabled),
            JlinkPcmSource::Sweep => {
                if let Some(sweep) = &mut self.sweep_gen {
                    sweep.render_ulaw(want, out);
                }
            }
            JlinkPcmSource::Band => {
                self.band_synth.render_ulaw(want, self.band_track_mask, out);
            }
            JlinkPcmSource::Keyboard => self.kb_synth.render_ulaw(want, out),
            JlinkPcmSource::Midi => self.midi_synth.render_ulaw(want, out),
            JlinkPcmSource::Mic => {
                if let Some(mic) = &self.mic {
                    mic.shared.drain_into(out, want);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_jlink_pcm_ring(
        &mut self,
        source: JlinkPcmSource,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        keepalive: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        if matches!(source, JlinkPcmSource::Mic) {
            let Some(mic) = &self.mic else {
                self.mic_active = false;
                return Ok(true);
            };
            if let Some(err) = mic.shared.take_error() {
                self.stop_mic();
                self.last_error = Some(err);
                return Ok(true);
            }
        } else if matches!(source, JlinkPcmSource::Track { .. })
            && (!self.playing || self.paused || self.track.is_none())
        {
            self.deactivate_hw_ring(pcm_addr, &write);
            return Ok(false);
        }

        if !drive_enabled {
            self.deactivate_hw_ring(pcm_addr, &write);
            if matches!(source, JlinkPcmSource::Mic)
                && let Some(mic) = &self.mic
            {
                mic.shared.trim_to_latest(MIC_PREFILL_BYTES);
            }
            return Ok(false);
        }

        let Some(addr) = pcm_addr else {
            return self.on_jlink_ring_unsupported(source);
        };

        if self.verified_addr != Some(addr) {
            let mut hdr = [0u8; 12];
            read(addr, &mut hdr)?;
            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap_or([0; 4]));
            let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap_or([0; 4]));
            let capacity = u32::from_le_bytes(hdr[8..12].try_into().unwrap_or([0; 4]));
            if magic != SOUND_PCM_MAGIC
                || version != SOUND_PCM_VERSION
                || capacity as usize != SOUND_PCM_RING_SIZE
            {
                return self.on_jlink_ring_unsupported(source);
            }
            self.verified_addr = Some(addr);
        }

        let (amp_a, flags) = if matches!(source, JlinkPcmSource::Sweep) {
            (
                self.sweep_amp_a.clamp(0.05, current_limit_a.max(0.05)) as f32,
                SOUND_PCM_FLAG_ACTIVE | self.sweep_axis.pcm_flags(),
            )
        } else {
            (
                amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32,
                SOUND_PCM_FLAG_ACTIVE | axis_mode.pcm_flags(),
            )
        };

        if !self.stream_active_on_hw || self.needs_reseek {
            let prefill_want = match source {
                JlinkPcmSource::Track { .. } => PREFILL_BYTES,
                JlinkPcmSource::Mic => {
                    let Some(mic) = &self.mic else {
                        return Ok(false);
                    };
                    if mic.shared.available() < MIC_PREFILL_BYTES {
                        return Ok(false);
                    }
                    mic.shared.trim_to_latest(MIC_TARGET_BUFFERED);
                    MIC_TARGET_BUFFERED
                }
                JlinkPcmSource::Sweep
                | JlinkPcmSource::Band
                | JlinkPcmSource::Keyboard
                | JlinkPcmSource::Midi => KB_PREFILL_BYTES,
            };
            let mut chunk = Vec::with_capacity(prefill_want);
            self.fill_source_chunk(source, prefill_want, &mut chunk);
            if chunk.is_empty() {
                self.needs_reseek = false;
                if matches!(source, JlinkPcmSource::Track { .. }) {
                    self.playing = false;
                    self.paused = false;
                    return Ok(true);
                }
                return Ok(false);
            }
            self.needs_reseek = false;
            self.generation = self.generation.wrapping_add(1).max(1);
            self.write_pos = chunk.len() as u32;
            self.underruns = 0;
            self.last_mcu_read_pos = 0;
            self.played_samples = 0;

            let sample_rate_hz = match source {
                JlinkPcmSource::Track { .. } => self
                    .track
                    .as_ref()
                    .map_or(SOUND_PCM_SAMPLE_RATE_HZ, |t| t.sample_rate_hz),
                _ => SOUND_PCM_SAMPLE_RATE_HZ,
            };

            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write, keepalive)?;
            keepalive()?;

            let mut tail_hdr = [0u8; 12];
            tail_hdr[0..4].copy_from_slice(&amp_a.to_le_bytes());
            tail_hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            tail_hdr[8..12].copy_from_slice(&0u32.to_le_bytes());
            write(addr + 32, &tail_hdr)?;

            let mut head_hdr = [0u8; 16];
            head_hdr[0..4].copy_from_slice(&sample_rate_hz.to_le_bytes());
            head_hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            head_hdr[8..12].copy_from_slice(&self.generation.to_le_bytes());
            head_hdr[12..16].copy_from_slice(&self.write_pos.to_le_bytes());
            write(addr + 12, &head_hdr)?;
            write(addr + 16, &flags.to_le_bytes())?;

            self.last_amp_sent = amp_a;
            self.last_flags_sent = flags;
            self.stream_active_on_hw = true;
            self.buffer_pct = (self.write_pos as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
            self.last_push_at = Some(Instant::now());
            return Ok(false);
        }

        if (amp_a - self.last_amp_sent).abs() > 1e-4 {
            write(addr + 32, &amp_a.to_le_bytes())?;
            self.last_amp_sent = amp_a;
        }
        if flags != self.last_flags_sent {
            write(addr + 16, &flags.to_le_bytes())?;
            self.last_flags_sent = flags;
        }

        let push_interval = match source {
            JlinkPcmSource::Track { .. } => PUSH_MIN_INTERVAL,
            JlinkPcmSource::Mic => MIC_PUSH_INTERVAL,
            JlinkPcmSource::Sweep
            | JlinkPcmSource::Band
            | JlinkPcmSource::Keyboard
            | JlinkPcmSource::Midi => KB_PUSH_INTERVAL,
        };
        if self
            .last_push_at
            .is_some_and(|t| t.elapsed() < push_interval)
        {
            return Ok(false);
        }
        self.last_push_at = Some(Instant::now());

        let mut status = [0u8; 12];
        read(addr + 28, &mut status)?;
        let read_pos = u32::from_le_bytes(status[0..4].try_into().unwrap_or([0; 4]));
        self.underruns = u32::from_le_bytes(status[8..12].try_into().unwrap_or([0; 4]));

        let raw_diff = self.write_pos.wrapping_sub(read_pos);
        let buffered = if raw_diff <= SOUND_PCM_RING_SIZE as u32 {
            let delta = read_pos.wrapping_sub(self.last_mcu_read_pos);
            if delta <= SOUND_PCM_RING_SIZE as u32 {
                self.played_samples = self.played_samples.saturating_add(u64::from(delta));
                self.last_mcu_read_pos = read_pos;
            }
            raw_diff as usize
        } else {
            (self.write_pos as usize).min(SOUND_PCM_RING_SIZE)
        };
        self.buffer_pct = (buffered as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;

        let free = SOUND_PCM_RING_SIZE
            .saturating_sub(buffered)
            .saturating_sub(RING_GUARD_BYTES);

        let want = match source {
            JlinkPcmSource::Track { loop_enabled } => {
                let (total_samples, sample_rate_hz, duration_s) =
                    self.track.as_ref().map_or((0, 1, 0.0), |t| {
                        (t.ulaw_samples.len(), t.sample_rate_hz.max(1), t.duration_s)
                    });
                if total_samples > 0 {
                    let played = (self.start_sample as u64).saturating_add(self.played_samples);
                    let cur_idx = if loop_enabled {
                        (played % (total_samples as u64)) as usize
                    } else {
                        played.min(total_samples as u64) as usize
                    };
                    self.position_s = (cur_idx as f64 / sample_rate_hz as f64).min(duration_s);
                }
                let at_eof = !loop_enabled && self.sample_cursor >= total_samples;
                if at_eof && buffered <= 16 {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                    self.playing = false;
                    self.paused = false;
                    self.position_s = duration_s;
                    self.buffer_pct = 0.0;
                    self.stream_active_on_hw = false;
                    return Ok(true);
                }
                if !at_eof && buffered < REFILL_LOW_WATER {
                    free.min(MAX_CHUNK_PER_TICK)
                } else {
                    0
                }
            }
            JlinkPcmSource::Sweep => {
                let finished = self
                    .sweep_gen
                    .as_ref()
                    .is_none_or(AcousticSweepGenerator::is_finished);
                if finished && buffered <= 16 {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                    self.sweep_gen = None;
                    self.stream_active_on_hw = false;
                    self.buffer_pct = 0.0;
                    return Ok(true);
                }
                if !finished && buffered < KB_TARGET_BUFFERED {
                    free.min(KB_TARGET_BUFFERED.saturating_sub(buffered) + 160)
                        .min(MAX_CHUNK_PER_TICK)
                } else {
                    0
                }
            }
            JlinkPcmSource::Band | JlinkPcmSource::Keyboard | JlinkPcmSource::Midi => {
                if buffered < KB_TARGET_BUFFERED {
                    free.min(KB_TARGET_BUFFERED.saturating_sub(buffered) + 160)
                        .min(MAX_CHUNK_PER_TICK)
                } else {
                    0
                }
            }
            JlinkPcmSource::Mic => {
                let Some(mic) = &self.mic else {
                    return Ok(false);
                };
                if buffered >= MIC_TARGET_BUFFERED + 320 {
                    mic.shared.trim_to_latest(MIC_PREFILL_BYTES);
                    return Ok(false);
                }
                let avail = mic.shared.available();
                if avail > 0 && buffered < MIC_TARGET_BUFFERED {
                    free.min(MIC_TARGET_BUFFERED.saturating_sub(buffered) + 320)
                        .min(MAX_CHUNK_PER_TICK)
                        .min(avail)
                } else {
                    0
                }
            }
        };

        if want > 0 {
            let mut chunk = Vec::with_capacity(want);
            self.fill_source_chunk(source, want, &mut chunk);
            if !chunk.is_empty() {
                write_ring_bytes(addr, self.write_pos, &chunk, &write, keepalive)?;
                self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                write(addr + 24, &self.write_pos.to_le_bytes())?;
                keepalive()?;
                let new_buf = (buffered + chunk.len()).min(SOUND_PCM_RING_SIZE);
                self.buffer_pct = (new_buf as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
            }
        }

        Ok(false)
    }

    fn fill_chunk(&mut self, out: &mut Vec<u8>, max_bytes: usize, loop_enabled: bool) {
        let Some(track) = &self.track else {
            return;
        };
        let samples = &track.ulaw_samples;
        if samples.is_empty() {
            return;
        }
        let neutral = self.tone_proc.is_bypass();
        while out.len() < max_bytes {
            if self.sample_cursor >= samples.len() {
                if loop_enabled {
                    self.sample_cursor = 0;
                } else {
                    break;
                }
            }
            let take = (max_bytes - out.len()).min(samples.len() - self.sample_cursor);
            let slice = &samples[self.sample_cursor..self.sample_cursor + take];
            if neutral {
                out.extend_from_slice(slice);
            } else {
                for &u in slice {
                    let y = self.tone_proc.process_sample(ulaw_decode(u));
                    out.push(ulaw_encode(y));
                }
            }
            self.sample_cursor += take;
        }
    }
}

#[derive(Clone, Copy)]
enum JlinkPcmSource {
    Track { loop_enabled: bool },
    Sweep,
    Band,
    Keyboard,
    Midi,
    Mic,
}

fn write_ring_bytes(
    base_addr: u32,
    write_pos: u32,
    data: &[u8],
    write: &impl Fn(u32, &[u8]) -> Result<(), String>,
    keepalive: &mut impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    if data.is_empty() {
        return Ok(());
    }
    let data_base = base_addr + SOUND_PCM_HEADER_BYTES as u32;
    let mut offset = 0usize;
    while offset < data.len() {
        let start = (write_pos.wrapping_add(offset as u32) as usize) & SOUND_PCM_RING_MASK;
        let contiguous = SOUND_PCM_RING_SIZE - start;
        let len = (data.len() - offset)
            .min(contiguous)
            .min(AUDIO_WRITE_CHUNK_BYTES);
        write(data_base + start as u32, &data[offset..offset + len])?;
        offset += len;
        if offset < data.len() {
            keepalive()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn make_test_track(samples: usize) -> AudioTrack {
        AudioTrack {
            name: "demo".into(),
            path: None,
            source_sample_rate_hz: 44_100,
            sample_rate_hz: 16_000,
            duration_s: samples as f64 / 16_000.0,
            ulaw_samples: (0..samples).map(|i| (i & 0xff) as u8).collect(),
            waveform_peaks: vec![128; 16],
            waveform_rms: vec![96; 16],
        }
    }

    #[test]
    fn streams_ring_with_wraparound_and_finishes_cleanly() {
        let base = 0x2000_1000u32;
        let mem = RefCell::new(vec![0u8; SOUND_PCM_HEADER_BYTES + SOUND_PCM_RING_SIZE]);
        {
            let mut m = mem.borrow_mut();
            m[0..4].copy_from_slice(&SOUND_PCM_MAGIC.to_le_bytes());
            m[4..8].copy_from_slice(&SOUND_PCM_VERSION.to_le_bytes());
            m[8..12].copy_from_slice(&(SOUND_PCM_RING_SIZE as u32).to_le_bytes());
        }
        let read = |addr: u32, out: &mut [u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            out.copy_from_slice(&mem.borrow()[off..off + out.len()]);
            Ok(())
        };
        let write = |addr: u32, data: &[u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            mem.borrow_mut()[off..off + data.len()].copy_from_slice(data);
            Ok(())
        };

        let mut host = AudioStreamHost::default();
        host.load_track(make_test_track(5000));
        host.resume_or_start().unwrap();

        host.tick_jlink(
            Some(base),
            true,
            1.5,
            SoundAxisMode::D,
            false,
            10.0,
            read,
            write,
        )
        .unwrap();
        assert!(host.playing);
        assert_eq!(host.write_pos as usize, PREFILL_BYTES);
        let flags = u32::from_le_bytes(mem.borrow()[16..20].try_into().unwrap());
        assert_eq!(flags, SOUND_PCM_FLAG_ACTIVE);

        while (host.write_pos as usize) < 5000 {
            let consumed = host.write_pos.saturating_sub(256);
            mem.borrow_mut()[28..32].copy_from_slice(&consumed.to_le_bytes());
            host.last_push_at = None;
            host.tick_jlink(
                Some(base),
                true,
                1.5,
                SoundAxisMode::Split,
                false,
                10.0,
                read,
                write,
            )
            .unwrap();
        }
        assert_eq!(host.write_pos, 5000);
        let split_flags = u32::from_le_bytes(mem.borrow()[16..20].try_into().unwrap());
        assert_eq!(
            split_flags,
            SOUND_PCM_FLAG_ACTIVE | rt_shared::sound::SOUND_PCM_FLAG_SPLIT_AXIS
        );
        assert_eq!(mem.borrow()[SOUND_PCM_HEADER_BYTES], 0u8);
        assert_eq!(mem.borrow()[SOUND_PCM_HEADER_BYTES + 1], 1u8);

        mem.borrow_mut()[28..32].copy_from_slice(&5000u32.to_le_bytes());
        host.last_push_at = None;
        let changed = host
            .tick_jlink(
                Some(base),
                true,
                1.5,
                SoundAxisMode::Split,
                false,
                10.0,
                read,
                write,
            )
            .unwrap();
        assert!(changed);
        assert!(!host.playing);
        let flags_after = u32::from_le_bytes(mem.borrow()[16..20].try_into().unwrap());
        assert_eq!(flags_after, 0);
    }

    #[test]
    fn prefill_invokes_keepalive_between_write_chunks() {
        let base = 0x2000_1000u32;
        let mem = RefCell::new(vec![0u8; SOUND_PCM_HEADER_BYTES + SOUND_PCM_RING_SIZE]);
        {
            let mut m = mem.borrow_mut();
            m[0..4].copy_from_slice(&SOUND_PCM_MAGIC.to_le_bytes());
            m[4..8].copy_from_slice(&SOUND_PCM_VERSION.to_le_bytes());
            m[8..12].copy_from_slice(&(SOUND_PCM_RING_SIZE as u32).to_le_bytes());
        }
        let read = |addr: u32, out: &mut [u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            out.copy_from_slice(&mem.borrow()[off..off + out.len()]);
            Ok(())
        };
        let write = |addr: u32, data: &[u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            mem.borrow_mut()[off..off + data.len()].copy_from_slice(data);
            Ok(())
        };
        let mut keepalives = 0usize;
        let mut host = AudioStreamHost::default();
        host.load_track(make_test_track(4096));
        host.resume_or_start().unwrap();
        host.tick_jlink_with_keepalive(
            Some(base),
            true,
            1.0,
            SoundAxisMode::D,
            false,
            10.0,
            read,
            write,
            &mut || {
                keepalives += 1;
                Ok(())
            },
        )
        .unwrap();
        assert!(keepalives >= PREFILL_BYTES / AUDIO_WRITE_CHUNK_BYTES);
    }

    #[test]
    fn pull_pcm_pdo_packet_streams_band_and_emits_clean_stop() {
        let mut host = AudioStreamHost::default();
        let proj = BandProject::demo("rock");
        host.band_sync_project(&proj, true, 1.0, 0);
        host.band_start_or_resume(0.0);

        let t0 = Instant::now();
        let mut total_bytes = 0usize;
        for ms in 0..25u64 {
            let pkt = host
                .pull_pcm_pdo_packet(
                    t0 + Duration::from_millis(ms),
                    true,
                    1.2,
                    SoundAxisMode::Split,
                    true,
                    10.0,
                )
                .expect("active band must emit PCM-over-PDO packet");
            let magic = f32::from_bits(pkt[5]);
            assert_eq!(magic, rt_shared::sound::SOUND_PCM_PDO_MAGIC_BASE + 2.0);
            let hdr = pkt[6];
            let count = (hdr & 0x1f) as usize;
            let active = ((hdr >> 5) & 1) != 0;
            assert!(active);
            assert!(count > 0 && count <= SOUND_PCM_PDO_MAX_BYTES);
            total_bytes += count;
        }
        assert!(total_bytes >= 400);

        host.band_stop();
        let stop_pkt = host
            .pull_pcm_pdo_packet(
                t0 + Duration::from_millis(26),
                true,
                1.2,
                SoundAxisMode::Split,
                true,
                10.0,
            )
            .expect("stop must emit one deactivation packet");
        assert_eq!((stop_pkt[6] >> 5) & 1, 0);
        assert!(
            host.pull_pcm_pdo_packet(
                t0 + Duration::from_millis(27),
                true,
                1.2,
                SoundAxisMode::Split,
                true,
                10.0,
            )
            .is_none()
        );
    }

    #[test]
    fn jlink_ring_start_preserves_mcu_read_pos_and_handles_u32_wraparound() {
        let base = 0x2000_2000u32;
        let mem = RefCell::new(vec![0u8; SOUND_PCM_HEADER_BYTES + SOUND_PCM_RING_SIZE]);
        {
            let mut m = mem.borrow_mut();
            m[0..4].copy_from_slice(&SOUND_PCM_MAGIC.to_le_bytes());
            m[4..8].copy_from_slice(&SOUND_PCM_VERSION.to_le_bytes());
            m[8..12].copy_from_slice(&(SOUND_PCM_RING_SIZE as u32).to_le_bytes());
            m[28..32].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        }
        let read = |addr: u32, out: &mut [u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            out.copy_from_slice(&mem.borrow()[off..off + out.len()]);
            Ok(())
        };
        let write = |addr: u32, data: &[u8]| -> Result<(), String> {
            let off = (addr - base) as usize;
            assert!(
                !(off < 32 && off + data.len() > 28),
                "host must never overwrite MCU-owned read_pos at +28"
            );
            mem.borrow_mut()[off..off + data.len()].copy_from_slice(data);
            Ok(())
        };

        let mut host = AudioStreamHost::default();
        host.load_track(make_test_track(16_000));
        host.resume_or_start().unwrap();
        host.tick_jlink(
            Some(base),
            true,
            1.0,
            SoundAxisMode::D,
            true,
            10.0,
            read,
            write,
        )
        .unwrap();
        assert_eq!(
            u32::from_le_bytes(mem.borrow()[28..32].try_into().unwrap()),
            0xDEAD_BEEF
        );

        host.write_pos = u32::MAX - 100;
        host.last_mcu_read_pos = u32::MAX - 600;
        host.played_samples = 3_999;
        let wrapped_read_pos = u32::MAX.wrapping_add(201);
        mem.borrow_mut()[28..32].copy_from_slice(&wrapped_read_pos.to_le_bytes());
        host.write_pos = wrapped_read_pos.wrapping_add(512);
        host.last_push_at = None;
        host.tick_jlink(
            Some(base),
            true,
            1.0,
            SoundAxisMode::D,
            true,
            10.0,
            read,
            write,
        )
        .unwrap();
        assert_eq!(host.played_samples, 4_800);
        assert!((host.position_s - 0.3).abs() < 1e-6);
    }
}
