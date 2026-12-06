    if (cmd->mode == CONTROL_MODE_HM && cmd->valid && !blocking && !drive_state->calibrating) {
        if (start && !halt) {
            drive_state->motion_requested = false;
            motion_state->setpoint_sequence = request->setpoint_sequence;
            motion_state->homing_error = !drive_state->position_ready;
            motion_state->homed = !motion_state->homing_error;
            if (motion_state->homed) {
                drive_state->position_turn_offset_rad += drive_config->profile.home_offset - drive_state->position_rad;
                drive_state->position_rad = drive_config->profile.home_offset;
            }
        }
        drive_state->previous_output.position_rad = drive_state->position_rad;
        drive_state->previous_output.mode_status = motion_state->homing_error ? 0x2400u
                                                   : motion_state->homed      ? 0x1400u
                                                                              : 0x400u;
        speed_controller_reset(&drive_state->speed);
        return;
    }
