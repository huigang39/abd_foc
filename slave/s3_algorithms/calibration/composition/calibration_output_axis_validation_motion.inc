if (drive_config->velocity_output_axis && !drive_state->output_direction_ready) {
    drive_state->calibration_error = CAL_REASON_ALIGN_OUTPUT;
    calibration_failed(drive_state, FAULT_CALIBRATION, out);
    return;
}
