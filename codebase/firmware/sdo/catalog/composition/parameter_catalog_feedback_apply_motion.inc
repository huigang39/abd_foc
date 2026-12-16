    if (drive_config->motor_max_speed_rpm > 0)
        drive->config.speed.speed_limit_rad_s = drive_config->open_loop.speed_limit_rad_s;
    drive->observer.config = drive_config->speed_observer;
    drive->observer.pole_rad_s =
        6.28318530717958647692f * drive_config->speed_observer.bandwidth_hz;
