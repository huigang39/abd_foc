#include "checksum.h"

uint16_t checksum_crc16_modbus(const uint8_t *data, size_t size) {
    uint16_t crc = 0xffffU;
    for (size_t i = 0; i < size; ++i) {
        crc ^= data[i];
        for (unsigned bit = 0; bit < 8; ++bit)
            crc = (uint16_t)((crc >> 1) ^ ((crc & 1U) ? 0xa001U : 0U));
    }
    return crc;
}

uint8_t checksum_xor8(const uint8_t *data, size_t size) {
    uint8_t value = 0;
    for (size_t i = 0; i < size; ++i)
        value ^= data[i];
    return value;
}
