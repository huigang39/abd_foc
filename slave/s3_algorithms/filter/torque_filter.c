#include "torque_filter.h"
#include "angle_math.h"
#include <math.h>
#include <string.h>
#define TAU 6.28318530717958647692f

static float notch(TorqueNotchState *state, float input, float omega, float q) {
    static const float min_omega = 0.001f * TAU;
    static const float max_omega = 0.45f * TAU;
    if (!state->ready || omega < min_omega || omega >= max_omega || !isfinite(q) || q <= 0.0f) {
        *state =
            (TorqueNotchState){.x1 = input, .x2 = input, .y1 = input, .y2 = input, .ready = true};
        return input;
    }
    float sine, cosine;
    angle_sincos(omega, &sine, &cosine);
    const float alpha = sine / (2.0f * q);
    const float b0 = 1.0f / (1.0f + alpha), b1 = -2.0f * cosine * b0;
    const float a2 = (1.0f - alpha) * b0;
    const float output =
        b0 * input + b1 * state->x1 + b0 * state->x2 - b1 * state->y1 - a2 * state->y2;
    state->x2 = state->x1;
    state->x1 = input;
    state->y2 = state->y1;
    state->y1 = output;
    return output;
}

bool torque_filter_step(const TorqueFilterConfig *config,
                        TorqueFilterState *state,
                        float value,
                        float motor_velocity_rad_s,
                        float dt,
                        float *output) {
    if (!config || !state || !output || !isfinite(value) || !isfinite(motor_velocity_rad_s) ||
        !isfinite(dt) || dt <= 0)
        return false;
    if (!state->ready || config->cutoff_hz <= 0) {
        state->low_pass = value;
        state->ready = true;
    } else {
        const float k = TAU * config->cutoff_hz * dt;
        state->low_pass += k / (1.0f + k) * (value - state->low_pass);
    }
    value = state->low_pass;
    const float base_omega = fabsf(motor_velocity_rad_s) * dt;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        if (config->motor_orders[i] > 0)
            value = notch(&state->tracking[i],
                          value,
                          base_omega * config->motor_orders[i],
                          config->tracking_q);
    *output = value;
    return isfinite(value);
}
