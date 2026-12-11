    SpeedObserverState checked;
    if (!speed_observer_init(&checked, &drive_config->speed_observer))
        return false;
