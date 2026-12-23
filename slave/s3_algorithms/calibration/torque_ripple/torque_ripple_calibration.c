#include "detection_limits.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>

void torque_ripple_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    TorqueRippleIdentificationState *state = &drive->torque_ripple_identification;
    const TorqueRippleIdentificationConfig *config = &drive->config.torque_ripple_identification;
    DriveOutput *out = &drive->previous_output;
    const DriveFrame *frame = &drive->sample.frame;
    const DriveOutput *sample = &drive->sample.output;
    if (!drive->command.calibrate || drive->command.calibration_kind != 5u ||
        !drive->command.valid || drive->command.enable || drive->reset_pending || drive->faults ||
        drive->policy_faults) {
        if (state->active) {
            torque_ripple_identification_cancel(state);
            drive_state_disable(drive, out);
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }
    const int32_t skew_us = (int32_t)(frame->load_torque_sample_us - frame->motor_sample_us);
    TorqueRippleIdentificationInput input = {
        .now_us = frame->now_us,
        .sequence = frame->load_torque_sequence,
        .position_rad = drive->sample.motor_position_rad / drive->config.ratio,
        .phase_rad = frame->motor_angle_rad * drive->encoder_direction +
                     drive->torque.motor_velocity * skew_us * 1e-6f,
        .output_phase_rad = frame->output_angle_rad * drive->output_encoder_direction +
                            drive->torque.output_velocity * skew_us * 1e-6f,
        .output_valid =
            drive->output_direction_ready && !fault_encoder_flags(frame->output_valid,
                                                                  frame->output_angle_rad,
                                                                  frame->output_encoder_faults),
        .velocity_rad_s = drive->torque.motor_velocity / drive->config.ratio,
        .raw_nm = frame->raw_load_torque_nm * drive->config.torque.sensor_gain,
        .valid =
            drive->config.torque_ripple_identification_enabled && drive->aligned &&
            drive->config.angle_source == ANGLE_ENCODER && sample->motor_position_valid &&
            frame->motor_valid && drive->torque.angles_ready && frame->load_torque_valid &&
            (!drive->config.position_output_axis ||
             (drive->output_direction_ready &&
              !fault_encoder_flags(
                  frame->output_valid, frame->output_angle_rad, frame->output_encoder_faults))) &&
            frame->now_us - frame->load_torque_sample_us < RIPPLE_DATA_US &&
            skew_us > -(int32_t)RIPPLE_DATA_US && skew_us < (int32_t)RIPPLE_DATA_US};
    input.valid = input.valid && actuator_effort_limits(&drive->config.torque_calibration,
                                                        config->current_a,
                                                        &input.minimum_nm,
                                                        &input.maximum_nm);
    if (!drive->was_calibrate) {
        drive->calibration_kind = 5u;
        drive->calibration_error = 0;
        drive->encoder_calibration_ready = false;
        drive->calibrating = drive->was_calibrate = true;
        drive->calibration_time_s = drive->calibration_iq_a = 0;
        ++drive->mode_sequence;
        torque_ripple_identification_begin(config, state, &input);
    }
    if (state->active) {
        drive->calibration_time_s += elapsed_us * 1e-6f;
        const float prepare =
            drive->config.offset_on_enable
                ? (float)drive->config.offset_samples * drive->config.sample_period_us * 1e-6f + .1f
                : .1f;
        if (!sample->offset_ready || drive->calibration_time_s < prepare) {
            state->previous_us = frame->now_us;
            state->previous_position_rad = input.position_rad;
            state->mean_position_rad = input.position_rad;
            state->mean_started_us = frame->now_us;
            if (frame->now_us - state->started_us > RIPPLE_READY_US) {
                torque_ripple_identification_cancel(state);
                state->error = CAL_REASON_RIPPLE_INVALID;
            }
        } else if (torque_ripple_identification_step(config, state, &input)) {
            const float gain = drive->config.torque.harmonic.gain;
            drive->config.torque.harmonic = state->result;
            drive->config.torque.harmonic.gain = gain;
            if (!drive->config.torque.zero_enabled || !drive->config.torque.zero.output_step_rad)
                drive->config.torque.zero_nm = state->zero_nm;
        }
    }
    drive->calibrating = state->active;
    drive->calibration_error = state->error;
    drive->encoder_calibration_progress = torque_ripple_identification_progress(state);
    if (state->active && !actuator_effort_to_current(&drive->config.torque_calibration,
                                                     state->effort_nm,
                                                     config->current_a,
                                                     &drive->calibration_iq_a)) {
        torque_ripple_identification_cancel(state);
        drive->calibration_error = CAL_REASON_RIPPLE_INVALID;
        drive->calibrating = false;
    }
    if (!drive->calibrating)
        drive_state_disable(drive, out);
    if (drive->calibration_error)
        fault_trip(drive, FAULT_CALIBRATION, out);
    drive_state_update(drive, out);
}
