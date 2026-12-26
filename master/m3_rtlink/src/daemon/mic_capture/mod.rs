use rt_shared::sound::{
    AcousticCompFilter, LiveVoiceProcessor, SOUND_PCM_SAMPLE_RATE_HZ, SPECTRUM_BANDS,
    SPECTRUM_FFT_SIZE, ToneSettings, compute_ulaw_spectrum,
};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicI8, AtomicU16, AtomicU32, AtomicU64, Ordering},
};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod platform {
    use super::*;

    pub(super) struct PlatformCapture;

    impl PlatformCapture {
        pub(super) fn start(
            _source: AudioSourceKind,
            _device_id: &str,
            _shared: Arc<MicShared>,
        ) -> Result<(Self, String), String> {
            Err("当前操作系统暂不支持实时音频采集".into())
        }
    }

    pub(super) fn list_devices() -> Vec<AudioInputDevice> {
        Vec::new()
    }
}

const MAX_QUEUE_BYTES: usize = 3200;
const MAX_RECORD_SAMPLES: usize = 5 * 60 * SOUND_PCM_SAMPLE_RATE_HZ as usize;
const MAX_MONITOR_SAMPLES: usize = 2 * SOUND_PCM_SAMPLE_RATE_HZ as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioSourceKind {
    Loopback,
    VirtualSpeaker,
    Mic,
}

impl AudioSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loopback => "loopback",
            Self::VirtualSpeaker => "virtual_speaker",
            Self::Mic => "mic",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "loopback" | "system" | "speaker" => Self::Loopback,
            "virtual_speaker" | "virtual" | "sink" => Self::VirtualSpeaker,
            _ => Self::Mic,
        }
    }

    pub fn default_speaker_for_platform() -> Self {
        #[cfg(target_os = "linux")]
        {
            Self::VirtualSpeaker
        }
        #[cfg(not(target_os = "linux"))]
        {
            Self::Loopback
        }
    }

    pub fn is_music_mode(self) -> bool {
        matches!(self, Self::Loopback | Self::VirtualSpeaker)
    }

    pub fn default_label(self) -> &'static str {
        match self {
            Self::Loopback => "系统声音",
            Self::VirtualSpeaker => "虚拟扬声器",
            Self::Mic => "麦克风",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioInputDevice {
    pub id: String,
    pub label: String,
    pub is_virtual: bool,
}

impl AudioInputDevice {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "label": self.label,
            "isVirtual": self.is_virtual,
        })
    }
}

pub fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "blackhole",
        "vb-audio",
        "cable output",
        "virtual cable",
        "voicemeeter",
        "soundflower",
        "loopback",
        "abd-foc",
        "background music",
        "existential audio",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub fn list_input_devices() -> Vec<AudioInputDevice> {
    platform::list_devices()
}

pub struct MicShared {
    queue: Mutex<VecDeque<u8>>,
    recent: Mutex<VecDeque<u8>>,
    spectrum: Mutex<[u8; SPECTRUM_BANDS]>,
    error: Mutex<Option<String>>,
    record_pcm: Mutex<Option<Vec<f32>>>,
    monitor_pcm: Mutex<Option<VecDeque<f32>>>,
    acoustic_comp: Mutex<Option<AcousticCompFilter>>,
    acoustic_gen: AtomicU64,
    level_bits: AtomicU32,
    gain_bits: AtomicU32,
    noise_gate: AtomicBool,
    music_mode: AtomicBool,
    bass_bits: AtomicU32,
    mid_bits: AtomicU32,
    treble_bits: AtomicU32,
    effects_mask: AtomicU16,
    voice_pitch_st: AtomicI8,
}

impl MicShared {
    fn new(
        gain: f32,
        noise_gate: bool,
        music_mode: bool,
        tone: ToneSettings,
        record_raw: bool,
        monitor_raw: bool,
    ) -> Self {
        let tone = tone.clamped();
        Self {
            queue: Mutex::new(VecDeque::with_capacity(MAX_QUEUE_BYTES)),
            recent: Mutex::new(VecDeque::with_capacity(SPECTRUM_FFT_SIZE)),
            spectrum: Mutex::new([0u8; SPECTRUM_BANDS]),
            error: Mutex::new(None),
            record_pcm: Mutex::new(
                record_raw.then(|| Vec::with_capacity(SOUND_PCM_SAMPLE_RATE_HZ as usize * 8)),
            ),
            monitor_pcm: Mutex::new(
                monitor_raw.then(|| VecDeque::with_capacity(SOUND_PCM_SAMPLE_RATE_HZ as usize)),
            ),
            acoustic_comp: Mutex::new(None),
            acoustic_gen: AtomicU64::new(0),
            level_bits: AtomicU32::new(0.0f32.to_bits()),
            gain_bits: AtomicU32::new(gain.clamp(0.25, 8.0).to_bits()),
            noise_gate: AtomicBool::new(noise_gate),
            music_mode: AtomicBool::new(music_mode),
            bass_bits: AtomicU32::new((tone.bass_db as f32).to_bits()),
            mid_bits: AtomicU32::new((tone.mid_db as f32).to_bits()),
            treble_bits: AtomicU32::new((tone.treble_db as f32).to_bits()),
            effects_mask: AtomicU16::new(tone.effects_mask),
            voice_pitch_st: AtomicI8::new(tone.voice_pitch_st),
        }
    }

