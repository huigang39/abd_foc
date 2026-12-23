#include "torque_motion.h"
#include "drive.h"
#include <math.h>

#define TAU 6.28318530717958647692f

static float encoder_velocity(
    float angle, float previous, float direction, float velocity, float alpha, float dt) {
    float delta = angle - previous;
    if (fabsf(delta) > 0.5f * TAU)
        delta = remainderf(delta, TAU);
    return velocity + alpha * (delta * direction / dt - velocity);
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
    if (sensorless) {
        state->motor_velocity = drive->sample.sensorless.velocity_rad_s / drive->config.pole_pairs;
        state->output_velocity = state->motor_velocity / drive->config.ratio;
    } else {
        const float k = TAU * config->velocity_cutoff_hz * dt;
        const float alpha = k / (1 + k);
        state->motor_velocity = motion.motor_ready ? encoder_velocity(frame->motor_angle_rad,
                                                                      state->previous_motor,
                                                                      drive->encoder_direction,
                                                                      state->motor_velocity,
                                                                      alpha,
                                                                      dt)
                                                   : 0;
        if (motion.output_ready) {
            float output_alpha = alpha;
            if (config->output_velocity_cutoff_hz > 0 &&
                config->output_velocity_cutoff_hz != config->velocity_cutoff_hz) {
                const float output_k = TAU * config->output_velocity_cutoff_hz * dt;
                output_alpha = output_k / (1 + output_k);
            }
            state->output_velocity = encoder_velocity(frame->output_angle_rad,
                                                      state->previous_output,
                                                      drive->output_encoder_direction,
                                                      state->output_velocity,
                                                      output_alpha,
                                                      dt);
        } else {
            state->output_velocity = 0;
        }
    }
    state->previous_motor = frame->motor_angle_rad;
    state->previous_output = frame->output_angle_rad;
    state->angles_ready = motor_valid;
    state->output_ready = output_valid;
    motion.motor_at_output_rad_s = state->motor_velocity / drive->config.ratio;
    return motion;
}
