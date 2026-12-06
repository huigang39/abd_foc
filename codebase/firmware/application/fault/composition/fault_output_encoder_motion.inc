    if (cmd->enable && !cmd->sensorless && control_mode_requires_feedback(cmd->mode) && drive_config->speed_output_axis)
        events |= fault_encoder_flags(sample_frame->output_valid,
                                      sample_frame->output_angle_rad,
                                      sample_frame->output_encoder_faults);
