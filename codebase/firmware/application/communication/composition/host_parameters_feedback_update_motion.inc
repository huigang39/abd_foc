        if (host_state->parameter_group == 3u) {
            drive->observer.config = drive_config.speed_observer;
            drive->observer.pole_rad_s =
                6.28318530717958647692f * drive_config.speed_observer.bandwidth_hz;
        }
