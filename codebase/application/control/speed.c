#include "speed.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

static bool valid_config(const SpeedConfig *config)
{
    return config != NULL &&
        isfinite(config->kp) && config->kp >= 0.0f &&
        isfinite(config->ki) && config->ki >= 0.0f &&
        isfinite(config->kd) && config->kd >= 0.0f &&
        isfinite(config->current_limit_a) && config->current_limit_a > 0.0f &&
        isfinite(config->speed_limit_rad_s) && config->speed_limit_rad_s > 0.0f;
}

static float clamp(float value, float limit)
{
    return value > limit ? limit : value < -limit ? -limit : value;
}

void speed_reset(SpeedState *state)
{
    if (state == NULL) return;
    state->integral_a = 0.0f;
    state->previous_measurement_rad_s = 0.0f;
    state->measurement_ready = false;
    state->have_gains = false;
}

bool speed_init(const SpeedConfig *config, SpeedState *state)
{
    if (state == NULL) return false;
    memset(state, 0, sizeof(*state));
    if (!valid_config(config)) return false;
    state->initialized = true;
    return true;
}

bool speed_step(const SpeedConfig *config, SpeedState *state,
    float reference_rad_s, float measured_rad_s, float dt_s, bool valid, float *iq_a)
{
    if (iq_a != NULL) *iq_a = 0.0f;
    if (state == NULL) return false;
    if (iq_a == NULL || !state->initialized || !valid || !valid_config(config) ||
        !isfinite(reference_rad_s) || !isfinite(measured_rad_s) ||
        !isfinite(dt_s) || dt_s <= 0.0f) {
        speed_reset(state);
        return false;
    }

    const float error = clamp(reference_rad_s, config->speed_limit_rad_s) - measured_rad_s;
    const float proportional = config->kp * error;
    float derivative = 0.0f;
    if (state->measurement_ready && config->kd > 0.0f) {
        derivative = -config->kd * ((measured_rad_s - state->previous_measurement_rad_s) / dt_s);
    }
    const float increment = config->ki * error * dt_s;
    if (state->have_gains) {
        const float slope = state->measurement_ready ?
            (measured_rad_s-state->previous_measurement_rad_s)/dt_s : 0.0f;
        state->integral_a += (state->previous_kp-config->kp)*error
                           - (state->previous_kd-config->kd)*slope;
    }
    state->previous_kp=config->kp; state->previous_kd=config->kd; state->have_gains=true;
    const float previous_integral = clamp(state->integral_a, config->current_limit_a);
    const float accumulated = previous_integral + increment;
    const float candidate_integral = clamp(accumulated, config->current_limit_a);
    const float candidate_output = proportional + derivative + candidate_integral;
    if (!isfinite(error) || !isfinite(proportional) || !isfinite(derivative) ||
        !isfinite(increment) || !isfinite(accumulated) || !isfinite(candidate_output)) {
        speed_reset(state);
        return false;
    }

    const bool pushes_high = candidate_output > config->current_limit_a && error > 0.0f;
    const bool pushes_low = candidate_output < -config->current_limit_a && error < 0.0f;
    const float integral = pushes_high || pushes_low ? previous_integral : candidate_integral;
    const float command = proportional + derivative + integral;
    if (!isfinite(command)) {
        speed_reset(state);
        return false;
    }

    state->integral_a = integral;
    state->previous_measurement_rad_s = measured_rad_s;
    state->measurement_ready = true;
    *iq_a = clamp(command, config->current_limit_a);
    return true;
}
