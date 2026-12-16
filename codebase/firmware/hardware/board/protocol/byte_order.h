#ifndef ABD_HARDWARE_BOARD_PROTOCOL_BYTE_ORDER_H
#define ABD_HARDWARE_BOARD_PROTOCOL_BYTE_ORDER_H

#include <stdbool.h>
#include <stdint.h>

uint16_t byte_order_read_u16_le(const uint8_t *data);
void byte_order_write_u16_le(uint8_t *data, uint16_t value);
uint32_t byte_order_read_u32_le(const uint8_t *data);
void byte_order_write_u32_le(uint8_t *data, uint32_t value);
uint64_t byte_order_read_u64_le(const uint8_t *data);
void byte_order_write_u64_le(uint8_t *data, uint64_t value);
bool byte_order_read_f32_le(const uint8_t *data, float *value);

#endif
