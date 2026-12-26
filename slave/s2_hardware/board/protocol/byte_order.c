#include "byte_order.h"

#include <math.h>
#include <string.h>

uint16_t byte_order_read_u16_le(const uint8_t *data) {
    return (uint16_t)data[0] | ((uint16_t)data[1] << 8);
}

void byte_order_write_u16_le(uint8_t *data, uint16_t value) {
    data[0] = (uint8_t)value;
    data[1] = (uint8_t)(value >> 8);
}

uint32_t byte_order_read_u32_le(const uint8_t *buffer) {
    return (uint32_t)buffer[0] | (uint32_t)buffer[1] << 8 | (uint32_t)buffer[2] << 16 |
           (uint32_t)buffer[3] << 24;
}

void byte_order_write_u32_le(uint8_t *buffer, uint32_t v) {
    for (unsigned i = 0; i < 4; ++i)
        buffer[i] = (uint8_t)(v >> (8u * i));
}

uint64_t byte_order_read_u64_le(const uint8_t *buffer) {
    return byte_order_read_u32_le(buffer) | (uint64_t)byte_order_read_u32_le(buffer + 4) << 32;
}

void byte_order_write_u64_le(uint8_t *buffer, uint64_t v) {
    byte_order_write_u32_le(buffer, (uint32_t)v);
    byte_order_write_u32_le(buffer + 4, (uint32_t)(v >> 32));
}

bool byte_order_read_f32_le(const uint8_t *data, float *value) {
    _Static_assert(sizeof(float) == sizeof(uint32_t), "32-bit float required");
    const uint32_t bits = byte_order_read_u32_le(data);
    memcpy(value, &bits, sizeof(bits));
    return isfinite(*value);
}
