#include "torque_sensor.h"

static bool accepted(const uint8_t *frame, size_t count) {
    return frame[0] == 0x55U && (count < 2u || frame[1] == 0xaaU);
}

static size_t frame_size(const uint8_t *frame) {
    (void)frame;
    return 14u;
}

static bool valid(const uint8_t *frame, size_t size) {
    (void)size;
    return frame[12] == 0xccU && frame[13] == 0x33U && checksum_xor8(frame + 3, 8u) == frame[11];
}

static TorqueSensorEvent extract(const uint8_t *frame, size_t size, TorqueSensorResult *out) {
    (void)size;
    if (!byte_order_read_f32_le(frame + 7, &out->torque_nm))
        out->error = TORQUE_SENSOR_INVALID_DATA;
    return TORQUE_SENSOR_SAMPLE;
}

const TorqueSensorDriver torque_sensor_driver_ld = {
    .model = TORQUE_SENSOR_LD,
    .sample_period_us = 1000u,
    .smh_mode = false,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command =
        (const uint8_t[]){0x55, 0xaa, 0x01, 0x00, 0x03, 0x51, 0x09, 0x01, 0x5a, 0xcc, 0x33},
    .start_size = 11u,
};
