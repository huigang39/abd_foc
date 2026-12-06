#include "position_tracker.h"
#include <math.h>

void position_tracker_update(PositionTracker *state, float phase_rad, bool valid) {
    const float tau = 6.28318530717958647692f;
    state->valid = valid && isfinite(phase_rad);
    if (!state->valid)
        return;
    float phase = phase_rad;
    if (phase < 0 || phase >= tau)
        phase = fmodf(phase, tau);
    if (phase < 0)
        phase += tau;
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

float position_tracker_radians(const PositionTracker *state, float direction) {
    return (float)position_tracker_precise_radians(state, direction);
}

double position_tracker_precise_radians(const PositionTracker *state, float direction) {
    const double tau = 6.28318530717958647692;
    if (!state->initialized)
        return 0;
    const double radians = (double)state->turns * tau + state->phase_rad;
    return direction < 0 ? -radians : radians;
}

double position_tracker_origin_offset(double measured_rad, double absolute_rad, double zero_rad) {
    const double pi = 3.14159265358979323846;
    const double tau = 6.28318530717958647692;
    double initial = remainder(absolute_rad + zero_rad, tau);
    if (initial >= pi)
        initial -= tau;
    return initial - measured_rad - zero_rad;
}
