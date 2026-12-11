#ifndef ABD_HARDWARE_BOARD_PROTOCOL_CHECKSUM_H
#define ABD_HARDWARE_BOARD_PROTOCOL_CHECKSUM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

uint16_t checksum_crc16_modbus(const uint8_t *data, size_t size);
uint8_t checksum_xor8(const uint8_t *data, size_t size);

#endif
