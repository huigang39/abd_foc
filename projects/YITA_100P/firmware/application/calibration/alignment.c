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
    speed_observer_reset(&drive_state->observer);
    drive_state->speed_valid = false;
    drive_state->previous_output.speed_rad_s = 0.0f;
    return true;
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
    if (drive_state->config.speed_output_axis && output_ready != 1.0f)
        return false;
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
        return drive_state->encoder_calibration_progress | (drive_state->calibration_error << 24);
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
        progress = (drive_state->calibration_error << 24) |
                   ((drive_state->calibration_error ? 6u : stage) << 16) |
                   (uint32_t)fmaxf(0, fminf(999, elapsed / total * 1000));
    } else if (drive_state->aligned && drive_state->calibration_cycles == cycles &&
               !out->gate_enabled && !out->faults) {
        progress = (5u << 16) | 1000u;
    }
    return progress;
}
