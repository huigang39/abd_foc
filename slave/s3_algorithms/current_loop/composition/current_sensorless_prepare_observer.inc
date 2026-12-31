if (ref->sensorless_config.source) {
    sensorless_drive_prepare(&ref->sensorless_config,
                             &realtime->sensorless,
                             (float)drive_config->sample_period_us * drive_config->current_divider *
                                 1e-6f);
}
