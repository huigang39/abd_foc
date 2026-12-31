#include "detection_limits.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>

void harmonic_reducer_torque_ripple_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    HarmonicReducerTorqueRippleIdentificationState *state =
        &drive->harmonic_reducer_torque_ripple_identification;
    const HarmonicReducerTorqueRippleIdentificationConfig *config =
        &drive->config.harmonic_reducer_torque_ripple_identification;
    DriveOutput *out = &drive->previous_output;
    const DriveFrame *frame = &drive->sample.frame;
    const DriveOutput *sample = &drive->sample.output;
    if (!drive->command.calibrate || drive->command.calibration_kind != 5u ||
        !drive->command.valid || drive->command.enable || drive->reset_pending || drive->faults ||
        drive->policy_faults) {
        if (state->active) {
            harmonic_reducer_torque_ripple_identification_cancel(state);
            drive_state_disable(drive, out);
        }
        if (!state->completed && !drive->calibration_error && drive->calibration_kind == 5u) {
            drive->encoder_calibration_progress = 0;
            drive->calibration_kind = 0;
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }
    const int32_t skew_us = (int32_t)(frame->load_torque_sample_us - frame->motor_sample_us);
    HarmonicReducerTorqueRippleIdentificationInput input = {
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
            drive->config.harmonic_reducer_torque_ripple_identification_enabled && drive->aligned &&
            drive->config.angle_source == ANGLE_ENCODER && sample->motor_position_valid &&
            frame->motor_valid && drive->torque.angles_ready && frame->load_torque_valid &&
            (!drive->config.position_output_axis ||
             (drive->output_direction_ready &&
              !fault_encoder_flags(
                  frame->output_valid, frame->output_angle_rad, frame->output_encoder_faults))) &&
            frame->now_us - frame->load_torque_sample_us < HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US &&
            skew_us > -(int32_t)HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US &&
            skew_us < (int32_t)HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US};
    const float limit_a = fminf(config->current_a, drive->config.current.current_limit_a);
    input.valid = input.valid && actuator_effort_limits(&drive->config.torque_calibration,
                                                        limit_a,
                                                        &input.minimum_nm,
                                                        &input.maximum_nm);
    HarmonicReducerTorqueRippleIdentificationConfig active = *config;
    active.current_a = limit_a;
#ifdef VELOCITY_CONTROLLER_H
    if (isfinite(drive->config.velocity.kp) && drive->config.velocity.kp > 0.0f &&
        isfinite(drive->config.velocity.ki) && drive->config.velocity.ki >= 0.0f) {
        active.velocity_kp = drive->config.velocity.kp;
        active.velocity_ki = drive->config.velocity.ki;
    }
#endif
    if (!drive->was_calibrate) {
        drive->calibration_kind = 5u;
        drive->calibration_error = 0;
        drive->encoder_calibration_ready = false;
        drive->calibrating = drive->was_calibrate = true;
        drive->calibration_time_s = drive->calibration_iq_a = 0;
        drive->calibration_time_comp_s = 0.0f;
        ++drive->mode_sequence;
        harmonic_reducer_torque_ripple_identification_begin(&active, state, &input);
    }
    if (state->active) {
        drive_kahan_add(
            &drive->calibration_time_s, &drive->calibration_time_comp_s, (float)elapsed_us * 1e-6f);
        const float prepare =
            drive->config.offset_on_enable
                ? (float)drive->config.offset_samples * drive->config.sample_period_us * 1e-6f + .1f
                : .1f;
        if (!sample->offset_ready || drive->calibration_time_s < prepare) {
            state->previous_us = frame->now_us;
            state->previous_position_rad = input.position_rad;
            state->mean_position_rad = input.position_rad;
            state->mean_started_us = frame->now_us;
            if (frame->now_us - state->started_us > HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US) {
                harmonic_reducer_torque_ripple_identification_cancel(state);
                state->error = CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID;
            }
        } else if (harmonic_reducer_torque_ripple_identification_step(&active, state, &input)) {
            const float gain = drive->config.torque.harmonic_reducer_torque_harmonic.gain;
            const float delay_us = drive->config.torque.harmonic_reducer_torque_harmonic.delay_us;
            drive->config.torque.harmonic_reducer_torque_harmonic = state->result;
            drive->config.torque.harmonic_reducer_torque_harmonic.gain = gain;
            drive->config.torque.harmonic_reducer_torque_harmonic.delay_us = delay_us;
            if (!drive->config.torque.zero_enabled || !drive->config.torque.zero.output_step_rad)
                drive->config.torque.zero_nm = state->zero_nm;
        }
    }
    drive->calibrating = state->active;
    drive->calibration_error = state->error;
    drive->encoder_calibration_progress =
        harmonic_reducer_torque_ripple_identification_progress(state);
    if (state->active && !actuator_effort_to_current(&drive->config.torque_calibration,
                                                     state->effort_nm,
                                                     limit_a,
                                                     &drive->calibration_iq_a)) {
        harmonic_reducer_torque_ripple_identification_cancel(state);
        drive->calibration_error = CAL_REASON_HARMONIC_REDUCER_TORQUE_RIPPLE_INVALID;
        drive->calibrating = false;
    }
    if (!drive->calibrating)
        drive_state_disable(drive, out);
    if (drive->calibration_error)
        fault_trip(drive, FAULT_CALIBRATION, out);
    drive_state_update(drive, out);
}
