#include "torque_sensor.h"

static bool accepted(const uint8_t *frame, size_t count) {
    return frame[0] == 0x01U && (count < 2u || frame[1] == 0x03U) &&
           (count < 3u || frame[2] == 0x0cU);
}

static size_t frame_size(const uint8_t *frame) {
    (void)frame;
    return 17u;
}

static bool valid(const uint8_t *frame, size_t size) {
    return checksum_crc16_modbus(frame, size - 2u) ==
           (uint16_t)((uint16_t)frame[size - 2u] | (uint16_t)((uint16_t)frame[size - 1u] << 8));
}

static TorqueSensorEvent extract(const uint8_t *frame, size_t size, TorqueSensorResult *out) {
    (void)size;
    if (frame[4]) {
        out->error = 0x100U | frame[4];
    } else if (frame[3]) {
        out->error = TORQUE_SENSOR_INVALID_DATA;
    } else {
        const uint32_t raw = ((uint32_t)frame[7] << 24) | ((uint32_t)frame[8] << 16) |
                             ((uint32_t)frame[9] << 8) | frame[10];
        const int64_t signed_raw = raw & 0x80000000U ? (int64_t)raw - 0x100000000LL : (int64_t)raw;
        out->torque_nm = (float)signed_raw / 1000.0f;
    }
    return TORQUE_SENSOR_SAMPLE;
}

const TorqueSensorDriver torque_sensor_driver_xh = {
    .model = TORQUE_SENSOR_XH,
    .sample_period_us = 1000u,
    .smh_mode = false,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command = (const uint8_t[]){0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x14, 0x0a},
    .start_size = 8u,
};
