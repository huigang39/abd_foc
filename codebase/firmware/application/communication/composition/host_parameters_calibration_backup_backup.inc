        case 6:
            if (write) {
                if (host_state->enable_requested || drive->previous_output.gate_enabled ||
                    v[4] != drive_config.pole_pairs || v[5] != drive_config.ratio || v[6] != 1.0f ||
                    v[7] != 1.0f || !calibration_restore_alignment(drive, v[0], v[1], v[2], v[3])) {
                    status = 3u;
                    break;
                }
            }
            if (!drive->aligned || drive->calibrating) {
                status = 5u;
                break;
            }
            host_state->parameter_values[0] = drive->electrical_offset_rad;
            host_state->parameter_values[1] = drive->encoder_direction;
            host_state->parameter_values[2] = drive->output_encoder_direction;
            host_state->parameter_values[3] = drive->output_direction_ready ? 1.0f : 0.0f;
            host_state->parameter_values[4] = drive_config.pole_pairs;
            host_state->parameter_values[5] = drive_config.ratio;
            host_state->parameter_values[6] = 1.0f;
            host_state->parameter_values[7] = 1.0f;
            break;
