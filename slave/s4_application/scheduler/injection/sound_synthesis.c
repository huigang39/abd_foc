#include "math_constants.h"
#include "sound.h"
#include <math.h>

static float approach(float value, float target, float step) {
    return value + fmaxf(-step, fminf(step, target - value));
}

static float acoustic_eq_gain(float hz) {
    if (hz < 260.0f) {
        const float t = fminf(1.0f, fmaxf(0.0f, (260.0f - hz) / 160.0f));
        return 1.0f + 0.25f * t;
    }
    if (hz <= 850.0f)
        return 1.0f;
    if (hz <= 1800.0f) {
        const float t = (hz - 850.0f) / 950.0f;
        return 1.0f - 0.18f * t;
    }
    const float t = fminf(1.0f, (hz - 1800.0f) / 2600.0f);
    return 0.82f - 0.28f * t;
}

static SoundOscillatorReference oscillator(float hz,
                                           float amplitude,
                                           uint32_t note_id,
                                           float dt,
                                           bool harmonics,
                                           uint8_t role,
                                           float age_s,
                                           uint8_t handoff_source) {
    SoundOscillatorReference output = {.note_id = note_id, .handoff_source = handoff_source};
    if (!isfinite(hz) || hz < 8.0f || hz > 8000.0f || hz * dt > 0.4f || !isfinite(amplitude) ||
        amplitude <= 0.0f)
        return output;
    output.phase_step = (uint32_t)(hz * dt * 4294967296.0f);
    output.omega_rad_s = MATH_TAU * hz;
    const float available = 0.4f / (dt * hz);
    const float nyq2 = fminf(1.0f, fmaxf(0.0f, available - 2.0f));
    const float nyq3 = fminf(1.0f, fmaxf(0.0f, available - 3.0f));
    const float nyq5 = fminf(1.0f, fmaxf(0.0f, available - 5.0f));
    const float clamped_age = fmaxf(0.0f, fminf(10.0f, age_s));
    const float bright = expf(-clamped_age * 7.0f);
    float s2 = 0.0f, s3 = 0.0f, s5 = 0.0f;
    if (harmonics) {
        float warmth = 0.0f;
        if (hz <= 260.0f)
            warmth = 1.0f;
        else if (hz < 680.0f)
            warmth = (680.0f - hz) * (1.0f / 420.0f);
        if (role == SOUND_ROLE_BASS && hz < 520.0f)
            warmth = fminf(1.0f, warmth * 1.15f + 0.15f);
        if (warmth > 0.0f) {
            s2 += warmth * (0.36f + 0.08f * bright) * nyq2;
            s3 += warmth * (0.20f + 0.05f * bright) * nyq3;
            s5 += warmth * 0.08f * nyq5;
        }
    }
    if (hz >= 380.0f && hz < 1550.0f) {
        const float rise = fminf(1.0f, (hz - 380.0f) * (1.0f / 260.0f));
        const float fall = fminf(1.0f, (1550.0f - hz) * (1.0f / 650.0f));
        const float role_gain = (role == SOUND_ROLE_MELODY || role == SOUND_ROLE_ACCENT) ? 1.0f
                                : role == SOUND_ROLE_HARMONY                             ? 0.55f
                                                                                         : 0.30f;
        s2 += rise * fall * role_gain * (0.06f + 0.18f * bright) * nyq2;
    }
    output.second = fminf(0.45f, s2);
    output.third = fminf(0.26f, s3);
    output.fifth = fminf(0.10f, s5);
    const float energy_norm =
        sqrtf(1.0f + 1.25f * (output.second * output.second + output.third * output.third +
                              output.fifth * output.fifth));
    output.amplitude_a = amplitude / energy_norm;
    const float lo = 785.3982f;
    const float hi = 1225.2211f;
    if (output.omega_rad_s <= lo) {
        output.split_q = 1.0f;
        output.split_d = 0.0f;
    } else if (output.omega_rad_s >= hi) {
        output.split_q = 0.0f;
        output.split_d = 1.0f;
    } else {
        const float t = (output.omega_rad_s - lo) * (1.0f / (hi - lo));
        const float qp = 1.0f - t * t * (3.0f - 2.0f * t);
        output.split_q = qp >= 1.0f ? 1.0f : (qp <= 0.0f ? 0.0f : sqrtf(qp));
        output.split_d = qp <= 0.0f ? 1.0f : (qp >= 1.0f ? 0.0f : sqrtf(1.0f - qp));
    }
    return output;
}

