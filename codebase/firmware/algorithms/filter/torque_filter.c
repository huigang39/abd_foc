#include "torque_filter.h"
#include <math.h>
#include <string.h>
#define TAU 6.28318530717958647692f

static float notch(TorqueNotchState *state, float input, float hz, float q, float dt) {

    if (!state->ready || hz * dt < 0.001f || hz * dt >= 0.45f) {
        *state =
            (TorqueNotchState){.x1 = input, .x2 = input, .y1 = input, .y2 = input, .ready = true};
        return input;
    }
    const float omega = TAU * hz * dt;
    const float alpha = sinf(omega) / (2.0f * q);
    const float b0 = 1.0f / (1.0f + alpha), b1 = -2.0f * cosf(omega) * b0;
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
                        float motor_speed_rad_s,
                        float dt,
                        float *output) {
    if (!isfinite(value) || !isfinite(motor_speed_rad_s) || !isfinite(dt) || dt <= 0)
        return false;
    if (!state->ready || config->cutoff_hz <= 0) {
        state->low_pass = value;
        state->ready = true;
    } else {
        const float k = TAU * config->cutoff_hz * dt;
        state->low_pass += k / (1.0f + k) * (value - state->low_pass);
    }
    value = state->low_pass;
    for (unsigned i = 0; i < TORQUE_FILTER_NOTCHES; ++i)
        if (config->motor_orders[i] > 0)
            value = notch(&state->tracking[i],
                          value,
                          fabsf(motor_speed_rad_s) / TAU * config->motor_orders[i],
                          config->tracking_q,
                          dt);
    *output = value;
    return isfinite(value);
}
