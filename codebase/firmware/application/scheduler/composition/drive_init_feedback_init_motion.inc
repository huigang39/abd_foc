    if (!speed_observer_init(&drive_state->observer, &drive_config->speed_observer) ||
        !speed_controller_init(&drive_config->speed, &drive_state->speed))
        return false;
