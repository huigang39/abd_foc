#include "torque_zero_control.h"
#include "fault.h"
#include <math.h>

static uint32_t zero_input_errors(const DriveState *drive, bool motor_ready, bool limits_valid) {
    const DriveOutput *output = &drive->sample.output;
    const bool position_valid = drive->config.torque.zero_output_encoder
                                    ? output->output_position_valid
                                    : output->motor_position_valid;
    return (!drive->config.torque.zero_enabled ? 1u : 0u) | (!drive->command.valid ? 2u : 0u) |
           (drive->calibrating ? 4u : 0u) | (!drive->aligned ? 8u : 0u) |
           (drive->config.angle_source != ANGLE_ENCODER ? 16u : 0u) | (drive->faults ? 32u : 0u) |
           (drive->policy_faults ? 64u : 0u) | (!motor_ready ? 128u : 0u) |
           (!output->offset_ready ? 256u : 0u) |
           ((!drive->sample.frame.load_torque_valid ||
             (drive->torque.feedback_error &
              (TORQUE_FEEDBACK_TIME | TORQUE_FEEDBACK_HARMONIC | TORQUE_FEEDBACK_THERMAL)))
                ? 512u
                : 0u) |
           (!position_valid ? 1024u : 0u) | (!limits_valid ? 2048u : 0u);
}

static bool torque_zero_control_update(DriveState *drive, TorqueMotion motion, bool stationary) {
    TorqueControlState *state = &drive->torque;
    TorqueControlConfig *config = &drive->config.torque;
    const DriveFrame *frame = &drive->sample.frame;
    if ((drive->command.cancel_zero && (state->zero.active || state->zero_requested)) ||
        drive->command.calibrate || drive->command.enable || drive->reset_pending) {
        torque_zero_cancel(&state->zero);
        state->zero_requested = false;
        return false;
    }
    if (!state->zero_requested && !state->zero.active)
        return false;
    const DriveOutput *output = &drive->sample.output;
    const bool output_axis = config->zero_output_encoder;
    const float configured_current_a = config->zero.current_a > 0.0f
                                           ? config->zero.current_a
                                           : drive->config.calibration_current_a;
    const float limit_a = fminf(configured_current_a, drive->config.current.current_limit_a);
    TorqueZeroInput input = {.now_us = frame->now_us,
                             .sequence = frame->load_torque_sequence,
                             .position_rad = output_axis ? drive->sample.output_position_rad
                                                         : drive->sample.motor_position_rad /
                                                               drive->config.ratio,
                             .velocity_rad_s = motion.motor_at_output_rad_s,
                             .measured_nm = frame->raw_load_torque_nm * config->sensor_gain -
                                            state->harmonic_nm - state->thermal_nm,
                             .sensor_gain = config->sensor_gain,
                             .id_a = output->id_a,
                             .iq_a = output->iq_a,
                             .pwm_enabled = output->gate_enabled,
                             .stationary = stationary && (!output_axis || motion.output_ready)};
    const bool limits_valid = actuator_effort_limits(
        &drive->config.torque_calibration, limit_a, &input.minimum_effort, &input.maximum_effort);
    const uint32_t errors = zero_input_errors(drive, motion.motor_ready, limits_valid);
    input.valid = errors == 0;
    if (state->zero_requested)
        state->zero_invalid_flags = 0;
    if (!input.valid) {
        state->zero_encoder_faults = frame->motor_encoder_faults | frame->output_encoder_faults;
        state->zero_invalid_flags = errors;
    }
    TorqueZeroConfig active = config->zero;
#ifdef VELOCITY_CONTROLLER_H
    if (isfinite(drive->config.velocity.kp) && drive->config.velocity.kp > 0.0f &&
        isfinite(drive->config.velocity.ki) && drive->config.velocity.ki >= 0.0f) {
        active.velocity_kp = drive->config.velocity.kp;
        active.velocity_ki = drive->config.velocity.ki;
    }
#endif
    if (state->zero_requested) {
        const uint64_t prepare =
            drive->config.offset_on_enable
                ? (uint64_t)drive->config.offset_samples * drive->config.sample_period_us +
                      2ull * drive->config.task_period_us[TASK_CONTROL]
                : 0;
        state->zero_prepare_us = prepare < 0x80000000ull ? (uint32_t)prepare : 0x7fffffffu;
        torque_zero_begin(&active, &state->zero, &input);
    }
    state->zero_requested = false;
    const uint32_t age = frame->now_us - state->zero.started_us;
    const bool preparing =
        state->zero.active && age < state->zero_prepare_us && age < active.timeout_us;
    if (preparing)
        state->zero.previous_us = frame->now_us;
    if (!preparing && torque_zero_step(&active, &state->zero, &input, &config->zero_nm)) {
        config->residual.model = state->zero.model;
        state->residual = (TorqueResidualState){.direction = -1};
        const TorqueResidualModel model = state->zero.model;
        if (model.stiffness_nm_rad > 0 && model.positive_nm != 0 && state->zero.recoil_rad[1] > 0 &&
            isfinite(frame->output_angle_rad)) {
            const float fraction = fminf(1,
                                         -1 + model.stiffness_nm_rad * state->zero.recoil_rad[1] /
                                                  fabsf(model.positive_nm));
            state->residual.tracking = true;
            state->residual.lower = state->residual.upper = fraction;
            state->residual.direction_rad = state->residual.angle_rad =
                frame->output_angle_rad * drive->output_encoder_direction;
        }
        return true;
    }
    if (state->zero.active && state->zero.driving &&
        !actuator_effort_to_current(&drive->config.torque_calibration,
                                    state->zero.effort,
                                    limit_a,
                                    &state->zero_current_a)) {
        torque_zero_cancel(&state->zero);
        fault_trip(drive, FAULT_NUMERIC, &drive->previous_output);
    }
    if (state->zero.failed)
        fault_trip(drive, FAULT_TORQUE_ZERO, &drive->previous_output);
    return false;
}

bool torque_zero_control_step(DriveState *drive, TorqueMotion motion, float dt) {
    TorqueControlState *state = &drive->torque;
    const bool stationary = torque_zero_stationary(&drive->config.torque.zero,
                                                   &state->zero_motion,
                                                   motion.motor_at_output_rad_s,
                                                   state->output_velocity,
                                                   motion.motor_ready,
                                                   motion.output_ready,
                                                   dt);
    state->zero_current_a = 0;
    if (!state->zero_requested && !state->zero.active && !state->zero.failed &&
        !state->zero.completed)
        return false;
    return torque_zero_control_update(drive, motion, stationary);
}
