pub mod acoustic;
pub mod audio_stream;
pub mod band;
pub mod band_synth;
mod drums;
mod playback;
mod settings;
mod snapshot;
mod song;
mod startup;
pub mod tone;

mod tempo {
    struct Segment {
        tick: u64,
        start_s: f64,
        tempo_us: f64,
    }

    impl Segment {
        fn seconds_at(&self, tick: u64, ppq: f64) -> f64 {
            self.start_s + ((tick - self.tick) as f64 / ppq) * (self.tempo_us / 1_000_000.)
        }
    }

    pub(super) struct TempoMap {
        ppq: f64,
        segments: Vec<Segment>,
    }

    impl TempoMap {
        pub(super) fn new(ppq: f64, mut changes: Vec<(u64, f64)>) -> Self {
            changes.sort_by_key(|e| e.0);
            let mut segments = Vec::with_capacity(changes.len() + 1);
            segments.push(Segment {
                tick: 0,
                start_s: 0.,
                tempo_us: 500_000.,
            });
            for (tick, tempo_us) in changes {
                let current = segments.last_mut().unwrap();
                if tick == current.tick {
                    current.tempo_us = tempo_us;
                } else {
                    let start_s = current.seconds_at(tick, ppq);
                    segments.push(Segment {
                        tick,
                        start_s,
                        tempo_us,
                    });
                }
            }
            Self { ppq, segments }
        }

        pub(super) fn seconds_at(&self, tick: u64) -> f64 {
            let end = self.segments.partition_point(|s| s.tick <= tick);
            self.segments[end - 1].seconds_at(tick, self.ppq)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn times_at_boundaries_include_prior_tempos_and_keep_the_last_change() {
            let map = TempoMap::new(
                480.,
                vec![(960, 250_000.), (480, 800_000.), (480, 1_000_000.)],
            );
            assert_eq!(map.seconds_at(0), 0.);
            assert_eq!(map.seconds_at(480), 0.5);
            assert_eq!(map.seconds_at(720), 1.);
            assert_eq!(map.seconds_at(960), 1.5);
            assert_eq!(map.seconds_at(1440), 1.75);
            assert_eq!(TempoMap::new(480., vec![]).seconds_at(480), 0.5);
            assert_eq!(
                TempoMap::new(480., vec![(0, 250_000.)]).seconds_at(480),
                0.25
            );
        }
    }
}

pub use acoustic::{
    ACOUSTIC_MAX_BANDS, ACOUSTIC_MAX_HZ, ACOUSTIC_MAX_POINTS, ACOUSTIC_MIN_HZ, ACOUSTIC_MIN_POINTS,
    AcousticBandKind, AcousticBiquadBand, AcousticCompFilter, AcousticProfile,
    AcousticResonancePeak, AcousticSweepConfig, AcousticSweepGenerator, AcousticSweepPoint,
    AcousticTargetCurve, BiquadCoeffs, analyze_step_capture, goertzel_magnitude_rms,
    measure_noise_floor_rms, simulate_motor_acoustic_response, simulated_motor_plant_db,
};
pub use audio_stream::{
    AudioTrack, LiveKeyboardPcmSynth, LiveVoiceProcessor, MidiPcmSynth, SOUND_PCM_FLAG_ACTIVE,
    SOUND_PCM_FLAG_SPLIT_AXIS, SOUND_PCM_FLAG_TORQUE_AXIS, SOUND_PCM_HEADER_BYTES, SOUND_PCM_MAGIC,
    SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE, SOUND_PCM_SAMPLE_RATE_HZ, SOUND_PCM_VERSION,
    SPECTRUM_BANDS, SPECTRUM_FFT_SIZE, build_audio_track_from_mono, build_voice_track_from_mono,
    compute_pcm_spectrum, compute_ulaw_spectrum, decode_audio_file, ulaw_decode, ulaw_encode,
    write_pcm16_mono_wav,
};
pub use band::{
    BAND_ALL_TRACKS_MASK, BAND_MAX_BARS, BAND_MAX_BPM, BAND_MIN_BPM, BAND_TRACK_COUNT, BandDrumHit,
    BandNote, BandPreset, BandProject, BandRole, BandRuntime, BandTrack, BandVocalClip,
    VocalArticulation, VocalVowel, phrase_vocal_notes,
};
pub use band_synth::{
    BandSynth, SOUND_PCM_PDO_MAGIC_BASE, SOUND_PCM_PDO_MAX_BYTES, pack_pcm_pdo_bytes,
    pack_pcm_pdo_words,
};
pub use drums::{DrumKind, DrumMode, MidiDrumHit};
pub use playback::{MidiPcmFrame, MidiRuntime, SoundAxisMode, VelocityLinkMode};
pub use song::{MidiNote, MidiSong, MidiTrackData};
pub use startup::{
    STARTUP_SOUND_EMPTY_MAGIC, STARTUP_SOUND_FLAG_ENABLED, STARTUP_SOUND_FLAG_HARMONICS,
    STARTUP_SOUND_HEADER_BYTES, STARTUP_SOUND_MAGIC, STARTUP_SOUND_MAX_BYTES,
    STARTUP_SOUND_MAX_DURATION_MS, STARTUP_SOUND_MAX_NOTES, STARTUP_SOUND_NAME_BYTES,
    StartupChimeOptions, StartupChimeSummary,
};
pub use tone::{
    EQ_MAX_DB, EQ_MIN_DB, SoundEffect, ToneProcessor, ToneSettings, VOICE_PITCH_MAX_ST,
    VOICE_PITCH_MIN_ST,
};

#[cfg(test)]
mod tests;
