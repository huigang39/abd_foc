#include "encoder.h"
#include "torque_sensor.h"
#include "gate_driver.h"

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
    .motor_scale_rad = 4.79369e-5f,
    .output_scale_rad = 1.1984225e-5f,
    .motor_offset_rad = 0.0f,
    .output_offset_rad = 0.0f,
    .request_period_us = 50,
    .response_timeout_us = 250,
    .motor_fresh_timeout_us = 2000,
    .output_fresh_timeout_us = 2000,
    .startup_delay_us = 200000,
    .checksum_failure_us = 0,
};

const UartConfig encoder_uart = {
    .instance = 2u,
    .baud = 6250000u,
    .tx_port = 4u,
    .tx_pin = 5u,
    .rx_port = 4u,
    .rx_pin = 6u,
    .rs485 = true,
    .de_port = 4u,
    .de_pin = 4u,
};

const TorqueSensorUartConfig torque_sensor_uart_config = {
    .enabled = true,
    .sensor = {
        .model = 3,
        .startup_delay_us = 2000,
        .retry_us = 100000,
        .fresh_us = 5000,
        .checksum_failure_us = 0,
    },
    .uart = {
        .instance = 3.0f,
        .baud = 256000,
        .tx_port = 4,
        .tx_pin = 8,
        .rx_port = 4,
        .rx_pin = 9,
        .rs485 = true,
        .de_port = 4,
        .de_pin = 12,
    },
};

const GateDriverConfig gate_driver_config = {
    .port = 5u,
    .pin = 1u,
    .enable_high = false,
};
