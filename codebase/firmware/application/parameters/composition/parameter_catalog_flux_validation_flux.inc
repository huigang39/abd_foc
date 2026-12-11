    if (drive_config->flux_observer_enabled && !flux_observer_validate(&drive_config->flux_observer))
        return false;
