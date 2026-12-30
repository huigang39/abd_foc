#include "detection_limits.h"
#include "sensorless_calibration.h"
#include "drive.h"
#include "math_constants.h"
#include <math.h>

static bool failed(DriveState *state, uint32_t error) {
    state->calibration_error = error;
    state->encoder_calibration_ready = false;
    return false;
}

bool sensorless_calibration_step(DriveState *state, uint32_t elapsed_us) {
    const DriveConfig *config = &state->config;
    const RotorObserverFeedback feedback =
        current_loop_observer_feedback(&state->sample, config->encoder_calibration_observer);
    const RotorObserverFeedback *observed = &feedback;
    const uint32_t valid_time_us = config->encoder_calibration_observer == ROTOR_OBSERVER_FLUX
                                       ? config->flux_observer.valid_time_us
                                       : config->sliding_mode_observer.valid_time_us;
    if (!config->encoder_calibration_observer || !elapsed_us || elapsed_us > 100000u)
        return failed(state, CAL_REASON_ENCODER_UNAVAILABLE);
    state->encoder_calibration_ready = false;
    const float hold_s = fmaxf(0.05f, config->calibration.hold_s);
    const float timeout_s = config->calibration.ramp_s + 2 * hold_s +
                            fmaxf(ENCODER_LOCK_S, (float)valid_time_us * 2e-6f);
    if (!state->encoder_calibration_requested && state->calibration_time_s > timeout_s)
        return failed(state, SENSORLESS_LOCK_TIMEOUT);
    if (state->calibration_time_s < config->calibration.ramp_s)
        return true;
    const float scale = config->pole_pairs * config->ratio;
    const float target = config->encoder_calibration_velocity_rad_s;
    const float measured = observed->velocity_rad_s / scale;
    const bool settled = observed->valid && isfinite(measured) &&
                         fabsf(target - measured) <= target * ENCODER_LOCK_RATIO;
    const float phase = remainderf(state->sample.forced_angle_rad - observed->angle_rad, MATH_TAU);
    VelocityControllerConfig velocity = config->velocity;
    float minimum, maximum;
    if (!actuator_effort_limits(
            &config->torque_calibration, config->encoder_calibration_current_a, &minimum, &maximum))
        return failed(state, CAL_REASON_ENCODER_UNAVAILABLE);
    velocity.output_limit = fminf(velocity.output_limit, fminf(-minimum, maximum));
    if (!state->observer_handoff_started) {
        if (!settled || !isfinite(phase) || fabsf(phase) >= ENCODER_LOCK_RAD) {
            state->calibration_observer_elapsed_us = 0;
            return true;
        }
        state->calibration_observer_elapsed_us += elapsed_us;
        if ((float)state->calibration_observer_elapsed_us * 1e-6f < hold_s)
            return true;
        float seed;
        if (!velocity_controller_init(&velocity, &state->calibration_velocity) ||
            !actuator_current_to_effort(&config->torque_calibration,
                                        config->encoder_calibration_current_a * sinf(phase),
                                        &seed))
            return failed(state, CAL_REASON_ENCODER_UNAVAILABLE);
        state->calibration_velocity.integral = seed - velocity.kp * (target - measured);
        state->observer_handoff_started = true;
        state->calibration_observer_elapsed_us = 0;
    }
    if (!observed->valid || !isfinite(measured) || measured <= 0 ||
        measured > ENCODER_OVERVELOCITY_FACTOR * target)
        return failed(state, SENSORLESS_LOCK_LOST);
    const float dt = (float)elapsed_us * 1e-6f;
    float effort;
    if (!velocity_controller_step(
            &velocity, &state->calibration_velocity, target, measured, dt, true, &effort) ||
        !actuator_effort_to_current(&config->torque_calibration,
                                    effort,
                                    config->encoder_calibration_current_a,
                                    &state->calibration_iq_a))
        return failed(state, CAL_REASON_ENCODER_UNAVAILABLE);
    state->calibration_observer_blend = fminf(1, state->calibration_observer_blend + dt / hold_s);
    if (state->calibration_observer_blend < 1 || !settled)
        state->calibration_observer_elapsed_us = 0;
    else if (state->calibration_observer_elapsed_us <= UINT32_MAX - elapsed_us)
        state->calibration_observer_elapsed_us += elapsed_us;
    state->encoder_calibration_ready =
        state->calibration_observer_blend >= 1 &&
        (float)state->calibration_observer_elapsed_us * 1e-6f >= hold_s;
    return true;
}