    #[allow(dead_code)]
    pub(super) fn push_raw_pcm(&self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        if let Ok(mut slot) = self.record_pcm.lock()
            && let Some(buf) = slot.as_mut()
            && buf.len() < MAX_RECORD_SAMPLES
        {
            let take = samples.len().min(MAX_RECORD_SAMPLES - buf.len());
            buf.extend_from_slice(&samples[..take]);
        }
        if let Ok(mut slot) = self.monitor_pcm.lock()
            && let Some(ring) = slot.as_mut()
        {
            if ring.len() + samples.len() > MAX_MONITOR_SAMPLES {
                let drop_n = (ring.len() + samples.len()) - MAX_MONITOR_SAMPLES;
                for _ in 0..drop_n.min(ring.len()) {
                    ring.pop_front();
                }
            }
            ring.extend(samples.iter().copied());
        }
    }

    pub fn drain_monitor_pcm(&self, out: &mut Vec<f32>) {
        if let Ok(mut slot) = self.monitor_pcm.lock()
            && let Some(ring) = slot.as_mut()
        {
            out.reserve(ring.len());
            while let Some(s) = ring.pop_front() {
                out.push(s);
            }
        }
    }

    pub fn set_acoustic_comp(&self, filter: Option<AcousticCompFilter>) {
        if let Ok(mut slot) = self.acoustic_comp.lock() {
            *slot = filter;
            self.acoustic_gen.fetch_add(1, Ordering::Release);
        }
    }

    #[allow(dead_code)]
    pub(super) fn sync_acoustic_comp(&self, dsp: &mut LiveVoiceProcessor, seen_gen: &mut u64) {
        let gen_now = self.acoustic_gen.load(Ordering::Acquire);
        if gen_now == *seen_gen {
            return;
        }
        if let Ok(slot) = self.acoustic_comp.lock() {
            dsp.set_acoustic_comp(slot.as_ref());
            *seen_gen = gen_now;
        }
    }

