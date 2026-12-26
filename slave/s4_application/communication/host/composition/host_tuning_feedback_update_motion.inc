        if (host_state->tuning_group == 3u) {
            drive->observer.config = drive_config.velocity_observer;
            drive->observer.pole_rad_s =
                6.28318530717958647692f * drive_config.velocity_observer.bandwidth_hz;
        }