static void spawn_tail(SoundSynthesis *state,
                       uint8_t source_voice,
                       float hz,
                       float amp,
                       float release_s,
                       uint8_t role) {
    if (!isfinite(hz) || hz < 8.0f || hz > 8000.0f || !isfinite(amp) || amp <= 1e-4f)
        return;
    unsigned slot = 0;
    float quietest = 1e30f;
    for (unsigned i = 0; i < SOUND_TAIL_COUNT; ++i) {
        const SoundTail *tail = &state->tails[i];
        if (!tail->active) {
            slot = i;
            break;
        }
        const float x =
            tail->duration_s > 0.0f ? fminf(1.0f, tail->age_s / tail->duration_s) : 1.0f;
        const float rem = tail->amplitude_a * (1.0f - x * x * (3.0f - 2.0f * x));
        if (rem < quietest) {
            quietest = rem;
            slot = i;
        }
    }
    const uint32_t id = ++state->next_tail_id ? state->next_tail_id : ++state->next_tail_id;
    state->tails[slot] = (SoundTail){.transition_id = id,
                                     .frequency_hz = hz,
                                     .amplitude_a = amp * 0.72f,
                                     .age_s = 0.0f,
                                     .duration_s = fmaxf(0.012f, fminf(0.065f, release_s * 0.85f)),
                                     .source_voice = source_voice,
                                     .role = role,
                                     .active = true};
}

