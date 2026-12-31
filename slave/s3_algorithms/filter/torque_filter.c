#include "torque_filter.h"
#include "angle_math.h"
#include <math.h>
#include <string.h>

static float notch(TorqueNotchState *state, float input, float omega, float inv_two_q) {
    static const float min_omega = 0.001f * MATH_TAU;
    static const float max_omega = 0.45f * MATH_TAU;
    if (!state->ready || omega < min_omega || omega >= max_omega || !isfinite(inv_two_q) ||
        inv_two_q <= 0.0f) {
        *state =
            (TorqueNotchState){.x1 = input, .x2 = input, .y1 = input, .y2 = input, .ready = true};
        return input;
    }
    float sine, cosine;
    angle_sincos(omega, &sine, &cosine);
    const float alpha = sine * inv_two_q;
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

#define TORQUE_FILTER_OMEGA_CUTOFF_HZ 20.0f

bool torque_filter_step(const TorqueFilterConfig *config,
                        TorqueFilterState *state,
                        float value,
                        float motor_velocity_rad_s,
                        float dt,
                        float *output) {
    if (!config || !state || !output || !isfinite(value) || !isfinite(motor_velocity_rad_s) ||
        !isfinite(dt) || dt <= 0)
        return false;
    const float abs_velocity = fabsf(motor_velocity_rad_s);
    if (!state->ready) {
        state->low_pass = value;
        state->omega_rad_s = abs_velocity;
        state->ready = true;
    } else {
        if (config->cutoff_hz <= 0) {
            state->low_pass = value;
        } else {
            const float k = MATH_TAU * config->cutoff_hz * dt;
            state->low_pass += k / (1.0f + k) * (value - state->low_pass);
        }
        const float kw = MATH_TAU * TORQUE_FILTER_OMEGA_CUTOFF_HZ * dt;
        state->omega_rad_s += kw / (1.0f + kw) * (abs_velocity - state->omega_rad_s);
    }
    value = state->low_pass;
    const float base_omega = state->omega_rad_s * dt;
    const float inv_two_q = (isfinite(config->tracking_q) && config->tracking_q > 0.0f)
                                ? (0.5f / config->tracking_q)
                                : 0.0f;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        if (config->motor_orders[i] > 0)
            value =
                notch(&state->tracking[i], value, base_omega * config->motor_orders[i], inv_two_q);
    *output = value;
    return isfinite(value);
}
