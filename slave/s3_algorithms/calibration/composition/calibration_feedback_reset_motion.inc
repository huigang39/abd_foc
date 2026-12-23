            velocity_observer_reset(&drive_state->observer);
            out->velocity_rad_s = 0;
            drive_state->velocity_valid = false;
