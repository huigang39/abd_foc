#include "board_peripherals.h"

const BoardConfig board_config = {
    .pwm_hz = 20000,
    .deadtime_ns = 500,
    .adc_clock_hz = 50000000,
    .adc_bits = 16,
    .phase_sample_cycles = {20.0f, 20.0f, 20.0f},
    .bus_sample_cycles = 20.0f,
    .adc_reference_v = 3.3f,
    .bus_voltage_scale = 25.0f,
    .duty_min = 0.05f,
    .duty_max = 0.99f,
    .temperature_models = {2, 4},
    .temperature_sample_cycles = {20.0f, 20.0f},
    .temperature_divider_ohm = {3300.0f, 10000.0f},
};
