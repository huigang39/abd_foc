            ref->output_feedback_required =
                (drive_config->velocity_output_axis || drive_config->position_output_axis ||
                 drive_config->position.full_closed_loop) &&
                !cmd->sensorless;
            if (!drive_state->velocity_valid && !cmd->sensorless)
                return;
            ref->id_a = (cmd->mode == CONTROL_MODE_HM || (cmd->controlword & 0x100u))
                            ? 0.0f
                            : cmd->id_a;
            ref->iq_a = drive_state->held_iq_a;
