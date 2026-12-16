#include "torque_sensor.h"

static bool accepted(const uint8_t *frame, size_t count) {
    return frame[0] == 0x48U && (count < 2u || frame[1] == 0xaaU);
}

static size_t frame_size(const uint8_t *frame) {
    (void)frame;
    return 8u;
}

static bool valid(const uint8_t *frame, size_t size) {
    return checksum_crc16_modbus(frame, size - 2u) ==
           (uint16_t)((uint16_t)frame[size - 2u] | (uint16_t)((uint16_t)frame[size - 1u] << 8));
}

static TorqueSensorEvent extract(const uint8_t *frame, size_t size, TorqueSensorResult *out) {
    (void)size;
    if (!byte_order_read_f32_le(frame + 2, &out->torque_nm))
        out->error = TORQUE_SENSOR_INVALID_DATA;
    return TORQUE_SENSOR_SAMPLE;
}

const TorqueSensorDriver torque_sensor_driver_kw = {
    .model = TORQUE_SENSOR_KW,
    .sample_period_us = 1000u,
    .smh_mode = false,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command = (const uint8_t[]){0x48, 0xaa, 0x85, 0x7f, 0x14, 0xd4},
    .start_size = 6u,
};
