use super::mic_capture::{AudioInputDevice, AudioSourceKind, MicCapture, list_input_devices};
use rt_shared::sound::{
    AudioTrack, LiveKeyboardPcmSynth, MidiPcmFrame, MidiPcmSynth, SOUND_PCM_FLAG_ACTIVE,
    SOUND_PCM_HEADER_BYTES, SOUND_PCM_MAGIC, SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE,
    SOUND_PCM_SAMPLE_RATE_HZ, SOUND_PCM_VERSION, SPECTRUM_BANDS, SPECTRUM_FFT_SIZE, SoundAxisMode,
    ToneProcessor, ToneSettings, build_voice_track_from_mono, compute_pcm_spectrum,
    compute_ulaw_spectrum, ulaw_decode, ulaw_encode, write_pcm16_mono_wav,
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
    last_amp_sent: f32,
    last_flags_sent: u32,
    needs_stop_flush: bool,
    needs_reseek: bool,
    last_push_at: Option<Instant>,
    tone: ToneSettings,
    tone_proc: ToneProcessor,
    kb_synth: LiveKeyboardPcmSynth,
    midi_synth: MidiPcmSynth,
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
            last_amp_sent: 0.0,
            last_flags_sent: 0,
            needs_stop_flush: false,
            needs_reseek: false,
            last_push_at: None,
            tone: ToneSettings::default(),
            tone_proc: ToneProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ),
            kb_synth: LiveKeyboardPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
            midi_synth: MidiPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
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
        if let Some(mic) = &self.mic {
            mic.shared.set_tone(clamped);
        }
    }

    pub fn midi_sync_frame(&mut self, frame: &MidiPcmFrame) {
        let was_active = self.midi_synth.is_active();
        if self.playing {
            self.playing = false;
            self.paused = false;
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
        if !was_active {
            self.needs_stop_flush = false;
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
        self.stop_and_clear_hw();
        self.tone_proc = ToneProcessor::new(track.sample_rate_hz.max(8000));
        self.tone_proc.update(self.tone);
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
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.mic_active = false;
        self.playing = false;
        self.paused = false;
        self.buffer_pct = 0.0;
        self.stream_active_on_hw = false;
        self.verified_addr = None;
        self.needs_stop_flush = false;
        self.needs_reseek = false;
        self.last_push_at = None;
    }

    pub fn stop(&mut self) {
        self.stop_mic();
        self.kb_synth.reset();
        self.midi_synth.reset();
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.buffer_pct = 0.0;
        self.sample_cursor = 0;
        self.start_sample = 0;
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
        let label = cap.active_label.clone();
        self.live_label = label.clone();
        drop_mic_async(self.mic.replace(cap));
        self.mic_active = true;
        self.last_error = None;
        self.needs_stop_flush = false;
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
            let end = (center + SPECTRUM_FFT_SIZE / 2).min(track.ulaw_samples.len());
            let start = end.saturating_sub(SPECTRUM_FFT_SIZE);
            if self.tone.is_neutral() {
                return compute_ulaw_spectrum(&track.ulaw_samples[start..end], sr);
            }
            let mut proc = ToneProcessor::new(sr);
            proc.update(self.tone);
            let mut pcm = Vec::with_capacity(end - start);
            for &u in &track.ulaw_samples[start..end] {
                pcm.push(proc.process_sample(ulaw_decode(u)));
            }
            return compute_pcm_spectrum(&pcm, sr);
        }
        [0u8; SPECTRUM_BANDS]
    }

    pub fn resume_or_start(&mut self) -> Result<(), String> {
        self.stop_mic();
        self.cancel_recording();
        self.kb_synth.reset();
        self.midi_synth.reset();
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
        self.needs_reseek = true;
        self.stream_active_on_hw = false;
        self.last_push_at = None;
        Ok(())
    }

    fn stop_and_clear_hw(&mut self) {
        if self.stream_active_on_hw {
            self.needs_stop_flush = true;
        }
        self.stream_active_on_hw = false;
    }

    pub fn is_active(&self) -> bool {
        (self.playing && !self.paused && self.track.is_some())
            || self.kb_synth.is_active()
            || self.midi_synth.is_active()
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
            if let Some(addr) = pcm_addr
                && self.verified_addr == Some(addr)
            {
                let _ = write(addr + 16, &0u32.to_le_bytes());
            }
            self.stream_active_on_hw = false;
            self.buffer_pct = 0.0;
            return Ok(false);
        }

        if self.mic_active {
            return self.tick_mic_jlink(
                pcm_addr,
                drive_enabled,
                amplitude_a,
                axis_mode,
                current_limit_a,
                read,
                write,
                keepalive,
            );
        }

        if self.kb_synth.is_active() {
            return self.tick_kb_jlink(
                pcm_addr,
                drive_enabled,
                amplitude_a,
                axis_mode,
                current_limit_a,
                read,
                write,
                keepalive,
            );
        }

        if self.midi_synth.is_active() {
            return self.tick_midi_pcm_jlink(
                pcm_addr,
                drive_enabled,
                amplitude_a,
                axis_mode,
                current_limit_a,
                read,
                write,
                keepalive,
            );
        }

        if !self.playing || self.paused || self.track.is_none() {
            if self.stream_active_on_hw {
                if let Some(addr) = pcm_addr
                    && self.verified_addr == Some(addr)
                {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                }
                self.stream_active_on_hw = false;
                self.buffer_pct = 0.0;
            }
            return Ok(false);
        }

        if !drive_enabled {
            if self.stream_active_on_hw {
                if let Some(addr) = pcm_addr
                    && self.verified_addr == Some(addr)
                {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                }
                self.stream_active_on_hw = false;
                self.buffer_pct = 0.0;
            }
            return Ok(false);
        }

        let Some(addr) = pcm_addr else {
            self.playing = false;
            self.paused = false;
            self.last_error = Some("当前固件暂不支持 MP3 音频流, 请重新编译并烧录固件".into());
            return Ok(true);
        };

        if self.verified_addr != Some(addr) {
            let mut hdr = [0u8; 12];
            read(addr, &mut hdr)?;
            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
            let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
            let capacity = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            if magic != SOUND_PCM_MAGIC
                || version != SOUND_PCM_VERSION
                || capacity as usize != SOUND_PCM_RING_SIZE
            {
                self.playing = false;
                self.paused = false;
                self.last_error = Some("当前固件暂不支持 MP3 音频流, 请重新编译并烧录固件".into());
                return Ok(true);
            }
            self.verified_addr = Some(addr);
        }

        let amp_a = amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE | axis_mode.pcm_flags();

        if !self.stream_active_on_hw || self.needs_reseek {
            self.needs_reseek = false;
            self.generation = self.generation.wrapping_add(1).max(1);
            self.write_pos = 0;
            self.underruns = 0;
            let sample_rate_hz = self.track.as_ref().unwrap().sample_rate_hz;
            let mut chunk = Vec::with_capacity(PREFILL_BYTES);
            self.fill_chunk(&mut chunk, PREFILL_BYTES, loop_enabled);
            if chunk.is_empty() {
                self.playing = false;
                self.paused = false;
                return Ok(true);
            }
            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write, keepalive)?;
            keepalive()?;
            self.write_pos = chunk.len() as u32;

            let mut hdr = [0u8; 32];
            hdr[0..4].copy_from_slice(&sample_rate_hz.to_le_bytes());
            hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            hdr[8..12].copy_from_slice(&self.generation.to_le_bytes());
            hdr[12..16].copy_from_slice(&self.write_pos.to_le_bytes());
            hdr[16..20].copy_from_slice(&0u32.to_le_bytes());
            hdr[20..24].copy_from_slice(&amp_a.to_le_bytes());
            hdr[24..28].copy_from_slice(&0u32.to_le_bytes());
            hdr[28..32].copy_from_slice(&0u32.to_le_bytes());
            write(addr + 12, &hdr)?;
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

        if self
            .last_push_at
            .is_some_and(|t| t.elapsed() < PUSH_MIN_INTERVAL)
        {
            return Ok(false);
        }
        self.last_push_at = Some(Instant::now());

        let mut status = [0u8; 12];
        read(addr + 28, &mut status)?;
        let read_pos = u32::from_le_bytes(status[0..4].try_into().unwrap());
        let underruns = u32::from_le_bytes(status[8..12].try_into().unwrap());
        self.underruns = underruns;

        let buffered = self.write_pos.wrapping_sub(read_pos) as usize;
        let buffered = buffered.min(SOUND_PCM_RING_SIZE);
        self.buffer_pct = (buffered as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;

        let (total_samples, sample_rate_hz, duration_s) = {
            let t = self.track.as_ref().unwrap();
            (t.ulaw_samples.len(), t.sample_rate_hz.max(1), t.duration_s)
        };
        if total_samples > 0 {
            let played = self.start_sample.saturating_add(read_pos as usize);
            let cur_idx = if loop_enabled {
                played % total_samples
            } else {
                played.min(total_samples)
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
            let free = SOUND_PCM_RING_SIZE
                .saturating_sub(buffered)
                .saturating_sub(RING_GUARD_BYTES);
            let want = free.min(MAX_CHUNK_PER_TICK);
            if want > 0 {
                let mut chunk = Vec::with_capacity(want);
                self.fill_chunk(&mut chunk, want, loop_enabled);
                if !chunk.is_empty() {
                    write_ring_bytes(addr, self.write_pos, &chunk, &write, keepalive)?;
                    self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                    write(addr + 24, &self.write_pos.to_le_bytes())?;
                    keepalive()?;
                    let new_buf = (buffered + chunk.len()).min(SOUND_PCM_RING_SIZE);
                    self.buffer_pct = (new_buf as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
                }
            }
        }

        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_kb_jlink(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        keepalive: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        if !drive_enabled {
            if self.stream_active_on_hw {
                if let Some(addr) = pcm_addr
                    && self.verified_addr == Some(addr)
                {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                }
                self.stream_active_on_hw = false;
                self.buffer_pct = 0.0;
            }
            return Ok(false);
        }
        let Some(addr) = pcm_addr else {
            self.kb_synth.reset();
            return Ok(false);
        };
        if self.verified_addr != Some(addr) {
            let mut hdr = [0u8; 12];
            read(addr, &mut hdr)?;
            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
            let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
            let capacity = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            if magic != SOUND_PCM_MAGIC
                || version != SOUND_PCM_VERSION
                || capacity as usize != SOUND_PCM_RING_SIZE
            {
                self.kb_synth.reset();
                return Ok(false);
            }
            self.verified_addr = Some(addr);
        }

        let amp_a = amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE | axis_mode.pcm_flags();

        if !self.stream_active_on_hw || self.needs_reseek {
            self.needs_reseek = false;
            self.generation = self.generation.wrapping_add(1).max(1);
            self.write_pos = 0;
            self.underruns = 0;
            let mut chunk = Vec::with_capacity(KB_PREFILL_BYTES);
            self.kb_synth.render_ulaw(KB_PREFILL_BYTES, &mut chunk);
            if chunk.is_empty() {
                return Ok(false);
            }
            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write, keepalive)?;
            keepalive()?;
            self.write_pos = chunk.len() as u32;

            let mut hdr = [0u8; 32];
            hdr[0..4].copy_from_slice(&SOUND_PCM_SAMPLE_RATE_HZ.to_le_bytes());
            hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            hdr[8..12].copy_from_slice(&self.generation.to_le_bytes());
            hdr[12..16].copy_from_slice(&self.write_pos.to_le_bytes());
            hdr[16..20].copy_from_slice(&0u32.to_le_bytes());
            hdr[20..24].copy_from_slice(&amp_a.to_le_bytes());
            hdr[24..28].copy_from_slice(&0u32.to_le_bytes());
            hdr[28..32].copy_from_slice(&0u32.to_le_bytes());
            write(addr + 12, &hdr)?;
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

        if self
            .last_push_at
            .is_some_and(|t| t.elapsed() < KB_PUSH_INTERVAL)
        {
            return Ok(false);
        }
        self.last_push_at = Some(Instant::now());

        let mut status = [0u8; 12];
        read(addr + 28, &mut status)?;
        let read_pos = u32::from_le_bytes(status[0..4].try_into().unwrap());
        self.underruns = u32::from_le_bytes(status[8..12].try_into().unwrap());

        let buffered = (self.write_pos.wrapping_sub(read_pos) as usize).min(SOUND_PCM_RING_SIZE);
        self.buffer_pct = (buffered as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;

        if buffered < KB_TARGET_BUFFERED {
            let free = SOUND_PCM_RING_SIZE
                .saturating_sub(buffered)
                .saturating_sub(RING_GUARD_BYTES);
            let want = free
                .min(KB_TARGET_BUFFERED.saturating_sub(buffered) + 160)
                .min(MAX_CHUNK_PER_TICK);
            if want > 0 {
                let mut chunk = Vec::with_capacity(want);
                self.kb_synth.render_ulaw(want, &mut chunk);
                if !chunk.is_empty() {
                    write_ring_bytes(addr, self.write_pos, &chunk, &write, keepalive)?;
                    self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                    write(addr + 24, &self.write_pos.to_le_bytes())?;
                    keepalive()?;
                    let new_buf = (buffered + chunk.len()).min(SOUND_PCM_RING_SIZE);
                    self.buffer_pct = (new_buf as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
                }
            }
        }

        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_midi_pcm_jlink(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        keepalive: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        if !drive_enabled {
            if self.stream_active_on_hw {
                if let Some(addr) = pcm_addr
                    && self.verified_addr == Some(addr)
                {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                }
                self.stream_active_on_hw = false;
                self.buffer_pct = 0.0;
            }
            return Ok(false);
        }
        let Some(addr) = pcm_addr else {
            self.midi_synth.reset();
            return Ok(false);
        };
        if self.verified_addr != Some(addr) {
            let mut hdr = [0u8; 12];
            read(addr, &mut hdr)?;
            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
            let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
            let capacity = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            if magic != SOUND_PCM_MAGIC
                || version != SOUND_PCM_VERSION
                || capacity as usize != SOUND_PCM_RING_SIZE
            {
                self.midi_synth.reset();
                return Ok(false);
            }
            self.verified_addr = Some(addr);
        }

        let amp_a = amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE | axis_mode.pcm_flags();

        if !self.stream_active_on_hw || self.needs_reseek {
            self.needs_reseek = false;
            self.generation = self.generation.wrapping_add(1).max(1);
            self.write_pos = 0;
            self.underruns = 0;
            let mut chunk = Vec::with_capacity(KB_PREFILL_BYTES);
            self.midi_synth.render_ulaw(KB_PREFILL_BYTES, &mut chunk);
            if chunk.is_empty() {
                return Ok(false);
            }
            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write, keepalive)?;
            keepalive()?;
            self.write_pos = chunk.len() as u32;

            let mut hdr = [0u8; 32];
            hdr[0..4].copy_from_slice(&SOUND_PCM_SAMPLE_RATE_HZ.to_le_bytes());
            hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            hdr[8..12].copy_from_slice(&self.generation.to_le_bytes());
            hdr[12..16].copy_from_slice(&self.write_pos.to_le_bytes());
            hdr[16..20].copy_from_slice(&0u32.to_le_bytes());
            hdr[20..24].copy_from_slice(&amp_a.to_le_bytes());
            hdr[24..28].copy_from_slice(&0u32.to_le_bytes());
            hdr[28..32].copy_from_slice(&0u32.to_le_bytes());
            write(addr + 12, &hdr)?;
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

        if self
            .last_push_at
            .is_some_and(|t| t.elapsed() < KB_PUSH_INTERVAL)
        {
            return Ok(false);
        }
        self.last_push_at = Some(Instant::now());

        let mut status = [0u8; 12];
        read(addr + 28, &mut status)?;
        let read_pos = u32::from_le_bytes(status[0..4].try_into().unwrap());
        self.underruns = u32::from_le_bytes(status[8..12].try_into().unwrap());

        let buffered = (self.write_pos.wrapping_sub(read_pos) as usize).min(SOUND_PCM_RING_SIZE);
        self.buffer_pct = (buffered as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;

        if buffered < KB_TARGET_BUFFERED {
            let free = SOUND_PCM_RING_SIZE
                .saturating_sub(buffered)
                .saturating_sub(RING_GUARD_BYTES);
            let want = free
                .min(KB_TARGET_BUFFERED.saturating_sub(buffered) + 160)
                .min(MAX_CHUNK_PER_TICK);
            if want > 0 {
                let mut chunk = Vec::with_capacity(want);
                self.midi_synth.render_ulaw(want, &mut chunk);
                if !chunk.is_empty() {
                    write_ring_bytes(addr, self.write_pos, &chunk, &write, keepalive)?;
                    self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                    write(addr + 24, &self.write_pos.to_le_bytes())?;
                    keepalive()?;
                    let new_buf = (buffered + chunk.len()).min(SOUND_PCM_RING_SIZE);
                    self.buffer_pct = (new_buf as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
                }
            }
        }

        Ok(false)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_mic_jlink(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        axis_mode: SoundAxisMode,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        keepalive: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        let Some(mic) = &self.mic else {
            self.mic_active = false;
            return Ok(true);
        };
        if let Some(err) = mic.shared.take_error() {
            self.stop_mic();
            self.last_error = Some(err);
            return Ok(true);
        }
        if !drive_enabled {
            if self.stream_active_on_hw {
                if let Some(addr) = pcm_addr
                    && self.verified_addr == Some(addr)
                {
                    let _ = write(addr + 16, &0u32.to_le_bytes());
                }
                self.stream_active_on_hw = false;
                self.buffer_pct = 0.0;
            }
            mic.shared.trim_to_latest(MIC_PREFILL_BYTES);
            return Ok(false);
        }
        let Some(addr) = pcm_addr else {
            self.stop_mic();
            self.last_error = Some("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
            return Ok(true);
        };
        if self.verified_addr != Some(addr) {
            let mut hdr = [0u8; 12];
            read(addr, &mut hdr)?;
            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
            let version = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
            let capacity = u32::from_le_bytes(hdr[8..12].try_into().unwrap());
            if magic != SOUND_PCM_MAGIC
                || version != SOUND_PCM_VERSION
                || capacity as usize != SOUND_PCM_RING_SIZE
            {
                self.stop_mic();
                self.last_error = Some("当前固件暂不支持音频流, 请重新编译并烧录固件".into());
                return Ok(true);
            }
            self.verified_addr = Some(addr);
        }

        let amp_a = amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE | axis_mode.pcm_flags();

        if !self.stream_active_on_hw || self.needs_reseek {
            if mic.shared.available() < MIC_PREFILL_BYTES {
                return Ok(false);
            }
            self.needs_reseek = false;
            self.generation = self.generation.wrapping_add(1).max(1);
            self.write_pos = 0;
            self.underruns = 0;
            mic.shared.trim_to_latest(MIC_TARGET_BUFFERED);
            let mut chunk = Vec::with_capacity(MIC_TARGET_BUFFERED);
            mic.shared.drain_into(&mut chunk, MIC_TARGET_BUFFERED);
            if chunk.is_empty() {
                return Ok(false);
            }
            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write, keepalive)?;
            keepalive()?;
            self.write_pos = chunk.len() as u32;

            let mut hdr = [0u8; 32];
            hdr[0..4].copy_from_slice(&SOUND_PCM_SAMPLE_RATE_HZ.to_le_bytes());
            hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
            hdr[8..12].copy_from_slice(&self.generation.to_le_bytes());
            hdr[12..16].copy_from_slice(&self.write_pos.to_le_bytes());
            hdr[16..20].copy_from_slice(&0u32.to_le_bytes());
            hdr[20..24].copy_from_slice(&amp_a.to_le_bytes());
            hdr[24..28].copy_from_slice(&0u32.to_le_bytes());
            hdr[28..32].copy_from_slice(&0u32.to_le_bytes());
            write(addr + 12, &hdr)?;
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

        if self
            .last_push_at
            .is_some_and(|t| t.elapsed() < MIC_PUSH_INTERVAL)
        {
            return Ok(false);
        }
        self.last_push_at = Some(Instant::now());

        let mut status = [0u8; 12];
        read(addr + 28, &mut status)?;
        let read_pos = u32::from_le_bytes(status[0..4].try_into().unwrap());
        self.underruns = u32::from_le_bytes(status[8..12].try_into().unwrap());

        let buffered = (self.write_pos.wrapping_sub(read_pos) as usize).min(SOUND_PCM_RING_SIZE);
        self.buffer_pct = (buffered as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;

        if buffered >= MIC_TARGET_BUFFERED + 320 {
            mic.shared.trim_to_latest(MIC_PREFILL_BYTES);
            return Ok(false);
        }

        let avail = mic.shared.available();
        if avail > 0 && buffered < MIC_TARGET_BUFFERED {
            let free = SOUND_PCM_RING_SIZE
                .saturating_sub(buffered)
                .saturating_sub(RING_GUARD_BYTES);
            let want = free
                .min(MIC_TARGET_BUFFERED.saturating_sub(buffered) + 320)
                .min(MAX_CHUNK_PER_TICK)
                .min(avail);
            if want > 0 {
                let mut chunk = Vec::with_capacity(want);
                mic.shared.drain_into(&mut chunk, want);
                if !chunk.is_empty() {
                    write_ring_bytes(addr, self.write_pos, &chunk, &write, keepalive)?;
                    self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                    write(addr + 24, &self.write_pos.to_le_bytes())?;
                    keepalive()?;
                    let new_buf = (buffered + chunk.len()).min(SOUND_PCM_RING_SIZE);
                    self.buffer_pct = (new_buf as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
                }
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
        let neutral = self.tone.is_neutral();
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
}
