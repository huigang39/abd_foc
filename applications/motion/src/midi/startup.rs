use super::MidiRuntime;
use serde_json::{Value, json};

pub const STARTUP_SOUND_MAGIC: u32 = 0x314D_4353;
pub const STARTUP_SOUND_EMPTY_MAGIC: u32 = 0x304D_4353;
pub const STARTUP_SOUND_VERSION: u8 = 1;
pub const STARTUP_SOUND_NAME_BYTES: usize = 24;
pub const STARTUP_SOUND_HEADER_BYTES: usize = 40;
pub const STARTUP_SOUND_NOTE_BYTES: usize = 6;
pub const STARTUP_SOUND_MAX_NOTES: usize = 120;
pub const STARTUP_SOUND_MAX_BYTES: usize =
    STARTUP_SOUND_HEADER_BYTES + STARTUP_SOUND_MAX_NOTES * STARTUP_SOUND_NOTE_BYTES;
pub const STARTUP_SOUND_MAX_DURATION_MS: u16 = 15_000;
pub const STARTUP_SOUND_MAX_AMPLITUDE_MA: u16 = 20_000;

pub const STARTUP_SOUND_FLAG_ENABLED: u8 = 1 << 0;
pub const STARTUP_SOUND_FLAG_HARMONICS: u8 = 1 << 1;

#[derive(Clone, Copy, Debug)]
pub struct StartupChimeOptions {
    pub enabled: bool,
    pub start_s: f64,
    pub max_duration_s: f64,
    pub max_blob_bytes: Option<usize>,
}

impl Default for StartupChimeOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            start_s: 0.0,
            max_duration_s: 5.0,
            max_blob_bytes: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartupChimeSummary {
    pub stored: bool,
    pub enabled: bool,
    pub harmonics: bool,
    pub name: String,
    pub note_count: u16,
    pub duration_ms: u16,
    pub amplitude_ma: u16,
    pub attack_ms: u8,
    pub decay_ms: u8,
    pub release_ms: u8,
    pub sustain_u8: u8,
    pub total_bytes: u32,
    pub truncated: bool,
}

impl StartupChimeSummary {
    pub fn to_json(&self) -> Value {
        json!({
            "stored": self.stored,
            "enabled": self.enabled,
            "harmonics": self.harmonics,
            "name": self.name,
            "noteCount": self.note_count,
            "durationMs": self.duration_ms,
            "amplitudeA": (f64::from(self.amplitude_ma) / 1000.0 * 1000.0).round() / 1000.0,
            "attackMs": self.attack_ms,
            "decayMs": self.decay_ms,
            "releaseMs": self.release_ms,
            "sustain": (f64::from(self.sustain_u8) / 255.0 * 100.0).round() / 100.0,
            "totalBytes": self.total_bytes,
            "truncated": self.truncated,
        })
    }
}

fn encode_utf8_name(name: &str) -> [u8; STARTUP_SOUND_NAME_BYTES] {
    let mut out = [0u8; STARTUP_SOUND_NAME_BYTES];
    let trimmed = name.trim();
    let mut len = 0usize;
    for ch in trimmed.chars() {
        let ch_len = ch.len_utf8();
        if len + ch_len > STARTUP_SOUND_NAME_BYTES {
            break;
        }
        ch.encode_utf8(&mut out[len..len + ch_len]);
        len += ch_len;
    }
    out
}

