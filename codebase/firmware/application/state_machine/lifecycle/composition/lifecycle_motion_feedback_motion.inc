            ref->output_feedback_required = drive_config->speed_output_axis && !cmd->sensorless;
            if (!drive_state->speed_valid && !cmd->sensorless)
                return;
            ref->iq_a = drive_state->held_iq_a;
