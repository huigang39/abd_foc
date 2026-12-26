#include "drive.h"
#include "calibration.h"
#include <math.h>
#include <stddef.h>

#define PI 3.14159265358979323846f
#define TAU (2.0f * PI)

bool calibration_set_alignment(DriveState *drive_state, float offset, int direction) {
    if (drive_state == NULL || !drive_state->configured ||
        drive_state->previous_output.gate_enabled || !isfinite(offset) ||
        (direction != 1 && direction != -1))
        return false;
    drive_state->electrical_offset_rad = remainderf(offset, TAU);
    drive_state->encoder_direction = (float)direction;
    drive_state->aligned = true;
    drive_state->output_encoder_direction = 1.0f;
    drive_state->output_direction_ready = true;
    drive_state->position_origin_ready = false;
    drive_state->calibration_backup.staged = false;
#include "composition/alignment_feedback_reset.inc"
    return true;
}

static float encoder_angle(const DriveState *state, bool raw) {
    const DriveFrame *frame = &state->sample.frame;
    if (!frame->motor_valid || !isfinite(frame->motor_angle_rad))
        return NAN;
    const CalibrationAlignmentBackup *prior = &state->calibration_backup;
    const float direction = prior->staged ? prior->encoder_direction : state->encoder_direction;
    const float offset =
        prior->staged ? prior->electrical_offset_rad : state->electrical_offset_rad;
    return actuator_electrical_angle(
        frame->motor_angle_rad, direction, state->config.pole_pairs, raw ? 0.0f : offset);
}

float calibration_encoder_angle(const DriveState *state) {
    return encoder_angle(state, false);
}

float calibration_telemetry_angle(const DriveState *state) {
    return encoder_angle(state, state->calibrating && state->calibration_kind == 0u);
}

void calibration_stage_alignment(DriveState *drive_state) {
    CalibrationAlignmentBackup *backup = &drive_state->calibration_backup;
    if (backup->staged)
        return;
    *backup = (CalibrationAlignmentBackup){
        .electrical_offset_rad = drive_state->electrical_offset_rad,
        .encoder_direction = drive_state->encoder_direction,
        .output_encoder_direction = drive_state->output_encoder_direction,
        .faults = drive_state->faults & FAULT_ELECTRICAL_OFFSET,
        .policy_faults = drive_state->policy_faults & FAULT_ELECTRICAL_OFFSET,
        .aligned = drive_state->aligned,
        .output_direction_ready = drive_state->output_direction_ready,
        .staged = true};
}

void calibration_commit_alignment(DriveState *drive_state) {
    drive_state->calibration_backup.staged = false;
    drive_state->calibration_backup.committed = true;
}

void calibration_settle_alignment(DriveState *drive_state) {
    CalibrationAlignmentBackup *backup = &drive_state->calibration_backup;
    if (!backup->staged || drive_state->calibrating)
        return;
    backup->staged = false;
    const bool changed = drive_state->encoder_direction != backup->encoder_direction ||
                         drive_state->output_encoder_direction != backup->output_encoder_direction;
    drive_state->electrical_offset_rad = backup->electrical_offset_rad;
    drive_state->encoder_direction = backup->encoder_direction;
    drive_state->output_encoder_direction = backup->output_encoder_direction;
    drive_state->output_direction_ready = backup->output_direction_ready;
    drive_state->aligned = backup->aligned;
    if (backup->aligned) {
        drive_state->faults =
            (drive_state->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) | backup->faults;
        drive_state->policy_faults =
            (drive_state->policy_faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) |
            backup->policy_faults;
    }
    if (changed) {
        drive_state->position_origin_ready = false;
#include "composition/alignment_feedback_reset.inc"
    }
}

bool calibration_restore_alignment(DriveState *drive_state,
                                   float offset,
                                   float motor_direction,
                                   float output_direction,
                                   float output_ready) {
    if (!drive_state || !drive_state->configured || drive_state->calibrating ||
        drive_state->previous_output.gate_enabled ||
        (drive_state->faults & ~FAULT_ELECTRICAL_OFFSET) ||
        (drive_state->policy_faults & ~FAULT_ELECTRICAL_OFFSET) || !isfinite(offset) ||
        fabsf(offset) > PI || (motor_direction != 1.0f && motor_direction != -1.0f) ||
        (output_direction != 1.0f && output_direction != -1.0f) ||
        (output_ready != 0.0f && output_ready != 1.0f))
        return false;
#include "composition/alignment_output_axis_validation.inc"
    if (!calibration_set_alignment(drive_state, offset, (int)motor_direction))
        return false;
    drive_state->output_encoder_direction = output_direction;
    drive_state->output_direction_ready = output_ready == 1.0f;
    drive_state->faults &= ~FAULT_ELECTRICAL_OFFSET;
    drive_state->policy_faults &= ~FAULT_ELECTRICAL_OFFSET;
    drive_state->calibration_error = 0;
    drive_state->was_calibrate = false;
    return true;
}

uint32_t calibration_progress(const DriveState *drive_state, const DriveOutput *out) {
    if (drive_state->calibration_kind)
        return drive_state->encoder_calibration_progress & 0x00ffffffu;
    uint32_t progress = 0;
    const CalibrationConfig *cal = &drive_state->config.calibration;
    const uint32_t cycles = 2u * (uint32_t)drive_state->config.pole_pairs;
    if (drive_state->calibrating || drive_state->calibration_error) {
        const float span = cal->sweep_s + cal->hold_s;
        const float total = cal->start_s + (float)cycles * span + cal->ramp_s;
        const float elapsed = cal->start_s + (float)drive_state->calibration_cycles * span +
                              drive_state->calibration_time_s;
        const uint32_t stage =
            drive_state->calibration_time_s < 0                                          ? 1u
            : drive_state->calibration_cycles == cycles                                  ? 4u
            : drive_state->calibration_cycles < (uint32_t)drive_state->config.pole_pairs ? 2u
                                                                                         : 3u;
        progress = ((drive_state->calibration_error ? 6u : stage) << 16) |
                   (uint32_t)fmaxf(0, fminf(999, elapsed / total * 1000));
    } else if (drive_state->aligned && drive_state->calibration_cycles == cycles &&
               !out->gate_enabled && !out->faults) {
        progress = (5u << 16) | 1000u;
    }
    return progress;
}
