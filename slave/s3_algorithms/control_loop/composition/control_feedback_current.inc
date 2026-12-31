const DriveOutput *sample_output = &drive_state->sample.output;
drive_state->position_rad = drive_config->position_output_axis
                                ? drive_state->sample.output_position_rad
                                : drive_state->sample.motor_position_rad / drive_config->ratio;
drive_state->previous_output.position_rad = drive_state->position_rad;
drive_state->previous_output.position_valid = drive_config->position_output_axis
                                                  ? sample_output->output_position_valid
                                                  : sample_output->motor_position_valid;
const bool feedback_ready = drive_state->previous_output.position_valid;
