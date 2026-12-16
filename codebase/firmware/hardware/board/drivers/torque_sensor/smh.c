#include "torque_sensor.h"

static bool accepted(const uint8_t *frame, size_t count) {
    (void)count;
    return frame[0] == 0x8aU || frame[0] == 0x1aU;
}

static size_t frame_size(const uint8_t *frame) {
    return frame[0] == 0x1aU ? 9u : 6u;
}

static bool valid(const uint8_t *frame, size_t size) {
    return checksum_xor8(frame, size - 1u) == frame[size - 1u] && (size != 9u || frame[5] == 0x11U);
}

static TorqueSensorEvent extract(const uint8_t *frame, size_t size, TorqueSensorResult *out) {
    if (size == 9u) {
        out->status = frame[7];
        if (frame[1] || (frame[7] & 0xfeU))
            out->error = 0x100U | frame[1] | ((uint32_t)frame[7] << 16);
        return TORQUE_SENSOR_DIAGNOSTIC;
    }
    if (frame[1]) {
        out->error = 0x100U | frame[1];
        return TORQUE_SENSOR_SAMPLE;
    }
    const uint32_t raw =
        (uint32_t)frame[2] | ((uint32_t)frame[3] << 8) | ((uint32_t)frame[4] << 16);
    const int32_t signed_raw = raw & 0x800000U ? (int32_t)raw - 0x1000000 : (int32_t)raw;
    out->torque_nm = (float)signed_raw * 0.01f;
    return TORQUE_SENSOR_SAMPLE;
}

const TorqueSensorDriver torque_sensor_driver_smh = {
    .model = TORQUE_SENSOR_SMH,
    .sample_period_us = 1000u,
    .smh_mode = true,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command =
        (const uint8_t[]){0x1f, 0x10, 0x01, 0x9a, 0x00, 0x01, 0x02, 0x00, 0x03, 0x6a, 0xcb},
    .start_size = 11u,
};
