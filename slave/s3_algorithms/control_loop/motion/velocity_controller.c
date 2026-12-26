#include "velocity_controller.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

static bool valid_config(const VelocityControllerConfig *config) {
    return config != NULL && isfinite(config->kp) && config->kp >= 0.0f && isfinite(config->ki) &&
           config->ki >= 0.0f && isfinite(config->kd) && config->kd >= 0.0f &&
           isfinite(config->output_limit) && config->output_limit > 0.0f &&
           isfinite(config->velocity_limit_rad_s) && config->velocity_limit_rad_s > 0.0f;
}

static float clamp(float value, float limit) {
    return value > limit ? limit : value < -limit ? -limit : value;
}

void velocity_controller_reset(VelocityControllerState *state) {
    if (state == NULL)
        return;
    state->integral = 0.0f;
    state->integral_comp = 0.0f;
    state->previous_measurement_rad_s = 0.0f;
    state->measurement_ready = false;
    state->have_gains = false;
    state->position_ready = false;
    state->previous_position_rad = 0;
}

bool velocity_controller_init(const VelocityControllerConfig *config,
                              VelocityControllerState *state) {
    if (state == NULL)
        return false;
    memset(state, 0, sizeof(*state));
    if (!valid_config(config))
        return false;
    state->initialized = true;
    return true;
}

static bool step(const VelocityControllerConfig *config,
                 VelocityControllerState *state,
                 float reference_rad_s,
                 float measured_rad_s,
                 double measured_position_rad,
                 bool position_feedback,
                 float dt_s,
                 bool valid,
                 float *effort) {
    if (effort != NULL)
        *effort = 0.0f;
    if (state == NULL)
        return false;
    if (effort == NULL || !state->initialized || !valid || !valid_config(config) ||
        !isfinite(reference_rad_s) || !isfinite(measured_rad_s) || !isfinite(dt_s) ||
        dt_s <= 0.0f || (position_feedback && !isfinite(measured_position_rad))) {
        velocity_controller_reset(state);
        return false;
    }

    const float clamped_ref = clamp(reference_rad_s, config->velocity_limit_rad_s);
    const float error = clamped_ref - measured_rad_s;
    const float proportional = config->kp * error;
    float derivative = 0.0f;
    if (state->measurement_ready && config->kd > 0.0f) {
        derivative = -config->kd * ((measured_rad_s - state->previous_measurement_rad_s) / dt_s);
    }
    const float delta_pos =
        position_feedback && state->position_ready
            ? clamped_ref * dt_s - (float)(measured_position_rad - state->previous_position_rad)
            : error * dt_s;
    const float increment = config->ki * delta_pos;
    if (state->have_gains) {
        const float slope = state->measurement_ready
                                ? (measured_rad_s - state->previous_measurement_rad_s) / dt_s
                                : 0.0f;
        const float gain_adj =
            (state->previous_kp - config->kp) * error - (state->previous_kd - config->kd) * slope;
        const float y = gain_adj - state->integral_comp;
        const volatile float t = state->integral + y;
        const float next = t;
        const volatile float diff = next - state->integral;
        state->integral_comp = diff - y;
        state->integral = next;
    }
    state->previous_kp = config->kp;
    state->previous_kd = config->kd;
    state->have_gains = true;
    const float previous_integral =
        fmaxf(-config->output_limit, fminf(config->output_limit, state->integral));
    const float previous_comp =
        (previous_integral == state->integral) ? state->integral_comp : 0.0f;
    const float inc_y = increment - previous_comp;
    const volatile float acc_t = previous_integral + inc_y;
    const float accumulated = acc_t;
    const volatile float acc_diff = accumulated - previous_integral;
    const float candidate_comp = acc_diff - inc_y;
    const float candidate_integral =
        fmaxf(-config->output_limit, fminf(config->output_limit, accumulated));
    const float candidate_output = proportional + derivative + candidate_integral;
    if (!isfinite(error) || !isfinite(proportional) || !isfinite(derivative) ||
        !isfinite(increment) || !isfinite(accumulated) || !isfinite(candidate_output)) {
        velocity_controller_reset(state);
        return false;
    }

    const bool pushes_high = candidate_output > config->output_limit && increment > 0.0f;
    const bool pushes_low = candidate_output < -config->output_limit && increment < 0.0f;
    const float integral = pushes_high || pushes_low ? previous_integral : candidate_integral;
    const float next_comp = pushes_high || pushes_low
                                ? previous_comp
                                : (candidate_integral == accumulated ? candidate_comp : 0.0f);
    const float command = proportional + derivative + integral;
    if (!isfinite(command)) {
        velocity_controller_reset(state);
        return false;
    }

    state->integral = integral;
    state->integral_comp = next_comp;
    state->previous_measurement_rad_s = measured_rad_s;
    state->measurement_ready = true;
    state->previous_position_rad = measured_position_rad;
    state->position_ready = position_feedback;
    *effort = clamp(command, config->output_limit);
    return true;
}

bool velocity_controller_step(const VelocityControllerConfig *config,
                              VelocityControllerState *state,
                              float reference_rad_s,
                              float measured_rad_s,
                              float dt_s,
                              bool valid,
                              float *effort) {
    return step(config, state, reference_rad_s, measured_rad_s, 0, false, dt_s, valid, effort);
}

bool velocity_controller_step_position(const VelocityControllerConfig *config,
                                       VelocityControllerState *state,
                                       float reference_rad_s,
                                       float measured_rad_s,
                                       double measured_position_rad,
                                       float dt_s,
                                       bool valid,
                                       float *effort) {
    return step(config,
                state,
                reference_rad_s,
                measured_rad_s,
                measured_position_rad,
                true,
                dt_s,
                valid,
                effort);
}
