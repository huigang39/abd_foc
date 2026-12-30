        if (host_state->tuning_group == 3u) {
            drive->observer.config = drive_config.velocity_observer;
            drive->observer.pole_rad_s =
                MATH_TAU * drive_config.velocity_observer.bandwidth_hz;
        }
