pub mod audio_stream;
mod drums;
mod playback;
mod settings;
mod snapshot;
mod song;
mod startup;
mod tempo;
pub mod tone;

pub use audio_stream::{
    AudioTrack, LiveKeyboardPcmSynth, LiveVoiceProcessor, MidiPcmSynth, SOUND_PCM_FLAG_ACTIVE,
    SOUND_PCM_FLAG_SPLIT_AXIS, SOUND_PCM_FLAG_TORQUE_AXIS, SOUND_PCM_HEADER_BYTES, SOUND_PCM_MAGIC,
    SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE, SOUND_PCM_SAMPLE_RATE_HZ, SOUND_PCM_VERSION,
    SPECTRUM_BANDS, SPECTRUM_FFT_SIZE, build_audio_track_from_mono, build_voice_track_from_mono,
    compute_pcm_spectrum, compute_ulaw_spectrum, decode_audio_file, ulaw_decode, ulaw_encode,
    write_pcm16_mono_wav,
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
