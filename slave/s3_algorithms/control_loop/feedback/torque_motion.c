#include "torque_motion.h"
#include "angle_math.h"
#include "drive.h"
#include <math.h>

#define TORQUE_MOTION_INTERNAL_CUTOFF_HZ 100.0f

static float encoder_velocity(
    float angle, float previous, float direction, float velocity, float alpha, float inv_dt) {
    const float delta = angle_wrap_signed(angle - previous);
    return velocity + alpha * (delta * direction * inv_dt - velocity);
}

TorqueMotion torque_motion_track(DriveState *drive, float dt) {
    TorqueControlState *state = &drive->torque;
    const TorqueControlConfig *config = &drive->config.torque;
    const DriveFrame *frame = &drive->sample.frame;
    const bool sensorless = drive->command.sensorless;
    const bool estimated_valid = drive->sample.sensorless.valid;
    const bool motor_valid =
        sensorless ? estimated_valid : frame->motor_valid && isfinite(frame->motor_angle_rad);
    const bool output_valid = sensorless
                                  ? estimated_valid
                                  : frame->output_valid && isfinite(frame->output_angle_rad) &&
                                        drive->output_direction_ready;
    TorqueMotion motion = {.motor_ready = motor_valid && state->angles_ready &&
                                          (sensorless || isfinite(state->previous_motor)),
                           .output_ready = output_valid && state->output_ready &&
                                           (sensorless || isfinite(state->previous_output))};
    const float inv_ratio = (isfinite(drive->config.ratio) && drive->config.ratio > 0.0f)
                                ? (1.0f / drive->config.ratio)
                                : 0.0f;
    if (sensorless) {
        const float poles = drive->config.pole_pairs;
        state->motor_velocity = (estimated_valid && isfinite(poles) && poles > 0.0f &&
                                 isfinite(drive->sample.sensorless.velocity_rad_s))
                                    ? (drive->sample.sensorless.velocity_rad_s / poles)
                                    : 0.0f;
        state->output_velocity = state->motor_velocity * inv_ratio;
        state->kv_motor_velocity = state->motor_velocity;
        state->kv_output_velocity = state->output_velocity;
    } else {
        const float inv_dt = 1.0f / dt;
        const float k_base = MATH_TAU * TORQUE_MOTION_INTERNAL_CUTOFF_HZ * dt;
        const float alpha_base = k_base / (1.0f + k_base);
        if (state->observer_motor_valid && isfinite(state->observer_motor_velocity)) {
            state->motor_velocity = state->observer_motor_velocity;
        } else {
            state->motor_velocity = motion.motor_ready ? encoder_velocity(frame->motor_angle_rad,
                                                                          state->previous_motor,
                                                                          drive->encoder_direction,
                                                                          state->motor_velocity,
                                                                          alpha_base,
                                                                          inv_dt)
                                                       : 0.0f;
        }
        const float kv_hz = config->velocity_cutoff_hz > 0.0f ? config->velocity_cutoff_hz
                                                              : TORQUE_MOTION_INTERNAL_CUTOFF_HZ;
        const float kv_k = MATH_TAU * kv_hz * dt;
        const float kv_alpha = kv_k / (1.0f + kv_k);
        state->kv_motor_velocity = motion.motor_ready ? encoder_velocity(frame->motor_angle_rad,
                                                                         state->previous_motor,
                                                                         drive->encoder_direction,
                                                                         state->kv_motor_velocity,
                                                                         kv_alpha,
                                                                         inv_dt)
                                                      : 0.0f;
        if (motion.output_ready) {
            if (state->observer_output_valid && isfinite(state->observer_output_velocity)) {
                state->output_velocity = state->observer_output_velocity;
            } else {
                state->output_velocity = encoder_velocity(frame->output_angle_rad,
                                                          state->previous_output,
                                                          drive->output_encoder_direction,
                                                          state->output_velocity,
                                                          alpha_base,
                                                          inv_dt);
            }
            float kv_out_alpha = kv_alpha;
            if (config->output_velocity_cutoff_hz > 0.0f &&
                config->output_velocity_cutoff_hz != kv_hz) {
                const float out_k = MATH_TAU * config->output_velocity_cutoff_hz * dt;
                kv_out_alpha = out_k / (1.0f + out_k);
            }
            state->kv_output_velocity = encoder_velocity(frame->output_angle_rad,
                                                         state->previous_output,
                                                         drive->output_encoder_direction,
                                                         state->kv_output_velocity,
                                                         kv_out_alpha,
                                                         inv_dt);
        } else {
            state->output_velocity = 0.0f;
            state->kv_output_velocity = 0.0f;
        }
    }
    state->previous_motor = frame->motor_angle_rad;
    state->previous_output = frame->output_angle_rad;
    state->angles_ready = motor_valid;
    state->output_ready = output_valid;
    motion.motor_at_output_rad_s = state->motor_velocity * inv_ratio;
    return motion;
}
