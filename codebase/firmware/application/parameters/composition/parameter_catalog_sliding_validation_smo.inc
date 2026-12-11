    if (drive_config->sliding_mode_observer_enabled && !sliding_mode_observer_validate(&drive_config->sliding_mode_observer))
        return false;
