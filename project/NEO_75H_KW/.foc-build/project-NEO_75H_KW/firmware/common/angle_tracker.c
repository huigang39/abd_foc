#include "angle_tracker.h"

#include "math_util.h"

#include <math.h>
#include <stddef.h>

bool angle_tracker_init(AngleTrackerState *state, float speed_filter_hz, float fs) {
    if (state == NULL) return false;
    *state = (AngleTrackerState){0};
    if (!isfinite(speed_filter_hz) || speed_filter_hz < 0.0f || !isfinite(fs) || fs <= 0.0f) return false;
    lpf_coeffs(speed_filter_hz, fs, &state->lpf_alpha, &state->lpf_beta);
    return true;
}

void angle_tracker_reset(AngleTrackerState *state) {
    if (state == NULL) return;
    state->theta = 0.0f;
    state->omega = 0.0f;
    state->prev_theta = 0.0f;
    state->ready = false;
}

void angle_tracker_step(AngleTrackerState *state, float theta_raw, float dt_s) {
    if (state == NULL) return;
    if (!state->ready) {
        if (!isfinite(theta_raw)) return;
        state->theta = wrap_tau(theta_raw);
        state->prev_theta = state->theta;
        state->omega = 0.0f;
        state->ready = true;
        return;
    }
    if (!isfinite(theta_raw) || !isfinite(dt_s) || dt_s <= 0.0f) return;
    const float theta = wrap_tau(theta_raw);
    const float raw_omega = wrap_pi(theta - state->prev_theta) / dt_s;
    state->omega = state->lpf_alpha * raw_omega + state->lpf_beta * state->omega;
    state->theta = theta;
    state->prev_theta = theta;
}
