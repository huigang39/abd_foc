#include "torque.h"

static bool accepted(const uint8_t *frame, size_t count) {
    return frame[0] == 0x55U && (count < 2u || frame[1] == 0xaaU);
}

static size_t frame_size(const uint8_t *frame) {
    (void)frame;
    return 14u;
}

static bool valid(const uint8_t *frame, size_t size) {
    (void)size;
    return frame[12] == 0xccU && frame[13] == 0x33U && xor8(frame + 3, 8u) == frame[11];
}

static TorqueEvent extract(const uint8_t *frame, size_t size, TorqueResult *out) {
    (void)size;
    if (!f32_le(frame + 7, &out->torque_nm)) out->error = 2;
    return TORQUE_SAMPLE;
}

const TorqueDriver torque_driver = {
    .model = TORQUE_LD,
    .smh_mode = false,
    .accepted = accepted,
    .frame_size = frame_size,
    .valid = valid,
    .extract = extract,
    .start_command = (const uint8_t[]){0x55, 0xaa, 0x01, 0x00, 0x03, 0x51, 0x09, 0x01, 0x5a, 0xcc, 0x33},
    .start_size = 11u,
};