impl MidiRuntime {
    pub fn encode_startup_chime(
        &self,
        opts: StartupChimeOptions,
        current_limit_a: f64,
    ) -> Result<(Vec<u8>, StartupChimeSummary), String> {
        let track = self
            .current_track()
            .filter(|t| !t.notes.is_empty() && t.duration_s > 0.01)
            .ok_or_else(|| "当前曲目没有可写入的音符".to_owned())?;

        let rate = self.rate.clamp(0.25, 4.0);
        let first_note_s = track
            .notes
            .iter()
            .map(|n| n.start_s)
            .filter(|s| s.is_finite() && *s >= 0.0)
            .fold(f64::INFINITY, f64::min);
        let requested_start = if opts.start_s <= 0.0 && first_note_s.is_finite() {
            first_note_s
        } else {
            opts.start_s
        };
        let start_s = requested_start.max(0.0).min((track.duration_s - 0.05).max(0.0));
        let max_real_s = opts.max_duration_s.clamp(0.3, 15.0);
        let max_song_end_s = (start_s + max_real_s * rate).min(track.duration_s);

        let mut notes: Vec<(u16, u16, u8, u8)> = Vec::new();
        for n in &track.notes {
            let note_end = n.start_s + n.duration_s;
            if note_end <= start_s || n.start_s >= max_song_end_s {
                continue;
            }
            let clipped_start = n.start_s.max(start_s) - start_s;
            let clipped_end = note_end.min(max_song_end_s) - start_s;
            let real_start_ms = ((clipped_start / rate) * 1000.0).round();
            let real_dur_ms = (((clipped_end - clipped_start) / rate) * 1000.0).round();
            if real_start_ms < 0.0 || real_start_ms >= f64::from(STARTUP_SOUND_MAX_DURATION_MS) {
                continue;
            }
            let start_ms = (real_start_ms as u32).min(u32::from(STARTUP_SOUND_MAX_DURATION_MS - 1)) as u16;
            let dur_ms = (real_dur_ms as u32)
                .clamp(15, u32::from(STARTUP_SOUND_MAX_DURATION_MS - start_ms))
                as u16;
            let pitch = (i32::from(n.pitch) + self.transpose).clamp(12, 118) as u8;
            let velocity = n.velocity.clamp(1, 127);
            notes.push((start_ms, dur_ms, pitch, velocity));
        }

        if notes.is_empty() {
            return Err("所选时间段内没有可写入的音符".into());
        }

        notes.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.2.cmp(&a.2)));
        let lead_ms = notes[0].0;
        if lead_ms > 0 {
            for note in &mut notes {
                note.0 = note.0.saturating_sub(lead_ms);
            }
        }

        // Compact simultaneous dense chords down to the 4 voices the firmware can actually play
        // (preserve highest melody, lowest bass, and loudest inner voices; deduplicate same pitch).
        let mut compacted: Vec<(u16, u16, u8, u8)> = Vec::with_capacity(notes.len());
        let mut i = 0;
        while i < notes.len() {
            let t = notes[i].0;
            let mut j = i + 1;
            while j < notes.len() && notes[j].0 <= t.saturating_add(12) {
                j += 1;
            }
            let mut group: Vec<(u16, u16, u8, u8)> = notes[i..j].to_vec();
            group.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| b.3.cmp(&a.3)));
            group.dedup_by_key(|n| n.2);
            group.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.3.cmp(&a.3)));
            if group.len() <= 4 {
                compacted.extend(group);
            } else {
                let mut picked = Vec::with_capacity(4);
                picked.push(group[0]); // highest melody
                picked.push(*group.last().unwrap()); // lowest bass
                let mut inner: Vec<(u16, u16, u8, u8)> = group[1..group.len() - 1].to_vec();
                inner.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)));
                picked.extend(inner.into_iter().take(2));
                picked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.2.cmp(&a.2)));
                compacted.extend(picked);
            }
            i = j;
        }
        notes = compacted;
        notes.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.2.cmp(&a.2)));

        let max_notes = opts
            .max_blob_bytes
            .map(|cap| {
                cap.saturating_sub(STARTUP_SOUND_HEADER_BYTES) / STARTUP_SOUND_NOTE_BYTES
            })
            .unwrap_or(STARTUP_SOUND_MAX_NOTES)
            .min(STARTUP_SOUND_MAX_NOTES);
        if max_notes == 0 {
            return Err(format!(
                "设备参数区剩余空间不足（剩余 {} 字节），无法写入上电音效",
                opts.max_blob_bytes.unwrap_or(0)
            ));
        }

        let mut truncated = max_song_end_s + 0.02 < track.duration_s;
        if notes.len() > max_notes {
            let orig_notes = notes.len();
            let orig_bytes = STARTUP_SOUND_HEADER_BYTES + orig_notes * STARTUP_SOUND_NOTE_BYTES;
            if let Some(cap) = opts.max_blob_bytes
                && cap < STARTUP_SOUND_MAX_BYTES
            {
                return Err(format!(
                    "所选片段音符过多（{orig_notes} 音符 / 需 {orig_bytes} 字节），当前设备参数区剩余空间仅 {cap} 字节（最多约 {max_notes} 音符），请缩短选取片段"
                ));
            }
            notes.truncate(max_notes);
            truncated = true;
        }

        let max_end_ms = notes
            .iter()
            .map(|&(s, d, _, _)| u32::from(s) + u32::from(d))
            .max()
            .unwrap_or(500);
        let duration_ms = max_end_ms.clamp(100, u32::from(STARTUP_SOUND_MAX_DURATION_MS)) as u16;

        let safe_max_a = (current_limit_a.clamp(0.1, 50.0) * 0.5).clamp(0.05, 20.0);
        let target_a = (self.amplitude_a * self.volume).clamp(0.05, safe_max_a);
        let amplitude_ma = ((target_a * 1000.0).round() as u32)
            .clamp(50, u32::from(STARTUP_SOUND_MAX_AMPLITUDE_MA)) as u16;

        let attack_ms = self.attack_ms.max(2);
        let decay_ms = self.decay_ms.max(2);
        let release_ms = self.release_ms.max(4);
        let sustain_u8 = (self.sustain.clamp(0.0, 1.0) * 255.0).round() as u8;
        let flags = (if opts.enabled {
            STARTUP_SOUND_FLAG_ENABLED
        } else {
            0
        }) | (if self.harmonics {
            STARTUP_SOUND_FLAG_HARMONICS
        } else {
            0
        });

        let name_bytes = encode_utf8_name(&self.song.name);
        let clean_name = String::from_utf8_lossy(
            name_bytes
                .split(|&b| b == 0)
                .next()
                .unwrap_or_default(),
        )
        .into_owned();

        let note_count = notes.len() as u16;
        let total_len = STARTUP_SOUND_HEADER_BYTES + notes.len() * STARTUP_SOUND_NOTE_BYTES;
        let mut blob = Vec::with_capacity(total_len);
        blob.extend_from_slice(&STARTUP_SOUND_MAGIC.to_le_bytes());
        blob.push(STARTUP_SOUND_VERSION);
        blob.push(flags);
        blob.push(attack_ms);
        blob.push(release_ms);
        blob.extend_from_slice(&amplitude_ma.to_le_bytes());
        blob.extend_from_slice(&duration_ms.to_le_bytes());
        blob.extend_from_slice(&note_count.to_le_bytes());
        blob.push(decay_ms);
        blob.push(sustain_u8);
        blob.extend_from_slice(&name_bytes);
        for (start_ms, dur_ms, pitch, velocity) in notes {
            blob.extend_from_slice(&start_ms.to_le_bytes());
            blob.extend_from_slice(&dur_ms.to_le_bytes());
            blob.push(pitch);
            blob.push(velocity);
        }
        debug_assert_eq!(blob.len(), total_len);
        debug_assert!(blob.len() <= STARTUP_SOUND_MAX_BYTES);

        let summary = StartupChimeSummary {
            stored: true,
            enabled: opts.enabled,
            harmonics: self.harmonics,
            name: clean_name,
            note_count,
            duration_ms,
            amplitude_ma,
            attack_ms,
            decay_ms,
            release_ms,
            sustain_u8,
            total_bytes: blob.len() as u32,
            truncated,
        };
        Ok((blob, summary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_bundled_nokia_tune_within_flash_budget() {
        let rt = MidiRuntime::default();
        let (blob, summary) = rt
            .encode_startup_chime(StartupChimeOptions::default(), 10.0)
            .expect("encode nokia tune");
        assert!(blob.len() >= STARTUP_SOUND_HEADER_BYTES);
        assert!(blob.len() <= STARTUP_SOUND_MAX_BYTES);
        assert_eq!(
            u32::from_le_bytes(blob[0..4].try_into().unwrap()),
            STARTUP_SOUND_MAGIC
        );
        assert_eq!(blob[4], STARTUP_SOUND_VERSION);
        assert_ne!(blob[5] & STARTUP_SOUND_FLAG_ENABLED, 0);
        assert_eq!(summary.note_count as usize * 6 + 40, blob.len());
        assert!(summary.note_count > 0 && summary.note_count <= STARTUP_SOUND_MAX_NOTES as u16);
        assert!(summary.duration_ms > 500 && summary.duration_ms <= 5_000);
        assert!(summary.name.starts_with("Nokia Tune"));
    }

    #[test]
    fn encodes_utf8_song_name_safely_at_char_boundary() {
        let mut rt = MidiRuntime::default();
        rt.song.name = "关节开机启动提示音效测试曲目名称很长".into();
        let (blob, summary) = rt
            .encode_startup_chime(StartupChimeOptions::default(), 10.0)
            .expect("encode utf8 name");
        assert!(summary.name.len() <= STARTUP_SOUND_NAME_BYTES);
        assert!(std::str::from_utf8(&blob[16..40]).is_ok());
        assert!(summary.name.starts_with("关节开机"));
    }
}
