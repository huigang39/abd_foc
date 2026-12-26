if (valid) {
    if (isfinite(drive_config->velocity.velocity_limit_rad_s) &&
        drive_config->velocity.velocity_limit_rad_s >= 0.0f) {
        const float velocity_limit = drive_config->velocity.velocity_limit_rad_s;
        values[1] = fmaxf(-velocity_limit, fminf(velocity_limit, values[1]));
    } else {
        valid = false;
    }
}
