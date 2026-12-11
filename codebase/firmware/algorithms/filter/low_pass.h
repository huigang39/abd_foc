#ifndef ABD_ALGORITHMS_FILTER_LOW_PASS_H
#define ABD_ALGORITHMS_FILTER_LOW_PASS_H

#include <stdbool.h>
#include <stdint.h>
#include <math.h>

typedef struct {
    float value;
    uint32_t updated_us;
    bool initialized;
} LowPassState;

static inline float low_pass_step(LowPassState *state, float input, bool valid,
                                  uint32_t now_us, uint32_t time_constant_us) {
    if (!valid || !isfinite(input)) {
        state->initialized = false;
        return 0.0f;
    }
    const uint32_t elapsed_us = now_us - state->updated_us;
    if (!state->initialized || !time_constant_us)
        state->value = input;
    else if (elapsed_us)
        state->value += (float)elapsed_us / ((float)time_constant_us + (float)elapsed_us) *
                        (input - state->value);
    state->updated_us = now_us;
    state->initialized = true;
    return state->value;
}

#endif
