    if (cmd->enable && !cmd->sensorless && control_mode_requires_feedback(cmd->mode) &&
        (drive_config->velocity_output_axis || drive_config->position_output_axis ||
         drive_config->position.full_closed_loop))
        events |= fault_encoder_flags(sample_frame->output_valid,
                                      sample_frame->output_angle_rad,
                                      sample_frame->output_encoder_faults);
