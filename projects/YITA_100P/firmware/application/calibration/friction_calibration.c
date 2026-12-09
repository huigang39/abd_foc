#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>

void friction_calibration_step(DriveState *drive, uint32_t elapsed_us) {
    FrictionIdentificationState *state = &drive->friction_identification;
    FrictionIdentificationConfig *config = &drive->config.friction_identification;
    DriveOutput *out = &drive->previous_output;
    const DriveFrame *frame = &drive->sample.frame;
    const DriveOutput *sample = &drive->sample.output;
    if (!drive->command.calibrate || drive->command.calibration_kind != 4u ||
        !drive->command.valid || drive->command.enable || drive->reset_pending ||
        drive->faults || drive->policy_faults) {
        if (state->active) {
            friction_identification_cancel(state);
            drive_state_disable(drive, out);
        }
        drive->calibrating = false;
        drive_state_update(drive, out);
        return;
    }
    FrictionIdentificationInput input = {
        .now_us = frame->now_us,
        .sequence = frame->load_torque_sequence,
        .position_sample_us = frame->motor_sample_us,
        .position_rad = drive->sample.motor_position_rad / drive->config.ratio,
        .speed_rad_s = drive->torque.motor_speed / drive->config.ratio,
        .id_a = sample->id_a, .iq_a = sample->iq_a,
        .load_nm = drive->torque.corrected_nm,
        .valid = drive->config.friction_identification_enabled && drive->aligned &&
                 drive->config.angle_source == ANGLE_ENCODER && sample->motor_position_valid &&
                 frame->motor_valid && drive->torque.angles_ready && frame->load_torque_valid &&
                 drive->torque.valid && drive->config.torque_calibration.count != 0
    };
    input.valid = input.valid && actuator_effort_limits(&drive->config.torque_calibration,
        config->current_a, &input.minimum_nm, &input.maximum_nm) &&
        actuator_current_to_effort(&drive->config.torque_calibration, sample->iq_a,
                                   &input.electromagnetic_nm);
    if (!drive->was_calibrate) {
        drive->calibration_kind = 4u;
        drive->calibration_error = 0;
        drive->encoder_calibration_ready = false;
        drive->calibrating = true;
        drive->was_calibrate = true;
        drive->calibration_time_s = 0;
        drive->calibration_iq_a = 0;
        ++drive->mode_sequence;
        friction_identification_begin(config, state, &input);
    }
    if (state->active) {
        drive->calibration_time_s += (float)elapsed_us * 1e-6f;
        const float prepare = drive->config.offset_on_enable
            ? (float)drive->config.offset_samples * drive->config.sample_period_us * 1e-6f + .1f
            : .1f;
        if (!sample->offset_ready || drive->calibration_time_s < prepare) {
            state->previous_us = frame->now_us;
            state->previous_sample_us = input.position_sample_us;
            state->previous_rad = state->rest_rad = input.position_rad;
            state->feedback_speed_rad_s = state->mean_speed_rad_s = input.speed_rad_s;
            state->filtered_speed_rad_s = input.speed_rad_s;
            if (frame->now_us - state->started_us > 2000000u) {
                friction_identification_cancel(state);
                state->error = 0x50u;
            }
        } else if (friction_identification_step(config, state, &input)) {
            FrictionConfig *friction = &drive->config.torque.friction;
            friction->coulomb_nm = state->result.coulomb_nm;
            friction->viscous_nm_s = state->result.viscous_nm_s;
            friction->static_positive_nm = state->result.static_positive_nm;
            friction->static_negative_nm = state->result.static_negative_nm;
            friction->stribeck_rad_s = state->result.stribeck_rad_s;
            friction->transition_rad_s = config->speed_rad_s / 10;
            friction->limit_nm = fmaxf(.001f, fminf(fminf(-input.minimum_nm, input.maximum_nm),
                1.25f * fmaxf(fmaxf(friction->static_positive_nm, friction->static_negative_nm),
                    friction->coulomb_nm + friction->viscous_nm_s * config->speed_rad_s)));
            friction->slew_nm_s = fmaxf(.01f, 10 * friction->limit_nm);
        }
    }
    drive->calibrating = state->active;
    drive->calibration_error = state->error;
    drive->encoder_calibration_progress = friction_identification_progress(state);
    if (state->active && !actuator_effort_to_current(&drive->config.torque_calibration,
        state->effort_nm, config->current_a, &drive->calibration_iq_a)) {
        friction_identification_cancel(state);
        drive->calibration_error = 0x53u;
        drive->calibrating = false;
    }
    if (!drive->calibrating) drive_state_disable(drive, out);
    if (drive->calibration_error) fault_trip(drive, FAULT_CALIBRATION, out);
    drive_state_update(drive, out);
}
