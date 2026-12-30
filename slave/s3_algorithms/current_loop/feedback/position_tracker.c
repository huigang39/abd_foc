#include "position_tracker.h"
#include "angle_math.h"
#include <math.h>

FAST_FUNC void position_tracker_update(PositionTracker *state, float phase_rad, bool valid) {
    state->valid = valid && isfinite(phase_rad);
    if (!state->valid)
        return;
    float phase = phase_rad;
    if (phase < 0.0f) {
        phase =
            phase >= -MATH_TAU ? phase + MATH_TAU : phase - floorf(phase * MATH_INV_TAU) * MATH_TAU;
        if (phase < 0.0f)
            phase += MATH_TAU;
        if (phase >= MATH_TAU)
            phase -= MATH_TAU;
    } else if (phase >= MATH_TAU) {
        phase = phase < 2.0f * MATH_TAU ? phase - MATH_TAU
                                        : phase - floorf(phase * MATH_INV_TAU) * MATH_TAU;
        if (phase < 0.0f)
            phase += MATH_TAU;
        if (phase >= MATH_TAU)
            phase -= MATH_TAU;
    }
    if (state->initialized) {
        const float delta = phase - state->phase_rad;
        if (delta > MATH_PI && state->turns > INT64_MIN)
            state->turns--;
        else if (delta < -MATH_PI && state->turns < INT64_MAX)
            state->turns++;
    }
    state->phase_rad = phase;
    state->initialized = true;
}

FAST_FUNC double position_tracker_radians(const PositionTracker *state, float direction) {
    if (!state->initialized)
        return 0;
    const double radians = (double)state->turns * MATH_TAU_F64 + state->phase_rad;
    return direction < 0 ? -radians : radians;
}
