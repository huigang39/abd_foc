#include "drive.h"
#include "drive_state.h"
#include "calibration.h"

void drive_state_disable(DriveState *drive_state, DriveOutput *out) {
    out->gate_enabled = false;
    out->short_circuit = false;
    out->mode_status = 0;
    out->duty[0] = out->duty[1] = out->duty[2] = 0.5f;
    drive_state->held_iq_a = 0;
    drive_state->control_timing = (ControlTiming){0};
    drive_state->forced_speed_rad_s = 0;
    torque_control_reset_output(&drive_state->torque);
#include "composition/drive_state_speed_reset.inc"
}

void drive_state_update(DriveState *drive_state, DriveOutput *out) {
    out->faults = drive_state->faults | drive_state->policy_faults;
    out->warnings = drive_state->temperature_warnings | drive_state->ignored_faults;
    out->offset_ready = drive_state->sample.output.offset_ready;
    out->alignment_ready = drive_state->aligned || drive_state->command.sensorless;
    out->sensorless = drive_state->command.sensorless;
    out->calibrating = drive_state->calibrating || drive_state->torque.zero.active;
    out->calibration_progress = calibration_progress(drive_state, out);
    if (drive_state->torque.zero.active || drive_state->torque.zero.failed ||
        drive_state->torque.zero.completed)
        out->calibration_progress = torque_zero_progress(&drive_state->config.torque.zero,
                                                        &drive_state->torque.zero);
    out->motor_direction = drive_state->encoder_direction;
    out->output_direction = drive_state->output_encoder_direction;
    out->output_direction_ready = drive_state->output_direction_ready;
    drive_state->previous_output = *out;
}

void drive_state_capture(DriveState *drive_state, const DriveSample *sample) {
    const float speed = drive_state->previous_output.speed_rad_s;
    drive_state->sample = *sample;
    drive_state->previous_output = sample->output;
    drive_state->previous_output.speed_rad_s = speed;
    drive_state_update(drive_state, &drive_state->previous_output);
}
