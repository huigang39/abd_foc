#include "byte_order.h"

#include <math.h>
#include <string.h>

bool byte_order_read_f32_le(const uint8_t *data, float *value) {
    _Static_assert(sizeof(float) == sizeof(uint32_t), "32-bit float required");
    const uint32_t bits = (uint32_t)data[0] | ((uint32_t)data[1] << 8) | ((uint32_t)data[2] << 16) |
                          ((uint32_t)data[3] << 24);
    memcpy(value, &bits, sizeof(bits));
    return isfinite(*value);
}
