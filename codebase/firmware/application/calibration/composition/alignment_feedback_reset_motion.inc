    speed_observer_reset(&drive_state->observer);
    drive_state->speed_valid = false;
    drive_state->previous_output.speed_rad_s = 0.0f;
