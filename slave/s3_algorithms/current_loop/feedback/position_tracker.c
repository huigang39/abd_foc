#include "position_tracker.h"
#include "angle_math.h"
#include <math.h>

FAST_FUNC void position_tracker_update(PositionTracker *state, float phase_rad, bool valid) {
    static const float tau = 6.28318530717958647692f;
    static const float inv_tau = 1.0f / 6.28318530717958647692f;
    state->valid = valid && isfinite(phase_rad);
    if (!state->valid)
        return;
    float phase = phase_rad;
    if (phase < 0.0f) {
        phase = phase >= -tau ? phase + tau : phase - floorf(phase * inv_tau) * tau;
        if (phase < 0.0f)
            phase += tau;
        if (phase >= tau)
            phase -= tau;
    } else if (phase >= tau) {
        phase = phase < 2.0f * tau ? phase - tau : phase - floorf(phase * inv_tau) * tau;
        if (phase < 0.0f)
            phase += tau;
        if (phase >= tau)
            phase -= tau;
    }
    if (state->initialized) {
        const float delta = phase - state->phase_rad;
        if (delta > 0.5f * tau && state->turns > INT64_MIN)
            state->turns--;
        else if (delta < -0.5f * tau && state->turns < INT64_MAX)
            state->turns++;
    }
    state->phase_rad = phase;
    state->initialized = true;
}

FAST_FUNC double position_tracker_radians(const PositionTracker *state, float direction) {
    const double tau = 6.28318530717958647692;
    if (!state->initialized)
        return 0;
    const double radians = (double)state->turns * tau + state->phase_rad;
    return direction < 0 ? -radians : radians;
}
