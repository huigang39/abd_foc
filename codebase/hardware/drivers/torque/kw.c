#include "torque.h"

static bool accepted(const uint8_t *frame, size_t count) {
    return frame[0] == 0x48U && (count < 2u || frame[1] == 0xaaU);
}

static size_t frame_size(const uint8_t *frame) {
    (void)frame;
    return 8u;
}

static bool valid(const uint8_t *frame, size_t size) {
    return crc16_modbus(frame, size - 2u) ==
        (uint16_t)((uint16_t)frame[size - 2u] | (uint16_t)((uint16_t)frame[size - 1u] << 8));
}

static TorqueEvent extract(const uint8_t *frame, size_t size, TorqueResult *out) {
    (void)size;
    if (!f32_le(frame + 2, &out->torque_nm)) out->error = 2;
    return TORQUE_SAMPLE;
}

const TorqueDriver torque_driver = {
    .model = TORQUE_KW,
    .smh_mode = false,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command = (const uint8_t[]){0x48, 0xaa, 0x85, 0x7f, 0x14, 0xd4},
    .start_size = 6u,
};
