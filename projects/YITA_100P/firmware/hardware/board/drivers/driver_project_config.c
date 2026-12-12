#include "encoder.h"
#include "torque_sensor.h"
#include "gate_driver.h"

const EncoderConfig encoder_config = {
    .request_byte = 26,
    .header_byte = 26,
    .frame_bytes = 11,
    .motor_offset = 2,
    .output_offset = 6,
    .status_offset = 9,
    .status_mask = 0,
    .status_expected = 0,
    .checksum_start = 0,
    .motor_counts_per_rev = 131072,
    .output_counts_per_rev = 524288,
    .motor_scale_rad = 4.79369e-5f,
    .output_scale_rad = 1.1984225e-5f,
    .motor_offset_rad = 0.0f,
    .output_offset_rad = 0.0f,
    .request_period_us = 64,
    .response_timeout_us = 500,
    .motor_fresh_timeout_us = 1000,
    .output_fresh_timeout_us = 1000,
    .startup_delay_us = 200000,
    .checksum_failure_us = 0,
};

const UartConfig encoder_uart = {
    .instance = 0u,
    .baud = 2500000u,
    .tx_port = 3u,
    .tx_pin = 0u,
    .rx_port = 3u,
    .rx_pin = 1u,
    .rs485 = true,
    .de_port = 3u,
    .de_pin = 2u,
};

const TorqueSensorUartConfig torque_sensor_uart_config = {
    .enabled = false,
};

const GateDriverConfig gate_driver_config = {
    .port = 6u,
    .pin = 6u,
    .enable_high = false,
};