void sound_prepare(SoundSynthesis *state,
                   SoundFrame *frame,
                   const SoundReference *reference,
                   uint32_t now_us,
                   uint32_t task_period_us,
                   uint32_t sample_period_us,
                   float current_limit_a) {
    const uint32_t sequence = frame->sequence + 1u;
    *frame = (SoundFrame){.sequence = sequence, .received_us = now_us};
    for (unsigned i = 0; i < SOUND_OSCILLATOR_COUNT; ++i)
        frame->voices[i].handoff_source = 0xffu;
    if (!reference || !isfinite(current_limit_a) || current_limit_a <= 0 || sample_period_us == 0 ||
        sample_period_us > 1000u || task_period_us < 500u || task_period_us > 10000u) {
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
    if (!isfinite(attack) || !isfinite(decay) || !isfinite(sustain) || !isfinite(release) ||
        !isfinite(peak_limit) || reference->injection > 7u) {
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
    frame->sample_dt_s = sample_dt;
    frame->injection = state->injection;
    frame->drum = reference->drum;
    frame->drum.peak_a = fmaxf(0.0f, fminf(current_limit_a, frame->drum.peak_a));
    float peak = 0.0f, peak_sq = 0.0f;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT; ++i) {
        SoundVoice *voice = &state->voices[i];
        SoundVoiceReference target = reference->voices[i];
        if (!reference->polyphonic) {
            target = i ? (SoundVoiceReference){0}
                       : (SoundVoiceReference){.frequency_hz = reference->frequency_hz,
                                               .amplitude_a = reference->amplitude_a,
                                               .received_us = reference->received_us,
                                               .duration_us = reference->duration_us,
                                               .note_id =
                                                   isfinite(reference->frequency_hz) &&
                                                           reference->frequency_hz >= 8 &&
                                                           reference->frequency_hz <= 8000
                                                       ? (uint32_t)(reference->frequency_hz * 1000)
                                                       : 0,
                                               .role = SOUND_ROLE_MELODY};
        }
        const bool gate = isfinite(target.frequency_hz) && target.frequency_hz >= 8 &&
                          target.frequency_hz <= 8000 && target.frequency_hz * sample_dt <= 0.4f &&
                          isfinite(target.amplitude_a) && target.amplitude_a > 0 &&
                          target.duration_us > 0 && target.duration_us <= 100000u &&
                          now_us - target.received_us < target.duration_us;
        if (gate && (!voice->gated || voice->note_id != target.note_id)) {
            const float prev_amp = voice->amplitude_a * voice->envelope;
            if (prev_amp > 1e-3f)
                spawn_tail(state, (uint8_t)i, voice->frequency_hz, prev_amp, release, voice->role);
            voice->note_id = target.note_id;
            voice->role = target.role;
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
        float voice_attack = attack;
        float voice_sustain = sustain;
        if (voice->role == SOUND_ROLE_MELODY) {
            voice_attack = fmaxf(0.002f, attack * 0.70f);
            voice_sustain = fminf(1.0f, sustain + 0.08f);
        } else if (voice->role == SOUND_ROLE_BASS) {
            voice_attack = fminf(0.255f, attack * 1.15f);
            voice_sustain = fminf(1.0f, sustain + 0.05f);
        } else if (voice->role == SOUND_ROLE_ACCENT) {
            voice_attack = fmaxf(0.002f, attack * 0.55f);
            voice_sustain = fminf(1.0f, sustain + 0.10f);
        } else {
            voice_attack = fminf(0.255f, attack * 1.25f);
            voice_sustain = sustain * 0.90f;
        }
        if (gate) {
            voice->frequency_hz = target.frequency_hz;
            voice->role = target.role;
            voice->amplitude_a = approach(voice->amplitude_a,
                                          fminf(target.amplitude_a, current_limit_a),
                                          current_limit_a * dt * 200);
            const float hi_t = fminf(1.0f, fmaxf(0.0f, (voice->frequency_hz - 650.0f) / 1000.0f));
            const float eff_attack =
                fmaxf(0.006f * hi_t + 0.002f, voice_attack * (1.0f + 0.25f * hi_t));
            const float eff_decay = fmaxf(0.035f, decay * (1.0f + 0.60f * hi_t));
            const float eff_sustain = voice_sustain * (1.0f - 0.28f * hi_t);
            if (voice->age_s < eff_attack) {
                const float x = voice->age_s / eff_attack;
                voice->envelope = x * x * (3 - 2 * x);
            } else {
                const float after = voice->age_s - eff_attack;
                const float x = fminf(1, after / eff_decay);
                const float base_env = 1 - (1 - eff_sustain) * x * x * (3 - 2 * x);
                const float natural_fade = hi_t > 0.0f ? expf(-after * (0.65f * hi_t)) : 1.0f;
                voice->envelope = base_env * (0.45f + 0.55f * natural_fade);
            }
        } else if (voice->releasing) {
            const float x = fminf(1, voice->age_s / release);
            voice->envelope = voice->release_start * (1 - x * x * (3 - 2 * x));
            if (x >= 1)
                voice->releasing = false;
        }
        voice->amplitude_a = fminf(voice->amplitude_a, current_limit_a);
        const float eq = acoustic_eq_gain(voice->frequency_hz);
        const float amplitude = fminf(current_limit_a, voice->amplitude_a * voice->envelope * eq);
        frame->voices[i] = oscillator(voice->frequency_hz,
                                      amplitude,
                                      voice->transition_id,
                                      sample_dt,
                                      harmonics,
                                      voice->role,
                                      voice->releasing ? 1.0f : voice->age_s,
                                      0xffu);
        peak += amplitude;
        peak_sq += amplitude * amplitude;
    }
    for (unsigned j = 0; j < SOUND_TAIL_COUNT; ++j) {
        SoundTail *tail = &state->tails[j];
        if (!tail->active)
            continue;
        tail->age_s += dt;
        if (tail->age_s >= tail->duration_s) {
            tail->active = false;
            continue;
        }
        const float x = fminf(1.0f, tail->age_s / tail->duration_s);
        const float env = 1.0f - x * x * (3.0f - 2.0f * x);
        const float eq = acoustic_eq_gain(tail->frequency_hz);
        const float amp = fminf(current_limit_a, tail->amplitude_a * env * eq);
        frame->voices[SOUND_VOICE_COUNT + j] = oscillator(tail->frequency_hz,
                                                          amp,
                                                          tail->transition_id,
                                                          sample_dt,
                                                          harmonics,
                                                          tail->role,
                                                          1.0f,
                                                          tail->source_voice);
        peak += amp;
        peak_sq += amp * amp;
    }
    const float rms_peak = sqrtf(peak_sq) * 1.41421356f;
    const float effective_peak = fminf(peak, fmaxf(rms_peak, peak * 0.65f));
    const float gain =
        (effective_peak > limit && effective_peak > 0.0f ? limit / effective_peak : 1.0f) *
        state->transition_gain;
    for (unsigned i = 0; i < SOUND_OSCILLATOR_COUNT; ++i)
        frame->voices[i].amplitude_a *= gain;
    if (peak <= 0.0f && (frame->drum.sequence == 0u || frame->drum.peak_a <= 0.0f ||
                         now_us - frame->drum.received_us >= 250000u))
        frame->duration_us = 0u;
}
