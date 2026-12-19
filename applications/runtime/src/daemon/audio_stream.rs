use actuator_motion::midi::{
    AudioTrack, SOUND_PCM_FLAG_ACTIVE, SOUND_PCM_FLAG_TORQUE_AXIS, SOUND_PCM_HEADER_BYTES,
    SOUND_PCM_MAGIC, SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE, SOUND_PCM_VERSION,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const PREFILL_BYTES: usize = 3072;
const REFILL_LOW_WATER: usize = 3200;
const RING_GUARD_BYTES: usize = 64;
const MAX_CHUNK_PER_TICK: usize = 1024;
const PUSH_MIN_INTERVAL: Duration = Duration::from_millis(12);

#[derive(Default)]
pub struct AudioStreamHost {
    pub track: Option<AudioTrack>,
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub buffer_pct: f64,
    pub underruns: u32,
    pub last_error: Option<String>,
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
}

impl AudioStreamHost {
    pub fn load_track(&mut self, track: AudioTrack) {
        self.stop_and_clear_hw();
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
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.buffer_pct = 0.0;
        self.sample_cursor = 0;
        self.start_sample = 0;
        self.needs_reseek = false;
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
        if self.playing && !self.paused {
            self.needs_reseek = true;
            self.stream_active_on_hw = false;
        }
    }

    pub fn resume_or_start(&mut self) -> Result<(), String> {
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
        self.playing && !self.paused && self.track.is_some()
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
                "supported": supported,
                "transportSupported": transport_supported,
                "waveform": [],
                "waveformRms": [],
                "error": self.last_error,
            })
        }
    }

    /// Services the firmware `sound_pcm_stream` ring buffer over J-Link RAM R/W.
    /// Returns `Ok(true)` if playback state changed (e.g. finished or errored) so caller bumps revision.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_jlink(
        &mut self,
        pcm_addr: Option<u32>,
        drive_enabled: bool,
        amplitude_a: f64,
        torque_axis: bool,
        loop_enabled: bool,
        current_limit_a: f64,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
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
            self.last_error = Some("当前固件暂不支持 MP3 音频流，请重新编译并烧录固件".into());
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
                self.last_error =
                    Some("当前固件暂不支持 MP3 音频流，请重新编译并烧录固件".into());
                return Ok(true);
            }
            self.verified_addr = Some(addr);
        }

        let amp_a = amplitude_a.clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE
            | if torque_axis {
                SOUND_PCM_FLAG_TORQUE_AXIS
            } else {
                0
            };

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
            // Disarm first while loading initial ring contents so firmware waits cleanly.
            write(addr + 16, &0u32.to_le_bytes())?;
            write_ring_bytes(addr, 0, &chunk, &write)?;
            self.write_pos = chunk.len() as u32;

            // Write header fields [sample_rate_hz, flags=0, generation, write_pos, read_pos=0, amp, underruns=0, seek_pos=0]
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
            // Activate stream once ring and header are committed.
            write(addr + 16, &flags.to_le_bytes())?;
            self.last_amp_sent = amp_a;
            self.last_flags_sent = flags;
            self.stream_active_on_hw = true;
            self.buffer_pct = (self.write_pos as f64 / SOUND_PCM_RING_SIZE as f64) * 100.0;
            self.last_push_at = Some(Instant::now());
            return Ok(false);
        }

        // Update live amplitude / axis immediately if changed.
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
                    write_ring_bytes(addr, self.write_pos, &chunk, &write)?;
                    self.write_pos = self.write_pos.wrapping_add(chunk.len() as u32);
                    write(addr + 24, &self.write_pos.to_le_bytes())?;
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
        while out.len() < max_bytes {
            if self.sample_cursor >= samples.len() {
                if loop_enabled {
                    self.sample_cursor = 0;
                } else {
                    break;
                }
            }
            let take = (max_bytes - out.len()).min(samples.len() - self.sample_cursor);
            out.extend_from_slice(&samples[self.sample_cursor..self.sample_cursor + take]);
            self.sample_cursor += take;
        }
    }
}

fn write_ring_bytes(
    base_addr: u32,
    write_pos: u32,
    data: &[u8],
    write: &impl Fn(u32, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    if data.is_empty() {
        return Ok(());
    }
    let data_base = base_addr + SOUND_PCM_HEADER_BYTES as u32;
    let start = (write_pos as usize) & SOUND_PCM_RING_MASK;
    let first = data.len().min(SOUND_PCM_RING_SIZE - start);
    write(data_base + start as u32, &data[..first])?;
    if first < data.len() {
        write(data_base, &data[first..])?;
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

        // First tick prefills 3072 bytes and activates stream.
        host.tick_jlink(Some(base), true, 1.5, false, false, 10.0, read, write)
            .unwrap();
        assert!(host.playing);
        assert_eq!(host.write_pos, 3072);
        let flags = u32::from_le_bytes(mem.borrow()[16..20].try_into().unwrap());
        assert_eq!(flags, SOUND_PCM_FLAG_ACTIVE);

        // Simulate firmware consuming 2500 bytes, then force next push across ring wrap-around.
        mem.borrow_mut()[28..32].copy_from_slice(&2500u32.to_le_bytes());
        host.last_push_at = None;
        host.tick_jlink(Some(base), true, 1.5, false, false, 10.0, read, write)
            .unwrap();
        assert_eq!(host.write_pos, 4096);

        // Consume more and push remainder (904 bytes wrapping to offset 0 of ring!).
        mem.borrow_mut()[28..32].copy_from_slice(&3600u32.to_le_bytes());
        host.last_push_at = None;
        host.tick_jlink(Some(base), true, 1.5, false, false, 10.0, read, write)
            .unwrap();
        assert_eq!(host.write_pos, 5000);
        // Verify wrapped byte at ring[0] equals sample[4096] == (4096 & 0xff) == 0.
        assert_eq!(mem.borrow()[SOUND_PCM_HEADER_BYTES], 0u8);
        assert_eq!(mem.borrow()[SOUND_PCM_HEADER_BYTES + 1], 1u8);

        // Simulate firmware finishing all 5000 bytes -> host stops and disarms flags.
        mem.borrow_mut()[28..32].copy_from_slice(&5000u32.to_le_bytes());
        host.last_push_at = None;
        let changed = host
            .tick_jlink(Some(base), true, 1.5, false, false, 10.0, read, write)
            .unwrap();
        assert!(changed);
        assert!(!host.playing);
        let flags_after = u32::from_le_bytes(mem.borrow()[16..20].try_into().unwrap());
        assert_eq!(flags_after, 0);
    }
}
