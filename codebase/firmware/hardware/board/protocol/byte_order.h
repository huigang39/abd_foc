#ifndef ABD_HARDWARE_BOARD_PROTOCOL_BYTE_ORDER_H
#define ABD_HARDWARE_BOARD_PROTOCOL_BYTE_ORDER_H

#include <stdbool.h>
#include <stdint.h>

bool byte_order_read_f32_le(const uint8_t *data, float *value);

#endif
