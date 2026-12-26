#include "position_reference.h"
#include "drive.h"
#include "fault.h"
#include <math.h>

static const double position_period_rad = 6.28318530717958647692;

static double origin_offset(double measured_rad, double absolute_rad, double zero_rad) {
    const double pi = 3.14159265358979323846;
    double initial = remainder(absolute_rad + zero_rad, position_period_rad);
    if (initial >= pi)
        initial -= position_period_rad;
    return initial - measured_rad - zero_rad;
}

void position_reference_update(DriveState *drive_state, uint32_t elapsed_us) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveCommand *cmd = &drive_state->command;
    if (drive_state->previous_output.position_valid && !drive_state->position_origin_ready) {
        drive_state->position_origin_ready = true;
        const double initial_position = drive_state->sample.output.output_position_valid
                                            ? drive_state->sample.output_position_rad
                                            : drive_state->position_rad;
        drive_state->position_turn_offset_rad = origin_offset(
            drive_state->position_rad, initial_position, drive_config->position_offset_rad);
    }
    drive_state->position_rad +=
        drive_config->position_offset_rad + drive_state->position_turn_offset_rad;
    drive_state->previous_output.position_rad = drive_state->position_rad;
    if (drive_state->position_zero_requested) {
        const bool permitted = drive_config->output_zero_enabled && cmd->valid && !cmd->enable &&
                               !cmd->calibrate && !cmd->cancel_zero && !drive_state->calibrating &&
                               !drive_state->sample.output.gate_enabled;
        if (!permitted) {
            drive_state->position_zero_requested = false;
        } else if (drive_state->previous_output.position_valid) {
            drive_state->position_zero_requested = false;
            const double offset = drive_config->position_offset_rad - drive_state->position_rad;
            drive_state->config.position_offset_rad = (float)remainder(offset, position_period_rad);
            drive_state->position_turn_offset_rad += offset - drive_config->position_offset_rad;
            drive_state->position_rad = drive_state->previous_output.position_rad = 0;
            drive_state->motion_requested = false;
            drive_state->motion.initialized = false;
        } else if (elapsed_us >= 1000000u - drive_state->position_zero_wait_us) {
            drive_state->position_zero_requested = false;
            fault_trip(drive_state, FAULT_ENCODER_TIMEOUT, &drive_state->previous_output);
        } else {
            drive_state->position_zero_wait_us += elapsed_us;
        }
    }
}
