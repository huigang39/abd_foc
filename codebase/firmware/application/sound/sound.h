#ifndef ABD_APPLICATION_SOUND_SOUND_H
#define ABD_APPLICATION_SOUND_SOUND_H

#include <stdint.h>
#include "high_frequency_injection.h"

typedef struct {
    uint32_t note_id, transition_id;
    float frequency_hz, amplitude_a, envelope, age_s, release_start;
    float tail_frequency_hz, tail_amplitude_a, tail_remaining_s;
    bool gated, releasing;
} SoundVoice;

typedef struct {
    SoundVoice voices[SOUND_VOICE_COUNT];
    float transition_gain, release_s, peak_a;
    uint32_t updated_us, injection;
    bool initialized;
} SoundSynthesis;

void sound_prepare(SoundSynthesis *state, SoundFrame *frame, const SoundReference *reference,
                   uint32_t now_us, uint32_t task_period_us, uint32_t sample_period_us,
                   float current_limit_a);

struct DriveState;
void sound_step(struct DriveState *state, uint32_t now_us);

#endif
