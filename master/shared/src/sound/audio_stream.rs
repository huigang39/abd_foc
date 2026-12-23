use super::drums::DrumKind;
use super::tone::{SoundEffect, ToneProcessor, ToneSettings};
use std::collections::VecDeque;
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const SOUND_PCM_MAGIC: u32 = 0x4D43_5053;
pub const SOUND_PCM_VERSION: u32 = 1;
pub const SOUND_PCM_RING_SIZE: usize = 4096;
pub const SOUND_PCM_RING_MASK: usize = SOUND_PCM_RING_SIZE - 1;
pub const SOUND_PCM_HEADER_BYTES: usize = 64;
pub const SOUND_PCM_FLAG_ACTIVE: u32 = 1 << 0;
pub const SOUND_PCM_FLAG_TORQUE_AXIS: u32 = 1 << 1;
pub const SOUND_PCM_FLAG_SPLIT_AXIS: u32 = 1 << 2;
pub const SOUND_PCM_SAMPLE_RATE_HZ: u32 = 16_000;
const WAVEFORM_BUCKETS: usize = 1600;
const MAX_DURATION_SECONDS: usize = 15 * 60;

#[derive(Clone, Debug)]
pub struct AudioTrack {
    pub name: String,
    pub path: Option<String>,
    pub source_sample_rate_hz: u32,
    pub sample_rate_hz: u32,
    pub duration_s: f64,
    pub ulaw_samples: Vec<u8>,
    pub waveform_peaks: Vec<u8>,
    pub waveform_rms: Vec<u8>,
}

pub fn ulaw_encode(sample: f32) -> u8 {
    let x = sample.clamp(-1.0, 1.0);
    let sign = if x < 0.0 { 0x80u8 } else { 0x00u8 };
    let mut mag = (x.abs() * 32124.0 + 0.5) as i32 + 0x84;
    if mag > 0x7fff {
        mag = 0x7fff;
    }
    let mut exp = 7u8;
    let mut mask = 0x4000i32;
    while (mag & mask) == 0 && exp > 0 {
        exp -= 1;
        mask >>= 1;
    }
    let mant = ((mag >> (exp + 3)) & 0x0f) as u8;
    !(sign | (exp << 4) | mant)
}