    pub fn recorded_duration_s(&self) -> f64 {
        self.record_pcm
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(Vec::len))
            .unwrap_or(0) as f64
            / f64::from(SOUND_PCM_SAMPLE_RATE_HZ)
    }

    pub fn take_recorded_pcm(&self) -> Vec<f32> {
        self.record_pcm
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or_default()
    }

    pub fn spectrum_bands(&self) -> [u8; SPECTRUM_BANDS] {
        self.spectrum.lock().map_or([0u8; SPECTRUM_BANDS], |s| *s)
    }

    #[allow(dead_code)]
    pub(super) fn set_error(&self, msg: String) {
        if let Ok(mut slot) = self.error.lock() {
            *slot = Some(msg);
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut slot| slot.take())
    }

    pub fn level_pct(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    pub fn set_params(&self, gain: Option<f32>, noise_gate: Option<bool>) {
        if let Some(g) = gain {
            self.gain_bits
                .store(g.clamp(0.25, 8.0).to_bits(), Ordering::Relaxed);
        }
        if let Some(ng) = noise_gate {
            self.noise_gate.store(ng, Ordering::Relaxed);
        }
    }

    pub fn set_tone(&self, tone: ToneSettings) {
        let tone = tone.clamped();
        self.bass_bits
            .store((tone.bass_db as f32).to_bits(), Ordering::Relaxed);
        self.mid_bits
            .store((tone.mid_db as f32).to_bits(), Ordering::Relaxed);
        self.treble_bits
            .store((tone.treble_db as f32).to_bits(), Ordering::Relaxed);
        self.effects_mask
            .store(tone.effects_mask, Ordering::Relaxed);
        self.voice_pitch_st
            .store(tone.voice_pitch_st, Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub(super) fn tone(&self) -> ToneSettings {
        ToneSettings {
            bass_db: f64::from(f32::from_bits(self.bass_bits.load(Ordering::Relaxed))),
            mid_db: f64::from(f32::from_bits(self.mid_bits.load(Ordering::Relaxed))),
            treble_db: f64::from(f32::from_bits(self.treble_bits.load(Ordering::Relaxed))),
            effects_mask: self.effects_mask.load(Ordering::Relaxed),
            voice_pitch_st: self.voice_pitch_st.load(Ordering::Relaxed),
        }
    }

    #[allow(dead_code)]
    pub(super) fn gain(&self) -> f32 {
        f32::from_bits(self.gain_bits.load(Ordering::Relaxed))
    }

    #[allow(dead_code)]
    pub(super) fn noise_gate(&self) -> bool {
        self.noise_gate.load(Ordering::Relaxed)
    }

    #[allow(dead_code)]
    pub(super) fn music_mode(&self) -> bool {
        self.music_mode.load(Ordering::Relaxed)
    }

    pub fn available(&self) -> usize {
        self.queue.lock().map_or(0, |q| q.len())
    }

    pub fn drain_into(&self, out: &mut Vec<u8>, max_bytes: usize) {
        if max_bytes == 0 {
            return;
        }
        if let Ok(mut q) = self.queue.lock() {
            let take = max_bytes.min(q.len());
            for _ in 0..take {
                if let Some(b) = q.pop_front() {
                    out.push(b);
                }
            }
        }
    }

    pub fn trim_to_latest(&self, keep_bytes: usize) {
        if let Ok(mut q) = self.queue.lock() {
            while q.len() > keep_bytes {
                q.pop_front();
            }
        }
    }

    #[allow(dead_code)]
    pub(super) fn push_processed(&self, bytes: &[u8], level_pct: f32) {
        self.level_bits
            .store(level_pct.clamp(0.0, 100.0).to_bits(), Ordering::Relaxed);
        if let Ok(mut q) = self.queue.lock() {
            if q.len() + bytes.len() > MAX_QUEUE_BYTES {
                let drop_n = (q.len() + bytes.len()) - MAX_QUEUE_BYTES;
                for _ in 0..drop_n.min(q.len()) {
                    q.pop_front();
                }
            }
            q.extend(bytes.iter().copied());
        }
        if !bytes.is_empty()
            && let Ok(mut rec) = self.recent.lock()
        {
            if rec.len() + bytes.len() > SPECTRUM_FFT_SIZE {
                let drop_n = (rec.len() + bytes.len()) - SPECTRUM_FFT_SIZE;
                for _ in 0..drop_n.min(rec.len()) {
                    rec.pop_front();
                }
            }
            rec.extend(bytes.iter().copied());
            let mut window = [0xFFu8; SPECTRUM_FFT_SIZE];
            let n = rec.len().min(SPECTRUM_FFT_SIZE);
            let dst_off = SPECTRUM_FFT_SIZE - n;
            for (i, &b) in rec.iter().skip(rec.len().saturating_sub(n)).enumerate() {
                window[dst_off + i] = b;
            }
            let bands = compute_ulaw_spectrum(&window, SOUND_PCM_SAMPLE_RATE_HZ);
            if let Ok(mut spec) = self.spectrum.lock() {
                *spec = bands;
            }
        }
    }
}

pub struct MicCapture {
    pub shared: Arc<MicShared>,
    pub active_label: String,
    _platform: platform::PlatformCapture,
}

impl MicCapture {
    pub fn start(
        source: AudioSourceKind,
        device_id: &str,
        gain: f32,
        noise_gate: bool,
        tone: ToneSettings,
    ) -> Result<Self, String> {
        let shared = Arc::new(MicShared::new(
            gain,
            noise_gate,
            source.is_music_mode(),
            tone,
            false,
            false,
        ));
        let (_platform, active_label) =
            platform::PlatformCapture::start(source, device_id, Arc::clone(&shared))?;
        Ok(Self {
            shared,
            active_label,
            _platform,
        })
    }

    pub fn start_recording(device_id: &str) -> Result<Self, String> {
        let shared = Arc::new(MicShared::new(
            1.6,
            false,
            false,
            ToneSettings::default(),
            true,
            false,
        ));
        let (_platform, active_label) =
            platform::PlatformCapture::start(AudioSourceKind::Mic, device_id, Arc::clone(&shared))?;
        Ok(Self {
            shared,
            active_label,
            _platform,
        })
    }

    pub fn start_acoustic_monitor(device_id: &str) -> Result<Self, String> {
        let shared = Arc::new(MicShared::new(
            1.0,
            false,
            false,
            ToneSettings::default(),
            false,
            true,
        ));
        let (_platform, active_label) =
            platform::PlatformCapture::start(AudioSourceKind::Mic, device_id, Arc::clone(&shared))?;
        Ok(Self {
            shared,
            active_label,
            _platform,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_kind_parses_and_classifies_music_mode() {
        assert_eq!(
            AudioSourceKind::parse("loopback"),
            AudioSourceKind::Loopback
        );
        assert_eq!(
            AudioSourceKind::parse("virtual_speaker"),
            AudioSourceKind::VirtualSpeaker
        );
        assert_eq!(AudioSourceKind::parse("mic"), AudioSourceKind::Mic);
        assert!(AudioSourceKind::Loopback.is_music_mode());
        assert!(AudioSourceKind::VirtualSpeaker.is_music_mode());
        assert!(!AudioSourceKind::Mic.is_music_mode());
    }

    #[test]
    fn detects_common_virtual_cable_names() {
        assert!(is_virtual_cable_name(
            "CABLE Output (VB-Audio Virtual Cable)"
        ));
        assert!(is_virtual_cable_name("BlackHole 2ch"));
        assert!(is_virtual_cable_name("ABD-FOC Motor Speaker"));
        assert!(!is_virtual_cable_name("Realtek High Definition Audio"));
    }
}
