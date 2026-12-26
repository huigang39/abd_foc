#ifndef HIGH_FREQUENCY_INJECTION_H
#define HIGH_FREQUENCY_INJECTION_H

#include <stdint.h>
#include <stdbool.h>

#define SOUND_VOICE_COUNT 4u
#define SOUND_TAIL_COUNT 4u
#define SOUND_OSCILLATOR_COUNT (SOUND_VOICE_COUNT + SOUND_TAIL_COUNT)

enum {
    SOUND_ROLE_HARMONY = 0u,
    SOUND_ROLE_MELODY = 1u,
    SOUND_ROLE_BASS = 2u,
    SOUND_ROLE_ACCENT = 3u
};

typedef struct {
    float frequency_hz, amplitude_a;
    uint32_t received_us, duration_us, note_id;
    uint8_t role;
} SoundVoiceReference;

enum {
    SOUND_DRUM_KICK = 1u,
    SOUND_DRUM_SNARE = 1u,
    SOUND_DRUM_CLAP = 2u,
    SOUND_DRUM_HAT_CLOSED = 1u,
    SOUND_DRUM_HAT_OPEN = 2u,
    SOUND_DRUM_TOM_LOW = 1u,
    SOUND_DRUM_TOM_HIGH = 2u,
    SOUND_DRUM_RIMSHOT = 3u
};

typedef struct {
    uint32_t sequence, received_us;
    float peak_a;
    uint8_t kick_kind, kick_amp6;
    uint8_t snare_kind, snare_amp6;
    uint8_t hat_kind, hat_amp6;
    uint8_t tom_kind, tom_amp6;
    uint8_t duck_pct;
} SoundDrumReference;

typedef struct {
    float frequency_hz, amplitude_a;
    uint32_t sequence, received_us, duration_us;
    uint32_t injection;
    bool polyphonic;
    float attack_s, decay_s, sustain, release_s, peak_a;
    SoundVoiceReference voices[SOUND_VOICE_COUNT];
    SoundDrumReference drum;
} SoundReference;

typedef struct {
    uint32_t phase_step, note_id;
    float amplitude_a, second, third, fifth, omega_rad_s;
    float split_d, split_q;
    uint8_t handoff_source;
} SoundOscillatorReference;

typedef struct {
    SoundOscillatorReference voices[SOUND_OSCILLATOR_COUNT];
    SoundDrumReference drum;
    uint32_t sequence, received_us, duration_us, ramp_samples, injection;
    float ramp_step, sample_dt_s;
} SoundFrame;

typedef struct {
    uint32_t sequence, prng;
    float hp_prev, duck_gain;
    uint32_t kick_phase, snare_phase, hat_phase1, hat_phase2, tom_phase;
    float kick_hz, kick_env, kick_amp, kick_click;
    float snare_hz, snare_env, snare_noise_env, snare_amp, clap_age_s;
    float hat_env, hat_amp, hat_decay;
    float tom_hz, tom_end_hz, tom_env, tom_amp, tom_decay, tom_noise;
    uint8_t snare_kind, tom_kind;
} SoundDrumState;

#define SOUND_PCM_MAGIC 0x4D435053u
#define SOUND_PCM_VERSION 1u
#define SOUND_PCM_RING_SIZE 4096u
#define SOUND_PCM_RING_MASK (SOUND_PCM_RING_SIZE - 1u)
#define SOUND_PCM_PDO_MAGIC_BASE 14082000.0f
#define SOUND_PCM_PDO_MAX_BYTES 24u

enum {
    SOUND_INJ_TORQUE_AXIS = 1u << 0,
    SOUND_INJ_HARMONICS = 1u << 1,
    SOUND_INJ_SPLIT_AXIS = 1u << 2
};

enum {
    SOUND_PCM_FLAG_ACTIVE = 1u << 0,
    SOUND_PCM_FLAG_TORQUE_AXIS = 1u << 1,
    SOUND_PCM_FLAG_SPLIT_AXIS = 1u << 2
};

typedef struct {
    uint32_t magic;
    uint32_t version;
    uint32_t capacity;
    uint32_t sample_rate_hz;
    uint32_t flags;
    uint32_t generation;
    uint32_t write_pos;
    uint32_t read_pos;
    float amplitude_a;
    uint32_t underruns;
    uint32_t seek_pos;
    uint32_t reserved[5];
    uint8_t data[SOUND_PCM_RING_SIZE];
} SoundPcmStream;

typedef struct {
    uint32_t generation, read_pos, frac_q16;
    float prev_sample, curr_sample, dc_est, smooth_out, prev_out_a, deriv_lpf, fade_gain;
    float xover_lp1, xover_lp2, prev_d_a, prev_q_a, deriv_d_lpf, deriv_q_lpf;
    float cached_dt_s, dc_alpha, lpf_alpha, svf_a1, svf_a2, svf_a3, inv_dt_s;
    bool underrun_latched, stream_active;
} SoundPcmPlayerState;

typedef struct {
    uint32_t phase[SOUND_OSCILLATOR_COUNT], note_id[SOUND_OSCILLATOR_COUNT];
    float amplitude[SOUND_OSCILLATOR_COUNT], amplitude_step[SOUND_OSCILLATOR_COUNT];
    float split_d[SOUND_OSCILLATOR_COUNT], split_q[SOUND_OSCILLATOR_COUNT];
    uint32_t body_phase[SOUND_VOICE_COUNT];
    SoundDrumState drum;
    SoundPcmPlayerState pcm;
    float output_amplitude_a, output_feedforward_v, gain;
    uint32_t sequence, remaining_samples, injection;
    bool expired;
} HighFrequencyInjection;

extern volatile SoundPcmStream sound_pcm_stream;

void sound_pcm_stream_init(void);

void sound_pcm_push_pdo(uint32_t sample_rate_hz,
                        uint32_t flags,
                        uint32_t generation,
                        float amplitude_a,
                        const uint8_t *samples,
                        uint32_t count);

void sound_pcm_stop_pdo(void);

float sound_pcm_step(HighFrequencyInjection *state,
                     float dt_s,
                     float current_limit_a,
                     float inductance_h,
                     float voltage_limit_v,
                     float *feedforward_v);

void sound_pcm_step_axes(HighFrequencyInjection *state,
                         float dt_s,
                         float current_limit_a,
                         float inductance_d_h,
                         float inductance_q_h,
                         float voltage_limit_v,
                         float *out_d_a,
                         float *out_q_a,
                         float *ff_d_v,
                         float *ff_q_v);

float high_frequency_injection_step_with_feedforward(HighFrequencyInjection *state,
                                                     const SoundFrame *frame,
                                                     uint32_t now_us,
                                                     float current_limit_a,
                                                     float inductance_h,
                                                     float voltage_limit_v,
                                                     float *feedforward_v);

void high_frequency_injection_step_axes(HighFrequencyInjection *state,
                                        const SoundFrame *frame,
                                        uint32_t now_us,
                                        float current_limit_a,
                                        float inductance_d_h,
                                        float inductance_q_h,
                                        float voltage_limit_v,
                                        float *out_d_a,
                                        float *out_q_a,
                                        float *ff_d_v,
                                        float *ff_q_v);

#endif
