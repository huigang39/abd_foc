#include "sound.h"
#include <math.h>

static float approach(float value, float target, float step) {
    return value + fmaxf(-step, fminf(step, target - value));
}

static SoundOscillatorReference oscillator(float hz, float amplitude, uint32_t note_id,
                                            float dt, bool harmonics) {
    SoundOscillatorReference output = {.note_id = note_id};
    if (!isfinite(hz) || hz < 8 || hz > 8000 || hz * dt > 0.4f ||
        !isfinite(amplitude) || amplitude < 0)
        return output;
    output.phase_step = (uint32_t)(hz * dt * 4294967296.0f);
    if (harmonics) {
        const float available = 0.4f / (dt * hz);
        output.third = fminf(1, fmaxf(0, available - 3)) / 3;
        output.fifth = fminf(1, fmaxf(0, available - 5)) / 5;
    }
    output.amplitude_a = amplitude / (1 + output.third + output.fifth);
    return output;
}

void sound_prepare(SoundSynthesis *state, SoundFrame *frame, const SoundReference *reference,
                   uint32_t now_us, uint32_t task_period_us, uint32_t sample_period_us,
                   float current_limit_a) {
    const uint32_t sequence = frame->sequence + 1u;
    *frame = (SoundFrame){.sequence = sequence, .received_us = now_us};
    if (!reference || !isfinite(current_limit_a) || current_limit_a <= 0 ||
        sample_period_us == 0 || sample_period_us > 1000u ||
        task_period_us < 500u || task_period_us > 10000u) {
        *state = (SoundSynthesis){0};
        return;
    }
    uint32_t elapsed = state->initialized ? now_us - state->updated_us : task_period_us;
    if (elapsed > 100000u) {
        *state = (SoundSynthesis){0};
        elapsed = task_period_us;
    }
    state->updated_us = now_us;
    state->initialized = true;
    const float dt = (float)elapsed * 1e-6f;
    const float sample_dt = (float)sample_period_us * 1e-6f;
    const bool active = reference->polyphonic || reference->frequency_hz > 0;
    float attack = reference->polyphonic ? reference->attack_s : 0.008f;
    float decay = reference->polyphonic ? reference->decay_s : 0.05f;
    float sustain = reference->polyphonic ? reference->sustain : 0.8f;
    float release = reference->polyphonic ? reference->release_s : 0.06f;
    float peak_limit = reference->polyphonic ? reference->peak_a : current_limit_a;
    if (!isfinite(attack) || !isfinite(decay) || !isfinite(sustain) ||
        !isfinite(release) || !isfinite(peak_limit) || reference->injection > 3) {
        *state = (SoundSynthesis){0};
        return;
    }
    if (active) {
        state->release_s = release;
        state->peak_a = peak_limit;
        if (reference->injection != state->injection) {
            if (state->transition_gain == 0)
                state->injection = reference->injection;
            else
                state->transition_gain = fmaxf(0, state->transition_gain - dt * 200);
        } else {
            state->transition_gain = fminf(1, state->transition_gain + dt * 200);
        }
    } else {
        release = state->release_s;
        peak_limit = state->peak_a;
    }
    attack = fmaxf(0.002f, fminf(0.255f, attack));
    decay = fmaxf(0.002f, fminf(0.255f, decay));
    sustain = fmaxf(0, fminf(1, sustain));
    release = fmaxf(0.004f, fminf(0.255f, release));
    const float limit = fmaxf(0, fminf(current_limit_a, peak_limit));
    const bool harmonics = (state->injection & 2u) != 0;
    frame->duration_us = task_period_us * 3u;
    frame->ramp_samples = (task_period_us + sample_period_us - 1u) / sample_period_us;
    frame->ramp_step = 1.0f / (float)frame->ramp_samples;
    frame->injection = state->injection;
    float peak = 0;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i) {
        SoundVoice *voice = &state->voices[i];
        SoundVoiceReference target = reference->voices[i];
        if (!reference->polyphonic) {
            target = i ? (SoundVoiceReference){0} : (SoundVoiceReference){
                .frequency_hz = reference->frequency_hz,
                .amplitude_a = reference->amplitude_a,
                .received_us = reference->received_us,
                .duration_us = reference->duration_us,
                .note_id = isfinite(reference->frequency_hz) && reference->frequency_hz >= 8 &&
                    reference->frequency_hz <= 8000 ? (uint32_t)(reference->frequency_hz * 1000) : 0};
        }
        const bool gate = isfinite(target.frequency_hz) && target.frequency_hz >= 8 &&
            target.frequency_hz <= 8000 && target.frequency_hz * sample_dt <= 0.4f &&
            isfinite(target.amplitude_a) && target.amplitude_a > 0 &&
            target.duration_us > 0 && target.duration_us <= 100000u &&
            now_us - target.received_us < target.duration_us;
        if (gate && (!voice->gated || voice->note_id != target.note_id)) {
            voice->tail_frequency_hz = voice->frequency_hz;
            voice->tail_amplitude_a = voice->amplitude_a * voice->envelope;
            voice->tail_remaining_s = 0.005f;
            voice->note_id = target.note_id;
            ++voice->transition_id;
            voice->envelope = voice->age_s = 0;
            voice->releasing = false;
        }
        if (!gate && voice->gated) {
            voice->releasing = true;
            voice->release_start = voice->envelope;
            voice->age_s = 0;
        }
        voice->gated = gate;
        voice->age_s = fminf(10, voice->age_s + dt);
        if (gate) {
            voice->frequency_hz = target.frequency_hz;
            voice->amplitude_a = approach(voice->amplitude_a,
                fminf(target.amplitude_a, current_limit_a), current_limit_a * dt * 200);
            if (voice->age_s < attack) {
                const float x = voice->age_s / attack;
                voice->envelope = x * x * (3 - 2 * x);
            } else {
                const float x = fminf(1, (voice->age_s - attack) / decay);
                voice->envelope = 1 - (1 - sustain) * x * x * (3 - 2 * x);
            }
        } else if (voice->releasing) {
            const float x = fminf(1, voice->age_s / release);
            voice->envelope = voice->release_start * (1 - x * x * (3 - 2 * x));
            if (x >= 1)
                voice->releasing = false;
        }
        voice->amplitude_a = fminf(voice->amplitude_a, current_limit_a);
        const float amplitude = voice->amplitude_a * voice->envelope;
        frame->voices[i] = oscillator(voice->frequency_hz, amplitude, voice->transition_id,
                                      sample_dt, harmonics);
        float tail = 0;
        if (voice->tail_remaining_s > 0) {
            voice->tail_remaining_s = fmaxf(0, voice->tail_remaining_s - dt);
            tail = fminf(current_limit_a, voice->tail_amplitude_a) * voice->tail_remaining_s * 200;
        }
        frame->voices[i + SOUND_VOICE_COUNT] = oscillator(voice->tail_frequency_hz, tail,
            voice->transition_id, sample_dt, harmonics);
        peak += amplitude + tail;
    }
    const float gain = (peak > limit && peak > 0 ? limit / peak : 1) * state->transition_gain;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i)
        frame->voices[i].amplitude_a *= gain;
}
