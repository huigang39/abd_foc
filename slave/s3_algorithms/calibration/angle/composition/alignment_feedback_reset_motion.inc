    velocity_observer_reset(&drive_state->observer);
    drive_state->velocity_valid = false;
    drive_state->previous_output.velocity_rad_s = 0.0f;
