#include "high_frequency_injection.h"
#include <math.h>

static const float sine_table[257] = {
    0.000000000e+00f, 2.454122852e-02f, 4.906767433e-02f, 7.356456360e-02f, 9.801714033e-02f, 1.224106752e-01f, 1.467304745e-01f, 1.709618888e-01f,
    1.950903220e-01f, 2.191012402e-01f, 2.429801799e-01f, 2.667127575e-01f, 2.902846773e-01f, 3.136817404e-01f, 3.368898534e-01f, 3.598950365e-01f,
    3.826834324e-01f, 4.052413140e-01f, 4.275550934e-01f, 4.496113297e-01f, 4.713967368e-01f, 4.928981922e-01f, 5.141027442e-01f, 5.349976199e-01f,
    5.555702330e-01f, 5.758081914e-01f, 5.956993045e-01f, 6.152315906e-01f, 6.343932842e-01f, 6.531728430e-01f, 6.715589548e-01f, 6.895405447e-01f,
    7.071067812e-01f, 7.242470830e-01f, 7.409511254e-01f, 7.572088465e-01f, 7.730104534e-01f, 7.883464276e-01f, 8.032075315e-01f, 8.175848132e-01f,
    8.314696123e-01f, 8.448535652e-01f, 8.577286100e-01f, 8.700869911e-01f, 8.819212643e-01f, 8.932243012e-01f, 9.039892931e-01f, 9.142097557e-01f,
    9.238795325e-01f, 9.329927988e-01f, 9.415440652e-01f, 9.495281806e-01f, 9.569403357e-01f, 9.637760658e-01f, 9.700312532e-01f, 9.757021300e-01f,
    9.807852804e-01f, 9.852776424e-01f, 9.891765100e-01f, 9.924795346e-01f, 9.951847267e-01f, 9.972904567e-01f, 9.987954562e-01f, 9.996988187e-01f,
    1.000000000e+00f, 9.996988187e-01f, 9.987954562e-01f, 9.972904567e-01f, 9.951847267e-01f, 9.924795346e-01f, 9.891765100e-01f, 9.852776424e-01f,
    9.807852804e-01f, 9.757021300e-01f, 9.700312532e-01f, 9.637760658e-01f, 9.569403357e-01f, 9.495281806e-01f, 9.415440652e-01f, 9.329927988e-01f,
    9.238795325e-01f, 9.142097557e-01f, 9.039892931e-01f, 8.932243012e-01f, 8.819212643e-01f, 8.700869911e-01f, 8.577286100e-01f, 8.448535652e-01f,
    8.314696123e-01f, 8.175848132e-01f, 8.032075315e-01f, 7.883464276e-01f, 7.730104534e-01f, 7.572088465e-01f, 7.409511254e-01f, 7.242470830e-01f,
    7.071067812e-01f, 6.895405447e-01f, 6.715589548e-01f, 6.531728430e-01f, 6.343932842e-01f, 6.152315906e-01f, 5.956993045e-01f, 5.758081914e-01f,
    5.555702330e-01f, 5.349976199e-01f, 5.141027442e-01f, 4.928981922e-01f, 4.713967368e-01f, 4.496113297e-01f, 4.275550934e-01f, 4.052413140e-01f,
    3.826834324e-01f, 3.598950365e-01f, 3.368898534e-01f, 3.136817404e-01f, 2.902846773e-01f, 2.667127575e-01f, 2.429801799e-01f, 2.191012402e-01f,
    1.950903220e-01f, 1.709618888e-01f, 1.467304745e-01f, 1.224106752e-01f, 9.801714033e-02f, 7.356456360e-02f, 4.906767433e-02f, 2.454122852e-02f,
    1.224646799e-16f, -2.454122852e-02f, -4.906767433e-02f, -7.356456360e-02f, -9.801714033e-02f, -1.224106752e-01f, -1.467304745e-01f, -1.709618888e-01f,
    -1.950903220e-01f, -2.191012402e-01f, -2.429801799e-01f, -2.667127575e-01f, -2.902846773e-01f, -3.136817404e-01f, -3.368898534e-01f, -3.598950365e-01f,
    -3.826834324e-01f, -4.052413140e-01f, -4.275550934e-01f, -4.496113297e-01f, -4.713967368e-01f, -4.928981922e-01f, -5.141027442e-01f, -5.349976199e-01f,
    -5.555702330e-01f, -5.758081914e-01f, -5.956993045e-01f, -6.152315906e-01f, -6.343932842e-01f, -6.531728430e-01f, -6.715589548e-01f, -6.895405447e-01f,
    -7.071067812e-01f, -7.242470830e-01f, -7.409511254e-01f, -7.572088465e-01f, -7.730104534e-01f, -7.883464276e-01f, -8.032075315e-01f, -8.175848132e-01f,
    -8.314696123e-01f, -8.448535652e-01f, -8.577286100e-01f, -8.700869911e-01f, -8.819212643e-01f, -8.932243012e-01f, -9.039892931e-01f, -9.142097557e-01f,
    -9.238795325e-01f, -9.329927988e-01f, -9.415440652e-01f, -9.495281806e-01f, -9.569403357e-01f, -9.637760658e-01f, -9.700312532e-01f, -9.757021300e-01f,
    -9.807852804e-01f, -9.852776424e-01f, -9.891765100e-01f, -9.924795346e-01f, -9.951847267e-01f, -9.972904567e-01f, -9.987954562e-01f, -9.996988187e-01f,
    -1.000000000e+00f, -9.996988187e-01f, -9.987954562e-01f, -9.972904567e-01f, -9.951847267e-01f, -9.924795346e-01f, -9.891765100e-01f, -9.852776424e-01f,
    -9.807852804e-01f, -9.757021300e-01f, -9.700312532e-01f, -9.637760658e-01f, -9.569403357e-01f, -9.495281806e-01f, -9.415440652e-01f, -9.329927988e-01f,
    -9.238795325e-01f, -9.142097557e-01f, -9.039892931e-01f, -8.932243012e-01f, -8.819212643e-01f, -8.700869911e-01f, -8.577286100e-01f, -8.448535652e-01f,
    -8.314696123e-01f, -8.175848132e-01f, -8.032075315e-01f, -7.883464276e-01f, -7.730104534e-01f, -7.572088465e-01f, -7.409511254e-01f, -7.242470830e-01f,
    -7.071067812e-01f, -6.895405447e-01f, -6.715589548e-01f, -6.531728430e-01f, -6.343932842e-01f, -6.152315906e-01f, -5.956993045e-01f, -5.758081914e-01f,
    -5.555702330e-01f, -5.349976199e-01f, -5.141027442e-01f, -4.928981922e-01f, -4.713967368e-01f, -4.496113297e-01f, -4.275550934e-01f, -4.052413140e-01f,
    -3.826834324e-01f, -3.598950365e-01f, -3.368898534e-01f, -3.136817404e-01f, -2.902846773e-01f, -2.667127575e-01f, -2.429801799e-01f, -2.191012402e-01f,
    -1.950903220e-01f, -1.709618888e-01f, -1.467304745e-01f, -1.224106752e-01f, -9.801714033e-02f, -7.356456360e-02f, -4.906767433e-02f, -2.454122852e-02f,
    -2.449293598e-16f
};

