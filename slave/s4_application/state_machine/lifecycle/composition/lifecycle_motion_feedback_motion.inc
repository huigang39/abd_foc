            ref->output_feedback_required =
                (drive_config->velocity_output_axis || drive_config->position_output_axis ||
                 drive_config->position.full_closed_loop) &&
                !cmd->sensorless;
            if (!drive_state->velocity_valid && !cmd->sensorless)
                return;
            ref->iq_a = drive_state->held_iq_a;
