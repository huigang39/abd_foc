#include "board_peripherals.h"

const BoardConfig board_config = {
    .pwm_hz = 20000,
    .deadtime_ns = 500,
    .adc_clock_hz = 25000000,
    .adc_bits = 14,
    .phase_sample_cycles = {1.5f, 1.5f, 1.5f},
    .bus_sample_cycles = 1.5f,
    .adc_reference_v = 3.3f,
    .bus_voltage_scale = 19.0f,
    .duty_min = 0.04f,
    .duty_max = 0.96f,
    .temperature_models = {2, 1},
    .temperature_sample_cycles = {32.5f, 32.5f},
    .temperature_divider_ohm = {3300.0f, 10000.0f},
};
