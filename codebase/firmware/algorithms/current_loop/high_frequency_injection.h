#ifndef ABD_ALGORITHMS_CURRENT_LOOP_HIGH_FREQUENCY_INJECTION_H
#define ABD_ALGORITHMS_CURRENT_LOOP_HIGH_FREQUENCY_INJECTION_H

#include <stdint.h>
#include <stdbool.h>

#define SOUND_VOICE_COUNT 4u

typedef struct {
    float frequency_hz, amplitude_a;
    uint32_t received_us, duration_us, note_id;
} SoundVoiceReference;

typedef struct {
    float frequency_hz, amplitude_a;
    uint32_t sequence, received_us, duration_us;
    uint32_t injection;
    bool polyphonic;
    float attack_s, decay_s, sustain, release_s, peak_a;
    SoundVoiceReference voices[SOUND_VOICE_COUNT];
} SoundReference;

typedef struct {
    uint32_t phase_step, note_id;
    float amplitude_a, third, fifth;
} SoundOscillatorReference;

typedef struct {
    SoundOscillatorReference voices[SOUND_VOICE_COUNT * 2u];
    uint32_t sequence, received_us, duration_us, ramp_samples, injection;
    float ramp_step;
} SoundFrame;

typedef struct {
    uint32_t phase[SOUND_VOICE_COUNT * 2u], note_id[SOUND_VOICE_COUNT];
    float amplitude[SOUND_VOICE_COUNT * 2u], amplitude_step[SOUND_VOICE_COUNT * 2u];
    float output_amplitude_a, gain;
    uint32_t sequence, remaining_samples, injection;
    bool expired;
} HighFrequencyInjection;

float high_frequency_injection_step(HighFrequencyInjection *state,
                                    const SoundFrame *frame,
                                    uint32_t now_us, float current_limit_a);

#endif
