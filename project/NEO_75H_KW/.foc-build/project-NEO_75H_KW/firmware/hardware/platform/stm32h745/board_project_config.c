#include "peripherals.h"
#include "encoder.h"
const BoardConfig board_config = {
    .pwm_hz = 20000,
    .deadtime_ns = 500,
    .adc_clock_hz = 25000000,
    .adc_bits = 14,
    .phase_sample_cycles = {1.500000000e0f, 1.500000000e0f, 1.500000000e0f},
    .bus_sample_cycles = 1.500000000e0f,
    .adc_reference_v = 3.300000000e0f,
    .bus_voltage_scale = 1.900000002e1f,
    .duty_min = 4.000000000e-2f,
    .duty_max = 9.600000000e-1f,
    .temperature_models = {2, 1},
    .temperature_sample_cycles = {3.250000000e1f, 3.250000000e1f},
    .temperature_divider_ohm = {3.300000000e3f, 1.000000000e4f}
};
const EncoderConfig encoder_config = {
    .request_byte = 59,
    .header_byte = 59,
    .frame_bytes = 9,
    .motor_offset = 1,
    .output_offset = 4,
    .status_offset = 7,
    .status_mask = 0,
    .status_expected = 0,
    .checksum_start = 0,
    .motor_counts_per_rev = 131072,
    .output_counts_per_rev = 524288,
    .motor_scale_rad = 4.793689962e-5f,
    .output_scale_rad = 1.198422491e-5f,
    .motor_offset_rad = 0.000000000e0f,
    .output_offset_rad = 0.000000000e0f,
    .request_period_us = 50,
    .response_timeout_us = 250,
    .motor_fresh_timeout_us = 250,
    .output_fresh_timeout_us = 250,
    .startup_delay_us = 200000
};
const UartConfig encoder_uart = {.instance = 2u, .baud = 6250000u, .tx_port = 4u, .tx_pin = 5u, .rx_port = 4u, .rx_pin = 6u, .rs485 = true, .de_port = 4u, .de_pin = 4u};
#include "torque.h"
const TorqueUartConfig torque_uart_config = {
    .enabled = false
};
#include "predrv.h"
const PredrvConfig predrv_config = {.port = 5u, .pin = 1u, .enable_high = false};
