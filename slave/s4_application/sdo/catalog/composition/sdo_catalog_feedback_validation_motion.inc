    VelocityObserverState checked;
    if (!velocity_observer_init(&checked, &drive_config->velocity_observer))
        return false;
