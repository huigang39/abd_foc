    if (config->sliding_mode_observer_enabled && !sliding_mode_observer_validate(&config->sliding_mode_observer))
        return false;