static float oscillator(uint32_t phase, const SoundOscillatorReference *reference) {
    const uint32_t index = phase >> 24;
    const float fraction = (float)(phase & 0xffffffu) * (1.0f / 16777216.0f);
    const float sine = sine_table[index] + fraction * (sine_table[index + 1] - sine_table[index]);
    if (reference->third == 0 && reference->fifth == 0)
        return sine;
    const float square = sine * sine;
    return sine + reference->third * sine * (3 - 4 * square) +
        reference->fifth * sine * (5 - 20 * square + 16 * square * square);
}

float high_frequency_injection_step(HighFrequencyInjection *state,
                                    const SoundFrame *frame,
                                    uint32_t now_us, float current_limit_a) {
    if (!state || !frame || !isfinite(current_limit_a) || current_limit_a <= 0 ||
        !frame->duration_us) {
        if (state) *state = (HighFrequencyInjection){0};
        return 0;
    }
    const bool expired = now_us - frame->received_us >= frame->duration_us;
    if (state->sequence != frame->sequence || expired != state->expired) {
        if (!frame->ramp_samples || frame->ramp_samples > 10000u ||
            !isfinite(frame->ramp_step) || frame->ramp_step <= 0 || frame->ramp_step > 1 ||
            frame->duration_us > 30000u || frame->injection > 3u) {
            *state = (HighFrequencyInjection){0};
            return 0;
        }
        for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i) {
            const SoundOscillatorReference *voice = &frame->voices[i];
            if (i < SOUND_VOICE_COUNT && voice->note_id != state->note_id[i]) {
                state->phase[i + SOUND_VOICE_COUNT] = state->phase[i];
                state->note_id[i] = voice->note_id;
            }
            if ((state->injection ^ frame->injection) & 1u)
                state->amplitude[i] = 0;
            const float target = expired ? 0 : voice->amplitude_a;
            state->amplitude_step[i] = (target - state->amplitude[i]) * frame->ramp_step;
        }
        state->sequence = frame->sequence;
        state->injection = frame->injection;
        state->expired = expired;
        state->remaining_samples = frame->ramp_samples;
    }
    float peak = 0, output = 0;
    for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i) {
        const SoundOscillatorReference *voice = &frame->voices[i];
        if (state->remaining_samples)
            state->amplitude[i] = fmaxf(0, state->amplitude[i] + state->amplitude_step[i]);
        state->phase[i] += voice->phase_step;
        const float amplitude = state->amplitude[i];
        if (amplitude <= 0) continue;
        peak += amplitude * (1 + voice->third + voice->fifth);
        output += amplitude * oscillator(state->phase[i], voice);
    }
    if (state->remaining_samples) {
        --state->remaining_samples;
        if (!state->remaining_samples) {
            for (unsigned i = 0; i < SOUND_VOICE_COUNT * 2u; ++i)
                state->amplitude[i] = expired ? 0 : frame->voices[i].amplitude_a;
        }
    }
    if (!isfinite(peak) || !isfinite(output)) {
        *state = (HighFrequencyInjection){0};
        return 0;
    }
    const float gain = peak > current_limit_a ? current_limit_a / peak : 1;
    state->gain = gain < state->gain ? gain : fminf(gain, state->gain + frame->ramp_step * 0.2f);
    state->output_amplitude_a = peak * state->gain;
    return output * state->gain;
}