pub fn ulaw_decode(u: u8) -> f32 {
    let u = !u;
    let sign = if (u & 0x80) != 0 { -1.0f32 } else { 1.0f32 };
    let exp = ((u >> 4) & 0x07) as u32;
    let mant = (u & 0x0f) as u32;
    let mag = (((mant << 3) + 0x84) << exp) - 0x84;
    (sign * mag as f32) * (1.0 / 32124.0)
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn highpass(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = std::f64::consts::TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: (-(1.0 + cos_w0)) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn lowpass(fs: f64, fc: f64, q: f64) -> Self {
        let w0 = std::f64::consts::TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 - cos_w0) * 0.5) / a0,
            b1: (1.0 - cos_w0) / a0,
            b2: ((1.0 - cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn peaking(fs: f64, fc: f64, q: f64, gain_db: f64) -> Self {
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = std::f64::consts::TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub fn condition_for_motor(mono: &[f32], src_rate_hz: u32, dst_rate_hz: u32) -> Vec<f32> {
    if mono.is_empty() || src_rate_hz == 0 || dst_rate_hz == 0 {
        return Vec::new();
    }
    let fs = src_rate_hz as f64;
    let mut hpf = Biquad::highpass(fs, 150.0, std::f64::consts::FRAC_1_SQRT_2);
    let mut presence = Biquad::peaking(fs, 2000.0, 0.85, 3.5);
    let aa_fc = (dst_rate_hz as f64 * 0.42).min(6800.0);
    let use_lpf = fs > aa_fc * 2.15;
    let mut lpf = Biquad::lowpass(fs, aa_fc, std::f64::consts::FRAC_1_SQRT_2);

    let mut filtered = Vec::with_capacity(mono.len());
    for &s in mono {
        let mut y = hpf.process(s as f64);
        y = presence.process(y);
        if use_lpf {
            y = lpf.process(y);
        }
        filtered.push(y as f32);
    }

    let dst_len =
        ((filtered.len() as u64) * (dst_rate_hz as u64) / (src_rate_hz as u64)).max(1) as usize;
    let ratio = filtered.len() as f64 / dst_len as f64;
    let mut resampled = Vec::with_capacity(dst_len);
    let n = filtered.len();
    let sample_at = |idx: isize| -> f32 {
        let clamped = idx.clamp(0, (n - 1) as isize) as usize;
        filtered[clamped]
    };
    for i in 0..dst_len {
        let pos = i as f64 * ratio;
        let idx = pos.floor() as isize;
        let t = (pos - idx as f64) as f32;
        let y0 = sample_at(idx - 1);
        let y1 = sample_at(idx);
        let y2 = sample_at(idx + 1);
        let y3 = sample_at(idx + 2);
        let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
        let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let a2 = -0.5 * y0 + 0.5 * y2;
        let a3 = y1;
        resampled.push(((a0 * t + a1) * t + a2) * t + a3);
    }

    let mut sum_sq = 0.0_f64;
    let mut active_count = 0usize;
    for &x in &resampled {
        let ax = x.abs() as f64;
        if ax > 0.003 {
            sum_sq += ax * ax;
            active_count += 1;
        }
    }
    let rms = if active_count > 0 {
        (sum_sq / active_count as f64).sqrt()
    } else {
        0.0
    };
    let pre_gain = if rms > 1e-4 {
        (0.40 / rms).clamp(0.4, 20.0) as f32
    } else {
        1.0
    };

    let attack = (-1.0 / (0.006 * dst_rate_hz as f32)).exp();
    let release = (-1.0 / (0.090 * dst_rate_hz as f32)).exp();
    let threshold = 0.26f32;
    let inv_ratio = 1.0f32 / 4.0f32;
    let mut env = 0.0f32;

    for s in &mut resampled {
        let x = *s * pre_gain;
        let level = x.abs();
        let coeff = if level > env { attack } else { release };
        env = coeff * env + (1.0 - coeff) * level;
        let comp_gain = if env > threshold {
            let compressed = threshold + (env - threshold) * inv_ratio;
            compressed / env
        } else {
            1.0
        };
        let boosted = x * comp_gain * 1.85;
        *s = (boosted * 1.35).tanh() * 0.96;
    }

    resampled
}

pub fn condition_voice_for_motor(mono: &[f32], src_rate_hz: u32, dst_rate_hz: u32) -> Vec<f32> {
    if mono.is_empty() || src_rate_hz == 0 || dst_rate_hz == 0 {
        return Vec::new();
    }
    let fs = src_rate_hz as f64;
    let mut hpf = Biquad::highpass(fs, 180.0, std::f64::consts::FRAC_1_SQRT_2);
    let mut presence = Biquad::peaking(fs, 2100.0, 0.85, 5.0);
    let aa_fc = (dst_rate_hz as f64 * 0.42).min(6800.0);
    let use_lpf = fs > aa_fc * 2.15;
    let mut lpf = Biquad::lowpass(fs, aa_fc, std::f64::consts::FRAC_1_SQRT_2);

    let mut filtered = Vec::with_capacity(mono.len());
    for &s in mono {
        let clamped = if s.is_finite() {
            s.clamp(-2.0, 2.0)
        } else {
            0.0
        };
        let mut y = hpf.process(f64::from(clamped));
        y = presence.process(y);
        if use_lpf {
            y = lpf.process(y);
        }
        filtered.push(y as f32);
    }

    let mut resampled = if src_rate_hz == dst_rate_hz {
        filtered
    } else {
        let dst_len =
            ((filtered.len() as u64) * (dst_rate_hz as u64) / (src_rate_hz as u64)).max(1) as usize;
        let ratio = filtered.len() as f64 / dst_len as f64;
        let mut out = Vec::with_capacity(dst_len);
        let n = filtered.len();
        let sample_at = |idx: isize| -> f32 {
            let clamped = idx.clamp(0, (n - 1) as isize) as usize;
            filtered[clamped]
        };
        for i in 0..dst_len {
            let pos = i as f64 * ratio;
            let idx = pos.floor() as isize;
            let t = (pos - idx as f64) as f32;
            let y0 = sample_at(idx - 1);
            let y1 = sample_at(idx);
            let y2 = sample_at(idx + 1);
            let y3 = sample_at(idx + 2);
            let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
            let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
            let a2 = -0.5 * y0 + 0.5 * y2;
            let a3 = y1;
            out.push(((a0 * t + a1) * t + a2) * t + a3);
        }
        out
    };

    let frame_len = ((dst_rate_hz as usize) / 50).max(64);
    let mut frame_rms = Vec::new();
    for chunk in resampled.chunks(frame_len) {
        let sum_sq: f64 = chunk.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        frame_rms.push((sum_sq / chunk.len().max(1) as f64).sqrt() as f32);
    }
    frame_rms.sort_by(f32::total_cmp);
    let noise_floor = frame_rms
        .get(frame_rms.len() * 20 / 100)
        .copied()
        .unwrap_or(0.0);
    let speech_ref = frame_rms
        .get(frame_rms.len() * 88 / 100)
        .copied()
        .unwrap_or(0.0);
    let pre_gain = if speech_ref > 1e-4 {
        (0.38 / speech_ref).clamp(0.5, 32.0)
    } else {
        1.0
    };
    let gate_thresh = (noise_floor * pre_gain * 2.2).clamp(0.012, 0.085);

    let sr = dst_rate_hz as f32;
    let env_atk = (-1.0 / (0.005 * sr)).exp();
    let env_rel = (-1.0 / (0.090 * sr)).exp();
    let gate_open = (-1.0 / (0.004 * sr)).exp();
    let gate_close = (-1.0 / (0.140 * sr)).exp();
    let agc_atk = (-1.0 / (0.015 * sr)).exp();
    let agc_rel = (-1.0 / (0.220 * sr)).exp();
    let mut env = 0.0_f32;
    let mut gate = 0.0_f32;
    let mut agc_gain = 1.6_f32;

    for s in &mut resampled {
        let y = *s * pre_gain;
        let ay = y.abs();
        let ec = if ay > env { env_atk } else { env_rel };
        env = ec * env + (1.0 - ec) * ay;

        let gate_target = if env >= gate_thresh { 1.0 } else { 0.0 };
        let gc = if gate_target > gate {
            gate_open
        } else {
            gate_close
        };
        gate = gc * gate + (1.0 - gc) * gate_target;

        if gate < 0.002 {
            *s = 0.0;
        } else {
            if env > gate_thresh {
                let desired = (0.68 / env.max(0.035)).clamp(0.75, 4.5);
                let ac = if desired < agc_gain { agc_atk } else { agc_rel };
                agc_gain = ac * agc_gain + (1.0 - ac) * desired;
            }
            *s = ((y * agc_gain * gate) * 1.85).tanh() * 0.96;
        }
    }

    resampled
}

pub fn build_voice_track_from_mono(
    name: String,
    path: Option<String>,
    mono: &[f32],
    source_sample_rate_hz: u32,
) -> Result<AudioTrack, String> {
    if mono.is_empty() || source_sample_rate_hz == 0 {
        return Err("录音中没有有效的采样数据".into());
    }
    let conditioned =
        condition_voice_for_motor(mono, source_sample_rate_hz, SOUND_PCM_SAMPLE_RATE_HZ);
    if conditioned.is_empty() {
        return Err("录音处理失败".into());
    }
    let (waveform_peaks, waveform_rms) = build_waveform_envelope(&conditioned, WAVEFORM_BUCKETS);
    let duration_s = conditioned.len() as f64 / SOUND_PCM_SAMPLE_RATE_HZ as f64;
    let ulaw_samples: Vec<u8> = conditioned.iter().map(|&s| ulaw_encode(s)).collect();
    Ok(AudioTrack {
        name,
        path,
        source_sample_rate_hz,
        sample_rate_hz: SOUND_PCM_SAMPLE_RATE_HZ,
        duration_s,
        ulaw_samples,
        waveform_peaks,
        waveform_rms,
    })
}

fn build_waveform_envelope(raw_mono: &[f32], buckets: usize) -> (Vec<u8>, Vec<u8>) {
    if raw_mono.is_empty() || buckets == 0 {
        return (Vec::new(), Vec::new());
    }
    let count = buckets.min(raw_mono.len());
    let mut raw_peaks = Vec::with_capacity(count);
    let mut raw_rms = Vec::with_capacity(count);
    for i in 0..count {
        let start = i * raw_mono.len() / count;
        let end = ((i + 1) * raw_mono.len() / count)
            .max(start + 1)
            .min(raw_mono.len());
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f64;
        for &s in &raw_mono[start..end] {
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            sum_sq += f64::from(a) * f64::from(a);
        }
        let rms = (sum_sq / (end - start) as f64).sqrt() as f32;
        raw_peaks.push(peak);
        raw_rms.push(rms);
    }
    let mut sorted_p = raw_peaks.clone();
    sorted_p.sort_by(f32::total_cmp);
    let p_ref = sorted_p[(sorted_p.len() * 995 / 1000).min(sorted_p.len() - 1)].max(1e-4);

    let mut sorted_r = raw_rms.clone();
    sorted_r.sort_by(f32::total_cmp);
    let r_ref = sorted_r[(sorted_r.len() * 990 / 1000).min(sorted_r.len() - 1)].max(1e-4);

    let peaks = raw_peaks
        .into_iter()
        .map(|p| ((p / p_ref).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    let rms = raw_rms
        .into_iter()
        .map(|r| ((r / r_ref).clamp(0.0, 1.0).powf(1.25) * 255.0).round() as u8)
        .collect();
    (peaks, rms)
}

pub fn build_audio_track_from_mono(
    name: String,
    path: Option<String>,
    mono: &[f32],
    source_sample_rate_hz: u32,
) -> Result<AudioTrack, String> {
    if mono.is_empty() || source_sample_rate_hz == 0 {
        return Err("音频文件中没有有效的采样数据".into());
    }
    let (waveform_peaks, waveform_rms) = build_waveform_envelope(mono, WAVEFORM_BUCKETS);
    let conditioned = condition_for_motor(mono, source_sample_rate_hz, SOUND_PCM_SAMPLE_RATE_HZ);
    if conditioned.is_empty() {
        return Err("音频重采样失败".into());
    }
    let duration_s = conditioned.len() as f64 / SOUND_PCM_SAMPLE_RATE_HZ as f64;
    let ulaw_samples: Vec<u8> = conditioned.iter().map(|&s| ulaw_encode(s)).collect();
    Ok(AudioTrack {
        name,
        path,
        source_sample_rate_hz,
        sample_rate_hz: SOUND_PCM_SAMPLE_RATE_HZ,
        duration_s,
        ulaw_samples,
        waveform_peaks,
        waveform_rms,
    })
}

pub fn write_pcm16_mono_wav(
    path: &Path,
    samples: &[f32],
    sample_rate_hz: u32,
) -> Result<(), String> {
    use std::io::Write;
    if samples.is_empty() || sample_rate_hz == 0 {
        return Err("录音数据为空".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建录音目录: {e}"))?;
    }
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate_hz.saturating_mul(2);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate_hz.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = if s.is_finite() {
            s.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let q = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    let mut file = File::create(path).map_err(|e| format!("无法写入录音文件: {e}"))?;
    file.write_all(&out)
        .map_err(|e| format!("保存录音文件失败: {e}"))
}

pub fn decode_audio_file(path: &Path) -> Result<AudioTrack, String> {
    let file = File::open(path).map_err(|e| format!("无法打开音频文件: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("不支持或无法解析的音频格式: {e}"))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "音频文件中未找到有效音轨".to_owned())?;
    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let mut sample_rate_hz = codec_params.sample_rate.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| format!("无法初始化音频解码器: {e}"))?;

    let mut mono = Vec::<f32>::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(e) => {
                if !mono.is_empty() {
                    break;
                }
                return Err(format!("读取音频数据包失败: {e}"));
            }
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                if sample_rate_hz == 0 {
                    sample_rate_hz = spec.rate;
                }
                let channels = spec.channels.count().max(1);
                let frames = decoded.frames();
                if frames == 0 {
                    continue;
                }
                let max_samples = sample_rate_hz.max(8000) as usize * MAX_DURATION_SECONDS;
                if mono.len() >= max_samples {
                    break;
                }
                let needed = decoded.capacity() as u64;
                if sample_buf
                    .as_ref()
                    .is_none_or(|buf| buf.capacity() < needed as usize * channels)
                {
                    sample_buf = Some(SampleBuffer::<f32>::new(needed, spec));
                }
                let buf = sample_buf.as_mut().unwrap();
                buf.copy_interleaved_ref(decoded);
                let interleaved = buf.samples();
                let inv_ch = 1.0 / channels as f32;
                let frame_count = (interleaved.len() / channels).min(max_samples - mono.len());
                mono.reserve(frame_count);
                for f in 0..frame_count {
                    let base = f * channels;
                    let mut sum = 0.0f32;
                    for c in 0..channels {
                        sum += interleaved[base + c];
                    }
                    mono.push(sum * inv_ch);
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(e) => {
                if !mono.is_empty() {
                    break;
                }
                return Err(format!("音频解码失败: {e}"));
            }
        }
    }

    if sample_rate_hz == 0 {
        return Err("无法识别音频采样率".into());
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Audio")
        .to_owned();
    build_audio_track_from_mono(
        name,
        Some(path.to_string_lossy().into_owned()),
        &mono,
        sample_rate_hz,
    )
}

pub struct LiveVoiceProcessor {
    hpf: Biquad,
    presence: Biquad,
    music_hpf: Biquad,
    music_presence: Biquad,
    aa_lpf: Biquad,
    aa_src_rate_hz: u32,
    resample_phase: f64,
    resample_prev: f32,
    resample_has_prev: bool,
    env: f32,
    noise_floor: f32,
    gate: f32,
    agc_gain: f32,
    sample_rate_hz: f32,
    tone: ToneProcessor,
}

impl LiveVoiceProcessor {
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = sample_rate_hz.max(8000);
        let fs = rate as f64;
        Self {
            hpf: Biquad::highpass(fs, 180.0, std::f64::consts::FRAC_1_SQRT_2),
            presence: Biquad::peaking(fs, 2200.0, 0.85, 4.5),
            music_hpf: Biquad::highpass(fs, 150.0, std::f64::consts::FRAC_1_SQRT_2),
            music_presence: Biquad::peaking(fs, 2000.0, 0.85, 3.5),
            aa_lpf: Biquad::lowpass(fs, (fs * 0.42).min(6800.0), std::f64::consts::FRAC_1_SQRT_2),
            aa_src_rate_hz: rate,
            resample_phase: 0.0,
            resample_prev: 0.0,
            resample_has_prev: false,
            env: 0.0,
            noise_floor: 0.006,
            gate: 0.0,
            agc_gain: 2.0,
            sample_rate_hz: fs as f32,
            tone: ToneProcessor::new(rate),
        }
    }

    pub fn set_tone(&mut self, settings: ToneSettings) {
        self.tone.update(settings);
    }

    pub fn process_i16(
        &mut self,
        pcm: &[i16],
        user_gain: f32,
        noise_gate: bool,
        out_ulaw: &mut Vec<u8>,
    ) -> f32 {
        if pcm.is_empty() {
            return 0.0;
        }
        let mono: Vec<f32> = pcm
            .iter()
            .map(|&s| f32::from(s) * (1.0 / 32768.0))
            .collect();
        self.process_f32_native(&mono, user_gain, noise_gate, false, out_ulaw)
    }

    pub fn process_f32(
        &mut self,
        mono: &[f32],
        src_rate_hz: u32,
        user_gain: f32,
        noise_gate: bool,
        music_mode: bool,
        out_ulaw: &mut Vec<u8>,
    ) -> f32 {
        if mono.is_empty() || src_rate_hz == 0 {
            return 0.0;
        }
        let dst_rate = self.sample_rate_hz.round().max(8000.0) as u32;
        if src_rate_hz == dst_rate {
            return self.process_f32_native(mono, user_gain, noise_gate, music_mode, out_ulaw);
        }
        if self.aa_src_rate_hz != src_rate_hz {
            let fs = src_rate_hz as f64;
            let fc = (f64::from(dst_rate) * 0.42).min(6800.0);
            self.aa_lpf = Biquad::lowpass(fs, fc, std::f64::consts::FRAC_1_SQRT_2);
            self.aa_src_rate_hz = src_rate_hz;
            self.resample_phase = 0.0;
            self.resample_has_prev = false;
        }
        let use_lpf = f64::from(src_rate_hz) > f64::from(dst_rate) * 1.05;
        let step = f64::from(src_rate_hz) / f64::from(dst_rate);
        let mut filtered = Vec::with_capacity(mono.len());
        for &s in mono {
            let clamped = if s.is_finite() {
                s.clamp(-2.0, 2.0)
            } else {
                0.0
            };
            let v = if use_lpf {
                self.aa_lpf.process(f64::from(clamped)) as f32
            } else {
                clamped
            };
            filtered.push(v);
        }

        let est_out = ((filtered.len() as f64 / step).ceil() as usize).saturating_add(2);
        let mut resampled = Vec::with_capacity(est_out);
        let n = filtered.len() as f64;
        let prev = if self.resample_has_prev {
            self.resample_prev
        } else {
            filtered[0]
        };
        let mut pos = self.resample_phase;
        while pos < n {
            let idx = pos.floor() as isize;
            let frac = (pos - idx as f64) as f32;
            let s0 = if idx < 0 {
                prev
            } else {
                filtered[idx as usize]
            };
            let s1 = if idx + 1 < 0 {
                prev
            } else if ((idx + 1) as usize) < filtered.len() {
                filtered[(idx + 1) as usize]
            } else {
                break;
            };
            resampled.push(s0 + (s1 - s0) * frac);
            pos += step;
        }
        self.resample_phase = pos - n;
        self.resample_prev = *filtered.last().unwrap_or(&0.0);
        self.resample_has_prev = true;

        self.process_f32_native(&resampled, user_gain, noise_gate, music_mode, out_ulaw)
    }

    fn process_f32_native(
        &mut self,
        mono: &[f32],
        user_gain: f32,
        noise_gate: bool,
        music_mode: bool,
        out_ulaw: &mut Vec<u8>,
    ) -> f32 {
        if mono.is_empty() {
            return 0.0;
        }
        let gain = user_gain.clamp(0.25, 8.0);
        let env_atk = (-1.0 / (0.005 * self.sample_rate_hz)).exp();
        let env_rel = (-1.0 / (0.080 * self.sample_rate_hz)).exp();
        let floor_down = (-1.0 / (0.080 * self.sample_rate_hz)).exp();
        let floor_up = (-1.0 / (2.500 * self.sample_rate_hz)).exp();
        let gate_open = (-1.0 / (0.004 * self.sample_rate_hz)).exp();
        let gate_close = (-1.0 / (0.140 * self.sample_rate_hz)).exp();
        let agc_atk = (-1.0 / (0.015 * self.sample_rate_hz)).exp();
        let agc_rel = (-1.0 / (0.260 * self.sample_rate_hz)).exp();

        out_ulaw.reserve(mono.len());
        let mut sum_sq = 0.0_f64;

        for &sample in mono {
            let x = f64::from(if sample.is_finite() { sample } else { 0.0 });
            let y = if music_mode {
                self.music_presence.process(self.music_hpf.process(x)) as f32
            } else {
                self.presence.process(self.hpf.process(x)) as f32
            };
            let ay = y.abs();
            sum_sq += f64::from(ay) * f64::from(ay);

            let ec = if ay > self.env { env_atk } else { env_rel };
            self.env = ec * self.env + (1.0 - ec) * ay;

            let gate_thresh = if music_mode {
                0.002_f32
            } else {
                let fc = if self.env < self.noise_floor {
                    floor_down
                } else {
                    floor_up
                };
                self.noise_floor =
                    (fc * self.noise_floor + (1.0 - fc) * self.env).clamp(0.002, 0.025);
                (self.noise_floor * 2.4).clamp(0.010, 0.045)
            };

            let gate_target = if !noise_gate || self.env >= gate_thresh {
                1.0
            } else {
                0.0
            };
            let gc = if gate_target > self.gate {
                gate_open
            } else {
                gate_close
            };
            self.gate = gc * self.gate + (1.0 - gc) * gate_target;

            let out = if self.gate < 0.002 {
                0.0
            } else if music_mode {
                ((y * gain * self.gate) * 1.45).tanh() * 0.96
            } else {
                if self.env > gate_thresh {
                    let desired = (0.62 / self.env.max(0.025)).clamp(0.6, 12.0);
                    let ac = if desired < self.agc_gain {
                        agc_atk
                    } else {
                        agc_rel
                    };
                    self.agc_gain = ac * self.agc_gain + (1.0 - ac) * desired;
                }
                ((y * self.agc_gain * gain * self.gate) * 1.65).tanh() * 0.96
            };
            let shaped = self.tone.process_sample(out);
            out_ulaw.push(ulaw_encode(shaped));
        }

        let rms = (sum_sq / mono.len() as f64).sqrt() as f32;
        if music_mode {
            (rms * gain * 2.4).sqrt().clamp(0.0, 1.0) * 100.0
        } else {
            (rms * self.agc_gain * gain * 2.2).sqrt().clamp(0.0, 1.0) * 100.0
        }
    }
}

const KB_MAX_VOICES: usize = 12;
const KB_SUSTAIN_FADE_S: f64 = 1.8;
const KB_SUSTAIN_TAU_S: f64 = 0.42;

#[derive(Clone, Copy, PartialEq, Eq)]
enum KbEnvStage {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct KbVoice {
    pitch: u8,
    velocity: f32,
    phase: f64,
    age_s: f64,
    stage: KbEnvStage,
    env: f32,
    release_start_env: f32,
    release_s: f64,
    release_duration_s: Option<f64>,
}

pub struct LiveKeyboardPcmSynth {
    sample_rate_hz: f64,
    voices: Vec<KbVoice>,
    tone: ToneProcessor,
    tail_samples: usize,
    recent_pcm: VecDeque<f32>,
    spectrum: [u8; SPECTRUM_BANDS],
}

impl Default for LiveKeyboardPcmSynth {
    fn default() -> Self {
        Self::new(SOUND_PCM_SAMPLE_RATE_HZ)
    }
}

impl LiveKeyboardPcmSynth {
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = sample_rate_hz.max(8000);
        Self {
            sample_rate_hz: f64::from(rate),
            voices: Vec::with_capacity(KB_MAX_VOICES),
            tone: ToneProcessor::new(rate),
            tail_samples: 0,
            recent_pcm: VecDeque::with_capacity(SPECTRUM_FFT_SIZE),
            spectrum: [0u8; SPECTRUM_BANDS],
        }
    }

    pub fn set_tone(&mut self, settings: ToneSettings) {
        self.tone.update(settings);
    }

    pub fn is_active(&self) -> bool {
        !self.voices.is_empty() || self.tail_samples > 0
    }

    pub fn spectrum_bands(&self) -> [u8; SPECTRUM_BANDS] {
        self.spectrum
    }

    fn desired_tail_samples(&self) -> usize {
        let s = self.tone.settings();
        if s.has(SoundEffect::Echo) {
            (self.sample_rate_hz * 1.5) as usize
        } else if s.has(SoundEffect::Reverb) {
            (self.sample_rate_hz * 0.7) as usize
        } else {
            (self.sample_rate_hz * 0.08) as usize
        }
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8) {
        let p = pitch.clamp(21, 108);
        let vel = (f32::from(velocity.clamp(1, 127)) / 127.0).clamp(0.2, 1.0);
        self.tail_samples = self.desired_tail_samples();
        for v in &mut self.voices {
            if v.pitch == p {
                v.age_s = 0.0;
                v.stage = KbEnvStage::Attack;
                v.velocity = vel;
                v.release_s = 0.0;
                v.release_duration_s = None;
                return;
            }
        }
        if self.voices.len() >= KB_MAX_VOICES {
            if let Some(idx) = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.stage == KbEnvStage::Release)
                .min_by(|(_, a), (_, b)| a.env.total_cmp(&b.env))
                .map(|(i, _)| i)
            {
                self.voices.remove(idx);
            } else {
                self.voices.remove(0);
            }
        }
        self.voices.push(KbVoice {
            pitch: p,
            velocity: vel,
            phase: 0.0,
            age_s: 0.0,
            stage: KbEnvStage::Attack,
            env: 0.0,
            release_start_env: 0.0,
            release_s: 0.0,
            release_duration_s: None,
        });
    }

    pub fn note_off(&mut self, pitch: u8, sustain_fade: bool) {
        let p = pitch.clamp(21, 108);
        for v in &mut self.voices {
            if v.pitch == p {
                if sustain_fade {
                    if v.stage != KbEnvStage::Release {
                        v.stage = KbEnvStage::Release;
                        v.release_start_env = v.env;
                        v.release_s = 0.0;
                        v.release_duration_s = Some(KB_SUSTAIN_FADE_S);
                    }
                } else {
                    v.stage = KbEnvStage::Release;
                    v.release_start_env = v.env;
                    v.release_s = 0.0;
                    v.release_duration_s = None;
                }
            }
        }
    }

    pub fn dampen_fading(&mut self) {
        for v in &mut self.voices {
            if v.stage == KbEnvStage::Release && v.release_duration_s.is_some() {
                v.release_start_env = v.env;
                v.release_s = 0.0;
                v.release_duration_s = None;
            }
        }
    }

    pub fn all_off(&mut self) {
        for v in &mut self.voices {
            v.stage = KbEnvStage::Release;
            v.release_start_env = v.env;
            v.release_s = 0.0;
            v.release_duration_s = None;
        }
    }

    pub fn reset(&mut self) {
        self.voices.clear();
        self.tail_samples = 0;
        self.tone.reset();
        self.recent_pcm.clear();
        self.spectrum = [0u8; SPECTRUM_BANDS];
    }

    pub fn render_ulaw(&mut self, count: usize, out_ulaw: &mut Vec<u8>) {
        if count == 0 || !self.is_active() {
            return;
        }
        let dt = 1.0 / self.sample_rate_hz;
        let attack_s = 0.006;
        let decay_s = 0.050;
        let sustain = 0.88_f32;
        let release_s = 0.055;
        out_ulaw.reserve(count);

        for _ in 0..count {
            let mut sum = 0.0_f32;
            let active_n = self.voices.len().max(1) as f32;
            for v in &mut self.voices {
                let hz = (440.0 * 2.0_f64.powf((f64::from(v.pitch) - 69.0) / 12.0))
                    .clamp(30.0, self.sample_rate_hz * 0.44);
                v.phase = (v.phase + std::f64::consts::TAU * hz * dt) % std::f64::consts::TAU;
                v.age_s += dt;
                match v.stage {
                    KbEnvStage::Attack => {
                        let t = (v.age_s / attack_s) as f32;
                        if t >= 1.0 {
                            v.env = 1.0;
                            v.stage = KbEnvStage::Decay;
                        } else {
                            v.env = t;
                        }
                    }
                    KbEnvStage::Decay => {
                        let t = ((v.age_s - attack_s) / decay_s) as f32;
                        if t >= 1.0 {
                            v.env = sustain;
                            v.stage = KbEnvStage::Sustain;
                        } else {
                            v.env = 1.0 - (1.0 - sustain) * t;
                        }
                    }
                    KbEnvStage::Sustain => {
                        v.env = sustain;
                    }
                    KbEnvStage::Release => {
                        v.release_s += dt;
                        if let Some(fade_dur) = v.release_duration_s {
                            let decay = (-v.release_s / KB_SUSTAIN_TAU_S).exp() as f32;
                            if v.release_s >= fade_dur || decay <= 0.008 {
                                v.env = 0.0;
                            } else {
                                v.env = v.release_start_env * decay;
                            }
                        } else {
                            let t = (v.release_s / release_s) as f32;
                            if t >= 1.0 {
                                v.env = 0.0;
                            } else {
                                v.env = v.release_start_env * (1.0 - t);
                            }
                        }
                    }
                }
                if v.env <= 1e-4 {
                    continue;
                }
                let p = v.phase;
                let bright = (-v.age_s * 2.8).exp() as f32;
                let wave = (p.sin() as f32)
                    + (0.18 + 0.24 * bright) * ((2.0 * p).sin() as f32)
                    + (0.10 + 0.14 * bright) * ((3.0 * p).sin() as f32)
                    + 0.07 * bright * ((4.0 * p).sin() as f32);
                sum += wave * v.env * v.velocity;
            }

            self.voices
                .retain(|v| !(v.stage == KbEnvStage::Release && v.env <= 1e-4));

            if !self.voices.is_empty() {
                self.tail_samples = self.desired_tail_samples();
            } else if self.tail_samples > 0 {
                self.tail_samples -= 1;
            }

            let norm = 1.45 / active_n.sqrt();
            let raw = (sum * norm * 1.12).tanh();
            let shaped = self.tone.process_sample(raw);
            let out = (shaped * 1.55).tanh() * 0.96;
            out_ulaw.push(ulaw_encode(out));

            if self.recent_pcm.len() >= SPECTRUM_FFT_SIZE {
                self.recent_pcm.pop_front();
            }
            self.recent_pcm.push_back(out);
        }

        if !self.is_active() {
            self.spectrum = [0u8; SPECTRUM_BANDS];
            self.recent_pcm.clear();
            return;
        }
        let mut window = [0.0_f32; SPECTRUM_FFT_SIZE];
        let n = self.recent_pcm.len().min(SPECTRUM_FFT_SIZE);
        let dst_off = SPECTRUM_FFT_SIZE - n;
        for (i, &s) in self
            .recent_pcm
            .iter()
            .skip(self.recent_pcm.len().saturating_sub(n))
            .enumerate()
        {
            window[dst_off + i] = s;
        }
        self.spectrum = compute_pcm_spectrum(&window, self.sample_rate_hz.round() as u32);
    }
}

const MIDI_PCM_MAX_VOICES: usize = 10;

#[derive(Clone, Copy)]
struct MidiPcmVoice {
    note_id: usize,
    pitch: u8,
    velocity: f32,
    phase: f64,
    age_s: f64,
    stage: KbEnvStage,
    env: f32,
    release_start_env: f32,
    release_s: f64,
}

#[derive(Clone, Copy)]
struct PcmDrumSynth {
    prng: u32,
    hp_prev: f32,
    duck_gain: f32,
    kick_phase: f64,
    kick_hz: f64,
    kick_env: f32,
    kick_amp: f32,
    kick_click: f32,
    snare_phase: f64,
    snare_hz: f64,
    snare_env: f32,
    snare_noise_env: f32,
    snare_amp: f32,
    snare_is_clap: bool,
    clap_age_s: f64,
    hat_env: f32,
    hat_amp: f32,
    hat_decay: f32,
    hat_phase1: f64,
    hat_phase2: f64,
    tom_phase: f64,
    tom_hz: f64,
    tom_end_hz: f64,
    tom_env: f32,
    tom_amp: f32,
    tom_decay: f32,
    tom_noise: f32,
}

impl Default for PcmDrumSynth {
    fn default() -> Self {
        Self {
            prng: 0x2468_ace1,
            hp_prev: 0.0,
            duck_gain: 1.0,
            kick_phase: 0.0,
            kick_hz: 160.0,
            kick_env: 0.0,
            kick_amp: 0.0,
            kick_click: 0.0,
            snare_phase: 0.0,
            snare_hz: 210.0,
            snare_env: 0.0,
            snare_noise_env: 0.0,
            snare_amp: 0.0,
            snare_is_clap: false,
            clap_age_s: 0.0,
            hat_env: 0.0,
            hat_amp: 0.0,
            hat_decay: 48.0,
            hat_phase1: 0.0,
            hat_phase2: 0.0,
            tom_phase: 0.0,
            tom_hz: 180.0,
            tom_end_hz: 80.0,
            tom_env: 0.0,
            tom_amp: 0.0,
            tom_decay: 20.0,
            tom_noise: 0.0,
        }
    }
}

impl PcmDrumSynth {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn is_active(&self) -> bool {
        self.kick_env > 1e-4
            || self.snare_env > 1e-4
            || self.snare_noise_env > 1e-4
            || self.hat_env > 1e-4
            || self.tom_env > 1e-4
    }

    fn noise(&mut self) -> f32 {
        let mut x = if self.prng == 0 {
            0x2468_ace1
        } else {
            self.prng
        };
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.prng = x;
        let white = (x as i32) as f32 / 2_147_483_648.0;
        let hp = white - self.hp_prev;
        self.hp_prev = self.hp_prev * 0.72 + white * 0.28;
        (hp * 0.75).clamp(-1.0, 1.0)
    }

    fn trigger(&mut self, kind: DrumKind, velocity: u8, drum_volume: f32) {
        let amp = (f32::from(velocity.max(16)) / 127.0).sqrt() * drum_volume.clamp(0.0, 1.5);
        if amp <= 1e-4 {
            return;
        }
        match kind {
            DrumKind::Kick => {
                self.kick_amp = amp * 1.05;
                self.kick_hz = 165.0;
                self.kick_env = 1.0;
                self.kick_click = 1.0;
                self.kick_phase = 0.0;
                self.duck_gain = self.duck_gain.min(1.0 - 0.24 * amp.min(1.0));
            }
            DrumKind::Snare => {
                self.snare_amp = amp * 0.86;
                self.snare_is_clap = false;
                self.snare_hz = 215.0;
                self.snare_env = 1.0;
                self.snare_noise_env = 1.0;
                self.snare_phase = 0.0;
            }
            DrumKind::Clap => {
                self.snare_amp = amp * 0.80;
                self.snare_is_clap = true;
                self.snare_env = 0.0;
                self.snare_noise_env = 1.0;
                self.clap_age_s = 0.0;
            }
            DrumKind::ClosedHat => {
                self.hat_amp = amp * 0.48;
                self.hat_env = 1.0;
                self.hat_decay = 48.0;
            }
            DrumKind::OpenHat => {
                self.hat_amp = amp * 0.52;
                self.hat_env = 1.0;
                self.hat_decay = 9.5;
            }
            DrumKind::LowTom => {
                self.tom_amp = amp * 0.85;
                self.tom_hz = 155.0;
                self.tom_end_hz = 72.0;
                self.tom_env = 1.0;
                self.tom_decay = 18.0;
                self.tom_noise = 0.0;
                self.tom_phase = 0.0;
            }
            DrumKind::HighTom => {
                self.tom_amp = amp * 0.80;
                self.tom_hz = 250.0;
                self.tom_end_hz = 115.0;
                self.tom_env = 1.0;
                self.tom_decay = 22.0;
                self.tom_noise = 0.0;
                self.tom_phase = 0.0;
            }
            DrumKind::Rimshot => {
                self.tom_amp = amp * 0.68;
                self.tom_hz = 960.0;
                self.tom_end_hz = 680.0;
                self.tom_env = 1.0;
                self.tom_decay = 65.0;
                self.tom_noise = 0.28;
                self.tom_phase = 0.0;
            }
        }
    }

    fn step(&mut self, dt: f64) -> (f32, f32) {
        let dt_f = dt as f32;
        if self.duck_gain < 1.0 {
            self.duck_gain = (self.duck_gain + dt_f * 16.0).min(1.0);
        }
        if !self.is_active() {
            return (0.0, self.duck_gain);
        }
        let n = self.noise();
        let mut out = 0.0_f32;
        if self.kick_env > 1e-4 {
            self.kick_hz = 50.0 + (self.kick_hz - 50.0) * (1.0 - dt * 52.0).max(0.0);
            self.kick_phase = (self.kick_phase + std::f64::consts::TAU * self.kick_hz * dt)
                % std::f64::consts::TAU;
            let s = self.kick_phase.sin() as f32;
            let s2 = (2.0 * self.kick_phase).sin() as f32;
            out += self.kick_amp * self.kick_env * (0.78 * s + 0.22 * s2)
                + self.kick_amp * 0.22 * self.kick_click * n;
            self.kick_env *= (1.0 - dt_f * 19.0).max(0.0);
            self.kick_click *= (1.0 - dt_f * 380.0).max(0.0);
            if self.kick_env <= 1e-4 {
                self.kick_env = 0.0;
            }
        }
        if self.snare_env > 1e-4 || self.snare_noise_env > 1e-4 {
            if self.snare_is_clap {
                self.clap_age_s += dt;
                let env = if self.clap_age_s < 0.024 {
                    let local = (self.clap_age_s % 0.008) as f32;
                    (1.0 - local * 110.0).max(0.15)
                } else {
                    self.snare_noise_env *= (1.0 - dt_f * 15.0).max(0.0);
                    self.snare_noise_env
                };
                out += self.snare_amp * 0.78 * env * n;
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            } else {
                if self.snare_env > 1e-4 {
                    self.snare_hz = 135.0 + (self.snare_hz - 135.0) * (1.0 - dt * 38.0).max(0.0);
                    self.snare_phase = (self.snare_phase
                        + std::f64::consts::TAU * self.snare_hz * dt)
                        % std::f64::consts::TAU;
                    out += self.snare_amp * 0.45 * self.snare_env * (self.snare_phase.sin() as f32);
                    self.snare_env *= (1.0 - dt_f * 30.0).max(0.0);
                    if self.snare_env <= 1e-4 {
                        self.snare_env = 0.0;
                    }
                }
                out += self.snare_amp * 0.68 * self.snare_noise_env * n;
                self.snare_noise_env *= (1.0 - dt_f * 16.0).max(0.0);
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            }
        }
        if self.hat_env > 1e-4 {
            self.hat_phase1 =
                (self.hat_phase1 + std::f64::consts::TAU * 3120.0 * dt) % std::f64::consts::TAU;
            self.hat_phase2 =
                (self.hat_phase2 + std::f64::consts::TAU * 4670.0 * dt) % std::f64::consts::TAU;
            let metal = (self.hat_phase1.sin() * self.hat_phase2.sin()) as f32;
            out += self.hat_amp * 0.65 * self.hat_env * (0.72 * n + 0.28 * metal);
            self.hat_env *= (1.0 - dt_f * self.hat_decay).max(0.0);
            if self.hat_env <= 1e-4 {
                self.hat_env = 0.0;
            }
        }
        if self.tom_env > 1e-4 {
            self.tom_hz =
                self.tom_end_hz + (self.tom_hz - self.tom_end_hz) * (1.0 - dt * 35.0).max(0.0);
            self.tom_phase =
                (self.tom_phase + std::f64::consts::TAU * self.tom_hz * dt) % std::f64::consts::TAU;
            let s = self.tom_phase.sin() as f32;
            let s2 = (2.0 * self.tom_phase).sin() as f32;
            out += self.tom_amp * self.tom_env * (0.80 * s + 0.20 * s2 + self.tom_noise * n);
            self.tom_env *= (1.0 - dt_f * self.tom_decay).max(0.0);
            if self.tom_env <= 1e-4 {
                self.tom_env = 0.0;
            }
        }
        (out, self.duck_gain)
    }
}

pub struct MidiPcmSynth {
    sample_rate_hz: f64,
    voices: Vec<MidiPcmVoice>,
    drums: PcmDrumSynth,
    tone: ToneProcessor,
    tail_samples: usize,
    active_song: bool,
    adsr: (f64, f64, f32, f64),
    recent_pcm: VecDeque<f32>,
    spectrum: [u8; SPECTRUM_BANDS],
}

impl Default for MidiPcmSynth {
    fn default() -> Self {
        Self::new(SOUND_PCM_SAMPLE_RATE_HZ)
    }
}

impl MidiPcmSynth {
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = sample_rate_hz.max(8000);
        Self {
            sample_rate_hz: f64::from(rate),
            voices: Vec::with_capacity(MIDI_PCM_MAX_VOICES),
            drums: PcmDrumSynth::default(),
            tone: ToneProcessor::new(rate),
            tail_samples: 0,
            active_song: false,
            adsr: (0.008, 0.050, 0.88, 0.060),
            recent_pcm: VecDeque::with_capacity(SPECTRUM_FFT_SIZE),
            spectrum: [0u8; SPECTRUM_BANDS],
        }
    }

    pub fn set_tone(&mut self, settings: ToneSettings) {
        self.tone.update(settings);
    }

    pub fn is_active(&self) -> bool {
        self.active_song
            || !self.voices.is_empty()
            || self.drums.is_active()
            || self.tail_samples > 0
    }

    pub fn spectrum_bands(&self) -> [u8; SPECTRUM_BANDS] {
        self.spectrum
    }

    fn desired_tail_samples(&self) -> usize {
        let s = self.tone.settings();
        if s.has(SoundEffect::Echo) {
            (self.sample_rate_hz * 1.5) as usize
        } else if s.has(SoundEffect::Reverb) {
            (self.sample_rate_hz * 0.7) as usize
        } else {
            (self.sample_rate_hz * 0.08) as usize
        }
    }

    pub fn sync_song_state(
        &mut self,
        active_notes: &[(usize, u8, u8)],
        drum_hits: &[(DrumKind, u8)],
        drum_volume: f32,
        adsr: (f64, f64, f32, f64),
    ) {
        self.active_song = true;
        self.adsr = (
            adsr.0.clamp(0.003, 0.15),
            adsr.1.clamp(0.015, 0.30),
            adsr.2.clamp(0.25, 1.0),
            adsr.3.clamp(0.020, 0.45),
        );
        self.tail_samples = self.desired_tail_samples();
        for v in &mut self.voices {
            if v.stage != KbEnvStage::Release
                && !active_notes.iter().any(|&(nid, _, _)| nid == v.note_id)
            {
                v.stage = KbEnvStage::Release;
                v.release_start_env = v.env;
                v.release_s = 0.0;
            }
        }
        for &(note_id, pitch, velocity) in active_notes {
            let p = pitch.clamp(12, 118);
            let vel = (f32::from(velocity.clamp(1, 127)) / 127.0).clamp(0.2, 1.0);
            if let Some(existing) = self.voices.iter_mut().find(|v| v.note_id == note_id) {
                existing.pitch = p;
                if existing.stage == KbEnvStage::Release {
                    existing.age_s = 0.0;
                    existing.stage = KbEnvStage::Attack;
                    existing.velocity = vel;
                    existing.release_s = 0.0;
                }
                continue;
            }
            if self.voices.len() >= MIDI_PCM_MAX_VOICES {
                if let Some(idx) = self
                    .voices
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.stage == KbEnvStage::Release)
                    .min_by(|(_, a), (_, b)| a.env.total_cmp(&b.env))
                    .map(|(i, _)| i)
                {
                    self.voices.remove(idx);
                } else {
                    self.voices.remove(0);
                }
            }
            self.voices.push(MidiPcmVoice {
                note_id,
                pitch: p,
                velocity: vel,
                phase: 0.0,
                age_s: 0.0,
                stage: KbEnvStage::Attack,
                env: 0.0,
                release_start_env: 0.0,
                release_s: 0.0,
            });
        }
        for &(kind, vel) in drum_hits {
            self.drums.trigger(kind, vel, drum_volume);
        }
    }

    pub fn release_song(&mut self) {
        self.active_song = false;
        for v in &mut self.voices {
            if v.stage != KbEnvStage::Release {
                v.stage = KbEnvStage::Release;
                v.release_start_env = v.env;
                v.release_s = 0.0;
            }
        }
    }

    pub fn reset(&mut self) {
        self.active_song = false;
        self.voices.clear();
        self.drums.reset();
        self.tail_samples = 0;
        self.tone.reset();
        self.recent_pcm.clear();
        self.spectrum = [0u8; SPECTRUM_BANDS];
    }

    pub fn render_ulaw(&mut self, count: usize, out_ulaw: &mut Vec<u8>) {
        if count == 0 || !self.is_active() {
            return;
        }
        let dt = 1.0 / self.sample_rate_hz;
        let (attack_s, decay_s, sustain, release_s) = self.adsr;
        out_ulaw.reserve(count);

        for _ in 0..count {
            let mut sum = 0.0_f32;
            let active_n = self.voices.len().max(1) as f32;
            for v in &mut self.voices {
                let hz = (440.0 * 2.0_f64.powf((f64::from(v.pitch) - 69.0) / 12.0))
                    .clamp(30.0, self.sample_rate_hz * 0.44);
                v.phase = (v.phase + std::f64::consts::TAU * hz * dt) % std::f64::consts::TAU;
                v.age_s += dt;
                match v.stage {
                    KbEnvStage::Attack => {
                        let t = (v.age_s / attack_s) as f32;
                        if t >= 1.0 {
                            v.env = 1.0;
                            v.stage = KbEnvStage::Decay;
                        } else {
                            v.env = t;
                        }
                    }
                    KbEnvStage::Decay => {
                        let t = ((v.age_s - attack_s) / decay_s) as f32;
                        if t >= 1.0 {
                            v.env = sustain;
                            v.stage = KbEnvStage::Sustain;
                        } else {
                            v.env = 1.0 - (1.0 - sustain) * t;
                        }
                    }
                    KbEnvStage::Sustain => {
                        v.env = sustain;
                    }
                    KbEnvStage::Release => {
                        v.release_s += dt;
                        let t = (v.release_s / release_s) as f32;
                        if t >= 1.0 {
                            v.env = 0.0;
                        } else {
                            v.env = v.release_start_env * (1.0 - t);
                        }
                    }
                }
                if v.env <= 1e-4 {
                    continue;
                }
                let p = v.phase;
                let bright = (-v.age_s * 2.8).exp() as f32;
                let wave = (p.sin() as f32)
                    + (0.18 + 0.24 * bright) * ((2.0 * p).sin() as f32)
                    + (0.10 + 0.14 * bright) * ((3.0 * p).sin() as f32)
                    + 0.07 * bright * ((4.0 * p).sin() as f32);
                sum += wave * v.env * v.velocity;
            }

            self.voices
                .retain(|v| !(v.stage == KbEnvStage::Release && v.env <= 1e-4));

            let (drum_sig, duck) = self.drums.step(dt);
            if self.active_song || !self.voices.is_empty() || self.drums.is_active() {
                self.tail_samples = self.desired_tail_samples();
            } else if self.tail_samples > 0 {
                self.tail_samples -= 1;
            }

            let norm = 1.45 / active_n.sqrt();
            let mixed = sum * norm * duck + drum_sig * 0.72;
            let raw = (mixed * 1.12).tanh();
            let shaped = self.tone.process_sample(raw);
            let out = (shaped * 1.55).tanh() * 0.96;
            out_ulaw.push(ulaw_encode(out));

            if self.recent_pcm.len() >= SPECTRUM_FFT_SIZE {
                self.recent_pcm.pop_front();
            }
            self.recent_pcm.push_back(out);
        }

        if !self.is_active() {
            self.spectrum = [0u8; SPECTRUM_BANDS];
            self.recent_pcm.clear();
            return;
        }
        let mut window = [0.0_f32; SPECTRUM_FFT_SIZE];
        let n = self.recent_pcm.len().min(SPECTRUM_FFT_SIZE);
        let dst_off = SPECTRUM_FFT_SIZE - n;
        for (i, &s) in self
            .recent_pcm
            .iter()
            .skip(self.recent_pcm.len().saturating_sub(n))
            .enumerate()
        {
            window[dst_off + i] = s;
        }
        self.spectrum = compute_pcm_spectrum(&window, self.sample_rate_hz.round() as u32);
    }
}

pub const SPECTRUM_BANDS: usize = 32;
pub const SPECTRUM_FFT_SIZE: usize = 512;

pub fn compute_pcm_spectrum(samples: &[f32], sample_rate_hz: u32) -> [u8; SPECTRUM_BANDS] {
    if samples.is_empty() || sample_rate_hz == 0 {
        return [0u8; SPECTRUM_BANDS];
    }
    let mut re = [0.0f32; SPECTRUM_FFT_SIZE];
    let mut im = [0.0f32; SPECTRUM_FFT_SIZE];
    let take = samples.len().min(SPECTRUM_FFT_SIZE);
    let start = samples.len() - take;
    let offset = SPECTRUM_FFT_SIZE - take;
    let inv_n = 1.0 / (SPECTRUM_FFT_SIZE - 1) as f32;
    for i in 0..take {
        let idx = offset + i;
        let hann = 0.5 * (1.0 - (std::f32::consts::TAU * idx as f32 * inv_n).cos());
        re[idx] = samples[start + i] * hann;
    }

    let mut j = 0usize;
    for i in 1..SPECTRUM_FFT_SIZE {
        let mut bit = SPECTRUM_FFT_SIZE >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= SPECTRUM_FFT_SIZE {
        let half = len >> 1;
        let angle = -std::f32::consts::TAU / len as f32;
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut i = 0usize;
        while i < SPECTRUM_FFT_SIZE {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }

    let half_bins = SPECTRUM_FFT_SIZE / 2;
    let sr = sample_rate_hz as f32;
    let bin_hz = sr / SPECTRUM_FFT_SIZE as f32;
    let f_min = 60.0f32;
    let f_max = (sr * 0.47).clamp(f_min + 100.0, 7600.0);
    let log_ratio = (f_max / f_min).ln();
    let norm = 2.0 / (SPECTRUM_FFT_SIZE as f32 * 0.5);

    let mut out = [0u8; SPECTRUM_BANDS];
    let mut prev_bin = 1usize;
    for (b, slot) in out.iter_mut().enumerate() {
        let t0 = b as f32 / SPECTRUM_BANDS as f32;
        let t1 = (b + 1) as f32 / SPECTRUM_BANDS as f32;
        let f0 = f_min * (log_ratio * t0).exp();
        let f1 = f_min * (log_ratio * t1).exp();
        let mut lo = (f0 / bin_hz).floor() as usize;
        let mut hi = (f1 / bin_hz).ceil() as usize;
        lo = lo.max(prev_bin).min(half_bins - 1);
        hi = hi.max(lo + 1).min(half_bins);
        prev_bin = lo;

        let mut peak_mag = 0.0f32;
        for bin in lo..hi {
            let mag = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * norm;
            if mag > peak_mag {
                peak_mag = mag;
            }
        }
        let db = 20.0 * (peak_mag + 1e-6).log10();
        let scaled = ((db + 54.0) / 50.0).clamp(0.0, 1.0);
        *slot = (scaled * 255.0).round() as u8;
    }
    out
}

pub fn compute_ulaw_spectrum(samples: &[u8], sample_rate_hz: u32) -> [u8; SPECTRUM_BANDS] {
    if samples.is_empty() {
        return [0u8; SPECTRUM_BANDS];
    }
    let take = samples.len().min(SPECTRUM_FFT_SIZE);
    let start = samples.len() - take;
    let mut pcm = [0.0f32; SPECTRUM_FFT_SIZE];
    for (dst, &u) in pcm[SPECTRUM_FFT_SIZE - take..]
        .iter_mut()
        .zip(&samples[start..])
    {
        *dst = ulaw_decode(u);
    }
    compute_pcm_spectrum(&pcm, sample_rate_hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ulaw_roundtrip_preserves_sign_and_range() {
        for &x in &[-0.95f32, -0.5, -0.1, -0.01, 0.0, 0.01, 0.1, 0.5, 0.95] {
            let u = ulaw_encode(x);
            let y = ulaw_decode(u);
            assert!(
                (x - y).abs() < 0.035,
                "ulaw roundtrip mismatch for {x}: got {y}"
            );
        }
    }

    #[test]
    fn motor_conditioning_attenuates_sub_bass_and_keeps_vocals() {
        let sr = 44_100u32;
        let n = sr as usize;
        let sub_bass: Vec<f32> = (0..n)
            .map(|i| 0.5 * (std::f32::consts::TAU * 40.0 * i as f32 / sr as f32).sin())
            .collect();
        let vocal: Vec<f32> = (0..n)
            .map(|i| 0.5 * (std::f32::consts::TAU * 1200.0 * i as f32 / sr as f32).sin())
            .collect();
        let combined: Vec<f32> = sub_bass.iter().zip(&vocal).map(|(a, b)| a + b).collect();
        let track = build_audio_track_from_mono("test".into(), None, &combined, sr).unwrap();
        assert_eq!(track.sample_rate_hz, SOUND_PCM_SAMPLE_RATE_HZ);
        assert_eq!(track.ulaw_samples.len(), SOUND_PCM_SAMPLE_RATE_HZ as usize);
        assert_eq!(track.waveform_peaks.len(), WAVEFORM_BUCKETS);
        assert!((track.duration_s - 1.0).abs() < 0.01);
        assert!(track.waveform_peaks.iter().copied().max().unwrap_or(0) > 120);
    }

    #[test]
    fn live_voice_processor_gates_silence_and_passes_speech() {
        let mut proc = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
        let silence = vec![10i16; 320];
        let mut out = Vec::new();
        let lvl_quiet = proc.process_i16(&silence, 2.0, true, &mut out);
        assert_eq!(out.len(), 320);
        assert!(lvl_quiet < 15.0);
        assert!(out.iter().all(|&u| ulaw_decode(u).abs() < 0.02));

        let speech: Vec<i16> = (0..640)
            .map(|i| {
                let s = (std::f32::consts::TAU * 800.0 * i as f32 / 16000.0).sin();
                (s * 9000.0) as i16
            })
            .collect();
        out.clear();
        let lvl_loud = proc.process_i16(&speech, 2.0, true, &mut out);
        assert!(lvl_loud > 40.0);
        let max_out = out
            .iter()
            .map(|&u| ulaw_decode(u).abs())
            .fold(0.0f32, f32::max);
        assert!(max_out > 0.5 && max_out <= 1.0);
    }

    #[test]
    fn live_processor_resamples_48k_music_stream_to_16k_ulaw() {
        let mut proc = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
        let mut out = Vec::new();
        let mut last_lvl = 0.0f32;
        for chunk in 0..10 {
            let block: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (chunk * 480 + i) as f32 / 48_000.0;
                    0.4 * (std::f32::consts::TAU * 1000.0 * t).sin()
                })
                .collect();
            last_lvl = proc.process_f32(&block, 48_000, 1.0, false, true, &mut out);
        }
        assert!(
            (1590..=1610).contains(&out.len()),
            "expected ~1600 resampled samples for 100ms @ 16kHz, got {}",
            out.len()
        );
        assert!(last_lvl > 35.0, "expected audible level, got {last_lvl}");
    }

    #[test]
    fn spectrum_peaks_at_test_tone_band_and_is_zero_on_silence() {
        let silent = vec![0.0f32; SPECTRUM_FFT_SIZE];
        assert!(
            compute_pcm_spectrum(&silent, SOUND_PCM_SAMPLE_RATE_HZ)
                .iter()
                .all(|&v| v == 0)
        );

        let tone: Vec<f32> = (0..SPECTRUM_FFT_SIZE)
            .map(|i| 0.6 * (std::f32::consts::TAU * 1000.0 * i as f32 / 16_000.0).sin())
            .collect();
        let bands = compute_pcm_spectrum(&tone, SOUND_PCM_SAMPLE_RATE_HZ);
        let (peak_idx, &peak_val) = bands.iter().enumerate().max_by_key(|&(_, v)| v).unwrap();
        assert!(peak_val > 180, "expected strong 1 kHz peak, got {peak_val}");
        assert!(
            (15..=21).contains(&peak_idx),
            "expected 1 kHz in upper-mid log band 15..=21, got {peak_idx}"
        );
    }

    #[test]
    fn wav_writer_roundtrips_through_decode_audio_file() {
        let dir = std::env::temp_dir().join("rt_sound_wav_test");
        let path = dir.join("roundtrip.wav");
        let samples: Vec<f32> = (0..3200)
            .map(|i| 0.45 * (std::f32::consts::TAU * 600.0 * i as f32 / 16_000.0).sin())
            .collect();
        write_pcm16_mono_wav(&path, &samples, SOUND_PCM_SAMPLE_RATE_HZ).unwrap();
        let track = decode_audio_file(&path).unwrap();
        assert_eq!(track.sample_rate_hz, SOUND_PCM_SAMPLE_RATE_HZ);
        assert!((track.duration_s - 0.2).abs() < 0.02);
        assert!(!track.ulaw_samples.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn live_keyboard_pcm_synth_applies_fx_echo_and_sustain_fade() {
        let mut kb = LiveKeyboardPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ);
        kb.set_tone(ToneSettings {
            effects_mask: SoundEffect::Robot.bit() | SoundEffect::Echo.bit(),
            voice_pitch_st: 5,
            ..ToneSettings::default()
        });
        kb.note_on(60, 108);
        let mut buf = Vec::new();
        kb.render_ulaw(1600, &mut buf);
        assert_eq!(buf.len(), 1600);
        let active_peak = buf
            .iter()
            .map(|&u| ulaw_decode(u).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            active_peak > 0.70,
            "keyboard peak should be strong, got {active_peak}"
        );

        kb.note_off(60, true);
        let mut tail_energy = 0.0_f32;
        for _ in 0..80 {
            buf.clear();
            kb.render_ulaw(800, &mut buf);
            tail_energy += buf.iter().map(|&u| ulaw_decode(u).abs()).sum::<f32>();
        }
        assert!(tail_energy > 200.0);
        assert!(!kb.is_active());
    }

    #[test]
    fn voice_recording_conditioning_lifts_quiet_speech_and_gates_silence() {
        let sr = SOUND_PCM_SAMPLE_RATE_HZ;
        let mut raw = vec![0.0_f32; sr as usize * 2];
        for (i, slot) in raw.iter_mut().enumerate() {
            let t = i as f32 / sr as f32;
            let hiss = 0.0004 * ((i as f32 * 1.7).sin());
            *slot = if (0.5..1.5).contains(&t) {
                0.02 * (std::f32::consts::TAU * 600.0 * t).sin() + hiss
            } else {
                hiss
            };
        }
        let track = build_voice_track_from_mono("rec".into(), None, &raw, sr).unwrap();
        let quiet_peak = track.ulaw_samples[..sr as usize / 4]
            .iter()
            .map(|&u| ulaw_decode(u).abs())
            .fold(0.0_f32, f32::max);
        let speech_rms = {
            let slice = &track.ulaw_samples[(sr as usize * 6 / 10)..(sr as usize * 14 / 10)];
            let sum_sq: f64 = slice
                .iter()
                .map(|&u| {
                    let s = f64::from(ulaw_decode(u));
                    s * s
                })
                .sum();
            (sum_sq / slice.len() as f64).sqrt() as f32
        };
        assert!(
            quiet_peak < 0.05,
            "silence should stay gated, got {quiet_peak}"
        );
        assert!(
            speech_rms > 0.55,
            "quiet mic speech should be lifted loudly, got {speech_rms}"
        );
    }

    #[test]
    fn midi_pcm_synth_renders_notes_drums_and_fx_tails() {
        let mut dry = MidiPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ);
        let mut wet = MidiPcmSynth::new(SOUND_PCM_SAMPLE_RATE_HZ);
        let fx = ToneSettings {
            effects_mask: SoundEffect::Robot.bit() | SoundEffect::Echo.bit(),
            voice_pitch_st: 5,
            ..ToneSettings::default()
        };
        wet.set_tone(fx);

        let notes = [(1usize, 60u8, 108u8), (2usize, 64u8, 100u8)];
        let drums = [(DrumKind::Kick, 110u8)];
        let adsr = (0.008, 0.050, 0.86, 0.060);
        dry.sync_song_state(&notes, &drums, 0.8, adsr);
        wet.sync_song_state(&notes, &drums, 0.8, adsr);

        let mut dry_buf = Vec::new();
        let mut wet_buf = Vec::new();
        dry.render_ulaw(2400, &mut dry_buf);
        wet.render_ulaw(2400, &mut wet_buf);
        let diff: f32 = dry_buf
            .iter()
            .zip(wet_buf.iter())
            .map(|(&a, &b)| (ulaw_decode(a) - ulaw_decode(b)).abs())
            .sum::<f32>()
            / dry_buf.len() as f32;
        assert!(
            diff > 0.08,
            "FX must audibly transform MIDI PCM output, diff={diff}"
        );

        wet.release_song();
        let mut tail_energy = 0.0_f32;
        for _ in 0..80 {
            wet_buf.clear();
            wet.render_ulaw(640, &mut wet_buf);
            tail_energy += wet_buf.iter().map(|&u| ulaw_decode(u).abs()).sum::<f32>();
        }
        assert!(tail_energy > 50.0);
        assert!(!wet.is_active());
    }
}
