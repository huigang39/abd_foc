#ifndef LOW_PASS_H
#define LOW_PASS_H

#include "math_constants.h"
#include <math.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float value;
    uint32_t updated_us;
    bool initialized;
} LowPassState;

static inline float
low_pass_step(LowPassState *state, float input, bool valid, uint32_t now_us, float cutoff_hz) {
    if (!valid || !isfinite(input)) {
        state->initialized = false;
        return 0.0f;
    }
    const uint32_t elapsed_us = now_us - state->updated_us;
    if (!state->initialized || !positive_f32(cutoff_hz))
        state->value = input;
    else if (elapsed_us) {
        const float k = (MATH_TAU * 1.0e-6f) * cutoff_hz * (float)elapsed_us;
        state->value += k / (1.0f + k) * (input - state->value);
    }
    state->updated_us = now_us;
    state->initialized = true;
    return state->value;
}

#endif
