    if (!velocity_observer_init(&drive_state->observer, &drive_config->velocity_observer) ||
        !velocity_controller_init(&drive_config->velocity, &drive_state->velocity))
        return false;
