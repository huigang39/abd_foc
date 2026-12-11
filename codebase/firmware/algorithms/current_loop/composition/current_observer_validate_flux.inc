    if (config->flux_observer_enabled && !flux_observer_validate(&config->flux_observer))
        return false;
