    if (drive_config->motor_max_velocity_rpm > 0)
        drive->config.velocity.velocity_limit_rad_s = drive_config->open_loop.velocity_limit_rad_s;
    if (drive->observer.config.method != drive_config->velocity_observer.method)
        velocity_observer_reset(&drive->observer);
    drive->observer.config = drive_config->velocity_observer;
    drive->observer.pole_rad_s = 6.28318530717958647692f * drive_config->velocity_observer.bandwidth_hz;
