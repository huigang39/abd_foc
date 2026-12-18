#ifndef ABD_FAULT_BOARD_H
#define ABD_FAULT_BOARD_H

/* 驱动板 | Internal to fault.c */
static void fault_board_temperature(DriveState *drive_state) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;
    temperature_check(drive_state,
                      &drive_config->inverter_temperature,
                      FAULT_INVERTER_TEMPERATURE,
                      sample_frame->inverter_temperature_c,
                      sample_frame->inverter_temperature_valid);
}

static void fault_board_check(DriveState *drive_state, FaultDiagnostics *result,
    const DriveMonitor *monitor) {
    const DriveConfig *drive_config = &drive_state->config;
    const DriveFrame *sample_frame = &drive_state->sample.frame;

    if (drive_config->inverter_temperature.latched)
        result->latched |= FAULT_INVERTER_TEMPERATURE;
    const float bus_min = monitor->sampled ? monitor->bus_min_v : sample_frame->bus_v;
    const float bus_max = monitor->sampled ? monitor->bus_max_v : sample_frame->bus_v;
    if (drive_config->bus_protection_enabled) {
        if (bus_min < drive_config->bus_min_v)
            result->active |= drive_config->fault_enabled_mask & (FAULT_UNDERVOLTAGE | FAULT_VOLTAGE);
        if (bus_max > drive_config->bus_max_v)
            result->active |= drive_config->fault_enabled_mask & (FAULT_OVERVOLTAGE | FAULT_VOLTAGE);
    }
    if (drive_config->phase_current_protection_enabled &&
        monitor->phase_peak_a > drive_config->current.current_limit_a)
        result->active |= FAULT_CURRENT;
    if (drive_config->offset_fault_enabled && drive_state->sample.offset_fault)
        result->active |= FAULT_CURRENT_OFFSET;
    if (drive_config->bus_fault_latched)
        result->latched |= FAULT_VOLTAGE;
    if (drive_config->current_fault_latched)
        result->latched |= FAULT_CURRENT;
    if (drive_config->offset_fault_latched)
        result->latched |= FAULT_CURRENT_OFFSET;
    if (monitor->sampled && (monitor->adc_min <= drive_config->adc_rail ||
                             monitor->adc_max >= 1.0f - drive_config->adc_rail))
        result->events |= FAULT_ADC;
}

#endif
