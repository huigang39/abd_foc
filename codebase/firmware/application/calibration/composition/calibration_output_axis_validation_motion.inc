            if (drive_config->speed_output_axis && !drive_state->output_direction_ready) {
                drive_state->calibration_error = 4u;
                calibration_failed(drive_state, FAULT_CALIBRATION_OUTPUT | FAULT_CALIBRATION, out);
                return;
            }
